//! This computer's own wisp, as the installed app runs it: where its program is, the PATH a terminal has, and whether an
//! update put a newer app where this one was started from.

use crate::sys::Instant;
use std::ffi::OsString;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use serde_json::Value;

/// The port wisp has unless you gave it another.
const PORT: u16 = 4477;

/// The wisp on this computer. `wisp --port 5000` opens this app with `WISP_PORT` set.
#[must_use]
pub fn home() -> String {
    format!("http://127.0.0.1:{}", asked_port().unwrap_or(PORT))
}

/// The port this app was started for, when someone said.
#[must_use]
pub fn asked_port() -> Option<u16> {
    std::env::var("WISP_PORT").ok()?.parse().ok().filter(|p| *p > 0)
}

/// A `wisp` program, and what it has to be told to run as it did for `wisp` itself.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Program {
    pub bin: PathBuf,
    pub env: Vec<(&'static str, PathBuf)>,
}

const NAME: &str = if cfg!(windows) { "wisp.exe" } else { "wisp" };

/// The program this app starts: the one it was given, the one packed with it, the one `wisp` last left word of (the app
/// npm brings holds none and may be opened from the Dock). None: the one a terminal finds.
#[must_use]
pub fn program() -> Option<Program> {
    let given = std::env::var_os("WISP_BIN").map(PathBuf::from).filter(|p| p.is_file());
    let exe = std::env::current_exe().ok()?;
    if let Some(bin) = given.or_else(|| packed(&exe)) {
        return Some(Program { bin, env: Vec::new() });
    }
    left(&exe, user_home().as_deref())
}

fn user_home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The wisp packed with the app at `exe`: beside it in a checkout, in a macOS bundle's resources, in the install folder
/// on Windows, in `/usr/lib/wisp` on Linux (an `AppImage` holds the same tree). Never the app itself: it has the same name.
fn packed(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let me = exe.canonicalize().ok();
    ["../Resources/app", "resources/app", "../lib/wisp/resources/app", "."]
        .into_iter()
        .map(|d| dir.join(d).join(NAME))
        .find(|p| p.is_file() && p.canonicalize().ok() != me)
}

/// Whether this app was packed with a wisp: one from npm runs npm's.
#[must_use]
pub fn has_its_own() -> bool {
    std::env::current_exe().is_ok_and(|e| packed(&e).is_some())
}

/// What `wisp` wrote down for the app npm brought (`crates/wisp/src/desktop.rs`): the `desktop` folder the app is in,
/// then the default home's. A program that's gone since is passed over.
fn left(exe: &Path, user: Option<&Path>) -> Option<Program> {
    let near = exe.ancestors().find(|a| a.file_name().is_some_and(|n| n == "desktop")).map(|d| d.join("server.json"));
    let own = user.map(|h| h.join(".wisp/desktop/server.json"));
    near.into_iter().chain(own).find_map(|f| noted(&std::fs::read(f).ok()?)).filter(|r| r.bin.is_file())
}

fn noted(body: &[u8]) -> Option<Program> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let path = |k: &str| v.get(k)?.as_str().filter(|x| !x.is_empty()).map(PathBuf::from);
    let env = [("WISP_WEB_DIR", path("web")), ("WISP_HOME", path("home"))];
    Some(Program { bin: path("bin")?, env: env.into_iter().filter_map(|(k, p)| Some((k, p?))).collect() })
}

/// Said before and after the PATH, as a shell's own start may print anything.
const MARK: &str = "__WISP_PATH__";
/// How long a first start waits for the shell to say its PATH. After that wisp starts without it and is told once it's known.
const FIRST: Duration = Duration::from_millis(1500);
/// A shell that says nothing for this long never will.
const LAST: Duration = Duration::from_secs(30);

/// The PATH a terminal has. An app opened from the Dock has almost none, and agents are found on it.
pub struct Paths {
    pub now: Option<OsString>,
    /// what the shell says, when that comes later and differs
    later: Option<mpsc::Receiver<String>>,
}

impl Paths {
    /// The one kept from last time, at once: a shell that takes six seconds to start holds nothing up twice.
    #[must_use]
    pub fn ask(kept_in: Option<PathBuf>) -> Self {
        // started from a terminal, this is a terminal's PATH already
        if cfg!(windows) || std::fs::File::open("/dev/tty").is_ok() {
            return Self { now: None, later: None };
        }
        let kept = kept_in.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).map(|x| x.trim().to_owned()).filter(|x| !x.is_empty());
        let (tx, rx) = mpsc::channel();
        let was = kept.clone();
        std::thread::spawn(move || {
            let Some(said) = said_path(&shell(), LAST) else { return };
            let all = merge(&said, &std::env::var("PATH").unwrap_or_default());
            if was.as_ref() == Some(&all) {
                return;
            }
            if let Some(f) = kept_in {
                let _ = f.parent().map(std::fs::create_dir_all);
                let _ = std::fs::write(f, &all);
            }
            let _ = tx.send(all);
        });
        if let Some(k) = kept {
            return Self { now: Some(k.into()), later: Some(rx) };
        }
        match rx.recv_timeout(FIRST) {
            Ok(p) => Self { now: Some(p.into()), later: None },
            Err(_) => Self { now: None, later: Some(rx) },
        }
    }

    /// Tells the wisp that was started, on its own input, once the shell has answered.
    pub fn tell(self, mut to: std::process::ChildStdin) {
        let Some(rx) = self.later else { return };
        std::thread::spawn(move || {
            if let Some(line) = rx.recv().ok().as_deref().and_then(path_line) {
                let _ = to.write_all(line.as_bytes()).and_then(|()| to.flush());
            }
        });
    }
}

