//! Reactive study mode's recall, headless: a shaded word clicked, answered
//! wrong then right, a judge that fails, an answer revealed, a judge in the
//! AI stack, and the Study mode settings tab.

use std::time::Duration;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::settings::Tab;
use mareader_engine::study_mode::Recalling;
use mareader_study::mode::{Mode, Outcome, Phase};
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::activity::stack::STACK;
use mareader_ui_egui::study_mode::recall::{CANCEL, CHECK, GOT_IT, MEMORIZED, UNSURE};
use mareader_ui_egui::ui_command::Sent;
use mareader_workspace::PaneId;

use crate::common::{click, levels_reader, shelves};

type H = Harness<'static, MareaderApp>;
type Shelves = (tempfile::TempDir, tempfile::TempDir);

/// A reader in Reactive mode, a scripted AI writing backs and judging.
pub(crate) fn recalling(script: &str) -> (H, PaneId, Shelves) {
    let (words, packs) = shelves();
    let mut h = levels_reader(words.path(), Some(packs.path()));
    h.state_mut().set_option("study_cards", script).unwrap();
    h.state_mut().set_option("study_mode", "reactive").unwrap();
    h.run_steps(4);
    let pane = h.state().active_pane();
    let mode = h.state().session().study_mode().run(pane).map(|r| r.mode);
    assert_eq!(mode, Some(Mode::Reactive), "Reactive mode is on");
    (h, pane, (words, packs))
}

fn recall(h: &H, pane: PaneId) -> Option<&Recalling> {
    h.state().session().study_mode().recalling(pane)
}

fn phase(h: &H, pane: PaneId) -> Option<Phase> {
    recall(h, pane).map(|r| r.recall.phase)
}

/// The outcomes of the words `pane` recalled this run.
fn recalled(h: &H, pane: PaneId) -> Vec<Outcome> {
    let run = h.state().session().study_mode().run(pane);
    run.map(|r| r.recalled.iter().map(|(.., o)| *o).collect())
        .unwrap_or_default()
}

/// Steps until `done` holds; frames keep coming while the AI answers.
fn wait(h: &mut H, done: impl Fn(&H) -> bool) -> bool {
    for _ in 0..300 {
        if done(h) {
            return true;
        }
        h.run_steps(1);
        std::thread::sleep(Duration::from_millis(5));
    }
    done(h)
}

/// Types `text` in the answer box and checks it.
fn answer(h: &mut H, text: &str) {
    h.get_by_role(Role::MultilineTextInput).type_text(text);
    h.run_steps(2);
    h.get_by_label(CHECK).click();
    h.run_steps(2);
}

#[test]
fn a_shaded_word_is_recalled_wrong_then_right_and_memorized() {
    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    assert_eq!(
        recall(&h, pane).map(|r| r.word.form.as_str()),
        Some("quick")
    );
    assert_eq!(h.state().study().card_word(), None, "Explain stays shut");
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Result)),
        "judged"
    );
    h.run_steps(2);
    assert!(h.query_by_label("Not quite").is_some());
    assert!(
        h.query_by_label_contains("a synonym starts with").is_some(),
        "a hint"
    );
    // Inline retry keeps the minimalist input ready to type immediately.
    answer(&mut h, "right");
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Ask)),
        "correct"
    );
    h.run_steps(2);
    assert!(h.query_by_label_contains("to memorized?").is_some());
    assert_eq!(recall(&h, pane).map(|r| r.recall.attempts), Some(2));
    h.get_by_label(MEMORIZED).click();
    h.run_steps(3);
    assert!(recall(&h, pane).is_none(), "the recall ends");
}

#[test]
fn a_failing_judge_keeps_the_answer_and_counts_no_try() {
    let (mut h, pane, _shelves) = recalling("failing");
    h.state_mut().set_option("recall", "quick:right").unwrap();
    let failed = |h: &H| phase(h, pane) == Some(Phase::Failed);
    assert!(wait(&mut h, failed), "the judge fails");
    h.run_steps(2);
    assert!(h.query_by_label_contains("Nothing was counted").is_some());
    let kept = recall(&h, pane).map(|r| (r.answer.as_str(), r.recall.attempts));
    assert_eq!(kept, Some(("right", 0)));
    h.get_by_label(CANCEL).click();
    h.run_steps(3);
    assert!(recall(&h, pane).is_none(), "cancel closes it");
}

