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
use mareader_study::mode::{Mode, Outcome, Phase, Verdict};
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::activity::stack::{CANCEL as STACK_CANCEL, STACK, VIEW};
use mareader_ui_egui::study_mode::recall::{CANCEL, CHECK, GOT_IT, KEEP, MEMORIZED, UNSURE};
use mareader_ui_egui::ui_command::Sent;
use mareader_workspace::PaneId;

use crate::common::{click, click_on, levels_reader, shelves, spot};

type H = Harness<'static, MareaderApp>;
type Shelves = (tempfile::TempDir, tempfile::TempDir);

/// A reader in Reactive mode, a scripted AI writing backs and judging.
///
/// The card writer answers at once; `script` scripts the judge alone, so a
/// judge that never lands leaves no card being written behind it.
pub(crate) fn recalling(script: &str) -> (H, PaneId, Shelves) {
    let (words, packs) = shelves();
    let mut h = levels_reader(words.path(), Some(packs.path()));
    h.state_mut().set_option("study_cards", "ready").unwrap();
    h.state_mut().set_option("study_judge", script).unwrap();
    h.state_mut().set_option("study_mode", "reactive").unwrap();
    h.run_steps(4);
    let pane = h.state().active_pane();
    let mode = h.state().session().study_mode().run(pane).map(|r| r.mode);
    assert_eq!(mode, Some(Mode::Reactive), "Reactive mode is on");
    (h, pane, (words, packs))
}

/// A click stepped one frame at a time, so a fade can be watched.
fn tap(h: &mut H, needle: &str) {
    let pos = spot(h, needle);
    h.hover_at(pos);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
    }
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

/// Opens the recall on `needle` a frame at a time. A card being written keeps
/// the app repainting, so `click`'s run to rest never settles: two steps let
/// the click command land instead.
fn open_field(h: &mut H, needle: &str) {
    tap(h, needle);
    h.run_steps(2);
}

/// A card writer that answers a moment later, as a model does. A write is in
/// flight while the field is open, so the field is opened a frame at a time
/// ([`open_field`]) rather than run to rest.
fn slow_cards(h: &mut H) {
    h.state_mut().set_option("study_cards", "slow").unwrap();
    h.run_steps(1);
}

/// A card writer that never answers, so one write stays in flight for good.
fn stuck_cards(h: &mut H) {
    h.state_mut().set_option("study_cards", "silent").unwrap();
    h.run_steps(1);
}

/// Types `text` in the answer box again, after a press took the keyboard
/// away from it, and checks it.
fn answer_again(h: &mut H, text: &str) {
    h.get_by_role(Role::MultilineTextInput).click();
    h.run_steps(2);
    answer(h, text);
}

/// Sets one settings field by its dotted path, as the switch would.
fn field(h: &mut H, path: &str, value: &str) {
    let ask = Command::SetField {
        path: path.into(),
        value: value.into(),
    };
    h.state_mut().queue(Sent::Engine(ask));
    h.run_steps(2);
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
        h.query_by_label_contains("a synonym starts with").is_none(),
        "no synonym is asked for"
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
fn a_click_on_a_shade_leaves_the_answer_box_ready_to_type() {
    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    assert!(recall(&h, pane).is_some(), "the recall opens");
    let field = egui::Id::new(("study-recall-field", pane));
    h.run_steps(4);
    assert!(h.ctx.memory(|m| m.has_focus(field)), "focused on opening");
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Result)),
        "judged"
    );
    h.run_steps(3);
    assert!(h.ctx.memory(|m| m.has_focus(field)), "the retry keeps it");
}

#[test]
fn a_shade_clicked_again_takes_the_keyboard_back() {
    let (mut h, pane, _shelves) = recalling("ready");
    let field = egui::Id::new(("study-recall-field", pane));
    click(&mut h, "quick");
    h.run_steps(4);
    assert!(h.ctx.memory(|m| m.has_focus(field)), "focused on opening");
    // A quick second click is a double click and opens nothing.
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "Escape closes it"
    );
    h.run_steps(30);
    click(&mut h, "quick");
    h.run_steps(4);
    assert!(recall(&h, pane).is_some(), "the shade opens it again");
    assert!(h.ctx.memory(|m| m.has_focus(field)), "focused again");
    // A parked close keeps its shade and try; the click types again.
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Result)),
        "judged"
    );
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "Escape parks it"
    );
    h.run_steps(30);
    click(&mut h, "quick");
    h.run_steps(4);
    assert_eq!(
        recall(&h, pane).map(|r| r.recall.attempts),
        Some(1),
        "the try came back"
    );
    assert!(h.ctx.memory(|m| m.has_focus(field)), "focused once more");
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
    let sense = h
        .query_all_by_label_contains("Name the word's sense")
        .count();
    assert!(sense > 0, "the sense pass switch");
}

/// The AI tab keeps the work behind the field under its own switch.
#[test]
fn the_ai_tab_shows_the_background_work_switch() {
    let (mut h, _pane, _shelves) = recalling("ready");
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Ai)));
    h.run_steps(3);
    assert_eq!(h.state().settings_window().tab(), Tab::Ai);
    let section = h.query_all_by_label_contains("Background work").count();
    assert!(section > 0, "its own section");
    let switch = h
        .query_all_by_label_contains("List background work in the corner")
        .count();
    assert!(switch > 0, "the switch itself");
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
    // The stack's list still carries it, so nothing reports it stopped.
    let state = h.state().session().study_mode();
    let listed = mareader_engine::activity::of_study(state, false);
    assert!(
        listed.iter().any(|a| a.said.contains("quick")),
        "the parked check is still listed: {:?}",
        listed.iter().map(|a| a.said.as_str()).collect::<Vec<_>>()
    );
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

