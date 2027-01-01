//! One sidebar rail per window, docked or floating; it serves the focused pane.

use crate::shared::drag_gate::DragGate;
mod edge;
mod hover;

use egui::{
    Align, Context, CornerRadius, Id, Layout, Rect, Sense, Stroke, Ui, UiBuilder, Vec2, pos2, vec2,
};
use mareader_engine::command::Command;
use mareader_engine::library::Action;
use serde::{Deserialize, Serialize};

use crate::icons::Icon;
use crate::icons::anim::{self, Act};
use crate::motion;
use crate::platform::Platform;
use crate::shared;
use crate::shared::engine;
use crate::theme::{self, TITLE_BAR_H, Tokens};
use crate::ui_command::{Commands, Sent, UiCommand, WindowCommand};
use crate::z_order::{self, Tier};
use mareader_choreo::Ease;

/// The rail's default width; the persisted width may differ.
pub const WIDTH: f32 = 288.0;
/// The rail's slide, docked or floating, in seconds.
pub const SLIDE: f32 = 0.3;
/// How long a floating rail waits for the pointer to come back.
pub const HOVER_GRACE: f64 = 0.25;
/// The floating rail's reveal strip at the window's left edge.
pub const EDGE: f32 = 6.0;
/// How long the edge waits while the pointer is in the title bar.
pub const EDGE_DELAY: f64 = 0.5;
const SWITCHER_H: f32 = 54.0;

/// Draws a panel; false shows the placeholder. The flag: reveal the
/// reading place.
pub type PanelBody<'a> = dyn FnMut(&mut Ui, Panel, bool, &mut Commands) -> bool + 'a;

/// What the rail shows; the focused pane supplies the content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Panel {
    #[default]
    Thumbnails,
    Outline,
    Library,
    /// The book's highlights and their notes.
    Notes,
}

impl Panel {
    /// The switcher's buttons, in order.
    pub const SWITCHER: [Panel; 4] = [
        Panel::Thumbnails,
        Panel::Outline,
        Panel::Notes,
        Panel::Library,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Panel::Thumbnails => "Thumbnails",
            Panel::Outline => "Outline",
            Panel::Library => "Library",
            Panel::Notes => "Notes",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [
            Panel::Thumbnails,
            Panel::Outline,
            Panel::Library,
            Panel::Notes,
        ]
        .into_iter()
        .find(|p| p.label().eq_ignore_ascii_case(s))
    }

    fn icon(self) -> Icon {
        match self {
            Panel::Thumbnails => Icon::Thumbnails,
            Panel::Outline => Icon::Outline,
            Panel::Library => Icon::Library,
            Panel::Notes => Icon::Note,
        }
    }

    /// Placeholder copy until the panel's milestone lands.
    fn pending(self) -> &'static str {
        match self {
            Panel::Thumbnails => "Open a PDF to browse its pages here.",
            Panel::Outline => "Open a book to see its chapters here.",
            Panel::Library => "Your library as a tree, with the open tabs, arrives in M5.",
            Panel::Notes => "Open a book to see its highlights and notes here.",
        }
    }
}

/// What the rail needs from the app this frame.
pub struct RailContext {
    /// Settings → Animations → Sidebar slide; off shows end frames only.
    pub slide: bool,
    pub platform: Platform,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// The open book whose details the header offers.
    pub book: Option<mareader_library::BookId>,
    /// The title bar's hover band ends here; the edge waits above it.
    pub bar_bottom: f32,
    /// The persisted rail width, before any drag in progress.
    pub width: f32,
    /// Whether the panel switcher rides below the panel.
    pub switcher: bool,
    /// Whether this rail belongs to Space's Vocabs and Notes pages.
    pub space: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Sidebar {
    open: bool,
    /// An explicit toggle holds the rail beside the page.
    docked: bool,
    /// Keep the docked layer until its closing slide has finished.
    dock_exit: bool,
    /// An explicit close suppresses hover until the edge is left.
    hover_blocked: bool,
    /// The panel shown, kept while closed so a reopen returns to it.
    panel: Panel,
    /// Floating only: the pointer has reached the rail since it opened.
    armed: bool,
    left_at: Option<f64>,
    /// When the pointer reached the edge strip inside the title bar.
    edge_at: Option<f64>,
    /// The panel should bring the reading place into view.
    recentre: bool,
    /// Last frame's rail edge left of its open place; `None` when not drawn.
    offset: Option<f32>,
    /// The width being dragged to; the persisted width rests otherwise.
    drag_width: Option<f32>,
    /// How far the current edge drag has travelled, for click or resize.
    drag_dx: f32,
    /// The full width drawn last frame, drag included.
    full: f32,
}

impl Sidebar {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether it is taking space, including its closing slide.
    pub fn is_docked(&self) -> bool {
        self.docked || self.dock_exit
    }

