//! wisp.git's commands: what a client, an agent (MCP) or another plugin can ask of git by id, each with
//! the same permission as the service method it wraps (a service is never a back door, plan §6.11.1).
//! They take a folder (`path`): which folder a session works in is the worktrees plugin's business,
//! and its v1 routes (`/sessions/:id/changes…`) are thin adapters over these.

use serde::{Deserialize, Serialize};
use wisp_kernel::Command;

use crate::{Changes, Cloned, Status, Tools};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct PathArgs {
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // independent wire flags on git.changes
pub struct ChangesArgs {
    pub path: String,
    /// the ref the work left from (`origin/main`, a base branch, a sha)
    pub base: String,
    /// .env files shown unmasked (the page's Reveal)
    #[serde(default)]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub reveal: Vec<String>,
    /// .env masking on (v1 `defaults.maskEnvFiles` unless 'off')
    #[serde(default = "yes")]
    #[ts(as = "Option<bool>", optional)]
    pub mask: bool,
    /// with each file's stage state
    #[serde(default = "yes")]
    #[ts(as = "Option<bool>", optional)]
    pub stage_state: bool,
    /// files inline whatever their size (v1 routes); else past 512 KB they go as a blob ref
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub inline: bool,
    /// omit diff rows from `body` and return only `stats` (task head figures, background tab count)
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub stats_only: bool,
    /// rows sent in all: files past it come `held` (counts and stage state, no rows), each read on its own with
    /// `only` when it's opened. Unset, every file's rows (a 224-file change sent 1.6 MB; a 5,664-file one 39 MB)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub rows_max: Option<u32>,
    /// read these paths only (a held file's rows; a renamed one's old path with it, or git sees it added)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub only: Vec<String>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct RevertArgs {
    /// the folder (a worktree)
    pub dir: String,
    pub base: String,
    /// the file, relative to `dir`
    pub path: String,
    #[serde(default)]
    #[ts(optional)]
    pub hunk: Option<usize>,
    #[serde(default)]
    #[ts(optional)]
    pub key: Option<String>,
    /// Undo: the file's text from before (null: it wasn't there), if its hash is still `hash`
    #[serde(default, with = "double_option")]
    #[ts(type = "string | null", optional)]
    pub restore: Option<Option<String>>,
    #[serde(default)]
    #[ts(optional)]
    pub hash: Option<String>,
}

/// `restore` absent, `null`, or a string: three different requests.
mod double_option {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[allow(clippy::ref_option, clippy::option_option)]
    pub fn serialize<S: Serializer>(v: &Option<Option<String>>, s: S) -> Result<S::Ok, S::Error> {
        v.as_ref().map_or(Ok(None::<String>), |x| Ok(x.clone()))?.serialize(s)
    }
    #[allow(clippy::option_option)]
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
        Option::<String>::deserialize(d).map(Some)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reverted {
    pub ok: bool,
    /// sha1 of the file after (None: it's gone), for an Undo
    pub hash: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct StageArgs {
    pub dir: String,
    pub base: String,
    pub path: String,
    #[serde(default)]
    #[ts(optional)]
    pub hunk: Option<usize>,
    #[serde(default)]
    #[ts(optional)]
    pub key: Option<String>,
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub unstage: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct CommitArgs {
    pub dir: String,
    pub message: String,
    #[serde(default)]
    #[ts(as = "Option<bool>", optional)]
    pub all: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Committed {
    pub ok: bool,
    /// the short sha
    pub sha: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Done {
    pub ok: bool,
}

/// A picture that changed, as the base had it and as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
pub struct PictureArgs {
    /// the folder (a worktree)
    pub dir: String,
    pub base: String,
    /// the file, relative to `dir`
    pub path: String,
}

/// Its bytes in base64. `null`: it wasn't there (a new one, or one that's gone), it's no picture, or it's past 8 MB.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picture {
    pub was: Option<String>,
    pub now: Option<String>,
}

macro_rules! command {
    ($name:ident, $id:literal, $perm:literal, $ro:literal, $args:ty, $out:ty $(; $typed:ident)?) => {
        #[derive(Debug)]
        pub struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            const PERMISSION: Option<&'static str> = Some($perm);
            const READ_ONLY: bool = $ro;
            type Args = $args;
            $(fn args_ts() -> Option<String> {
                // `; typed`: the generated CLI's flags and --help come from the argument type (ADR-0022)
                let _ = stringify!($typed);
                Some(format!("{}{}", <$args as ::ts_rs::TS>::docs().unwrap_or_default(), <$args as ::ts_rs::TS>::inline(&::ts_rs::Config::default())))
            })?
            type Out = $out;
        }
    };
}

command!(GetStatus, "git.status", "git:status", true, PathArgs, Status; typed);
command!(GetChanges, "git.changes", "git:diff", true, ChangesArgs, Option<Changes>; typed);
command!(GetPicture, "git.picture", "git:diff", true, PictureArgs, Picture; typed);
command!(Revert, "git.revert", "git:revert", false, RevertArgs, Reverted; typed);
command!(Stage, "git.stage", "git:stage", false, StageArgs, Done; typed);
command!(Commit, "git.commit", "git:commit", false, CommitArgs, Committed; typed);
command!(GetTools, "git.tools", "git:read", true, (), Tools; typed);
command!(GetOrigin, "git.origin", "git:read", true, crate::OriginArgs, crate::Origin; typed);
command!(GithubRepos, "git.githubRepos", "git:read", true, crate::GithubReposArgs, Vec<crate::GithubRepo>; typed);
command!(Checkout, "git.checkout", "git:clone", false, crate::CheckoutArgs, Cloned; typed);
command!(Clone, "git.clone", "git:clone", false, crate::CloneRequest, Cloned; typed);
