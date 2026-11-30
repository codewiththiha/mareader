//! Dictionary integration suites sharing one test binary.
#![cfg(not(target_arch = "wasm32"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod ai_service;
mod common;
mod dict;