    /// The rail's shift last frame, `-full` to 0; `None` if not drawn.
    pub fn offset(&self) -> Option<f32> {
        self.offset
    }

    /// The full width drawn last frame, a drag in progress included.
    pub fn drawn_width(&self) -> f32 {
        self.full
    }

    /// The width to draw at: the drag's, else the persisted one, bounded.
    fn full_width(&self, cx: &RailContext) -> f32 {
        let w = self.drag_width.unwrap_or(cx.width);
        let (lo, hi) = mareader_settings::ChromeSettings::SIDEBAR_WIDTH;
        if w.is_finite() {
            w.clamp(lo, hi)
        } else {
            WIDTH
        }
    }

    pub fn panel(&self) -> Panel {
        self.panel
    }

    /// Opens persistently on `panel`, or on the last one shown.
    pub fn open(&mut self, panel: Option<Panel>) {
        if let Some(p) = panel {
            self.recentre |= p != self.panel;
            self.panel = p;
        }
        if !self.open {
            self.recentre = true;
        }
        self.open = true;
        self.docked = true;
        self.dock_exit = false;
        self.hover_blocked = false;
        self.armed = false;
        self.left_at = None;
        self.edge_at = None;
    }

    pub fn close(&mut self) {
        self.dock_exit |= self.docked;
        self.docked = false;
        self.open = false;
        self.drag_width = None;
        self.drag_dx = 0.0;
        self.hover_blocked = true;
        self.armed = false;
        self.left_at = None;
        self.edge_at = None;
    }