/// As `wisp serve` reads it (`FromShell`). None for what can't be one line.
fn path_line(path: &str) -> Option<String> {
    (!path.is_empty() && !path.contains(['\n', '\r', '\0'])).then(|| format!("wisp:path {path}\n"))
}

fn shell() -> PathBuf {
    let own = if cfg!(target_os = "macos") { "/bin/zsh" } else { "/bin/sh" };
    std::env::var_os("SHELL").filter(|x| !x.is_empty()).unwrap_or_else(|| own.into()).into()
}

fn said_path(shell: &Path, limit: Duration) -> Option<String> {
    let mut c = Command::new(shell);
    c.args(["-ilc", &format!("printf '{MARK}%s{MARK}' \"$PATH\"")]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    // a group of its own: what its start-up files left running goes with it
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut child = c.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut all, mut some) = (Vec::new(), [0_u8; 4096]);
        // not to the end: a job those files put in the background may hold it open for good
        while let Ok(n @ 1..) = out.read(&mut some) {
            all.extend_from_slice(some.get(..n).unwrap_or_default());
            if let Some(p) = between(&String::from_utf8_lossy(&all)) {
                let _ = tx.send(p);
                return;
            }
        }
    });
    let got = rx.recv_timeout(limit).ok();
    if got.is_none() && matches!(child.try_wait(), Ok(None)) {
        let _ = Command::new("/bin/kill").args(["-KILL", "--", &format!("-{}", child.id())]).stderr(Stdio::null()).status();
    }
    let _ = child.kill();
    let _ = child.wait();
    got
}

fn between(said: &str) -> Option<String> {
    let mut parts = said.split(MARK);
    let (_, path) = (parts.next()?, parts.next()?);
    // the second mark is in too
    parts.next()?;
    Some(path.trim().to_owned()).filter(|p| !p.is_empty())
}

/// The shell's first, then what this process had besides.
fn merge(shell: &str, had: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    shell.split(':').chain(had.split(':')).filter(|d| !d.is_empty() && seen.insert(*d)).collect::<Vec<_>>().join(":")
}

/// The file an update replaces: this program, or the whole `AppImage` it runs from.
fn mine() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| std::env::current_exe().ok())
}

type Stamp = (u64, Option<SystemTime>, u64);

fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok()?;
    #[cfg(unix)]
    let id = std::os::unix::fs::MetadataExt::ino(&m);
    #[cfg(not(unix))]
    let id = 0;
    Some((m.len(), m.modified().ok(), id))
}

/// The app as it was when it started.
pub struct Me(Option<(PathBuf, Stamp)>);

impl Default for Me {
    fn default() -> Self {
        Self(mine().and_then(|p| Some((stamp(&p)?, p))).map(|(x, p)| (p, x)))
    }
}

impl Me {
    /// Another app stands where this one was started from. One that's only gone isn't newer.
    #[must_use]
    pub fn replaced(&self) -> bool {
        self.0.as_ref().is_some_and(|(p, was)| stamp(p).is_some_and(|now| now != *was))
    }
}

/// What this run was told, for the one that takes over: `open` starts an app with none of it.
const TOLD: [&str; 7] =
    ["WISP_PORT", "WISP_HOME", "WISP_BIN", "WISP_WEB_DIR", "WISP_NATIVE_HOME", "WISP_NATIVE_QA_ASKS", "WISP_NATIVE_QA_HIDDEN"];

