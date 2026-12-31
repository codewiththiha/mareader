//! Renders a pane's activity stack and its job controls.
//!
//! Folded, one ring in the corner; hovered, a single frosted card of job
//! rows that stays open near the pointer and folds gently once it leaves.

use std::sync::Arc;

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align2, Context, CursorIcon, FontId, Galley, Id, Painter, PointerButton, Pos2, Rect, Sense,
    Stroke, Ui, Vec2, pos2, vec2,
};
use mareader_engine::activity::{End, Key, Row, Stage, Target};
use mareader_workspace::PaneId;

use super::ring::{self, Look, Mood, SIDE};
use crate::motion;
use crate::shared::engine;
use crate::theme::Tokens;
use crate::toast::island_font;
use crate::z_order::{self, Tier};

/// The folded stack's name, and its buttons', for screen readers and tests.
pub const STACK: &str = "Activity";
pub const VIEW: &str = "View";
/// A deck's stop; organizing's says *Pause*.
pub const CANCEL: &str = "Cancel";
pub const DISMISS: &str = "Dismiss";
/// A continuous run's, when it asks whether to carry on here.
pub const CONTINUE: &str = "Continue";
/// Stopping every cancellable job at once, from the card's header.
const CANCEL_ALL: &str = "Cancel all";
/// The folded stack's room from the pane's side; above the page bar.
const INSET: f32 = 12.0;
const LIFT: f32 = 12.0;
/// The least room kept between the stack and the deck.
const KEEP: f32 = 2.0;
/// How far round the stack's column the page bar's edge waits for a rest.
const COLUMN: f32 = 12.0;
/// Seconds to fan out and to fold.
const OPEN: f32 = 0.19;
/// Seconds a line takes to fade: the ledger's own outro, so every way out of
/// the stack — a line's time up, seen, dismissed, stopped — fades alike.
const FADE: f64 = mareader_engine::activity::OUTRO;
/// The card's side inset, the toast card's own.
const PAD_X: f32 = 12.0;
/// The card's corner.
const CARD_R: f32 = 14.0;
/// The header's height, its words centred within.
const HEAD_H: f32 = 34.0;
/// A row's height with its second line, and with one line only.
const ROW2: f32 = 48.0;
const ROW1: f32 = 36.0;
/// Room kept clear all round the open card, so a diagonal dash for a row
/// never crosses out of hover.
const SAFE: f32 = 14.0;
/// Seconds the card waits, pointer gone beyond the safe room, before it
/// folds: short enough to feel responsive, long enough to forgive a
/// stray step. Re-entering cancels it; a press in flight suspends it.
const GRACE_OUT: f64 = 0.26;
/// Seconds parked in the safe margin alone before the card folds.
const GRACE_PAD: f64 = 0.7;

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

    /// How its ink stands: the accent for going somewhere, quiet for a
    /// stop, with danger reserved for a stop under the pointer.
    fn ink(self) -> Ink {
        match self {
            Self::View | Self::Continue => Ink::Go,
            Self::Cancel | Self::Dismiss => Ink::Stop,
        }
    }
}

/// How a button's ink stands until it is hovered.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ink {
    /// The accent: *View*, *Continue*.
    Go,
    /// Muted at rest, darkening under the pointer: a stop.
    Stop,
    /// Muted at rest, warming to danger only under the pointer: stopping all.
    All,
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
    /// `said`'s first words: what the job does.
    pub title: String,
    /// The quieter rest: its range, and how far it has got.
    pub under: String,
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
        let (title, under) = split(&a.said, look);
        Self {
            key: a.key,
            ai: a.key.kind().ai(),
            target: a.target.clone(),
            said: a.said.clone(),
            title,
            under,
            look,
            buttons,
            alpha: alpha as f32,
        }
    }
}

