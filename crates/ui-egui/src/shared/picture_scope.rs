//! Picture scope choices shared by Settings and both Appearance presentations.

use egui::{Align, Layout, Ui};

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
/// Per pane is disabled without a picture; Shared and Window stay selectable.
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

/// The label and segmented control on one row for Appearance popovers.
pub fn line(ui: &mut Ui, backdrops: &mut bool, backdrop_window: &mut bool, available: bool) {
    ui.horizontal(|ui| {
        ui.set_min_height(24.0);
        let label = ui.label(TITLE);
        super::buttons::tip(&label, HINT, None);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            control(ui, backdrops, backdrop_window, available);
        });
    });
}
