//! `ship.forge@1` (ADR-0252): where a repo's pull requests live. Ship asks the forge that claims the repo's remote,
//! or the pull request's link; what none claims goes to GitHub's CLI, as before. A built-in host (wisp.gitlab)
//! contributes a [`Forge`]; a user's plugin says the same in its manifest (`contributes["ship.forge"]`, a
//! [`ForgeItem`]) and answers [`ForgeAsk`]s with one command.

use serde::{Deserialize, Serialize};
use wisp_kernel::{BoxFuture, Point};

use crate::model::{CheckItem, PrDetail, PrSummary};

pub const FORGE_POINT: &str = "ship.forge";
pub const FORGE: Point<dyn Forge> = Point::new(FORGE_POINT, 1);

/// Why a forge couldn't. Its words reach the user and the agent: never a token in them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "text", rename_all = "lowercase")]
pub enum ForgeError {
    Said(String),
    /// the base branch's rules hold the merge and this forge can bypass them (`MergeAsk::admin`): the UI asks
    Blocked(String),
}

pub type ForgeResult<T> = std::result::Result<T, ForgeError>;
pub type ForgeFuture<'a, T> = BoxFuture<'a, ForgeResult<T>>;

/// A git remote's parts. Its user and password are dropped here, so no link or error made from it carries one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remote {
    /// lower-cased
    pub host: String,
    /// an http(s) remote's own port; an ssh one says nothing about the web's
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// `group/sub/app`, without `.git`
    pub path: String,
}

impl Remote {
    /// `https://[user[:pw]@]host[:port]/path`, `ssh://…`, `git://…` or `[user@]host:path`. None for a path on disk.
    pub fn parse(url: &str) -> Option<Self> {
        let u = url.trim();
        let (web, auth, path) = if let Some((scheme, rest)) = u.split_once("://") {
            let web = matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https");
            if !web && !matches!(scheme.to_ascii_lowercase().as_str(), "ssh" | "git" | "git+ssh") {
                return None;
            }
            let (auth, path) = rest.split_once('/')?;
            (web, auth, path)
        } else {
            let (auth, path) = u.split_once(':')?;
            // `C:\repo`, `./a:b`: paths, not hosts
            if auth.contains(['/', '\\']) || path.starts_with('\\') || (auth.len() == 1 && !auth.contains('@')) {
                return None;
            }
            (false, auth, path)
        };
        let host = auth.rsplit('@').next().unwrap_or(auth);
        let (host, port) = host.rsplit_once(':').map_or((host, None), |(h, p)| (h, p.parse().ok()));
        let path = path.split(['?', '#']).next().unwrap_or_default().trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        let named = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.');
        (!host.is_empty() && host.chars().all(named) && !path.is_empty()).then(|| Self {
            host: host.to_ascii_lowercase(),
            port: port.filter(|_| web),
            path: path.to_owned(),
        })
    }
}

/// Which pull request, as ship knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrAt {
    /// a folder of the task (a CLI's working folder)
    pub dir: String,
    /// its link, a number in `remote`'s repo, or a branch
    pub pr: String,
    /// the repo's remote; None when `pr` is a link
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<Remote>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewPr {
    pub dir: String,
    pub remote: Remote,
    pub branch: String,
    pub base: String,
    pub title: String,
    pub body: String,
    pub draft: bool,
}

/// Squash exactly `head`, a draft readied first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeAsk {
    pub pr: PrSummary,
    /// bypass the base branch's rules
    #[serde(default)]
    pub admin: bool,
}

/// An unresolved, not outdated review thread from a person.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenThread {
    pub id: String,
    pub path: String,
    pub line: Option<u32>,
    /// (author, body), in order
    pub comments: Vec<(String, String)>,
    /// the time of its last comment: a new answer makes it news again
    pub last_at: String,
}

impl OpenThread {
    pub fn key(&self) -> String {
        format!("{}@{}", self.id, self.last_at)
    }
}

/// A pull request's link as a forge reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrLink {
    /// canonical: no tail, no query
    pub url: String,
    pub repo: String,
}

/// One host of pull requests. `checked_at` and `forge` of what it answers are ship's to set.
pub trait Forge: Send + Sync + 'static {
    /// As a person reads it: `GitLab`.
    fn name(&self) -> &str;
    /// Whether this remote's repo is on this host. False while the host is switched off.
    fn claims(&self, remote: &Remote) -> bool;
    /// `url` as a pull request of this host, whatever its tail. None while the host is switched off.
    fn link(&self, url: &str) -> Option<PrLink>;
    fn view<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, PrSummary>;
    fn detail<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, PrDetail>;
    /// Failing first.
    fn checks<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, Vec<CheckItem>>;
    /// A failing check's log by its link, as plain lines; "" when it has none to read.
    fn log<'a>(&'a self, dir: &'a str, url: &'a str) -> ForgeFuture<'a, String>;
    /// Whether `check` fails on the pull request's base too; false when the host can't tell.
    fn fails_on_base<'a>(&'a self, at: &'a PrAt, base: &'a str, check: &'a str) -> ForgeFuture<'a, bool>;
    fn threads<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, Vec<OpenThread>>;
    /// Whether whoever is signed in opened it.
    fn is_mine<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, bool>;
    fn diff<'a>(&'a self, at: &'a PrAt) -> ForgeFuture<'a, String>;
    fn create<'a>(&'a self, new: &'a NewPr) -> ForgeFuture<'a, PrSummary>;
    fn merge<'a>(&'a self, at: &'a PrAt, ask: &'a MergeAsk) -> ForgeFuture<'a, ()>;
}

/// `contributes["ship.forge"]` of a user's plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForgeItem {
    pub name: String,
    /// the hosts it answers for, exactly
    pub hosts: Vec<String>,
    /// what stands between the repo and the number in a pull request's link: `/pulls/`
    pub link: String,
    /// the plugin's command that answers [`ForgeAsk`]: `user.<slug>.forge`
    pub command: String,
}

/// What ship asks such a command; it answers with the [`Forge`] method's result as JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ForgeAsk {
    View { at: PrAt },
    Detail { at: PrAt },
    Checks { at: PrAt },
    Log { dir: String, url: String },
    FailsOnBase { at: PrAt, base: String, check: String },
    Threads { at: PrAt },
    IsMine { at: PrAt },
    Diff { at: PrAt },
    Create { new: NewPr },
    Merge { at: PrAt, ask: MergeAsk },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_is_read_however_git_spells_it_and_never_keeps_its_credentials() {
        let r = |u: &str| Remote::parse(u).map(|r| (r.host, r.port, r.path));
        let at = |h: &str, port: Option<u16>, p: &str| Some((h.to_owned(), port, p.to_owned()));
        assert_eq!(r("https://gitlab.com/group/sub/app.git"), at("gitlab.com", None, "group/sub/app"));
        assert_eq!(r("https://oauth2:glpat-x@GitLab.acme.com:8443/a/b/"), at("gitlab.acme.com", Some(8443), "a/b"));
        assert_eq!(r("git@gitlab.com:group/app.git"), at("gitlab.com", None, "group/app"));
        assert_eq!(
            r("ssh://git@gitlab.acme.com:2222/group/app.git"),
            at("gitlab.acme.com", None, "group/app"),
            "ssh's port isn't the web's"
        );
        assert_eq!(r("work:group/app"), at("work", None, "group/app"), "an alias of ~/.ssh/config");
        for path in ["/srv/git/app.git", "C:\\code\\app", "C:/code/app", "./a:b", "file:///srv/app", "", "https://gitlab.com", "a b:c"] {
            assert_eq!(r(path), None, "{path}");
        }
    }
}