#[test]
fn i_don_t_know_shows_the_meaning_and_saves_it_as_missed() {
    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    assert!(recall(&h, pane).is_some(), "the recall opens");
    h.get_by_label(UNSURE).click();
    h.run_steps(3);
    assert_eq!(phase(&h, pane), Some(Phase::Revealed));
    assert!(h.query_by_label_contains("Saved as missed").is_some());
    assert!(h.query_by_label("sample").is_some(), "the synonym shows");
    h.get_by_label(GOT_IT).click();
    h.run_steps(3);
    assert!(recall(&h, pane).is_none());
    assert_eq!(recalled(&h, pane), [Outcome::Missed]);
    assert!(h.state().marks(pane).is_empty(), "no extra highlight added");
    // A settled word drops its shading and opens no recall again.
    click(&mut h, "quick");
    assert!(recall(&h, pane).is_none(), "settled");
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Highlights)));
    h.run_steps(3);
    assert!(h.query_by_label("Study recall").is_none());
}

#[test]
fn with_asking_off_a_right_answer_is_memorized_at_once() {
    let (mut h, pane, _shelves) = recalling("ready");
    h.state_mut().queue(Sent::Engine(Command::SetField {
        path: "study.mode.ask_memorize".into(),
        value: "false".into(),
    }));
    h.run_steps(2);
    assert!(!h.state().settings().study.mode.ask_memorize);
    h.state_mut().set_option("recall", "quick:right").unwrap();
    let saved = |h: &H| recalled(h, pane) == [Outcome::Memorized];
    assert!(wait(&mut h, saved), "memorized without asking");
    assert!(recall(&h, pane).is_none());
}

#[test]
fn exhausting_all_three_hearts_morphs_automatically_into_the_meaning() {
    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    for n in 1..=3 {
        answer(&mut h, "slow");
        if n < 3 {
            assert!(
                wait(&mut h, |h| recall(h, pane).map(|r| r.recall.attempts)
                    == Some(n)),
                "try {n} judged"
            );
            h.run_steps(2);
        }
    }
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Revealed)),
        "0 hearts morphs directly to Revealed"
    );
    h.run_steps(2);
    assert!(h.query_by_label_contains("Saved as missed").is_some());
    h.get_by_label(GOT_IT).click();
    h.run_steps(3);
    assert_eq!(recalled(&h, pane), [Outcome::Missed]);
}

#[test]
fn the_study_mode_tab_shows_each_group() {
    let (mut h, _pane, _shelves) = recalling("ready");
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Study)));
    h.run_steps(3);
    assert_eq!(h.state().settings_window().tab(), Tab::Study);
    for label in ["Batches", "Proactive", "Reactive", "Prepare ahead"] {
        let shown = h.query_all_by_label_contains(label).count();
        assert!(shown > 0, "{label} missing");
    }
    let ask = h.query_all_by_label_contains("Ask before adding").count();
    assert!(ask > 0, "the Reactive switch");
}

/// A judge remains visible in the AI stack when its recall word is offscreen.
#[test]
fn a_judge_out_of_view_works_in_the_ai_stack() {
    let (mut h, pane, _shelves) = recalling("silent");
    h.state_mut().set_option("recall", "quick:right").unwrap();
    h.run_steps(10);
    let judging = recall(&h, pane).and_then(Recalling::judging);
    assert_eq!(judging, Some(false), "the judge works on it");
    h.state_mut()
        .queue(Sent::Engine(Command::GoTo { pane, page: 4 }));
    h.run_steps(20);
    assert!(recall(&h, pane).is_some(), "the recall waits");
    h.get_by_label(STACK).hover();
    h.run_steps(20);
    h.get_by_label_contains("Checking your answer · “quick”");
}

