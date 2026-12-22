# ADR-0227: the desktop app people download is the native one

- Status: accepted (owner, 2026-12-22: "finish the 'Not here' section … DONE here means we can swap the desktop app with
  the new for users")
- Date: 2026-12-22
- Source: [ADR-0226](0226-a-native-app-in-rune.md), which kept the Tauri app until the native one covers what it does;
  `apps/native/docs/compared.md`, where each of those things is listed
- Supersedes: ADR-0226's "the Tauri desktop app stays as it is until this one covers what it does", for the desktop.

## Context

People have wisp installed: a bundle in `/Applications`, an NSIS install in `%LOCALAPPDATA%\wisp`, an AppImage, a `.deb`,
and the app `wisp` downloads for npm. Each updates itself from the release's files by name, and is found by `wisp` in a
known place. A new app that asked anyone to download it again would leave most of them on the old one.

## Decision

1. **The same downloads hold the native app.** `desktop/scripts/package.mjs` builds `apps/native`, puts its program where
   Tauri's build would have put its own, and runs `tauri bundle`. The file names, `dev.wisp.app`, the icons, the folders,
   the signing and the installer's hooks stay. An installed wisp's own update puts the new app in the old one's place;
   what you allowed the old one (notifications, the microphone) stays allowed, and `~/.wisp` isn't touched.
2. **`--shell tauri` packs the app before it.** Its source stays until a release has carried the native one, so going back
   is one word. `npm run dev:desktop` and `tauri.yml` still use it.
3. **The server isn't the app's child to take down.** The Tauri app ends its server with itself. This one leaves it up
   while a task works, waits or is due, and ends it when you quit with nothing left to do. The app's next start finds it.
4. **What an app owes the system**, in `apps/native/src/{bar,own}.rs`: one copy at a time, with `wisp` in a terminal
   bringing the open one forward; on a Mac a menu bar, and a window that closes without ending the app; elsewhere closing
   quits. Linux draws no menus for apps, so the app draws them itself.
5. **The PATH of a terminal.** The app starts its server at once on the PATH the login shell gave last time, and tells it
   the new one when that comes (`WISP_STDIN_PATH`: the server hears the app's lines as before, and lives on when the pipe
   closes). A first start waits 1.5 s for it at most.
6. **An update ends the old window.** The app remembers the file it was started from. When its server goes and another file
   stands there, it saves what you were typing, ends, and the new app opens. On Windows the installer does both.
7. `WISP_DESKTOP=native` tells the server which app started it. The updater waits for it as it did for Tauri's, and usage
   stats count it apart, so a drop after the swap shows.

## What was considered

- **Rune's own bundler** (`rune bundle`). It has other names, folders and an MSIS or its own installer on Windows: every
  installed wisp would have needed a second download. Tauri's bundler takes any program.
- **Shipping both.** Two apps with one id fight over the same place; two ids ask people to move by hand.

## Edge cases

- **The app and its server have the same program name** (`wisp`). The app never takes itself for the server
  (`own::packed`).
- **Updating from the Tauri app**: its server renames the new bundle into place, waits for the old shell to end and opens
  it. That code is in people's hands already and needs nothing new from this side.
- **Killed or crashed**: the server works on; the next start finds it by its process and still knows it for its own.
- **A slow `~/.zshrc`** delays neither the window nor the server after the first start.
- **`wisp --port 5000`** opens an app of its own for that port, and an update keeps it there.
- **The hardened runtime** refuses the microphone unless the app says it uses it: `com.apple.security.device.audio-input`
  is in the entitlements now (the web page had WebKit ask for it).

## Checked by

`qa/desktop-v2.mjs`, on every download the release builds: it starts, opens once, survives a kill, quits clean, and makes
way for a newer copy of itself. `--hidden` runs the same without a window. `apps/native`'s own tests cover where the
server is found on each system.

## Reaches

The desktop app on macOS, Windows and Linux, and the app `wisp` opens for npm. The browser UI, the CLI and the phones
don't change.