/// The `✕` satellite: it shows only while a check runs, and it drops the
/// request without spending a heart or closing the field.
#[test]
fn the_cross_stops_a_check_and_the_field_stays_open() {
    use mareader_ui_egui::study_mode::recall::STOP;

    let (mut h, pane, _shelves) = recalling("silent");
    click(&mut h, "quick");
    assert!(h.query_by_label(STOP).is_none(), "no cross while idle");
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| recall(h, pane).is_some_and(Recalling::busy)),
        "the check runs"
    );
    h.run_steps(2);
    h.get_by_label(STOP).click();
    h.run_steps(3);
    let kept = recall(&h, pane).expect("the field stays open");
    assert!(kept.judging().is_none(), "the check stopped");
    assert_eq!(kept.recall.attempts, 0, "no heart spent");
    assert_eq!(kept.recall.phase, Phase::Input, "ready for another go");
    assert!(h.query_by_label(STOP).is_none(), "the cross goes with it");
    // The stopped request never lands late.
    h.run_steps(30);
    assert_eq!(phase(&h, pane), Some(Phase::Input), "nothing landed");
}

/// The cross belongs to the check alone. Once it has stopped the check, the
/// card the app is still writing shows no cross: the `?` is the only block
/// beside the hearts, and never the two together.
#[test]
fn a_card_the_app_writes_shows_no_cross() {
    use mareader_ui_egui::focus_ring::painted_recalls;
    use mareader_ui_egui::study_mode::recall::STOP;

    let (mut h, pane, _shelves) = recalling("slow");
    slow_cards(&mut h);
    open_field(&mut h, "quick");
    answer(&mut h, "slow");
    let checking = |h: &H| recall(h, pane).is_some_and(|r| r.judging().is_some());
    assert!(wait(&mut h, checking), "the check runs");
    assert!(h.query_by_label(STOP).is_some(), "the cross shows");
    assert!(
        h.query_by_label(UNSURE).is_none(),
        "and the ? steps aside while it checks"
    );
    h.get_by_label(STOP).click();
    h.run_steps(2);
    let kept = recall(&h, pane).expect("the field stays open");
    assert!(kept.judging().is_none(), "the check stopped");
    assert!(kept.writing_back(), "the card is still being written");
    assert!(h.query_by_label(STOP).is_none(), "no cross without a check");
    assert!(
        h.query_by_label(UNSURE).is_some(),
        "the ? is back, beside no cross"
    );
    assert!(
        painted_recalls(&h.ctx, pane).is_empty(),
        "and the app's own work wears no ring"
    );
    // A place nobody answered is let go, not parked on the card's account.
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    assert_eq!(
        h.state().session().study_mode().parked_len(),
        0,
        "nothing waits"
    );
    h.run_steps(4);
    assert!(
        painted_recalls(&h.ctx, pane).is_empty(),
        "and nothing rings"
    );
}

/// The sense pass is off unless the reader asks: the card is asked for the
/// moment the field opens, from the word and its sentence alone.
#[test]
fn with_no_sense_pass_the_card_is_written_at_the_open() {
    use mareader_ui_egui::focus_ring::painted_recalls;

    let (mut h, pane, _shelves) = recalling("silent");
    assert!(!h.state().settings().study.mode.sense, "off unless asked");
    slow_cards(&mut h);
    open_field(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opens");
    assert!(open.writing_back(), "the card is asked for at once");
    assert!(open.sense().is_none(), "and no sense is named");
    assert!(open.judging().is_none(), "no check is out");
    h.run_steps(2);
    assert!(painted_recalls(&h.ctx, pane).is_empty(), "nothing rings");
}

/// A card already being written when the field goes, on a place nobody
/// answered, still lands: it is kept, nothing shows for it, and the next open
/// of that word finds it ready.
#[test]
fn a_card_written_for_a_closed_field_is_kept() {
    use mareader_ui_egui::focus_ring::painted_recalls;
    use mareader_ui_egui::study_mode::recall::STOP;

    let (mut h, pane, _shelves) = recalling("slow");
    slow_cards(&mut h);
    open_field(&mut h, "quick");
    answer(&mut h, "slow");
    let checking = |h: &H| recall(h, pane).is_some_and(|r| r.judging().is_some());
    assert!(wait(&mut h, checking), "the check runs");
    h.get_by_label(STOP).click();
    h.run_steps(2);
    let kept = recall(&h, pane).expect("the field stays open");
    assert!(
        kept.judging().is_none() && kept.writing_back(),
        "a card is out and no check is"
    );
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    assert_eq!(
        h.state().session().study_mode().parked_len(),
        0,
        "nothing waits under the field"
    );
    // The card lands with no field to watch it.
    std::thread::sleep(Duration::from_millis(260));
    h.run_steps(4);
    assert!(painted_recalls(&h.ctx, pane).is_empty(), "nothing rings");
    click(&mut h, "quick");
    let again = recall(&h, pane).expect("the recall opens again");
    assert!(again.back.is_some(), "the card written behind is kept");
    assert!(!again.writing_back(), "and nothing is asked for it");
}

/// Closing the field leaves the check running, and its word wears a turning
/// rainbow until the reader comes back to it.
#[test]
fn a_check_keeps_running_when_the_field_closes_and_its_ring_turns() {
    use mareader_ui_egui::focus_ring::{RecallRing, painted_recalls};

    let (mut h, pane, _shelves) = recalling("silent");
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| recall(h, pane).is_some_and(Recalling::busy)),
        "the check runs"
    );
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    h.run_steps(2);
    let ring = |h: &H| {
        painted_recalls(&h.ctx, pane)
            .into_iter()
            .find(|(m, _)| m.page == page && m.start == start)
    };
    let (mark, first) = ring(&h).expect("its word wears a ring");
    assert_eq!(mark.ring, RecallRing::Working, "still working");
    assert_eq!(
        h.state().session().study_mode().parked_len(),
        1,
        "it waits in the background"
    );
    h.run_steps(8);
    let (again, later) = ring(&h).expect("still working");
    assert_eq!(again.ring, RecallRing::Working);
    assert!(
        later.travel != first.travel,
        "the rainbow turns: {first:?} -> {later:?}"
    );
}

