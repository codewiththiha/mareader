//! Picture scope choices shared by Settings and both Appearance presentations.

use egui::Ui;

use super::segmented;

pub const TITLE: &str = "Picture scope";
pub const HINT: &str = "Split panes: each its own, the same, or one across the window";

/// Picture choices in their display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureScope {
    PerPane,
    Shared,
    Window,
}

impl PictureScope {
    pub const ALL: [Self; 3] = [Self::PerPane, Self::Shared, Self::Window];

    pub const fn label(self) -> &'static str {
        match self {
            Self::PerPane => "Per pane",
            Self::Shared => "Shared",
            Self::Window => "Window",
        }
    }

    /// The selected scope, derived from the existing mutually exclusive flags.
    pub fn current(backdrops: bool, backdrop_window: bool) -> Self {
        if backdrop_window {
            Self::Window
        } else if backdrops {
            Self::PerPane
        } else {
            Self::Shared
        }
    }

    /// Writes one scope without touching any theme or overlay setting.
    fn apply(self, backdrops: &mut bool, backdrop_window: &mut bool) {
        match self {
            Self::PerPane => {
                *backdrops = true;
                *backdrop_window = false;
            }
            Self::Shared => {
                *backdrops = false;
                *backdrop_window = false;
            }
            Self::Window => {
                *backdrops = false;
                *backdrop_window = true;
            }
        }
    }
}

/// The shared segmented Picture scope control.
///
/// Per pane is disabled while no backdrop picture is available. Shared and Window remain
/// selectable so the existing picture can be removed or kept at window scope.
pub fn control(ui: &mut Ui, backdrops: &mut bool, backdrop_window: &mut bool, available: bool) {
    let before = PictureScope::current(*backdrops, *backdrop_window);
    let mut selected = before;
    segmented::segments_enabled(
        ui,
        &mut selected,
        &PictureScope::ALL,
        3,
        |scope| (None, scope.label()),
        |scope| available || scope != PictureScope::PerPane,
    );
    if selected != before {
        selected.apply(backdrops, backdrop_window);
    }
}
