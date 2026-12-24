//! ADR-0230: asking wisp to change itself. The task a person starts with "change wisp" (`ext["wisp.plugins"].kind =
//! "cast"`) is told how to write a plugin (`Ask`), and hands it back with a `change` block (`ChangeBlock`) that names it.
//! What the card then says is never the agent's word for it: `plugins.offer` reads the plugin's own folder and says what
//! it would do. Trying one gives it nothing: its look is worn by one window, and its pages read through `plugins.try`,
//! which runs only commands that read, that its manifest asks for, and that `wisp_plugin_data` samples too. Keeping it is
//! the switch every plugin has (`plugins.setEnabled`).

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use wisp_kernel::{Call, Ctx, Failure, InterceptOpts, Manifest, Result, Setup, Verdict, WireError, perm};
use wisp_plugins_core::offer;
use wisp_runtime_api::hooks::BeforeCreate;
use wisp_runtime_api::model::Session;
use wisp_runtime_api::points::{BLOCK, BlockType, PROMPT, PromptPart};

use crate::{agent, install, kept, remote};

/// What the agent of such a task is told. The person's own words are the whole prompt.
const ASK: &str = "# You are changing wisp itself

The user asked for a change to wisp, the app they are reading this in: how it looks, or what it shows and does. Make it as a wisp plugin of theirs. Never change wisp's own code or the files of the project you are in.

1. Call wisp_plugins to see which plugins they have (this may be a change to one of them) and wisp_plugin_schema for everything a plugin can do: `look` for colours, gradients, moving backgrounds, pictures, letters, row height, corners, the prompt box (its shape, spacing, letters and the words in it when it is empty) and the sidebar; `ui` for a section on New task, a page, a button on a task, a button in the prompt box (it can put words in the box, or read what is typed when it is pressed) or a settings pane, in wisp's own pieces or as a page in plain HTML; `blocks` for something agents can show in their answers. Use the least that does what was asked: a change of looks is only a `look`, with no code.
2. Write it in the folder wisp_plugin_schema names: `<plugins folder>/<short-name>/wisp-plugin.json` with the id `user.<short-name>`, and the files it draws from beside it, if it has any (a `.js` module, an `.html` page, pictures). A name of one or two plain words. Ask for no permission it doesn't need. For real data, call wisp_plugin_data and use the fields it shows.
3. Check it with wisp_plugin_check and fix every problem it lists. Read its notes too: one that says the app ignores something means the user won't see it, so use what the note names instead.
4. Don't switch it on or install it: the user tries it and keeps it on the card. End your answer with one or two plain sentences on what changed, then this block, with nothing after it:

```wisp
{\"blocks\":[{\"type\":\"change\",\"plugin\":\"user.<short-name>\"}]}
```

Those tools are all a plugin gets: what they don't list, it can't do. wisp_plugin_schema is made from the app the user has open, so use only what it lists. Never read wisp's own source, or its older web interface, to guess at more: names found there do nothing in this app. Don't look for more in the plugins folder's parent, which holds the user's keys and history, and don't call wisp's server yourself.

If they ask for something to be different, edit the same plugin, raise its version and show the block again. No plugin sends a message, picks the agent or mode, or hears keys: say so if they ask for it. If a plugin can't do what they asked, say so plainly and say what comes closest; don't pretend.";

/// `/wisp <words>` as a whole prompt asks for a change wherever it's typed: a terminal, a chat, an
/// automation. What follows it, or None when it isn't one. (`/plugin` is left alone: agents have one of their own.)
fn asked(prompt: &str) -> Option<&str> {
    let (head, words) = prompt.trim().split_once(char::is_whitespace)?;
    head.eq_ignore_ascii_case("/wisp").then(|| words.trim())
}

fn read_slash(s: &mut Setup) {
    let opts = InterceptOpts { priority: 10, failure: Failure::Open, timeout_ms: 200 };
    s.intercept::<BeforeCreate, _, _>(opts, |_ctx, _call, mut a| async move {
        // a subagent's prompt is its agent's words, as typed
        let Some(words) = asked(&a.prompt).filter(|_| a.parent_id.is_none()).map(str::to_owned) else { return Verdict::Continue };
        a.prompt = words;
        a.ext.insert(wisp_plugins_api::PLUGIN_ID.to_owned(), json!({ "kind": "cast" }));
        Verdict::Modify { ctx: a }
    });
}

#[derive(Debug)]
struct Ask {
    ctx: Ctx,
}

