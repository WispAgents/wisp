//! `init.js` (ADR-0287): a file of yours in this wisp's home that sets the app up, as Vim's vimrc does. It's a plugin like
//! any other, `user.init`, whose manifest is written here from the file: what it draws, and what its `// may:` lines ask.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::json;
use wisp_kernel::run_entry::{HEARS, SHOWS, STEPS, lang_ok};
use wisp_kernel::{Call, Ctx, Result, Setup, WireError};
use wisp_plugins_api::SetEnabled;

pub const ID: &str = "user.init";
const FILE: &str = "init.js";
/// What it may do without a line that says so: see your tasks, and keep things of its own.
const MAY: [&str; 4] = ["plugins:kept", "runtime:get", "runtime:list", "runtime:turns"];

/// The file as you find it: everything in it does something, or shows how.
const STARTER: &str = include_str!("../init.js");

/// `plugins.init`
#[derive(Debug)]
pub struct Init;
impl wisp_kernel::Command for Init {
    const ID: &'static str = "plugins.init";
    const PERMISSION: Option<&'static str> = Some(wisp_plugins_api::perm::WRITE);
    type Args = serde_json::Value;
    type Out = Loaded;
    fn args_ts() -> Option<String> {
        wisp_plugins_api::any_args_ts()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Loaded {
    pub path: String,
    /// it wasn't there: it has the starter's words now
    pub created: bool,
    pub permissions: Vec<String>,
}

/// What its `// may: runtime:create, git:status` lines ask for, after what it always has.
fn asks(text: &str) -> Vec<String> {
    let mut out: Vec<String> = MAY.map(str::to_owned).to_vec();
    let lines = text.lines().filter_map(|l| l.trim().strip_prefix("//")?.trim().strip_prefix("may:"));
    for p in lines.flat_map(|l| l.split([',', ' '])).map(str::trim).filter(|p| !p.is_empty()) {
        if !out.iter().any(|x| x == p) {
            out.push(p.to_owned());
        }
    }
    out
}

/// What it draws: the names it gives `wisp.draw`.
fn draws(text: &str) -> (Vec<&str>, Vec<&str>) {
    let (mut langs, mut steps) = (Vec::new(), Vec::new());
    let code = text.lines().filter(|l| !l.trim_start().starts_with("//"));
    for after in code.flat_map(|l| l.split("wisp.draw(").skip(1)) {
        let after = after.trim_start();
        let Some(q) = after.chars().next().filter(|q| matches!(q, '\'' | '"' | '`')) else { continue };
        let Some((name, _)) = after[1..].split_once(q) else { continue };
        let (to, name, ok) = match name.strip_prefix("step.") {
            Some(k) => (&mut steps, k, STEPS.contains(&k)),
            None => (&mut langs, name, lang_ok(name)),
        };
        if ok && !to.contains(&name) {
            to.push(name);
        }
    }
    (langs, steps)
}

fn manifest(text: &str) -> serde_json::Value {
    let (draws, steps) = draws(text);
    json!({
        "wispPlugin": 1, "id": ID, "name": FILE, "version": "1.0.0", "api": "^1",
        "description": "Your own init.js, from this wisp's home.",
        "permissions": asks(text),
        "contributes": { "ui": [{
            "id": "user.init.run", "attachTo": { "id": wisp_kernel::run_entry::RUN, "input": "pane" }, "component": "./init.js", "title": "Your init.js",
            "adds": true, "hears": HEARS, "shows": SHOWS, "draws": draws, "steps": steps,
        }] }
    })
}

async fn text(home: &Path) -> std::io::Result<(String, bool)> {
    let at = home.join(FILE);
    match tokio::fs::read_to_string(&at).await {
        Ok(t) => Ok((t, false)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            tokio::fs::write(&at, STARTER).await?;
            Ok((STARTER.to_owned(), true))
        }
        Err(e) => Err(e),
    }
}

async fn load(ctx: &Ctx, call: &Call) -> Result<Loaded> {
    let home = ctx.service::<wisp_kernel::services::Paths>()?;
    let path = home.join(FILE);
    let (text, created) = text(&home.join("")).await.map_err(|e| WireError::invalid(format!("{}: {e}", path.display())))?;
    let m = manifest(&text);
    wisp_kernel::Manifest::from_value(m.clone())?;
    let dir = home.join("plugins").join(crate::install::slug(ID));
    let put = async {
        tokio::fs::create_dir_all(&dir).await?;
        tokio::fs::write(dir.join(FILE), &text).await?;
        tokio::fs::write(dir.join(crate::install::MANIFEST), m.to_string()).await
    };
    put.await.map_err(|e| WireError::internal(format!("{}: {e}", dir.display())))?;
    let on = wisp_plugins_api::SetEnabledArgs { id: ID.to_owned(), enabled: true, mark: Some("folder".to_owned()) };
    ctx.run::<SetEnabled>(call, on).await?;
    Ok(Loaded { path: path.display().to_string(), created, permissions: asks(&text) })
}

pub(crate) fn register(s: &mut Setup) {
    s.command::<Init, _, _>(|ctx, call, _a| async move { load(&ctx, &call).await });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_manifest_is_what_the_file_says() {
        let t = "// may: runtime:create, git:status\n// wisp.draw('no', x)\nwisp.draw('explain', f); wisp.draw(\"step.run\", g);\nwisp.draw(name, h)";
        assert_eq!(asks(t)[4..], ["runtime:create", "git:status"]);
        assert_eq!(draws(t), (vec!["explain"], vec!["run"]));
        for t in [t, STARTER, ""] {
            assert!(wisp_kernel::Manifest::from_value(manifest(t)).is_ok());
        }
    }
}
