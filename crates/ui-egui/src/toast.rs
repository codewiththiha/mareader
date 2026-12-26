//! Toasts: a stack in the bottom-right corner, newest in front.

mod card;
mod stack;

pub(crate) use card::medium as island_font;

use crate::shared::engine;
use crate::ui_command::{Commands, Sent, UiCommand};
use crate::z_order::{self, Tier};
use egui::{Context, Id, Pos2, Rect, pos2};
use mareader_engine::toast::{Toast, Tone};

/// At least this long is left once a held stack is let go.
pub const HOVER_GRACE: f64 = 1.5;
/// How often a running time line is redrawn.
const LINE_STEP: f32 = 1.0 / 30.0;
pub const FADE: f32 = 0.2;
/// How long an anchor flip fades out, then in at the new anchor.
const HOP_OUT: f32 = 0.14;
/// How long the pile fades in after an anchor flip.
const HOP_IN: f32 = 0.18;
/// At most this many are kept; the oldest goes without a fade.
const KEEP: usize = 12;
/// Clear of the window's edges.
pub(crate) const INSET: f32 = crate::page_bar::COUNTER_INSET;
/// The widest a card may hug its words before they wrap.
pub(crate) const WIDTH: f32 = 400.0;
/// Fixed card height, shared by one-line and two-line toasts alike.
const SPOT_H: f32 = 44.0;

/// A confirmation the player grows out of its top, as one shape with it.
#[derive(Clone, Debug, PartialEq)]
pub struct IslandNote {
    pub text: String,
    /// Its full size, standing on the player's top edge.
    pub size: egui::Vec2,
    /// How far it has grown out, 0 to 1, and back down as it leaves.
    pub shown: f32,
    /// The frame it was written in; the player drops one older than the last.
    pub frame: u64,
}

/// The confirmation the player should grow this frame, if one is up.
pub fn island_note(ctx: &Context) -> Option<IslandNote> {
    let now = ctx.cumulative_frame_nr();
    let note: Option<IslandNote> = ctx.data(|d| d.get_temp(Id::unique("toast-island-note")));
    note.filter(|n| now.saturating_sub(n.frame) <= 1)
}

/// How a toast leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Exit {
    Fade,
    /// Thrown sideways from where it was let go.
    Swipe(f32),
}

/// An anchor flip in flight: out at the old anchor, in at the new.
#[derive(Clone, Copy)]
enum Hop {
    /// Fading out from this much opacity.
    Out { at: f64, from: f32 },
    /// Fading in from this much opacity.
    In { at: f64, from: f32 },
}

/// A toast on screen; its clock starts on its first frame.
struct Live {
    id: u64,
    toast: Toast,
    /// How often the same words came while it was up.
    times: u32,
    born: Option<f64>,
    left: Option<f64>,
    gone: Option<(f64, Exit)>,
    /// How far it has been dragged sideways.
    drag: f32,
    dragging: bool,
    /// Where the drag left it last frame, so its hit area moves with it.
    offset: f32,
    /// Drawn in the opened list, where the clocks stand still.
    listed: bool,
    /// A tap on the toast sends this, then closes it.
    click: Option<UiCommand>,
}

impl Live {
    fn going(&self) -> bool {
        self.gone.is_some()
    }

    /// How much of its time is left, 1 fresh to 0 spent: the ring's arc.
    fn remaining(&self) -> Option<f32> {
        let left = self.left?;
        match self.toast.lasts() > 0.0 {
            true => Some((left / self.toast.lasts()).clamp(0.0, 1.0) as f32),
            false => None,
        }
    }
}

/// Where the open menu sits, if one is open.
fn open_menus(ctx: &Context) -> Vec<Rect> {
    if !egui::Popup::is_any_open(ctx) {
        return Vec::new();
    }
    let shown: Vec<(Id, Rect)> = ctx.memory(|m| {
        let up = |l: &egui::LayerId| z_order::is_popup_order(*l) && m.areas().is_visible(l);
        let layers = m.layer_ids().filter(up);
        layers
            .filter_map(|l| Some((l.id, m.area_rect(l.id)?)))
            .collect()
    });
    // Asked outside the memory's lock, which the check takes too.
    let open = |(id, _): &(Id, Rect)| egui::Popup::is_id_open(ctx, *id);
    shown.into_iter().filter(open).map(|(_, r)| r).collect()
}

