//! wisp-pad-core: the Pad's pure logic (ADR-0278), one for the app, the TUI, the CLI and the server.
//!
//! - `outline`: the lines in order, a line's parts, moving and indenting, and the smallest set of lines to write after.
//! - `words`: what a line is (a heading, a note, something to do), its inline markdown, a pasted list as lines.
//! - `stand`: where a line's task stands, from the task's row.
//! - `ask`: what an agent is asked about a line, and reading its answer.

pub mod ask;
pub mod outline;
pub mod stand;
pub mod words;