/// A check that finishes stops its ring where it was turning, and the ring
/// keeps the colours it stopped on rather than jumping to new ones.
#[test]
fn a_finished_check_stops_its_ring_where_it_turned() {
    use mareader_ui_egui::focus_ring::{RecallRing, painted_recalls};

    let (mut h, pane, _shelves) = recalling("slow");
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    let ring = |h: &H| {
        painted_recalls(&h.ctx, pane)
            .into_iter()
            .find(|(m, _)| m.page == page && m.start == start)
    };
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| recall(h, pane).is_some_and(Recalling::busy)),
        "the check runs"
    );
    let (mark, before) = ring(&h).expect("its ring turns while the check runs");
    assert_eq!(mark.ring, RecallRing::Working, "turning");
    h.run_steps(3);
    let later = ring(&h).map(|(_, look)| look.travel).expect("a ring");
    assert!(later > before.travel, "the rainbow turns: {before:?}");

    // The field closes, so the verdict lands unread and the ring holds.
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    h.state_mut().set_option("animations", "true").unwrap();
    let landed = |h: &H| ring(h).is_some_and(|(m, _)| m.ring == RecallRing::Ready);
    assert!(wait(&mut h, landed), "the verdict lands unread");
    let at_ready = ring(&h).map(|(_, look)| look.travel).expect("a ring");
    assert!(
        (at_ready - later).abs() < 1.0,
        "it keeps the place it turned to: {later} -> {at_ready}"
    );
    h.run_steps(40);
    let stopped = ring(&h).map(|(_, look)| look.travel).expect("a ring");
    h.run_steps(10);
    let still = ring(&h).map(|(_, look)| look.travel).expect("a ring");
    assert_eq!(stopped, still, "stopped where it turned");
}

/// A ring hands over when its word takes the keyboard: it dims away over a
/// few frames instead of popping out, and comes back the same way.
#[test]
fn a_ring_dims_away_instead_of_popping() {
    use mareader_ui_egui::focus_ring::{RecallRing, painted_recalls};

    let (mut h, pane, _shelves) = recalling("slow");
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    let ring = |h: &H| {
        painted_recalls(&h.ctx, pane)
            .into_iter()
            .find(|(m, _)| m.page == page && m.start == start)
    };
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| recall(h, pane).is_some_and(Recalling::busy)),
        "the check runs"
    );
    h.key_press(egui::Key::Escape);
    let landed = |h: &H| ring(h).is_some_and(|(m, _)| m.ring == RecallRing::Ready);
    assert!(wait(&mut h, landed), "the verdict lands, unread");
    h.state_mut().set_option("animations", "true").unwrap();
    h.run_steps(20);
    let before = ring(&h).map(|(_, look)| look.strength).expect("a ring");
    assert!(before > 0.7, "a still rainbow waits: {before}");

    // Clicked, the words field takes over and the ring dims away.
    tap(&mut h, "quick");
    let mut dimming = Vec::new();
    for _ in 0..200 {
        let Some(seen) = ring(&h).map(|(_, look)| look.strength) else {
            break;
        };
        dimming.push(seen);
        h.run_steps(1);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        dimming.len() > 3,
        "dimming over frames, not popping: {dimming:?}"
    );
    assert!(
        dimming[3] < before * 0.95,
        "and it really is dimming: {dimming:?}"
    );
    assert!(
        dimming.windows(2).all(|w| w[1] <= w[0] + 1e-6),
        "and only ever dimmer: {dimming:?}"
    );
    assert!(ring(&h).is_none(), "then the theme ring alone");

    // Closed again, read now: the red comes up the same way, dim then deep.
    h.key_press(egui::Key::Escape);
    let mut warming: Vec<(f32, egui::Color32)> = Vec::new();
    for _ in 0..300 {
        if let Some((mark, look)) = ring(&h)
            && mark.ring == (RecallRing::Wrong { left: 2 })
        {
            warming.push((look.strength * look.mix, look.colour));
        }
        h.run_steps(1);
        std::thread::sleep(Duration::from_millis(1));
        if warming.len() > 40 {
            break;
        }
    }
    assert!(
        warming.len() > 3,
        "red comes up over frames, not in one: {warming:?}"
    );
    let first = warming.first().map(|w| w.0).unwrap_or(0.0);
    let last = warming.last().map(|w| w.0).unwrap_or(0.0);
    assert!(first < last * 0.8, "it comes up: {first} -> {last}");
    assert!(
        warming.windows(2).all(|w| w[1].0 >= w[0].0 - 1e-6),
        "and only ever redder: {warming:?}"
    );
    let c = warming.last().map(|w| w.1).expect("a red ring on its word");
    assert!(
        c.r() > c.g() && c.r() > c.b(),
        "and it is red: {} {} {}",
        c.r(),
        c.g(),
        c.b()
    );
}

