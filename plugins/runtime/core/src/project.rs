//! The chat feed's projection (ADR-0221 §3). It lives in `wisp-runtime-api` (`feed_project`) so every frontend, a
//! plugin's included, draws the same rows through the api crate; this re-export keeps the core's path.

pub use wisp_runtime_api::feed_project::*;
