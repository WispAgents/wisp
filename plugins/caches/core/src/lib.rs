//! wisp.caches core (ADR-0219), sans-IO: which tool caches this computer has (per OS, with each tool's own env
//! override), when one is busy (its tool is running), and the Free up space group they make. The host measures,
//! lists the processes and frees; nothing here touches the disk.
//!
//! Only caches the tool makes again when it needs them are listed, never a folder that holds the user's work or
//! settings, and never `~/Library/Caches` or `~/.cache` as a whole: those belong to every app.

use std::collections::{BTreeMap, HashMap};

use wisp_machine_api::this_mac::{PickGroup, PickItem};

/// A measure this recent stands (a Free measures again).
pub const FRESH_MS: i64 = 6 * 3_600_000;

/// How a cache goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Via {
    /// what's inside its folders (`CACHEDIR.TAG` stays)
    Contents,
    /// the tool's own command, where its files can't simply go (Go's read-only module cache) or only part of it
    /// should (pnpm's store keeps what a project links)
    Command(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cache {
    pub id: &'static str,
    pub label: &'static str,
    /// why it may go, after its path
    pub why: &'static str,
    /// what freeing it costs later
    pub cost: &'static str,
    pub paths: Vec<String>,
    pub via: Via,
    /// running programs (by file name, `.exe` dropped) that make it busy
    pub tools: &'static [&'static str],
    /// words in a running command line that make it busy (a Gradle daemon runs as `java … GradleDaemon`, a browser
    /// Playwright started has `ms-playwright` in its flags); its program's name says nothing then
    pub marks: &'static [&'static str],
    /// what's said when one of `marks` is running
    pub marked: &'static str,
    /// listed only when its folder carries `CACHEDIR.TAG` (cargo's target dir: a folder named by a setting could be
    /// anything)
    pub tagged: bool,
}

/// What the caches' folders depend on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub home: String,
    /// `darwin`, `win32` or `linux`
    pub platform: String,
    pub env: BTreeMap<String, String>,
    /// `~/.cargo/config.toml`'s text, when there is one (its `[build] target-dir`)
    pub cargo_config: Option<String>,
}

impl Query {
    fn win(&self) -> bool {
        self.platform == "win32"
    }
    fn sep(&self) -> char {
        if self.win() { '\\' } else { '/' }
    }
    pub fn join(&self, base: &str, parts: &[&str]) -> String {
        let sep = self.sep();
        let mut out = base.trim_end_matches(sep).to_owned();
        for p in parts {
            out.push(sep);
            out.push_str(p);
        }
        out
    }
    fn home_at(&self, parts: &[&str]) -> String {
        self.join(&self.home, parts)
    }
    fn var(&self, key: &str) -> Option<String> {
        self.env.get(key).filter(|v| !v.is_empty()).cloned()
    }
    /// The per-user cache folder: `~/Library/Caches`, `$XDG_CACHE_HOME` or `~/.cache`, `%LOCALAPPDATA%`.
    fn user_cache(&self, mac: &[&str], linux: &[&str], win: &[&str]) -> String {
        match self.platform.as_str() {
            "darwin" => self.join(&self.home_at(&["Library", "Caches"]), mac),
            "win32" => self.join(&self.local_app_data(), win),
            _ => self.join(&self.var("XDG_CACHE_HOME").unwrap_or_else(|| self.home_at(&[".cache"])), linux),
        }
    }
    fn local_app_data(&self) -> String {
        self.var("LOCALAPPDATA").unwrap_or_else(|| self.home_at(&["AppData", "Local"]))
    }
    /// `~` at the start, as the user wrote it in a config.
    fn expand(&self, p: &str) -> String {
        match p.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => format!("{}{rest}", self.home.trim_end_matches(self.sep())),
            _ => p.to_owned(),
        }
    }
}

fn absolute(p: &str) -> bool {
    p.starts_with('/') || p.starts_with(r"\\") || (p.len() > 2 && p.as_bytes()[1] == b':')
}

