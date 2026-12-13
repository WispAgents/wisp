# ADR-0218: Your own keyboard shortcuts, with clashes settled by Override or Discard

- Status: accepted
- Date: 2026-12-13
- Source: owner, 2026-12-13: "shortcut setting page css issue + i want user able to set his shortcut make sure we have
  conflicts detection with discard and override similar to any other software".

## Context

Settings → Keyboard shortcuts listed a hand-written copy of the keys (v1's `?` dialog) as bare boxes: its rows had no
side padding inside the group's card and the labels pushed the keys off its edge. The list could also drift from what
the keys really do, because the real ones are each plugin's `ShortcutDef`s in the shell's registry. Nothing let a
person change a key.

## Decision

1. **The person's keys are one device setting, `shell.keys`**: `{ 'plugin:id': combo }`, with `''` for a shortcut
   whose key was taken by Override. It is kept on this device, as the keys a keyboard has are this device's (the
   theme's pattern, `scope: 'device'`). A plugin's own default is never changed; an override on its default is
   dropped rather than kept as a copy.
2. **The shell applies them in one place** (`keys.ts` `rebind`): the page's key dispatch and the `?` sheet read the
   shortcuts with the overrides applied. A rebound shortcut is the person's choice, so a user plugin's shortcut may
   take a key wisp uses (`allowed`). A rebound `'always'` shortcut on a key with no ⌘, Ctrl or ⌥ becomes `'idle'`: it
   would otherwise fire as a letter in every text box.
3. **`ShellContext.keymap`** (additive): `defaults` (the registry's list), `overrides` and `set`. Settings reads and
   writes through it; it is the same API a user's settings plugin gets.
4. **The pane lists the real shortcuts**, by group and label (N and ⌘L are both *New task*), each key a kit
   `KeyRecorder`: pressed, it records the next key with its modifiers (Esc or leaving it cancels; a modifier alone
   waits). A key another shortcut has is a **clash**, shown under the row (`KeyClash`): **Override** moves the key here
   and leaves the other without one ("Not set", which can be recorded again); **Discard** changes nothing. Clashes are
   compared as this computer reads keys (`canonical`: Ctrl+K and ⌘K are one off a Mac). A changed key is marked and
   its row gets **Reset**; a reset onto a key that was since given away asks the same Override / Discard. **Reset
   all** clears the setting. The prompt and reply boxes' own keys, and the desktop app's ⌃⇥, are listed after as they
   are: they can't change.

## Consequences

- One source of truth: what Settings shows is what the keys do, including a user plugin's shortcuts.
- Shortcut hints drawn elsewhere as fixed text (a palette row's `kbd`, a button's hint) still show the default until
  each reads the keymap; a follow-up.
- Keys the browser keeps for itself (⌘W, ⌘T, ⌘Q) can be recorded only where the browser hands them to the page.
- Places it reaches (ADR-0040): every frontend that runs the shell (browser, desktop); the phone apps hide this pane,
  as before.