/// Starts the newer app once this one is gone: the bundle on a Mac, the `AppImage` on Linux. False when it's neither:
/// Rune then starts this same program again (`Tx::relaunch`).
#[must_use]
pub fn start_after_me() -> bool {
    let exe = std::env::current_exe().ok();
    let bundle = exe.as_deref().and_then(crate::bar::bundle).filter(|_| cfg!(target_os = "macos"));
    let image = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty() && cfg!(target_os = "linux"));
    let mut c = Command::new("/bin/sh");
    // ten seconds: one that hangs on its way out doesn't keep the new one away for good
    let wait = "p=$1; shift; for i in $(seq 100); do kill -0 \"$p\" 2>/dev/null || break; sleep 0.1; done; exec \"$@\"";
    c.args(["-c", wait, "sh", &crate::sys::pid().to_string()]);
    match (bundle, image) {
        (Some(app), _) => {
            c.arg("/usr/bin/open");
            for (k, v) in TOLD.iter().filter_map(|k| Some((k, std::env::var(k).ok()?))) {
                c.args(["--env", &format!("{k}={v}")]);
            }
            c.arg(app)
        }
        (None, Some(image)) => c.arg(image),
        (None, None) => return false,
    };
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    c.spawn().is_ok()
}

/// How often a wisp that keeps dying was started again lately.
#[derive(Default)]
pub struct Tries(Vec<Instant>);

impl Tries {
    /// Whether it may be started once more.
    pub fn once_more(&mut self, most: usize) -> bool {
        self.0.retain(|t| t.elapsed() < Duration::from_secs(600));
        let ok = self.0.len() < most;
        if ok {
            self.0.push(Instant::now());
        }
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wisp-own-{name}-{}", crate::sys::pid()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn file(p: PathBuf) -> PathBuf {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "x").unwrap();
        p
    }

    #[test]
    fn every_installed_shape_finds_its_wisp_and_never_itself() {
        let d = dir("packed");
        let exe = file(d.join("wisp.app/Contents/MacOS").join(NAME));
        assert_eq!(packed(&exe), None, "the app has the same name and is no server");
        let bin = file(d.join("wisp.app/Contents/Resources/app").join(NAME));
        assert_eq!(packed(&exe).unwrap().canonicalize().unwrap(), bin.canonicalize().unwrap());
        let (exe, bin) = (file(d.join("win").join(NAME)), file(d.join("win/resources/app").join(NAME)));
        assert_eq!(packed(&exe).unwrap().canonicalize().unwrap(), bin.canonicalize().unwrap());
        let (exe, bin) = (file(d.join("usr/bin").join(NAME)), file(d.join("usr/lib/wisp/resources/app").join(NAME)));
        assert_eq!(packed(&exe).unwrap().canonicalize().unwrap(), bin.canonicalize().unwrap());
        // a checkout's
        let (exe, bin) = (file(d.join("debug/wisp-native")), file(d.join("debug").join(NAME)));
        assert_eq!(packed(&exe).unwrap().canonicalize().unwrap(), bin.canonicalize().unwrap());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_app_npm_brought_runs_what_wisp_left_word_of() {
        let d = dir("left");
        let bin = file(d.join("npm").join(NAME));
        let exe = d.join("home/desktop/1.0.0/wisp.app/Contents/MacOS/wisp");
        assert_eq!(left(&exe, None), None);
        let note = serde_json::json!({ "bin": bin, "web": "/w", "home": "/h" });
        std::fs::write(file(d.join("home/desktop/server.json")), note.to_string()).unwrap();
        let r = left(&exe, None).unwrap();
        assert_eq!((r.bin.as_path(), r.env.len()), (bin.as_path(), 2));
        std::fs::remove_file(&bin).unwrap();
        assert_eq!(left(&exe, None), None, "uninstalled since");
        assert_eq!(noted(b"{}"), None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_path_is_read_from_a_noisy_shell() {
        assert_eq!(between(&format!("hello\n{MARK}/a:/b")), None, "not all of it yet");
        assert_eq!(between(&format!("hello\n{MARK}/a:/b{MARK}bye")).as_deref(), Some("/a:/b"));
        assert_eq!(merge("/a:/b", "/b:/c:"), "/a:/b:/c");
        assert_eq!(path_line("/a\nwisp:path /evil"), None, "never two lines");
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_that_never_ends_is_left() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = dir("shell");
        let sh = |name: &str, body: &str| {
            let p = file(d.join(name));
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        let ok = sh("ok", "PATH=/tools:$PATH; eval \"$2\"");
        assert!(said_path(&ok, Duration::from_secs(20)).unwrap().starts_with("/tools:"));
        let since = Instant::now();
        assert_eq!(said_path(&sh("stuck", "sleep 60"), Duration::from_millis(300)), None);
        assert!(since.elapsed() < Duration::from_secs(20));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_newer_app_in_its_place_is_seen_and_a_missing_one_isnt() {
        let d = dir("me");
        let p = file(d.join("app"));
        let me = Me(Some((p.clone(), stamp(&p).unwrap())));
        assert!(!me.replaced());
        std::fs::remove_file(&p).unwrap();
        assert!(!me.replaced());
        std::fs::write(&p, "a newer one").unwrap();
        assert!(me.replaced());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn one_that_keeps_dying_is_given_up_on() {
        let mut t = Tries::default();
        assert!(t.once_more(2) && t.once_more(2) && !t.once_more(2));
    }
}
