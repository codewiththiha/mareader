//! UI for engine-owned study runs: menu, gate veil, deck, and recall.
//!
//! `pdf_view` stops at each gate; this module draws locked pages and the deck.
//! [`crate::activity`] shows AI progress when the deck is out of view.

pub mod choosing;
pub mod confirm;
pub mod deck;
pub mod flip_card;
pub mod gate;
mod making;
pub mod menu;
pub mod recall;
pub mod rest;
mod rows;
mod satellites;
mod shared;
mod tight;
pub mod waiting;

use std::collections::{HashMap, HashSet};

use egui::{Context, Rect};
use mareader_engine::pane::ViewMode;
use mareader_engine::session::Session;
use mareader_engine::sounds::Heard;
use mareader_engine::study_mode::{Action, DeckState, Run};
use mareader_study::mode::Batch;
use mareader_workspace::PaneId;

use crate::selection::Sheet;
use crate::shared::wash;
use crate::thumbnails::StudyMarks;
use crate::ui_command::Commands;
use crate::vocab::{Settled, Skips};
use crate::z_order::{self, Tier};

/// The page's shading while `pane` studies: kept only with hints on.
///
/// Reactive mode keeps it, a click recalling the word and a rest doing nothing.
pub fn shading(
    session: &Session,
    pane: PaneId,
    look: Option<crate::vocab::Look>,
) -> Option<crate::vocab::Look> {
    let run = session.study_mode().run(pane);
    if session.study_mode().reactive(pane) {
        return look.map(|look| crate::vocab::Look {
            click: true,
            hover: false,
            ..look
        });
    }
    let hints = session.settings().study.mode.hints;
    let hidden = run.is_some() && !hints;
    look.filter(|_| !hidden)
}

/// How far study mode lets `pane` go: its locked start up to its gate.
pub fn span(session: &Session, pane: PaneId) -> gate::StudySpan {
    gate::StudySpan {
        floor: session.study_floor(pane),
        gate: session.study_gate(pane),
    }
}

/// What study mode keeps unshaded in `pane`: spots recalled this run, words
/// whose hearts are all spent in its book, and spots still under recall.
pub fn skips(session: &Session, pane: PaneId) -> Skips {
    Skips::new(
        settled(session, pane),
        spent_out(session, pane),
        live(session, pane),
    )
}

/// The spots whose recall is open or waiting: their rings sit on them, so no
/// skip may take their shade away.
fn live(session: &Session, pane: PaneId) -> Vec<Settled> {
    session
        .study_mode()
        .recalls(pane)
        .into_iter()
        .map(|recalling| Settled {
            page: recalling.word.page,
            start: recalling.word.chars.start,
        })
        .collect()
}

/// The words `pane` recalled this run, so vocabulary shading steps aside.
fn settled(session: &Session, pane: PaneId) -> Vec<Settled> {
    let Some(run) = session.study_mode().run(pane) else {
        return Vec::new();
    };
    run.recalled
        .iter()
        .map(|(page, chars, _)| Settled {
            page: *page,
            start: chars.start,
        })
        .collect()
}

/// The places of `pane`'s book given up on: never shaded there.
pub fn spent_out(session: &Session, pane: PaneId) -> HashSet<(usize, usize)> {
    session.study_spent_out(pane).into_iter().collect()
}

/// One pane's place in its deck: the card shown, and whether it is turned.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    /// The batch it follows, by its first and last page.
    batch: (usize, usize),
    pub at: usize,
    pub turned: bool,
    /// The cards in the order shown, by their place in the deck.
    pub order: Vec<usize>,
}

impl Cursor {
    /// Moves `by` cards, staying within `count`; the next card starts face up.
    pub fn step(&mut self, by: isize, count: usize) {
        let last = count.saturating_sub(1);
        self.at = self.at.saturating_add_signed(by).min(last);
        self.turned = false;
    }

    /// Keeps the order to a deck of `count`, in its own order if it changed.
    pub fn fit(&mut self, count: usize) {
        if self.order.len() != count {
            self.order = (0..count).collect();
        }
        self.at = self.at.min(count.saturating_sub(1));
    }

