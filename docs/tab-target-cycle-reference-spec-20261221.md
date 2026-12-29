# Tab target cycle: reference rule (kuluu-next-nhp9)

Observable specification for the Tab and Shift+Tab target cycle of the pinned reference.
Written 2026-12-21 by implement-3471-w237 before the Kuluu change.

## Identity and sources

- Reference: `reference/xi-on-anything` generated tree for FFXiMain build 2026-11-02, game 30261102_0.
- Source: read of the generated C as evidence only. No generated code is copied into Kuluu.
- The addresses in `host/addons/game.c` come from an older image. On this build the target object
  pointer is `[0x10579924]` and SetTarget is `f_10159110`. Both were found from the `XI_P_SET_TARGET` byte pattern.
- Live confirmation: the paired trial in the Bead notes and `artifacts/implement-3471-w237/`.

## Input

- Tab (DIK 0x0F) and numpad 0 run the forward step. Shift+Tab runs the backward step.
  Input dispatch: `f_10159bc0`, `f_10159dc0`, step handler `f_1015a270` (funcs_025.c).
- No target is stored as a cycle list. Each press works only from the current target and the camera of that frame.
  There is no idle timer. The Kuluu 2 s idle reset has no reference counterpart.

## Candidates (`f_10083430`)

- Every actor kind passes in the default mode: players, NPCs, mobs, pets and party members.
- Rejected: the player, the current target, untargetable or hidden actors, and actors with no loaded model.
- A dead actor is rejected only when an unnamed render flag is set, or for an opposing PvP player.
  This build was not observed with a dead candidate.
- `/ignorepet` and `/ignoretrust` narrow the set. They are outside this specification.

## First press (no valid target, `f_10083620`)

- Pick the actor nearest to the player, 3D distance below 50 yalms (squared distance below 2500).
- The actor must be in the player's front half-space, measured along the player heading.
  The test is inclusive at 90 degrees. On the player's own spot or at exactly 90 degrees, rounding decides
  (`docs/nearest-target-boundary-and-tie-reference-observations-implement-d433-w36-20261225.json`, kuluu-next-p8spi).
- This is the same pick as Enter with no target. Kuluu already matches it (`nearest.rs`, `Candidates::Everyone`).

## Later presses (`f_10083d00` forward, `f_10083b40` backward)

- Candidates must be below 50 yalms from the camera eye, 3D, and drawn by the reference.
  The reference draws actors past the right screen edge out to the camera plane, but not past the left edge.
  The live trial corrected the static reading here, which found no view test.
- Each actor has a screen key `k = focal * x_view / max(|z_view|, 1)`, with x and z in camera view space.
  The static reading found a mirrored depth for an actor behind the camera. Live, no such actor joined the ring.
  `focal` is the zoom focal length: 350 by default, 242 to 900 with zoom.
- Forward picks the actor with the smallest key above the current target's key. Backward picks the largest key below it.
  The comparisons are strict. A step is accepted only when the key gap is below 3600.
- Forward from the screen-right end: the step walks backward from the current target until no step remains.
  It takes the last actor reached, the left end of the reachable chain. Backward wraps the same way to the right end.
- If neither direction finds an actor, the first-press rule picks again.

## Consequences to check live

- An actor to the side of the camera can be in the ring. Live: off screen right, yes; off screen left or behind, no.
- An actor more than 50 yalms from the camera eye is out of the ring, even when the player is nearer.
- Two actors with the same key never step to each other.
  Exception in the pinned host: it keeps extra precision, so actors on one spot can step to each other and the wrap never ends
  (static reading, kuluu-next-zfiw). Kuluu must not reproduce this.
- The ring order is left to right on screen, not nearest first.

## Uncertainty

- Some reject flags were not named: actor fields `+0x8c`, `+0xb2`, `+0xc0` and bit 0x8 of `+0x88`,
  and entity render flag bits. Kuluu keeps its targetable and not-dead filter for them.
- Forward is right and backward is left by the view-space sign. The live trial checks this.

## Comparison checks after implementation

- Same staged scene in both clients. From no target, Tab five times, about 1 s apart. Then Shift+Tab five times.
- Exact match of the selected actor id sequence. Read the reference from its Target window.

## Live trial (2026-12-21, implement-3471-w237)

Shared server, West Ronfaure (zone 100). Surveyref (reference) and Surveynat (Kuluu) stood together at
`!pos -432 -50.2 368`, heading 64 (facing south). Both eyes were 4 yalms behind the feet at the same pitch.
Forest Hares were pinned with `NO_MOVE` and unkillable. Other actors stayed where they spawned.
Evidence: `artifacts/implement-3471-w237/tab-ring-live/`. Kuluu build `142730eee` (before the fix below).

Reference ring, left to right: hare 17186880, hare 17186876, Surveynat, Aaveleon, Signpost,
hare 17186877, hare 17186878. Tab walked it left to right and wrapped from 17186878 to 17186880.
Shift+Tab walked the same ring right to left. The first press from no target took hare 17186876.

- Hare 17186878 stood 10 yalms right of the player, at the player's depth, off the screen edge. It was in the ring.
  Moved 2 yalms behind the player, still in front of the eye, it stayed in the ring.
  Moved 10 yalms left of the player, off the left edge, it left the ring (run 4).
  This matches the asymmetric cull window that `nearest.rs` already models for the nearest picks.
- Hare 17186879 (6 yalms behind the eye) and Orcish Grappler 17186887 (5 behind) were never selected.
- Hare 17186881, 47 yalms ahead of the player and 51 from the eye, was never selected.
- The first press skipped Surveynat, which stood on the player's spot, and took the nearest actor ahead.

Kuluu at `142730eee` included the two actors behind the camera and took Surveyref on the first press.
A build that only dropped actors behind the camera matched runs 1 to 3 press for press (run 3, 17 presses).
It kept the off-screen-left hare in run 4, so the final rule uses the drawn test.
Hare 17186880, about 43 degrees left of the view axis, was in the ring in both clients.

The drawn test depends on the camera focal. Match it before a paired run (`pair_drive.py preflight`).
At Kuluu focal 350 against reference focal 242, Kuluu's narrower view dropped hare 17186880 (run 5).
With both at focal 242, the final build matched every press:

- Run 6: hare 17186878 off screen left. 15 presses (Tab 8, Shift+Tab 7). Neither client selected it.
- Run 7: hare 17186878 off screen right at `(-442, 368)`. 16 presses (Tab 9, Shift+Tab 7). Both selected it.
- Roaming Scarab Beetle 17186885 and Ding Bats 17186889 entered the view and joined both rings at the same place.

On an exact distance tie the first press takes the smaller camera depth, then the draw-list order.
The actor kind is not compared (same record as the angle test).
