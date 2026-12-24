//! Renders a pane's activity stack and its job controls.
//!
//! The folded ring aggregates status; hovering expands job rows. The stack
//! lifts above page bars and decks while remaining below toasts.

use std::sync::Arc;

use egui::text::{LayoutJob, TextWrapping};
use egui::{Context, FontId, Galley, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use mareader_engine::activity::{End, Key, Row, Stage, Target};
use mareader_workspace::PaneId;

use super::ring::{self, Look, Mood, SIDE};
use crate::motion;
use crate::shared::engine;
use crate::theme::Tokens;
use crate::z_order::{self, Tier};

/// The folded stack's name, and its buttons', for screen readers and tests.
pub const STACK: &str = "Activity";
pub const VIEW: &str = "View";
/// A deck's stop; organizing's says *Pause*.
pub const CANCEL: &str = "Cancel";
pub const DISMISS: &str = "Dismiss";
/// A continuous run's, when it asks whether to carry on here.
pub const CONTINUE: &str = "Continue";
/// The stack's room from the pane's side; above the page bar.
const INSET: f32 = 12.0;
const LIFT: f32 = 12.0;
/// The least room kept between the stack and the deck.
const KEEP: f32 = 2.0;
/// Room between open lines.
const GAP: f32 = 6.0;
/// How far round the stack's column the page bar's edge waits for a rest.
const COLUMN: f32 = 12.0;
/// Seconds to fan out and to fold.
const OPEN: f32 = 0.2;
/// Seconds a line takes to fade: the ledger's own outro, so every way out of
/// the stack — a line's time up, seen, dismissed, stopped — fades alike.
const FADE: f64 = mareader_engine::activity::OUTRO;

/// A button on a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    View,
    Cancel,
    Dismiss,
    Continue,
}

impl Button {
    /// Its words on `line`: a job names its own stop.
    fn label(self, line: &Line) -> &'static str {
        match self {
            Self::View => VIEW,
            Self::Cancel => line.key.stop_word(),
            Self::Dismiss => DISMISS,
            Self::Continue => CONTINUE,
        }
    }
}

/// One job's line, as the stack shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub key: Key,
    /// Whether the AI made it, which a mixed stack rings in rainbow.
    pub ai: bool,
    /// Where *View* goes once landed; only downloads carry one.
    pub target: Option<Target>,
    pub said: String,
    pub look: Look,
    pub buttons: &'static [Button],
    pub alpha: f32,
}

impl Line {
    /// `row`'s line at `now`, fading in a lingering line's last moment.
    pub fn of(row: &Row, now: f64) -> Self {
        let a = &row.activity;
        // Its ending said what it says once, when it ended; the line reads it.
        let (look, buttons): (_, &'static [Button]) = match row.end() {
            End::Going if a.asks => (going(a.stage), &[Button::Continue, Button::Cancel]),
            End::Going if a.stoppable => (going(a.stage), &[Button::Cancel]),
            End::Going => (going(a.stage), &[]),
            End::Failed => (Look::Failed, &[Button::Dismiss]),
            End::Done if a.keeps => (Look::Done, &[Button::View, Button::Dismiss]),
            End::Done => (Look::Done, &[]),
            // The reader stopped it: it says so, with nothing left to press.
            End::Stopped => (Look::Queued, &[]),
            // It ended with nothing of its own to say: it fades as it stood.
            End::Gone => (going(a.stage), &[]),
        };
        // A line on its way out has nothing left to press.
        let buttons = match row.going() {
            true => &[][..],
            false => buttons,
        };
        let alpha = row
            .left(now)
            .map_or(1.0, |left| (left / FADE).clamp(0.0, 1.0));
        Self {
            key: a.key,
            ai: a.key.kind().ai(),
            target: a.target.clone(),
            said: a.said.clone(),
            look,
            buttons,
            alpha: alpha as f32,
        }
    }
}

fn going(stage: Stage) -> Look {
    match stage {
        Stage::Queued => Look::Queued,
        Stage::Running(made) => Look::Busy(made),
        Stage::Paused(made) => Look::Paused(made),
        Stage::Failed => Look::Failed,
    }
}

