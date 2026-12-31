//! The egui front end: the only crate that draws (`docs/architecture.md`).
#![recursion_limit = "256"]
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
pub mod backdrops;
pub mod chrome;
pub mod dial_deck;
pub mod dict;
pub mod documents;
pub mod files;
pub mod find_bar;
pub mod focus;
pub mod focus_ring;
pub mod glow;
pub mod gpu;
pub mod icons;
pub mod import;
pub mod layout;
pub mod library;
pub mod library_panel;
pub mod modal;
pub mod notes_panel;
pub mod page_ai;
pub mod page_bar;
pub mod pages;
pub mod panes;
pub mod pdf_view;
pub mod read_aloud;
pub mod reading;
pub mod resize;
pub mod scripts;
pub mod search;
pub mod selection;
pub mod settings_window;
pub mod shaped;
pub mod shared;
pub mod sidebar;
pub mod skill_card;
pub mod skill_menu;
pub mod sounds;
pub mod space;
pub mod study;
pub mod study_mode;
pub mod surface;
pub mod theme;
pub mod thumbnails;
pub mod titlebar;
pub mod toast;
pub mod ui_command;
pub mod word_list;
pub mod z_order;
pub mod zoom;

pub(crate) mod preset_cards;
pub(crate) mod preset_pills;
mod skill_outline;

pub use app::MareaderApp;
pub use chrome::{
    appearance_menu, chrome_clearance, keymap, language_menu, palette, park, platform, shortcuts,
    update_modal, view_menu,
};
pub use reading::{
    bookmarks, bubble, footnote, image_viewer, outline_panel, reach, sight, vocab, word_card,
};
pub use shared::{
    backdrop, checkbox, control, crossfade, dropdown, floating_label, fold, help_dot, hover_guard,
    input_field, lift, loading_mark, motion, side_list, tab_bar,
};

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
            .allow_missing_glyphs()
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
