# ADR-0222: The UI budgets blank chunk hashes before brotli, and the JS ratchets go down by the same 3.8 KB

- Status: accepted (owner, 2026-12-20: "own PR making tools/budgets.ts mask chunk hashes before brotli, ratchets
  lowered by the same offset, with an ADR")
- Date: 2026-12-20
- Source: PR #1553 failed the phone first-screen JS ratchet by 8 B with no first-screen change of its own. Changes
  ADR-0105 §4's measurement; the numbers of ADR-0194, ADR-0207, ADR-0213 and ADR-0216 move with it.

## Context

Vite names each chunk by a hash of its content and imports (`assets/[name]-[hash].js`). A change to any lazy file
renames every chunk on its import path up to the entry, and the entry names hundreds of chunks (624 hashed names on
the phone's first screen). Eight random characters compress better or worse by chance, so a rename moves the gated
brotli numbers with no byte of code changed: ADR-0216 recorded #1522 at +206 B; #1553 changed only `RunDock.tsx` (not
on the phone's first screen) and measured +130 B locally, +84 B in CI, while the 34 first-screen files were
byte-identical to main's raw and, with hashes blanked, compressed to the same 166,690 B. The phone ratchet had 76 B
to spare, so any UI PR could fail it at random: a flaky gate (D-0053: fix the cause, never retry).

## Decision

1. **`tools/budgets.ts` blanks the hashes before compressing** (`hashMask`): it collects the 8-character hash of
   every file name in `assets/` and replaces `-<hash>.` with `-00000000.` in what it brotli-compresses. Only names of
   real assets match, so code is never touched. Raw sizes are still the real files'. A chunk rename now moves no
   gated number; only code does.
2. **The ratchets go down by the same offset**, measured on main (2026-12-20) with and without the mask: desktop
   first-screen JS 179,840 → 175,874 B (−3,966), phone 170,420 → 166,498 B (−3,922), the entry 115,473 → 112,352 B,
   CSS unchanged (no hashed names in it), mermaid's core 137,124 → 136,650 B. Rounded down to 0.1 KB:
   - desktop JS **176.5 → 172.7 KB**, phone JS **166.5 → 162.7 KB** (the slack each had stays, +≤75 B of rounding);
   - mermaid's ceiling **140 → 139.5 KB**;
   - unchanged: ADR-0011's targets (initial JS 120, CSS 30.5: the entry is now 109.7 KB br), every CSS ratchet, and
     the general lazy ceiling (360 KB; elk moves 45 B).
3. The numbers earlier ADRs name for their next cuts read 3.8 KB lower with them: ADR-0213's 175.5 / 165.5 is
   171.7 / 161.7.

## Consequences

- A PR that doesn't change first-screen code can't fail a first-screen budget; a miss is real bytes, and the per-file
  bytes the summary shows are the code's.
- The numbers are no longer what the wire carries (hashes do cost ~3.9 KB br there); README says "with chunk hashes
  blanked". Hash length or naming changes in `vite.config.ts` must keep `name-<8>.ext` or update `hashMask`.
- Test: `tools/test/budgets.test.ts` — two builds that differ only in hashes measure the same, and the mask leaves
  non-asset text alone.
