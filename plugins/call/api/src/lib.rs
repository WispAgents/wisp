//! wisp.call contract (ADR-0242): a live voice call with an agent that is always free to answer.
//!
//! `call.start` gives the call's `line`, a secret of the one who called: whoever has it hears the call and speaks on it.
//! The client then holds:
//!
//! - `GET /api/call/:line` (SSE): what happens on the call, one [`Down`] a `data:` line. Asked again after a lost
//!   connection, it goes on where the call is; with nobody on it for 20 s, the call ends.
//! - `POST /api/call/:line/audio`: the microphone, raw, 16 kHz mono signed 16-bit little endian, ~100 ms a request.
//! - `POST /api/call/:line/played/:n`: sentence `n` was heard to its end (so a cut-in knows how far the user heard).
//!
//! The call is a task of its own from the moment it starts ([`Started::id`]), and stays one after it.
//!
//! `call.give` puts files on it (ADR-0269): they go up first, as a message's do (`POST /api/uploads`).
//!
//! `call.hold` is for one who talks on another call meanwhile (ADR-0276): it hears and says nothing until they're back.
//!
//! `call.mute` and `call.end` do what they say; `call.voice` has the call speak with another voice from its next sentence,
//! and `call.sample` gives any voice's sound with no call on. The helpers' work goes on after the call.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use wisp_kernel::Command;

pub const PLUGIN_ID: &str = "wisp.call";
/// The switch (on by default, ADR-0245).
pub const ENABLED: &str = "call.on";
/// The model of the agent on the call; empty: the harness's fast one.
pub const MODEL: &str = "call.model";
/// Who does a short job: a helper, or [`ITSELF`] (ADR-0277).
pub const JOBS: &str = "call.jobs";
/// The agent on the call does short jobs itself.
pub const ITSELF: &str = "itself";
/// The voice of an agent on a call, one of [`VOICES`]; a crew member may have their own.
pub const VOICE: &str = "call.voice";
/// A voice an agent may speak with (Kyutai's, ADR-0246).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Voice {
    pub id: &'static str,
    pub name: &'static str,
    /// how it sounds, in a word or two
    pub sounds: &'static str,
}

const fn voice(id: &'static str, name: &'static str, sounds: &'static str) -> Voice {
    Voice { id, name, sounds }
}

/// The voices to pick from, the usual one first. Only ones free for any use: Marius, Javert, Bill, Peter, Stuart and Caro
/// are CC0; Charles, Paul, Eve, Anna, Fantine and Azelma are from VCTK (CC BY 4.0). Kyutai's others that may not be used
/// commercially (Cosette, Jean) stay out.
pub const VOICES: [Voice; 12] = [
    voice("marius", "Marius", "deep"),
    voice("javert", "Javert", "very deep"),
    voice("charles", "Charles", "very deep"),
    voice("bill_boerst", "Bill", "deep"),
    voice("peter_yearsley", "Peter", "deep"),
    voice("stuart_bell", "Stuart", "medium"),
    voice("paul", "Paul", "medium"),
    voice("eve", "Eve", "high"),
    voice("anna", "Anna", "high"),
    voice("fantine", "Fantine", "higher"),
    voice("caro_davy", "Caro", "higher"),
    voice("azelma", "Azelma", "highest"),
];

/// The voice of this id; one there isn't is the usual one.
#[must_use]
pub fn voice_of(id: &str) -> &'static Voice {
    VOICES.iter().find(|v| v.id == id).unwrap_or(&VOICES[0])
}