/// `[build] target-dir = "…"` in a cargo config (the only key read; a table or inline form both work).
pub fn cargo_target_dir(config: &str) -> Option<String> {
    let mut in_build = false;
    for line in config.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            in_build = l == "[build]";
            continue;
        }
        let key = if in_build { "target-dir" } else { "build.target-dir" };
        if let Some(rest) = l.strip_prefix(key).map(str::trim_start).and_then(|r| r.strip_prefix('=')) {
            let v = rest.trim().trim_matches(|c| c == '"' || c == '\'');
            if !v.is_empty() {
                return Some(v.to_owned());
            }
        }
    }
    None
}

/// The caches this computer may have, in the order they're shown when sizes tie. Folders that aren't there are the
/// host's to drop.
pub fn caches(q: &Query) -> Vec<Cache> {
    let mut out = rust(q);
    out.extend(javascript(q));
    out.extend(others(q));
    out
}

/// Cargo's shared build output and its downloads.
fn rust(q: &Query) -> Vec<Cache> {
    let mut out = Vec::new();
    let cargo_home = q.var("CARGO_HOME").unwrap_or_else(|| q.home_at(&[".cargo"]));
    let target = q.var("CARGO_TARGET_DIR").or_else(|| q.cargo_config.as_deref().and_then(cargo_target_dir)).map(|t| q.expand(&t));
    if let Some(t) = target.filter(|t| absolute(t)) {
        out.push(Cache {
            id: "cargo-target",
            label: "Cargo build output",
            why: "shared by every checkout · the next build makes it again",
            cost: "the next cargo build compiles everything again",
            paths: vec![t],
            via: Via::Contents,
            tools: &["cargo", "rustc", "rust-analyzer"],
            marks: &[],
            marked: "",
            tagged: true,
        });
    }
    out.push(Cache {
        id: "cargo-registry",
        label: "Cargo downloads",
        why: "crates and git dependencies, downloaded again when a build needs them",
        cost: "the next cargo build downloads its crates again",
        paths: vec![
            q.join(&cargo_home, &["registry", "cache"]),
            q.join(&cargo_home, &["registry", "src"]),
            q.join(&cargo_home, &["git", "checkouts"]),
        ],
        via: Via::Contents,
        tools: &["cargo"],
        marks: &[],
        marked: "",
        tagged: false,
    });
    out
}

/// pnpm, npm, Yarn, and the browsers Playwright and Puppeteer download.
fn javascript(q: &Query) -> Vec<Cache> {
    let mut out = Vec::new();
    let pnpm = match q.platform.as_str() {
        "darwin" => q.home_at(&["Library", "pnpm", "store"]),
        "win32" => q.join(&q.local_app_data(), &["pnpm", "store"]),
        _ => q.join(&q.var("XDG_DATA_HOME").unwrap_or_else(|| q.home_at(&[".local", "share"])), &["pnpm", "store"]),
    };
    out.push(Cache {
        id: "pnpm",
        label: "pnpm store",
        why: "only packages no project links any more go (pnpm store prune)",
        cost: "nothing a project uses goes",
        paths: vec![pnpm],
        via: Via::Command(vec!["pnpm".into(), "store".into(), "prune".into()]),
        tools: &["pnpm"],
        marks: &[],
        marked: "",
        tagged: false,
    });
    let npm = q
        .var("npm_config_cache")
        .unwrap_or_else(|| if q.win() { q.join(&q.local_app_data(), &["npm-cache"]) } else { q.home_at(&[".npm"]) });
    out.push(Cache {
        id: "npm",
        label: "npm cache",
        why: "package downloads, fetched again on the next install",
        cost: "the next npm install downloads again",
        paths: vec![q.join(&npm, &["_cacache"])],
        via: Via::Contents,
        tools: &["npm", "npx"],
        marks: &[],
        marked: "",
        tagged: false,
    });
    out.push(Cache {
        id: "yarn",
        label: "Yarn cache",
        why: "package downloads, fetched again on the next install",
        cost: "the next yarn install downloads again",
        paths: vec![q.user_cache(&["Yarn"], &["yarn"], &["Yarn", "Cache"])],
        via: Via::Contents,
        tools: &["yarn"],
        marks: &[],
        marked: "",
        tagged: false,
    });
    let pw = q
        .var("PLAYWRIGHT_BROWSERS_PATH")
        .filter(|p| p != "0")
        .unwrap_or_else(|| q.user_cache(&["ms-playwright"], &["ms-playwright"], &["ms-playwright"]));
    out.push(Cache {
        id: "playwright",
        label: "Playwright browsers",
        why: "browsers it downloaded; `npx playwright install` gets them again",
        cost: "browser tests download their browsers again",
        paths: vec![pw],
        via: Via::Contents,
        tools: &[],
        marks: &["ms-playwright", "playwright"],
        marked: "a Playwright browser is running",
        tagged: false,
    });
    out.push(Cache {
        id: "puppeteer",
        label: "Puppeteer browsers",
        why: "browsers it downloaded, fetched again on the next install",
        cost: "the next install downloads Chrome again",
        paths: vec![q.var("PUPPETEER_CACHE_DIR").unwrap_or_else(|| q.home_at(&[".cache", "puppeteer"]))],
        via: Via::Contents,
        tools: &[],
        marks: &["puppeteer"],
        marked: "a Puppeteer browser is running",
        tagged: false,
    });
    out
}

