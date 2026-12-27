# ADR-0298: A theme may be see-through or a gradient

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "create 3 more themes, one of them inspired by cursor transperent thingy, one with gradiants but
  tastful, and one you choose", then, from the mock (`design/mockups/three-themes`): "build all three".
- Adds to ADR-0250, whose themes are thirteen flat colours each.

## Decision

1. **Three more themes**, nine in all: **Glass** (neutral greys, the desktop blurred through the window), **Horizon** (one gradient
   across the window, night blue to plum, or pale blue to peach) and **Fern** (greens).
2. **A theme says what its page and sidebar are made of** (`Ground` in `crates/wisp-view/src/themes.rs`): flat, glass or a sky. It
   keeps its thirteen colours, and those are what's drawn wherever a ground can't be, and under all that lies over the page: menus,
   cards, a phone's list. `wisp tui` and wisp for Chrome read only the colours.
3. **Glass is see-through on a Mac only.** Rune's system material is laid behind the page, and the window is made see-through when
   the theme is picked and opaque when it's left, so no other theme pays for it. On Windows and X11 Rune can only do that by making the
   window anew, with the web pages in it; Wayland can, but nobody has looked at it there. They, phones and the browser get Glass in its
   solid colours, and its card in Settings shows that.
4. **Words stay at 4.5:1 on what's really behind them.** macOS keeps the material between two greys whatever the desktop is.
   Measured on macOS 27 over a white and a black one: `#222222` to `#7c7c7c` dark, `#8d8d8d` to `#ededed` light. The page keeps 77% of
   its own colour and the sidebar 55%, and a test holds every colour on those, and on each colour of a sky with and without the
   sidebar's veil.
5. **The window is told it's light or dark** when Settings says so against the system, while it's see-through: the material goes by the
   window, not by the page.
6. **A plugin that colours the page or the sidebar gets a flat one** (ADR-0250 §6): its words were checked on its own colour.
7. **A project's heading goes up with its tasks** in the sidebar with these two, as over a plugin's scene (ADR-0234): one that
   stayed would need a ground of its own.

## Consequences

- With several tasks side by side each has a flat ground, as they slide over each other.
- A flat theme is still an entry in the table, its name in the manifest and the extension's copy.
