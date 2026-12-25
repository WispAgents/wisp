# wisp tui: what it has to be (owner, 2026-11-09)

The first slice (list + last answer + composer, `docs/v2-round-6.md`) is a start, not the product. The bar is the
best terminal apps for agents and dev work: opencode and Claude Code for the conversation, lazygit and k9s for
navigation. We take their interaction patterns and build them in wisp's own look (`@wisp/tokens` colours, wisp's
words), never a copy of their screens. It mirrors the GUI (ADR-0024): anything the app can do, the TUI can do.

## Layout
- **Home** is where it starts (`g o`): how many tasks need you, each question on a card answered by its number, then what
  works, waits and finished.
- **Three zones, resizable:** the sidebar (where you can go, then the tasks under their project, Pinned over them, For later
  under them, Settled and Archived folded at the bottom; one project or all, one computer or All computers (every linked
  machine's list in one, commands routed to each task's machine), switched by Ctrl-K `/project` and `/machine`), the task (its
  transcript in a reading column), and a side pane that toggles (changes / files / terminal / setup / thread). One zone at a
  time under 100 columns; works at 80×24.
- **The task's line:** title, project and branch, crew member; its state in a word, what it changed and `s Stop` at the
  right.
- **Over the box:** the queue, then a mode cap or a budget hold, the goal's progress, the pull request, the helpers and how worn the thread is.
- **The box says what it goes to:** agent, model and effort, computer (`--on`), mode (Shift-Tab); the
  turn's tokens and cost at the right.
- **Under it:** the keys that work where you are.

## The conversation (opencode / Claude Code bar)
- **Live streaming:** text appears as it arrives; tool calls stream as rows marked `◐`, then collapse to one
  line (`✓ Edit src/auth.ts +12 −3`), expandable with Enter or a click.
- **Diffs inline and in the side pane:** syntax-highlighted, side-by-side when wide, unified when narrow; jump
  between hunks, open the file in `$EDITOR`.
- **Answer blocks rendered for real:** hero, steps, tests (pass/fail counts, failures listed), diff, files, stats,
  callouts, checklists, questions as selectable options, `term.block` renderers from plugins.
- **Asks and approvals inline:** the question with its choices; keys `1`–`4`, `y` allow, `a` always allow, `n` deny.
- **Interrupt with Esc**, queue follow-ups while it runs (shown under the composer, reorder, Send now).

## The composer (Claude Code bar)
- Multi-line, grows to 10 lines; Enter sends, Shift-Enter / Alt-Enter newline; Ctrl-E opens `$EDITOR`.
- `@` fuzzy picker: files, tasks, My Stuff, crew members, machines. `/` menu: every catalogue command
  (`/goal`, `/btw`, `/fork`, `/ship`, `/model`, `/agent`…), generated, so plugins' commands appear.
- Paste of large text collapses to `[pasted 240 lines]`; dropped image paths become attachments.
- History with ↑ in an empty box; drafts kept per task (the drafts store).

## Navigation (lazygit / k9s bar)
- **Command palette** (Ctrl-K or `:`): fuzzy over tasks, commands, settings, views.
- Vim keys and arrows everywhere; `/` search in a list or transcript; `?` key help overlay generated from bindings.
- Mouse: click, scroll, drag the pane borders.
- Views for everything the GUI has: crew, automations (triggers and their deliveries), machines and the computer
  pane, My Stuff, settings, repo history and `wisp blame` with a why-gutter.

## Feel
- No flicker: diffed redraws only, 60 fps cap while streaming, nothing blocks the input thread.
- Instant feedback on every key (ADR-0017): optimistic rows, pending states.
- Themes from `@wisp/tokens` (dark, light, high contrast), true colour with a 256-colour fallback.
- Toasts for errors and rollbacks; a connection banner when the stream drops and resumes.
- Images through kitty / iTerm2 graphics when the terminal supports them, else a link.

## Built as plugins (ADR-0024)
`tui.view@1`, `tui.input@1`, `term.block@1` are real points; each feature plugin may ship a `tui/` crate. The core
TUI is the shell: zones, focus, palette, keymap, theme.

## Checked how
ratatui `TestBackend` snapshots for every view at 80×24 and 160×48 (goldens), plus a real terminal pass in the final
verification (tmux or expect) at desktop terminal sizes, dark and light.

## The look (ADR-0233)

The app's, in cells. `design/mockups/tui-calm/` has the pick (`a-task`, `a-home`, `narrow`).

- **Colour says how a task stands, and nothing else.** `●` amber asks, `◆` green has a pull request ready to merge, a blue
  `◐` works (it turns over every 2.4 s, `◓ ◑ ◒`, ADR-0240), `✓` green finished, `✗` red failed, `○` grey waits by itself. Selection, focus, keys and headings are shades of
  grey. Diffs keep their two colours.
- **The palette is the native app's** (`plugins/tui/api/src/theme.rs`; a test compares it with `apps/native/src/theme.rs`): `bg`,
  `rail` a shade under it (the sidebar, the side pane), `bg2` a shade over it (the box, a card, what you said), `sel` (the
  selected row), then `ink`, `muted` for what's second, `faint` for ages and hints.
- **No rules, no frames.** A surface ends where its colour does, with half a line of padding (`▄ ▀`). What floats (the palette,
  the help, a toast, *Sure?*) has a thin edge, since it lies over text.
- **One reading column**, 94 at most, in the middle of its pane. What you said is a card at its right; the answer is plain text.
- **A task is one line in the sidebar:** mark, title (bold while unread), age. A pull request that wants you puts its number
  there in red; any other's shows when the whole title leaves it room. A list with room (60 columns) adds the agent and the reason in words.
- **Nothing is too faint to read:** every glyph is at 3:1 or better on its own surface, in both themes
  (`no_ghost_text_every_glyph_reads_against_its_background`).
- **No leftovers:** every line is drawn whole each frame through ratatui's buffer; nothing prints outside `Terminal::draw`.
- **Glyphs:** `● ◆ ◐ ○ ✓ ✗ ■ › ⌄ ⋯ ↳ ▄ ▀`. No Nerd Font; ASCII when `$TERM` is dumb. 256 and 16 colours are
  mapped by nearest, but for the surfaces: 256 colours give each its own grey, and with 16 the picked row has a `▌`.

**Visual check every round:** render each view to PNG (TestBackend buffer → styled HTML → playwright-core with
the system Chrome, in /tmp, at 100×30 and 160×45, dark and light) and look at it before you hand back; attach the
PNGs to the round doc. Snapshot text goldens stay too.
