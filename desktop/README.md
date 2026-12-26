# desktop: how wisp's desktop app is packed

**The app people download is the native one** (`apps/native`, ADR-0227). `scripts/package.mjs` builds it and packs it
with Tauri's bundler, under the names, id (`dev.wisp.app`) and folders the Tauri app had, so an installed wisp updates
onto it.

The Tauri app itself isn't shipped any more: it only showed the older web page, which is gone (ADR-0259). `src-tauri` stays as
what the bundler packs with: its configuration, icons, installer hooks and entitlements. To run the app from a checkout:
`npm run dev:desktop` (`docs/dev.md`).
