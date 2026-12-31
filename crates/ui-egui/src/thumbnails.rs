//! The thumbnail grid: small pages that follow the reader, two or three across.

mod grid;
mod picks;
mod study;

use std::ops::Range;

use egui::emath::GuiRounding as _;
use egui::style::ScrollAnimation;
use egui::{
    Align, Align2, CornerRadius, FontId, Id, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
    pos2, vec2,
};
use mareader_session::{DocId, Document, PageKey, Part, Scale};
use mareader_workspace::PaneId;

use mareader_appearance::{OverlayPattern, PageTone};
use mareader_pdf::Bounds;

use crate::documents::Reading;
use crate::gpu::{Anchor, PagesCallback, Quad};
use crate::motion;
use crate::pages::Lookup;
use crate::pdf_view::{PageLook, Sinks, Urgency, keep_pictures, paint_page};
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent};
pub use grid::CELL_W;
use grid::{BAND, Grid, fitted, shown_pages, spread_align};
use mareader_engine::command::Command;
use mareader_engine::study_mode::Stand;
pub use picks::Offer;
use picks::Picks;
pub use study::StudyMarks;

/// Rows drawn ahead each way, so a scroll finds them ready.
const ROW_BUFFER: usize = 2;
/// After the reader scrolls or clicks the grid, following waits this long.
pub const GRACE: f64 = 1.2;

/// What the grid remembers between frames.
#[derive(Debug, Default, Clone)]
pub struct ThumbState {
    /// The pane, document and active page span last brought into view.
    followed: Option<(PaneId, DocId, usize, usize)>,
    /// When the reader last drove the grid by hand.
    driven_at: Option<f64>,
    /// Frames left to repeat a snap; a new area clamps its first one.
    snaps: u8,
    /// Pages picked to act on together.
    picks: Picks,
    /// What the page AI can do with them.
    offer: Offer,
    /// The reading pane's study, marked on its pages.
    study: StudyMarks,
    /// The own pages its page AI writes now, first and last.
    writing: Vec<(usize, usize)>,
}

impl ThumbState {
    /// The pages picked, in reading order.
    pub fn picked(&self) -> Vec<usize> {
        self.picks.pages()
    }

    /// Lets go of the picked pages; false if none was picked.
    pub fn clear_picks(&mut self) -> bool {
        self.picks.clear()
    }

    pub fn set_offer(&mut self, offer: Offer) {
        self.offer = offer;
    }

    pub fn set_study(&mut self, study: StudyMarks) {
        self.study = study;
    }

    pub fn set_writing(&mut self, writing: Vec<(usize, usize)>) {
        self.writing = writing;
    }

    /// Whether the AI writes for `page` now: its study cards, or its page AI
    /// over own page `own`.
    fn ai_writes(&self, page: usize, own: usize) -> bool {
        let pages = self.writing.iter().any(|&(a, b)| (a..=b).contains(&own));
        pages || self.study.stand(page) == Stand::Writing
    }

    /// No book to show: picks and the book they held let go.
    pub fn forget_book(&mut self) {
        self.picks = Picks::default();
    }
}

