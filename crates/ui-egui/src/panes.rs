//! The pane workspace; each pane draws in its own child `Ui`.

use crate::shared::drag_gate::DragGate;
use egui::{
    Color32, CornerRadius, CursorIcon, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use mareader_appearance::Rgb;
use mareader_library::BookId;
use mareader_settings::{PaneFocus, PaneLook};
use mareader_workspace::{Bounds, PaneId, PaneTree, SplitAxis};

use crate::crossfade::PaneFade;
use crate::icons::Icon;
use crate::library::add;
use crate::shared;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};
use mareader_engine::command::Command;
use mareader_engine::documents::Placement;

pub struct PaneView {
    pub active: PaneId,
    pub look: PaneLook,
    /// What focuses a pane: a press, or hovering too.
    pub focus: PaneFocus,
    /// Bottom of the bar's hover band; pane controls stay below it.
    pub chrome_bottom: f32,
    /// Where dragged files would land, outlined while they hover.
    pub drop_target: Option<PaneId>,
    pub styles: Vec<(PaneId, PaneStyle)>,
    /// Books an empty pane offers to reopen, newest first.
    pub recent: Vec<(BookId, String)>,
}

/// How one pane is themed; the frame around it stays the window's.
#[derive(Clone, Copy, Debug)]
pub struct PaneStyle {
    pub tokens: Tokens,
    /// Blend's paper behind the pages, raw.
    pub paper: Option<Rgb>,
    /// The pane's fill: blend's paper themed, else the look's.
    pub fill: Color32,
    /// A look of its own, so its widgets take its visuals.
    pub own: bool,
    /// Active look transition blending from a prior pane state.
    pub fade: Option<PaneFade>,
}

impl PaneView {
    pub fn style(&self, id: PaneId) -> Option<&PaneStyle> {
        self.styles.iter().find(|(k, _)| *k == id).map(|(_, s)| s)
    }

    /// A pane's corner radius: rounded only while the workspace is split.
    pub fn corner(&self, split: bool, t: &Tokens) -> f32 {
        if split && self.look.rounded() {
            t.radius_lg
        } else {
            0.0
        }
    }
}

const DIVIDER_HIT: f32 = 8.0;
/// The close button's room from the pane's top right corner.
const CLOSE_INSET: f32 = 8.0;

fn to_bounds(r: Rect) -> Bounds {
    Bounds::new(r.left(), r.top(), r.width(), r.height())
}

fn to_rect(b: Bounds) -> Rect {
    Rect::from_min_size(pos2(b.x, b.y), vec2(b.w, b.h))
}

/// Draws every pane but a lifted one; the rest fill its space.
pub fn show(
    ui: &mut Ui,
    tree: &PaneTree,
    lifted: Option<PaneId>,
    view: &PaneView,
    out: &mut Commands,
    mut content: impl FnMut(&mut Ui, PaneId) -> bool,
) -> Vec<(PaneId, Rect)> {
    let area = ui.max_rect();
    let split = tree.len() > 1;
    let gap = if split { view.look.gap } else { 0.0 };
    let rest = lifted.map(|pane| tree.without(pane));
    let laid = rest.as_ref().unwrap_or(tree);
    let mut rects = Vec::new();
    for (id, b) in laid.layout(to_bounds(area.shrink(gap / 2.0))) {
        let rect = to_rect(b).shrink(gap / 2.0);
        let builder = UiBuilder::new().max_rect(rect).id_salt(("pane", id.0));
        ui.scope_builder(builder, |ui| {
            ui.set_clip_rect(rect);
            pane(ui, id, split, view, out, &mut content);
        });
        rects.push((id, rect));
    }
    // Mid-lift the seams are a preview; nothing there resizes.
    if rest.is_none() {
        dividers(ui, tree, area, out);
    }
    if split && gap < 1.0 {
        seams(ui, laid, area);
    }
    rects
}

