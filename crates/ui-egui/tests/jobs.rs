//! Every kind of AI job proves its place in the stack. At work,
//! `Session::activities` lists it, and while its own visual is in view its
//! line keeps out of the stack. A recall's check is the one exception: no word
//! in view means its verdict was read, so it lists either way — its own test
//! says so below. A new kind can't build until [`scene`] gives it one, so its
//! test always exists.

use egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_engine::activity::Kind;
use mareader_engine::command::Command;
use mareader_engine::page_ai::{Action as PageAi, How};
use mareader_engine::skills::Action;
use mareader_settings::{PageTask, Skill};
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::activity::seen;
use mareader_ui_egui::activity::stack::STACK;

use crate::ai_stack::{held_reader, send, slow_reader};
use crate::common::ai_reader;

type H = Harness<'static, MareaderApp>;
type Shelves = (tempfile::TempDir, tempfile::TempDir);
/// The app with a job at work, and the folders it must outlive.
type Scene = (H, Option<Shelves>);

/// The scene where `kind`'s job is at work with its own visual in view.
fn scene(kind: Kind) -> fn() -> Scene {
    match kind {
        Kind::Cards => cards,
        // The library page says what it organizes.
        Kind::Organize => organize,
        Kind::Explain => explain,
        Kind::Skill => skill,
        Kind::Page => page,
        Kind::Pages => pages,
        Kind::Follow => follow,
        // A check has nothing in view to hold it back; its own test says so.
        Kind::Judge => judge,
        // A helper shows nothing of its own; its own test says so below.
        Kind::Warm => || behind(true),
        Kind::Sense => || naming(true),
    }
}

/// Sets one settings field by its dotted path.
fn field(h: &mut H, path: &str, value: &str) {
    let ask = Command::SetField {
        path: path.into(),
        value: value.into(),
    };
    send(h, ask);
}

/// A word recalled, its card owed and never written: the work behind it.
fn behind(asked: bool) -> Scene {
    let (mut h, _pane, shelves) = crate::study_recall::recalling("ready");
    h.state_mut().set_option("study_cards", "silent").unwrap();
    if asked {
        field(&mut h, "ai.progress_helpers", "true");
    }
    h.state_mut().set_option("recall", "quick").unwrap();
    h.run_steps(6);
    (h, Some(shelves))
}

/// A word recalled, its sense named and never answered: the work behind it.
fn naming(asked: bool) -> Scene {
    let (mut h, _pane, shelves) = crate::study_recall::recalling("silent");
    h.state_mut().set_option("study_judge", "naming").unwrap();
    field(&mut h, "study.mode.sense", "true");
    if asked {
        field(&mut h, "ai.progress_helpers", "true");
    }
    h.state_mut().set_option("recall", "quick").unwrap();
    h.run_steps(8);
    (h, Some(shelves))
}

/// The scene where `kind`'s work behind the field runs, listed or not.
fn helper_scene(kind: Kind, asked: bool) -> Scene {
    match kind {
        Kind::Sense => naming(asked),
        _ => behind(asked),
    }
}

/// The work behind the field is listed only when the reader asks, and has
/// nothing of its own to be in view.
#[test]
fn a_helper_job_is_listed_only_when_asked_and_shows_nothing() {
    for &kind in Kind::ALL.iter().filter(|kind| kind.helper()) {
        let (quiet, _shelves) = helper_scene(kind, false);
        let now = quiet.ctx.input(|i| i.time);
        let listed = quiet.state().session().activities(now);
        assert!(
            !listed.iter().any(|job| job.key.kind() == kind),
            "{kind:?} is at work, unasked, so it is no line"
        );

        let (h, _shelves) = helper_scene(kind, true);
        let now = h.ctx.input(|i| i.time);
        let jobs = h.state().session().activities(now);
        let Some(key) = jobs.iter().map(|j| j.key).find(|k| k.kind() == kind) else {
            panic!("{kind:?} is at work, but Session::activities never lists it")
        };
        assert!(!seen::shown(&h.ctx, key), "{key:?} has nothing to show");
        h.get_by_label(STACK);
    }
}