/// What the toasts must leave uncovered, by pass.
#[derive(Clone, Default)]
struct Keep {
    clear: Vec<(u64, Rect)>,
}

fn keep_id() -> Id {
    Id::unique("toast-keep")
}

/// A summoned menu or card at `rect`: toasts there leave, newcomers wait.
pub fn keep_clear(ctx: &Context, rect: Rect) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| (d.get_temp_mut_or_default::<Keep>(keep_id()).clear).push((pass, rect)));
}

/// This pass's and the last's, either side of where the toasts draw.
fn kept(ctx: &Context) -> Keep {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let keep = d.get_temp_mut_or_default::<Keep>(keep_id());
        let recent = |(at, _): &(u64, Rect)| *at + 1 >= pass;
        keep.clear.retain(recent);
        let found = keep.clone();
        let now = |(at, _): &(u64, Rect)| *at == pass;
        keep.clear.retain(now);
        found
    })
}

/// Rects recently asked to stay clear, this pass and the last.
pub fn kept_clear(ctx: &Context) -> Vec<Rect> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let keep = d.get_temp_mut_or_default::<Keep>(keep_id());
        let recent = keep.clear.iter().filter(move |(at, _)| at + 1 >= pass);
        recent.map(|(_, r)| *r).collect()
    })
}

/// Where toasts show by default in `area`: the bottom-right corner,
/// or top-center while a modal is open.
pub fn bed(area: Rect, lift: f32, low: bool) -> Rect {
    let width = WIDTH.min(area.width() - 2.0 * INSET).max(200.0);
    match low {
        true => Rect::from_min_max(
            pos2(
                area.right() - INSET - width,
                area.bottom() - INSET - lift - SPOT_H,
            ),
            pos2(area.right() - INSET, area.bottom() - INSET - lift),
        ),
        false => Rect::from_min_max(
            pos2(area.center().x - width / 2.0, area.top() + INSET),
            pos2(area.center().x + width / 2.0, area.top() + INSET + SPOT_H),
        ),
    }
}

/// The stack, oldest first.
#[derive(Default)]
pub struct Toasts {
    live: Vec<Live>,
    next: u64,
    /// Opened into a list by a click.
    open: bool,
    /// The pointer was over the stack last frame.
    hovered: bool,
    last: Option<f64>,
    /// Where the stack showed last frame, while any is up.
    seen: Option<Rect>,
    /// Something summoned sat where the stack goes, last frame.
    blocked: bool,
    /// The anchor the pile last drew at: low down, or high up top.
    low: Option<bool>,
    /// Where the pile last drew, so a fade-out stays put there.
    corner: Option<Pos2>,
    /// An anchor flip in flight: fading out, or back in.
    hop: Option<Hop>,
    /// Toasts that came while blocked, and since when they wait.
    waiting: Vec<(Toast, Option<f64>, Option<UiCommand>)>,
}

/// Opacity while a hop fades out, from `from` over its share of time.
fn hop_out_alpha(now: f64, at: f64, from: f32, secs: f64) -> f32 {
    let span = secs * f64::from(from.max(0.0));
    match span > 0.0 {
        true => {
            let p = ((now - at) / span).clamp(0.0, 1.0) as f32;
            from * (1.0 - crate::motion::ease_out(p))
        }
        false => 0.0,
    }
}

/// Whether a hop's fade-out has landed, its opacity spent.
fn hop_out_done(now: f64, at: f64, from: f32, secs: f64) -> bool {
    now - at >= secs * f64::from(from.max(0.0))
}

/// Opacity while a hop fades in, from `from` up to full.
fn hop_in_alpha(now: f64, at: f64, from: f32, secs: f64) -> f32 {
    match secs > 0.0 {
        true => {
            let p = ((now - at) / secs).clamp(0.0, 1.0) as f32;
            from + (1.0 - from) * crate::motion::ease_out(p)
        }
        false => 1.0,
    }
}

