//! Pinned single- and multi-book reading sessions at the front of Library.

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Color32, FontId, Id, Rect, Sense, Shape, Stroke, StrokeKind, TextFormat, Ui, Vec2, pos2, vec2,
};
use mareader_engine::command::Command;
use mareader_engine::history::{PaneSlot, ReaderSession};
use mareader_library::{Book, Library};
use mareader_workspace::{Bounds, PaneId, PaneTree};

use super::{
    A4, Cx, ROW_GAP, ROW_H, ROW_INSET, backing, card_ring, cover, face, hatch, line, ribbon,
};
use crate::icons::Icon;
use crate::shared::{self, engine};
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};

/// `PaneTree::layout` rounds to whole points, so it runs on a square this large
/// and the result is divided back down to the unit square.
const LAYOUT_SCALE: f32 = 4096.0;

/// Space the Recent block leaves around its cards in the grid.
const BLOCK_PAD: f32 = 12.0;

/// What the group says above itself.
pub(super) const LEGEND: &str = "RECENT";

/// How far the block's top edge stands above its first row in the list.
const LEGEND_ROOM: f32 = 15.0;

/// Top margin of a scroll while pinned sessions show: room for the word.
pub(super) const BLOCK_TOP: i8 = 34;

/// A scroll's margin, given room for the group's word above its edge.
pub(super) fn raised(room: egui::Margin) -> egui::Margin {
    egui::Margin {
        top: room.top.max(BLOCK_TOP),
        ..room
    }
}

/// Inset of the Recent block from the list rows' sides.
const LIST_INSET: f32 = 4.0;

/// One pane of a pinned session: its rectangle on the unit square and its book, if any.
pub(super) struct PaneCell<'a> {
    pub rect: Rect,
    pub book: Option<&'a Book>,
}

/// One valid pinned recent reading session resolved against `Library`.
pub(super) struct Pinned<'a> {
    pub index: usize,
    /// Every pane of the session in tree order, empty panes included.
    pub panes: Vec<PaneCell<'a>>,
    pub title: String,
    pub detail: String,
    pub badge: Option<String>,
}

/// Resolves up to `limit` valid recent reading sessions for the Library view.
pub(super) fn collect<'a>(
    model: &'a Library,
    sessions: &[ReaderSession],
    limit: u8,
) -> Vec<Pinned<'a>> {
    let cap = usize::from(limit);
    if cap == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(cap);
    for (index, session) in sessions.iter().enumerate() {
        if out.len() >= cap {
            break;
        }
        let books: Vec<&Book> = session
            .panes
            .iter()
            .filter_map(|slot| resolve(model, slot))
            .collect();
        if books.is_empty() {
            continue;
        }
        let panes = pane_cells(model, session);
        let (title, detail, badge) = describe(model, &books, panes.len());
        out.push(Pinned {
            index,
            panes,
            title,
            detail,
            badge,
        });
    }
    out
}

/// The book a slot holds, found by id, then by path.
fn resolve<'a>(model: &'a Library, slot: &PaneSlot) -> Option<&'a Book> {
    slot.doc
        .book
        .and_then(|id| model.book(id))
        .or_else(|| model.book_at(&slot.doc.path).and_then(|id| model.book(id)))
        .filter(|b| !b.missing())
}

/// Each pane's rectangle on the unit square, in tree order.
fn unit_rects(tree: &PaneTree) -> Vec<(PaneId, Rect)> {
    let s = LAYOUT_SCALE;
    tree.layout(Bounds::new(0.0, 0.0, s, s))
        .into_iter()
        .map(|(id, b)| {
            let rect = Rect::from_min_size(pos2(b.x / s, b.y / s), vec2(b.w / s, b.h / s));
            (id, rect)
        })
        .collect()
}

/// Every pane of `session` as a unit-square rectangle, with the book it holds.
fn pane_cells<'a>(model: &'a Library, session: &ReaderSession) -> Vec<PaneCell<'a>> {
    unit_rects(&session.tree)
        .into_iter()
        .map(|(id, rect)| {
            let book = session
                .panes
                .iter()
                .find(|slot| slot.pane == id)
                .and_then(|slot| resolve(model, slot));
            PaneCell { rect, book }
        })
        .collect()
}

/// The book a session shows full-face: its only pane, when that pane holds one.
fn solo<'a>(pinned: &Pinned<'a>) -> Option<&'a Book> {
    match pinned.panes.as_slice() {
        [only] => only.book,
        _ => None,
    }
}

