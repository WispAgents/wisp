# ADR-0284: files are tabs, and a tab dragged to an edge splits the panel

- Status: accepted (owner, 2026-12-27: the side panel should be "more flexible, better than any competitors, I can open files for
  example"; then, of three mocks: "Tabs but I can drag and drop tabs to split view if needed")
- Date: 2026-12-27
- Mocks: `design/mockups/side-panel.html` (`tabs`, `split`)
- Touches: [ADR-0225](0225-the-side-panels-review-page.md) (a file opened over Review),
  [ADR-0241](0241-a-side-discussion-is-no-helper-and-the-panel-takes-more-tabs.md) (the + and the further tabs)

## Context

A file opened inside Review, one at a time: the next one took its place, and you had to save or leave it first. The only way to
a file you couldn't name was its words. Review, Preview, Shell, Notes and Resources always had the bar, which left no room for
more. Reading a file while its tests ran in the shell meant going from one tab to the other.

Claude Desktop puts its panes in any layout and edits files; Orca nests splits of any kind of tab and keeps them for each
worktree (their own docs, 2026-12-27).

## Decision

1. **Each file is a tab of its own** (`Tab::File`), up to 39 for a task. It is named by its file, with its folder when two have
   the same name, and has a dot while it isn't saved. Every way in goes there: a path in an answer, *Read or edit it here*, the
   finder, *Go to where it's declared*. Closing one with changes asks; ⌘W closes it while the caret is in it.
2. **A Files tab** (`Tab::Files`) lists the task's folder, opened where the task changed something, with the lines it added and took
   out, and a dot on the file its agent is in.
3. **The + is a finder.** It has the files the task changed, then what else can stand there (Files, Shell, Preview, Side
   discussion, Notes, Resources); typing finds any file by its name or its words. Notes and Resources left the bar: they're
   there once opened, and go by their ×. On a phone the + stays the system's menu, and Notes and Resources stay in the bar.
4. **A tab dragged to an edge of the panel (its outer 30%) gets a half of its own**, below, above, or to a side where both halves have 320 px. Each half
   has its own tabs and its own +. A tab goes to the other half by dragging it there, and among the tabs by dragging it
   along them; a half whose last tab goes, goes too. The middle of an undivided panel does nothing, so a drag can be given up. A
   right click on a tab offers the same without dragging.
5. **Two halves, no more.** The panel is about 600 px wide: a third would show nothing whole.
6. **One half is the one you're in.** `panel.tab` is what it shows, as before, so what acts on "the open tab" is unchanged; `Split`
   has what the other shows. What asks whether something is on the screen asks `in_sight`, which looks at both. Two files or two
   shells can be seen at once. Previews go together, and so do pinned apps: the app keeps one live page of each.
7. **A task keeps its layout**: its files, the order of its tabs and its halves, in this window's own file (`panels`, `more`), never on
   the wisp. A task without a layout shows what the panel was on, as it did.
8. **An open file follows its task.** When the task changes something, the files you haven't touched are read again; one you have
   keeps your words, and saving it says it changed since.

## Where it reaches

The app on macOS, Windows, Linux and in a browser. Phones get the file tabs, Files and the finder, one page at a time. The wisp has
nothing new: `worktrees.files`, `source`, `save` and `grep` were there.

## Alternatives

- **A bench that fills the window**, with a column for the tree: offered as a mock; the owner chose tabs that split.
- **Panes in any tree, as Orca has**: more to arrange than there is room to show beside a conversation.

## Consequences

- An older app reads `more` without the files and leaves `panels` alone.
- Closing a further shell or preview goes to the tab beside it, no longer to the first of its kind.