/// A miss kept in the background paints its word red, and the hearts it cost
/// stay spent when the reader opens it again.
#[test]
fn a_miss_kept_in_the_background_goes_red_and_keeps_its_hearts() {
    use mareader_ui_egui::focus_ring::{RecallRing, painted_recalls};

    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Result)),
        "judged"
    );
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    h.run_steps(2);
    let marks = painted_recalls(&h.ctx, pane);
    let mark = marks
        .iter()
        .find(|(m, _)| m.page == page && m.start == start)
        .map(|(m, _)| *m)
        .expect("its word wears a ring");
    assert_eq!(mark.ring, RecallRing::Wrong { left: 2 }, "one heart gone");

    // Clicked again: the heart is still spent and the theme ring takes over.
    click(&mut h, "quick");
    h.run_steps(3);
    let kept = recall(&h, pane).expect("it opens again");
    assert_eq!(kept.recall.attempts, 1, "the heart stays spent");
    assert_eq!(
        kept.recall.verdict,
        Some(Verdict::Wrong),
        "and the miss is still there"
    );
    // The rainbow hands over to the theme ring instead of popping away.
    let handed = |h: &H| {
        !painted_recalls(&h.ctx, pane)
            .into_iter()
            .any(|(m, _)| (m.page, m.start) == (page, start))
    };
    assert!(wait(&mut h, handed), "the open word wears the theme ring");
}

/// A right answer judged without its field holds a still rainbow, and a click
/// brings the waiting question back.
#[test]
fn a_correct_word_read_wears_a_green_ring() {
    use mareader_ui_egui::focus_ring::{RecallRing, painted_recalls};

    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    answer(&mut h, "right");
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Ask)),
        "correct"
    );
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    h.run_steps(2);
    let ring = |h: &H| {
        painted_recalls(&h.ctx, pane)
            .into_iter()
            .find(|(m, _)| m.page == page && m.start == start)
    };
    let (mark, _) = ring(&h).expect("its word wears a ring");
    assert_eq!(mark.ring, RecallRing::Right, "read, and right");
    h.run_steps(8);
    let (still, _) = ring(&h).expect("still waiting");
    assert_eq!(still.ring, RecallRing::Right, "green, not a rainbow");

    click(&mut h, "quick");
    h.run_steps(3);
    assert_eq!(phase(&h, pane), Some(Phase::Ask), "the result comes back");
}

/// A right answer keeps its green ring in focus, and keeps it on the word
/// once the field goes: the theme accent never takes it over.
#[test]
fn a_right_answer_stays_green_in_focus() {
    use mareader_ui_egui::focus_ring::{RecallRing, painted_recalls, painted_tint};

    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    assert!(
        painted_tint(&h.ctx, pane).is_none(),
        "the theme accent, before an answer"
    );
    answer(&mut h, "right");
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Ask)),
        "correct"
    );
    h.run_steps(2);
    let green = painted_tint(&h.ctx, pane).expect("a colour of its own");
    assert!(
        green.g() > green.r() && green.g() > green.b(),
        "green in focus, not the accent blue: {green:?}"
    );
    let handed = |h: &H| {
        !painted_recalls(&h.ctx, pane)
            .into_iter()
            .any(|(m, _)| (m.page, m.start) == (page, start))
    };
    assert!(wait(&mut h, handed), "one ring, not two");

    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    h.run_steps(2);
    assert!(
        painted_tint(&h.ctx, pane).is_none(),
        "the field's ring went"
    );
    let ring = painted_recalls(&h.ctx, pane)
        .into_iter()
        .find(|(m, _)| m.page == page && m.start == start)
        .map(|(m, _)| m.ring);
    assert_eq!(ring, Some(RecallRing::Right), "and the word keeps green");
    h.run_steps(8);
    let again = painted_recalls(&h.ctx, pane)
        .into_iter()
        .find(|(m, _)| m.page == page && m.start == start)
        .map(|(m, _)| m.ring);
    assert_eq!(again, Some(RecallRing::Right), "it does not go away");
}

/// Closing an input that was never answered leaves no ring on its word.
#[test]
fn closing_an_unanswered_input_paints_no_rainbow_ring() {
    use mareader_ui_egui::focus_ring::painted_recalls;

    let (mut h, pane, _shelves) = recalling("ready");
    h.state_mut().set_option("animations", "true").unwrap();
    h.run_steps(2);
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    assert!(!open.busy(), "nothing is being checked");
    h.key_press(egui::Key::Escape);
    for frame in 0..24 {
        h.run_steps(1);
        let ring = painted_recalls(&h.ctx, pane)
            .into_iter()
            .find(|(m, _)| m.page == page && m.start == start);
        assert!(
            ring.is_none(),
            "no ring on an unanswered word: {ring:?} at {frame}"
        );
    }
    assert!(recall(&h, pane).is_none(), "the field went");
}

/// Two tries, the field closed, the mode toggled off and on: the hearts the
/// word spent are still spent, because an hour has not passed.
#[test]
fn a_toggled_mode_keeps_the_hearts_a_word_spent() {
    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    for n in 1..=2 {
        answer(&mut h, "slow");
        assert!(
            wait(&mut h, |h| recall(h, pane).map(|r| r.recall.attempts)
                == Some(n)),
            "try {n} judged"
        );
        h.run_steps(2);
    }
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    assert_eq!(
        h.state().session().study_mode().parked_len(),
        1,
        "one heart left, parked"
    );

    // Reactive off, then straight back on: a minute, not an hour.
    for mode in ["off", "reactive"] {
        h.state_mut().set_option("study_mode", mode).unwrap();
        h.run_steps(3);
    }
    click(&mut h, "quick");
    h.run_steps(3);
    let kept = recall(&h, pane).map(|r| r.recall.attempts);
    assert_eq!(kept, Some(2), "the two hearts stay spent");
}

