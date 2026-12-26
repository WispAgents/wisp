//! wisp.gitlab's pure logic (ADR-0257): which remotes and links are GitLab's ([`hosts`]), GitLab's answers as ship's
//! pull request model ([`read`]), and what a refusal means ([`words`]). GitLab's REST API v4, no I/O.

pub mod hosts;
pub mod read;
pub mod words;

pub use hosts::{At, Hosts, Site};
