# ADR-0234: a plugin can draw anything: scenes, sections of New task, pages in plain HTML

- Status: accepted (owner, 2026-12-24: "make sure plugins can do anything as flexible as possible")
- Date: 2026-12-24
- Source: [ADR-0230](0230-ask-wisp-to-change-itself.md) (looks, places, trying first), [ADR-0048](0048-untrusted-plugin-tier.md)
  (what an untrusted plugin may do), [ADR-0226](0226-a-native-app-in-rune.md), [ADR-0229](0229-the-app-is-drawn-by-rune-everywhere.md)

## Context

Someone asked for a moving gradient on New task. The agent read the older web interface's code, wrote it as `partStyles`, and
nothing came of it: the app reads eighteen flat colours of those and dropped the rest without a word. A look could change
colours, letters and corners, not what's under them; New task had no place for a plugin; and what a plugin drew was twelve
kit components.

## Decision

1. **Scenes.** `contributes.look.scenes` says what's drawn under the words of `home` (New task), `page` (every page),
   `sidebar`, `box` (the prompt box) and `send` (its button), each the same or its own for `light` and `dark`:
   - a `gradient`, linear, radial or conic, of 2 to 8 colours;
   - an `image` of the plugin's folder (PNG, JPEG or WebP, 4 MB and 4096 px at most), filling or tiled;
   - a `shader`: one WGSL function, `fn scene(s: Scene) -> vec3<f32>`, with the time, the size, the theme's colours and one picture.

   `motion` (`still`, `drift`, `breathe`, `turn`) and `period` move the first two, which one shader of ours draws everywhere.
2. **Words stay readable.** A gradient's colours are known, so the check refuses a strength at which any word falls under the
   contrast a look is held to, and says the highest one that holds. A picture or a shader can hold any colour, so each point
   drawn is held to the band of lightness where every word still reads, by the app, as it draws. We meant to cap their
   strength instead: black or white under a word leaves about 0.2, a picture nobody would see. Held by the point, one can be
   drawn whole.
3. **A shader needs trust**; gradients and pictures are values and don't. It's read twice: the server takes only plain WGSL
   with counted loops (4,096 steps at most), no attributes and none of the names around it; the app parses it before the graphics
   card has it. One that fails isn't drawn, and its row in Settings, Plugins says why.
4. **Nothing moves for nobody.** One clock drives every scene, 30 times a second for ours and 60 for a shader, and stops when the
   window isn't the one in use, when less motion is asked for, or when no scene is in sight. A beat changes one number of the
   shader: the page isn't made again. With no scene there is no clock and not one more element.
5. **`shell.home`, a place on New task**, over the page's lists or under them (`at`), three at most a plugin. Its code starts with
   the page and stops with it. A look may set the page's title (48 letters), never hide its lists or its "needs you" line.
6. **Plain HTML.** An entry of `shell.home`, `shell.side` or `shell.toolbar` may give `html`, one file, instead of a `component`. It
   runs in a sandboxed frame with no origin that loads nothing, with the `wisp` calls a component has, held to the same
   permissions, and the app's colours as CSS variables. It rests with the scenes. Whether you pressed something in it is
   what the browser says, not the page. Android has no web view for it: it says where it can be seen.
7. **Nothing is dropped without a word.** The reference holds all of this with examples that pass the check, and says `partStyles`
   is the older interface's; the check names each thing the app would ignore and what to use instead.

`rune-wgsl`, the reader Rune's own shaders go through, becomes a direct dependency of the app, at Rune's pinned revision: it
was already built in. The server gets no WGSL parser.

## Edge cases

- A scene for the dark side alone leaves the light one as it was. Two looks on: the last one's scene stands for each surface.
- One look's gradient under another's colours: the app works out again how much of it can be read, and draws no more.
- A word a browser keeps for itself (`from`, `target`): the server refuses it, or a shader would draw on a computer only.
- A project's heading in the sidebar stays in sight as you scroll, except over a scene, where it would need a ground of its own.
- A picture bigger than it says, an animated one, an SVG: refused from its first bytes, before anything decodes it.
- A path out of the folder, a link: refused. Files come from the kept copy, except while the change is only tried.
- An error in an HTML page is said under it; the page stays.
- **What a closed frame doesn't close.** Measured on 2026-12-24: every request, socket, form, popup and storage is refused, but a
  browser engine may still act on a hint such as `preconnect` (WebKit did), and a name looked up can carry words. WebRTC is
  taken out of every frame. So a plugin that draws HTML *and* reads something says on its card that a dishonest one could pass it
  on. One made of components has no such way and says nothing.

## Not done

A plugin still can't replace a page of wisp's, move the app's own controls, or draw over them; an animated picture is only
drawn in an HTML page; and a scene isn't drawn inside dialogs, menus and the panel beside a task.

## What it costs

`apps/native/examples/speed.rs`, 5,000 tasks, a desktop window, on a Mac with other builds running (load 8 to 23): New task made
again 0.9 to 1.0 ms, over a moving gradient 1.1 ms; a frame in which only the gradient moved 0.4 to 1.4 ms at the median, 30 times a
second. That's everything but the graphics card's own time, which wasn't measured.
