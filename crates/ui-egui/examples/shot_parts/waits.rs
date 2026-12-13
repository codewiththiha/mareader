//! The shot's waits on work done off the frame: a dictionary entry, a study
//! deck at the gate, and a recall's back and verdict.

use std::time::{Duration, Instant};

use egui_kittest::Harness;
use mareader_engine::study_mode::DeckState;
use mareader_study::mode::Mode;
use mareader_ui_egui::MareaderApp;

type H<'a> = Harness<'a, MareaderApp>;

/// Waits until the open dictionary card has a real entry.
pub fn dictionary(harness: &mut H<'_>) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        harness.run_steps(1);
        if let Some(answers) = harness.state().dict().card_answers() {
            if answers.is_empty() {
                return Err("dictionary lookup: no entry found".into());
            }
            harness.run_steps(4);
            return Ok(());
        }
        if Instant::now() > until {
            return Err("dictionary lookup: timed out".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Steps until the focused pane's deck or recall is ready to look at.
///
/// Gives up after half a minute and shoots what is there, saying so.
pub fn study(harness: &mut H<'_>, recall: bool) {
    let until = Instant::now() + Duration::from_secs(30);
    while !studied(harness, recall) {
        if Instant::now() > until {
            eprintln!("study mode: not ready after 30 s; shooting as it is");
            break;
        }
        harness.run_steps(1);
        std::thread::sleep(Duration::from_millis(50));
    }
    for _ in 0..20 {
        harness.run_steps(2);
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Steps until a recall is having its back written, so a shot catches the
/// request while it is still in the queue; says so after half a minute.
pub fn writing(harness: &mut H<'_>) {
    let until = Instant::now() + Duration::from_secs(30);
    while !writing_now(harness) {
        if Instant::now() > until {
            eprintln!("recall_wait: no back being written after 30 s; shooting as it is");
            break;
        }
        harness.run_steps(1);
        std::thread::sleep(Duration::from_millis(20));
    }
    harness.run_steps(2);
}

/// Steps until a deck is being made for the active pane, so a shot catches
/// the deck's request while it is still in the queue; says so after a while.
pub fn deck(harness: &mut H<'_>) {
    let until = Instant::now() + Duration::from_secs(30);
    while !deck_now(harness) {
        if Instant::now() > until {
            eprintln!("recall_wait: no deck being made after 30 s; shooting as it is");
            break;
        }
        harness.run_steps(1);
        std::thread::sleep(Duration::from_millis(20));
    }
    harness.run_steps(2);
}

/// Whether the active pane's deck is being made now.
fn deck_now(harness: &H<'_>) -> bool {
    let pane = harness.state().active_pane();
    let state = harness.state().session().study_mode();
    state
        .run(pane)
        .is_some_and(|run| matches!(run.deck, DeckState::Making { .. }))
}

/// Whether the active pane's recall is asking for its back now.
fn writing_now(harness: &H<'_>) -> bool {
    let pane = harness.state().active_pane();
    let state = harness.state().session().study_mode();
    state
        .recalling(pane)
        .is_some_and(|recalling| recalling.writing_back())
}

/// An open or failed deck in Proactive mode; a recall with its back.
fn studied(harness: &H<'_>, recall: bool) -> bool {
    let app = harness.state();
    let pane = app.active_pane();
    let state = app.session().study_mode();
    let Some(run) = state.run(pane) else {
        return false;
    };
    if recall {
        let recalling = state.recalling(pane);
        return recalling.is_some_and(|r| r.back.is_some() || r.failure.is_some());
    }
    match run.mode {
        Mode::Proactive => matches!(run.deck, DeckState::Open(_) | DeckState::Failed { .. }),
        _ => true,
    }
}