#[test]
fn every_kind_of_job_is_listed_and_its_visual_keeps_it_out_of_the_stack() {
    for &kind in Kind::ALL
        .iter()
        .filter(|kind| !kind.helper() && **kind != Kind::Judge)
    {
        let (h, _shelves) = scene(kind)();
        let now = h.ctx.input(|i| i.time);
        let jobs = h.state().session().activities(now);
        let Some(key) = jobs.iter().map(|j| j.key).find(|k| k.kind() == kind) else {
            panic!("{kind:?} is at work, but Session::activities never lists it")
        };
        assert!(seen::shown(&h.ctx, key), "{key:?} shows but never says so");
        let stacked = h.query_by_label(STACK).is_some();
        assert!(!stacked, "{kind:?} in view: the stack stays clear");
    }
}

/// A check has no visual of its own — its field is not the word — so it lists
/// with the field open or gone, and the corner keeps it either way.
#[test]
fn a_check_lists_with_its_field_open_and_left_behind() {
    let (mut h, _shelves) = judge();
    let now = h.ctx.input(|i| i.time);
    let jobs = h.state().session().activities(now);
    let Some(key) = jobs.iter().map(|j| j.key).find(|k| k.kind() == Kind::Judge) else {
        panic!("the check is at work, so it lists")
    };
    assert!(!seen::shown(&h.ctx, key), "{key:?} has nothing to show");
    h.get_by_label(STACK);
    h.key_press(Key::Escape);
    h.run_steps(6);
    let now = h.ctx.input(|i| i.time);
    let jobs = h.state().session().activities(now);
    assert!(
        jobs.iter().any(|job| job.key.kind() == Kind::Judge),
        "left behind, the check still lists"
    );
}

/// A deck being written, its waiting card at the gate in view.
fn cards() -> Scene {
    use crate::study_cards::{studying_at, wait, writing};
    let (mut h, pane, shelves) = studying_at("silent", 1, Some(3));
    assert!(wait(&mut h, |h| writing(h, pane)), "the AI is asked");
    h.run_steps(4);
    (h, Some(shelves))
}

fn organize() -> Scene {
    let options = [("copies", "5"), ("organize", "running")];
    (crate::organize::page(&options), None)
}

/// A word explained on the page read, its card open.
fn explain() -> Scene {
    let mut h = slow_reader();
    let pane = h.state().active_pane();
    let text = "quick".to_owned();
    send(
        &mut h,
        Command::SelectText {
            pane,
            page: 0,
            text,
        },
    );
    send(&mut h, Command::Explain(pane));
    (h, None)
}

/// A skill asked of words on the page read, its card beside them.
fn skill() -> Scene {
    let mut h = ai_reader(&[("pdf", "sample:12"), ("skill_answers", "silent")]);
    let pane = h.state().active_pane();
    let text = "quick brown".to_owned();
    send(
        &mut h,
        Command::SelectText {
            pane,
            page: 0,
            text,
        },
    );
    let skill = Skill::Builtin(PageTask::Simplify);
    send(&mut h, Command::Skill(Action::Run { pane, skill }));
    (h, None)
}

/// The page read being rewritten, its bubble on it.
fn page() -> Scene {
    rewrite(How::default())
}

fn rewrite(how: How) -> Scene {
    let mut h = held_reader();
    let pane = h.state().active_pane();
    let task = PageTask::Simplify;
    let run = PageAi::Run {
        pane,
        page: 0,
        task,
        how,
    };
    send(&mut h, Command::PageAi(run));
    (h, None)
}

/// Picked pages asked in groups, the first page's bubble in view.
fn pages() -> Scene {
    let mut h = held_reader();
    let pane = h.state().active_pane();
    let pages = (0..4).collect();
    let task = PageTask::Simplify;
    let run = PageAi::RunPages {
        pane,
        pages,
        task,
        tag: None,
    };
    send(&mut h, Command::PageAi(run));
    (h, None)
}

/// A continuous run writing the page read, its bubble spinning on it.
fn follow() -> Scene {
    rewrite(How {
        continuous: true,
        remember: false,
    })
}

/// The judge checking an answer, its recall open on the word.
fn judge() -> Scene {
    let (mut h, _pane, shelves) = crate::study_recall::recalling("silent");
    h.state_mut().set_option("recall", "quick:right").unwrap();
    h.run_steps(10);
    (h, Some(shelves))
}
