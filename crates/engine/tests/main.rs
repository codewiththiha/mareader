//! Engine integration suites sharing one test binary.

#[cfg(not(target_arch = "wasm32"))]
mod ai_dictionary;
mod filing;
mod forms;
#[cfg(not(target_arch = "wasm32"))]
mod jobs;
mod replay;
mod specs;
#[cfg(not(target_arch = "wasm32"))]
mod study_mode;
