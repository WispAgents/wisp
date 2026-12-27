//! `plugins.ui` (ADR-0048): what an untrusted plugin shows in the app, for the shell's remote view host. Each of its
//! `contributes.ui` entries whose `component` is a `.js` file in its own folder comes back with that file's text: the
//! app runs it in a Worker inside a sandboxed frame, where it can only send kit descriptors and call wisp as itself.
//! Only plugins that are on, installed by you (`user.`); only where an untrusted UI may show (a Settings pane, a side
//! view, a block renderer, a toolbar button, a section on New task, a button in the prompt box); a module is 256 KB at
//! most and never read from outside its folder. An entry may have a page in plain HTML in the module's place (ADR-0234), drawn in a closed frame.
//!
//! `plugins.file` (ADR-0234) gives the app one file a look is drawn from: a picture or a shader its scenes name, from
//! what was kept, and nothing else of its folder.

use serde::{Deserialize, Serialize};
use wisp_kernel::scene::is_shader;
use wisp_kernel::{Ctx, Result};

/// The largest module the app runs.
pub const MAX_MODULE: u64 = 256 * 1024;
/// Where an untrusted UI may show (ADR-0048 §5): `attachTo.id` of its `contributes.ui` entry.
pub const PLACES: [&str; 8] =
    ["shell.settings", "shell.side", "shell.block", "shell.toolbar", "shell.beside", "shell.home", "shell.box", "shell.run"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)] // each a key of the manifest
pub struct RemoteUi {
    pub plugin: String,
    pub id: String,
    /// `shell.settings` …
    pub place: String,
    pub title: String,
    /// its code; empty when it's a page of its own
    pub module: String,
    /// a page in plain HTML, in place of a module
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    /// on New task: under its lists, not over them
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bottom: bool,
    /// how tall its page is, on New task and in a card
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// a button in the prompt box: one of the app's icons by name, or `{path}`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<serde_json::Value>,
    /// a press runs its code and opens no card
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
    /// it may read what you've typed, when you press it (`box:read`)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reads: bool,
    /// code that runs by itself (ADR-0283): what people can start in it, `{id, title, key, task, words}`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<serde_json::Value>,
    /// what of your tasks it's told, when it may read them
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hears: Vec<String>,
    /// where it puts a few words of its own (ADR-0286): `mark`, `under`, `foot`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shows: Vec<String>,
    /// the code blocks and the kinds of step it draws, when it may read what agents wrote
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub draws: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<String>,
    /// its code adds actions as it runs (ADR-0287)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adds: bool,
}

/// A module's path inside its plugin's folder (`./ui.js#default` → `ui.js`); and the `contributes.ui` entries an
/// untrusted UI may have. In wisp-plugins-core, so `wisp_plugin_check` reads a plugin exactly as this serves it.
pub use wisp_plugins_core::check::entries;
pub use wisp_plugins_core::module_path;

pub async fn list(ctx: &Ctx) -> Result<Vec<RemoteUi>> {
    let home = ctx.service::<wisp_kernel::services::Paths>()?;
    let on: Vec<String> = ctx.plugins()?.into_iter().filter(|p| p.state != "off" && !p.builtin).map(|p| p.id).collect();
    let all: Vec<_> = ctx.manifests().into_iter().filter(|m| m.id.starts_with("user.") && on.contains(&m.id)).collect();
    let root = home.join("plugins");
    let read = move || all.iter().flat_map(|m| ui(m, &modules(&crate::kept::home(&root, &m.id), m))).collect();
    tokio::task::spawn_blocking(read).await.map_err(|e| wisp_kernel::WireError::internal(e.to_string()))
}

/// A file really inside `dir` (a link that leads out of it isn't), and not too large.
fn inside(dir: &std::path::Path, path: &str, max: u64) -> std::io::Result<Vec<u8>> {
    let file = wisp_proc::canonical_blocking(dir.join(path))?;
    if file.starts_with(wisp_proc::canonical_blocking(dir)?) {
        crate::kept::bytes(&file, max)
    } else {
        Err(std::io::Error::other("it isn't in its folder"))
    }
}

fn scene_files(m: &wisp_kernel::Manifest) -> Vec<String> {
    m.contributes.get("look").map(wisp_kernel::scene::files).unwrap_or_default()
}