    /// Shows or hides the rail; an open overlay preview collapses.
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open(None);
        }
    }

    /// How much of the rail shows, 0 to `full`, eased.
    fn slide(&self, ctx: &Context, cx: &RailContext, id: &str, full: f32) -> f32 {
        let secs = if cx.slide {
            motion::secs(ctx, SLIDE)
        } else {
            0.0
        };
        let t = engine::follow_bool_with(ctx, Id::unique(id), self.open, secs, Ease::InOut);
        (full * t).round()
    }

    /// Takes a sliding strip from the left of `ui`; returns its width.
    pub fn show_docked(
        &mut self,
        ui: &mut Ui,
        cx: &RailContext,
        body: &mut PanelBody<'_>,
        out: &mut Commands,
    ) -> f32 {
        let full = self.full_width(cx);
        self.full = full;
        let width = self.slide(ui.ctx(), cx, "sidebar-slide", full);
        self.offset = (width >= 1.0).then_some(width - full);
        if width < 1.0 {
            if self.dock_exit {
                self.dock_exit = false;
                ui.ctx().request_repaint();
            }
            return 0.0;
        }
        egui::Panel::left("sidebar")
            .exact_size(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let strip = ui.max_rect();
                // The rail keeps its width and slides out under the strip.
                let rail = Rect::from_min_size(
                    pos2(strip.right() - full, strip.top()),
                    vec2(full, strip.height()),
                );
                let mut child = ui.new_child(UiBuilder::new().max_rect(rail).id_salt("rail"));
                child.shrink_clip_rect(strip);
                self.contents(&mut child, cx, body, out);
                self.edge(ui, strip, cx, out);
            });
        width
    }

    /// Slides over the panes from the left edge; returns the width it covers.
    pub fn show_floating(
        &mut self,
        ctx: &Context,
        cx: &RailContext,
        body: &mut PanelBody<'_>,
        out: &mut Commands,
    ) -> f32 {
        let screen = ctx.content_rect();
        let full = self.full_width(cx).min(screen.width());
        self.full = full;
        let home = Rect::from_min_size(screen.min, vec2(full, screen.height()));
        self.track_hover(ctx, cx, home, screen);
        let width = self.slide(ctx, cx, "sidebar-slide", full);
        self.offset = (width >= 1.0).then_some(width - full);
        if width < 1.0 {
            return 0.0;
        }
        let rail = home.translate(vec2(width - full, 0.0));
        // egui fades new areas in by default; this rail only slides.
        z_order::area(ctx, Tier::Sidebar, Id::unique("sidebar-float"))
            .fade_in(false)
            .fixed_pos(rail.min)
            .constrain(false)
            .interactable(self.open)
            .show(ctx, |ui| {
                ui.set_min_size(rail.size());
                let t = Tokens::get(ctx);
                let shadow = egui::Shadow {
                    offset: [0, 8],
                    blur: 32,
                    spread: 0,
                    color: t.shadow,
                };
                ui.painter().add(shadow.as_shape(rail, CornerRadius::ZERO));
                let mut child = ui.new_child(UiBuilder::new().max_rect(rail).id_salt("rail"));
                child.set_clip_rect(rail);
                self.contents(&mut child, cx, body, out);
                self.edge(ui, rail, cx, out);
            });
        width
    }

    /// Header, panel and switcher, laid out in `ui.max_rect()`.
    fn contents(
        &mut self,
        ui: &mut Ui,
        cx: &RailContext,
        body: &mut PanelBody<'_>,
        out: &mut Commands,
    ) {
        let t = Tokens::get(ui.ctx());
        let rail = ui.max_rect();
        ui.painter()
            .rect_filled(rail, CornerRadius::ZERO, t.surface);
        let (header, rest) = rail.split_top_bottom_at_y(rail.top() + TITLE_BAR_H);
        let pair = match cx.switcher {
            true => rest.split_top_bottom_at_y(rest.bottom() - SWITCHER_H),
            false => (rest, rest),
        };
        let (panel, switcher) = pair;
        self.header(ui, header, cx, out);
        let recentre = std::mem::take(&mut self.recentre);
        let builder = UiBuilder::new()
            .max_rect(panel)
            .layout(Layout::top_down(Align::Min));
        let drew = ui
            .scope_builder(builder, |ui| {
                ui.shrink_clip_rect(panel);
                body(ui, self.panel, recentre, out)
            })
            .inner;
        if !drew {
            // Kept for the document still to come.
            self.recentre |= recentre;
            placeholder(ui, panel, self.panel);
        }
        if cx.switcher {
            ui.painter()
                .hline(switcher.x_range(), switcher.top(), Stroke::new(1.0, t.line));
            self.switcher(ui, switcher);
        }
    }

    fn header(&self, ui: &mut Ui, rect: Rect, cx: &RailContext, out: &mut Commands) {
        // Registered before the buttons so they win the pointer.
        let drag = ui.interact(rect, Id::unique("sidebar-drag"), Sense::CLICK | Sense::DRAG);
        if drag.double_clicked() {
            out.push(Sent::Ui(UiCommand::Window(WindowCommand::ToggleMaximize)));
        } else if drag.drag_started_primary() {
            out.push(Sent::Ui(UiCommand::Window(WindowCommand::StartDrag)));
        }
        let mut row = rect;
        row.min.x += cx.platform.leading_inset();
        row.max.x -= 8.0;
        let btn = Tokens::get(ui.ctx()).control;
        let (gap, show_details) = header_gaps(row.width(), btn, cx.book.is_some());
        let builder = UiBuilder::new()
            .max_rect(row)
            .layout(Layout::left_to_right(Align::Center));
        ui.scope_builder(builder, |ui| {
            // The docked rail belongs to title-bar hover motion.
            let _act = anim::announce(ui, Act::Hover);
            ui.spacing_mut().item_spacing.x = gap;
            let (side_icon, side_label, side_command) = if self.is_docked() {
                (
                    Icon::SidebarClose,
                    "Collapse sidebar",
                    Sent::Ui(UiCommand::CloseSidebar),
                )
            } else {
                (
                    Icon::Sidebar,
                    "Keep sidebar open",
                    Sent::Ui(UiCommand::OpenSidebar(None)),
                )
            };
            for (icon, label, enabled, command) in [
                (
                    Icon::ChevronLeft,
                    "Back",
                    cx.can_go_back,
                    Sent::Engine(Command::NavigateBack),
                ),
                (
                    Icon::ChevronRight,
                    "Forward",
                    cx.can_go_forward,
                    Sent::Engine(Command::NavigateForward),
                ),
                (side_icon, side_label, true, side_command),
            ] {
                let keys = crate::keymap::hint(ui.ctx(), cx.platform, &command);
                let r = shared::icon_button_on_press(ui, icon, label, enabled, keys.as_deref());
                if r.clicked() {
                    out.push(command);
                }
            }
            if let Some(book) = cx.book
                && show_details
            {
                // The details mark waits at the row's far end.
                let command = Sent::Engine(Command::Library(Action::AskBookDetails(book)));
                let keys = crate::keymap::hint(ui.ctx(), cx.platform, &command);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let r = shared::icon_button_on_press(
                        ui,
                        Icon::BookDetails,
                        "Book details",
                        true,
                        keys.as_deref(),
                    );
                    if r.clicked() {
                        out.push(command);
                    }
                });
            }
        });
    }

    /// The panels, each named under its icon.
    fn switcher(&mut self, ui: &mut Ui, rect: Rect) {
        let t = Tokens::get(ui.ctx());
        let _act = anim::announce(ui, Act::Click);
        let slot = rect.width() / Panel::SWITCHER.len() as f32;
        // Labels rest where the widest overflows its slot.
        let widest = Panel::SWITCHER
            .iter()
            .map(|p| {
                ui.painter()
                    .layout_no_wrap(p.label().to_owned(), theme::medium(11.0), t.ink)
                    .size()
                    .x
            })
            .max_by(f32::total_cmp)
            .unwrap_or(0.0);
        let show_label = widest <= slot - 4.0;
        for (i, panel) in Panel::SWITCHER.into_iter().enumerate() {
            let centre = pos2(rect.left() + slot * (i as f32 + 0.5), rect.center().y);
            let at = Rect::from_center_size(centre, vec2(slot - 8.0, SWITCHER_H - 10.0));
            let on = panel == self.panel;
            let label = panel.label();
            let r = ui.interact(at, Id::unique(("sidebar-switch", label)), Sense::click());
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
            if r.hovered() && !on {
                ui.painter().rect_filled(at, t.radius, t.hover);
            }
            let ink = if on {
                t.accent
            } else if r.hovered() {
                t.ink
            } else {
                t.muted
            };
            let lift = if show_label { 8.0 } else { 0.0 };
            let icon = Rect::from_center_size(at.center() - vec2(0.0, lift), Vec2::splat(16.0));
            anim::paint(ui, icon, panel.icon(), ink, label, &r);
            if show_label {
                let font = if on {
                    theme::medium(11.0)
                } else {
                    egui::FontId::proportional(11.0)
                };
                let name = at.center() + vec2(0.0, 10.0);
                ui.painter()
                    .text(name, egui::Align2::CENTER_CENTER, label, font, ink);
            }
            if r.clicked() && on {
                self.recentre = true;
            } else if r.clicked() {
                self.panel = panel;
                self.recentre = true;
            }
        }
    }
}