fn describe(model: &Library, books: &[&Book], panes: usize) -> (String, String, Option<String>) {
    if let Some(book) = books.first().filter(|_| panes <= 1) {
        let place = model
            .position(book.id)
            .and_then(|p| (p.pages > 0).then(|| format!("Page {} of {}", p.page + 1, p.pages)));
        let author = book
            .author
            .value
            .as_deref()
            .map(str::trim)
            .filter(|a| !a.is_empty());
        let detail = match (place, author) {
            (Some(p), _) => p,
            (None, Some(a)) => a.to_owned(),
            (None, None) => String::new(),
        };
        return (book.title.value.clone(), detail, None);
    }
    let names: Vec<&str> = books.iter().map(|b| b.title.value.as_str()).collect();
    let title = names.join(" · ");
    let badge = format!("{panes} panes");
    (title, String::new(), Some(badge))
}

fn hit(ui: &mut Ui, rect: Rect, pinned: &Pinned<'_>, out: &mut Commands) -> egui::Response {
    let key = ui.scope_id().with(("recent-session", pinned.index));
    let resp = ui.interact(rect, key, Sense::click());
    let label = format!("Recent session: {}", pinned.title);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if resp.clicked() {
        out.push(Sent::Engine(Command::OpenRecentSession(pinned.index)));
    }
    shared::context_menu(&resp, |ui| menu(ui, pinned.index, out));
    resp
}

fn menu(ui: &mut Ui, index: usize, out: &mut Commands) {
    if shared::menu_row(ui, Icon::Book, "Open session", None, false).clicked() {
        out.push(Sent::Engine(Command::OpenRecentSession(index)));
        ui.close();
    }
    shared::menu_rule(ui);
    if shared::menu_row_danger(ui, Icon::Remove, "Remove from recent").clicked() {
        out.push(Sent::Engine(Command::RemoveRecentSession(index)));
        ui.close();
    }
}

/// Draws a pinned recent reading session card in the Library grid.
pub(super) fn card(ui: &mut Ui, rect: Rect, pinned: &Pinned<'_>, cx: &mut Cx<'_>) {
    let resp = hit(ui, rect, pinned, cx.out);
    let t = cx.t;
    let pad = rect.expand2(vec2(8.0, 8.0));
    let multi = pinned.panes.len() > 1;
    let hovered = resp.hovered();
    backing(ui, pad, t.radius_lg, (multi && hovered, false, false), t);
    card_ring(&resp, t);
    let bounds = Rect::from_min_size(rect.min, vec2(rect.width(), rect.width() * A4));
    if let Some(book) = solo(pinned) {
        let lift_id = Id::unique(("recent-lift", pinned.index));
        let lift = engine::follow_bool(ui.ctx(), lift_id, hovered, 0.12);
        let look = face::Look {
            fit: Some(cx.fit),
            fade: 1.0,
            lift,
            top_left: false,
        };
        let shown = bounds.translate(vec2(0.0, -3.0 * lift));
        let face_at = face::paint(ui, shown, book, (cx.covers, t), look);
        let done = cx.model.position(book.id).and_then(|p| p.fraction());
        if let Some(done) = done.filter(|d| *d > 0.0) {
            ribbon::ribbon(ui.painter(), face_at, done, t, 1.0);
        }
    } else {
        session_plate(ui, bounds, &pinned.panes, cx);
    }
    if let Some(badge) = &pinned.badge {
        paint_badge(ui, bounds, badge, t);
    }
    let p = ui.painter();
    let width = rect.width();
    let mut y = bounds.bottom() + 8.0;
    y += line(
        p,
        &pinned.title,
        theme::medium(13.0),
        t.ink,
        (rect.left(), y),
        width,
    );
    line(
        p,
        &pinned.detail,
        FontId::proportional(12.0),
        t.muted,
        (rect.left(), y + 1.0),
        width,
    );
}

/// Fill of the Recent block behind pinned sessions: a wash of the look's
/// accent over the paper, so the group reads as a group, not a grey smudge.
fn block_fill(t: &Tokens) -> Color32 {
    let wash = if t.dark { 0.30 } else { 0.18 };
    t.paper.lerp_to_gamma(t.accent, wash)
}

/// The block's hairline: the look's line, warmed towards its accent.
fn edge(t: &Tokens) -> Color32 {
    t.line.lerp_to_gamma(t.accent, 0.45)
}

/// The Recent block's shape: a rounded fill with a hairline edge.
pub(super) fn block_shape(rect: Rect, radius: f32, t: &Tokens) -> Shape {
    Shape::Vec(vec![
        Shape::rect_filled(rect, radius, block_fill(t)),
        Shape::rect_stroke(rect, radius, Stroke::new(1.0, edge(t)), StrokeKind::Inside),
    ])
}