impl Toasts {
    /// Puts `toast` in front, or holds it while something is in the way.
    pub fn push(&mut self, toast: Toast) {
        match self.blocked {
            true => self.waiting.push((toast, None, None)),
            false => self.put(toast, None),
        }
    }

    /// Puts `toast` in front; a tap sends `click`.
    pub fn push_clicking(&mut self, toast: Toast, click: UiCommand) {
        match self.blocked {
            true => self.waiting.push((toast, None, Some(click))),
            false => self.put(toast, Some(click)),
        }
    }

    /// Puts `toast` in front; the same words again count instead of stacking.
    fn put(&mut self, toast: Toast, click: Option<UiCommand>) {
        let same = |l: &Live| {
            !l.going()
                && l.toast.undo.is_none()
                && toast.undo.is_none()
                && l.toast.tone == toast.tone
                && l.toast.player == toast.player
                && l.toast.message == toast.message
        };
        if let Some(at) = self.live.iter().position(same) {
            let mut again = self.live.remove(at);
            again.times += 1;
            again.left = None;
            self.live.push(again);
            return;
        }
        self.next += 1;
        self.live.push(Live {
            id: self.next,
            toast,
            times: 1,
            born: None,
            left: None,
            gone: None,
            drag: 0.0,
            dragging: false,
            offset: 0.0,
            listed: false,
            click,
        });
        let over = self.live.len().saturating_sub(KEEP);
        self.live.drain(..over);
    }

    /// Closes the toast `id`.
    pub fn close(&mut self, id: u64, now: f64) {
        let found = self.live.iter_mut().find(|l| l.id == id && !l.going());
        if let Some(live) = found {
            live.gone = Some((now, Exit::Fade));
        }
    }

    /// Closes them all.
    pub fn clear(&mut self, now: f64) {
        for live in self.live.iter_mut().filter(|l| !l.going()) {
            live.gone = Some((now, Exit::Fade));
        }
        self.waiting.clear();
        self.open = false;
    }

    /// Something summoned covers the stack: it leaves, newcomers wait.
    pub fn give_way(&mut self, now: f64) {
        for live in self.live.iter_mut().filter(|l| !l.going()) {
            live.gone = Some((now, Exit::Fade));
            live.dragging = false;
        }
        self.open = false;
    }

    /// Waiting toasts come in once clear; one that waited its time is let go.
    fn admit(&mut self, now: f64) {
        let waiting = std::mem::take(&mut self.waiting);
        for (toast, since, click) in waiting {
            let since = since.unwrap_or(now);
            match (self.blocked, now - since < toast.lasts()) {
                (_, false) => {}
                (true, true) => self.waiting.push((toast, Some(since), click)),
                (false, true) => self.put(toast, click),
            }
        }
    }

    /// The newest toast still up, or waiting to come in.
    pub fn current(&self) -> Option<&Toast> {
        let waiting = self.waiting.last().map(|(t, _, _)| t);
        waiting.or_else(|| self.shown().next())
    }

    /// The toasts still up, newest first.
    pub fn shown(&self) -> impl Iterator<Item = &Toast> {
        let up = self.live.iter().rev().filter(|l| !l.going());
        up.map(|l| &l.toast)
    }

    /// Toasts held back until what is in the way goes.
    pub fn waiting(&self) -> usize {
        self.waiting.len()
    }

    /// Where the stack showed last frame; what sits there gives way.
    pub fn covers(&self) -> Option<Rect> {
        self.seen
    }

    /// Whether any toasts are alive or waiting to enter.
    pub fn active(&self) -> bool {
        self.live.iter().any(|l| !l.going()) || !self.waiting.is_empty()
    }

    /// Where toasts sit in `area`, if any are active.
    pub fn active_bed(&self, area: Rect, lift: f32, low: bool) -> Option<Rect> {
        if !self.active() {
            return None;
        }
        Some(self.covers().unwrap_or_else(|| bed(area, lift, low)))
    }

    /// Opened into its list.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the stack into its list, when there is one.
    pub fn set_open(&mut self, open: bool) {
        self.open = open && self.live.iter().any(|l| !l.going());
    }

    /// Read, opened or dragged: the clocks stop.
    fn held(&self) -> bool {
        self.hovered || self.open || self.live.iter().any(|l| l.dragging)
    }