/// What was typed while a check ran is still in the field when it is opened
/// again, so the reader sees the answer they gave.
#[test]
fn the_answer_is_still_in_the_field_when_it_is_opened_again() {
    use crate::common::spot;
    use egui::{Event, Modifiers, PointerButton};
    use mareader_ui_egui::study_mode::recall::painted_text;

    let (mut h, pane, _shelves) = recalling("silent");
    click(&mut h, "quick");
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| recall(h, pane).is_some_and(Recalling::busy)),
        "the check runs"
    );
    h.run_steps(2);
    assert_eq!(
        painted_text(&h.ctx, pane).as_deref(),
        Some("slow"),
        "the field keeps it while it is checked"
    );
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    // Open it by hand: the check is out, so `Harness::run` would spin.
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
    h.run_steps(3);
    assert!(recall(&h, pane).is_some(), "it opens again");
    assert_eq!(
        painted_text(&h.ctx, pane).as_deref(),
        Some("slow"),
        "and the answer is back with it"
    );
}

/// A verdict that lands with the field closed is not a red word: it waits as
/// a still rainbow until the reader opens it.
#[test]
fn a_verdict_that_lands_unread_waits_as_rainbow_then_goes_red() {
    use mareader_ui_egui::focus_ring::{RecallRing, painted_recalls};

    let (mut h, pane, _shelves) = recalling("slow");
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    answer(&mut h, "slow");
    // The judge answers a moment later; close the field while it thinks.
    h.key_press(egui::Key::Escape);
    let landed = |h: &H| {
        h.state()
            .session()
            .study_mode()
            .recalls(pane)
            .into_iter()
            .any(|r| r.recall.phase == Phase::Result)
    };
    assert!(wait(&mut h, landed), "the verdict lands without its field");
    h.run_steps(2);
    let ring = |h: &H| {
        painted_recalls(&h.ctx, pane)
            .into_iter()
            .find(|(m, _)| m.page == page && m.start == start)
            .map(|(m, _)| m.ring)
    };
    assert_eq!(
        ring(&h),
        Some(RecallRing::Ready),
        "unread, so still a rainbow"
    );

    // Opened and read: only now is it a miss.
    click(&mut h, "quick");
    h.run_steps(3);
    assert_eq!(phase(&h, pane), Some(Phase::Result), "the result is there");
    let handed = |h: &H| {
        !painted_recalls(&h.ctx, pane)
            .into_iter()
            .any(|(m, _)| (m.page, m.start) == (page, start))
    };
    assert!(
        wait(&mut h, handed),
        "open, so the theme ring, not a recall ring"
    );

    // Closed again, now that it has been read: red.
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    h.run_steps(2);
    assert_eq!(
        ring(&h),
        Some(RecallRing::Wrong { left: 2 }),
        "read, so red"
    );
}

/// Rings belong to the mode: with Reactive off, a kept word paints nothing.
#[test]
fn the_red_ring_waits_for_the_mode_to_come_back() {
    use mareader_ui_egui::focus_ring::{RecallRing, painted_recalls};

    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Result)),
        "judged"
    );
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    h.run_steps(2);
    let ring = |h: &H| {
        painted_recalls(&h.ctx, pane)
            .into_iter()
            .find(|(m, _)| m.page == page && m.start == start)
            .map(|(m, _)| m.ring)
    };
    assert_eq!(ring(&h), Some(RecallRing::Wrong { left: 2 }), "a miss");

    h.state_mut().set_option("study_mode", "off").unwrap();
    assert!(
        wait(&mut h, |h| ring(h).is_none()),
        "no ring with the mode off"
    );

    h.state_mut().set_option("study_mode", "reactive").unwrap();
    assert!(
        wait(&mut h, |h| ring(h) == Some(RecallRing::Wrong { left: 2 })),
        "and it is back, its heart still spent"
    );
}

/// "I don't know" then a closed field: the word keeps its red ring, and comes
/// back to be ended until the reader presses *Got it*.
#[test]
fn a_revealed_word_keeps_its_red_ring_until_got_it() {
    use mareader_ui_egui::focus_ring::{RecallRing, painted_recalls};

    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    h.get_by_label(UNSURE).click();
    h.run_steps(3);
    assert_eq!(phase(&h, pane), Some(Phase::Revealed));
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    h.run_steps(3);
    assert!(
        recalled(&h, pane).is_empty(),
        "the answer is not saved behind the reader's back"
    );
    let ring = |h: &H| {
        painted_recalls(&h.ctx, pane)
            .into_iter()
            .find(|(m, _)| m.page == page && m.start == start)
            .map(|(m, _)| m.ring)
    };
    assert_eq!(
        ring(&h),
        Some(RecallRing::Wrong { left: 0 }),
        "every heart spent: red, and it stays"
    );
    h.run_steps(8);
    assert_eq!(ring(&h), Some(RecallRing::Wrong { left: 0 }), "still red");
    // The word comes back to be ended, not to be tried again.
    click(&mut h, "quick");
    h.run_steps(3);
    assert_eq!(phase(&h, pane), Some(Phase::Revealed), "the answer returns");
    assert!(h.query_by_label(GOT_IT).is_some(), "with Got it beside it");
    h.get_by_label(GOT_IT).click();
    h.run_steps(3);
    assert!(recall(&h, pane).is_none(), "the recall ends");
    assert_eq!(recalled(&h, pane), [Outcome::Missed], "kept as missed");
    assert_eq!(ring(&h), None, "and its ring goes with it");
    click(&mut h, "quick");
    assert!(recall(&h, pane).is_none(), "the word stays settled");
}