/// Its routes' permission.
pub const TALK: &str = "call:talk";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct StartArgs {
    /// the task to call about; none: a call from New task, whose first job starts one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub task: Option<String>,
    /// the crew member to call, by name or id: they answer, in their own voice, and what you ask for is a job of theirs
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub member: Option<String>,
    /// from New task: the harness and the folder picked there
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cwd: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct Started {
    /// the task its agent runs as: anyone who sees the task list knows it
    pub id: String,
    /// what its stream, its sound, `call.mute` and `call.end` are asked with
    pub line: String,
    /// the voice it speaks with, one of [`VOICES`]
    #[serde(default)]
    pub voice: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct LineArgs {
    pub line: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct MuteArgs {
    pub line: String,
    pub on: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct VoiceArgs {
    pub line: String,
    /// one of [`VOICES`], by its id
    pub voice: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct SampleArgs {
    /// one of [`VOICES`], by its id
    pub voice: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct Sample {
    /// base64, mono signed 16-bit little endian
    pub pcm: String,
    /// samples a second
    pub rate: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct GiveArgs {
    pub line: String,
    /// the uploads' ids
    pub files: Vec<String>,
}

/// A file the user put on the call.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct Given {
    /// its upload
    pub id: String,
    /// what it goes by on this call: two of one name are told apart
    pub name: String,
    pub mime: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct Ack {}

/// What the call shows in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "call/")]
pub enum State {
    Muted,
    Listening,
    Thinking,
    Speaking,
}

/// An agent working for the call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct Helper {
    /// its task
    pub id: String,
    pub name: String,
    pub state: HelperState,
    /// what it asks the user, answered with `runtime.answer`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub ask: Option<Question>,
    /// one of the user's own tasks, that was there before and got a message from this call
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub theirs: bool,
}

/// A helper's question, or its permission to give (its options are then Allow, Always and Deny).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "call/")]
pub struct Question {
    pub id: String,
    pub question: String,
    pub options: Vec<String>,
}

/// How the screen of a call stands to its words: the agent's pick, by what it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "call/")]
pub enum Layout {
    /// beside them; on a phone a sheet under them
    #[default]
    Side,
    /// under them, no more than a few lines
    Below,
    /// it has the page, and the words are its subtitles
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export, export_to = "call/")]
pub enum HelperState {
    Working,
    /// it waits on the user (a question, a permission): answered on screen, never by voice
    Needs,
    Done,
    /// the user stopped it before it finished
    Stopped,
    Failed,
}

/// One event of the call's stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "lowercase")]
#[ts(export, export_to = "call/")]
pub enum Down {
    /// the voice downloads (once per computer) and loads, 0..1
    Loading {
        progress: f64,
    },
    /// it's listening: the microphone's sound is heard from here on
    Ready {
        rate: u32,
    },
    State {
        state: State,
    },
    /// the user's words so far; `sent`: they went to the agent, the next are a new turn's
    Words {
        text: String,
        sent: bool,
    },
    /// sentence `n`, about to be spoken
    Say {
        n: u32,
        text: String,
    },
    /// a piece of its sound: base64, 24 kHz mono signed 16-bit little endian; `last`: there's no more of it
    Audio {
        n: u32,
        pcm: String,
        last: bool,
    },
    /// hold the voice where it is; go on from there; drop all that wasn't played
    Pause,
    Resume,
    Hush,
    Helpers {
        helpers: Vec<Helper>,
    },
    /// what the agent put on the call's screen (`put_in_screen`), in place of what was there: wisp blocks, and links
    /// (`{ type: "link", url, title, note? }`)
    Screen {
        #[ts(type = "Array<unknown>")]
        blocks: Vec<serde_json::Value>,
        #[serde(default)]
        layout: Layout,
    },
    /// all the user put on the call, the oldest first
    Files {
        files: Vec<Given>,
    },
    Ended {
        why: String,
    },
}

macro_rules! command {
    ($(#[$m:meta])* $name:ident = $id:literal : $args:ty => $out:ty) => {
        $(#[$m])*
        #[derive(Debug)]
        pub struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            const PERMISSION: Option<&'static str> = Some(TALK);
            type Args = $args;
            fn args_ts() -> Option<String> {
                Some(<$args as ::ts_rs::TS>::inline(&::ts_rs::Config::default()))
            }
            type Out = $out;
        }
    };
}

command!(
    /// Calls the agent: its id, for the call's stream.
    Start = "call.start": StartArgs => Started
);
command!(
    /// Mutes or unmutes the user.
    Mute = "call.mute": MuteArgs => Ack
);
command!(
    /// Puts the call on hold while the user talks on another, or takes it up again. Its helpers go on.
    Hold = "call.hold": MuteArgs => Ack
);
command!(
    /// The call's agent speaks with this voice from its next sentence. What the next call has is the setting's.
    Speak = "call.voice": VoiceArgs => Ack
);
command!(
    /// How a voice sounds: it introduces itself.
    Hear = "call.sample": SampleArgs => Sample
);
command!(
    /// Puts files on the call: its agent has them with the user's next words.
    Give = "call.give": GiveArgs => Ack
);
command!(
    /// Hangs up. The helpers go on.
    End = "call.end": LineArgs => Ack
);