/// Every text the plugin in `dir` draws from (modules, pages, shaders), each with its path there, each read once. It blocks.
pub(crate) fn modules(dir: &std::path::Path, m: &wisp_kernel::Manifest) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let shaders = scene_files(m).into_iter().filter(|p| is_shader(p));
    for path in entries(&m.contributes).into_iter().map(|e| e.path).chain(shaders) {
        if !out.iter().any(|x| x.0 == path)
            && let Some(text) = inside(dir, &path, MAX_MODULE).ok().and_then(|b| String::from_utf8(b).ok())
        {
            out.push((path, text));
        }
    }
    out
}

/// A picture as its folder has it, or why the app won't draw it.
pub(crate) type Picture = std::result::Result<Vec<u8>, String>;

/// The most its pictures hold, together.
const PICTURES: usize = 16 * 1024 * 1024;

fn picture(dir: &std::path::Path, path: &str) -> Picture {
    let got = inside(dir, path, wisp_plugins_core::picture::MAX).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "isn't in its folder".to_owned(),
        std::io::ErrorKind::InvalidData => {
            format!("can't be drawn: {e} (a picture is {} MB at most)", wisp_plugins_core::picture::MAX >> 20)
        }
        _ => format!("can't be read: {e}"),
    })?;
    wisp_plugins_core::picture::read(&got).map(|_| got)
}

/// The pictures its scenes are drawn from. It blocks.
pub(crate) fn pictures(dir: &std::path::Path, m: &wisp_kernel::Manifest) -> Vec<(String, Picture)> {
    let mut left = PICTURES;
    let one = |path: String| {
        let got = picture(dir, &path).and_then(|b| match left.checked_sub(b.len()) {
            Some(rest) => {
                left = rest;
                Ok(b)
            }
            None => Err(format!("is one too many: its pictures hold {} MB together at most", PICTURES >> 20)),
        });
        (path, got)
    };
    scene_files(m).into_iter().filter(|p| !is_shader(p)).map(one).collect()
}

/// What a plugin draws with those: a module that isn't there, or is too large, is left out.
pub(crate) fn ui(m: &wisp_kernel::Manifest, modules: &[(String, String)]) -> Vec<RemoteUi> {
    let mut out: Vec<RemoteUi> = Vec::new();
    for e in entries(&m.contributes) {
        let Some((_, text)) = modules.iter().find(|x| x.0 == e.path) else { continue };
        let most = match e.place.as_str() {
            "shell.home" => wisp_plugins_core::check::HOME,
            "shell.box" => wisp_kernel::look_box::BUTTONS,
            _ => usize::MAX,
        };
        if out.iter().filter(|u| u.place == e.place).count() >= most {
            continue;
        }
        let title = if e.title.is_empty() { m.name.clone().unwrap_or_else(|| m.id.clone()) } else { e.title };
        let (module, html) = if e.html { (String::new(), Some(text.clone())) } else { (text.clone(), None) };
        let height = html.is_some().then(|| e.height.unwrap_or(wisp_plugins_core::page::TALL));
        let reads = e.place == "shell.box" && wisp_plugins_core::box_button::reads(m);
        let (icon, silent) = (e.icon, e.silent);
        let (plugin, id, place, bottom) = (m.id.clone(), e.id, e.place, e.bottom);
        let hears = if wisp_plugins_core::run_piece::may_hear(m) { e.hears } else { Vec::new() };
        let (draws, steps) = if wisp_plugins_core::run_piece::may_draw(m) { (e.draws, e.steps) } else { (Vec::new(), Vec::new()) };
        let (actions, shows, adds) = (e.actions, e.shows, e.adds);
        out.push(RemoteUi {
            plugin,
            id,
            place,
            title,
            module,
            html,
            bottom,
            height,
            icon,
            silent,
            reads,
            actions,
            hears,
            shows,
            draws,
            steps,
            adds,
        });
    }
    out
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileArgs {
    pub id: String,
    pub path: String,
    /// it's being tried: from its folder as it is now
    #[serde(default)]
    pub trying: bool,
}

/// A picture (`type` is what it is, `data` base64) or a shader (`type` is `wgsl`, `data` its text).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOut {
    #[serde(rename = "type")]
    pub ty: String,
    pub data: String,
}

/// `plugins.file` (ADR-0234): one file a plugin's look is drawn from.
#[derive(Debug)]
pub struct File;
impl wisp_kernel::Command for File {
    const ID: &'static str = "plugins.file";
    const PERMISSION: Option<&'static str> = Some(wisp_plugins_api::perm::READ);
    const READ_ONLY: bool = true;
    type Args = FileArgs;
    type Out = FileOut;
    fn args_ts() -> Option<String> {
        Some("{ \n/**\n * the plugin (`user.…`)\n */\nid: string, \n/**\n * a picture or a shader its look names\n */\npath: string, \n/**\n * it's being tried: read from its folder as it is now\n */\ntrying?: boolean, }".to_owned())
    }
}