/// "I don't know" spends the hearts of the place it is given up at: that spot
/// keeps no shade for the hour, and the same word elsewhere opens whole and
/// answers as any other.
#[test]
fn giving_up_on_a_word_leaves_the_same_word_elsewhere_answerable() {
    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    h.get_by_label(UNSURE).click();
    h.run_steps(3);
    assert_eq!(phase(&h, pane), Some(Phase::Revealed));
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    let spent_out = |h: &H| mareader_ui_egui::study_mode::spent_out(h.state().session(), pane);
    assert!(
        spent_out(&h).contains(&(page, start)),
        "the place given up on keeps no shade"
    );
    h.state_mut().set_option("study_mode", "off").unwrap();
    h.run_steps(4);
    assert!(
        spent_out(&h).is_empty(),
        "the shade is the mode's, like the ring"
    );
    h.state_mut().set_option("study_mode", "reactive").unwrap();
    h.run_steps(4);
    assert!(
        spent_out(&h).contains(&(page, start)),
        "and it comes back spent"
    );

    // The sample's pages repeat the line, so page 1 has the same word.
    h.state_mut()
        .queue(Sent::Engine(Command::GoTo { pane, page: 1 }));
    h.run_steps(6);
    click_on(&mut h, 1, "quick");
    h.run_steps(3);
    let again = recall(&h, pane).expect("the same word elsewhere still opens");
    assert_ne!(
        (again.word.page, again.word.chars.start),
        (page, start),
        "a different place"
    );
    assert_eq!(again.recall.attempts, 0, "with every heart of its own");
    answer(&mut h, "right");
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Ask)),
        "and it can be answered"
    );
}

/// A check that lands says nothing: its result is on the word already.
#[test]
fn a_check_that_lands_toasts_nothing() {
    let (mut h, pane, _shelves) = recalling("ready");
    h.state_mut().queue(Sent::Engine(Command::SetField {
        path: "study.mode.ask_memorize".into(),
        value: "false".into(),
    }));
    h.run_steps(2);
    click(&mut h, "quick");
    answer(&mut h, "right");
    let saved = |h: &H| recalled(h, pane) == [Outcome::Memorized];
    assert!(wait(&mut h, saved), "the word is kept at once");
    h.run_steps(6);
    let (toasts, _) = h.state().toasts();
    let said: Vec<&str> = toasts.iter().map(|t| t.message.as_str()).collect();
    assert!(
        said.iter().all(|m| !m.contains("checking")),
        "no stopped-check news for work that landed: {said:?}"
    );
}

/// A check that really stops is not a success: no green check for it.
#[test]
fn a_stopped_check_toasts_in_amber() {
    use mareader_engine::toast::Tone;

    let (mut h, pane, _shelves) = recalling("silent");
    click(&mut h, "quick");
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| recall(h, pane).is_some_and(Recalling::busy)),
        "the check runs"
    );
    h.state_mut().set_option("study_mode", "off").unwrap();
    h.run_steps(6);
    let (toasts, _) = h.state().toasts();
    let stopped = toasts
        .iter()
        .find(|t| t.message.contains("Stopped checking"));
    let toast = stopped.expect("the stopped check is said");
    assert_eq!(toast.tone, Tone::Warning, "amber, not a green check");
}

/// Closing the field does not stop the check, and the AI stack says so: no
/// "Stopped checking" for work that is still out there.
#[test]
fn a_parked_check_is_still_listed_in_the_ai_stack() {
    let (mut h, pane, _shelves) = recalling("silent");
    click(&mut h, "quick");
    answer(&mut h, "slow");
    assert!(
        wait(&mut h, |h| recall(h, pane).is_some_and(Recalling::busy)),
        "the check runs"
    );
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    // The stack's list still carries it, so nothing reports it stopped.
    let state = h.state().session().study_mode();
    let listed = mareader_engine::activity::of_study(state, false);
    assert!(
        listed.iter().any(|a| a.said.contains("quick")),
        "the parked check is still listed: {:?}",
        listed.iter().map(|a| a.said.as_str()).collect::<Vec<_>>()
    );
}

/// A word is its place's business: a right answer kept at one place is over
/// there and nowhere else. The same word at another place opens whole, and a
/// place left without an answer records nothing and wears no ring.
#[test]
fn keeping_a_word_at_one_place_leaves_the_same_word_elsewhere_alone() {
    use mareader_ui_egui::focus_ring::painted_recalls;

    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    answer(&mut h, "right");
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Ask)),
        "correct"
    );
    h.run_steps(2);
    assert!(
        h.query_by_label(KEEP).is_some(),
        "the ask offers Keep practising"
    );
    // What that button sends: the recall ends, nothing waits.
    let keep = mareader_engine::study_mode::Action::Recall {
        pane,
        ask: mareader_engine::study_mode::Ask::Finish(Outcome::Learning),
    };
    h.state_mut().queue(Sent::Engine(Command::StudyMode(keep)));
    h.run_steps(3);
    assert!(recall(&h, pane).is_none(), "the recall ends at its place");
    assert_eq!(recalled(&h, pane), [Outcome::Learning], "kept as learning");
    assert_eq!(
        h.state().session().study_mode().parked_len(),
        0,
        "nothing waits in the background"
    );

    // The sample's pages repeat the line, so page 1 has the same word.
    h.state_mut()
        .queue(Sent::Engine(Command::GoTo { pane, page: 1 }));
    h.run_steps(6);
    click_on(&mut h, 1, "quick");
    h.run_steps(3);
    let again = recall(&h, pane).expect("it opens on the other page");
    let other = (again.word.page, again.word.chars.start);
    assert_ne!(other, (page, start), "a different place");
    assert_eq!(again.recall.attempts, 0, "all three hearts of its own");
    assert_eq!(again.recall.verdict, None, "and nothing judged here");

    // Left without an answer: that place learns nothing, wears nothing.
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    assert_eq!(
        h.state().session().study_mode().parked_len(),
        0,
        "no recall waits for the word at that place"
    );
    assert_eq!(
        recalled(&h, pane),
        [Outcome::Learning],
        "and nothing more is recorded"
    );
    h.run_steps(2);
    let ring = painted_recalls(&h.ctx, pane)
        .into_iter()
        .find(|(mark, _)| (mark.page, mark.start) == other);
    assert!(ring.is_none(), "the untouched place wears no ring");
}

