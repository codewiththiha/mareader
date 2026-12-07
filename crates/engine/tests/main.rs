//! Engine integration suites sharing one test binary.

#[cfg(not(target_arch = "wasm32"))]
mod ai_dictionary;
#[cfg(not(target_arch = "wasm32"))]
mod comics;
mod filing;
#[cfg(not(target_arch = "wasm32"))]
mod history_resume;
#[cfg(not(target_arch = "wasm32"))]
mod jobs;
mod registry;
mod replay;
#[cfg(not(target_arch = "wasm32"))]
mod study_mode;
