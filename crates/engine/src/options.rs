//! Parses shared headless options into engine commands.
//!
//! Keys are resolved against the current [`Session`]; unknown keys return
//! `None` for the front end to handle. UI-only keys remain in the front end.

mod appearance;
mod library;
mod panes;
mod study;
mod updates;

use mareader_workspace::{Bounds, Edge, SplitAxis};

use crate::command::Command;
use crate::documents::OpenRequest;
use crate::session::Session;

/// Parses a key into commands, or returns `None` when the front end owns it.
///
/// Resolution reads `at`; one key may produce multiple commands.
pub fn parse(key: &str, value: &str, at: &Session) -> Option<Result<Vec<Command>, String>> {
    appearance::set(key, value, at)
        .or_else(|| library::set(key, value, at))
        .or_else(|| panes::set(key, value, at))
        .or_else(|| study::set(key, value, at))
        .or_else(|| updates::set(key, value, at))
}

/// Parses and applies an engine-owned option, returning deferred commands.
///
/// Writes and focus changes apply immediately so later keys see the new state.
pub fn apply(
    session: &mut Session,
    key: &str,
    value: &str,
) -> Option<Result<Vec<Command>, String>> {
    session.reconcile_texts();
    let commands = match parse(key, value, session)? {
        Ok(commands) => commands,
        Err(why) => return Some(Err(why)),
    };
    let mut deferred = Vec::new();
    for command in commands {
        match command {
            Command::SetField { .. } | Command::FocusPane(_) => {
                let done = session.execute(command, 0.0);
                if let Some(why) = done.refused {
                    return Some(Err(why));
                }
            }
            Command::Split(axis) => {
                let pane = session
                    .tree()
                    .panes()
                    .last()
                    .copied()
                    .unwrap_or(session.active());
                let edge = match axis {
                    SplitAxis::Horizontal => Edge::Right,
                    SplitAxis::Vertical => Edge::Bottom,
                };
                let area = Bounds::new(0.0, 0.0, 1600.0, 1000.0);
                if session.split_at(pane, edge, area).is_none() {
                    return Some(Err("panes: no room for another".to_owned()));
                }
            }
            Command::Open(request) => {
                deferred.push(Command::Open(OpenRequest {
                    pane: Some(session.active()),
                    ..request
                }));
            }
            other => deferred.push(other),
        }
    }
    Some(Ok(deferred))
}

/// A setting written by its dotted path, as the session's `put` takes it.
pub(super) fn field<T: serde::Serialize>(path: &str, value: T) -> Result<Vec<Command>, String> {
    let value = serde_json::to_string(&value).map_err(|e| e.to_string())?;
    Ok(vec![Command::SetField {
        path: path.into(),
        value,
    }])
}

/// `true`, and only `true`, is on.
pub(super) fn flag(value: &str) -> bool {
    value == "true"
}

/// A number, with the key's own hint when the value is not one.
pub(super) fn number<T: std::str::FromStr>(value: &str, hint: &str) -> Result<T, String> {
    value.parse::<T>().map_err(|_| hint.to_owned())
}

/// One of `choices` by name, ignoring case; `hint` is the refusal.
pub(super) fn named<T: Copy>(value: &str, choices: &[(&str, T)], hint: &str) -> Result<T, String> {
    let found = choices
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(value))
        .map(|(_, some)| *some);
    found.ok_or_else(|| hint.to_owned())
}

#[cfg(test)]
#[path = "options_tests.rs"]
mod tests;