#[test]
fn a_failed_check_leaves_the_word_bare() {
    use mareader_ui_egui::focus_ring::painted_recalls;

    let (mut h, pane, _shelves) = recalling("failing");
    h.state_mut().set_option("recall", "quick:right").unwrap();
    assert!(
        wait(&mut h, |h| phase(h, pane) == Some(Phase::Failed)),
        "the judge fails"
    );
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    h.run_steps(4);
    let parked = h.state().session().study_mode().recalls(pane);
    assert_eq!(parked.len(), 1, "the place still waits for a try");
    let failed = parked.first().is_some_and(|r| r.failure.is_some());
    assert!(failed, "and its check never landed");
    assert!(
        painted_recalls(&h.ctx, pane).is_empty(),
        "no ring of any kind, not even the rainbow"
    );
}

/// The recall surface floats whole: the window never cuts it, nor a pane.
#[test]
fn the_recall_surface_is_never_cut_by_a_pane() {
    use mareader_ui_egui::study_mode::recall::surface;

    let (mut h, pane, _shelves) = recalling("ready");
    click(&mut h, "quick");
    assert!(recall(&h, pane).is_some(), "the recall opens");
    h.run_steps(6);
    let window = h.ctx.content_rect();
    let shown = surface(&h.ctx, pane).expect("the surface painted");
    assert!(window.contains_rect(shown), "{shown:?} inside {window:?}");
    crate::common::scroll(&mut h, -140.0);
    h.run_steps(4);
    if let Some(low) = surface(&h.ctx, pane) {
        assert!(window.contains_rect(low), "{low:?} inside {window:?}");
    }
}

/// The app's own warm-up is quiet: a card written behind the open field turns
/// no ring while no check is out. The field says so on its satellite bar.
#[test]
fn a_card_written_behind_the_field_turns_no_ring() {
    use mareader_ui_egui::focus_ring::painted_recalls;

    let (mut h, pane, _shelves) = recalling("silent");
    stuck_cards(&mut h);
    open_field(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opens");
    assert!(open.writing_back(), "the card is written behind the field");
    assert!(open.judging().is_none(), "and no check is out");
    h.get_by_label(UNSURE).click();
    for _ in 0..6 {
        h.run_steps(1);
        assert!(
            painted_recalls(&h.ctx, pane).is_empty(),
            "the card written behind the field shows no ring"
        );
    }
}

/// With the out-of-view filter off, a verdict's line keeps its five seconds
/// with the word showing, and *View* opens its field again on it.
#[test]
fn a_verdict_found_in_view_keeps_its_line_and_view_opens_the_field() {
    let (mut h, pane, _shelves) = recalling("slow");
    field(&mut h, "ai.progress_out_of_view", "false");
    open_field(&mut h, "quick");
    assert!(recall(&h, pane).is_some(), "the field opens");
    // A miss keeps the recall open on its verdict; a hit would end it.
    answer(&mut h, "slow");
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    let checked = |h: &H| {
        h.state()
            .session()
            .study_mode()
            .recalls(pane)
            .into_iter()
            .any(|r| r.recall.phase == Phase::Result)
    };
    assert!(wait(&mut h, checked), "the verdict lands without its field");
    assert!(
        wait(&mut h, |h| h.query_by_label(STACK).is_some()),
        "its line stays in the corner"
    );
    h.get_by_label(STACK).hover();
    h.run_steps(20);
    h.get_by_label_contains("Answer checked · “quick”");
    h.get_by_label(VIEW).click();
    h.run_steps(10);
    assert!(recall(&h, pane).is_some(), "the field opens again");
    assert_eq!(phase(&h, pane), Some(Phase::Result), "on its verdict");
}

/// A right answer left behind its field keeps its line with *View*, as a miss
/// does, and its word waits as a still rainbow — one rule for both verdicts.
#[test]
fn a_right_verdict_left_behind_its_field_keeps_its_line() {
    use mareader_ui_egui::focus_ring::{RecallRing, painted_recalls};

    let (mut h, pane, _shelves) = recalling("slow");
    open_field(&mut h, "quick");
    let open = recall(&h, pane).expect("the recall opened");
    let (page, start) = (open.word.page, open.word.chars.start);
    answer(&mut h, "right");
    // The field goes while the check is still out there.
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    let checked = |h: &H| {
        h.state()
            .session()
            .study_mode()
            .recalls(pane)
            .into_iter()
            .any(Recalling::checked)
    };
    assert!(wait(&mut h, checked), "the verdict lands without its field");
    let ring = |h: &H| {
        painted_recalls(&h.ctx, pane)
            .into_iter()
            .find(|(m, _)| m.page == page && m.start == start)
            .map(|(m, _)| m.ring)
    };
    h.run_steps(2);
    let still = ring(&h);
    assert_eq!(still, Some(RecallRing::Ready), "unread: the still rainbow");
    assert!(
        wait(&mut h, |h| h.query_by_label(STACK).is_some()),
        "its line is there, as a miss's is"
    );
    h.get_by_label(STACK).hover();
    h.run_steps(20);
    h.get_by_label_contains("Answer checked · “quick”");
    h.get_by_label(VIEW).click();
    h.run_steps(10);
    assert!(recall(&h, pane).is_some(), "the field opens again");
    assert_eq!(
        phase(&h, pane),
        Some(Phase::Ask),
        "on its verdict, kept or not"
    );
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes again"
    );
    h.run_steps(2);
    let read = ring(&h);
    assert_eq!(
        read,
        Some(RecallRing::Right),
        "read, and right: green, where a read miss goes red"
    );
}

