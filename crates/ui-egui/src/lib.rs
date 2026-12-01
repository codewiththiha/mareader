//! The egui front end: the only crate that draws (`docs/architecture.md`).
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

pub mod activity;
pub mod ai;
pub mod ai_said;
pub mod app;
pub mod appearance_menu;
pub mod backdrop;
pub mod bookmarks;
pub mod bubble;
pub mod checkbox;
pub mod chrome_clearance;
pub mod control;
pub mod crossfade;
pub mod dial_deck;
pub mod dict;
pub mod documents;
pub mod dropdown;
pub mod files;
pub mod find_bar;
pub mod floating_label;
pub mod focus;
pub mod fold;
pub mod footnote;
pub mod glow;
pub mod gpu;
pub mod help_dot;
pub mod hover_guard;
pub mod icons;
pub mod image_viewer;
pub mod import;
pub mod input_field;
pub mod keymap;
pub mod language_menu;
pub mod layout;
pub mod library;
pub mod library_panel;
pub mod lift;
pub mod loading_mark;
pub mod machine_fonts;
pub mod modal;
pub mod motion;
pub mod notes_panel;
pub mod outline_panel;
pub mod page_ai;
pub mod page_bar;
pub mod pages;
pub mod palette;
pub mod panes;
pub mod park;
pub mod pdf_view;
pub mod platform;
pub(crate) mod preset_cards;
pub mod reach;
pub mod read_aloud;
pub mod resize;
pub mod scripts;
pub mod search;
pub mod selection;
pub mod settings_window;
pub mod shaped;
pub mod shared;
pub mod shortcuts;
pub mod side_list;
pub mod sidebar;
pub mod sight;
pub mod skill_card;
pub mod skill_menu;
mod skill_outline;
pub mod sounds;
pub mod space;
pub mod study;
pub mod study_mode;
pub mod tab_bar;
pub mod theme;
pub mod thumbnails;
pub mod titlebar;
pub mod toast;
pub mod ui_command;
pub mod update_modal;
pub mod view_menu;
pub mod vocab;
pub mod word_card;
pub mod word_list;
pub mod z_order;
pub mod zoom;

pub use app::MareaderApp;

/// Answers a background worker's wake with a frame from `ctx`.
pub(crate) fn wake(ctx: &egui::Context) -> mareader_engine::session::Waker {
    let ctx = ctx.clone();
    std::sync::Arc::new(move || ctx.request_repaint())
}

#[cfg(test)]
mod testing {
    /// The sample handle the engine makes; `Sample` is its one owner.
    pub fn doc() -> Result<mareader_session::DocId, &'static str> {
        mareader_engine::sample::doc()
    }

    /// A sample of `pages` read at `current` in pane 1.
    pub fn reading(pages: usize, current: usize) -> Result<crate::documents::Reading, String> {
        let bytes = std::sync::Arc::new(mareader_pdf::sample::pdf(pages, "Sample"));
        let typo = mareader_session::Typography::default();
        let document = mareader_session::Document::open(bytes, &typo).map_err(|e| e.to_string())?;
        Ok(crate::documents::Reading {
            pane: mareader_workspace::PaneId(1),
            doc: doc()?,
            document: std::sync::Arc::new(document),
            current,
            mode: mareader_engine::pane::ViewMode::Vertical,
            progress: 0.0,
            name: "sample.pdf".into(),
            page: None,
        })
    }

    /// Component kittest harness with fonts installed and motion off.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn ui_harness<S: 'static>(
        size: egui::Vec2,
        state: S,
        mut draw: impl FnMut(&mut egui::Ui, &mut S) + 'static,
    ) -> egui_kittest::Harness<'static, S> {
        let mut ready = false;
        let mut h = egui_kittest::Harness::builder()
            .with_size(size)
            .build_ui_state(
                move |ui, s: &mut S| {
                    if !ready {
                        crate::theme::install_fonts(ui.ctx());
                        let t = crate::theme::Tokens::get(ui.ctx());
                        crate::theme::apply(ui.ctx(), &t);
                        let off = mareader_settings::MotionSettings {
                            enabled: false,
                            ..Default::default()
                        };
                        crate::motion::set(ui.ctx(), &off, true);
                        egui_extras::install_image_loaders(ui.ctx());
                        ready = true;
                        ui.ctx().request_repaint();
                    } else {
                        draw(ui, s);
                    }
                },
                state,
            );
        h.run_steps(3);
        h
    }
}
