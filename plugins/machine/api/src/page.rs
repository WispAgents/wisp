//! A page on this computer's loopback, for the wisp that keeps this computer (ADR-0212; ADR-0205, ADR-0206): the wire
//! between wisp.machine, which serves it here (in every plugin set: a laptop, a grid box, a sandbox), and wisp.machines,
//! whose forward on the other computer opens it in a browser there as `http://localhost:<port>`.
//!
//! - `GET|POST|… /api/machine/page/<port>/<path>`: the request, passed to `127.0.0.1:<port>` as the page's own
//!   (itself at `localhost:<port>`, nothing of the link). The link always hears 200; the page's status comes back in
//!   [`STATUS`].
//! - `POST /api/machine/socket/<port>` ([`SocketOpen`] as JSON): a websocket, answered as server-sent events: `head`
//!   ([`SocketHead`]), `data` (base64), `end`. `POST …/<sid>` writes the browser's bytes, in order; `DELETE …/<sid>`
//!   closes it.
use serde::{Deserialize, Serialize};

/// Where a page is reached, under `/api`.
pub const PAGE: &str = "/machine/page/";
/// Where a page's websocket is opened, under `/api`.
pub const SOCKET: &str = "/machine/socket/";
/// Who may reach this computer's pages: the user's own link (a laptop's wisp, the grid's bearer for a box or a
/// sandbox), never an agent.
pub const PERMISSION: &str = "machine:page";
/// The page's own status, carried back: the link always hears 200. A transport reads statuses for itself (the grid's
/// link takes a 401 as its device signed out and closes; an HTTP client follows a redirect), never a page's.
pub const STATUS: &str = "x-page-status";
/// The page's own headers that wisp reads for itself on the way (its JSON-only and origin checks on writes): they go
/// under these names, and are the page's own again here. The body goes as an upload (`application/octet-stream`).
pub const CARRIED: [(&str, &str); 3] =
    [("content-type", "x-page-content-type"), ("origin", "x-page-origin"), ("referer", "x-page-referer")];
/// Headers that belong to one hop, never passed on.
pub const HOP: [&str; 10] = [
    "connection",
    "keep-alive",
    "proxy-connection",
    "transfer-encoding",
    "upgrade",
    "te",
    "trailer",
    "host",
    "http2-settings",
    "content-length",
];
/// The most a request or an answer may carry (a page, a bundle, an upload).
pub const MAX_BODY: usize = 64 << 20;
/// How long a page has to answer.
pub const ANSWER_MS: u64 = 60_000;
/// A websocket's handshake: its request (path and headers) and its answer's head.
pub const HEAD_MAX: usize = 64 << 10;
/// What the browser sends up in one go (a larger message goes in several, in order).
pub const UP_CHUNK: usize = 256 << 10;

/// Open a page's websocket: its id (32 hex), the page's path and its headers as the browser sent them (carried).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocketOpen {
    pub sid: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
}

/// The dev server's answer to the upgrade: its status (101 when it took it) and headers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocketHead {
    pub status: u16,
    pub headers: Vec<(String, String)>,
}

/// A socket id: 32 hex digits, nothing that could be a path.
#[must_use]
pub fn sid_ok(sid: &str) -> bool {
    sid.len() == 32 && sid.bytes().all(|b| b.is_ascii_hexdigit())
}