/// The card written behind the field is a line only when asked for, and
/// *Cancel* on it stops it; the next answer asks for it again.
#[test]
fn a_card_cancelled_from_the_corner_is_asked_again_at_the_answer() {
    let (mut h, pane, _shelves) = recalling("ready");
    stuck_cards(&mut h);
    field(&mut h, "ai.progress_helpers", "true");
    h.state_mut().set_option("recall", "quick").unwrap();
    h.run_steps(6);
    assert!(
        recall(&h, pane).is_some_and(Recalling::writing_back),
        "the card is being written behind the field"
    );
    h.get_by_label(STACK).hover();
    h.run_steps(20);
    h.get_by_label_contains("Writing the card · “quick”");
    h.get_by_label(STACK_CANCEL).click();
    h.run_steps(6);
    assert!(
        !recall(&h, pane).is_some_and(Recalling::writing_back),
        "it stops"
    );
    // A miss keeps the recall open: a hit would end it on the verdict.
    answer_again(&mut h, "slow");
    h.run_steps(4);
    assert!(
        recall(&h, pane).is_some_and(Recalling::writing_back),
        "the answer asks for the card again"
    );
}

/// Unasked, the card behind the field is no line at all.
#[test]
fn a_card_behind_the_field_keeps_out_of_the_corner() {
    let (mut h, pane, _shelves) = recalling("ready");
    stuck_cards(&mut h);
    h.state_mut().set_option("recall", "quick").unwrap();
    h.run_steps(6);
    assert!(
        recall(&h, pane).is_some_and(Recalling::writing_back),
        "the card is being written"
    );
    h.run_steps(4);
    if h.query_by_label(STACK).is_some() {
        h.get_by_label(STACK).hover();
        h.run_steps(20);
    }
    assert!(
        h.query_by_label_contains("Writing the card").is_none(),
        "quiet by default"
    );
}

/// A card being written is a line whether the field stands open or not: with
/// the unanswered field gone the work goes on, and so does its line.
#[test]
fn a_helper_line_outlives_the_field_it_was_opened_with() {
    use mareader_engine::activity::Kind;

    let (mut h, pane, _shelves) = recalling("ready");
    stuck_cards(&mut h);
    field(&mut h, "ai.progress_helpers", "true");
    h.state_mut().set_option("recall", "quick").unwrap();
    h.run_steps(6);
    assert!(
        recall(&h, pane).is_some_and(Recalling::writing_back),
        "the card is being written behind the field"
    );
    h.get_by_label(STACK).hover();
    h.run_steps(20);
    h.get_by_label_contains("Writing the card · “quick”");
    // The field goes unanswered: the card is still owed, and still runs.
    h.key_press(egui::Key::Escape);
    assert!(
        wait(&mut h, |h| recall(h, pane).is_none()),
        "the field goes"
    );
    h.run_steps(4);
    let writing = |h: &H| {
        let now = h.ctx.input(|i| i.time);
        let jobs = h.state().session().activities(now);
        jobs.iter().any(|job| matches!(job.key.kind(), Kind::Warm))
    };
    assert!(
        writing(&h),
        "the card outlives the field it was opened with"
    );
    assert!(
        h.query_by_label(STACK).is_some(),
        "and keeps its place in the corner"
    );
    h.get_by_label(STACK).hover();
    h.run_steps(20);
    h.get_by_label_contains("Writing the card · “quick”");
    h.get_by_label(STACK_CANCEL).click();
    h.run_steps(6);
    assert!(!writing(&h), "the cross still stops it");
}

/// The sense named before an answer is a line only when asked for, and
/// *Cancel* on it stops it; the next answer asks for it again.
#[test]
fn a_sense_cancelled_from_the_corner_is_asked_again_at_the_answer() {
    let (mut h, pane, _shelves) = recalling("silent");
    h.state_mut().set_option("study_judge", "naming").unwrap();
    field(&mut h, "study.mode.sense", "true");
    field(&mut h, "ai.progress_helpers", "true");
    h.state_mut().set_option("recall", "quick").unwrap();
    h.run_steps(8);
    assert!(
        recall(&h, pane).is_some_and(Recalling::naming_sense),
        "the sense is being named"
    );
    h.get_by_label(STACK).hover();
    h.run_steps(20);
    h.get_by_label_contains("Naming the sense · “quick”");
    h.get_by_label(STACK_CANCEL).click();
    h.run_steps(6);
    assert!(
        !recall(&h, pane).is_some_and(Recalling::naming_sense),
        "it stops"
    );
    answer_again(&mut h, "slow");
    h.run_steps(4);
    assert!(
        recall(&h, pane).is_some_and(Recalling::naming_sense),
        "the answer asks for the sense again"
    );
}
