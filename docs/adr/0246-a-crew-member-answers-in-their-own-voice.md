# ADR-0246: A crew member answers a call as themselves, in a voice you pick

- Status: accepted
- Date: 2026-12-25
- Source: owner, 2026-12-25: "Call should be in crew member prompt also", "And possibility to select type of voice for each
  crew member". Extends ADR-0242 (a call with an agent) and ADR-0245 (calls are on by default).

## Context

A crew member's page draws a bar of its own in the prompt box, and it had no *Call*. In the crew's own box *Call* began a
call the page never showed.

## Decision

1. **`call.start {member}` calls a crew member.** The call's agent runs on their harness, in their folder, and picks up as
   them: their name, role, brief, notebook and what they are at work on. It still only talks (ADR-0242 §1).
2. **What you ask for is a job of theirs** (`crew.assign`): their model, mode, kit and folder, in their log, under their
   limit of jobs at once. It isn't a helper of the call, so it is on their page like any other.
3. **Jobs already under way on this computer are on the call from the start**, so you can ask how they go or add to one.
4. **A job that waits its turn or runs on another computer is said to be so** and leaves the call: nothing of it is heard here.
5. **The crew's own box calls from New task**, which is what that box begins.
6. **`Member.voice`** is one of the twelve in `wisp_call_api::VOICES`, or empty for the usual one (Marius). Set in *Edit*, by
   `crew.update`, `wisp.yml`, or an agent (`wisp_crew_edit`), and it goes along when a member is shared. Another word is
   refused, with the list.
7. **Only voices free for any use**: six CC0 (Kyutai's voice donations and Voice Zero) and six from VCTK (CC BY 4.0, the
   University of Edinburgh). Cosette and Jean are for non-commercial use, so they stay out.
8. **The voice loads while the agent starts.** One that can't be had (its file comes with its first sentence) gives way to
   the usual one: a call is never silent for it.

## Consequences

- The picker says how each voice sounds in words. Hearing one before you pick it needs sound out without the microphone, which
  the app has on no platform yet.
- The voices are English.
