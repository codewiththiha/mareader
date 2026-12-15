//! Space's own choices: how many tries a word keeps, and which go first.

use mareader_library::{Cap, CapMode};
use serde::{Deserialize, Serialize};

/// The vocab route: one word's tries kept across every book it was met in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpaceSettings {
    /// Tries a word keeps, 5 to 200, 30 by default.
    pub kept_tries: u8,
    /// Which try goes when a word reaches the cap.
    pub mode: CapMode,
}

impl SpaceSettings {
    pub const KEPT_TRIES: u8 = 30;
    pub const KEPT_MIN: u8 = 5;
    pub const KEPT_MAX: u8 = 200;

    /// Pulls the cap into range; runs on load and on every edit.
    pub fn sanitize(&mut self) {
        self.kept_tries = self.kept_tries.clamp(Self::KEPT_MIN, Self::KEPT_MAX);
    }

    /// The cap a save keeps a word's tries under.
    pub fn cap(&self) -> Cap {
        Cap {
            kept: usize::from(self.kept_tries),
            mode: self.mode,
        }
    }
}

impl Default for SpaceSettings {
    fn default() -> Self {
        Self {
            kept_tries: Self::KEPT_TRIES,
            mode: CapMode::default(),
        }
    }
}
