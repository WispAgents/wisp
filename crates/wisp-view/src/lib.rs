//! What a Rust frontend shows, from the sync stream (ADR-0226): the task list in the app's sections and an open task's
//! transcript. The TUI and the native app fold the same rows by the same rules, so they can't disagree. No I/O here.

pub mod model;
pub mod sections;
pub mod themes;
