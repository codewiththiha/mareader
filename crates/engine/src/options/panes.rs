//! Parses document-open and pane-layout options into engine commands.
//!
//! Widget state stays in the front end; pane placement is resolved when the
//! request reaches the session.

use mareader_settings::{LibraryClick, PaneFocus};
use mareader_workspace::{MAX_PANES, SplitAxis};

use super::{field, flag, named, number};
use crate::command::Command;
use crate::documents::{OpenRequest, Placement};
use crate::session::Session;

/// The panes' keys; `None` for a key that is not one of them.
pub(super) fn set(key: &str, value: &str, at: &Session) -> Option<Result<Vec<Command>, String>> {
    let parsed = match key {
        "pdf" | "epub" | "cbz" | "cb7" | "cbr" => open(key, value),
        "independent" => field("workspace.independent_themes", flag(value)),
        "independent_text" => field("workspace.independent_text", flag(value)),
        "independent_overlays" => field("workspace.independent_overlays", flag(value)),
        "independent_textures" => field("workspace.independent_overlays", flag(value)),
        "independent_backdrops" => field("workspace.independent_backdrops", flag(value)),
        "backdrop_window" => field("workspace.backdrop_window", flag(value)),
        "shared_base" => field("workspace.shared_base_mode", flag(value)),
        "library_click" => click(value),
        "pane_focus" => pane_focus(value),
        "focus" => focus(value, at),
        "panes" => panes(value, at),
        _ => return None,
    };
    Some(parsed)
}

/// Opens a generated sample or named file; `:beside` requests a new pane.
///
/// Pane selection is deferred to the front end when the command is handled.
fn open(key: &str, value: &str) -> Result<Vec<Command>, String> {
    let (value, beside) = match value.strip_suffix(":beside") {
        Some(rest) => (rest, true),
        None => (value, false),
    };
    let (kind, pages) = value.split_once(':').unwrap_or((value, ""));
    let count = pages.parse().ok();
    let mut made = match (key, kind) {
        ("epub", "sample") => OpenRequest::bytes(
            mareader_epub::sample::epub(count.unwrap_or(3), "A Mareader Book"),
            "sample.epub",
        ),
        ("cbz", "sample") => OpenRequest::bytes(
            mareader_comic::sample::cbz(count.unwrap_or(12), "A Mareader Comic"),
            "sample.cbz",
        ),
        ("cbz", "manga") => OpenRequest::bytes(
            mareader_comic::sample::manga_cbz(count.unwrap_or(12), "A Mareader Manga"),
            "manga.cbz",
        ),
        ("cb7", "sample") => OpenRequest::bytes(
            mareader_comic::sample::cb7(count.unwrap_or(12), "A Mareader Solid Comic"),
            "sample.cb7",
        ),
        ("cbr", "sample") => OpenRequest::bytes(
            mareader_comic::sample::cbr(count.unwrap_or(12), "A Mareader RAR Comic"),
            "sample.cbr",
        ),
        ("cbr", "manga") => OpenRequest::bytes(
            mareader_comic::sample::manga_cbr(count.unwrap_or(12), "A Mareader RAR Manga"),
            "manga.cbr",
        ),
        (_, "sample") => OpenRequest::bytes(
            mareader_pdf::sample::pdf(count.unwrap_or(120), "A Mareader Sample"),
            "sample.pdf",
        ),
        (_, "figures") => OpenRequest::bytes(
            mareader_pdf::sample::figures(count.unwrap_or(120), "A Mareader Sample"),
            "figures.pdf",
        ),
        (_, "scan") => OpenRequest::bytes(
            mareader_pdf::sample::scan(count.unwrap_or(120), "A Mareader Scan"),
            "scan.pdf",
        ),
        _ => OpenRequest::path(value.into()),
    };
    if beside {
        made.placement = Placement::Beside;
    }
    Ok(vec![Command::Open(made)])
}

/// The pane a shot counts: the first is 1, in the tree's own order.
fn focus(value: &str, at: &Session) -> Result<Vec<Command>, String> {
    let n: u32 = number(value, "focus: a pane number")?;
    let nth = n.saturating_sub(1) as usize;
    let pane = at.tree().panes().get(nth).copied();
    let pane = pane.ok_or("focus: no such pane")?;
    Ok(vec![Command::FocusPane(pane)])
}

/// One split per pane, alternating as the tree grows.
fn panes(value: &str, at: &Session) -> Result<Vec<Command>, String> {
    let asked: usize = number(value, "panes: 1 to 4")?;
    let want = asked.min(MAX_PANES);
    let mut made = Vec::new();
    let mut held = at.tree().len();
    while held < want {
        let axis = if held % 2 == 1 {
            SplitAxis::Horizontal
        } else {
            SplitAxis::Vertical
        };
        made.push(Command::Split(axis));
        held += 1;
    }
    Ok(made)
}

fn pane_focus(value: &str) -> Result<Vec<Command>, String> {
    let hint = "pane_focus: click or hover";
    named(
        value,
        &[("click", PaneFocus::Click), ("hover", PaneFocus::Hover)],
        hint,
    )
    .and_then(|some| field("workspace.pane_focus", some))
}

fn click(value: &str) -> Result<Vec<Command>, String> {
    let hint = "library_click: replace, split or drag_only";
    named(
        value,
        &[
            ("replace", LibraryClick::Replace),
            ("split", LibraryClick::Split),
            ("drag_only", LibraryClick::DragOnly),
        ],
        hint,
    )
    .and_then(|some| field("workspace.library_click", some))
}