/// Go, Gradle, Xcode and pip.
fn others(q: &Query) -> Vec<Cache> {
    let mut out = Vec::new();
    let gradle = q.var("GRADLE_USER_HOME").unwrap_or_else(|| q.home_at(&[".gradle"]));
    out.push(Cache {
        id: "gradle",
        label: "Gradle caches",
        why: "dependencies and build caches, downloaded again on the next build",
        cost: "the next Gradle build downloads and builds again",
        paths: vec![q.join(&gradle, &["caches"])],
        via: Via::Contents,
        tools: &["gradle", "gradlew"],
        marks: &["GradleDaemon", "GradleWrapperMain"],
        marked: "a Gradle daemon is running",
        tagged: false,
    });
    out.push(Cache {
        id: "go-build",
        label: "Go build cache",
        why: "compiled packages, made again by the next build",
        cost: "the next go build compiles again",
        paths: vec![q.var("GOCACHE").unwrap_or_else(|| q.user_cache(&["go-build"], &["go-build"], &["go-build"]))],
        via: Via::Contents,
        tools: &["go", "gopls"],
        marks: &[],
        marked: "",
        tagged: false,
    });
    let gomod = q
        .var("GOMODCACHE")
        .or_else(|| q.var("GOPATH").map(|p| q.join(&p, &["pkg", "mod"])))
        .unwrap_or_else(|| q.home_at(&["go", "pkg", "mod"]));
    out.push(Cache {
        id: "go-mod",
        label: "Go modules",
        why: "module downloads (go clean -modcache), fetched again when a build needs them",
        cost: "the next go build downloads its modules again",
        paths: vec![gomod],
        via: Via::Command(vec!["go".into(), "clean".into(), "-modcache".into()]),
        tools: &["go", "gopls"],
        marks: &[],
        marked: "",
        tagged: false,
    });
    if q.platform == "darwin" {
        out.push(Cache {
            id: "xcode",
            label: "Xcode DerivedData",
            why: "build products and indexes, made again by the next build",
            cost: "the next Xcode build and index start from nothing",
            paths: vec![q.home_at(&["Library", "Developer", "Xcode", "DerivedData"])],
            via: Via::Contents,
            tools: &["Xcode", "xcodebuild", "XCBBuildService"],
            marks: &[],
            marked: "",
            tagged: false,
        });
    }
    out.push(Cache {
        id: "pip",
        label: "pip cache",
        why: "package downloads and built wheels, fetched again on the next install",
        cost: "the next pip install downloads again",
        paths: vec![q.var("PIP_CACHE_DIR").unwrap_or_else(|| q.user_cache(&["pip"], &["pip"], &["pip", "Cache"]))],
        via: Via::Contents,
        tools: &["pip", "pip3", "uv"],
        marks: &[],
        marked: "",
        tagged: false,
    });
    out
}

/// The program names in a process listing: `ps -axo args=` lines (the first word's file name) or `tasklist /fo csv
/// /nh` lines (the first field, `.exe` dropped). The whole lines are kept beside them for [`Cache::marks`].
pub fn programs(listing: &str) -> Vec<(String, String)> {
    listing
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let first = if let Some(rest) = l.strip_prefix('"') {
                rest.split('"').next().unwrap_or_default()
            } else {
                l.split_whitespace().next().unwrap_or_default()
            };
            let name = first.rsplit(['/', '\\']).next().unwrap_or(first);
            let name = name.strip_suffix(".exe").or_else(|| name.strip_suffix(".EXE")).unwrap_or(name);
            (name.to_owned(), l.to_owned())
        })
        .collect()
}

