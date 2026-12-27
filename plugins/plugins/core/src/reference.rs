//! `wisp_plugin_schema`: the complete reference for writing an untrusted plugin (ADR-0048), made from the real
//! types so it never drifts: the manifest keys the kernel's checker knows (`wisp_kernel::manifest`), the kit an
//! untrusted UI may describe (`data/kit.json`), the commands wisp has (the
//! catalogue, with the permission each needs) and worked examples that pass `check`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::Value;
use wisp_kernel::CommandInfo;
use wisp_kernel::manifest::{ACTIVATIONS, CONTRIBUTES, KEYS, SETTING_TYPES};

use crate::kit::kit;

pub const FIELDS_JSON: &str = include_str!("../data/manifest-fields.json");
pub const EXAMPLES_JSON: &str = include_str!("../data/plugin-examples.json");

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Fields {
    pub keys: BTreeMap<String, String>,
    pub contributes: BTreeMap<String, String>,
}

/// A worked example: what the user asked, the plugin that does it.
#[derive(Debug, Clone, Deserialize)]
pub struct Example {
    pub ask: String,
    pub manifest: Value,
    pub files: BTreeMap<String, String>,
}

static FIELDS: LazyLock<Fields> = LazyLock::new(|| serde_json::from_str(FIELDS_JSON).unwrap_or_default());
static EXAMPLES: LazyLock<Vec<Example>> = LazyLock::new(|| serde_json::from_str(EXAMPLES_JSON).unwrap_or_default());

pub fn fields() -> &'static Fields {
    &FIELDS
}

pub fn examples() -> &'static [Example] {
    &EXAMPLES
}

fn manifest_section() -> String {
    let f = fields();
    let line = |k: &str, doc: Option<&String>| format!("- `{k}`: {}", doc.map_or("", String::as_str));
    let keys = KEYS.iter().map(|k| line(k, f.keys.get(*k))).collect::<Vec<_>>().join("\n");
    let contrib = CONTRIBUTES.iter().map(|k| line(k, f.contributes.get(*k))).collect::<Vec<_>>().join("\n");
    format!(
        "## The manifest: `wisp-plugin.json` in the plugin's folder\n\nUnknown keys are refused (with the one you probably meant).\n\n{keys}\n\n### `contributes`\n\n{contrib}\n\nActivation kinds: {}. Setting types: {}.",
        ACTIVATIONS.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(", "),
        SETTING_TYPES.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(", "),
    )
}