/// Where a stack stands: the rect whose corner it takes, and whether that
/// pane's page bar is up.
#[derive(Clone, Copy, Debug)]
pub struct At {
    /// Names the stack across frames; a pane's, so it glides on splitting.
    pub id: Id,
    pub rect: Rect,
    pub bar: bool,
    /// Where the pane's deck drew, which the stack keeps clear of.
    pub taken: Option<Rect>,
}

/// What a frame's stack did: a button pressed, and whether it is hovered.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Out {
    pub pressed: Option<(Button, Line)>,
    pub hovered: bool,
}

/// A laid out line: its words and its full width.
struct Laid {
    galley: Arc<Galley>,
    width: f32,
}

/// The stack of `lines`, oldest first, in `at`'s corner.
pub fn show(ctx: &Context, at: At, lines: &[Line]) -> Out {
    let id = at.id;
    let hovered = ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let open = motion::slide(ctx, id.with("open"), f32::from(u8::from(hovered)), OPEN);
    let spot = spot(at.rect, at.bar, at.taken);
    let folded = glide(ctx, id, spot);
    let room = (at.rect.right() - folded.left() - INSET).max(SIDE);
    let laid: Vec<Laid> = lines.iter().map(|l| lay(ctx, l, room)).collect();
    let widths: Vec<f32> = laid.iter().map(|l| l.width).collect();
    let rects = place(folded, open, &widths);
    let bounds = rects.iter().fold(folded, |all, r| all.union(*r));
    let shown = z_order::area(ctx, Tier::PageCard, id)
        .fixed_pos(bounds.min)
        .constrain(false)
        .show(ctx, |ui| {
            let (_, resp) = ui.allocate_exact_size(bounds.size(), Sense::hover());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, STACK));
            let pressed = paint(ui, id, (lines, &laid, &rects), open);
            Out {
                pressed,
                hovered: resp.contains_pointer(),
            }
        });
    let out = shown.inner;
    ctx.data_mut(|d| d.insert_temp(id, out.hovered));
    if open > 0.0 && open < 1.0 {
        ctx.request_repaint();
    }
    stand(ctx, shown.response.rect);
    crate::hover_guard::protect(ctx, shown.response.rect, true, true);
    out
}

fn standing_id() -> Id {
    Id::unique("activity-stack-standing")
}

/// Says a stack stands at `rect` this pass, so toasts rise above it.
fn stand(ctx: &Context, rect: Rect) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let kept = d.get_temp_mut_or_default::<Vec<(u64, Rect)>>(standing_id());
        kept.retain(|(at, _)| at + 1 >= pass);
        kept.push((pass, rect));
    });
}

/// How far toasts at `stage`'s bottom right rise to clear the stacks there.
pub fn toast_lift(ctx: &Context, stage: Rect) -> f32 {
    use crate::toast::{FADE, INSET, WIDTH};
    let pass = ctx.cumulative_pass_nr();
    let kept: Vec<(u64, Rect)> = ctx.data(|d| d.get_temp(standing_id())).unwrap_or_default();
    let left = stage.right() - INSET - WIDTH;
    let under = |r: &Rect| r.right() > left;
    let rise = |r: Rect| stage.bottom() - INSET - r.top() + LIFT;
    let now = kept
        .into_iter()
        .filter(|(at, _)| at + 1 >= pass)
        .map(|(_, r)| r);
    let target = now.filter(under).map(rise).fold(0.0, f32::max);
    let time = crate::motion::secs(ctx, FADE);
    engine::follow_linear(ctx, Id::unique("toast-over-stack"), target, time)
}

/// Whether `pos` lies on a stack standing this pass or the last. A press
/// there is the corner's, so it never counts as a click on the page under it.
pub fn over(ctx: &Context, pos: Pos2) -> bool {
    let pass = ctx.cumulative_pass_nr();
    let kept: Vec<(u64, Rect)> = ctx.data(|d| d.get_temp(standing_id())).unwrap_or_default();
    kept.into_iter()
        .any(|(at, r)| at + 1 >= pass && r.contains(pos))
}