impl PromptPart for Ask {
    fn id(&self) -> &'static str {
        wisp_plugins_api::PLUGIN_ID
    }
    fn part(&self, s: &Session) -> String {
        if s.ext.get(wisp_plugins_api::PLUGIN_ID).is_none_or(|x| x.get("kind").and_then(Value::as_str) != Some("cast")) {
            return String::new();
        }
        let folder = self.ctx.service::<wisp_kernel::services::Paths>().map(|p| p.join("plugins").display().to_string());
        folder.map_or_else(|_| ASK.to_owned(), |f| format!("{ASK}\n\nThe plugins folder: {f}"))
    }
}

/// `{"type":"change","plugin":"user.x"}`: the card of a change an agent made. It says nothing but which plugin.
#[derive(Debug)]
struct ChangeBlock;

impl BlockType for ChangeBlock {
    fn type_name(&self) -> &'static str {
        "change"
    }
    fn check(&self, block: &mut Map<String, Value>) -> std::result::Result<(), String> {
        let id = block.get("plugin").and_then(Value::as_str).unwrap_or_default().trim().to_owned();
        if !offer::is_yours(&id) {
            return Err(format!("plugin: {id:?} isn't a plugin of the user's (user.<name>)"));
        }
        *block = Map::from_iter([("plugin".to_owned(), json!(id))]);
        Ok(())
    }
}

/// A block type a plugin of yours adds (`contributes.blocks`), while it's on: the agent's fields put in its `view`.
#[derive(Debug)]
struct Template {
    ty: String,
    doc: Option<String>,
    view: Value,
    from: String,
}

impl BlockType for Template {
    fn type_name(&self) -> &str {
        &self.ty
    }
    fn check(&self, block: &mut Map<String, Value>) -> std::result::Result<(), String> {
        block.remove("view");
        let view = offer::fill(&self.view, block);
        block.insert("view".to_owned(), view);
        block.insert("from".to_owned(), json!(self.from));
        Ok(())
    }
    fn doc(&self) -> Option<&str> {
        self.doc.as_deref()
    }
    fn from(&self) -> Option<&str> {
        Some(&self.from)
    }
}