#[test]
fn the_recall_card_is_there_while_it_is_open_and_fades_as_it_goes() {
    use crate::common::spot;
    use egui::{Event, Modifiers, PointerButton};
    use mareader_ui_egui::study_mode::recall::{painted_alpha, painted_satellites};

    let (mut h, pane, _shelves) = recalling("ready");
    h.state_mut().set_option("animations", "true").unwrap();
    h.run_steps(2);

    // One frame at a time: the entrance is the frames after the click.
    let pos = spot(&h, "quick");
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    let mut alphas = Vec::new();
    for _ in 0..24 {
        h.run_steps(1);
        alphas.push(painted_alpha(&h.ctx, pane).unwrap_or_default());
    }
    assert!(recall(&h, pane).is_some(), "the recall opened");
    let lowest = alphas.iter().copied().fold(1.0f32, f32::min);
    let highest = alphas.iter().copied().fold(0.0f32, f32::max);
    assert!(lowest < 0.5, "the card comes in: {alphas:?}");
    assert!(highest > 0.95, "and settles: {alphas:?}");
    assert!(
        painted_satellites(&h.ctx, pane).unwrap_or_default() > 0.95,
        "the satellites are there too"
    );

    // Dismissed: the input fades first, the satellites a little later.
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    let fading = painted_alpha(&h.ctx, pane).unwrap_or_default();
    let lagging = painted_satellites(&h.ctx, pane).unwrap_or_default();
    assert!(fading < 1.0, "the input fades: {fading}");
    assert!(
        lagging > fading,
        "the satellites lag: {lagging} vs {fading}"
    );

    // A little later the satellites follow it down.
    h.run_steps(6);
    let later = painted_satellites(&h.ctx, pane).unwrap_or_default();
    assert!(later < lagging, "the satellites go too: {later}");

    h.run_steps(30);
    assert!(recall(&h, pane).is_none(), "the recall goes");
}

#[test]
fn the_recall_input_bounces_up_from_below_and_lands() {
    use crate::common::spot;
    use egui::{Event, Modifiers, PointerButton};
    use mareader_ui_egui::study_mode::recall::painted_lift;

    let (mut h, pane, _shelves) = recalling("ready");
    h.state_mut().set_option("animations", "true").unwrap();
    h.run_steps(2);

    // Open the recall, then watch the input rise frame by frame.
    let pos = spot(&h, "quick");
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    let mut lifts = Vec::new();
    for _ in 0..30 {
        h.run_steps(1);
        lifts.push(painted_lift(&h.ctx, pane).unwrap_or_default());
    }
    let highest = lifts.iter().copied().fold(0.0f32, f32::max);
    let lowest = lifts.iter().copied().fold(f32::INFINITY, f32::min);
    let last = *lifts.last().unwrap();
    assert!(highest > 3.0, "the input starts below its place: {lifts:?}");
    assert!(
        lowest < -0.05,
        "it overshoots above the resting place: {lifts:?}"
    );
    assert!(last.abs() < 0.05, "and lands: {lifts:?}");
}

#[test]
fn with_animations_off_the_recall_goes_at_once() {
    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    assert!(recall(&h, pane).is_some(), "the recall opened");
    h.key_press(egui::Key::Escape);
    h.run_steps(1);
    assert!(recall(&h, pane).is_none(), "no outro wait");
}

