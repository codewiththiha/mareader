//! UI integration tests for Settings › About.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable as _;

use crate::common::reader;

const TAGLINE: &str = "Read what you love. Grow your English.";
const INTRO: &str = "Mareader helps you learn English through ebooks. Look up unfamiliar words, save notes, and listen along as you read.";
const SUPPORT_QUOTE: &str = concat!(
    "I come from a middle-class family in a developing country, and making Mareader takes time and resources. ",
    "If you’re able to give, even a small donation helps me keep working on it and sharing it freely."
);
const SUPPORT_NOTE: &str = "Mareader is designed, built, and maintained by one person. Your support helps with development, testing, and the time it takes to keep improving the reader.";

#[test]
fn about_tab_shows_version_reading_intro_and_support_note() {
    let h = reader(&[("settings", "about")]);
    assert!(
        h.query_by_label(&format!("v{}", env!("CARGO_PKG_VERSION")))
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Label, "Software version")
            .is_none()
    );
    assert!(h.query_by_label("Software").is_none());
    assert!(h.query_by_label(TAGLINE).is_some());
    assert!(h.query_by_label(INTRO).is_some());
    assert!(h.query_by_label("Note from the maker").is_some());
    assert!(h.query_by_label(SUPPORT_QUOTE).is_some());
    assert!(h.query_by_label(SUPPORT_NOTE).is_some());
}

#[test]
fn about_tab_opens_github_issues_and_support() {
    for (role, label, url) in [
        (
            Role::Link,
            "Star on GitHub",
            "https://github.com/codewiththiha/mareader",
        ),
        (
            Role::Link,
            "Issues & feedback",
            "https://github.com/codewiththiha/mareader/issues",
        ),
        (
            Role::Button,
            "Support",
            "https://mareader.vercel.app/#/support",
        ),
    ] {
        let mut h = reader(&[("settings", "about")]);
        h.get_by_role_and_label(role, label).click();
        h.step();
        let opened: Vec<String> = h
            .output()
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(opened, vec![url.to_owned()], "{label}");
    }
}