/// The block types this plugin adds, for as long as it's on. Never one of wisp's own names.
pub(crate) fn blocks(m: &Manifest, s: &mut Setup) {
    for b in m.contributes.get("blocks").and_then(Value::as_array).into_iter().flatten() {
        let (Some(ty), Some(view)) = (b.get("type").and_then(Value::as_str), b.get("view").filter(|v| v.is_object())) else { continue };
        if offer::TAKEN.contains(&ty) {
            continue;
        }
        let t = Template {
            ty: ty.to_owned(),
            doc: b.get("doc").and_then(Value::as_str).map(str::to_owned),
            view: view.clone(),
            from: m.name.clone().unwrap_or_else(|| m.id.clone()),
        };
        let t: Arc<dyn BlockType> = Arc::new(t);
        s.contribute(&BLOCK, t);
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferArgs {
    pub id: String,
}

/// What a plugin of yours would do, read from its folder as it is now.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offered {
    pub id: String,
    pub name: String,
    pub version: String,
    /// what it is, as one word: *Keep it* sends it back, so what's kept is what was shown
    pub mark: String,
    /// in wisp's own words, each with what kind of thing it is
    pub does: Vec<offer::Does>,
    /// it's on, as it is in its folder
    pub on: bool,
    /// it's on, and its folder has a newer one
    pub newer: bool,
    /// what stops it being kept
    pub problems: Vec<String>,
    pub look: Option<Value>,
    /// what it draws, to try before it's kept
    pub ui: Vec<remote::RemoteUi>,
}

/// `plugins.offer`: what the card of a change says.
#[derive(Debug)]
pub struct Offer;
impl wisp_kernel::Command for Offer {
    const ID: &'static str = "plugins.offer";
    const PERMISSION: Option<&'static str> = Some(wisp_plugins_api::perm::READ);
    const READ_ONLY: bool = true;
    type Args = OfferArgs;
    type Out = Offered;
    fn args_ts() -> Option<String> {
        Some("{ \n/**\n * the plugin (`user.…`)\n */\nid: string, }".to_owned())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TryArgs {
    pub id: String,
    pub cmd: String,
    #[serde(default)]
    pub args: Value,
}

/// `plugins.try`: a read a plugin's page asks for while it's being tried, before it's kept.
#[derive(Debug)]
pub struct Try;
impl wisp_kernel::Command for Try {
    const ID: &'static str = "plugins.try";
    const PERMISSION: Option<&'static str> = Some(wisp_plugins_api::perm::WRITE);
    type Args = TryArgs;
    type Out = Value;
    fn args_ts() -> Option<String> {
        Some("{ \n/**\n * the plugin being tried (`user.…`)\n */\nid: string, \n/**\n * a command that only reads\n */\ncmd: string, args?: Record<string, unknown>, }".to_owned())
    }
}

/// A plugin of yours as its folder has it now.
async fn folder(ctx: &Ctx, id: &str) -> Result<Manifest> {
    if !offer::is_yours(id) {
        return Err(WireError::invalid(format!("{id} isn't a plugin of yours")));
    }
    let dir = ctx.service::<wisp_kernel::services::Paths>()?.join("plugins").join(install::slug(id));
    let gone = || WireError::not_found(format!("{id} isn't on this computer any more"));
    let text = kept::manifest(&dir).await.map_err(|_| gone())?;
    let m = Manifest::parse(&text)?;
    if m.id == id { Ok(m) } else { Err(gone()) }
}

pub async fn offer(ctx: &Ctx, id: &str) -> Result<Offered> {
    if !offer::is_yours(id) {
        return Err(WireError::invalid(format!("{id} isn't a plugin of yours")));
    }
    let gone = || WireError::not_found(format!("{id} isn't on this computer any more"));
    let root = ctx.service::<wisp_kernel::services::Paths>()?.join("plugins");
    let folder = root.join(install::slug(id));
    if !folder.join(install::MANIFEST).is_file() {
        return Err(gone());
    }
    // its words, its code and its mark are of one reading, though its agent may be writing
    let shot = kept::Shot::read(&folder).await?;
    let m = &shot.manifest;
    if m.id != id {
        return Err(gone());
    }
    let mut report = wisp_plugins_core::check::check(
        &serde_json::to_value(m).unwrap_or_default(),
        &shot.files(),
        Some(&shot.pictures()),
        &agent::all(ctx),
    );
    // said to someone who looks at a card, not to the agent that writes it
    for p in &mut report.problems {
        if let Some((at, _)) = p.split_once(" isn't given: pass its text") {
            *p = format!("A file it needs isn't in its folder: {}", at.rsplit(' ').next().unwrap_or(at));
        }
    }
    // one file two places draw from is missing once
    report.problems.dedup();
    let on = ctx.plugins()?.iter().any(|p| p.id == m.id && p.state != "off");
    let runs = kept::kept_mark(&root, id).await;
    let other = runs.as_ref().is_some_and(|r| *r != shot.mark);
    let newer = on && (other || ctx.manifests().iter().any(|h| h.id == m.id && !install::same(h, m)));
    let mut does = shot.does(&agent::all(ctx));
    if other && kept::trusted(&root, id) {
        does.push(offer::Does {
            kind: "trust".into(),
            text: "You trusted the one before. This one isn't, until you say so in Settings".into(),
        });
    }
    Ok(Offered {
        id: m.id.clone(),
        name: m.name.clone().unwrap_or_else(|| m.id.clone()),
        version: m.version.clone(),
        // while its program runs it may write in there: its code is what counts then
        mark: if on { shot.mark.clone() } else { shot.whole.clone() },
        does,
        on: on && !newer,
        newer,
        problems: report.problems,
        look: m.contributes.get("look").cloned(),
        ui: shot.ui(),
    })
}

async fn reads(ctx: &Ctx, call: &Call, a: TryArgs) -> Result<Value> {
    let m = folder(ctx, &a.id).await?;
    let no = |why: String| Err(WireError::forbidden(why));
    let Some(cmd) = agent::all(ctx).into_iter().find(|c| c.id == a.cmd) else {
        return Err(WireError::not_found(format!("{} isn't a command wisp has", a.cmd)));
    };
    if !m.permissions.iter().any(|g| perm::covers(g, &cmd.permission)) {
        return no(format!("{} may not {}", m.id, cmd.permission));
    }
    if !agent::samples(ctx, &cmd) {
        return no(format!("{} waits until you keep it: while you try it, it can only read", a.cmd));
    }
    ctx.run_json(call, &cmd.id, if a.args.is_null() { json!({}) } else { a.args }).await
}

pub(crate) fn register(s: &mut Setup) {
    let ask: Arc<dyn PromptPart> = Arc::new(Ask { ctx: s.ctx() });
    s.contribute(&PROMPT, ask);
    let block: Arc<dyn BlockType> = Arc::new(ChangeBlock);
    s.contribute(&BLOCK, block);
    read_slash(s);
    s.command::<Offer, _, _>(|ctx, _call, a| async move { offer(&ctx, &a.id).await });
    s.command::<Try, _, _>(|ctx, call, a| async move { reads(&ctx, &call, a).await });
}

#[cfg(test)]
mod tests {
    use super::asked;

    #[test]
    fn a_prompt_that_starts_with_wisp_asks_for_a_change() {
        assert_eq!(asked(" /WISP  deep blue\nplease "), Some("deep blue\nplease"));
        for no in ["/wisp", "/wisp ", "/wispy blue", "fix /wisp blue", "/plugin install x", ""] {
            assert_eq!(asked(no), None, "{no:?}");
        }
    }
}