/// Header gaps: compress when cramped; rest the details mark on collision.
fn header_gaps(room: f32, btn: f32, has_book: bool) -> (f32, bool) {
    let gap_with = ((room - btn - 3.0 * btn) / 2.0).clamp(0.0, 4.0);
    let show_details = has_book && 4.0 * btn + 2.0 * gap_with + 4.0 <= room;
    let gap = if show_details {
        gap_with
    } else {
        ((room - 3.0 * btn) / 2.0).clamp(0.0, 4.0)
    };
    (gap, show_details)
}

/// Persists a rail width set by hand; the engine bounds it.
fn set_width(out: &mut Commands, w: f32, space: bool) {
    let path = if space {
        "chrome.space_sidebar_width"
    } else {
        "chrome.sidebar_width"
    };
    out.push(Sent::Engine(Command::SetField {
        path: path.to_owned(),
        value: format!("{w}"),
    }));
}

fn placeholder(ui: &mut Ui, rect: Rect, panel: Panel) {
    let builder = UiBuilder::new()
        .max_rect(rect)
        .layout(Layout::top_down(Align::Min));
    ui.scope_builder(builder, |ui| {
        shared::panel_empty(ui, Some(panel.icon()), panel.label(), panel.pending());
    });
}

#[cfg(test)]
mod tests {
    use super::{Panel, RailContext, Sidebar, WIDTH, header_gaps};
    use crate::platform::Platform;