fn pane(
    ui: &mut Ui,
    id: PaneId,
    split: bool,
    view: &PaneView,
    out: &mut Commands,
    content: &mut impl FnMut(&mut Ui, PaneId) -> bool,
) {
    let window = Tokens::get(ui.ctx());
    let style = view.style(id).copied();
    let t = style.map_or(window, |s| s.tokens);
    if style.is_some_and(|s| s.own) {
        ui.style_mut().visuals = theme::visuals(&t);
    }
    let rect = ui.max_rect();
    let radius = CornerRadius::same(view.corner(split, &window) as u8);
    if split && view.look.shadow {
        let shadow = egui::Shadow {
            offset: [0, 5],
            blur: 18,
            spread: 0,
            color: window.shadow,
        };
        ui.painter().add(shadow.as_shape(rect, radius));
    }
    let fill = style.map_or(window.paper, |s| s.fill);
    ui.painter().rect_filled(rect, radius, fill);
    let mut inner = ui.new_child(UiBuilder::new().max_rect(rect));
    inner.set_clip_rect(rect);
    if !content(&mut inner, id) {
        empty_state(ui, rect, id, (&t, &view.recent), out);
    }
    // Press always focuses; hover focuses too, unless dragging/modal.
    let pressed = ui.input(|i| i.pointer.any_pressed());
    let hovering = view.focus == PaneFocus::Hover
        && !ui.input(|i| i.pointer.primary_down())
        && !crate::z_order::modal_open(ui.ctx());
    if id != view.active && ui.rect_contains_pointer(rect) && (pressed || hovering) {
        out.push(Sent::Engine(Command::FocusPane(id)));
    }
    if view.drop_target == Some(id) {
        let stroke = Stroke::new(2.0, window.accent);
        ui.painter()
            .rect_stroke(rect.shrink(1.0), radius, stroke, StrokeKind::Inside);
    }
    if !split {
        return;
    }
    if id == view.active && view.look.outline_width > 0.0 {
        let colour = view.look.outline_rgb().map_or(window.accent, theme::color);
        let stroke = Stroke::new(view.look.outline_width, colour);
        ui.painter()
            .rect_stroke(rect, radius, stroke, StrokeKind::Inside);
    }
    if ui.rect_contains_pointer(rect) {
        let size = window.control;
        let top = crate::chrome_clearance::top(rect, view.chrome_bottom, CLOSE_INSET);
        let at = pos2(rect.right() - CLOSE_INSET - size, top);
        let bounds = Rect::from_min_size(at, vec2(size, size));
        if rect.contains_rect(bounds) {
            let mut child = ui.new_child(UiBuilder::new().max_rect(bounds));
            if shared::icon_button(&mut child, Icon::Close, "Close pane", false).clicked() {
                out.push(Sent::Engine(Command::ClosePane(id)));
            }
        }
    }
}

/// Space under the pane close control, when the workspace is split.
pub fn close_reserve(split: bool, control: f32) -> f32 {
    if split { CLOSE_INSET + control } else { 0.0 }
}

/// A hairline where panes touch, so the split shows without a gap.
fn seams(ui: &Ui, tree: &PaneTree, area: Rect) {
    let t = Tokens::get(ui.ctx());
    let line = Stroke::new(1.0, t.line);
    for d in tree.dividers(to_bounds(area)) {
        let p = d.parent;
        match d.axis {
            SplitAxis::Horizontal => {
                ui.painter().vline(d.at, p.y..=p.y + p.h, line);
            }
            SplitAxis::Vertical => {
                ui.painter().hline(p.x..=p.x + p.w, d.at, line);
            }
        }
    }
}

