#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;

fn mac() -> Query {
    Query { home: "/Users/a".into(), platform: "darwin".into(), ..Query::default() }
}

fn by_id<'a>(all: &'a [Cache], id: &str) -> &'a Cache {
    all.iter().find(|c| c.id == id).unwrap()
}

/// Each tool's own env override wins over its default folder; the defaults are where each tool keeps its cache on
/// that OS.
#[test]
fn each_cache_is_where_its_tool_keeps_it_on_each_os() {
    let all = caches(&mac());
    assert!(all.iter().all(|c| c.id != "cargo-target"), "no target dir set: no shared build output to list");
    assert_eq!(by_id(&all, "pnpm").paths, ["/Users/a/Library/pnpm/store"]);
    assert_eq!(by_id(&all, "go-build").paths, ["/Users/a/Library/Caches/go-build"]);
    assert_eq!(by_id(&all, "go-mod").paths, ["/Users/a/go/pkg/mod"]);
    assert_eq!(by_id(&all, "cargo-registry").paths[0], "/Users/a/.cargo/registry/cache");
    assert!(all.iter().any(|c| c.id == "xcode"));

    let mut linux = Query { home: "/home/a".into(), platform: "linux".into(), ..Query::default() };
    linux.env.insert("XDG_CACHE_HOME".into(), "/x/cache".into());
    linux.env.insert("GOPATH".into(), "/g".into());
    linux.env.insert("CARGO_HOME".into(), "/c".into());
    let all = caches(&linux);
    assert_eq!(by_id(&all, "pip").paths, ["/x/cache/pip"]);
    assert_eq!(by_id(&all, "go-mod").paths, ["/g/pkg/mod"]);
    assert_eq!(by_id(&all, "cargo-registry").paths[0], "/c/registry/cache");
    assert_eq!(by_id(&all, "pnpm").paths, ["/home/a/.local/share/pnpm/store"]);
    assert!(all.iter().all(|c| c.id != "xcode"), "Xcode is macOS only");

    let mut win = Query { home: r"C:\Users\a".into(), platform: "win32".into(), ..Query::default() };
    win.env.insert("LOCALAPPDATA".into(), r"C:\Users\a\AppData\Local".into());
    assert_eq!(by_id(&caches(&win), "npm").paths, [r"C:\Users\a\AppData\Local\npm-cache\_cacache"]);
}

/// The shared target dir comes from `CARGO_TARGET_DIR`, else `~/.cargo/config.toml`'s `[build] target-dir` (`~`
/// expanded); a relative one is a folder per project, which ADR-0144 already covers in wisp's worktrees.
#[test]
fn the_shared_cargo_target_dir_is_found_from_the_env_or_cargo_config() {
    let mut q = mac();
    q.cargo_config = Some("[net]\nretry = 2\n\n[build]\ntarget-dir = \"~/.cargo-target\"\njobs = 8\n".into());
    let t = caches(&q).into_iter().find(|c| c.id == "cargo-target").unwrap();
    assert_eq!(t.paths, ["/Users/a/.cargo-target"]);
    assert!(t.tagged, "listed only with cargo's CACHEDIR.TAG");
    q.env.insert("CARGO_TARGET_DIR".into(), "/t".into());
    assert_eq!(by_id(&caches(&q), "cargo-target").paths, ["/t"], "the env wins");
    q.env.insert("CARGO_TARGET_DIR".into(), "target".into());
    assert!(caches(&q).iter().all(|c| c.id != "cargo-target"), "a relative target dir is per project");
    assert_eq!(cargo_target_dir("build.target-dir = '/x'"), Some("/x".into()));
    assert_eq!(cargo_target_dir("[profile.dev]\ntarget-dir = \"/no\""), None, "only [build]'s");
}

