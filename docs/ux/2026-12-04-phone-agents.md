# Phone: the agent picker and Settings → Agents (2026-12-04, mocks for D-0056)

Owner ask: "Refine and redo agents pickers and settings for the mobile app, make it easier to navigate and select."
Phones only (Android M3 / iOS HIG through the kit's platform variants). Browser and desktop keep v1.

## What's wrong today (seen in mobile/web's preview, `?platform=android`)

- New task → agent: **two stacked sheets** (Task setup → Harness and model).
- Agents are a **horizontal strip**: opencode and *Set up another agent…* sit off screen.
- One sheet holds model, thinking (a slider with 11 px labels), account and browser segmented buttons.
- Settings → Agents is the desktop pane squeezed: a cut-off tab strip, an edge-to-edge search field, a paragraph per
  setting, desktop dropdowns.

## Options (`mock.html`, `all-light.png`, `all-dark.png`)

- **A (recommended): one sheet that steps in.** Vertical agent list with status (one tap picks), then *For this task*
  rows (Model, Thinking, Account, Browser) showing their value; each opens a radio list inside the same sheet with ←.
- **B: one sheet, chips and cards.** 2×2 agent cards, model chips, a 5-part thinking segmented button, *More options*.
- **Settings (with A or B):** list of agents → a page per agent (accounts, *New tasks start with*, automations);
  one row per setting with its value; the long explanation moves to the row's choice page.

## Built (owner picked A + S1–S3, 2026-12-04)

`built-picker-android.png`, `built-model-android-dark.png`, `built-settings-list-android.png`,
`built-settings-agent-android.png`, from mobile/web's preview. One difference from the mock: picking a model commits
and closes the sheet, as the desktop picker does. Thinking, Account and Browser go back to the first page.

Owner 2026-12-06 (IOS-20): picking an agent closes the sheet too, as iOS and M3 pickers return on selection. Its
*For this task* rows stay where they were: open the sheet again (the New-task title → Agent) and they sit under the
agents. The desktop's two-pane picker is a different control and keeps its behaviour.
