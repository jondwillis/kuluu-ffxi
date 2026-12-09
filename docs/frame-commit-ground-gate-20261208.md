# Frame-commit ground gate: static research

Owner Bead: `kuluu-next-0cy.16` (parent `kuluu-next-0cy`). Family: movement.
Author: implement-cc-0cy, 2026-12-08. Static research plus a Kuluu headless probe.
The paired observation that motivated it is case F in `docs/movement-wall-paired-observations-survey-a0a0-w65-20261204.json`.

## Sources

- Reference pin `reference/xi-on-anything`, game `30261102_0`.
- Generated C and disassembly of the actor frame `0x100a4ed0`, read as evidence only. No code was copied.
- Probe chain: `0x10182aa0`, `0x1016a860`, `0x1016b110`. Depth setter `0x10182a80`, called from `0x1018c970`.
- Kuluu DAT `30261102_0`, zone 232.

## Observable rule

Coordinates use Kuluu contact space: y is up.

1. The actor frame resolves the horizontal move, the fall step, and the vertical move, as `docs/convex-wall-contact-research-20261202.md` records.
2. It then probes a vertical segment through the resolved feet. The segment runs from 0.5 over the feet to 40 under them.
3. If no collision face crosses the segment, the frame is not committed.
   The actor keeps its frame-start position, and its fall speed returns to 0.
4. The probe uses the same contact cells and cell reach as the contact query, centered on the feet.
   It skips the same suppressed sections.
5. An object counts only when its vertical bounds overlap the segment, without the 0.5 margin of the contact query.
6. Every face counts, whatever its contact flag. Only a face seen edge-on from above is skipped.
7. A point outside the contact grid has no ground.

Zone 42 and zones 185-188 use per-zone depths from reference tables. Kuluu does not model them yet.
A second probe value (0.4, with zone overrides) only clears a floor attribute. It does not affect the commit.

## Kuluu check

- At (51.8, -93.84) in zone 232, no face lies under the start at any height. At x 53.5 a floor at height 12 exists.
  This agrees with case F: the reference is frozen at x 51.8 and 52.5, and walks at x 53.5.
- With the gate, a headless Kuluu walk of case F (W for 4 s) stays at (51.8, -93.84, -12.0).
- The gate does not change the Yorcia Weald runs A, P, Q, and K.

## Open questions

- A paired re-trial of case F must confirm the Kuluu result in the running client.
- Per-zone depths for zone 42 and zones 185-188 need a survey before Kuluu models them.