/// The top of a stack overlapping this pane's lower-left column.
pub fn top(ctx: &Context, pane: Rect) -> Option<f32> {
    let pass = ctx.cumulative_pass_nr();
    let kept: Vec<(u64, Rect)> = ctx.data(|d| d.get_temp(standing_id())).unwrap_or_default();
    kept.into_iter()
        .filter(|(at, r)| {
            at + 1 >= pass
                && r.intersects(pane)
                && r.x_range()
                    .expand(COLUMN)
                    .contains(pane.left() + INSET + SIDE / 2.0)
        })
        .map(|(_, r)| r.top())
        .reduce(f32::min)
}

/// What the folded ring says of `lines`: how they stand, and how many.
/// Its colour follows the newest line: rainbow for AI work, the theme
/// colour for downloads.
pub fn tally(lines: &[Line]) -> (Mood, usize) {
    let any = |look: fn(Look) -> bool| lines.iter().any(|l| look(l.look));
    let working = any(|l| matches!(l, Look::Queued | Look::Busy(_) | Look::Paused(_)));
    let mood = if any(|l| l == Look::Failed) {
        Mood::Failed
    } else if working {
        match lines.last().is_some_and(|l| l.ai) {
            true => Mood::Working,
            false => Mood::Downloading,
        }
    } else {
        Mood::Done
    };
    (mood, lines.len())
}

/// Each line's place, oldest first: all in the corner, or fanned out
/// away from it by `open`, the newest staying.
fn place(folded: Rect, open: f32, widths: &[f32]) -> Vec<Rect> {
    let n = widths.len();
    let step = (SIDE + GAP) * open;
    let rect = |(i, full): (usize, &f32)| {
        let back = n.saturating_sub(i + 1) as f32;
        let width = SIDE + (full - SIDE) * open;
        let y = folded.top() - back * step;
        Rect::from_min_size(pos2(folded.left(), y), vec2(width, SIDE))
    };
    widths.iter().enumerate().map(rect).collect()
}

/// The lines, back to front; the button pressed, if any.
fn paint(
    ui: &mut Ui,
    id: Id,
    (lines, laid, rects): (&[Line], &[Laid], &[Rect]),
    open: f32,
) -> Option<(Button, Line)> {
    let t = Tokens::get(ui.ctx());
    let n = lines.len();
    // The folded ring fades only once every line does.
    let whole = lines.iter().map(|l| l.alpha).fold(0.0, f32::max);
    // AI lines wear a rainbow halo when downloads share the stack.
    let mixed = lines.iter().any(|l| l.ai) && lines.iter().any(|l| !l.ai);
    let mut pressed = None;
    for (i, ((line, l), rect)) in lines.iter().zip(laid).zip(rects).enumerate() {
        let newest = i + 1 == n;
        let alpha = match newest {
            true => whole + (line.alpha - whole) * open,
            false => line.alpha * open,
        };
        if alpha <= 0.0 {
            continue;
        }
        ring::paper(ui.painter(), *rect, &t, alpha);
        let cell = Rect::from_min_size(rect.min, Vec2::splat(SIDE));
        if newest && open < 1.0 {
            let folded = whole * (1.0 - open);
            ring::tally(ui.ctx(), ui.painter(), cell, tally(lines), folded);
        }
        let ring_id = id.with(("made", line.key));
        let shown = line.alpha * open;
        if shown > 0.0 {
            ring::paint(ui.ctx(), ui.painter(), (cell, ring_id), line.look, shown);
            if mixed && line.ai {
                ring::halo(ui.ctx(), ui.painter(), cell, shown * 0.5);
            }
        }
        if open > 0.0 {
            let row = (*rect, id.with(line.key));
            pressed = words(ui, row, (line, l), open * alpha).or(pressed);
        }
    }
    pressed
}

/// A fanned line's words and buttons, left to right from its ring.
fn words(
    ui: &mut Ui,
    (rect, id): (Rect, Id),
    (line, l): (&Line, &Laid),
    alpha: f32,
) -> Option<(Button, Line)> {
    let t = Tokens::get(ui.ctx());
    let size = l.galley.rect.size();
    let top = pos2(rect.left() + SIDE + 4.0, rect.center().y - size.y / 2.0);
    let mut left = top.x + size.x + 8.0;
    let mut pressed = None;
    for &button in line.buttons {
        let width = button_width(ui.ctx(), button.label(line));
        let at = Rect::from_min_max(
            pos2(left, rect.top() + 4.0),
            pos2(left + width, rect.bottom() - 4.0),
        );
        left += width + 2.0;
        if press(ui, (at, id.with(button.label(line))), (button, line), alpha) {
            pressed = Some((button, line.clone()));
        }
    }
    let painter = ui.painter_at(rect.shrink(1.0));
    painter.galley_with_override_text_color(top, l.galley.clone(), t.ink.gamma_multiply(alpha));
    let row = ui.interact(rect, id, Sense::hover());
    let said = line.said.clone();
    row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
    pressed
}

