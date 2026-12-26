---
name: change-the-app
description: Use when changing anything people see in wisp's app - a screen, a row, a button, a menu, a setting - on the desktop, the phones or in the browser. All of it is apps/native.
---

# Change the app

1. **It's all `apps/native`** (Rust on Rune): one program for Mac, Windows, Linux, iPhone, Android and the browser. There is no
   web UI beside it (ADR-0259).
2. Find the place: a screen's look is in `apps/native/src/ui/<name>.rs`, what it knows and does in `apps/native/src/<name>.rs`,
   shared rows, menus and buttons in `src/ui/parts.rs`, colours in `crates/wisp-view/src/themes.rs`. A setting's name, hint and
   group are in `src/settings.rs`; its type and default in its plugin's `wisp-plugin.json`.
3. Data comes from the sync stream; a write is a command (`self.link.cmd("runtime.pin", …)`) that a plugin's manifest declares.
   Show its result at once and put it back if it's refused.
4. Does it belong in the terminal too (`wisp tui`, in `crates/wisp/src/tui/`), or the CLI? Add it there in the same PR.
5. Run cargo inside `apps/native` (its own workspace): `cargo test --test <file>` for the test you write, in `tests/`.
6. Look at it at 1100 and 400 px, light and dark: `npm run dev:desktop` opens it on a dev wisp. Without a screen,
   `rune::tooling::preview::capture_app` (feature `rune/tooling`) draws it as HTML in a test.
7. A line under *Unreleased* in `CHANGELOG.md` if people see it.
