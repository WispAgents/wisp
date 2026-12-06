# ADR-0183: Devices: a live simulator, emulator or phone beside the chat

- Status: accepted (the owner, 2026-12-06: "Build Devices as option A (inside Design mode), using pinned open-source
  helpers: serve-sim for iOS and scrcpy-server for Android"). The iOS Simulator is built; Android (scrcpy-server) is
  next, on the same contract.
- Date: 2026-12-06
- Source: the owner, 2026-12-06: "have the same for emulators simulators similar to t3code ("Devices"): it streams a
  live iOS Simulator, Android emulator or real Android phone into the right panel. You can tap, drag and type on it,
  rotate it, and send test push notifications. You can mock the location, change permissions and turn on dark mode."
  Builds on ADR-0182 (Design mode).

## Context

Design mode (ADR-0182) shows a task's web app beside its chat, with review pins and an agent that drives the preview.
Agents also build iOS and Android apps, and there the loop is worse: the user switches to the Simulator window, the
agent can't see the screen, and nothing ties "this button" to a note. T3 Code ships a Devices panel for this; we want the same reach, in wisp's shape: a plugin, off by default, every
action also an agent tool.

What this Mac can drive today: Xcode's `simctl` (boot, rotate, appearance, location, push, privacy, open URL,
screenshot, record), the Android SDK's `emulator` and `adb` (start, input, rotate, location via `emu geo fix`,
`cmd uimode night`, `pm grant/revoke`, notifications through a test app), and real Android phones over USB or Wi-Fi
adb. A live, interactive stream is what neither ships as a library:

- **iOS Simulator**: `simctl io screenshot` is 3–6 frames/s and `simctl` has no touch. Live frames and touches need
  SimulatorKit's private API (the Simulator app's own path): Expo's `serve-sim` (Apache-2.0, a small Swift helper
  that serves MJPEG/H.264 frames and takes HID events over WebSocket) does this; so does Meta's `idb` (MIT, gRPC
  companion). A real iPhone can't be streamed or touched without a UI test runner (out of scope here, see 9).