/// A quiet button in `at`; true once clicked.
fn press(ui: &mut Ui, (at, id): (Rect, Id), (button, line): (Button, &Line), alpha: f32) -> bool {
    let t = Tokens::get(ui.ctx());
    let resp = ui.interact(at, id, Sense::click());
    let label = button.label(line);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(at, at.height() / 2.0, t.hover.gamma_multiply(alpha));
    }
    let ink = match button {
        Button::View | Button::Continue => t.accent,
        Button::Cancel | Button::Dismiss => t.muted,
    }
    .gamma_multiply(alpha);
    if button == Button::Dismiss {
        cross(painter, at.center(), Stroke::new(1.5, ink));
    } else {
        let font = FontId::proportional(t.text_small);
        painter.text(at.center(), egui::Align2::CENTER_CENTER, label, font, ink);
    }
    resp.clicked()
}

/// The × of Dismiss, centred at `c`.
fn cross(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    let r = 3.5;
    painter.line_segment([c + vec2(-r, -r), c + vec2(r, r)], stroke);
    painter.line_segment([c + vec2(-r, r), c + vec2(r, -r)], stroke);
}

fn button_width(ctx: &Context, label: &str) -> f32 {
    if label == DISMISS {
        return 22.0;
    }
    let font = FontId::proportional(Tokens::get(ctx).text_small);
    let galley = ctx.fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font, egui::Color32::WHITE));
    galley.rect.width() + 14.0
}

/// `line`'s words, cut to fit `room` with its ring and buttons.
fn lay(ctx: &Context, line: &Line, room: f32) -> Laid {
    let t = Tokens::get(ctx);
    let buttons: f32 = line
        .buttons
        .iter()
        .map(|&b| button_width(ctx, b.label(line)) + 2.0)
        .sum();
    let left = (room - SIDE - buttons - 16.0).max(0.0);
    let font = FontId::proportional(t.text_small);
    let mut job = LayoutJob::simple_singleline(line.said.clone(), font, t.ink);
    job.wrap = TextWrapping::truncate_at_width(left);
    let galley = ctx.fonts_mut(|f| f.layout_job(job));
    let width = SIDE + buttons + galley.rect.width() + 16.0;
    Laid { galley, width }
}

/// The stack's name in `pane`'s corner, which the workspace's borrows.
pub fn id(pane: PaneId) -> Id {
    Id::unique(("activity-stack", pane))
}

/// The folded stack shares the counter's bottom, rising above the page bar
/// and above `taken` when that leaves it in the pane's lower half.
fn spot(pane: Rect, bar: bool, taken: Option<Rect>) -> Rect {
    use crate::page_bar::{BAR_H, COUNTER_INSET};
    let top = match bar {
        true => pane.bottom() - BAR_H - LIFT - SIDE,
        false => pane.bottom() - COUNTER_INSET - SIDE,
    };
    let low = Rect::from_min_size(pos2(pane.left() + INSET, top), Vec2::splat(SIDE));
    let over = taken.filter(|t| t.intersects(low.expand(KEEP)));
    let risen = over.map(|t| low.translate(vec2(0.0, t.top() - KEEP - low.bottom())));
    risen.filter(|r| r.top() >= pane.center().y).unwrap_or(low)
}

/// `to`, eased there from where the stack last stood.
fn glide(ctx: &Context, id: Id, to: Rect) -> Rect {
    let secs = motion::secs(ctx, OPEN);
    let ease = |key: &str, to: f32| engine::follow_linear(ctx, id.with(key), to, secs);
    Rect::from_min_size(pos2(ease("x", to.left()), ease("y", to.top())), to.size())
}