    /// Runs the clocks unless held; ended toasts fade out.
    fn tick(&mut self, now: f64, fade: f64) {
        let held = self.held();
        let step = self.last.map_or(0.0, |last| (now - last).max(0.0));
        self.last = Some(now);
        for live in self.live.iter_mut().filter(|l| !l.going()) {
            live.born.get_or_insert(now);
            let Some(left) = live.left.as_mut() else {
                live.left = Some(live.toast.lasts());
                continue;
            };
            match held {
                true => *left = left.max(HOVER_GRACE),
                false => *left -= step,
            }
            if *left <= 0.0 {
                live.gone = Some((now, Exit::Fade));
            }
        }
        self.live
            .retain(|l| l.gone.is_none_or(|(at, _)| fade > 0.0 && now - at < fade));
        if self.live.iter().all(Live::going) {
            self.open = false;
        }
    }

    pub fn island_rect(
        &self,
        ctx: &Context,
        area: Rect,
        player: Option<Rect>,
        dict: Option<Rect>,
    ) -> Option<Rect> {
        let mut active = self.live.iter();
        let live = active.next()?;
        if active.next().is_some()
            || !self.waiting.is_empty()
            || !live.toast.player
            || live.toast.tone != Tone::Info
            || live.toast.undo.is_some()
        {
            return None;
        }
        let player = player?;
        let width = player.width() - 48.0;
        if width < 150.0 {
            return None;
        }
        let t = crate::theme::Tokens::get(ctx);
        let font = card::medium(ctx, t.text_small);
        let words = ctx.fonts_mut(|f| f.layout_no_wrap(live.toast.message.clone(), font, t.ink));
        if words.size().x + 46.0 > width {
            return None;
        }
        // Fitted to its words, standing on the player's top, over its middle.
        let size = egui::vec2(words.size().x + 2.0 * card::ISLAND_PAD, card::ISLAND_H);
        let foot = pos2(player.center().x, player.top());
        let rect = Rect::from_min_size(foot - egui::vec2(size.x / 2.0, size.y), size);
        if !area.contains_rect(rect) || dict.is_some_and(|r| r.intersects(rect)) {
            return None;
        }
        if open_menus(ctx)
            .iter()
            .chain(kept_clear(ctx).iter())
            .any(|r| r.intersects(rect))
        {
            return None;
        }
        Some(rect)
    }

    pub fn active_bed_for(
        &self,
        ctx: &Context,
        area: Rect,
        lift: f32,
        player: Option<Rect>,
        dict: Option<Rect>,
    ) -> Option<Rect> {
        if self.island_rect(ctx, area, player, dict).is_some() {
            None
        } else {
            self.active_bed(area, lift, !z_order::modal_open(ctx))
        }
    }

    /// Draws the stack in its corner, or top-center under a modal.
    pub fn show(&mut self, ctx: &Context, area: Rect, lift: f32, out: &mut Commands) {
        self.show_with_player(ctx, area, lift, None, None, out);
    }

