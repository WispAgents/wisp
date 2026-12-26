# ADR-0259: What a finger drags follows it

- Status: accepted
- Date: 2026-12-26
- Source: owner, 2026-12-26: "add more gesture for mobile like swipes", and to look for best practices
- Extends: ADR-0229 (the same app on the phone), and brings back what ADR-0065 and `design/side-panel.md` had in the phone
  app before it

## Context

The native app on a phone heard taps, a long press and the system's Back. The app before it also had swipes, lost when its
web page went. Everything else took a button at the top of the screen, the hardest place for a thumb.

## Decision

1. **A phone's page has the list on its left and the panel on its right.** Dragging right brings the list in; dragging left on a
   task brings in the panel, on the tab it last showed (Review, Shell or Notes). Each goes back the way it came. Opening the
   shell this way brings up no keyboard.
2. **A task's row goes right, never left.** One step settles it, two pin or unpin it; in Settled and For later the one step brings
   it back. To the left it takes the list with it, so a flick that closes the list can't change a task. The words in the room it leaves say
   what letting go does, with a tick of haptics as that changes. Only distance counts: a flick does nothing by itself. Settling
   has its Undo, and one at work can't be settled.
3. **A sheet goes down** with its handle, or when its rows are pulled on past their top. A bounce after a flick doesn't count.
4. **It moves with the finger, one to one,** and what's behind dims with it. Let go, it lands on the side a scroll with that speed
   would have reached (Apple's projection, deceleration 0.998), starting at the finger's speed, with no bounce.
5. **24 points at each side of the screen are the system's**: Back on both.
6. **Every one has a twin to press**: the list's button, Show in the task's menu, the row's menu, what's dim behind a sheet. A
   row's acts are also VoiceOver and TalkBack actions.
7. **Only a finger, only on a phone's layout.** A mouse in a narrow window drags nothing.

## Edge cases

| Case | What happens | Test |
|---|---|---|
| Let go too early | it goes back | `the_list_comes_in_and_goes_back_with_the_finger`, `a_sheet_goes_down_with_the_finger` |
| Dragging right with the panel out | the panel goes, the list doesn't come | `the_panel_comes_in_from_the_right_and_goes_back_there` |
| From the screen's edge, or up and down | not ours | `the_screens_edges_and_a_scroll_are_left_alone` |
| Left on a row | the list closes, the task is as it was | `a_row_pulled_to_the_left_takes_the_list_with_it` |
| A task at work | only Pin | `one_at_work_cannot_be_settled_by_a_swipe` |
| Something that scrolls sideways under the finger (a diff) | it scrolls | Rune's `claims_drag_axis` |

## Not done

- **Pull to refresh.** Everything on the screen is live: a pull would do nothing but look busy.
- **Swiping from one task to the next.** Left and right already mean the panel and the list.

## Read for this

Apple's Human Interface Guidelines (Gestures), Android's predictive back design guide, and the `gestures` and `apple-design`
skills of [emilkowalski/skills](https://github.com/emilkowalski/skills).
