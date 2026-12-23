# ADR-0229: the same app on the phone and in the browser

- Status: accepted (owner, 2026-12-22: "do mobile and web now (the grid one)")
- Date: 2026-12-23
- Source: [ADR-0226](0226-a-native-app-in-rune.md) (one app for the desktop, iPhone and Android) and
  [ADR-0227](0227-the-desktop-app-is-the-native-one.md) (the desktop's downloads hold it)
- Supersedes: [ADR-0065](0065-phone-apps-are-native-shells-on-the-kit.md)'s web page inside the phone apps, and the 120 KB of
  [ADR-0011](0011-performance-budgets.md) for a browser that gets the app. Its way of keeping keys, reaching computers and
  opening links stays.

## Context

The desktop app is drawn by Rune, a GPU renderer in Rust. The phone apps were a web page in Capacitor's web view, and a
browser got the web page. Three programs did one job, and each new thing was built and fixed three times. People have the
phone apps installed, with computers, device tokens and SSH keys in them that must outlive the change.

## Decision

1. **The phone apps keep their shells and lose their web view.** `mobile/ios` stays an Xcode project and `mobile/android` a
   Gradle one, with the same ids, signing, Keychain and Keystore entries, SSH, push and notifications. Their one screen is now
   Rune's own view, running `apps/native`. An update goes over the installed app and finds its computers and keys where they
   were. Capacitor is gone from both.
2. **One line between them.** The app asks its phone by name, with JSON, and is answered once (`apps/native/src/native.rs`);
   the phone tells it what happens as events. `apps/native/phone` is the door: C functions for Swift, JNI for Java. It is a
   crate of its own because it is the only place in the app that needs `unsafe` (a string and a buffer handed over by the
   caller); `apps/native` still forbids it. `CallsTest` reads the Rust and fails when either shell doesn't answer a call.
3. **`rune.sh` builds, the stores' own tools pack.** `mobile/{ios,android}/rune.sh` builds the library and copies Rune's host
   view from the very revision the app is pinned to, so the two can't drift. Neither is in git.
4. **News without a frame.** On a phone behind another app nothing is drawn, and the app took its news in as it drew. There,
   what would wake a frame takes the news in by itself, so a task that ends still says so.
5. **A browser gets the app when it can run it.** `tools/native-web.ts` puts the app, built for WebAssembly, in the web bundle.
   `wisp serve` answers a page's address with it, and the page checks for WebGPU before it downloads anything: without it,
   with an error on the way, or with `?classic`, today's page opens at the same address. Links, Back and Forward and the
   sign-in are the same for both. On wisp Grid each cloud computer sends the page its own wisp carries, so the grid needs
   no change.
6. **The program is carried compressed only.** It's too big for the server to compress as it runs and to install twice. The
   server unpacks it for the rare client that can't take Brotli.

## Its size, and why that's allowed

ADR-0011 holds the first screen to 120 KB of JavaScript. The app is one program with its own text, layout and GPU code:

| | To download | Budget (`apps/native/budgets.json`) |
| --- | --- | --- |
| Browser, once per release; then it's kept | 6.1 MB | 7.6 MB |
| iPhone | 25.2 MB | 27 MB |
| Android, arm64 | 24.8 MB | 27 MB |

It's allowed because it's paid once: the file's name holds its hash and the browser keeps it, so only the first visit
after a release downloads it. Until it's there the page says so (*Getting wisp ready. Only the first time takes a moment.*).
The web page's own budgets stay for whoever gets that one.

What happens after the download is held in CI, in a desktop window's shape and a phone's (`examples/speed.rs`, `native.yml`):

| On GitHub's Linux machine, to the frame that shows it | A desktop window | A phone | Budget there |
| --- | --- | --- | --- |
| First frame | 11 ms | 3 ms | 120 ms |
| 5,000 tasks arrive | 50 ms | 37 ms | 120 ms |
| Opening a task of 200 turns and 4,000 steps, the first since the start | 43 ms | 16 ms | 90 ms |
| A step arrives in it, 19 of 20 | 5.9 ms | 5.0 ms | 24 ms |
| Scrolling it, 19 of 20 | 2.8 ms | 2.3 ms | 24 ms |
| A key typed, 19 of 20 | 6.0 ms | 3.2 ms | 12 ms |

In Chrome on a Mac (measured by hand, 2026-12-23): the first screen is there 468 ms after a cold start and 183 ms the next
time; from a cloud computer 391 ms, today's page 355 ms. A key is on the screen after 24 ms, 32 at worst, the same as today's
page. **One number is worse than today's:** with the processor slowed four times a key takes 40 ms, 56 at worst, where today's page takes
24 and 32. The app lays its text out in WebAssembly, on the thread that also takes the key in. It stays under the
50 ms ADR-0011 asks for in the middle and misses it at the worst; scrolling at that speed is a steady 60 frames a second for both.

## What was considered

- **Rune's own Android and iPhone packaging.** It makes a new app: other ids or signing, and no Keychain, SSH or push. Every
  installed phone would have started from nothing.
- **SSH in Rust.** One library instead of two. The two there are tested against real servers and hold people's keys in the
  form they're in; that isn't worth changing in the same step.
- **Drawing with WebGL where WebGPU is missing.** Rune's WebGL path is slower than the page those browsers get now.
- **Splitting the program in parts loaded as needed.** Most of it is Rune, the app's text and the shared types, which the
  first screen needs. Worth trying again when there's more in the app that few people open.

## Edge cases

| Case | What happens |
| --- | --- |
| The browser has no WebGPU, or its GPU is on the blocklist | Today's page, before anything is downloaded |
| The download breaks off, or the program doesn't start | Today's page at the same address |
| A proxy strips Brotli | The server unpacks the program |
| The tab is old and its release is gone from the server | The page reloads once onto the new one |
| A phone call comes for something its shell doesn't have | It's answered "This phone can't do that yet"; nothing waits |
| Something is shared into the app with no computer connected | It's kept and goes in a new task once one is |
| An app update from the web view one | Computers, tokens, host keys and SSH keys are read from where they were |

## Where it reaches

The iPhone and Android apps, any browser on wisp Grid or a computer's own wisp, and the desktop app as it was. `mobile/web` stays
in the repo, shipped by nothing, until a release has carried the native phone apps; then it's removed.