    pub fn show_with_player(
        &mut self,
        ctx: &Context,
        area: Rect,
        lift: f32,
        player: Option<Rect>,
        dict: Option<Rect>,
        out: &mut Commands,
    ) {
        let now = ctx.input(|i| i.time);
        let fade = f64::from(crate::motion::secs(ctx, FADE));
        let t = crate::theme::Tokens::get(ctx);
        let widest = self
            .live
            .iter()
            .filter(|l| !l.going())
            .map(|l| card::measure(ctx, l, WIDTH, &t).width)
            .fold(0.0f32, f32::max);
        let width = widest
            .clamp(160.0, WIDTH)
            .min((area.width() - 2.0 * INSET).max(200.0));
        let keep = kept(ctx);
        // Down in the corner, or up top while a modal is open.
        let low = !z_order::modal_open(ctx);
        let tall = self.seen.map_or(SPOT_H, |r| r.height().max(SPOT_H));
        let column = match low {
            true => Rect::from_min_max(
                pos2(
                    area.right() - INSET - width,
                    area.bottom() - INSET - lift - tall,
                ),
                pos2(area.right() - INSET, area.bottom() - INSET - lift),
            ),
            false => Rect::from_min_max(
                pos2(area.center().x - width / 2.0, area.top() + INSET),
                pos2(area.center().x + width / 2.0, area.top() + INSET + tall),
            ),
        };
        let island = self.island_rect(ctx, area, player, dict);
        let spot =
            island.unwrap_or_else(|| self.seen.filter(|r| r.intersects(column)).unwrap_or(column));
        let mut blockers = open_menus(ctx);
        blockers.extend(keep.clear.iter().map(|(_, r)| *r));
        self.blocked = blockers.iter().any(|b| b.intersects(spot));
        if self.blocked {
            self.give_way(now);
        }
        self.admit(now);
        if !self.waiting.is_empty() {
            ctx.request_repaint_after_secs(0.25);
        }
        self.tick(now, fade);
        if !ctx.egui_wants_keyboard_input() && !egui::Popup::is_any_open(ctx) {
            let undo = self
                .live
                .iter()
                .rev()
                .find(|l| !l.going())
                .filter(|l| l.toast.label == "Undo")
                .and_then(|l| {
                    l.toast
                        .undo
                        .as_deref()
                        .map(|command| (l.id, command.clone()))
                });
            if let Some((id, command)) = undo
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z))
            {
                out.push(Sent::Engine(command));
                out.push(Sent::Ui(UiCommand::CloseToast(id)));
            }
        }
        let opened = engine::follow_bool(ctx, egui::Id::unique("toasts-open"), self.open, FADE);
        if self.live.is_empty() {
            self.hovered = false;
            self.seen = None;
            self.low = None;
            self.corner = None;
            self.hop = None;
            return;
        }
        if let Some(rect) = self.island_rect(ctx, area, player, dict) {
            self.show_island(ctx, rect, now, fade);
            self.repaint(ctx, now, fade);
            return;
        }
        let target = match low {
            true => pos2(area.right() - INSET, area.bottom() - INSET - lift),
            false => pos2(area.center().x + width / 2.0, area.top() + INSET),
        };
        let (corner, low, anchor_fade) = self.corner_at(ctx, now, target, low);
        // A drag from the page passes over the toasts, once it nears them.
        let ours = self.live.iter().any(|l| l.dragging);
        let page = ctx.dragged_id().is_some() && !ours;
        let drag = ctx.pointer_latest_pos().filter(|_| page);
        let place = stack::Place {
            corner,
            low,
            anchor_fade,
            width,
            room: area.height() - 2.0 * INSET,
            now,
            fade,
            drag,
        };
        self.hovered = if self.open {
            stack::open(ctx, self, &place, opened, out)
        } else {
            stack::closed(ctx, self, &place, out)
        };
        self.repaint(ctx, now, fade);
    }

    /// The corner to draw at; an anchor flip fades out, snaps, fades in.
    fn corner_at(&mut self, ctx: &Context, now: f64, target: Pos2, low: bool) -> (Pos2, bool, f32) {
        let out_secs = f64::from(crate::motion::secs(ctx, HOP_OUT));
        let in_secs = f64::from(crate::motion::secs(ctx, HOP_IN));
        let shown_low = match self.low {
            Some(shown) => shown,
            None => {
                self.low = Some(low);
                self.corner = Some(target);
                return (target, low, 1.0);
            }
        };
        if self.hop.is_none() && shown_low != low {
            // Fade out where the pile sits; never travel between anchors.
            self.hop = Some(Hop::Out { at: now, from: 1.0 });
        }
        match self.hop {
            Some(Hop::Out { at, from }) if low == shown_low => {
                // Flipped back while fading out: fade back in here.
                let alpha = hop_out_alpha(now, at, from, out_secs);
                self.hop = Some(Hop::In {
                    at: now,
                    from: alpha,
                });
                self.corner = Some(target);
                (target, low, alpha)
            }
            Some(Hop::Out { at, from }) => {
                let here = self.corner.unwrap_or(target);
                match hop_out_done(now, at, from, out_secs) {
                    // Snap to the new anchor; drags and hover stay behind.
                    true => {
                        self.low = Some(low);
                        self.corner = Some(target);
                        self.reset_transient();
                        self.hop = Some(Hop::In { at: now, from: 0.0 });
                        (target, low, 0.0)
                    }
                    false => {
                        ctx.request_repaint();
                        (here, shown_low, hop_out_alpha(now, at, from, out_secs))
                    }
                }
            }
            Some(Hop::In { at, from }) if low != shown_low => {
                // Flipped again while fading in: fade out from here.
                let alpha = hop_in_alpha(now, at, from, in_secs);
                let here = self.corner.unwrap_or(target);
                self.hop = Some(Hop::Out {
                    at: now,
                    from: alpha,
                });
                (here, shown_low, alpha)
            }
            Some(Hop::In { at, from }) => {
                let alpha = hop_in_alpha(now, at, from, in_secs);
                match alpha >= 1.0 {
                    true => self.hop = None,
                    false => ctx.request_repaint(),
                }
                self.corner = Some(target);
                (target, low, alpha)
            }
            None => {
                self.corner = Some(target);
                (target, low, 1.0)
            }
        }
    }

    /// A snap leaves the old anchor's drags and hover behind.
    fn reset_transient(&mut self) {
        self.hovered = false;
        for live in &mut self.live {
            live.drag = 0.0;
            live.dragging = false;
            live.offset = 0.0;
        }
    }

    fn show_island(&mut self, ctx: &Context, rect: Rect, now: f64, fade: f64) {
        let Some(live) = self.live.last() else {
            return;
        };
        let shown = if fade <= 0.0 {
            1.0
        } else if let Some((at, _)) = live.gone {
            1.0 - ((now - at) / fade).clamp(0.0, 1.0) as f32
        } else {
            ((now - live.born.unwrap_or(now)) / fade).clamp(0.0, 1.0) as f32
        };
        // The player draws it; this keeps its hover and its spoken words.
        let note = IslandNote {
            text: live.toast.message.clone(),
            size: rect.size(),
            shown,
            frame: ctx.cumulative_frame_nr(),
        };
        ctx.data_mut(|d| d.insert_temp(Id::unique("toast-island-note"), note));
        let response = z_order::area(ctx, Tier::AttachedPill, Id::unique("toast-island"))
            .fixed_pos(rect.min)
            .constrain(false)
            .show(ctx, |ui| {
                let (_, resp) = ui.allocate_exact_size(rect.size(), egui::Sense::hover());
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Label, true, &live.toast.message)
                });
                ui.ctx().accesskit_node_builder(resp.id, |node| {
                    node.set_live(egui::accesskit::Live::Polite)
                });
                resp.contains_pointer()
            });
        self.hovered = response.inner;
        self.seen = Some(rect);
    }

    /// Every frame while something moves; often enough for a running line.
    fn repaint(&self, ctx: &Context, now: f64, fade: f64) {
        let moving = self.live.iter().any(|l| {
            let entering = l.born.is_none_or(|b| now - b < fade);
            l.going() || l.dragging || l.drag != 0.0 || entering
        });
        if moving {
            ctx.request_repaint();
            return;
        }
        if !self.held() && self.live.iter().any(|l| l.left.is_some()) {
            ctx.request_repaint_after_secs(LINE_STEP);
        }
    }
}