    #[test]
    fn a_reopen_returns_to_the_last_panel() {
        let mut s = Sidebar::default();
        s.open(Some(Panel::Outline));
        s.toggle();
        assert!(!s.is_open());
        s.toggle();
        assert!(s.is_open());
        assert_eq!(s.panel(), Panel::Outline);
    }

    #[test]
    fn an_overlay_preview_collapses_instead_of_docking() {
        let mut s = Sidebar {
            open: true,
            ..Sidebar::default()
        };
        s.toggle();
        assert!(!s.is_open());
        assert!(!s.is_docked());
    }

    #[test]
    fn opening_or_switching_panels_asks_for_the_reading_place() {
        let mut s = Sidebar::default();
        s.open(Some(Panel::Outline));
        assert!(std::mem::take(&mut s.recentre));
        s.open(Some(Panel::Outline));
        assert!(!s.recentre);
        s.open(Some(Panel::Thumbnails));
        assert!(s.recentre);
    }

    #[test]
    fn panels_parse_from_their_labels() {
        for p in Panel::SWITCHER {
            assert_eq!(Panel::parse(&p.label().to_lowercase()), Some(p));
        }
        assert_eq!(Panel::parse("nope"), None);
    }

    #[test]
    fn the_dragged_width_wins_and_stays_bounded() {
        let rail = |width: f32| RailContext {
            slide: true,
            platform: Platform::Mac,
            can_go_back: false,
            can_go_forward: false,
            book: None,
            bar_bottom: 0.0,
            width,
            switcher: true,
            space: false,
        };
        let mut s = Sidebar::default();
        assert_eq!(s.full_width(&rail(288.0)), 288.0);
        s.drag_width = Some(500.0);
        assert_eq!(s.full_width(&rail(288.0)), 408.0);
        s.drag_width = Some(100.0);
        assert_eq!(s.full_width(&rail(288.0)), 228.0);
        s.drag_width = None;
        assert_eq!(s.full_width(&rail(f32::NAN)), WIDTH);
    }

    #[test]
    fn cramped_headers_compress_gaps_and_rest_details() {
        let (gap, show) = header_gaps(128.0, 36.0, true);
        assert!(!show);
        assert_eq!(gap, 4.0);
        let (gap, show) = header_gaps(188.0, 36.0, true);
        assert!(show);
        assert_eq!(gap, 4.0);
        let (_, show) = header_gaps(220.0, 36.0, true);
        assert!(show);
        let (_, show) = header_gaps(400.0, 36.0, false);
        assert!(!show);
        let (gap, _) = header_gaps(100.0, 36.0, true);
        assert_eq!(gap, 0.0);
    }
}
