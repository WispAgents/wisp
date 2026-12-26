//! wisp-runtime: the host of wisp.runtime (plan §4.1, §4.8, §6.1b). Tasks, their turns and event log in
//! the store; the follow-up queue; the harness lifecycle (a harness's `Launch` spawned through wisp-proc,
//! its output fed to its sans-IO driver, activity appended through the store's Coalescer); interceptors
//! at `before:create`, `before:followUp` and `before:run`; events after commit; v1's session routes; the
//! v1 importer with the dual write. The decisions live in `wisp-runtime-core`; this crate does the I/O.

mod approve;
mod browser;
mod calls;
mod capped;
mod claims;
mod context;
mod creating;
mod drive;
mod env_known;
mod env_other;
mod env_row;
mod env_view;
pub mod error;
mod files;
mod finish;
mod found;
mod full_output;
mod group;
mod handoff;
pub mod host;
mod importer;
mod kinds;
mod limit;
mod media;
mod mentions;
mod more;
mod ops;
mod past;
mod plugin;
pub mod probes;
mod reads;
pub mod repo;
pub mod rows;
mod run;
pub mod runtime;
pub mod schema;
mod setup;
mod side;
mod side_task;
mod slots;
mod specs;
pub mod sys;
mod term;
pub mod trial;
pub mod turn_window;
mod usage_row;
mod vendor_down;
mod warm;
mod watch;

pub use drive::ACTIVITY_WINDOW_MS;
pub use host::{Emitted, Host, Recorder};
pub use plugin::RuntimePlugin;
pub use runtime::Runtime;
