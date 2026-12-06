# Design mode

The owner picked **B, "Review pins"** of `design/mockups/design-mode.html` (2026-12-06). The other options in the
mock (`design-mode-{a,b,c,u,entry}-{light,dark}.png`) are kept for reference. The decision and its edge cases are in
ADR-0182; this page is what it looks like and why.

## Entry

- **The head's Design** (`shell.task:head`, kit `HeadButton`). The icon is a pen nib, so it never reads as the
  Preview's monitor. While the head has room, the word Design is beside it, boxed like Ship; when the head is tight,
  only the icon shows (`design/layout.md`). Pressed while the stage is open. Undocked, it says Undocked, and pressing
  it brings that window forward.
- ⇧D, and ⌘K's *Design mode*.
- The agent's card over the reply box (`wisp_preview action=open`): its note, the path, **Open Design**, and ✕.
- A My Stuff app: *Edit in Design mode* under its card in an answer, and in its menu on My Stuff.

## The stage

The task is full screen: the list hides, the chat keeps a 400 px column on the left (drag the grip: at least 320),
and the stage takes the rest (`ViewDef.focus`).

```
┌ chat (400) ───────┬ ◀ ▶ ⟳  localhost:5173/pricing ▾   Fit ▾   ⧉ ↗ ✕ ┐
│ …                 │ Pin  Area  Draw  Shot          3 notes  Send notes │
│                   │ ┌───────────────────────────────────────────────┐ │
│ ┌ 2 notes ──────┐ │ │                 the app, scaled to fit        │ │
│ │ ① Bigger    ✕ │ │ │      ①                    ②                    │ │
│ │ ② Align     ✕ │ │ └───────────────────────────────────────────────┘ │
│ └───────────────┘ │ Console ●2   Server                               │
│ [ reply box     ] │                                                   │
└───────────────────┴───────────────────────────────────────────────────┘
```

- **Bar**: back, forward, reload, the URL bar (`localhost:<the app's port><path>`; a path, or another local address
  to attach), the size menu (Fit, desktop 1440×900, laptop 1280×800, tablet 768×1024, phone 390×844, Custom…,
  Rotate), Undock (or Dock in its own window), Open in browser, Close.
- **Tools**: Pin (an element), Area (a dragged box), Draw (strokes), Shot (the page). Each makes a numbered note
  with a field for its words. Enter keeps it; Esc drops an empty one.
- **Pins**: red while a draft, accent once sent, green once the agent has answered (a later turn ended). *Clear
  done* removes the green ones. The notes badge counts what isn't done.
- **Console**: the page's console, errors and failed requests, with an error badge, *Errors only* and *Clear*. The
  **Server** tab is the dev server's own terminal.
- **Nothing running**: the stage offers the folder's guessed command, a field for another one, or the port of a
  server already running.

## Sending

Notes go as one round, numbered as on the page:

- with the next message from the reply box: the tray over it lists the drafts; or
- alone, with Send notes.

Each note carries its screenshot (`design-<n>.png`), selector, markup and styles. In the chat, the sent message
shows the notes as cards, the same as comments on lines do.

## Themes and sizes

Kit tokens only: the stage, pins and console follow light and dark. Not on a phone: the head's Design isn't
offered there.