#[cfg(test)]
mod tests {
    use mareader_engine::toast::SHOW_FOR;

    use {super::*, mareader_engine::command::Command};

    const SCREEN: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 800.0));

    /// One frame at `time`, `block` summoned over the page first.
    fn frame(ctx: &Context, toasts: &mut Toasts, block: Option<Rect>, time: f64) {
        let input = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(time),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            if let Some(rect) = block {
                keep_clear(ui.ctx(), rect);
            }
            toasts.show(ui.ctx(), SCREEN, 0.0, &mut Commands::default());
        });
        out.textures_delta.clear();
    }

    fn up(toasts: &Toasts) -> usize {
        toasts.shown().count()
    }

    #[test]
    fn something_summoned_under_a_toast_sends_it_away_early() {
        let (ctx, mut toasts) = (Context::default(), Toasts::default());
        toasts.push(Toast::info("Took “Poetry” apart."));
        frame(&ctx, &mut toasts, None, 0.0);
        frame(&ctx, &mut toasts, None, 0.1);
        assert_eq!(up(&toasts), 1);
        // A bar across the corner, reaching under the bed.
        let bed = bed(SCREEN, 0.0, true);
        let bar = Rect::from_min_max(
            pos2(bed.left() - 300.0, bed.top() - 5.0),
            pos2(bed.right() + 50.0, bed.bottom() + 5.0),
        );
        frame(&ctx, &mut toasts, Some(bar), 0.2);
        assert_eq!(up(&toasts), 0, "it leaves long before its time");
        // Words that come meanwhile wait for the bar to go.
        toasts.push(Toast::info("Added to “Poetry”."));
        frame(&ctx, &mut toasts, Some(bar), 0.3);
        assert_eq!((up(&toasts), toasts.waiting()), (0, 1));
        let said = toasts.current().map(|t| t.message.as_str());
        assert_eq!(said, Some("Added to “Poetry”."));
        frame(&ctx, &mut toasts, None, 0.4);
        frame(&ctx, &mut toasts, None, 0.5);
        assert_eq!((up(&toasts), toasts.waiting()), (1, 0));
    }

    #[test]
    fn its_arc_drains_with_the_clock_and_refills_on_a_repeat() {
        let (ctx, mut toasts) = (Context::default(), Toasts::default());
        toasts.push(Toast::info("Copied"));
        frame(&ctx, &mut toasts, None, 0.0);
        frame(&ctx, &mut toasts, None, 0.1);
        let fresh = toasts.live[0].remaining().expect("clock started");
        assert!(fresh < 1.0 && fresh > 0.9, "{fresh}");
        frame(&ctx, &mut toasts, None, 1.1);
        let later = toasts.live[0].remaining().expect("still up");
        assert!(later < fresh - 0.2, "{later} after {fresh}");
        // The same words again refill the clock.
        toasts.push(Toast::info("Copied"));
        frame(&ctx, &mut toasts, None, 1.2);
        let refilled = toasts.live[0].remaining().expect("clock restarted");
        assert!(refilled > later, "{refilled} over {later}");
    }

    #[test]
    fn a_toast_kept_waiting_past_its_time_never_shows() {
        let (ctx, mut toasts) = (Context::default(), Toasts::default());
        let bar = Rect::from_min_max(pos2(500.0, 20.0), pos2(1200.0, 100.0));
        frame(&ctx, &mut toasts, Some(bar), 0.0);
        toasts.push(Toast::info("Copied"));
        frame(&ctx, &mut toasts, Some(bar), 0.1);
        frame(&ctx, &mut toasts, Some(bar), SHOW_FOR + 0.5);
        frame(&ctx, &mut toasts, None, SHOW_FOR + 0.6);
        assert_eq!((up(&toasts), toasts.waiting()), (0, 0));
    }

    #[test]
    fn toasts_stay_in_their_bed() {
        let (ctx, mut toasts) = (Context::default(), Toasts::default());
        toasts.push(Toast::info("Copied"));
        frame(&ctx, &mut toasts, None, 0.0);
        frame(&ctx, &mut toasts, None, 0.5);
        let expected = bed(SCREEN, 0.0, true);
        let shown = toasts.covers().expect("toasts have a bounding box");
        assert!(
            (shown.bottom() - expected.bottom()).abs() < 1.0,
            "seated on the bed's foot: {shown:?}"
        );
        assert!(
            (shown.right() - expected.right()).abs() < 1.0,
            "flush with the bed's right side: {shown:?}"
        );
        assert!(shown.width() <= expected.width());
        assert!(toasts.active());
    }

    #[test]
    fn active_bed_reports_area_only_while_active() {
        let (ctx, mut toasts) = (Context::default(), Toasts::default());
        assert_eq!(toasts.active_bed(SCREEN, 0.0, true), None);
        toasts.push(Toast::info("Copied"));
        assert!(toasts.active_bed(SCREEN, 0.0, true).is_some());
        frame(&ctx, &mut toasts, None, 0.0);
        toasts.clear(0.1);
        frame(&ctx, &mut toasts, None, 0.5);
        assert_eq!(toasts.active_bed(SCREEN, 0.0, true), None);
    }

    #[test]
    fn far_from_the_corner_nothing_changes() {
        let (ctx, mut toasts) = (Context::default(), Toasts::default());
        toasts.push(Toast::info("Copied"));
        let menu = Rect::from_min_size(pos2(100.0, 100.0), egui::vec2(200.0, 300.0));
        frame(&ctx, &mut toasts, Some(menu), 0.0);
        frame(&ctx, &mut toasts, Some(menu), 0.1);
        assert_eq!(up(&toasts), 1);
    }

    #[test]
    fn cards_hug_their_words_and_wrap_at_the_cap() {
        let ctx = Context::default();
        let t = crate::theme::Tokens::get(&ctx);
        let mut short = Toasts::default();
        short.push(Toast::info("Copied"));
        frame(&ctx, &mut short, None, 0.0);
        let short_card = card::measure(&ctx, &short.live[0], WIDTH, &t);
        let short_box = short.covers().expect("short toast");

        let mut long = Toasts::default();
        long.push(
            Toast::info("Removed highlight from the second paragraph of chapter four").undo(
                Command::Study(mareader_engine::study::Action::Restore(Vec::new())),
            ),
        );
        frame(&ctx, &mut long, None, 0.0);
        let long_card = card::measure(&ctx, &long.live[0], WIDTH, &t);
        let long_box = long.covers().expect("long toast");

        assert!(
            short_card.height < long_card.height,
            "two lines stand taller"
        );
        assert!(
            short_card.width < WIDTH,
            "one line hugs: {}",
            short_card.width
        );
        assert!(long_card.width <= WIDTH, "wrapped at the cap");
        assert!(short_box.width() < WIDTH, "the bed hugs too: {short_box:?}");
        assert!(
            long_box.width() > short_box.width(),
            "the long card takes more room: {long_box:?} vs {short_box:?}"
        );
    }

    /// An anchor flip fades out, snaps, and fades in — never travels.
    #[test]
    fn an_anchor_flip_fades_out_snaps_and_fades_in() {
        let ctx = Context::default();
        let mut toasts = Toasts::default();
        let below = pos2(1180.0, 780.0);
        let above = pos2(600.0, 20.0);
        let (corner, _, alpha) = toasts.corner_at(&ctx, 0.0, below, true);
        assert_eq!((corner, alpha), (below, 1.0));
        // Up top wants it: it fades where it sits, corner unchanged.
        let (corner, low, alpha) = toasts.corner_at(&ctx, 0.05, above, false);
        assert_eq!((corner, low, alpha), (below, true, 1.0));
        let (corner, low, alpha) = toasts.corner_at(&ctx, 0.1, above, false);
        assert_eq!((corner, low), (below, true));
        assert!(alpha < 1.0 && alpha > 0.0, "fading out: {alpha}");
        // Faded out: snapped to the top, fading back in there.
        let (corner, low, alpha) = toasts.corner_at(&ctx, 0.21, above, false);
        assert_eq!((corner, low, alpha), (above, false, 0.0));
        let (corner, _, alpha) = toasts.corner_at(&ctx, 0.3, above, false);
        assert_eq!(corner, above);
        assert!(alpha > 0.0 && alpha < 1.0, "fading in: {alpha}");
        let (_, _, alpha) = toasts.corner_at(&ctx, 0.45, above, false);
        assert_eq!(alpha, 1.0);
        assert!(toasts.hop.is_none());
    }

    /// Flipping back mid-fade-out cancels the hop where it sits.
    #[test]
    fn flipping_back_mid_fade_out_stays_put() {
        let ctx = Context::default();
        let mut toasts = Toasts::default();
        let below = pos2(1180.0, 780.0);
        let above = pos2(600.0, 20.0);
        toasts.corner_at(&ctx, 0.0, below, true);
        toasts.corner_at(&ctx, 0.05, above, false);
        let (corner, low, alpha) = toasts.corner_at(&ctx, 0.1, below, true);
        assert_eq!((corner, low), (below, true));
        assert!(alpha > 0.0 && alpha < 1.0, "fading back in: {alpha}");
        let (corner, _, alpha) = toasts.corner_at(&ctx, 0.4, below, true);
        assert_eq!((corner, alpha), (below, 1.0));
        assert!(toasts.hop.is_none());
    }
}