pub fn show(
    ui: &mut Ui,
    (reading, page_look): (&Reading, PageLook),
    io: Sinks<'_>,
    state: &mut ThumbState,
    recentre: bool,
    out: &mut Commands,
) {
    let Sinks {
        pages,
        demand,
        pass,
        ..
    } = io;
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let panel = ui.max_rect();
    let sizes = reading.document.page_sizes();
    let count = sizes.len();
    let size = |page: usize| {
        sizes
            .get(page)
            .map_or((612.0, 792.0), |s| (s.width, s.height))
    };
    let first = sizes.first().map(|s| (s.width, s.height));
    let (offset, rtl, spread) = spread_align(reading);
    let grid = Grid::new(panel.width(), first, count, (offset, rtl), spread);
    let ppp = ctx.pixels_per_point();
    let key = |page: usize| {
        let (w, h) = size(page);
        let shown = fitted(Rect::from_min_size(pos2(0.0, 0.0), grid.cell), (w, h));
        PageKey {
            doc: reading.doc,
            page,
            scale: Scale::covering(shown.width() / w * ppp),
            part: Part::Whole,
            clear: false,
        }
    };
    if ui.rect_contains_pointer(panel) {
        let (wheel, down) = ctx.input(|i| (i.smooth_scroll_delta, i.pointer.any_down()));
        if wheel != Vec2::ZERO || down {
            state.driven_at = Some(now);
        }
    }
    let active = shown_pages(reading, count);
    let goal = follow(state, reading, &active, recentre, now, &ctx);
    let reflow = reading.document.is_reflowable();
    let tones = thumb_tokens(
        Tokens::get(&ctx),
        reflow,
        reading.document.is_pdf(),
        page_look,
    );
    let t = tones.t;
    state.picks.follow(reading);
    if state.picks.active() {
        picks::bar(ui, &mut state.picks, count, &t);
    }
    ScrollArea::vertical()
        .id_salt(("thumbs", reading.pane))
        .auto_shrink(false)
        .show_viewport(ui, |ui, viewport| {
            ui.set_min_size(vec2(panel.width(), grid.height()));
            let origin = ui.max_rect().min.to_vec2();
            if let Some((animation, span)) = goal.zip(grid.span(active.clone())) {
                let target = span.translate(origin);
                ui.scroll_to_rect_animation(target, Some(Align::Center), animation);
            }
            let shown = grid.rows(viewport.top(), viewport.bottom());
            let mut quads = Vec::new();
            let mut picked = Vec::new();
            for page in grid.pages(shown.clone(), count) {
                let cell = grid.cell(page).translate(origin);
                let boxed = Rect::from_min_size(cell.min, grid.cell);
                let rect = fitted(boxed, size(page)).round_to_pixels(ppp);
                let look = pages.lookup(key(page));
                if !matches!(look, Lookup::Sharp(_) | Lookup::Failed) {
                    demand.push((Urgency::Thumbnail, key(page).into()));
                }
                paint_thumb(
                    ui,
                    (&reading.document, page),
                    (rect, size(page).0),
                    look,
                    &tones,
                    &mut quads,
                );
                let on = active.contains(&page);
                let r = ui.interact(
                    cell,
                    Id::unique(("thumb", reading.pane, page)),
                    Sense::click(),
                );
                let label = format!("Page {}", page + 1);
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &label));
                let held = picks::long_press(ui, &r, page, &mut state.picks);
                if r.clicked() && !held && !picks::click(ui, page, &mut state.picks) {
                    out.push(Sent::Engine(Command::GoTo {
                        pane: reading.pane,
                        page,
                    }));
                }
                let pane = reading.pane;
                let picked_here = state.picks.contains(page);
                let menu_w = if picked_here {
                    crate::shared::GROUPED_MENU_W
                } else {
                    crate::shared::MENU_W
                };
                // A comic's pages are pictures: right-clicking offers nothing.
                if !reading.document.is_comic() {
                    crate::shared::context_menu_sized(&r, menu_w, |ui| match picked_here {
                        true => picks::picks_menu(
                            ui,
                            (pane, &state.offer),
                            &mut state.picks,
                            count,
                            &t,
                            out,
                        ),
                        false => picks::page_menu(ui, pane, page, &mut state.picks, out),
                    });
                }
                let chosen = state.picks.contains(page);
                picked.push((rect, page, chosen));
                decorate(ui, (rect, cell), page, (on, chosen), r.hovered(), &t);
            }
            if let (Some(pass), false) = (pass, quads.is_empty()) {
                ui.painter()
                    .add(PagesCallback::shape(pass.clone(), ui.clip_rect(), quads));
            }
            // Over the pages, which draw last: study's marks, the glow, a tick.
            for (rect, page, chosen) in picked {
                let marks = &state.study;
                study::over(ui, rect, (marks.stand(page), marks.faces(page)), &t);
                let own = reading.document.to_base(page);
                let id = Id::unique(("thumb-glow", reading.pane, page));
                glow(ui, (rect, id), state.ai_writes(page, own), &t);
                if chosen {
                    tick(ui, rect, &t);
                }
            }
            // Rows just off screen render too, after what's on screen.
            let ahead = shown.end..(shown.end + ROW_BUFFER).min(grid.rows);
            let behind = shown.start.saturating_sub(ROW_BUFFER)..shown.start;
            for row in behind.chain(ahead) {
                for page in grid.pages(row..row + 1, count) {
                    if !pages.touch(key(page)) {
                        demand.push((Urgency::Prefetch, key(page).into()));
                    }
                }
            }
        });
    state.picks.settle(reading);
}