#[test]
fn a_cache_is_busy_while_its_tool_or_its_daemon_runs() {
    let ps = programs(
        "/Users/a/.cargo/bin/cargo build\n/usr/bin/java -cp x org.gradle.launcher.daemon.bootstrap.GradleDaemon 8.5\n\"C:\\Program Files\\Go\\bin\\go.exe\" test\n",
    );
    assert_eq!(ps[0].0, "cargo");
    assert_eq!(ps[2].0, "go");
    let all = caches(&mac());
    assert_eq!(busy(by_id(&all, "cargo-registry"), &ps).as_deref(), Some("cargo is running"));
    assert_eq!(busy(by_id(&all, "gradle"), &ps).as_deref(), Some("a Gradle daemon is running"));
    assert_eq!(busy(by_id(&all, "go-build"), &ps).as_deref(), Some("go is running"));
    assert_eq!(busy(by_id(&all, "pip"), &ps), None);
    let chrome = programs("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome --user-data-dir=/x/ms-playwright/chromium-1\n");
    assert_eq!(
        busy(by_id(&all, "playwright"), &chrome).as_deref(),
        Some("a Playwright browser is running"),
        "a path with spaces names nothing"
    );
    let tasklist = programs("\"cargo.exe\",\"1234\",\"Console\",\"1\",\"10,000 K\"\n");
    assert_eq!(tasklist[0].0, "cargo");
}

/// A setting can name any folder: the root, a drive, the home folder and anything above or near it never go.
#[test]
fn the_home_folder_and_anything_near_the_root_is_never_freed() {
    assert!(safe("/Users/a/.cargo/registry/cache", "/Users/a"));
    assert!(safe("/Users/a/.cargo-target", "/Users/a"), "three levels deep");
    assert!(!safe("/Users/a", "/Users/a"));
    assert!(!safe("/Users/a/", "/Users/a"));
    assert!(!safe("/Users", "/Users/a"));
    assert!(!safe("/", "/Users/a"));
    assert!(!safe("/tmp/x", "/Users/a"), "two levels");
    assert!(!safe("/Users/a/x/../..", "/Users/a"));
    assert!(!safe(r"C:\", r"C:\Users\a"));
    assert!(!safe(r"C:\Users\A", r"C:\Users\a"), "Windows paths compare without case");
    assert!(safe(r"C:\Users\a\AppData\Local\npm-cache\_cacache", r"C:\Users\a"));
}

/// Off: the switch alone, nothing measured. On: measuring until the first measure, then the caches biggest first; a
/// busy one is listed but isn't in the group's ids or bytes.
#[test]
fn the_group_is_its_switch_when_off_and_the_caches_biggest_first_when_on() {
    let off = group(false, None);
    assert!(!off.on && off.items.is_empty() && !off.measuring);
    assert_eq!((off.setting.as_str(), off.command.as_str()), ("caches.enabled", "caches.clean"));
    assert!(group(true, None).measuring);

    let all = caches(&mac());
    let sizes: HashMap<String, u64> = [
        ("/Users/a/Library/pnpm/store".to_owned(), 21),
        ("/Users/a/.cargo/registry/cache".to_owned(), 2),
        ("/Users/a/.cargo/registry/src".to_owned(), 3),
        ("/Users/a/Library/Caches/pip".to_owned(), 0),
    ]
    .into();
    let list: Vec<Measured> =
        all.iter().filter_map(|c| measured(c, &sizes, "/Users/a", (c.id == "pnpm").then(|| "pnpm is running".to_owned()))).collect();
    assert_eq!(list.len(), 2, "pip measured nothing: not listed");
    assert_eq!(
        list[0].detail,
        "~/.cargo/registry/cache and 1 more · crates and git dependencies, downloaded again when a build needs them"
    );
    let g = group(true, Some(&list)).into_group("cache");
    assert_eq!((g.kind.as_str(), g.count, g.bytes, g.ids.clone()), ("cache", 1, 5, vec!["cargo-registry".to_owned()]));
    let items = g.extra["items"].as_array().unwrap();
    assert_eq!(items[0]["id"], "pnpm", "biggest first, busy or not");
    assert_eq!(items[0]["busy"], "pnpm is running");
    assert!(items[1].get("busy").is_none());
    assert_eq!(g.extra["on"], true);
}