/// The group's word, its middle on the block's top edge.
///
/// The page's paper is laid under the word, so the hairline stops at it and
/// starts again on the other side, as a group's name interrupts its frame.
pub(super) fn label(ui: &Ui, rect: Rect, t: &Tokens) {
    let p = ui.painter();
    let word = p.layout_no_wrap(LEGEND.to_owned(), theme::medium(10.0), t.ink);
    let at = word_rect(rect, word.size());
    p.rect_filled(at.expand2(vec2(5.0, 1.0)), 0.0, t.paper);
    p.galley(at.min, word, t.ink);
}

/// Where the group's word sits: over the block's edge, half in, half out.
fn word_rect(block: Rect, size: Vec2) -> Rect {
    let at = pos2(block.left() + BLOCK_PAD + 2.0, block.top() - size.y / 2.0);
    Rect::from_min_size(at, size)
}

/// The Recent block in the grid, one rect per row the pinned cards occupy.
/// Each row's block runs from its first card to its last, with `BLOCK_PAD` around.
/// Rects are relative to the grid origin, and the row index comes with each.
pub(super) fn grid_block(count: usize, cols: usize, pitch: Vec2, card: Vec2) -> Vec<(usize, Rect)> {
    let cols = cols.max(1);
    (0..count.div_ceil(cols))
        .map(|row| {
            let n = (count - row * cols).min(cols);
            let top = row as f32 * pitch.y - BLOCK_PAD;
            let right = (n - 1) as f32 * pitch.x + card.x + BLOCK_PAD;
            let bottom = top + card.y + 2.0 * BLOCK_PAD;
            let rect = Rect::from_min_max(pos2(-BLOCK_PAD, top), pos2(right, bottom));
            (row, rect)
        })
        .collect()
}

/// The Recent block in the list, from the first visible pinned row `first`.
/// It covers all `count` pinned rows, which start `first.0` rows above `first.1`.
pub(super) fn list_block(first: (usize, Rect), count: usize) -> Rect {
    let (k, row) = first;
    let top = row.top() - k as f32 * ROW_H;
    Rect::from_min_max(
        pos2(row.left() + LIST_INSET, top - LEGEND_ROOM),
        pos2(
            row.right() - LIST_INSET,
            top + count as f32 * ROW_H - ROW_GAP.y,
        ),
    )
}

