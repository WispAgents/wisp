# ADR-0272: A call shows pages, pictures and code, under its words

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "let's build, not all of them, but do a triage of what you think is helpful and build it so agents
  can show more stuff"; "the text that you are showing with the waves should go up to the top of the page and the blocks show
  down, so we have a lot more space"; "right now the text and waves take too much space, so maybe we need to make it smaller
  when we are showing stuff"; and no arrangement with things side by side, "because it is confusing".
- Mocks: `design/mockups/call-blocks/`
- Changes ADR-0251: what may stand on a call's screen (its point 2 left out pages and questions), and how the screen stands to
  the words (beside, over, or as a sheet, by what was shown).

## Context

An agent on a call could put links, tasks and most of an answer's blocks on the screen, but not the four things people ask to
see while they talk: the page itself, what changed on it, how the code works, and the options they are to choose from. It
described those aloud. What it did show had half the window, or a sheet: the words stayed large beside or over it, and where they
stood depended on the block.

Of twelve ideas (the mocks' README) these four came first: each is asked for on most calls, and most of it was there already.

## Decision

1. **One arrangement.** With nothing shown, the words are large in the middle, as before. With anything shown, the words and the
   line that moves are one strip at the top, 42 px: the sentence that's heard now, or yours while you say it. What's shown is
   under it, over the page's whole width (1240 px at most), and scrolls if it's taller than the room. The agent has no say in
   it, and there is no setting.
2. **A page** (`preview`, as in an answer) may stand on a call. One on your own computer opens at once; any other waits for a
   press, since opening it tells its site you're there. A page you put away stays away. It's shut when the call ends or the screen
   changes, and the call's small window has it as a line.
3. **Before and after** (`compare`): `before` and `after` may each have a `path`, a picture, in place of `items`. They lie on each
   other in one frame and you drag, or press an arrow key, to uncover either. Pictures of different shapes stand side by
   side or, on a phone, one over the other.
4. **A walk** (`walk`, new): two to eight `stops`, each a `file`, `lines`, a `title` and what to `say`. wisp reads the lines when
   the block is shown and keeps them in it, so the agent can't misquote them and it reads the same once the file changes. On
   a call each stop is spoken after the agent's own words, and its lines light up as it's heard; Back and Next
   work any time. In an answer you step through it yourself. At most 60 lines a stop.
5. **Pick one** (`question`, rich): options may have a `path` and a `note`. On a call the agent asks aloud and you say one or press
   it. A press is a message of yours, `[pressed on the screen] 2. Three plans`: it takes the floor as your voice would,
   muted or not. Two to four options, one question at a time. A helper's question and any permission stay on their own
   cards: nothing here can allow anything.
6. **`runtime.readyBlocks { id, blocks }`** makes blocks ready before their turn is over: pictures copied, a walk's lines and a
   document read. `call.pick { line, option }` is the press; it needs the call's own line, as `call.end` does.
7. **An older app or wisp** ignores what it doesn't know: a `walk` in an older app is its plain text, a `compare` with pictures its
   labels, a `question` its labels.

## Where it reaches

| Where | What's there |
| --- | --- |
| Desktop, web, iPhone, Android (one app) | all of it, on calls and in answers |
| TUI, `wisp` CLI | no calls. An answer's walk as its stops: the file and line, and what's said of it; pictures by their path; options numbered with their notes |
| A shared page (grid) | the walk as steps, both pictures side by side, the options as a list |
| An agent | `put_in_screen` on a call; the same blocks in any answer, described by `wisp_blocks` |

## Edge cases

| Case | What happens |
| --- | --- |
| The walk's file or lines aren't there, are outside the task's folders, or are an `.env` file | on a call the tool says which stop and shows nothing; in an answer the stop says it can't be read |
| You cut in while a walk is spoken | it stops where it was, lit; Next goes on by hand |
| The screen changes before a walk's turn to be spoken | it isn't spoken |
| Two presses, or a press on what's no longer there | the first counts; the second does nothing |
| Muted | a press still answers |
| The call is put on hold (ADR-0276) | its page is shut and nothing is spoken; both are there again when you're back |
| A picture that's gone or isn't one | its frame says so, the rest stays |
| A page that won't be framed or isn't up | the same words as in an answer, with Open in the browser |
| A window under 520 px tall | the same arrangement with less room round it |
| Several blocks | under each other; the first leaves the top of the next in sight |

## Not built

Pointing at a place on the page while you talk, a live run, and an error with its line (the mocks' 1b, 4 and 6). They need new
state, not only a new look.