struct ThumbTones {
    t: Tokens,
    fixed: Tokens,
    reflow: bool,
    picture: PageTone,
    emoji: PageTone,
}

fn thumb_tokens(mut t: Tokens, reflow: bool, pdf: bool, look: PageLook) -> ThumbTones {
    t.page.overlay = OverlayPattern::NONE;
    t.page.backdrop = false;
    let mut fixed = t;
    let (mut picture, mut emoji) = (PageTone::NONE, PageTone::NONE);
    if reflow || look.pdf_direct(pdf) {
        let mut text = t.book.inked(look.ink);
        text.overlay = OverlayPattern::NONE;
        text.backdrop = false;
        if reflow {
            let themed = t.page.for_pictures(&text);
            let pick = |on: bool| if on { themed } else { PageTone::NONE };
            (picture, emoji) = (pick(look.theme_pictures), pick(look.theme_emojis));
            fixed.page = picture;
        }
        t.page = text;
    }
    ThumbTones {
        t,
        fixed,
        reflow,
        picture,
        emoji,
    }
}

/// One page drawn small at `rect` in look `t`, as the grid draws it.
pub(crate) fn small(
    ui: &Ui,
    (document, page): (&Document, usize),
    (rect, width): (Rect, f32),
    (look, t, page_look): (Lookup, Tokens, PageLook),
) -> Vec<Quad> {
    let tones = thumb_tokens(t, document.is_reflowable(), document.is_pdf(), page_look);
    let mut quads = Vec::new();
    paint_thumb(
        ui,
        (document, page),
        (rect, width),
        look,
        &tones,
        &mut quads,
    );
    quads
}

fn paint_thumb(
    ui: &Ui,
    (document, page): (&Document, usize),
    (rect, width): (Rect, f32),
    look: Lookup,
    tones: &ThumbTones,
    quads: &mut Vec<Quad>,
) {
    let anchor = Anchor::page(rect, width);
    let square = (ui.clip_rect(), 0.0);
    let fixed_page = document.is_fixed_page(page);
    let page_t = if fixed_page { &tones.fixed } else { &tones.t };
    let first = quads.len();
    paint_page(
        ui,
        ((rect, ui.clip_rect()), anchor, square),
        look,
        (page_t, true),
        quads,
    );
    if tones.reflow && !fixed_page {
        let k = rect.width() / width.max(1.0);
        let to_screen = |b: Bounds| {
            Rect::from_min_max(
                rect.min + vec2(b.x0, b.y0) * k,
                rect.min + vec2(b.x1, b.y1) * k,
            )
        };
        let shown = document.pictures(page).into_iter().map(to_screen);
        keep_pictures(quads, first, shown, tones.picture);
        let emojis = document.emojis(page).into_iter().map(to_screen);
        keep_pictures(quads, first, emojis, tones.emoji);
    }
}

/// Snaps to the page on opening; glides as it moves, unless browsed.
fn follow(
    state: &mut ThumbState,
    reading: &Reading,
    active: &Range<usize>,
    recentre: bool,
    now: f64,
    ctx: &egui::Context,
) -> Option<ScrollAnimation> {
    let here = (reading.pane, reading.doc, active.start, active.end);
    let moved_away = state
        .followed
        .is_none_or(|(pane, doc, _, _)| (pane, doc) != (here.0, here.1));
    if recentre || moved_away {
        state.snaps = 2;
    }
    if state.snaps > 0 {
        state.snaps -= 1;
        state.followed = Some(here);
        state.driven_at = None;
        ctx.request_repaint();
        return Some(ScrollAnimation::none());
    }
    if state.followed == Some(here) {
        return None;
    }
    // A reader browsing the grid keeps it where they left it.
    if let Some(at) = state.driven_at {
        let left = GRACE - (now - at);
        if left > 0.0 {
            ctx.request_repaint_after_secs(left as f32);
            return None;
        }
    }
    state.followed = Some(here);
    Some(motion::jump(ctx))
}

