//! Page translation's direct and continuous actions.

use mareader_library::AiTask;

use super::*;

#[test]
fn direct_translation_does_not_create_a_manual_preference() -> Out {
    let mut h = reader(&[
        ("pdf", "sample:5"),
        ("provider", "ollama"),
        ("page_ai_hold", "true"),
    ]);
    let pane = h.state().active_pane();
    let (_, sheet) = page(&h, 0)?;
    press(&mut h, margin(sheet), PointerButton::Secondary);
    let at = h.get_by_label("Translate page…").rect().center();
    tap(&mut h, at, PointerButton::Primary);
    h.run_steps(4);
    let ledger = &h.state().page_ai().ledger;
    assert!(ledger.following(pane).is_none());
    let expected = AiTask::Translate {
        language: "en".into(),
    };
    assert!(
        ledger.runs.iter().any(|r| r.task == expected),
        "runs: {:?}",
        ledger.runs.iter().map(|r| &r.task).collect::<Vec<_>>()
    );
    assert_eq!(h.state().settings().ai.tasks.translate.language, None);
    Ok(())
}