pub async fn file(ctx: &Ctx, a: FileArgs) -> Result<FileOut> {
    use wisp_kernel::WireError;
    let root = ctx.service::<wisp_kernel::services::Paths>()?.join("plugins");
    if !wisp_plugins_core::offer::is_yours(&a.id) {
        return Err(WireError::invalid(format!("{} isn't a plugin of yours", a.id)));
    }
    let gone = || WireError::not_found(format!("{} isn't one of the files {} is drawn from", a.path, a.id));
    let (dir, manifest) = if a.trying {
        let dir = root.join(crate::install::slug(&a.id));
        let text = crate::kept::manifest(&dir).await.map_err(|_| gone())?;
        (dir, wisp_kernel::Manifest::parse(&text)?)
    } else {
        let on = ctx.plugins()?.iter().any(|p| p.id == a.id && p.state != "off");
        let m = ctx.manifests().into_iter().find(|m| on && m.id == a.id).ok_or_else(gone)?;
        (crate::kept::home(&root, &a.id), m)
    };
    if manifest.id != a.id || !scene_files(&manifest).contains(&a.path) {
        return Err(gone());
    }
    let shader = is_shader(&a.path);
    if shader && (a.trying || !crate::kept::trusted(&root, &a.id)) {
        return Err(WireError::forbidden(format!("{} is drawn once you trust the plugin in Settings, Plugins", a.path)));
    }
    let path = a.path.clone();
    let read = move || -> std::result::Result<FileOut, String> {
        if shader {
            let b = inside(&dir, &path, wisp_plugins_core::shader::MAX as u64).map_err(|e| format!("can't be read: {e}"))?;
            let text = String::from_utf8(b).map_err(|_| "isn't text".to_owned())?;
            return Ok(FileOut { ty: "wgsl".into(), data: wisp_plugins_core::shader::read(&text)? });
        }
        let b = picture(&dir, &path)?;
        let ty = wisp_plugins_core::picture::read(&b)?;
        Ok(FileOut { ty: ty.to_owned(), data: base64::Engine::encode(&base64::engine::general_purpose::STANDARD, b) })
    };
    let got = tokio::task::spawn_blocking(read).await.map_err(|e| WireError::internal(e.to_string()))?;
    got.map_err(|why| WireError::invalid(format!("{} {why}", a.path)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn an_untrusted_ui_is_a_module_in_its_own_folder_shown_only_where_it_may() {
        assert_eq!(module_path("./ui.js#default").as_deref(), Some("ui.js"));
        assert_eq!(module_path("./ui/pane.js#Pane").as_deref(), Some("ui/pane.js"));
        for bad in ["./../x.js#d", "/etc/x.js", "./ui.html#d", "./a\\b.js#d"] {
            assert_eq!(module_path(bad), None, "{bad}");
        }
        let c: std::collections::BTreeMap<String, Value> = [(
            "ui".to_owned(),
            json!([
                { "id": "user.theme.pane", "attachTo": { "id": "shell.settings", "input": "pane" }, "component": "./ui.js#default", "title": "Theme" },
                { "id": "user.theme.frame", "attachTo": { "id": "shell.frame", "input": "main" }, "component": "./ui.js#default" },
                { "id": "user.theme.out", "attachTo": { "id": "shell.settings", "input": "pane" }, "component": "./../../x.js#default" }
            ]),
        )]
        .into_iter()
        .collect();
        let e = entries(&c);
        assert_eq!(
            e,
            vec![wisp_plugins_core::check::Entry {
                id: "user.theme.pane".into(),
                place: "shell.settings".into(),
                title: "Theme".into(),
                path: "ui.js".into(),
                ..Default::default()
            }],
            "not the frame, nothing outside its folder"
        );
    }

    #[test]
    fn the_places_an_untrusted_ui_may_show_are_the_kits_and_its_largest_module_too() {
        let kit = wisp_plugins_core::kit::kit();
        let mut places = PLACES.to_vec();
        places.sort_unstable();
        assert_eq!(kit.places.keys().map(String::as_str).collect::<Vec<_>>(), places, "kit.json places = remote::PLACES");
        assert_eq!(kit.limits.module, MAX_MODULE);
    }
}