#[cfg(test)]
mod tests {
    use mareader_engine::activity::Activity;

    use super::*;

    #[test]
    fn the_stack_sits_bottom_left_or_moves_out_of_the_decks_way() {
        let pane = Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 250.0));
        let roomy = spot(pane, false, None);
        assert_eq!(
            roomy.left_bottom(),
            pos2(12.0, 250.0 - crate::page_bar::COUNTER_INSET),
            "the counter and stack share a bottom inset"
        );
        let deck = |y: std::ops::RangeInclusive<f32>| Some(Rect::from_x_y_ranges(0.0..=200.0, y));
        let above = spot(pane, false, deck(160.0..=248.0));
        assert_eq!(
            above.left_bottom(),
            pos2(12.0, 160.0 - KEEP),
            "over a low deck"
        );
        let stuck = spot(pane, false, deck(10.0..=240.0));
        assert_eq!(stuck, roomy, "never up top");
    }

    fn line(n: u64, look: Look) -> Line {
        Line {
            key: Key::Organize { run: n },
            ai: true,
            target: None,
            said: String::new(),
            look,
            buttons: &[],
            alpha: 1.0,
        }
    }

    #[test]
    fn the_folded_ring_counts_the_jobs_and_says_how_they_stand() {
        let done = line(1, Look::Done);
        let busy = line(2, Look::Busy(Some(0.5)));
        let queued = line(3, Look::Queued);
        let failed = line(4, Look::Failed);
        let all = [done.clone(), busy.clone(), queued.clone(), failed];
        assert_eq!(tally(&all), (Mood::Failed, 4), "a failure goes red");
        let going = [done.clone(), busy.clone(), queued];
        assert_eq!(tally(&going), (Mood::Working, 3), "then the glow's colours");
        let mut down = line(5, Look::Busy(Some(0.25)));
        down.ai = false;
        let themed = [busy.clone(), down.clone()];
        assert_eq!(
            tally(&themed),
            (Mood::Downloading, 2),
            "a newer download: theme"
        );
        let rainbowed = [down, busy];
        assert_eq!(
            tally(&rainbowed),
            (Mood::Working, 2),
            "a newer AI job: rainbow"
        );
        let ended = [done.clone(), done];
        assert_eq!(tally(&ended), (Mood::Done, 2), "green once all are done");
    }

    /// A background line says what became of the work and offers nothing to
    /// press: there is no view of its own to open.
    #[test]
    fn a_background_line_offers_nothing_to_open() {
        let row = |keeps| {
            let activity = Activity {
                key: Key::Warm {
                    pane: PaneId(1),
                    page: 0,
                    at: 2,
                },
                task: Some(mareader_settings::TaskId::StudyCards),
                said: String::new(),
                range: "“quick”".to_owned(),
                page: 0,
                keeps,
                told: false,
                asks: false,
                stoppable: true,
                target: None,
                stage: Stage::Running(None),
            };
            Row::ended(activity, End::Done, 0.0)
        };
        let helper = Line::of(&row(false), 1.0);
        assert_eq!(helper.said, "Card written · “quick”", "its status, said");
        assert!(
            helper.buttons.is_empty(),
            "no View: nothing of its own opens"
        );
        let kept = Line::of(&row(true), 1.0);
        assert_eq!(kept.buttons, [Button::View, Button::Dismiss]);
    }

    #[test]
    fn folded_lines_hide_behind_the_newest_and_open_ones_fan_away() {
        let corner = Rect::from_min_size(pos2(100.0, 200.0), Vec2::splat(SIDE));
        let lines = [120.0, 80.0];
        let folded = place(corner, 0.0, &lines);
        assert_eq!(
            folded.get(1).copied(),
            Some(corner),
            "the newest in the corner"
        );
        let behind = folded.first().copied();
        assert_eq!(behind, Some(corner), "the rest hide behind it");
        let open = place(corner, 1.0, &lines);
        let first = open.first().copied().unwrap_or(Rect::NOTHING);
        assert_eq!(first.top(), 200.0 - SIDE - GAP, "fanned upwards");
        assert_eq!(first.width(), 120.0);
        assert_eq!(first.left(), corner.left(), "lined up at the left");
    }
}
