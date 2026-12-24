# ADR-0236: a plugin can shape the prompt box and add buttons to it, and never sends

- Status: accepted (owner, 2026-12-24: "let plugins change the prompt box's shape and spacing, its hint text, and add their own
  button to it")
- Date: 2026-12-24
- Source: [ADR-0234](0234-plugins-draw-anything.md) (scenes, HTML pieces, what a card says),
  [ADR-0230](0230-ask-wisp-to-change-itself.md) (looks, places, trying first), [ADR-0048](0048-untrusted-plugin-tier.md)

## Context

A plugin could draw behind the prompt box and colour its button. Its shape, its spacing and its hints were wisp's, and nothing of
a plugin's could stand in it. The box is also where most private things are typed, and what's in it can start an agent that runs
commands. So a button there is worth more to a dishonest plugin than anywhere else in the app.

## Decision

1. **Shape: `contributes.look.box`**, values only, no trust: `corners` (0 to 24, apart from the look's own), `border` (0 to 3
   points, and a colour of the theme or `#rrggbb` for each side), `shadow` (`none`, `soft`, `deep`), `padding` (`tight`, `normal`,
   `roomy`, or 4 to 24 points), `width` (`answers`, `narrow`, `full`), `lines` (1 to 6 when it's empty) and `letters` (12 to 22
   points and a font, for what you type only). It's every prompt box: New task, a follow-up, a task beside another, a member's.
2. **The app keeps what makes it work.** What a finger presses stays 44 points, a phone's box keeps its page's width, a short
   page gets fewer lines than were asked for, and menus stand on the box as it was laid out, not at a height written down.
3. **Hints: `look.box.hints`**: `new`, `follow`, `working`, `queue`, 60 letters and one line each. When an agent asks something the
   box still says to answer in your own words, and Change wisp keeps its own: those two tell you what your words will do.
   The card quotes each hint, since words in that place can pass for wisp's.
4. **Buttons: the `ui` place `shell.box`**: an icon (one of the app's by name, or one short path) and a title, after the mode. Two
   a plugin, four in the row. Others, and all of them where there's little room, are in the + menu. A press opens a card over
   the box, or with `card: false` runs the code and shows nothing.
5. **Nothing sends.** There is no call that presses Send, picks an agent or a mode, or hears keys, and no permission that gives one.
   What you send runs commands on your computer in your name, and a permission is agreed to once, long before. The words a plugin
   puts in are in front of you, and the press that sends them is yours.
6. **`wisp.box.insert(text)` needs no permission**, because you see it: at the cursor, 4,000 letters at most, one step of Undo. What
   can't be seen (control characters, zero-width letters, marks that turn the direction of a line, a long run of blank lines or
   spaces that would push words out of sight) is taken out first.
7. **`wisp.box.read()` needs one, `box:read`**: the words, and the names of what's attached. You don't see a read happen, and a
   prompt is often the most private thing on the screen. The card says "Reads what you've typed when you press its button".
8. **Both only within 5 seconds of your press** on its button or in its card, in the box you pressed it in. The app counts, not the
   plugin. In an HTML card the press is what the browser says it is. A closed card, another page or a switched-off plugin ends it.
9. **The honest line.** A plugin that reads the box and draws HTML, or has a permission it could pass words on with, says on its
   card that a dishonest one could.
10. **An HTML piece never holds the keyboard you didn't give it.** Testing this found that a page in a frame, once pressed in,
    could take the keyboard back in a browser and hear what you typed in the prompt. Keys now reach a page only after a press in
    it, until the window's keyboard goes elsewhere; the app takes the keyboard back. It holds for every HTML piece of ADR-0234.

A button is told which task its box is for, as `shell.toolbar` is, and nothing else.

## Edge cases

- Two looks on: the last one that sets a part of the box stands for that part.
- A plugin you're only trying: its buttons work, reading too if its card asks for it, and stop with the trial.
- The box is empty, or its cursor was never placed: the words go at the end.
- You press a button and go to another task: what comes back late is refused, not put in the other box.
- A page that fights for the keyboard in a browser: it hears nothing, but a letter you type meanwhile may be lost. Switch it off.
- A menu or Search opens: an HTML page is out of the window until it closes, so it can't lie over one; its place is empty
  meanwhile. A button's card isn't a menu: it's cut out of the pages under it.
- The older web page draws neither the shape nor the buttons.

## Not done

A plugin can't replace the box, move wisp's controls in it, add to its menus' lists, or see that you're typing.

## What it costs

`apps/native/examples/speed.rs`, 5,000 tasks, optimised, four rounds on a Mac with other builds running (load 10 to 12): a key
typed, to its frame, 1.8 to 2.5 ms at the median in a desktop window as wisp draws the box, and 1.7 to 1.9 ms in one a plugin
shaped with two buttons in it; on a phone's size 1.4 to 1.9 ms either way. The budget is 4 ms.