    /// The deck's place of the card shown.
    pub fn card(&self) -> Option<usize> {
        self.order.get(self.at).copied()
    }

    /// Forgets the card at deck place `card`, as the engine drops it.
    pub fn drop_card(&mut self, card: usize) {
        self.order.retain(|&i| i != card);
        for i in &mut self.order {
            if *i > card {
                *i -= 1;
            }
        }
        self.turned = false;
    }

    /// Shows the cards in a new order, from the first.
    pub fn shuffle(&mut self, seed: u64) {
        let mut state = seed | 1;
        for i in (1..self.order.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let j = (state % (i as u64 + 1)) as usize;
            self.order.swap(i, j);
        }
        self.at = 0;
        self.turned = false;
    }
}

/// What a pane's veil and deck are drawn from, this frame.
pub struct Pane<'a> {
    pub id: PaneId,
    pub rect: Rect,
    pub run: &'a Run,
    pub sheets: &'a [Sheet],
    pub mode: ViewMode,
    pub active: bool,
    /// The pages before the run's start are locked.
    pub lock: bool,
    pub now: f64,
    /// The page the pane reads.
    pub current: usize,
    /// A dictionary pack can write the cards instead.
    pub dict: bool,
    /// The pane's page bar is up; corner marks rise over it.
    pub bar: bool,
    /// The pane is the whole reading area: its ground may take the bars too.
    pub wide: bool,
    /// The whole reading area the panes sit in, for a cramped deck's sprawl.
    pub area: Rect,
    /// How the deck's words sound, and which one is saying.
    pub heard: Heard<'a>,
}

/// The tier a study ground stands at: one over a whole reading area takes the
/// bars with it, while one over a single pane of a split stops under them so
/// that pane's bar keeps its words. The deck's frost and the chooser's paper
/// both stand here.
pub(super) fn ground_tier(wide: bool) -> Tier {
    match wide {
        true => Tier::PageCard,
        false => Tier::PaneMark,
    }
}

/// The rect a deck covers, and whether its ground takes the bars.
fn deck_rect(rect: Rect, area: Rect, wide: bool) -> (Rect, bool) {
    // A cramped deck spreads over every pane, as the chooser does.
    match deck::cramped(rect.width()) && area != rect {
        true => (area, true),
        false => (rect, wide),
    }
}

/// Seconds a left spread ground flickers on its pane.
const FLICKER_SECS: f64 = 0.9;
/// The flicker's strongest wash, of `wash::DEEP`.
const FLICKER_PEAK: f32 = 0.5;

/// A gone spread deck's pane flicker, `age` seconds after: one breath.
fn flicker_alpha(age: f64, reduced: bool) -> Option<f32> {
    let t = (age / FLICKER_SECS) as f32;
    if !(0.0..1.0).contains(&t) {
        return None;
    }
    let breath = match reduced {
        true => 1.0 - t,
        false => (std::f32::consts::PI * t).sin(),
    };
    Some(FLICKER_PEAK * breath)
}

/// The window's half of study mode: each deck's cursor and the keys' pane.
#[derive(Default)]
pub struct StudyModeUi {
    cursors: HashMap<PaneId, Cursor>,
    /// The panes whose open deck showed last frame.
    showing: HashSet<PaneId>,
    /// Panes whose deck covers every pane, last frame it showed.
    spread: HashSet<PaneId>,
    /// Panes spread over every pane this frame, while `show` runs.
    grounded: HashSet<PaneId>,
    /// When a spread deck or chooser left each pane; it flickers out.
    flickers: HashMap<PaneId, f64>,
    /// The chooser's pane, while it covers every pane.
    choosing_spread: Option<PaneId>,
    /// The question a deck asks before it acts, and its pane.
    asking: Option<(PaneId, confirm::Ask)>,
    /// The chooser the page menu opened while the settings say ask.
    choosing: Option<choosing::Choosing>,
    /// The focused pane whose deck showed last frame; it takes the keys.
    keyed: Option<PaneId>,
    /// Shots: each pane's shown card turns over once its deck opens.
    pub reveal_shot: bool,
    revealed: HashSet<PaneId>,
    /// Shots: the shown card held this far aside, as if dragged.
    pub drag_shot: Option<f32>,
    /// Shots: a long back scrolled this far.
    pub scroll_shot: Option<f32>,
    /// The answer typed in the open recall.
    pub recall: recall::Draft,
    /// Shots: the recall to open, as `word` or `word:answer`.
    pub recall_shot: Option<String>,
    /// Shots: the pane study keys aim at, else the focused one.
    pub shot_pane: Option<PaneId>,
    /// Shots: close the recall's field once its answer is on its way.
    pub park_shot: bool,
}