/// Why `c` can't go now: the first of its tools that's running, or what one of its marks means.
pub fn busy(c: &Cache, programs: &[(String, String)]) -> Option<String> {
    programs.iter().find_map(|(name, line)| {
        if c.tools.iter().any(|t| t == name) {
            Some(format!("{name} is running"))
        } else if c.marks.iter().any(|m| line.contains(m)) {
            Some(c.marked.to_owned())
        } else {
            None
        }
    })
}

/// `du -sk a b …`: bytes by path.
pub fn parse_du(out: &str) -> HashMap<String, u64> {
    out.lines()
        .filter_map(|l| {
            let (k, p) = l.split_once('\t')?;
            Some((p.to_owned(), k.trim().parse::<u64>().ok()? * 1024))
        })
        .collect()
}

/// Never freed, whatever a setting says: the root, a drive, the home folder or a folder above it, or anything less
/// than three levels deep (`/Users/a` is two).
pub fn safe(path: &str, home: &str) -> bool {
    let norm = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let (p, h) = (norm(path), norm(home));
    let depth = p.split('/').filter(|s| !s.is_empty()).count();
    depth >= 3 && p != h && !h.starts_with(&format!("{p}/")) && !p.split('/').any(|s| s == "..")
}

/// `path` with `~` for the home folder.
pub fn tilde(path: &str, home: &str) -> String {
    let home = home.trim_end_matches(['/', '\\']);
    match path.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with(['/', '\\'])) => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

/// One measured cache: its folders that are there with their bytes, and why it's busy now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measured {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub cost: String,
    pub bytes: u64,
    pub busy: Option<String>,
}

/// A cache as a row: its folders (as `~/…`) and why it may go; `None` when nothing of it was measured.
#[allow(clippy::implicit_hasher)]
pub fn measured(c: &Cache, sizes: &HashMap<String, u64>, home: &str, busy: Option<String>) -> Option<Measured> {
    let there: Vec<&String> = c.paths.iter().filter(|p| sizes.contains_key(*p)).collect();
    let bytes: u64 = there.iter().filter_map(|p| sizes.get(*p)).sum();
    if bytes == 0 {
        return None;
    }
    let first = there.first().map(|p| tilde(p, home)).unwrap_or_default();
    let more = if there.len() > 1 { format!(" and {} more", there.len() - 1) } else { String::new() };
    Some(Measured {
        id: c.id.to_owned(),
        label: c.label.to_owned(),
        detail: format!("{first}{more} · {}", c.why),
        cost: c.cost.to_owned(),
        bytes,
        busy,
    })
}

pub const TITLE: &str = "Tool caches";
pub const NOTE_ON: &str = "What your tools make again when they need it. Never your code, never a cache whose tool is running.";
pub const NOTE_OFF: &str =
    "Show the caches your tools make again (cargo, pnpm, npm, Gradle, Go, browsers, Xcode, pip) and free the ones you pick.";

/// The Free up space group: off, its switch alone; on, the measured caches biggest first (`measuring` before the
/// first measure ends).
pub fn group(on: bool, list: Option<&[Measured]>) -> PickGroup {
    let mut items: Vec<PickItem> = list
        .unwrap_or_default()
        .iter()
        .map(|m| PickItem {
            id: m.id.clone(),
            label: m.label.clone(),
            detail: m.detail.clone(),
            bytes: m.bytes,
            cost: m.cost.clone(),
            busy: m.busy.clone(),
        })
        .collect();
    items.sort_by_key(|i| std::cmp::Reverse(i.bytes));
    PickGroup {
        title: TITLE.into(),
        note: if on { NOTE_ON } else { NOTE_OFF }.into(),
        command: "caches.clean".into(),
        setting: "caches.enabled".into(),
        on,
        measuring: on && list.is_none(),
        items: if on { items } else { Vec::new() },
    }
}

#[cfg(test)]
mod tests;
