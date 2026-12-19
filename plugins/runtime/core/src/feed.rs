//! The chat feed's reducer (ADR-0221 §1). It lives in `wisp-runtime-api` (`feed_reduce`) so every frontend, a
//! plugin's included, reduces a turn the same way through the api crate; this re-export keeps the core's path.

pub use wisp_runtime_api::feed_reduce::*;