#[test]
fn dim_reactive_click_wipes_in_reverse_with_concurrent_ring_and_smooth_close_outro() {
    use crate::common::spot;
    use egui::{Event, Modifiers, PointerButton};
    use mareader_appearance::BaseMode;
    use mareader_ui_egui::focus_ring::{painted_ring_strength, pane_vocab_mod};

    let (mut h, pane, _shelves) = recalling("ready");
    let mut settings = h.state().session().settings().clone();
    settings.appearance.base = BaseMode::Dim;
    h.state_mut()
        .queue(Sent::Engine(Command::SetSettings(Box::new(settings))));
    h.run();
    h.state_mut().set_option("animations", "true").unwrap();
    h.run_steps(2);

    let pos = spot(&h, "quick");
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    h.step();
    let rec = recall(&h, pane).expect("recall opened on click");
    let (page, start) = (rec.word.page, rec.word.chars.start);

    // Advance 4 frames (~67 ms): reverse wipe and ring intro run concurrently.
    h.run_steps(4);
    let (alpha_mid, prog_mid) = pane_vocab_mod(&h.ctx, pane, page, start);
    let ring_mid = painted_ring_strength(&h.ctx, pane);
    assert_eq!(alpha_mid, 1.0, "dim wipe keeps solid pen opacity");
    assert!(prog_mid > 0.05 && prog_mid < 0.90, "wiping: {prog_mid}");
    assert!(ring_mid > 0.30, "ring intro concurrent: {ring_mid}");

    // Settle open state: highlight wiped to 0, focus ring steady at 1.
    h.run_steps(20);
    assert_eq!(pane_vocab_mod(&h.ctx, pane, page, start), (0.0, 0.0));
    assert!((painted_ring_strength(&h.ctx, pane) - 1.0).abs() < 0.02);

    // Dismiss via Escape: the recall fades out while the ring does its outro.
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert!(
        recall(&h, pane).is_some(),
        "the recall stays on screen while it fades out"
    );
    let ring_closing = painted_ring_strength(&h.ctx, pane);
    let (_, draw_back) = pane_vocab_mod(&h.ctx, pane, page, start);
    assert!(ring_closing > 0.70, "smooth ring outro: {ring_closing}");
    assert!(
        draw_back > 0.05 && draw_back < 0.95,
        "draws back: {draw_back}"
    );

    // The closing ends: the recall goes.
    h.run_steps(20);
    assert!(
        recall(&h, pane).is_none(),
        "the recall goes once it has faded"
    );

    // Settled finish (Memorized) still plays the smooth ring fade-out outro.
    h.run_steps(35);
    assert_eq!(painted_ring_strength(&h.ctx, pane), 0.0);
    h.state_mut().set_option("recall", "quick:right").unwrap();
    assert!(wait(&mut h, |h| phase(h, pane) == Some(Phase::Ask)));
    h.run_steps(20);
    h.get_by_label(MEMORIZED).click();
    h.run_steps(4);
    assert!(recall(&h, pane).is_none());
    let settled_outro = painted_ring_strength(&h.ctx, pane);
    assert!(settled_outro > 0.70, "settled ring outro: {settled_outro}");
    h.run_steps(35);
    assert_eq!(painted_ring_strength(&h.ctx, pane), 0.0);
}

#[test]
fn a_quick_recall_close_fades_without_brightening_back() {
    use crate::common::spot;
    use egui::{Event, Modifiers, PointerButton};
    use mareader_ui_egui::study_mode::recall::painted_alpha;

    let (mut h, pane, _shelves) = recalling("ready");
    h.state_mut().set_option("animations", "true").unwrap();
    h.run_steps(2);
    let pos = spot(&h, "quick");
    h.hover_at(pos);
    h.step();
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        h.step();
    }
    // Let the recall open and its entrance bloom, but not settle.
    h.run_steps(3);
    assert!(recall(&h, pane).is_some(), "the recall opened");
    h.key_press(egui::Key::Escape);
    let mut waited = 0;
    while !recall(&h, pane).is_some_and(Recalling::closing) && waited < 10 {
        h.run_steps(1);
        waited += 1;
    }
    let mut last = painted_alpha(&h.ctx, pane).unwrap_or_default();
    for _ in 0..20 {
        h.run_steps(1);
        let a = painted_alpha(&h.ctx, pane).unwrap_or_default();
        assert!(a <= last + 1e-3, "the exit never brightens: {last} -> {a}");
        last = a;
    }
}

#[test]
fn an_outside_click_keeps_the_recall_painting_as_it_fades() {
    use egui::{Event, Modifiers, PointerButton};
    use mareader_ui_egui::study_mode::recall::painted_alpha;

    let (mut h, pane, _shelves) = recalling("ready");
    h.state_mut().set_option("animations", "true").unwrap();
    h.run_steps(2);
    click(&mut h, "quick");
    h.event(Event::PointerButton {
        pos: egui::pos2(6.0, 6.0),
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    h.step();
    let a = painted_alpha(&h.ctx, pane).unwrap_or_default();
    assert!(
        a > 0.0,
        "the surface keeps drawing on the dismiss pass: {a}"
    );
    h.run_steps(30);
    assert!(recall(&h, pane).is_none(), "and it goes");
}