/// `said` as two lines: what it does, then the quieter rest — its range,
/// and how far it has got when that is known.
fn split(said: &str, look: Look) -> (String, String) {
    let (head, tail) = match said.split_once(" · ") {
        Some((h, t)) => (h, t),
        None => (said, ""),
    };
    let far = match look {
        Look::Busy(Some(f)) | Look::Paused(Some(f)) => Some((f * 100.0).round() as i32),
        _ => None,
    };
    let under = match (tail.is_empty(), far) {
        (true, Some(p)) => format!("{p}%"),
        (true, None) => String::new(),
        (false, Some(p)) => format!("{tail} · {p}%"),
        (false, None) => tail.to_owned(),
    };
    (head.to_owned(), under)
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

/// What a frame's stack did: a button pressed, every cancellable job
/// asked to stop at once, and whether the pointer is with the stack.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Out {
    pub pressed: Option<(Button, Line)>,
    pub cancel_all: bool,
    pub hovered: bool,
}

/// The open card's hover across frames: whether it wants to stand, when
/// the pointer was last in the margin or gone entirely, and whether it
/// stood on a button a frame ago.
#[derive(Clone, Default)]
struct Hover {
    want: bool,
    pad_since: Option<f64>,
    out_since: Option<f64>,
    on_button: bool,
}

/// One line laid out: its two lines of words, and how wide they reach.
struct Laid {
    title: Arc<Galley>,
    under: Arc<Galley>,
    text_w: f32,
}

/// What painting the stack did this frame.
#[derive(Default)]
struct Painted {
    pressed: Option<(Button, Line)>,
    cancel_all: bool,
    on_button: bool,
}

/// The stack of `lines`, oldest first, in `at`'s corner: folded to its
/// ring, or open into its card while the pointer keeps it so.
pub fn show(ctx: &Context, at: At, lines: &[Line]) -> Out {
    let id = at.id;
    let spot = spot(at.rect, at.bar, at.taken);
    let target = Rect::from_min_size(spot.min, vec2(badge_w(ctx, lines.len()), SIDE));
    let folded = glide(ctx, id, target);
    let room = (at.rect.right() - folded.left() - INSET).max(SIDE);
    let (laid, width, row_h, cancellable) = measure(ctx, lines, room);
    let height = HEAD_H + row_h * lines.len() as f32 + 6.0;
    let card = Rect::from_min_max(
        pos2(folded.left(), folded.bottom() - height),
        pos2(folded.left() + width, folded.bottom()),
    );
    // A spot without lines still stands and names itself, drawing nothing.
    let (open, hovered) = hover(ctx, id, folded, card);
    let open = match lines.is_empty() {
        true => 0.0,
        false => open,
    };
    let bounds = match open > 0.0 {
        true => folded.union(card),
        false => folded,
    };
    let shown = crate::surface::with(ctx, crate::surface::SurfaceKind::MenuScroll, || {
        z_order::area(ctx, Tier::PageCard, id)
            .fixed_pos(bounds.min)
            .constrain(false)
            .show(ctx, |ui| {
                crate::surface::root(ui);
                let (_, resp) = ui.allocate_exact_size(bounds.size(), Sense::hover());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, STACK));
                paint(ui, id, lines, &laid, card, folded, row_h, cancellable, open)
            })
    });
    let painted = shown.inner;
    ctx.data_mut(|d| {
        let st = d.get_temp_mut_or_default::<Hover>(id.with("hover"));
        st.on_button = painted.on_button;
    });
    if open > 0.0 && open < 1.0 {
        ctx.request_repaint();
    }
    stand(ctx, shown.response.rect);
    crate::hover_guard::protect(ctx, shown.response.rect, true, true);
    Out {
        pressed: painted.pressed,
        cancel_all: painted.cancel_all,
        hovered,
    }
}