impl StudyModeUi {
    /// Asks which mode the page menu's Study switch turns on.
    pub fn choose(&mut self, pane: PaneId) {
        self.choosing = Some(choosing::Choosing::Mode(pane));
    }

    /// Asks who writes the cards, as Proactive's pick under Ask does.
    pub fn choose_source(&mut self, pane: PaneId) {
        self.choosing = Some(choosing::Choosing::Source(pane));
    }

    /// The chooser, while it is open: drawn each frame until answered.
    ///
    /// `panes` is where each pane reads, `area` the ground they sit in: the
    /// question keeps to its own pane, as a deck does, unless it cannot fit.
    pub fn choosing(
        &mut self,
        ctx: &Context,
        session: &Session,
        panes: &[(PaneId, Rect)],
        area: Option<Rect>,
        out: &mut Commands,
    ) {
        if let Some(choice) = self.choosing {
            let pane = choice.pane();
            let over = choosing::over_all(choice, panes, area, ctx.content_rect());
            self.choosing_spread = match over {
                true => Some(pane),
                false => None,
            };
            self.choosing = choosing::show(ctx, choice, session, panes, area, out);
            if self.choosing.is_none()
                && let Some(gone) = self.choosing_spread.take()
            {
                self.flickers.insert(gone, ctx.input(|i| i.time));
            }
        }
    }

    /// Keeps the decks of the panes in `studying` and forgets the rest.
    pub fn begin(&mut self, studying: &[PaneId], now: f64) {
        self.cursors.retain(|pane, _| studying.contains(pane));
        self.showing.retain(|pane| studying.contains(pane));
        let gone: Vec<PaneId> = self
            .spread
            .iter()
            .copied()
            .filter(|pane| !studying.contains(pane))
            .collect();
        for pane in gone {
            self.vanish(pane, now);
        }
        let gone = |(p, _): &(PaneId, confirm::Ask)| !studying.contains(p);
        if self.asking.as_ref().is_some_and(gone) {
            self.asking = None;
        }
        self.keyed = None;
    }

    /// The word on each pane's card, while its deck shows one.
    pub fn deck_words(&self, session: &Session) -> Vec<String> {
        let mut words: Vec<String> = (self.cursors.iter())
            .filter_map(|(pane, cursor)| {
                let open = session.study_mode().run(*pane)?.shown_deck()?;
                let at = *cursor.order.get(cursor.at)?;
                Some(open.cards.get(at)?.card.key.lemma.clone())
            })
            .collect();
        words.sort();
        words.dedup();
        words
    }

    /// Asks before turning study mode off in `pane`.
    pub fn ask_off(&mut self, pane: PaneId) {
        self.asking = Some((pane, confirm::Ask::TurnOff));
    }

    /// What the page grid marks of `pane`'s study: how its pages stand, and
    /// the batch whose cards show in it.
    pub fn marks(&self, session: &Session, pane: PaneId) -> StudyMarks {
        let run = session.study_mode().run(pane);
        let shown = run.filter(|_| self.showing.contains(&pane));
        let facing = shown.and_then(Run::shown_deck).map(|open| &open.batch);
        StudyMarks {
            stands: session.study_stands(pane),
            facing: facing.map(|batch| (batch.from, batch.to)),
        }
    }

