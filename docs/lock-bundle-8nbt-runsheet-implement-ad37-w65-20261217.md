# Run sheet: 8nbt in one local-server hold (implement-ad37-w65, 2026-12-17)

File-only. Nothing here was run. No client, server, lease or lock was used.
Label for every result: `synthetic provider (not LSB-produced behaviour)`. The coordinator scores rows. The runner writes
`docs/lock-bundle-8nbt-paired-observations-<actor>-<date>.json` and comments on the owner Beads. Close nothing on a run.

Method source, unchanged: the [r18 sheet](lock-bundle-survey-131d-r18-runsheet-8nbt-20261205.md) sections "Clock rules", "Before the hold", "Camera call", "Scoring steps" and "Cleanup".
This sheet replaces the leg order of [the w256 sheet](lock-8nbt-3dac-runsheet-survey-131d-w256-20261206.md) Part A and Part A2 and drops the legs that earlier holds settled.
The bundle has 0 open census gaps and 13 member Beads. Currency check below is against main `d2e00680b`.

## Currency (2026-12-17)

| Item | Now |
| --- | --- |
| `kuluu-next-vjdu` (Mhaura sign stays on knot) and `kuluu-next-fk50.110` | CLOSED. The Mhaura 12:00 and 16:00 re-run (leg M1) is runnable. |
| `kuluu-next-fk50.98`, `kuluu-next-fk50.68`, `kuluu-next-f6s0.27.7.12` | CLOSED. Leg C1 (event 823 clock hold) is already scored matched: do not rerun. |
| `kuluu-next-7m8.22` | OPEN, implementation (one environment resolver, weather table 2). Gates the weather-table-2 legs (A4, W2, A5, W3). They are out of this hold. |
| `kuluu-next-dwfc.8.6` | OPEN. `zone_clouds.rs` still advances UV at `RETAIL_FPS` (30), the traced reference rate is 60. Fix not landed; three rows already `different`. Out of this hold until the fix lands. |
| `kuluu-next-5idj` (Kuluu enabled-light readback) | OPEN. The lamp-count leg has a reference half only. |
| `kuluu-next-45l.7` (N San d'Oria dim lit glass) | OPEN. Leg L1 re-checks it after any fix. |

## Member classification

| Member | Class | Reason and next check |
| --- | --- | --- |
| `kuluu-next-45l.1` lamps San d'Oria | trial, leg L1 | Dusk window paired once (w334, timing matched, glass dim, 45l.7). Dawn window and South San d'Oria not observed. |
| `kuluu-next-fk50.39` fog and model light | trial, leg L2 (reference half) | Clipping Plane fog scale, per-area fog and the light caps are in w22 and w334. Remaining: lamp count Kuluu half. Needs 5idj, so the Kuluu half stays `unpaired`; the reference half is already known. Do not spend hold time on a reference-only rerun. |
| `kuluu-next-fk50.15.1` clock props | trial, legs M1 (and A1 optional) | A1 Lower Jeuno matched by appearance (w383). A2 Mhaura 08:00 paired; 12:00 and 16:00 need the post-vjdu re-run. A3 Valkurm `qm2` is invisible in both (state only, no row to score). |
| `kuluu-next-fk50.15.5` sun and moon light swap | trial, legs S1, S2, MW | Selbina 05:57 to 06:03 and 17:57 to 18:03 light trajectory; moon tint by weekday (Fire, Earth, Wind, Water, Ice open). |
| `kuluu-next-fk50.15.2` full day sky cycle | trial, leg SW | Selbina half-hour sky sweep. Reuses the S1 and S2 windows inside it. |
| `kuluu-next-f6s0.61` Valkurm surf | trial, leg V1 | Phase-matched c403 stationary shore at one fixed clock, player camera. Kuluu surf code is unlanded on main (notes cite docs-only commits), so the Kuluu half is a pre-fix confirmation; score only if motion is within tolerance. |
| `kuluu-next-dwfc.4.4` La Theine spray sway | trial, leg T1 | Poses from `scripts/emitter_sightlines.py` (r13 note). Kuluu census must report the newest element: if it still reports an older head, record `unpaired` for sway. |
| `kuluu-next-dwfc.8.6` cloud UV drift | not trialable in this bundle | Acceptance already measured three times (recorded ratio about 0.32 to 0.41). Needs the 30 to 60 time-base fix first. Next check: after the fix, run r18 leg 2 at `!pos 480 69 235 102`, clear then clouds weather. |
| `kuluu-next-7m8.22` environment resolver | not trialable in this bundle | Refactor with unit and frame checks. Next check: the three-zone, two-hour unchanged-frame check in the Bead note. Its weather table 2 legs (w256 A4, W2, A5, W3) follow it. |
| `kuluu-next-dwfc.5.12` eased tracks | not trialable in this bundle | Landed only for position and UV tracks (d9df37468, fk50.118). Colour, alpha and scale appliers (0x2D alpha, 0x27 and 0x2A) still sample linear. Implement, then cast Protect or Shell for the paired check in the effects bundle (`kuluu-next-3dac` recipe). |
| `kuluu-next-dwfc.5.7` 0x4E/0x4F point lists | not trialable in this bundle | Parsed but not applied; implementation first, then the Qufim and Yahse generator trial. |
| `kuluu-next-vxne.6` Config graphics binding | not trialable in this bundle | Clipping Plane row and Lower Jeuno Models row are scored matched (00a0c2740, e3343333c). The rest is children `.6.x` (Models draw-set order, `vxne.15`) on an instrumented model-draw reference, not a clock hold. |
| `kuluu-next-fk50.101` sun flare | not trialable in this bundle | Rows paired through w409. The one open difference is `kuluu-next-fk50.101.1` (horizon gate) and `kuluu-next-fk50.94` (top glow). Next check: S2 below also reads the 18:00 glare; no extra leg. |

No member is already settled enough to carry a `Ready to close:` line. The Beads need the runs or the fixes above.

## Hold

Server: one local slot, `--why time`. Acquire (after the build, with the pair reserved):

    export BEADS_ACTOR=<actor>
    python3 scripts/synthetic_provider.py local any lock acquire --why time --ttl 4h --note kuluu-next-8nbt

Then r18 "Before the hold" steps 5 to 8 (creds, `chars-before`, launches). Both clients with `--timing`. Launch 1 only: pinned baseline reference and Kuluu `--graphics-profile saved --menu-profile baseline`. No draw-log launch is needed.
Release: `local N lock release`, then `lease.py release --all`, then `host_capacity.py release`.

Clock: forward only, absolute `!addtime`. Use the r18 helper for each target T (one Vana hour 144 s, one day 3456 s), hop zones after each `!addtime` (`!pos <x y z> <zone>`), read `!time` on both sides. Camera call from the r18 sheet after every zone-in.

## Legs, in run order (zone and clock ordered)

| Leg | Day, clock | Zone and pose | Member | Inputs on both clients | Captures | Deciding state and score |
| --- | --- | --- | --- | --- | --- | --- |
| T1 | D0 T=11, `!setweather 1` | 102 La Theine. wta4: `!pos 372.26 52.62 296.39 102 113`, `camera_view.py ... --pitch -0.019 --look-rot 113 --distance 4`. Then wta3 `!pos 375.79 59.58 298.82 102 145`, wta2 `!pos 369.67 68.2 306.92 102 12` | dwfc.4.4 | zone-in, camera call, wait 5 s | `capture` 10 s at 2 fps per pose, lossless key-drive PNG | census `first_particle_local` newest element, count (reference 16, Kuluu 8 at w81); sway at 7 Hz. Rows: La Theine spray density and sway |
| V1 | D0 T=12 (same day, no `!addtime`), weather 1 | 103 Valkurm. mov2 c403 eye (-724.827,-9.60012,210.038), target (-742.738,-13.6,214.774) | f6s0.61 | `!pos` to the beach, camera call from the c403 yaw and pitch | `windows` burst 60 s at 2 fps, then 1800-tick cycle | surf, beach edge and distant surface regions from `artifacts/survey-84df-valkurm-motion/water-and-control-regions.json`; changed-pixel fraction after RGB drift removal (reference 84.6, Kuluu 0.2). Row: Valkurm surf motion |
| L1 | D0 T=17.2 lead 60 to 19.3, weather 1 | 231 N San d'Oria `!pos 152.1 -0.2 -16.9 231`, pitch 0.25, look-rot 64. Then S San d'Oria 230 with a lamp-framing pose probed in the hold | 45l.1 | clock to 17.2, capture through 19.3 | `capture` 2 fps per window, lamp crop | `entities[id=<lamp>].anim` compare; crop luminance, halo; separate rows for lit state and lit glass (45l.7) |
| L1b | D1 T=5.7 lead 60 to 7.8 (jump under one day), weather 1 | 231, same pose | 45l.1 | same | same | dawn switch-off timing |
| M1 | D1 T=11.8, then T=15.8 (same day), weather 1 | 249 Mhaura `!gotoid 17797183`, pitch 0.1 toward the NPC | fk50.15.1 | lead 60 per boundary | `capture` 20 s at 2 fps per boundary | `compare --path 'entities[id=17797183].anim' --require-match`; sign face per sub (blue tiles at 12:00 and 16:00 on both). Rows: Mhaura sign flips |
| S1, S2, SW | D2, T=0 to 23.5 by 0.5 with T=5.8 lead 50 and T=17.8 lead 50 inserted, weather 0 (S1, S2 weather 1) | 248 Selbina `!pos 46 1.04 -47.5 248`, pitch 0.3 to 0.45, look-rot 128 | fk50.15.5, fk50.15.2 | clock steps; sweep one frame per step | S1, S2 `capture` 40 s at 30 fps; SW 1 frame per step (50 frames) | reference scene light by `xi.memory` per r18 S6; sky-band mean RGB per step; Kuluu scene-light direction. Rows: dawn and dusk light swap, sky colour per hour |
| MW | D3 to D10, T=3.83, one `!addtime` step of 3456 s each, weather 0 | 248 Selbina, pitch 0.45, look-rot 128 | fk50.15.5 | whole-day steps (known to drop the reference: run last, relaunch it if dropped) | 3 frames at 2 fps per step | inner 40 percent of moon disc mean RGB per weekday; compare hue order and channel ratios within 0.88 to 1.08. Rows: moon tint by weekday |

Skip L2 (lamp count at T=21.9, 231): Kuluu half needs `kuluu-next-5idj`. Add it as `unpaired` only if 5idj has landed before the hold.
Per-leg checks: `!time` readback, camera sign probe once at the first pose, `config.shadows` once, `pair_drive.py capture` frames.
Hold time about 3 hours. Stop at the first fixture failure and record it, as earlier holds did.

## Checker

    python3 scripts/runsheet_check.py docs/lock-bundle-8nbt-runsheet-implement-ad37-w65-20261217.md kuluu-next-8nbt
