# ADR-0181: Devices: a live simulator, emulator or phone beside the chat

- Status: proposed (waiting for the owner's pick of `design/mockups/devices.html`, A, B or C, and of the engine)
- Date: 2026-12-06
- Source: the owner, 2026-12-06: "have the same for emulators simulators similar to t3code ("Devices"): it streams a
  live iOS Simulator, Android emulator or real Android phone into the right panel. You can tap, drag and type on it,
  rotate it, and send test push notifications. You can mock the location, change permissions and turn on dark mode."
  Builds on ADR-0180 (Design mode).

## Context

Design mode (ADR-0180) shows a task's web app beside its chat, with review pins and an agent that drives the preview.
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

## Decision (proposed; the layout waits on the owner's pick)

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
   (`Button "Notifications"`, its frame and id); Area, Draw and Shot work on the frame. Notes go as in ADR-0180.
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
