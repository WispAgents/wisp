//! wisp.acp core (ADR-0158): the Agent Client Protocol as wisp's harness seam, sans IO.
//!
//! - [`client`]: one run as a [`wisp_runtime_api::harness::HarnessParser`]: the requests a turn writes to the
//!   agent's stdin (`initialize`, `session/new` or `session/load`, `session/prompt`), its `session/update`s read into
//!   harness events, its permission requests answered by the task's mode, and the prompt's answer as the `Result`.
//! - [`registry`]: ACP's public registry read into the agents this platform can run, and how each one is started.
//! - [`probe`]: Test, the ACP handshake alone (no prompt, nothing spent).
//! - [`auth`]: signing an agent in from wisp (ADR-0164): its `authMethods` and an `authenticate` conversation.
//! - [`fix`]: a failed Test's one fix (ADR-0164).
//! - [`spec`]: an agent as declared (`acp:` in wisp.yml), its id rules and its launch.

pub mod auth;
pub mod client;
pub mod fix;
pub mod probe;
pub mod registry;
pub mod rpc;
pub mod spec;

pub use client::{AcpClient, Caps, Plan};
pub use spec::{AgentSpec, SpecAuth};