- **Android**: `scrcpy-server` (Apache-2.0, a 90 KB jar pushed over adb) streams H.264 and takes touch, keys and text;
  the same for an emulator or a real phone. The browser decodes H.264 with WebCodecs (Chrome, Safari 17+, WebKitGTK
  with gst; wisp's desktop app is WebKit on macOS).

## Decision

What was built (the iOS Simulator, then Android), and where it differs from the proposal below it:

1. **`wisp.devices` is a backend plugin** (`plugins/devices/{api,core,host}`), off by default (`devices.on`, D-0023).
   Its face is Design mode's: the stage's target menu (the app, or a simulator) and the device's bar and screen are in
   `plugins/design/ui` (DeviceStage.tsx), calling `devices.*` commands the way the stage already calls `terminal.*`.
   No new extension point: the commands are the contract, and any plugin (or agent) can call them. A
   `design.target` point comes when a second kind of target needs its own face.
2. **iOS engine: serve-sim 0.1.49** (npm, Apache-2.0, Evan Bacon), pinned in `wisp-devices-api::SERVE_SIM_VERSION`
   and installed on first use with npm into `<wisp home>/tools/serve-sim-<version>` (never linked into wisp; it needs
   Node 20+, which every harness CLI already brings). The host runs one per simulator shown (`node serve-sim.js
   --no-preview -q -p <port> <udid>`, a child in the plugin's scope), stops it after 2 min with no page watching, and
   points `DEVELOPER_DIR` at Xcode.app when `xcode-select` names the Command Line Tools (whose `xcrun` has no simctl).
3. **The stream** is serve-sim's MJPEG passed through `GET /api/devices/:id/stream` (an `<img>` shows it; the same
   origin, so the user's own session reads it). Frames never touch the store. The route drops what a slow page would
   only fall behind on (two frames in flight at most). Instead of a WebSocket topic: MJPEG is what serve-sim gives,
   an image element decodes it off the main thread, and nothing new crosses the wire protocol.
4. **Input** (`devices.input`: touch begin/move/end, button, text, key, scroll) goes down serve-sim's WebSocket, which
   wisp opens itself (`core::ws`: the client side of RFC 6455, masked binary frames; no new crate). Places are
   fractions of the screen as the user sees it; the host maps them onto the upright frame for the orientation
   (`core::hid::upright`, as serve-sim's own CLI does). Keys go 4 ms apart (back to back, the Simulator drops some);
   the page queues inputs in order, gathers typing made while a call is out into one, and keeps only a drag's newest
   unsent move.
5. **Controls** (`devices.control`): home and rotate through serve-sim; appearance, location, push (`aps` required,
   ≤ 4 KB, the payload on stdin), permission (grant, revoke, reset per service and bundle id) and open-a-link through
   `xcrun simctl`, each argument checked in `core::simctl` (a udid is hex and dashes, a bundle id never starts with
   `-`). On start the device is put in the orientation serve-sim believes, so a device left turned can't show
   sideways with touches landing wrong.
6. **Pins on a device**: Pin, Area and Shot (no Draw). `devices.ui` is the screen's accessibility tree (serve-sim's
   `ax`, frames in points as seen); it's read when Pin or Area is picked (the screen holds still then), so a mark names
   its element at once: `StaticText "Find …"`, its frame and its accessibility id as the selector. The note is the
   same message the page's script sends (`model.ts pinOf`), with the device (`iPhone 17 · iOS 27.2 simulator`) as its
   app and a PNG of the screen with the mark drawn on it.
7. **Android: scrcpy-server 5.0.1** (Apache-2.0, Genymobile), its URL and SHA-256 pinned in `core::scrcpy`,
   fetched once into `<wisp home>/tools/scrcpy-server-5.0.1` (refused if the hash differs) and pushed to the device
   (`/data/local/tmp/wisp-scrcpy-server-5.0.1.jar`, again only when its size differs). Per device shown: an
   `adb forward tcp:<port> localabstract:scrcpy_<scid>` and `adb shell … app_process / com.genymobile.scrcpy.Server`
   (a child in the plugin's scope; H.264, 1280 px on the long side, 60 fps, no audio, control on). The host reads the
   video socket once and fans packets out to every page (a broadcast channel): a page joining gets the session and
   codec config, then packets from the next key frame (it asks the encoder for one with `RESET_VIDEO`); a page that
   falls behind skips to the next key frame. The route passes scrcpy's own framing (a 12-byte session packet with
   the size, 12-byte media headers), and the page decodes with WebCodecs into a canvas (`h264.ts`; no wasm, nothing
   bundled). Input goes down the control socket (`core::scrcpy`: touch as a finger in the streamed size's pixels,
   scroll, keycodes, text in ≤ 300-byte messages, rotate). Controls are `adb`: `cmd uimode night`, `emu geo fix`
   (an emulator only; a phone says it can't), `cmd notification post` (a visible test notification: Android has no
   local push), `pm grant/revoke` per service's Android permissions, `am start -d` for links, `monkey -p` to launch;
   every value the user typed is quoted for the device's shell (`core::adb::quote`). `devices.ui` is `uiautomator
   dump` turned into the same tree shape as iOS's (`core::uia`). AVDs that aren't running are listed (`emulator
   -list-avds`) and booted with the SDK's emulator, detached so it outlives wisp the way Android Studio's does. adb
   and the emulator are found on PATH or in Android Studio's SDK (`ANDROID_HOME`, the usual folder per system).
8. **Agents: `wisp_device`** (MCP, every harness, labelled in the transcript), owned by `devices.agent` on
   `agent:session` (with the read commands `devices.list`, `.ui`, `.apps`, `.screenshot`; the user-side writes stay
   the user's). It does everything the user can: list, boot, show (switches the task's Design stage to the device
   through `ext["wisp.devices"]` = `{id, seq}`), screenshot (a PNG under `<home>/devices/shots`, newest 50; the agent
   opens the file), ui (one line per named element: kind, words, id, place), tap (a place, or an element by its words
   or id; `ms` for a long press), swipe, type, key, button, rotate, appearance, location, push, permission, url,
   launch, apps, and logs (`simctl spawn … log show`, `adb logcat`; the app's alone when named). Places are in `ui`'s
   units (points on iOS, pixels on Android). Off, it says Devices is off. The skill (`.claude/skills/wisp-devices`)
   says when to reach for it.
9. **The agent's writes, exactly** (this block supersedes ADR-0182's; `serve_mcp_tools` reads the newest one):

```agent-writes
connectors.call
crew.agent.kit
crew.ask
crew.assign
crew.checkin
crew.export
crew.reply
crew.wake
crew.wakeMentions
devices.agent
git.checkout
git.clone
git.commit
git.restoreTurn
git.revert
git.stage
goal.check
goal.drop
goal.pause
goal.resume
goal.set
history.resumeRequest
later.add
later.agent.schedule
later.cancel
later.cancelPlan
later.done
later.edit
later.editPlan
later.park
later.plan
later.tick
machines.bring
machines.carry
machines.dropCopies
machines.route
machines.send
machines.uncarry
mcp.rpc
runtime.agent.tag
runtime.agent.task
runtime.agent.watch
runtime.answer
runtime.appState
runtime.approval
runtime.archive
runtime.ask
runtime.btw
runtime.btw.drop
runtime.card
runtime.compact
runtime.create
runtime.delegate
runtime.followUp
runtime.forLater
runtime.fork
runtime.held
runtime.markRead
runtime.moveStuck
runtime.note
runtime.pin
runtime.probe
runtime.projectRun
runtime.queue.cancel
runtime.queue.edit
runtime.queue.merge
runtime.queue.order
runtime.queue.sendNow
runtime.queue.text
runtime.quick
runtime.quickCancel
runtime.release
runtime.rename
runtime.rerun
runtime.restoreSession
runtime.reveal
runtime.setAgent
runtime.setLean
runtime.setMode
runtime.setState
runtime.settle
runtime.setup.ask
runtime.stop
runtime.terminal
runtime.unask
sandbox.bring
sandbox.dismiss
sandbox.drop
sandbox.launch
sandbox.own
sandbox.place
sandbox.retry
sandbox.seed
sandbox.start
ship.agent.pr
ship.agent.run
stuff.addStarter
stuff.agent.save
stuff.launch
stuff.receive
stuff.remove
stuff.removeUpload
stuff.resetData
stuff.restore
stuff.reveal
stuff.save
stuff.stop
stuff.update
terminal.agent.preview
threads.fresh
threads.notesUpdate
workflows.edit
workflows.run
workflows.stop
```

The proposal as written before the pick, kept for Android and what's next:

1. **A plugin pair, `wisp.devices`**: `plugins/devices/{api,core,host,ui}`. `core` is sans-IO: the device list model,
   the scrcpy control-message encoder, simctl/adb argument builders, the push payload check. `host` runs the tools
   (through `ctx.scope`: every helper process, socket and stream ends when the plugin or the task's stage closes).
   Nothing else names it; Design mode reaches it through `design.target@1`, a new extension point (a stage target:
   web app, or a device), so a later plugin (a TV, a watch, a remote device farm) adds targets the same way.
2. **The stream** goes device → host → browser over the server's existing WebSocket edge as binary frames on a
   per-stage topic (`devices.frames:<device>`; never through the entity store or `change`: frames are not state).
   Android: H.264 from scrcpy-server, decoded in the UI by WebCodecs `VideoDecoder` into a `<canvas>`. iOS: the
   helper's H.264 (or MJPEG when the decoder isn't there). Touch, drag, scroll, keys and text go back as
   `devices.input` commands (ui-only, unrecorded, rate-limited), mapped to the device's points by the frame's size.
3. **Controls, one command each, each an MCP action** (ADR-0040): home, rotate, appearance (light/dark), location (a
   place or lat/lng; a route later), permissions (grant/revoke/reset per app and service), push (an APNs JSON payload
   for the simulator via `simctl push`; on Android a data message through `adb shell cmd notification post` for a
   visible test, or the app's own FCM debug receiver when it has one), open URL / deep link, install and launch the
   build, screenshot, record. What a platform can't do is listed and greyed, never faked.
4. **The engine.** Proposed: **use the proven open-source helpers, pinned and fetched on first use** (like the
   harness CLIs): `scrcpy-server` (jar, checksum-pinned) for Android, and an iOS frame-and-touch helper: Expo's
   `serve-sim` binary (Apache-2.0), or our own ~600-line Swift helper over SimulatorKit if the owner prefers no third
   party in the loop. Each is a separate process the host supervises, never linked into wisp. New dependencies are
   pinned in `tools/device-tools.json` with their licence and hash (D-0055).
5. **Agents drive it**: a `wisp_device` MCP tool (agent:session, like `wisp_preview`): list, open (puts the card over
   the reply box), tap/swipe/type by point or by accessibility label, screenshot (returned as an image), the controls
   of 3, and `ui` (the screen's accessibility tree: XCUI via the helper on iOS, `uiautomator dump` on Android) so the
   agent acts on elements, not pixels.
6. **Review pins on a device** (A and C): Pin hit-tests the accessibility tree at the point and names the element
   (`Button "Notifications"`, its frame and id); Area, Draw and Shot work on the frame. Notes go as in ADR-0182.
7. **Off by default** (D-0023): Settings → General → Devices (`devices.on`, a server setting); the MCP tool refuses
   while off. Not on the phone apps (no room, and the phone is the device).
8. **Grid / remote computers**: a device on another of your computers streams through that computer's wisp (the
   peer link), the same topic; the grid's Linux boxes offer no iOS (said in the device menu, not hidden).
9. **Not now**: a real iPhone (needs a signed UI-test runner on the phone), iPad multi-window, a watch or TV, device
   farms. Each can come later as a `design.target` provider.

## Layouts offered (`design/mockups/devices-{a,b,c}-{light,dark}.png`)

- **A, Devices inside Design mode (recommended)**: one stage; its target menu lists the web app and every
  simulator, emulator and phone; the device's controls join the bar; pins work on it.
- **B, a Devices panel of its own**: a separate head button and side view, a device list, the device, a labelled
  control rail; no pins (Shot to the reply box).
- **C, side by side**: A, plus two targets at once (web + phone, or iPhone + Android).

## Edge cases (each gets a test with the build)

- No Xcode, no Android SDK, no device: the menu says what's missing and how to get it (`xcode-select --install`,
  Android Studio), never an empty list.
- A device booting or an emulator starting: a skeleton frame with its progress; the stage answers at once (ADR-0017).
- The stream stalls or the helper dies: last frame dimmed with Reconnect; the helper restarts once, then says why.
- A real phone unplugged mid-stream, adb unauthorized (the "Allow USB debugging" prompt), two phones with one name.
- Rotation and resolution changes mid-stream (scrcpy re-sends its config; the canvas resizes without a jump).
- Typing: text vs keys (Enter, Backspace, arrows, ⌘V paste goes as text), IME on Android, the hardware keyboard on iOS.
- Two windows (undocked) or two clients on one device: one stream per device, fanned out; inputs from either.
- Push to an app that isn't installed; a payload over 4 KB; permissions for a bundle id that doesn't exist.
- The task ends or the stage closes: the stream stops; the device stays booted (it's the user's), unless wisp booted
  it and it's idle 30 min.
- Performance: frames never touch the store; decode off the main thread; the stream pauses when the stage is hidden.
  Budget: tap → visible change ≤ 100 ms on the simulator (bench in `spikes/devices/`).

## Consequences

- One place to review web and native UI, and agents that can see and drive the device.
- New moving parts: helper processes per platform, a binary frame path on the WebSocket, WebCodecs in the UI. The
  stream code is lazy (loads with the stage), so the first screen doesn't grow.
- Third-party helpers (if 4 is accepted as proposed) are pinned, checksummed and fetched on first use; their
  licences go in `deny.toml`'s exceptions list for binaries and in the About page.
