# ADR-0250: One theme, picked in Settings, for every frontend

- Status: accepted
- Date: 2026-12-26
- Source: owner, 2026-12-26: "have in settings a seperate tab for look and have multiple themes", then, from the mock
  (`design/mockups/look-tab`): "Build the Look tab with six themes in total: wisp, GitHub, Dracula, Tokyo Night,
  Catppuccin and Gruvbox. On every frontend."

## Context

The app had one look, light and dark, and a row for the two in Settings, General. A plugin can bring colours (ADR-0230), but
that's something to ask for or write, not to pick. The app, `wisp tui` and wisp for Chrome each keep wisp's colours by
themselves, held to `apps/native/src/theme.rs` by tests.

## Decision

1. **Settings, Look.** Light or dark, the theme, and the text size, in a part of their own after General.
2. **Six themes**: wisp's own, the default, and five of the most used in editors that don't resemble each other: GitHub,
   Dracula, Tokyo Night, Catppuccin, Gruvbox. Each has a light and a dark side, so *System* works with any.
3. **The theme is a setting of the wisp** (`settings.theme`), so picking it once changes every window, phone, browser and
   terminal on that wisp, and `wisp.yml`, the CLI and an agent can set it. **Light or dark, and the text size, stay with the
   device**, as they were: a phone in the sun isn't a laptop at night.
4. **One table**, `crates/wisp-view/src/themes.rs`. The app and the TUI read it; the extension has a copy its test compares.
   A test holds every text and state colour to 4.5:1 on each surface it's drawn on, so some differ slightly from the theme
   as published.
5. **The app remembers the last theme** in its window file, so a window opens in it before it has reached its wisp.
6. **A plugin's look goes over the theme.** Where it sets colours, they stand on wisp's own and the theme doesn't show: the
   kernel checked them against those. Settings, Look says so when that's the case. A look with no colours for a side keeps
   the theme there.
7. **What an agent built for an answer, Watch and My Stuff's surround** take the theme's colours through the CSS variables they
   already had, now made from the colours on the screen.
8. **`wisp tui`** takes its light or dark from the terminal as before. High contrast (`WISP_THEME=contrast`) and 16 colours keep
   the TUI's own look; 256 colours get the nearest, a card and the selected row still told apart.
9. **wisp for Chrome** is told the theme by `browser.compose`, which its key already opens, and keeps it for the popup. It
   changes when its prompt box next opens.

## What was considered

- **The theme per device.** Picked again on each phone, browser and terminal, and the TUI and the extension have no Settings.
- **Themes as plugins with a look.** Then every theme is a row in Plugins, two can be on at once, and a look a user makes
  would stack on another's colours.
- **Reading the theme of the user's editor.** One more thing to find on each computer, and nothing to read on a phone.

## Consequences

- A new theme is an entry in the table, its name in `plugins/settings/host/wisp-plugin.json` and the extension's copy; the
  tests say which is missing.
- A newer app on an older wisp has no theme to set and says to update it.
- The older web interface, sent to a browser that can't run the app, keeps its own look.