    /// A spread ground left `pane` at `now`: its pane flickers out.
    fn vanish(&mut self, pane: PaneId, now: f64) {
        if self.spread.remove(&pane) {
            self.flickers.insert(pane, now);
        }
    }

    /// The flicker on `rect` of a spread ground that left its pane.
    pub fn flicker(&mut self, ctx: &Context, pane: PaneId, rect: Rect) {
        let now = ctx.input(|i| i.time);
        self.flickers.retain(|_, at| now - *at < FLICKER_SECS);
        let Some(at) = self.flickers.get(&pane).copied() else {
            return;
        };
        let reduced = crate::shared::motion::reduced(ctx);
        let Some(alpha) = flicker_alpha(now - at, reduced) else {
            return;
        };
        ctx.request_repaint();
        let id = egui::Id::unique(("study-flicker", pane));
        z_order::keep_under(ctx, Tier::PaneMark, id);
        z_order::area(ctx, Tier::PaneMark, id)
            .fixed_pos(rect.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(rect);
                let (shown, _) = ui.allocate_exact_size(rect.size(), egui::Sense::hover());
                wash::paint(ui, shown, wash::DEEP * alpha);
            });
    }

    /// The veil past `pane`'s gate, or its deck once the gate is in view.
    pub fn show(&mut self, ctx: &Context, pane: &Pane<'_>, out: &mut Commands) {
        let before = self.spread.contains(&pane.id);
        self.grounded.remove(&pane.id);
        let shown = self.deck_or_veil(ctx, pane, out);
        let now = self.grounded.contains(&pane.id);
        match now {
            true => {
                self.spread.insert(pane.id);
            }
            false => {
                self.spread.remove(&pane.id);
            }
        }
        if before && !now && !shown {
            self.flickers.insert(pane.id, pane.now);
        }
        let floor = pane.run.floor(pane.lock);
        let frost = gate::frost(pane.sheets, pane.rect, floor, pane.mode);
        if let Some(rect) = frost.filter(|_| !shown) {
            gate::before(ctx, pane.id, rect, pane.wide);
        }
        if self.showing.contains(&pane.id) != shown {
            match shown {
                true => self.showing.insert(pane.id),
                false => self.showing.remove(&pane.id),
            };
            let pane = pane.id;
            deck::send(out, Action::Shown { pane, shown });
        }
        let keep = match &self.asking {
            Some((id, ask)) if *id == pane.id => confirm::show(ctx, *id, ask, out),
            _ => true,
        };
        if !keep {
            self.asking = None;
        }
    }

    /// A deck opened again, the gate's deck, or the veil before it; true
    /// while an open deck shows.
    fn deck_or_veil(&mut self, ctx: &Context, pane: &Pane<'_>, out: &mut Commands) -> bool {
        if let Some(review) = &pane.run.review {
            return self.cover(ctx, pane, &review.batch, out);
        }
        let Some(batch) = pane.run.gate_batch() else {
            return false;
        };
        let Some(gate) = pane.run.gate() else {
            return false;
        };
        let veil = gate::veil(pane.sheets, pane.rect, gate, pane.mode);
        let away = matches!(&pane.run.deck, DeckState::Open(open) if open.away);
        if away || veil.is_none_or(|v| !v.reached) {
            if let Some(veil) = veil {
                let range = batch.label();
                gate::cover(ctx, pane.id, veil.rect, pane.wide, |ui| {
                    gate::prompt(ui, pane.id, (&range, away), out);
                });
            }
            return false;
        }
        self.cover(ctx, pane, batch, out)
    }

    /// The deck for `batch` over the whole pane; true while it is open.
    fn cover(&mut self, ctx: &Context, pane: &Pane<'_>, batch: &Batch, out: &mut Commands) -> bool {
        let cursor = self.cursors.entry(pane.id).or_default();
        if cursor.batch != (batch.from, batch.to) {
            *cursor = Cursor {
                batch: (batch.from, batch.to),
                ..Cursor::default()
            };
        }
        let open = pane.run.shown_deck().is_some();
        if self.reveal_shot && open && self.revealed.insert(pane.id) {
            cursor.turned = true;
        }
        let card = deck::card_id(pane.id, cursor.batch);
        if let Some(dx) = self.drag_shot {
            flip_card::hold(ctx, card, dx);
        }
        if let Some(y) = self.scroll_shot {
            flip_card::scroll(ctx, card, y);
        }
        let mut ask = None;
        let (rect, wide) = deck_rect(pane.rect, pane.area, pane.wide);
        if rect == pane.area && pane.area != pane.rect {
            self.grounded.insert(pane.id);
        }
        gate::cover(ctx, pane.id, rect, wide, |ui| {
            deck::show(ui, pane, cursor, &mut ask, out);
        });
        if let Some(ask) = ask {
            self.asking = Some((pane.id, ask));
        }
        if pane.active {
            self.keyed = Some(pane.id);
        }
        open
    }

    /// The deck's keys, taken before the reader's own keys see them.
    pub fn keys(&mut self, ctx: &Context, session: &Session, out: &mut Commands) {
        let Some(pane) = self.keyed else {
            return;
        };
        let asking = self.asking.is_some();
        if asking || ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx) {
            return;
        }
        let Some(run) = session.study_mode().run(pane) else {
            return;
        };
        let Some(open) = run.shown_deck() else {
            return;
        };
        let Some(cursor) = self.cursors.get_mut(&pane) else {
            return;
        };
        if let Some(press) = ctx.input_mut(deck::Press::read) {
            deck::press(cursor, open, pane, press, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cursor, FLICKER_PEAK, FLICKER_SECS, deck_rect, flicker_alpha, ground_tier};
    use crate::z_order::Tier;

    #[test]
    fn a_cursor_stays_on_the_deck_and_shows_each_new_card_face_up() {
        let mut cursor = Cursor {
            turned: true,
            ..Cursor::default()
        };
        cursor.step(-1, 3);
        assert_eq!((cursor.at, cursor.turned), (0, false));
        cursor.step(5, 3);
        assert_eq!(cursor.at, 2);
        cursor.step(1, 0);
        assert_eq!(cursor.at, 0);
    }

    #[test]
    fn a_shuffle_keeps_every_card_and_a_known_one_leaves() {
        let mut cursor = Cursor::default();
        cursor.fit(5);
        cursor.at = 3;
        cursor.shuffle(42);
        let mut sorted = cursor.order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [0, 1, 2, 3, 4]);
        assert_eq!(cursor.at, 0);
        let first = cursor.card();
        cursor.drop_card(2);
        assert_eq!(cursor.order.len(), 4);
        assert!(cursor.order.iter().all(|&i| i < 4));
        if first != Some(2) {
            assert_eq!(cursor.card(), first.map(|c| if c > 2 { c - 1 } else { c }));
        }
    }

    #[test]
    fn a_ground_takes_the_bars_only_over_every_pane() {
        assert_eq!(ground_tier(true), Tier::PageCard, "over all of them");
        assert_eq!(ground_tier(false), Tier::PaneMark, "over one of them");
    }

    #[test]
    fn a_cramped_deck_spreads_over_every_pane() {
        let cramped = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(200.0, 400.0));
        let roomy = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 400.0));
        let area = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 400.0));
        assert_eq!(deck_rect(cramped, area, false), (area, true), "cramped");
        assert_eq!(deck_rect(roomy, area, false), (roomy, false), "roomy");
        assert_eq!(deck_rect(cramped, cramped, true), (cramped, true), "alone");
    }

    #[test]
    fn a_left_pane_breathes_once_then_is_still() {
        let near =
            |got: Option<f32>, want: f32| got.is_some_and(|alpha| (alpha - want).abs() < 0.001);
        assert!(near(flicker_alpha(0.0, false), 0.0), "still");
        assert!(
            near(flicker_alpha(FLICKER_SECS / 2.0, false), FLICKER_PEAK),
            "peak"
        );
        assert!(
            near(flicker_alpha(FLICKER_SECS / 2.0, true), FLICKER_PEAK / 2.0),
            "fade"
        );
        assert_eq!(flicker_alpha(FLICKER_SECS, false), None, "done");
    }
}