fn dividers(ui: &mut Ui, tree: &PaneTree, area: Rect, out: &mut Commands) {
    for d in tree.dividers(to_bounds(area)) {
        let strip = match d.axis {
            SplitAxis::Horizontal => Rect::from_center_size(
                pos2(d.at, d.parent.y + d.parent.h / 2.0),
                vec2(DIVIDER_HIT, d.parent.h),
            ),
            SplitAxis::Vertical => Rect::from_center_size(
                pos2(d.parent.x + d.parent.w / 2.0, d.at),
                vec2(d.parent.w, DIVIDER_HIT),
            ),
        };
        let resp = ui.interact(
            strip,
            ui.scope_id().with(("divider", d.path.clone())),
            Sense::DRAG,
        );
        if resp.hovered() || resp.dragged_primary() {
            ui.ctx().set_cursor_icon(match d.axis {
                SplitAxis::Horizontal => CursorIcon::ResizeColumn,
                SplitAxis::Vertical => CursorIcon::ResizeRow,
            });
        }
        if let (true, Some(p)) = (resp.dragged_primary(), resp.interact_pointer_pos()) {
            let ratio = match d.axis {
                SplitAxis::Horizontal => (p.x - d.parent.x) / d.parent.w.max(1.0),
                SplitAxis::Vertical => (p.y - d.parent.y) / d.parent.h.max(1.0),
            };
            out.push(Sent::Engine(Command::SetRatio(d.path, ratio)));
        }
    }
}

/// What opens here: every format named, the ways to add books, and recent ones.
fn empty_state(
    ui: &mut Ui,
    rect: Rect,
    pane: PaneId,
    (t, recent): (&Tokens, &[(BookId, String)]),
    out: &mut Commands,
) {
    // Lifted to stay centred with the recent books under it.
    let lift = if recent.is_empty() { 0.0 } else { 56.0 };
    let c = rect.center() - vec2(0.0, lift);
    let icon = Rect::from_center_size(c - vec2(0.0, 22.0), vec2(28.0, 28.0));
    Icon::Book.paint(ui, icon, t.muted);
    let painter = ui.painter();
    painter.text(
        c + vec2(0.0, 12.0),
        egui::Align2::CENTER_CENTER,
        "Open a book",
        theme::medium(14.0),
        t.ink,
    );
    let hint = "Drop a PDF, EPUB, Markdown or text file here";
    painter.text(
        c + vec2(0.0, 32.0),
        egui::Align2::CENTER_CENTER,
        hint,
        egui::FontId::proportional(12.0),
        t.muted,
    );
    let button = shared::primary_button(ui, Some(Icon::Plus), "Add books", t.accent, t);
    let size = vec2(132.0, 34.0);
    let at = Rect::from_center_size(c + vec2(0.0, 68.0), size);
    let button = ui.put(at, button.min_size(size));
    // One menu per pane: two empty panes must not share a popover.
    let id = egui::Id::unique((add::ADD_MENU, pane));
    let here = add::Here {
        model: None,
        at: None,
    };
    add::menu(&button, id, here, t, out);
    if recent.is_empty() {
        return;
    }
    let width = (rect.width() - 48.0).clamp(120.0, 280.0);
    let left = c.x - width / 2.0;
    let mut y = c.y + 112.0;
    let small = theme::medium(t.text_small);
    let heading = pos2(left + 8.0, y);
    ui.painter()
        .text(heading, egui::Align2::LEFT_CENTER, "Recent", small, t.muted);
    y += 12.0;
    for (book, title) in recent {
        let row = Rect::from_min_size(pos2(left, y), vec2(width, 30.0));
        if recent_row(ui, row, (*book, title), t) {
            out.push(Sent::Engine(Command::PlaceBook {
                book: *book,
                pane: Some(pane),
                placement: Placement::Into,
            }));
        }
        y += 30.0;
    }
}

/// A recent book's row: its title, cut to fit; true when clicked.
fn recent_row(ui: &mut Ui, row: Rect, (book, title): (BookId, &str), t: &Tokens) -> bool {
    let r = ui.interact(row, ui.scope_id().with(("recent", book)), Sense::click());
    // Named as a reopen, so it never collides with the library's row.
    let name = format!("Reopen {title}");
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    let painter = ui.painter();
    if r.hovered() {
        painter.rect_filled(row, t.radius, t.hover);
    }
    let ink = if r.hovered() { t.ink } else { t.muted };
    let font = egui::FontId::proportional(t.text);
    let mut job = egui::text::LayoutJob::simple_singleline(title.to_owned(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(row.width() - 16.0);
    let galley = painter.layout_job(job);
    let at = pos2(row.left() + 8.0, row.center().y - galley.size().y / 2.0);
    painter.galley(at, galley, ink);
    r.clicked()
}
