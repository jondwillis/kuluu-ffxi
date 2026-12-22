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
- This is the same pick as Enter with no target. Kuluu already matches it (`nearest.rs`, `Candidates::Everyone`).

## Later presses (`f_10083d00` forward, `f_10083b40` backward)

- Candidates must be below 50 yalms from the camera eye, 3D. There is no view cone and no on-screen test.
- Each actor has a screen key `k = focal * x_view / max(|z_view|, 1)`, with x and z in camera view space.
  An actor behind the camera has its depth mirrored, so it gets a key as if it stood in front.
  `focal` is the zoom focal length: 350 by default, 242 to 900 with zoom.
- Forward picks the actor with the smallest key above the current target's key. Backward picks the largest key below it.
  The comparisons are strict. A step is accepted only when the key gap is below 3600.
- Forward from the screen-right end: the step walks backward from the current target until no step remains.
  It takes the last actor reached, the left end of the reachable chain. Backward wraps the same way to the right end.
- If neither direction finds an actor, the first-press rule picks again.

## Consequences to check live

- An actor to the side or behind the camera can be in the ring.
- An actor more than 50 yalms from the camera eye is out of the ring, even when the player is nearer.
- Two actors with the same key never step to each other.
- The ring order is left to right on screen, not nearest first.

## Uncertainty

- Some reject flags were not named: actor fields `+0x8c`, `+0xb2`, `+0xc0` and bit 0x8 of `+0x88`,
  and entity render flag bits. Kuluu keeps its targetable and not-dead filter for them.
- Forward is right and backward is left by the view-space sign. The live trial checks this.

## Comparison checks after implementation

- Same staged scene in both clients. From no target, Tab five times, about 1 s apart. Then Shift+Tab five times.
- Exact match of the selected actor id sequence. Read the reference from its Target window.
