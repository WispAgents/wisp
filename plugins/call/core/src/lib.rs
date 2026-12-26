//! wisp.call's pure logic (ADR-0242): a call with an agent that is always free to answer.
//!
//! [`floor`] decides who speaks, [`say`] takes the words to speak out of the agent's streamed answer, [`screen`] reads what it
//! puts on the call's screen, and [`prompt`] is what the call agent is told.

pub mod floor;
pub mod prompt;
pub mod say;
pub mod screen;