/// Whether the card stands open, and how far: held open while the pointer
/// is on the card, in its safe margin, or still within a press upon it;
/// folded only once the pointer has been gone past its grace, which
/// coming back cancels. Returns the slide and the stack's hover.
fn hover(ctx: &Context, id: Id, folded: Rect, card: Rect) -> (f32, bool) {
    let now = ctx.input(|i| i.time);
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let mut st: Hover = ctx.data(|d| d.get_temp(id.with("hover")).unwrap_or_default());
    let in_card = pointer.is_some_and(|p| card.contains(p));
    let in_safe = pointer.is_some_and(|p| card.expand(SAFE).contains(p));
    let in_folded = pointer.is_some_and(|p| folded.expand(4.0).contains(p));
    let pressing =
        st.on_button || (in_card && ctx.input(|i| i.pointer.button_down(PointerButton::Primary)));
    if in_card || in_folded || pressing {
        st.want = true;
        st.pad_since = None;
        st.out_since = None;
    } else if in_safe {
        // In the margin only: a long grace, but not forever.
        st.out_since = None;
        let since = *st.pad_since.get_or_insert(now);
        if st.want && now - since > GRACE_PAD {
            st.want = false;
            st.pad_since = None;
        }
    } else if st.want {
        // Gone entirely: a short grace, cancelled by any return.
        let since = *st.out_since.get_or_insert(now);
        if now - since > GRACE_OUT {
            st.want = false;
            st.out_since = None;
        }
    } else {
        st.pad_since = None;
    }
    // A grace running out asks for the frame that ends it.
    for (since, grace) in [(st.out_since, GRACE_OUT), (st.pad_since, GRACE_PAD)] {
        if let Some(since) = since {
            let left = (grace - (now - since)).clamp(0.002, 1.0);
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
    }
    let open = motion::slide(ctx, id.with("open"), f32::from(u8::from(st.want)), OPEN);
    ctx.data_mut(|d| d.insert_temp(id.with("hover"), st));
    (open, in_safe || in_folded || pressing)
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

/// How wide the folded badge stands for `n` jobs: a circle at one digit,
/// a capsule past it, its label with air to spare.
fn badge_w(ctx: &Context, n: usize) -> f32 {
    let font = island_font(ctx, 11.0);
    let label = ring::badge_label(n);
    let galley = ctx.fonts_mut(|f| f.layout_no_wrap(label, font, egui::Color32::WHITE));
    (galley.rect.width() + 22.0).max(SIDE)
}

/// Each line's words, cut to the room their buttons leave; plus how wide
/// the card stands (hugging its widest row or its header), how tall each
/// row stands, and how many lines may be cancelled at once.
fn measure(ctx: &Context, lines: &[Line], room: f32) -> (Vec<Laid>, f32, f32, usize) {
    let t = Tokens::get(ctx);
    let widths: Vec<f32> = lines.iter().map(|l| actions_w(ctx, l)).collect();
    let column = widths.iter().copied().fold(0.0, f32::max);
    let gap = match column > 0.0 {
        true => 12.0,
        false => 0.0,
    };
    let text_room = (room - 2.0 * PAD_X - SIDE - 10.0 - gap - column).max(70.0);
    let title_font = island_font(ctx, 12.5);
    let under_font = FontId::proportional(t.text_small);
    let laid: Vec<Laid> = lines
        .iter()
        .map(|l| {
            let title = cut(ctx, &l.title, title_font.clone(), text_room);
            let under = cut(ctx, &l.under, under_font.clone(), text_room);
            let text_w = title.rect.width().max(under.rect.width());
            Laid {
                title,
                under,
                text_w,
            }
        })
        .collect();
    let wide = laid.iter().map(|l| l.text_w).fold(0.0, f32::max);
    let cancellable = lines
        .iter()
        .filter(|l| l.buttons.contains(&Button::Cancel))
        .count();
    let card_w = (2.0 * PAD_X + SIDE + 10.0 + gap + column + wide)
        .max(header_w(ctx, lines.len(), cancellable))
        .min(room.max(SIDE + 2.0 * PAD_X));
    let row_h = match laid.iter().any(|l| l.under.rect.width() > 0.0) {
        true => ROW2,
        false => ROW1,
    };
    (laid, card_w, row_h, cancellable)
}

/// The card's least width for its header alone: its name, its count, and
/// *Cancel all* when enough lines may stop.
fn header_w(ctx: &Context, n: usize, cancellable: usize) -> f32 {
    let font = island_font(ctx, 12.5);
    let words = ctx.fonts_mut(|f| f.layout_no_wrap(STACK.to_owned(), font, egui::Color32::WHITE));
    let count = ctx.fonts_mut(|f| {
        f.layout_no_wrap(
            n.to_string(),
            FontId::proportional(11.0),
            egui::Color32::WHITE,
        )
    });
    let mut w = 2.0 * PAD_X + words.rect.width() + 8.0 + count.rect.width() + 14.0;
    if cancellable >= 2 {
        w += 16.0 + button_width(ctx, CANCEL_ALL);
    }
    w
}

/// `text` in `font`, cut with an ellipsis to `width`.
fn cut(ctx: &Context, text: &str, font: FontId, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, egui::Color32::WHITE);
    job.wrap = TextWrapping::truncate_at_width(width);
    ctx.fonts_mut(|f| f.layout_job(job))
}

/// How wide `line`'s buttons stand together.
fn actions_w(ctx: &Context, line: &Line) -> f32 {
    let mut w = 0.0;
    for &b in line.buttons {
        if w > 0.0 {
            w += 2.0;
        }
        w += button_width(ctx, b.label(line));
    }
    w
}

/// `a` eased toward `b` by `f`, corner to corner.
fn lerp_rect(a: Rect, b: Rect, f: f32) -> Rect {
    let mid = |x: f32, y: f32| x + (y - x) * f;
    Rect::from_min_max(
        pos2(mid(a.min.x, b.min.x), mid(a.min.y, b.min.y)),
        pos2(mid(a.max.x, b.max.x), mid(a.max.y, b.max.y)),
    )
}

/// 0 before `lo`, 1 after `hi`, smooth between: when a morphing part joins in.
fn ramp(now: f32, lo: f32, hi: f32) -> f32 {
    let f = ((now - lo) / (hi - lo)).clamp(0.0, 1.0);
    f * f * (3.0 - 2.0 * f)
}

/// The folded pill, and the card morphing out of it while it opens: what
/// was pressed, whether all was asked to stop, and whether a button is hovered.
#[allow(clippy::too_many_arguments)]
fn paint(
    ui: &mut Ui,
    id: Id,
    lines: &[Line],
    laid: &[Laid],
    card: Rect,
    folded: Rect,
    row_h: f32,
    cancellable: usize,
    open: f32,
) -> Painted {
    let t = Tokens::get(ui.ctx());
    // The folded ring fades only once every line does.
    let whole = lines.iter().map(|l| l.alpha).fold(0.0, f32::max);
    if open <= 0.0 {
        if whole > 0.0 {
            shell(ui.painter(), folded, folded.height() / 2.0, whole, true, &t);
            ring::tally(ui.ctx(), ui.painter(), folded, tally(lines), whole);
        }
        return Painted::default();
    }
    // The pill grows into the card, pinned at their corner; words follow.
    let grown = lerp_rect(folded, card, open);
    let half = folded.height() / 2.0;
    let radius = half + (CARD_R - half) * open;
    shell(
        ui.painter(),
        grown,
        radius,
        (open * 2.2).clamp(0.0, 1.0),
        false,
        &t,
    );
    let fade = ramp(open, 0.35, 0.85);
    paint_card(
        ui,
        id,
        card,
        grown,
        lines,
        laid,
        row_h,
        cancellable,
        fade,
        open,
        folded.center(),
    )
}

/// The open card's contents, clipped to the surface as it grows: its
/// header, then one row per job behind a hairline. The newest ring
/// glides from `origin`, the folded ring's place, into its row.
#[allow(clippy::too_many_arguments)]
fn paint_card(
    ui: &mut Ui,
    id: Id,
    card: Rect,
    clip: Rect,
    lines: &[Line],
    laid: &[Laid],
    row_h: f32,
    cancellable: usize,
    alpha: f32,
    grow: f32,
    origin: Pos2,
) -> Painted {
    let ctx = ui.ctx().clone();
    let t = Tokens::get(&ctx);
    let painter = ui.painter().with_clip_rect(clip);
    let head_mid = card.top() + HEAD_H / 2.0;
    // The header: the stack's name, its count, and stopping it all.
    let font = island_font(&ctx, 12.5);
    let name = ctx.fonts_mut(|f| f.layout_no_wrap(STACK.to_owned(), font, egui::Color32::WHITE));
    let name_w = name.rect.width();
    let at = pos2(card.left() + PAD_X, head_mid - name.rect.height() / 2.0);
    painter.galley_with_override_text_color(at, name, t.ink.gamma_multiply(alpha));
    let n = lines.len();
    let count = ctx.fonts_mut(|f| {
        f.layout_no_wrap(
            n.to_string(),
            FontId::proportional(11.0),
            egui::Color32::WHITE,
        )
    });
    let chip = Rect::from_min_size(
        pos2(card.left() + PAD_X + name_w + 8.0, head_mid - 8.0),
        vec2(count.rect.width() + 14.0, 16.0),
    );
    painter.rect_filled(chip, 8.0, t.hover.gamma_multiply(alpha));
    let at = chip.min + vec2(7.0, (16.0 - count.rect.height()) / 2.0);
    painter.galley_with_override_text_color(at, count, t.muted.gamma_multiply(alpha));
    let mut painted = Painted::default();
    if cancellable >= 2 && alpha > 0.02 {
        let w = button_width(&ctx, CANCEL_ALL);
        let at = Rect::from_min_max(
            pos2(card.right() - PAD_X - w, head_mid - 12.0),
            pos2(card.right() - PAD_X, head_mid + 12.0),
        );
        let (clicked, _) = press_btn(
            ui,
            &painter,
            at,
            id.with("cancel-all"),
            CANCEL_ALL,
            Ink::All,
            alpha,
        );
        painted.cancel_all = clicked;
    }
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let hovered_row = pointer.and_then(|p| {
        let rel = ((p.y - (card.top() + HEAD_H)) / row_h).floor();
        match rel >= 0.0 && (rel as usize) < lines.len() && p.x >= card.left() && p.x < card.right()
        {
            true => Some(rel as usize),
            false => None,
        }
    });
    if hovered_row != Some(0) {
        hairline(
            &painter,
            card.left() + PAD_X,
            card.right() - PAD_X,
            card.top() + HEAD_H,
            alpha,
            &t,
        );
    }
    for (i, (line, l)) in lines.iter().zip(laid).enumerate() {
        let top = card.top() + HEAD_H + row_h * i as f32;
        let row = Rect::from_min_max(pos2(card.left(), top), pos2(card.right(), top + row_h));
        let a = alpha * line.alpha;
        let newest = i + 1 == n;
        if a <= 0.003 && !newest {
            continue;
        }
        if alpha > 0.6 && hovered_row == Some(i) {
            let top_in = match i == 0 {
                true => 3.0,
                false => 1.5,
            };
            let bot_in = match i + 1 == n {
                true => 3.0,
                false => 1.5,
            };
            let tint = Rect::from_min_max(
                pos2(row.left() + 6.0, row.top() + top_in),
                pos2(row.right() - 6.0, row.bottom() - bot_in),
            );
            painter.rect_filled(tint, 8.0, t.hover.gamma_multiply(a * 0.7));
        }
        if i > 0 && hovered_row != Some(i) && hovered_row != Some(i - 1) {
            hairline(
                &painter,
                row.left() + PAD_X,
                row.right() - PAD_X,
                row.top(),
                a,
                &t,
            );
        }
        let mid = row.center().y;
        let cell = Rect::from_center_size(
            pos2(card.left() + PAD_X + SIDE / 2.0, mid),
            Vec2::splat(SIDE),
        );
        let ring_id = id.with(("made", line.key));
        match newest {
            true => {
                let f = ramp(grow, 0.1, 0.8);
                let c = cell.center();
                let glided = pos2(
                    origin.x + (c.x - origin.x) * f,
                    origin.y + (c.y - origin.y) * f,
                );
                let cell = Rect::from_center_size(glided, cell.size());
                let ring_alpha = line.alpha * (grow * 1.4).clamp(0.0, 1.0);
                ring::paint(
                    &ctx,
                    &painter,
                    (cell, ring_id),
                    line.look,
                    ring_alpha,
                    line.ai,
                );
            }
            false => ring::paint(&ctx, &painter, (cell, ring_id), line.look, a, line.ai),
        }
        // The words: what it does, then the quieter rest beneath.
        let text_x = card.left() + PAD_X + SIDE + 10.0;
        let rest = match l.under.rect.width() <= 0.0 {
            true => 0.0,
            false => 2.0 + l.under.rect.height(),
        };
        let y = mid - (l.title.rect.height() + rest) / 2.0;
        painter.galley_with_override_text_color(
            pos2(text_x, y),
            l.title.clone(),
            t.ink.gamma_multiply(a),
        );
        if l.under.rect.width() > 0.0 {
            painter.galley_with_override_text_color(
                pos2(text_x, y + l.title.rect.height() + 2.0),
                l.under.clone(),
                t.muted.gamma_multiply(a),
            );
        }
        // Its buttons, right-aligned with every other row's.
        if a > 0.02 {
            let mut right = card.right() - PAD_X;
            for &button in line.buttons.iter().rev() {
                let w = button_width(&ctx, button.label(line));
                let at = Rect::from_min_max(pos2(right - w, mid - 12.0), pos2(right, mid + 12.0));
                let bid = id.with((line.key, button.label(line)));
                let (clicked, hov) =
                    press_btn(ui, &painter, at, bid, button.label(line), button.ink(), a);
                painted.on_button |= hov;
                if clicked {
                    painted.pressed = Some((button, line.clone()));
                }
                right -= w + 2.0;
            }
        }
        let resp = ui.interact(row, id.with(line.key), Sense::hover());
        let said = line.said.clone();
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
    }
    painted
}

/// A frosted body at `rect`: glass, a hairline edge and the toast card's
/// layered shadow — tightened for the small folded ring.
fn shell(painter: &Painter, rect: Rect, radius: f32, alpha: f32, tight: bool, t: &Tokens) {
    let fade = |c: egui::Color32, k: f32| c.gamma_multiply(alpha * k);
    let (wide, near) = match tight {
        true => (([0, 2], 10, 1, 0.32), ([0, 1], 3, 0, 0.5)),
        false => (([0, 6], 18, 1, 0.38), ([0, 1], 4, 0, 0.75)),
    };
    for (offset, blur, spread, k) in [wide, near] {
        let shadow = egui::Shadow {
            offset,
            blur,
            spread,
            color: fade(t.shadow, k),
        };
        painter.add(shadow.as_shape(rect, radius));
    }
    let glass = match t.dark {
        true => t.glass.lerp_to_gamma(t.surface, 0.3),
        false => t.glass,
    };
    painter.rect_filled(rect, radius, fade(glass, 1.0));
    let edge = Stroke::new(1.0, fade(t.line, 1.0));
    painter.rect_stroke(rect, radius, edge, egui::StrokeKind::Inside);
}

/// A whisper hairline from `x0` to `x1` at height `y`.
fn hairline(painter: &Painter, x0: f32, x1: f32, y: f32, alpha: f32, t: &Tokens) {
    let edge = Stroke::new(1.0, t.line.gamma_multiply(0.55 * alpha));
    painter.line_segment([pos2(x0, y), pos2(x1, y)], edge);
}

/// A quiet button in `at`: whether it was clicked, and whether hovered.
fn press_btn(
    ui: &mut Ui,
    painter: &Painter,
    at: Rect,
    id: Id,
    label: &str,
    ink: Ink,
    alpha: f32,
) -> (bool, bool) {
    let t = Tokens::get(ui.ctx());
    let resp = ui
        .interact(at, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let hov = resp.hovered();
    if hov {
        painter.rect_filled(at, at.height() / 2.0, t.hover.gamma_multiply(alpha));
    }
    let base = match ink {
        Ink::Go => t.accent,
        Ink::Stop | Ink::All => t.muted,
    };
    let ink = match (ink, hov) {
        (Ink::Stop, true) => t.ink,
        (Ink::All, true) => t.danger,
        _ => base,
    }
    .gamma_multiply(alpha);
    if label == DISMISS {
        cross(painter, at.center(), Stroke::new(1.5, ink));
    } else {
        painter.text(
            at.center(),
            Align2::CENTER_CENTER,
            label,
            label_font(ui.ctx()),
            ink,
        );
    }
    (resp.clicked(), hov)
}

/// The × of Dismiss, centred at `c`.
fn cross(painter: &egui::Painter, c: Pos2, stroke: Stroke) {
    let r = 3.5;
    painter.line_segment([c + vec2(-r, -r), c + vec2(r, r)], stroke);
    painter.line_segment([c + vec2(-r, r), c + vec2(r, -r)], stroke);
}

/// The face of a line's buttons.
fn label_font(ctx: &Context) -> FontId {
    island_font(ctx, Tokens::get(ctx).text_small)
}

fn button_width(ctx: &Context, label: &str) -> f32 {
    if label == DISMISS {
        return 22.0;
    }
    let font = label_font(ctx);
    let galley = ctx.fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font, egui::Color32::WHITE));
    galley.rect.width() + 14.0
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
    let size = vec2(ease("w", to.width()), to.height());
    Rect::from_min_size(pos2(ease("x", to.left()), ease("y", to.top())), size)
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
            title: String::new(),
            under: String::new(),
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
    /// open: there is no view of its own to open.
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
        assert_eq!(helper.title, "Card written", "what it did");
        assert_eq!(helper.under, "“quick”", "the quieter rest");
        assert!(
            helper.buttons.is_empty(),
            "no View: nothing of its own opens"
        );
        let kept = Line::of(&row(true), 1.0);
        assert_eq!(kept.buttons, [Button::View, Button::Dismiss]);
    }

    #[test]
    fn said_splits_into_what_it_does_and_the_quiet_rest() {
        let shown = |said: &str, look: Look| split(said, look);
        assert_eq!(
            shown("Checking your answer · “this”", Look::Busy(None)),
            ("Checking your answer".to_owned(), "“this”".to_owned()),
            "the range beneath the doing"
        );
        assert_eq!(
            shown("Downloading word data", Look::Busy(Some(0.5))),
            ("Downloading word data".to_owned(), "50%".to_owned()),
            "how far, where there is no range"
        );
        assert_eq!(
            shown("Writing cards 3 of 8 · pages 4–6", Look::Busy(Some(0.38))),
            (
                "Writing cards 3 of 8".to_owned(),
                "pages 4–6 · 38%".to_owned()
            ),
            "the range, then how far"
        );
        assert_eq!(
            shown("Downloaded word data", Look::Done),
            ("Downloaded word data".to_owned(), String::new()),
            "done has nothing quieter to add"
        );
    }
}
