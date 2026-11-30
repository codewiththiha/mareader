//! Assist integration suites sharing one test binary and scripted server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod compat;
mod conformance;
#[cfg(unix)]
mod retry_baseline;
mod retry_budget;
mod service;
mod study_mode;
mod support;
