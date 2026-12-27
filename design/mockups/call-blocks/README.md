# Blocks on a call: what exists, what to add

> **Built (ADR-0272):** the page without pointing at it (1), before and after (5), the walk (2) and pick one (3). Two things differ
> from these pictures, as the owner asked on 2026-12-27: the words and the line that moves are always a small strip at the top with
> what's shown under it, never beside it, and on a phone there's no sheet. Pointing (1b), a run (4), an error (6) and 7 to 12 aren't built.

Proposal, 2026-12-27, read from origin/main at 44767412. No product code. Mocks: `index.html` (press through them), one PNG per block
(desktop and phone, light and dark), remade with `node shots.mjs`.

## What exists

An answer can hold 29 kinds of block. A call's `put_in_screen` takes 21 of them and `link`, six at a time, beside the words,
under them, or with the page to itself (ADR-0251, `plugins/call/core/src/screen.rs`).

| For | On a call today | In answers only |
| --- | --- | --- |
| Words | markdown, callout, doc | hero |
| Code | code, diff, files, tree, commits, graph | |
| Proof | tests, terminal, steps, checklist, stats, chart | |
| Explaining | flow, compare | |
| Seeing | image, video, map | **preview**, app |
| Going somewhere | link, task | stuff |
| Answering | | question, actions, next, blocked |

Three gaps:

1. **Nothing on a call is a live page.** ADR-0251 left pages and small apps in answers.
2. **Nearly everything is a still.** Only `task` changes by itself; a deploy put on the screen is old a second later.
3. **Nothing points.** The agent says "this line" and you say "that button", and neither can show which.

## What to add, in order

Ranked by how often a builder needs it on a call, how badly words alone do it, and how much is already built.

### 1. Live page (`preview`, on calls)

- **When:** "Can I see the signup page?" The agent has the dev server up, or knows the address, and puts the page there.
- **Point at it:** press something and say "make this bigger". The agent gets your words and what you pressed.
- **Desktop:** the page has the screen, your words run under it as subtitles; phone or desktop size, Reload, Open in Preview.
- **Phone:** the sheet, at phone width.
- **Built already:** the block, the frame, Point in Preview, and pages reaching other devices through the grid (ADR-0244).
- **Limits:** on an iPhone a page is shown as itself, without Point (ADR-0244), so there you describe it.
  Use the page or point at it: Point has to be a switch, off at first, as in Preview. The mock has it always on.

### 2. Walk (`walk`, new)

- **When:** "How does booking a class work?" Three to six stops in the code; the lines it's talking about are lit, the rest is dim.
- **Moves with the voice:** each stop carries its own sentence, so the light moves when that sentence starts. The call already knows
  how far you heard. Press a stop, or say "go back".
- **Desktop:** beside the words, stops listed under the code. **Phone:** the sheet; long lines scroll sideways.
- Later the same stops can light a part of a page, a diff or a diagram.

### 3. Pick one (`pick`, new)

- **When:** "Show me some ideas for the pricing page." Two to four options, each a picture and a line, numbered.
- **Answer either way:** say "the second one", or press it.
- **Desktop:** pictures in a column with their words beside. **Phone:** the same rows, smaller; press and hold a picture for it large.
- **Needs the owner's yes:** ADR-0251 keeps anything that answers for you off the call. This would be only for the call agent's own
  question. A permission, or a helper's question, keeps its own card.

### 4. Live run (`run`, new)

- **When:** "How's the deploy going?" Stages with their times, the last lines of the log, and it goes on by itself.
- One failing turns red with the line that failed, and the agent says so once.
- **Reads:** a GitHub Actions run, a PR's checks (both already followed by wisp), or a command a helper runs.
- **Desktop:** beside the words. **Phone:** the sheet, log cut to three lines.

### 5. Before and after (`compare`, with pictures)

- **When:** "What changed on the schedule?" Two screenshots of one page in one frame; drag across.
- `compare` holds only lists of words today. It gains a `path` on each side, so it's a small change, and answers get it too.
- **Desktop and phone:** the same, full width of the panel. Two pictures of different sizes stand side by side instead.

### 6. Error (`error`, new)

- **When:** "Why are people seeing an error?" The message, how often and since when, the line that broke, how it got there in
  your own files. Library frames are left out.
- **Desktop:** beside the words. **Phone:** the sheet. A press on a file opens it.

### Not mocked, in order

7. **Data** (`table`): rows from a query. "Who signed up today?" Desktop: a table that sorts. Phone: first column stays, the rest scrolls.
8. **Request** (`request`): one API call: method, address, status, time, what came back, folded. "What does it return for a full class?"
9. **Who calls whom** (`flow` with lanes): the sign-in dance between browser, server and Stripe. Phone: lanes become a numbered list.
10. **Data model** (`schema`): tables and how they join, a new column marked. Phone: one table at a time.
11. **Try it** (`app`, on calls): a slider for a corner or a speed, "tell me when it looks right". Safest after 1 and 3 have settled.
12. **Phone or computer screen** (`screen`): the simulator, live, while the agent taps through it. The heaviest to build.

Left out: weather, stocks, sports. Those are ChatGPT's cards, not a builder's.

## Rules for all of them

- One thing at a time is best: 1, 2 and 5 are read alone.
- The agent says the gist aloud; the block never repeats it as text.
- Everything stays in the call's conversation: a page as its address and a picture of it, a run as how it ended.
- Every new kind also works in an ordinary answer, and has a plain-text form for the TUI and older apps.

## What rivals show during a call

From their own pages, read 2026-12-27. "Not documented" isn't proof it's missing.

| | On screen while you talk | Outside calls |
| --- | --- | --- |
| [ChatGPT voice](https://openai.com/index/introducing-gpt-live/) | "rich visual cards for topics like weather, stocks, sports, and more" | charts, documents, a browser with localhost and annotations, in its [desktop app](https://learn.chatgpt.com/docs/app) |
| [Antigravity](https://antigravity.google/docs/voice-mode) | "ask the agent to show, print, or draw something, such as a table or a diagram" | [screenshots, browser recordings, interactive HTML](https://antigravity.google/docs/artifacts) |
| [Cursor / Grok Build](https://docs.grok.com/build/agents-window/agent/voice-chat) | the transcript; no visuals documented | [canvases](https://docs.grok.com/build/agents-window/agent/tools/canvas): stats, tables, charts beside the chat |
| [Claude](https://support.claude.com/en/articles/11101966-using-voice-mode) | "Not every result can be shown on screen in voice mode"; permission prompts and plan approvals show | not checked |
| [Paseo](https://paseo.sh/docs/voice) | none documented | [terminals and browser tabs in panes](https://paseo.sh/llms.txt) |

None of the pages read describes a live page you point at while talking, or code lit in step with the voice. 1 and 2 are the ones to lead with.

## Order to build

1, then 5 (both mostly reuse), then 2, 4, 3, 6. Each needs its ADR; 1 and 3 change ADR-0251.