/// The number band, and the accent ring of the reading or a picked page.
fn decorate(
    ui: &Ui,
    (page, cell): (Rect, Rect),
    index: usize,
    (on, picked): (bool, bool),
    hovered: bool,
    t: &Tokens,
) {
    let painter = ui.painter();
    if on || picked {
        let ring = Stroke::new(2.0, t.accent);
        painter.rect_stroke(
            page.expand(3.0),
            CornerRadius::same(4),
            ring,
            StrokeKind::Middle,
        );
    } else if hovered {
        let ring = Stroke::new(1.0, t.muted.gamma_multiply(0.6));
        painter.rect_stroke(
            page.expand(2.0),
            CornerRadius::same(3),
            ring,
            StrokeKind::Middle,
        );
    }
    let centre = pos2(cell.center().x, cell.bottom() - BAND / 2.0 + 2.0);
    let font = FontId::proportional(t.text_small);
    let number = (index + 1).to_string();
    // The ring marks the page; its number just takes the accent.
    if on {
        let font = crate::theme::medium(t.text_small);
        painter.text(centre, Align2::CENTER_CENTER, number, font, t.accent);
    } else {
        painter.text(centre, Align2::CENTER_CENTER, number, font, t.muted);
    }
}

/// The AI's glow round a page it writes for, fading out once it is done.
fn glow(ui: &Ui, (page, id): (Rect, Id), working: bool, t: &Tokens) {
    let ctx = ui.ctx();
    if let Some(glow) = crate::glow::state(ctx, id, working) {
        crate::glow::paint(ctx, ui.painter(), t, page, 0.0, glow);
    }
}

/// A picked page's wash and the tick in its corner.
fn tick(ui: &Ui, page: Rect, t: &Tokens) {
    let painter = ui.painter();
    painter.rect_filled(page, CornerRadius::ZERO, t.accent.gamma_multiply(0.12));
    let centre = pos2(page.right() - 10.0, page.top() + 10.0);
    painter.circle_filled(centre, 8.0, t.accent);
    let mark = [
        centre + vec2(-3.5, 0.2),
        centre + vec2(-1.0, 2.8),
        centre + vec2(3.8, -2.6),
    ];
    let ink = Stroke::new(1.6, egui::Color32::WHITE);
    painter.line(mark.to_vec(), ink);
}

#[cfg(test)]
mod tests {
    use super::grid::{GAP, PAD};
    use super::*;

    #[test]
    fn two_columns_fit_the_rail_and_rows_follow_the_first_page() {
        let span = 2.0 * CELL_W + GAP;
        assert!(span + 2.0 * PAD <= crate::sidebar::WIDTH);
        let grid = Grid::new(
            crate::sidebar::WIDTH,
            Some((612.0, 792.0)),
            5,
            (0, false),
            false,
        );
        assert_eq!(grid.columns, 2);
        assert_eq!(grid.rows, 3);
        assert_eq!(grid.cell.y, (CELL_W * 792.0 / 612.0).round());
        // Page 3 starts the second row, in the first column.
        let (p0, p2, p3) = (grid.cell(0), grid.cell(2), grid.cell(3));
        assert_eq!(p2.left(), p0.left());
        assert_eq!(p2.top() - p0.top(), grid.pitch);
        assert_eq!(p3.left() - p0.left(), CELL_W + GAP);
    }

    #[test]
    fn a_window_of_rows_covers_the_band_and_stops_at_the_end() {
        let grid = Grid::new(288.0, Some((100.0, 100.0)), 10, (0, false), false);
        assert_eq!(grid.rows(0.0, grid.pitch * 0.5), 0..2);
        assert_eq!(
            grid.rows(grid.pitch * 2.0 + PAD, grid.pitch * 2.5 + PAD),
            2..4
        );
        assert_eq!(grid.rows(0.0, 1e6), 0..5);
        assert_eq!(grid.rows(1e6, 2e6), 5..5);
    }

    #[test]
    fn a_landscape_page_fits_inside_a_portrait_box() {
        let boxed = Rect::from_min_size(pos2(0.0, 0.0), vec2(120.0, 155.0));
        let r = fitted(boxed, (792.0, 612.0));
        assert!((r.width() - 120.0).abs() < 0.01);
        assert!(r.height() < 155.0);
        assert_eq!(r.center(), boxed.center());
    }
}