fn kit_section() -> String {
    let k = kit();
    let parents = k.parents.iter().map(|p| format!("`{p}`")).collect::<Vec<_>>().join(", ");
    let comps = k
        .components
        .iter()
        .map(|(name, props)| {
            let p = props.iter().map(|(n, t)| format!("{n}: {}", t.words())).collect::<Vec<_>>().join("; ");
            let kids = if k.parents.contains(name) { " Children: k." } else { "" };
            let ev = k.events.get(name).map(|e| format!(" on: {e}.")).unwrap_or_default();
            format!("- `{name}` {{ {p} }}.{kids}{ev}")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let places = k
        .places
        .iter()
        .map(|(id, p)| format!("- `{id}`: {}{}", p.words, if p.drawn { "" } else { " (allowed; not drawn yet)" }))
        .collect::<Vec<_>>()
        .join("\n");
    let l = &k.limits;
    format!(
        "## The UI module\n\nA `contributes.ui` entry's `component` is a `.js` file in the plugin's folder. It runs in a Worker inside a sandboxed frame: no DOM, no network, no storage, no imports (one file, {} KB at most). Its `wisp` has only:\n\n- `wisp.render(tree)`: draw this descriptor tree (call it again to update; nodes update in place).\n- `wisp.call(command, args)` → Promise: run a wisp command as the plugin itself, checked against its own permissions (never the user's).\n- `wisp.on(event, fn)`: `fn(value)` runs when a node with `on: event` fires. A button on a task is also told which one: `wisp.on('task', t => …)` with `{{ id, title, project, branch, folder }}`, once, as it opens.\n- `wisp.open(to)`: take the user to one of their tasks (`{{ task: '<id>' }}`) or to a page on the web (`{{ url: 'https://…' }}`; they see the whole address and say yes first). Only within 5 seconds of a press in the plugin's own UI, once per press.\n- `wisp.keep(name, value)` and `wisp.kept(name)` → Promise: data of the plugin's own, anything JSON holds, on the user's wisp (100 KB under a name, 200 names; null takes one away). Needs `plugins:kept`. No other plugin reads it, and it goes when the plugin is taken out.\n\n### Code that runs by itself (`shell.run`)\n\nOne entry with `actions` (each a line in Search and, with `task: true`, in a task's menu; `key` is one letter or sign, `slash: 'standup'` makes it `/standup` in the prompt box) and `hears` (`task.started`, `task.asks`, `task.done`, `task.failed`; needs `runtime:list`). Pressed, an action runs `wisp.on('action.<id>', ({{ task, text }}) => …)`; `task` is the task it was started on, or null, and `text` the words typed after its `/command`. With `adds: true` in the entry, `wisp.action({{ id, title, key, slash, task, words }}, fn)` adds one as the code runs, `fn` being what it does (30 at most). What it hears runs `wisp.on('task.done', task => …)`. Its `wisp` also has:\n\n- `wisp.say(text)`: a short note over the page, under the plugin's name.\n- `wisp.ask({{ title, note, go, fields }})` → Promise of what was filled in by `id`, or null when it's closed. A field is `{{ id, name, kind, value, options }}`, `kind` one of line, area, pick (`options: [{{ value, label }}]`) and switch.\n- `wisp.write(text)`: words in the prompt box, at the cursor. They are never sent: the user does that.\n- `wisp.copy(text)`.\n- `wisp.go(where)`: {}.\n\nThose but `say` work only within 5 seconds of an action being started, or of an answer to `ask`.\n\nWith these in the entry it also shows and draws, at any time:\n\n- `shows: ['mark']`: `wisp.mark(taskId, {{ text, tone }})`, 16 letters at most, on that task's row; `null` takes it away.\n- `shows: ['under']`: `wisp.under(taskId, bits)`, a line under that task's last answer.\n- `shows: ['foot']`: `wisp.foot(bits)`, a line under the prompt box.\n  A bit is `{{ text, tone, action }}` (40 letters, six in a line); with `action`, one of the entry's own, a press starts it.\n- `draws: ['explain']`: `wisp.draw('explain', ({{ text, lang, task }}) => tree)` draws every finished code block in that language. `steps: ['run']` (read, edit, run, search, web, tool): `wisp.draw('step.run', ({{ text, out, task }}) => tree)` draws what an opened step did. Return a descriptor tree, or a Promise of one; null leaves it as the app draws it. A `Button` in it fires `wisp.on`; `wisp.redraw()` asks for everything again. Both need `runtime:turns`.\n\n### Descriptors\n\n`Node = string | {{ c: '<Component>', p?: {{ …props }}, k?: Node[], on?: '<event>' }}`. Text only: no HTML, no `class`, no `style`. Anything not listed here (an unknown component, a prop it doesn't take, a value of the wrong kind) is dropped. A string is drawn as text. Children (`k`) only on {parents}; the others take their text from props. `on` matches `{}`.\n\n{comps}\n\n### Parts, tokens and icons\n\nTokens: the values above are wisp's tokens (`gap` is the space scale, `tone` the colour roles, `size` the type scale); the kit maps them, so the plugin looks like wisp in light and dark. Parts: every component is drawn by the kit with its own `data-part`; an untrusted plugin can't restyle them (`partStyles` never apply to it). Icons: none (a `Button` has a `label`).\n\n### Where it may show (`attachTo.id`)\n\n{places}\n\nLimits: {} characters per text, {} nodes, {} levels, {} items per Select.",
        l.module / 1024,
        crate::run_piece::GOES.map(|g| format!("`{g}`")).join(", "),
        l.event,
        l.text,
        l.nodes,
        l.depth,
        l.items,
    )
}

fn commands_section(commands: &[CommandInfo]) -> String {
    let mut by: BTreeMap<&str, Vec<&CommandInfo>> = BTreeMap::new();
    for c in commands.iter().filter(|c| !c.id.contains(".agent.")) {
        by.entry(c.plugin.as_str()).or_default().push(c);
    }
    let body = by
        .iter()
        .map(|(plugin, cs)| {
            let lines = cs
                .iter()
                .map(|c| {
                    let title = c.title.as_deref().map(|t| format!(" {t}")).unwrap_or_default();
                    format!("- `{}`{title} (`{}`{})", c.id, c.permission, if c.read_only { ", reads" } else { "" })
                })
                .collect::<Vec<_>>()
                .join("\n");
            format!("{plugin}:\n{lines}")
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    format!(
        "## Commands it may call\n\n`wisp.call(id, args)` needs the permission in brackets in the manifest's `permissions` (a pattern like `plugins:*` covers several). Prefer the ones that only read. wisp_plugin_data samples a read-only one's real answer.\n\n{body}"
    )
}

fn look_section() -> String {
    use wisp_kernel::look::{COLOURS, PLACES, ROUNDEST, ROWS, base};
    let own = |side: &str| {
        let b = base(side);
        COLOURS.iter().filter_map(|k| Some(format!("{k} {}", b.get(*k)?))).collect::<Vec<_>>().join(", ")
    };
    format!(
        "## Look\n\n`contributes.look` changes how the app looks while the plugin is on. Values only, and every key is optional: say only what changes.\n\n- `light`, `dark`: colours as `#rrggbb`. Give both sides unless the user asked for one. `background` is the page, `sidebar` the list on the left, `raised` cards and the prompt box, `hover` what's under the mouse, `accent` the main button and `onAccent` the words on it, `quiet` second-hand words, `working`, `good`, `bad`, `waiting` a task's state.\n  - wisp's own, light: {}\n  - wisp's own, dark: {}\n  - Words must be readable (4.5:1) on every surface, wisp's own colours included when you set only some: the check says which pair fails.\n- `font`: `system`, `serif`, `mono`, or the name of a font on the user's computer.\n- `rows`: {}.\n- `corners`: 0 to {ROUNDEST} (wisp's own is 8).\n- `box`: the prompt box, below.\n- `hide`: places to leave out of the sidebar ({}). They stay in Search.\n- `order`: the same places, in the order to show them.",
        own("light"),
        own("dark"),
        ROWS.map(|r| format!("`{r}`")).join(", "),
        PLACES.join(", ")
    )
}

/// `contributes.look.box` and a button in the box (ADR-0237).
fn box_section() -> String {
    use wisp_kernel::look_box::{BUTTONS, HINT, LETTERS, LINES, PADDING, PADDINGS, ROUNDEST, SHADOWS, THICKEST, WIDTHS, icons};
    let one = |l: &[&str]| l.iter().map(|x| format!("`{x}`")).collect::<Vec<_>>().join(", ");
    format!(
        "### The prompt box\n\n`look.box` changes every prompt box: New task's, a task's, a member's and the one of a task beside another. Values only, each optional:\n\n- `corners`: 0 to {ROUNDEST} (wisp's own is 16), apart from the look's `corners`.\n- `border`: `{{ \"width\": 0 to {THICKEST}, \"light\": <colour>, \"dark\": <colour> }}`, each colour `#rrggbb` or one of the app's by name (`line`, `accent`, …).\n- `shadow`: {}.\n- `padding`: {}, or {} to {} points (wisp's own is 8).\n- `width`: {} (as wide as answers are; `narrow` is less, `full` is the page's). On a phone it's always the phone's width.\n- `lines`: {} to {}, how tall it is while it's empty. It still grows with what's typed.\n- `letters`: `{{ \"size\": {} to {}, \"font\": <as font above> }}` for what is typed, and nothing else (wisp's own is 15).\n- `hints`: what the empty box says, one line of {HINT} letters at most each: `new` on New task, `follow` on a finished task, `working` while the agent works (it reads a message now), `queue` while it works (a message waits its turn). They say what the box is for, in the user's words or language. When an agent asks something the box keeps wisp's own words.\n\nIts colours are the look's `raised`, `text` and `quiet`; `scenes.box` draws behind it. Example: `\"box\": {{ \"corners\": 0, \"shadow\": \"none\", \"padding\": \"tight\", \"lines\": 1 }}`.\n\n### A button in the prompt box\n\n`\"attachTo\": {{ \"id\": \"shell.box\", \"input\": \"pane\" }}` with an `icon` and a `title`: it stands after the mode, and in the + menu when there's little room. {BUTTONS} per plugin at most, and the app shows 4 in all. `icon` is one of the app's by name ({}) or `{{ \"path\": \"M4 12h16\" }}`, lines on a square of 24. A press opens a card over the box, drawn from the entry's `component` or `html` as anywhere else; with `\"card\": false` it runs the component's code and draws nothing. Its code starts at the press and gets `wisp.on('task', fn)`: `{{ id, title, project, branch, folder }}`, or null when the box starts a new task. Its `wisp` has two more, and only there:\n\n- `wisp.box.insert(text)` → Promise: puts words where the cursor is ({} characters at most). The user sees them, and Undo takes them out. No permission.\n- `wisp.box.read()` → Promise of `{{ text, files }}`: what's typed, and the names of the files with it, never what's in them. Needs the permission `{}`, and the card tells the user so: ask only when the button is about what they wrote.\n\nBoth work only within {} seconds of a press on the button or in its card, once per press (a page in html: once more for each press in it), and are refused otherwise. Nothing sends the message, picks an agent or a mode, or hears what's typed as it's typed: there is no such call, so don't promise it.",
        one(&SHADOWS),
        one(&PADDINGS),
        PADDING.0,
        PADDING.1,
        one(&WIDTHS),
        LINES.0,
        LINES.1,
        LETTERS.0,
        LETTERS.1,
        icons().iter().map(|i| format!("`{i}`")).collect::<Vec<_>>().join(", "),
        crate::box_button::LONGEST,
        crate::box_button::READ,
        crate::box_button::SOON,
    )
}

/// `contributes.look.scenes` and `title` (ADR-0234).
fn scenes_section() -> String {
    use wisp_kernel::look::TITLE;
    use wisp_kernel::scene::{MOTIONS, PERIOD, PICTURES, SHAPES, STOPS, SURFACES, TILE};
    let one = |l: &[&str]| l.iter().map(|x| format!("`{x}`")).collect::<Vec<_>>().join(", ");
    let picture = crate::picture::SIDE;
    format!(
        "### Scenes: gradients, pictures and motion\n\n`look.scenes` draws something under the words of a part of the app: {}. `home` is New task, `page` every page (New task's own goes there in its place), `box` the prompt box, `send` its button. Each is one scene, or `{{ \"light\": <scene>, \"dark\": <scene> }}`: give both sides their own colours unless one works for both. A scene is one of:\n\n- `{{ \"gradient\": <shape>, \"stops\": [[\"#rrggbb\", 0], …, [\"#rrggbb\", 1]] }}`: {} to {} colours, each at a place from 0 to 1. Shapes: {}. `angle` in degrees (linear and conic; 180 goes down). `center`: [x, y] from 0 to 1 (radial and conic).\n- `{{ \"image\": \"art/sky.png\" }}`: a still picture in the plugin's folder ({}; 4 MB and {picture} pixels a side at most; no SVG or GIF). `fit`: `fill` (it covers) or `tile`, with `size` how wide one tile is ({} to {} points).\n- `{{ \"shader\": \"sky.wgsl\" }}`: code of yours on the graphics card, below. It may have an `image` too.\n\nGradients and pictures also take `motion` ({}) and `period`, seconds for one round ({} to {}; leave it out for a calm one). `drift` wanders, `breathe` comes and goes, `turn` goes round. Motion stops by itself when the window isn't in front or the user asked their computer for less motion.\n\n`strength`, 0 to 1, is how much of it is seen over the colour underneath. Words on it always stay readable. Of a gradient the check refuses more than holds, and says how much does: leave `strength` out for the most. To see more of one, use colours near the background's lightness (pale ones when it's light, deep ones when it's dark), or change `light` and `dark` too. A picture and a shader take any strength: the app dims each point of them that would hide words. Without a `strength` a picture is faint and a shader is whole.\n\n`look.title` is the line at the top of New task instead of “What should get done?”: {TITLE} characters at most. New task's own lists can't be hidden; add to the page with `shell.home`.\n\n#### A shader\n\nOne `.wgsl` file, {} KB at most, with this function and any others it calls:\n\n```wgsl\nfn scene(s: Scene) -> vec3<f32> {{ return mix(ground(), accent(), s.uv.y); }}\n```\n\n`s.uv` is the place from 0 to 1 (y goes down), `s.size` the size in points, `s.time` the seconds it has been seen. The answer is a colour as in `#rrggbb`, each part 0 to 1. wisp gives it `ground()`, `ink()` and `accent()` (the app's colours now), `dark()` (1.0 or 0.0) and `picture(uv)` (its `image`, as vec4). No attributes, bindings, `while` or `loop`; a `for` must be `for (var i = 0; i < 8; i++)` with plain numbers. Keep it light: it's drawn many times a second. It needs the user's trust (Settings, Plugins), so it's not seen while they try the plugin: prefer a gradient when one does.",
        one(&SURFACES),
        STOPS.0,
        STOPS.1,
        one(&SHAPES),
        PICTURES.join(", "),
        TILE.0,
        TILE.1,
        one(&MOTIONS),
        PERIOD.0,
        PERIOD.1,
        crate::shader::MAX / 1024,
    )
}

/// A page in plain HTML, and New task's sections.
fn html_section() -> String {
    format!(
        "### A page in plain HTML\n\nAn entry of {} may have `\"html\": \"page.html\"` instead of a `component`: one file, {} KB at most, with its own styles, scripts, canvas and animated pictures (as `data:` addresses). It's drawn in a closed frame: no network, nothing loaded, no storage, no link followed, no frame or shadow root inside. Its `wisp` has `call`, `on` and `open` as above, and no `render`. These are always the app's colours now, and `wisp.on('theme', fn)` says when they change: `var(--bg)`, `var(--surface)`, `var(--hover)`, `var(--line)`, `var(--ink)`, `var(--muted)`, `var(--accent)`, `var(--on-accent)`, `var(--good)`, `var(--bad)`, `var(--sans)`, `var(--mono)`. Leave the page's background clear so what's behind shows. Android phones don't draw it (they say where it can be seen), so use a component when the kit can do it.\n\n### A section on New task\n\n`\"attachTo\": {{ \"id\": \"shell.home\", \"input\": \"pane\" }}`, with `\"at\": \"top\"` (over the page's lists) or `\"bottom\"`. {} at most. Its code runs only while New task is open. An html one is {} points tall unless `height` ({} to {}) says; a component is as tall as what it draws.",
        crate::check::HTML_PLACES.map(|p| format!("`{p}`")).join(", "),
        crate::page::MAX / 1024,
        crate::check::HOME,
        crate::page::TALL,
        wisp_kernel::manifest::TALL.0,
        wisp_kernel::manifest::TALL.1,
    )
}

/// The older interface's themes, and how little of them the app reads.
fn older_section() -> String {
    let names =
        crate::part_styles::read().iter().map(|(part, all)| format!("- `{part}`: {}", all.join(", "))).collect::<Vec<_>>().join("\n");
    format!(
        "### `partStyles` belongs to the older web interface\n\nThe app the user has open doesn't draw it. It reads only these names of it, only as one flat colour each, and only once the plugin is trusted; everything else in it (gradients, animations, sizes, any other part) is ignored. Use `look` instead: it can do more, needs no trust and is what the check can vouch for.\n\n{names}"
    )
}

fn examples_section() -> String {
    let body = examples()
        .iter()
        .map(|e| {
            let m = serde_json::to_string_pretty(&e.manifest).unwrap_or_default();
            let files = e
                .files
                .iter()
                .map(|(p, t)| format!("`{p}`:\n\n```{}\n{}\n```", p.rsplit('.').next().unwrap_or("js"), t.trim_end()))
                .collect::<Vec<_>>()
                .join("\n\n");
            format!("### “{}”\n\n`wisp-plugin.json`:\n\n```json\n{m}\n```\n\n{files}", e.ask)
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    format!("## Worked examples\n\nEach passes wisp_plugin_check.\n\n{body}")
}

/// The reference. `commands`: the commands wisp has (the catalogue).
pub fn reference(commands: &[CommandInfo]) -> String {
    format!(
        "# Writing a wisp plugin (the untrusted tier)\n\nA plugin is a folder with a `wisp-plugin.json` and what it draws from: a `.js` module, an `.html` page, pictures, a shader. Everything the app takes is on this page: what isn't here does nothing. Whatever the user installs is untrusted until they trust it: its UI is described with kit components or drawn in a closed frame, and every call it makes is checked against its own permissions. Write it in a folder, check it with wisp_plugin_check (pass the manifest and each file's text), then hand it to the user, who tries it and switches it on (a `change` block in a task that changes wisp; else Settings → Plugins, or `wisp plugins install <folder>`).\n\n{}\n\n{}\n\n{}\n\n{}\n\n{}\n\n{}\n\n{}\n\n{}\n\n{}",
        manifest_section(),
        look_section(),
        scenes_section(),
        older_section(),
        kit_section(),
        html_section(),
        box_section(),
        commands_section(commands),
        examples_section()
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn cmd(id: &str, permission: &str, read_only: bool) -> CommandInfo {
        CommandInfo {
            id: id.into(),
            plugin: id.split('.').next().unwrap_or_default().into(),
            title: Some(format!("{id} title")),
            read_only,
            permission: permission.into(),
            args: None,
            ui_only: None,
        }
    }

    fn catalogue() -> Vec<CommandInfo> {
        vec![
            cmd("plugins.list", "plugins:read", true),
            cmd("runtime.list", "runtime:list", true),
            cmd("plugins.setEnabled", "plugins:write", false),
            cmd("plugins.agent.list", "plugins:agent.list", true),
        ]
    }

    #[test]
    fn the_reference_explains_every_manifest_key_the_kernel_knows_and_no_other() {
        let f = fields();
        let known: Vec<&str> = KEYS.to_vec();
        let explained: Vec<&str> = f.keys.keys().map(String::as_str).collect();
        let mut sorted = known.clone();
        sorted.sort_unstable();
        assert_eq!(explained, sorted, "manifest-fields.json keys = wisp_kernel::manifest::KEYS");
        let mut c: Vec<&str> = CONTRIBUTES.to_vec();
        c.sort_unstable();
        assert_eq!(f.contributes.keys().map(String::as_str).collect::<Vec<_>>(), c, "contributes = CONTRIBUTES");
        assert!(f.keys.values().chain(f.contributes.values()).all(|d| !d.trim().is_empty()));
        let r = reference(&catalogue());
        for k in KEYS.iter().chain(CONTRIBUTES) {
            assert!(r.contains(&format!("- `{k}`: ")), "{k} in the reference");
        }
    }

    #[test]
    fn the_reference_lists_every_kit_component_its_props_and_where_it_may_show() {
        let k = kit();
        assert_eq!(k.components.len(), 12, "kit.json reads");
        let r = reference(&catalogue());
        for (name, props) in &k.components {
            let line = r.lines().find(|l| l.starts_with(&format!("- `{name}` {{"))).unwrap_or_else(|| panic!("{name}"));
            for p in props.keys() {
                assert!(line.contains(&format!("{p}: ")), "{name}.{p}: {line}");
            }
        }
        assert!(r.contains("- `Button` { disabled: bool; label: string; size: 'xs' | 'sm' | 'md' | 'lg'; variant: 'primary' | 'secondary' | 'ghost' | 'danger' }. on: a click (no value)."), "{r}");
        for place in k.places.keys() {
            assert!(r.contains(&format!("- `{place}`: ")), "{place}");
        }
        for a in &k.api {
            assert!(r.contains(&format!("`wisp.{a}(")), "wisp.{a}");
        }
    }

    #[test]
    fn the_reference_lists_the_commands_with_the_permission_each_needs_but_not_agent_ones() {
        let r = reference(&catalogue());
        assert!(r.contains("- `plugins.list` plugins.list title (`plugins:read`, reads)"), "{r}");
        assert!(r.contains("- `plugins.setEnabled` plugins.setEnabled title (`plugins:write`)"), "{r}");
        assert!(!r.contains("plugins.agent.list"), "an agent's own commands aren't a plugin's");
    }

    #[test]
    fn the_reference_says_every_scene_motion_and_place_and_that_part_styles_is_the_older_interfaces() {
        let r = reference(&catalogue());
        let k = wisp_kernel::scene::SURFACES.iter().chain(&wisp_kernel::scene::MOTIONS).chain(&wisp_kernel::scene::SHAPES);
        for name in k.copied().chain(crate::shader::GIVEN.into_iter().filter(|g| *g != "Scene")) {
            assert!(r.contains(&format!("`{name}")), "{name}");
        }
        assert!(r.contains("`partStyles` belongs to the older web interface"));
        for names in crate::part_styles::read().values() {
            assert!(r.contains(&names.join(", ")));
        }
        assert!(r.contains("```wgsl") && r.contains("```html"));
    }

    #[test]
    fn the_reference_says_everything_the_prompt_box_takes() {
        use wisp_kernel::look_box::{HINTS, KEYS, icons};
        let r = reference(&catalogue());
        let its = r.split("### The prompt box").nth(1).unwrap().split("\n## ").next().unwrap();
        for k in KEYS.iter().chain(&HINTS).copied().chain(icons().iter().map(String::as_str)) {
            assert!(its.contains(&format!("`{k}`")), "{k}");
        }
        for a in crate::box_button::API {
            assert!(its.contains(&format!("`wisp.box.{a}(")), "{a}");
        }
        assert!(its.contains(&format!("`{}`", crate::box_button::READ)));
    }

    #[test]
    fn every_worked_example_passes_the_check() {
        assert!(examples().len() >= 6, "data/plugin-examples.json reads");
        let r = reference(&catalogue());
        for e in examples() {
            let rep = crate::check::check(&e.manifest, &e.files, None, &catalogue());
            assert!(rep.ok, "“{}”: {}", e.ask, rep.text());
            assert!(r.contains(&format!("### “{}”", e.ask)), "{} in the reference", e.ask);
        }
    }
}
