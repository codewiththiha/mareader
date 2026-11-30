//! Verifies retry budgets across AI task classes against a busy model.
//!
//! Expected delays and attempt counts are documented in `docs/assist.md`.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use fm_bridge::Bridge;
use mareader_assist::{AHEAD, Apple, Assist, Organized, PageJob, Rewrite, Rewrote, WAITED, WAITS};
use mareader_settings::{AiSettings, Provider, SummaryStyle, TaskId};
use mareader_study::page::{Piece, Role};

use crate::support::{
    FILING, ONE_BACK, QUICK, SHELVING, SUMMARY, VERDICT, answer, attempt, books, rule_wanted,
};

/// What the helper says when the model is busy.
const BUSY: &str = r#"{"error":"the model is busy","code":"rate_limited"}"#;

/// The service on a stand-in helper: busy once, then `answers` in turn.
fn apple_assist(dir: &Path, answers: &[&str]) -> Assist {
    let count = dir.join("asked");
    let mut script = format!(
        "#!/usr/bin/env bash\nread -r _request || true\n\
         n=$(cat \"{0}\" 2>/dev/null || echo 0)\necho $((n + 1)) > \"{0}\"\n\
         case $n in\n0) printf '%s\\n' '{BUSY}' ;;\n",
        count.display()
    );
    for (i, answer) in answers.iter().enumerate() {
        let when = match i + 1 == answers.len() {
            true => "*".to_owned(),
            false => (i + 1).to_string(),
        };
        let lines = format!("'{{\"structured\":{answer}}}' '{{\"done\":true}}'");
        script.push_str(&format!("{when}) printf '%s\\n' {lines} ;;\n"));
    }
    script.push_str("esac\n");
    let path = dir.join("FMBridge");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let assist = Assist::new(dir.to_owned(), Arc::new(|| {})).unwrap();
    assist
        .without_keychain()
        .with_apple(Apple::new(Bridge::new(&path)))
}

fn asked(dir: &Path) -> u32 {
    let text = std::fs::read_to_string(dir.join("asked")).unwrap_or_default();
    text.trim().parse().unwrap_or(0)
}

fn apple_settings() -> AiSettings {
    let mut ai = AiSettings {
        presets: Vec::new(),
        ..AiSettings::default()
    };
    let id = ai.add_preset(Provider::Apple, "m");
    ai.tasks.choose(TaskId::Explain, Some(id));
    ai
}

#[test]
fn task_classes_wait_and_retry_concurrently_against_busy_helper() {
    std::thread::scope(|s| {
        s.spawn(|| {
            let dir = tempfile::tempdir().unwrap();
            let mut a = apple_assist(dir.path(), &[QUICK]);
            let explainer = a.configure(&apple_settings());
            let start = Instant::now();
            let got = explainer.explain("quick", "The quick fox", &|_| {});
            assert_eq!(got.map(|i| i.meaning).as_deref(), Ok("Fast."));
            assert_eq!(asked(dir.path()), 2);
            assert!(start.elapsed() >= WAITED.waits[0]);
        });
        s.spawn(|| {
            let dir = tempfile::tempdir().unwrap();
            let mut a = apple_assist(dir.path(), &[ONE_BACK]);
            let _explainer = a.configure(&apple_settings());
            let start = Instant::now();
            let mut job = a.cards().write(vec![rule_wanted("arcane")]);
            let backs = answer(|| job.take()).map_err(|f| f.why).unwrap();
            assert_eq!(backs[0].as_ref().unwrap().meaning, "Hidden.");
            assert_eq!(asked(dir.path()), 2);
            assert!(start.elapsed() >= AHEAD.waits[0]);
        });
        s.spawn(|| {
            let dir = tempfile::tempdir().unwrap();
            let mut a = apple_assist(dir.path(), &[VERDICT]);
            let _explainer = a.configure(&apple_settings());
            let start = Instant::now();
            let mut job = a.judge().judge(attempt());
            assert!(answer(|| job.take()).is_ok());
            assert_eq!(asked(dir.path()), 2);
            assert!(start.elapsed() >= WAITED.waits[0]);
        });
        s.spawn(|| {
            let dir = tempfile::tempdir().unwrap();
            let mut a = apple_assist(dir.path(), &[SHELVING, FILING]);
            let _explainer = a.configure(&apple_settings());
            let start = Instant::now();
            let mut run = a.organize(books());
            let plan = answer(|| {
                run.poll().into_iter().find_map(|event| match event {
                    Organized::Done(plan) => Some(plan),
                    _ => None,
                })
            })
            .map_err(|f| f.why)
            .unwrap();
            assert_eq!(plan.placed.len(), 1);
            assert_eq!(asked(dir.path()), 3);
            assert!(start.elapsed() >= WAITS[0]);
        });
        s.spawn(|| {
            let dir = tempfile::tempdir().unwrap();
            let mut a = apple_assist(dir.path(), &[SUMMARY]);
            let _explainer = a.configure(&apple_settings());
            let job = PageJob {
                rewrite: Rewrite::Summarize(SummaryStyle::Paragraphs),
                pieces: vec![Piece::text(Role::Para, "The fox ran home.")],
                pages: 1,
            };
            let start = Instant::now();
            let mut rewriting = a.rewrite(job);
            let done = answer(|| {
                rewriting.poll().into_iter().find_map(|news| match news {
                    Rewrote::Done(done) => Some(done),
                    _ => None,
                })
            });
            assert!(done.is_ok(), "{:?}", done.err());
            assert_eq!(asked(dir.path()), 2);
            assert!(start.elapsed() >= WAITS[0]);
        });
    });
}
