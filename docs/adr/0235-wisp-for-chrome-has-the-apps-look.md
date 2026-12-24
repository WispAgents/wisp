# ADR-0235: wisp for Chrome has the app's look, drawn by itself

- Status: proposed
- Date: 2026-12-24
- Source: owner: "update the chrome extension to match the new vibe". The look is the native app's
  ([ADR-0226](0226-a-native-app-in-rune.md), [ADR-0229](0229-the-same-app-on-the-phone-and-in-the-browser.md)).
- Changes: [ADR-0191](0191-wisp-for-chrome-point-at-any-page-and-start-a-task.md) §1, where the composer is `@wisp/ui`'s
  `Launcher`. Its pairing, permissions, messages and ways in stay.

## Context

ADR-0191 built the extension from the web interface's kit so that its box was the one in wisp. The box in wisp is now the
native app's, drawn in Rust, and the kit keeps the web interface's look. To follow the app the extension either changes the
kit, and the web interface with it, or stops using it. The kit was also most of the extension: 2.2 MB unpacked, with two icon
fonts and 577 KB of CSS, for a popup, a box and a card.

## Decision

1. **The extension draws itself.** A few controls (`apps/chrome/src/ui.tsx`) and one sheet (`src/look.ts`) with the app's
   colours, sizes and corners. It no longer depends on `@wisp/ui` or `@wisp/tokens`, and neither changed.
2. **The one place outside the kit with CSS of its own.** ADR-0007 keeps CSS in the kit; ADR-0191 already excepted what's drawn
   over someone else's page. The exception now covers the whole extension, and nothing else. The sheet is a string because that
   overlay lives in a shadow root, and one sheet serves all three parts. `tools/check`'s `css` rule is unchanged: it doesn't see
   this sheet, so this ADR is what allows it.
3. **Copies held by a test.** `test/look.test.ts` reads `apps/native/src` and fails when a colour, an icon, an agent's mark or a
   picker's word differs from the app's.
4. **The app's pickers, as far as `browser.compose` tells.** Agents on the left, models on the right, thinking under both; Plan,
   Edits, Full auto; projects with a search. It has no other computers, plan use, stars or model hints to give, so the box says
   which computer it talks to and offers no choice of one.
5. **Above any page.** The overlay stands in the browser's top layer (`popover`), and inside the page's open dialog when there is
   one: a page's z-index, transforms and `!important` rules don't reach it, and it can be used over a dialog.

## Consequences

- The extension is about 0.1 MB unpacked.
- A change to the app's colours, those icons or those words fails the extension's test until it's copied.
- A new control here is drawn here. If the extension grows past a box, a popup and a card, a kit shared with the app's look is
  worth another ADR.

## Edge cases

- A page that hides unknown elements with `!important`, one with a transform on `html`, and one with an open modal dialog.
- A list with no room under the box or over it: it covers the box, whole and on screen.
- Cancel, then Connect: the first wait ends and wisp is asked again (`test/background.test.ts`).
- wisp isn't running: the popup says so where it says *Connected*, at the same height.
