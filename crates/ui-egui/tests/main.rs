//! UI integration suites sharing one test binary and common drivers.

mod a11y;
mod about;
mod ai_stack;
mod arrange;
mod auto_scroll;
mod backdrop_controls;
mod backdrops;
mod blend;
mod chrome;
mod common;
mod dial_deck;
#[cfg(not(target_arch = "wasm32"))]
mod dictionary;
mod epub_pictures;
mod find;
mod focus;
mod gpu;
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod jobs;
mod keys;
#[cfg(not(target_arch = "wasm32"))]
mod languages;
mod library;
mod library_missing;
#[cfg(not(target_arch = "wasm32"))]
mod lookup_ai;
mod modes;
mod navigation;
#[cfg(not(target_arch = "wasm32"))]
mod one_exit;
mod organize;
mod page_ai;
mod page_groups;
mod pages;
mod panel;
mod pronunciation;
mod read_aloud;
mod reading;
mod search;
mod selection;
mod settings_search;
mod shell;
mod sidebar_edge;
mod sidebar_toggle;
mod skill_indicators;
mod skills;
mod space;
mod space_notes;
mod study;
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod study_cards;
#[cfg(not(target_arch = "wasm32"))]
mod study_mode;
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod study_recall;
mod thumb_picks;
mod updates;
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod vocabulary;
mod voice_models;
#[cfg(not(target_arch = "wasm32"))]
mod voice_switch;
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod word_card;
mod z_order;