/// The session's pane layout as the plate: each pane's rectangle, filled by its cover.
fn session_plate(ui: &Ui, bounds: Rect, panes: &[PaneCell<'_>], cx: &mut Cx<'_>) {
    let t = cx.t;
    let radius = t.radius.min(6.0);
    ui.painter().rect_filled(bounds, radius, t.hover);
    let edge = Stroke::new(1.0, t.line);
    ui.painter()
        .rect_stroke(bounds, radius, edge, StrokeKind::Inside);
    let pad = (bounds.width() * 0.07).max(2.0);
    let inner = bounds.shrink(pad);
    for pane in panes {
        let min = inner.min + pane.rect.min.to_vec2() * inner.size();
        let max = inner.min + pane.rect.max.to_vec2() * inner.size();
        let at = Rect::from_min_max(min, max).shrink(pad / 2.0);
        match pane.book {
            Some(book) => {
                let look = face::Look {
                    fit: None,
                    fade: 1.0,
                    lift: 0.0,
                    top_left: true,
                };
                face::paint(ui, at, book, (cx.covers, t), look);
            }
            None => {
                ui.painter().rect_filled(at, 3.0, t.surface);
                hatch(ui.painter(), at, t);
            }
        }
    }
}

fn paint_badge(ui: &Ui, bounds: Rect, text: &str, t: &Tokens) {
    let p = ui.painter();
    let galley = p.layout_no_wrap(text.to_owned(), theme::medium(10.5), t.ink);
    let size = galley.size() + vec2(10.0, 4.0);
    let chip = Rect::from_min_size(
        pos2(bounds.right() - size.x - 8.0, bounds.top() + 8.0),
        size,
    );
    p.rect_filled(chip, chip.height() / 2.0, t.surface);
    p.rect_stroke(
        chip,
        chip.height() / 2.0,
        Stroke::new(1.0, t.line),
        StrokeKind::Inside,
    );
    p.galley(chip.min + vec2(5.0, 2.0), galley, t.ink);
}

/// Draws a pinned recent reading session row in the Library list.
pub(super) fn row(ui: &mut Ui, pinned: &Pinned<'_>, cx: &mut Cx<'_>) -> Rect {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let resp = hit(ui, rect, pinned, cx.out);
    let t = cx.t;
    backing(
        ui,
        rect.shrink2(ROW_GAP),
        t.radius,
        (resp.hovered(), false, false),
        t,
    );
    let thumb = Rect::from_center_size(
        pos2(rect.left() + ROW_INSET + 17.0, rect.center().y),
        vec2(34.0, 34.0 * A4),
    );
    if let Some(book) = solo(pinned) {
        cover(ui, thumb, book, cx, 1.0, true);
    } else {
        session_plate(ui, thumb, &pinned.panes, cx);
    }
    let p = ui.painter();
    let right = rect.right() - ROW_INSET;
    if let Some(tag) = pinned.badge.as_deref() {
        let g_tag = p.layout_no_wrap(tag.to_owned(), FontId::proportional(12.0), t.muted);
        let tag_at = pos2(
            right - g_tag.size().x,
            rect.center().y - g_tag.size().y / 2.0,
        );
        p.galley(tag_at, g_tag, t.muted);
    }

    let x = thumb.right() + 14.0;
    let wide = (right - x - 96.0).max(40.0);
    let trunc = |s: &str, font: FontId, color: egui::Color32| {
        let mut job = LayoutJob::single_section(s.to_owned(), TextFormat::simple(font, color));
        job.wrap = TextWrapping::truncate_at_width(wide);
        p.layout_job(job)
    };
    let g_title = trunc(&pinned.title, theme::medium(14.0), t.ink);
    p.galley(
        pos2(x, rect.center().y - 9.0 - g_title.size().y / 2.0),
        g_title,
        t.ink,
    );
    let g_sub = trunc(&pinned.detail, FontId::proportional(12.0), t.muted);
    p.galley(
        pos2(x, rect.center().y + 10.0 - g_sub.size().y / 2.0),
        g_sub,
        t.muted,
    );
    p.hline(
        rect.x_range().shrink(ROW_INSET),
        rect.bottom(),
        Stroke::new(1.0, t.line),
    );
    rect
}

#[cfg(test)]
mod tests {
    use super::*;
    use mareader_workspace::{Side, SplitAxis};

    const TOL: f32 = 0.002;

    fn area() -> Bounds {
        Bounds::new(0.0, 0.0, 1200.0, 1600.0)
    }

    /// `(id, [x, y, w, h])` of each pane on the unit square, in tree order.
    fn unit(tree: &PaneTree) -> Vec<(u64, [f32; 4])> {
        unit_rects(tree)
            .into_iter()
            .map(|(id, r)| (id.0, [r.min.x, r.min.y, r.width(), r.height()]))
            .collect()
    }

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() <= TOL)
    }

    fn assert_layout(got: Vec<(u64, [f32; 4])>, want: &[(u64, [f32; 4])]) {
        assert_eq!(got.len(), want.len(), "pane count: {got:?}");
        for ((gid, grect), (wid, wrect)) in got.iter().zip(want) {
            assert_eq!(gid, wid, "pane order: {got:?}");
            assert!(
                close(*grect, *wrect),
                "pane {wid}: got {grect:?}, want {wrect:?}"
            );
        }
    }

    #[test]
    fn two_stacked_panes_split_the_height() {
        let mut tree = PaneTree::new();
        tree.split(PaneId(1), SplitAxis::Vertical, Side::After, area())
            .unwrap();
        assert_layout(
            unit(&tree),
            &[(1, [0.0, 0.0, 1.0, 0.5]), (2, [0.0, 0.5, 1.0, 0.5])],
        );
    }

    #[test]
    fn two_side_by_side_panes_split_the_width() {
        let mut tree = PaneTree::new();
        tree.split(PaneId(1), SplitAxis::Horizontal, Side::After, area())
            .unwrap();
        assert_layout(
            unit(&tree),
            &[(1, [0.0, 0.0, 0.5, 1.0]), (2, [0.5, 0.0, 0.5, 1.0])],
        );
    }

    #[test]
    fn two_left_and_one_right_keeps_the_right_pane_full_height() {
        let mut tree = PaneTree::new();
        tree.split(PaneId(1), SplitAxis::Horizontal, Side::After, area())
            .unwrap();
        tree.split(PaneId(1), SplitAxis::Vertical, Side::After, area())
            .unwrap();
        assert_layout(
            unit(&tree),
            &[
                (1, [0.0, 0.0, 0.5, 0.5]),
                (3, [0.0, 0.5, 0.5, 0.5]),
                (2, [0.5, 0.0, 0.5, 1.0]),
            ],
        );
    }

    #[test]
    fn three_stacked_panes_follow_the_split_ratios() {
        let mut tree = PaneTree::new();
        tree.split(PaneId(1), SplitAxis::Vertical, Side::After, area())
            .unwrap();
        tree.split(PaneId(2), SplitAxis::Vertical, Side::After, area())
            .unwrap();
        assert_layout(
            unit(&tree),
            &[
                (1, [0.0, 0.0, 1.0, 0.5]),
                (2, [0.0, 0.5, 1.0, 0.25]),
                (3, [0.0, 0.75, 1.0, 0.25]),
            ],
        );
    }

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
    }

    fn same(a: Rect, b: Rect) -> bool {
        (a.min - b.min).length() < 0.01 && (a.max - b.max).length() < 0.01
    }

    fn pitch_and_card() -> (Vec2, Vec2) {
        // Card 100 wide, 160 tall with its caption, 20 apart.
        (vec2(120.0, 180.0), vec2(100.0, 160.0))
    }

    #[test]
    fn grid_block_is_absent_without_pinned_sessions() {
        let (pitch, card) = pitch_and_card();
        assert!(grid_block(0, 4, pitch, card).is_empty());
    }

    #[test]
    fn grid_block_wraps_a_single_card() {
        let (pitch, card) = pitch_and_card();
        let blocks = grid_block(1, 4, pitch, card);
        assert_eq!(blocks.len(), 1);
        let (row, got) = blocks[0];
        assert_eq!(row, 0);
        let want = rect(
            -BLOCK_PAD,
            -BLOCK_PAD,
            card.x + BLOCK_PAD,
            card.y + BLOCK_PAD,
        );
        assert!(same(got, want), "got {got:?}, want {want:?}");
    }

    #[test]
    fn grid_block_grows_with_each_card_in_a_row() {
        let (pitch, card) = pitch_and_card();
        let mut last = 0.0;
        for n in 1..=4 {
            let blocks = grid_block(n, 4, pitch, card);
            assert_eq!(blocks.len(), 1);
            let width = blocks[0].1.width();
            assert!(width > last, "width must grow with {n} cards");
            let want = (n - 1) as f32 * pitch.x + card.x + 2.0 * BLOCK_PAD;
            assert!((width - want).abs() < 0.01, "n={n}: {width} vs {want}");
            last = width;
        }
    }

    #[test]
    fn grid_block_splits_into_rows_when_cards_wrap() {
        let (pitch, card) = pitch_and_card();
        let blocks = grid_block(7, 5, pitch, card);
        assert_eq!(blocks.len(), 2);
        let (r0, full) = blocks[0];
        let (r1, short) = blocks[1];
        assert_eq!((r0, r1), (0, 1));
        assert!((full.width() - (4.0 * pitch.x + card.x + 2.0 * BLOCK_PAD)).abs() < 0.01);
        assert!((short.width() - (pitch.x + card.x + 2.0 * BLOCK_PAD)).abs() < 0.01);
        assert!((short.top() - (pitch.y - BLOCK_PAD)).abs() < 0.01);
    }

    #[test]
    fn the_groups_word_straddles_its_edge() {
        let block = Rect::from_min_size(pos2(20.0, 100.0), vec2(400.0, 300.0));
        let word = word_rect(block, vec2(58.0, 13.0));
        assert!(
            (word.center().y - block.top()).abs() < 0.01,
            "half over the block, half over the page: {word:?}"
        );
        assert!(word.top() < block.top() && word.bottom() > block.top());
        assert!(word.left() > block.left(), "inside the block's left corner");
    }

    #[test]
    fn list_block_covers_every_pinned_row_from_a_scrolled_view() {
        // Rows 0..3 are pinned; the view starts at row 1, so row 1 is the first seen.
        let row = Rect::from_min_size(pos2(10.0, 500.0 + ROW_H), vec2(300.0, ROW_H));
        let block = list_block((1, row), 3);
        assert!((block.top() - (500.0 - LEGEND_ROOM)).abs() < 0.01);
        assert!((block.bottom() - (500.0 + 3.0 * ROW_H - ROW_GAP.y)).abs() < 0.01);
        assert!((block.left() - (10.0 + LIST_INSET)).abs() < 0.01);
        assert!((block.right() - (310.0 - LIST_INSET)).abs() < 0.01);
    }
}
