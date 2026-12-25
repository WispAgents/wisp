//! wisp Grid: wisp for many people on one server (plan §4.7, §7.2.5, ADR-0014). The Rust port of v1's
//! `grid/`, behaviour for behaviour: the edge's routing table (`hosts`), who may reach what (`trust`),
//! the control-plane SQLite (`db`, `migrations`), hostd starting and stopping each user's box
//! (`hostd`, behind `boxhost::BoxHost`), and every part the edge answers with.
//!
//! Layout: foundation modules first (no grid module below depends on one above it), then the parts,
//! then the edge that wires them, then the CLI.

// foundation
pub mod assets;
pub mod boxhost;
pub mod clock;
pub mod config;
pub mod db;
pub mod error;
pub mod hosts;
pub mod http;
pub mod migrations;
pub mod rows;
pub mod secrets;
pub mod trust;

// accounts and sign-in
pub mod accounts;
pub mod audit_log;
pub mod auth;
pub mod guests;
pub mod handoff;
pub mod hook_held;
pub mod hooks;
pub mod keys;
#[path = "keys_fresh.rs"]
pub mod keys_fresh;
pub mod mcp_oauth;
pub mod media;
pub mod offboard;
pub mod page_socket;
pub mod previews;
pub mod public_http;
pub mod seats;
pub mod waitlist;
pub mod wishes;

// boxes
pub mod boxd;
pub mod hostd;
pub mod instances;

// channels: the inbox, `on laptop`, mail
pub mod dkim;
pub mod inbox;
pub mod mail;
pub mod push;
pub mod route;

// publishing and reach
pub mod early_access;
pub mod github_app;
pub mod google_sa;
pub mod hub_deploys;
pub mod hub_github;
pub mod hub_hooks;
pub mod hub_invites;
pub mod hub_keys;
pub mod hubs;
pub mod saml;
pub mod sandboxes;
pub mod scim;
pub mod scim_ops;
pub mod shares;
pub mod sites;
pub mod team_sso;
pub mod teams;
pub mod telemetry;
pub mod tunnels;

// the edge, its pages, and the CLI
pub mod cli;
pub mod edge;
pub mod pages;

pub use error::{GridError, Result, bad};
