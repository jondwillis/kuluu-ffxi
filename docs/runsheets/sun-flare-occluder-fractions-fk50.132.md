# Sun flare box: 25/50/100 percent occluder fractions (Selbina)

Author: survey-131d-w406, 2026-12-08. File-only preparation. No client, server or lease was used.
Bead: `kuluu-next-fk50.132`. Gap owner: `kuluu-next-fk50.101`. Prior attempt: `docs/sun-flare-residual3-paired-observations-survey-131d-w403-20261208.json`.
Lines marked `unchecked` were not seen live. Note the result in the first minutes.

## 0. Method change

Neither client reports the depth-tested box fraction, and a fixed-time pose is not available (the Vana clock cannot be held outside cutscenes; w403 saw about 0.1 rad of altitude per 40 s).
So pair on the measured fraction, not on the time:

1. Read the box and sun from state at the moment of each capture (`sun_glare_box.py read`). Both clients expose it: reference `reference_readback.py --sun-box`, Kuluu `sun_screen` field `box_px`.
2. Measure the hidden share from the captured frame with `scripts/sun_box_occlusion.py capture DIR`. With sky, ridge and sea patches it counts box pixels nearer to a ridge or sea colour than to the sky colour, using colours sampled per frame. Without occluder patches it falls back to a luma margin. Off-frame box area counts as hidden.
3. Keep frames whose fraction lies within 0.05 of 0.25, 0.5 and 1.0 on each side. Compare those frames on flare and glare brightness (row c, d, l of the research table).

The tool is unit tested (`python3 scripts/test_sun_box_occlusion.py`). It reproduced the w407 live fractions (survey-131d-w407, frames r2_20/22/23/42/50) within 0.03.

## 1. Why a horizontal edge

w403 found yaw steps in about 65 px jumps in the reference (arrow frames), while pitch is continuous on both clients (`camera_view.py` closed loop).
The box is 80x45 px at 1280x720, so a 65 px yaw jump skips the whole box width but pitch can land the edge anywhere in its 45 px height.
Use a horizontal edge: the skyline of the western ridge or the sea horizon line. Slide it up through the box by changing pitch only. Hidden share steps by 1/45 per pixel (0.25 = edge 11 px above the box bottom).

## 2. Pose

Sun altitude is alt = (18 - hour) x 15 degrees, due west (look-rot 128). The ridge reaches the sun only at altitude under 0.15 rad (8.6 degrees), so the window is Vana 17:25 to 18:00. At 25x that is about 85 s of real time, so prepare the pose before it.

| Step | Both clients |
|---|---|
| Zone | Selbina 248, `!pos 44.5 1.04 -44.5` |
| Time | `!addtime N` so the Vana clock is about 17:00, then zone hop through 103 so both clients read it (w403 method) |
| Heading | `camera_view.py` look-rot 128, standoff 3 on both (reference standoff must be 3 after any pitch change) |
| Pitch | Start at about -0.05 (camera slightly low so the horizon is near mid-frame), then step by 0.01 per move |
| Readback | `pair_state.py` path `sun_screen` on both, each step. Stop when sun y is within 60 px of the 720 row frame centre and `on_screen` is true |

Sun y moves with time, so the sweep is closed loop: after each pitch step read `sun_screen`, run `sun_glare_box.py read`, capture, measure.
Script the loop in the shell (as `build/survey-131d-w403/sweep.sh` did); keep it out of the repository.

## 3. Capture and measure

```
python3 scripts/pair_drive.py capture --out build/survey-131d-w406/stepNN
python3 scripts/sun_glare_box.py read --out build/survey-131d-w406/stepNN --ref-port P --key-drive K [--reference-root build/reference-november]
python3 scripts/sun_box_occlusion.py capture build/survey-131d-w406/stepNN --sky-patch X Y W H --ridge-patch X Y W H --sea-patch X Y W H
```

- Patches are normalized (0 to 1 of the frame) so one setting fits both frame sizes. `--patch-frame 1280 720` reads them as pixels of that frame instead. Take a clear sky patch well above the box, a ridge-face patch and a sea patch below the horizon; omit the ones the pose does not show. The ring fallback fails once most of the ring is hidden.
- Exit 3 means a side had no box reading on the sun. Retake that step.
- Both sides use their own readback box. The tool scales it from `target_size_px` to the frame size, so 2560x1440 Kuluu captures are fine.

## 4. Verdict rules

- A pair counts when both sides show the same fraction within 0.05 and the sun x differs by under 30 px. Otherwise record the step as skipped.
- Needed pairs: about 0.25, 0.5 and 1.0. At 1.0 the flare and glare must vanish in both. At 0.0 the control must show both.
- The disc halo at body edges already differs (w403, owner `kuluu-next-fk50.94`); expect the glare level at partial fractions to inherit that difference. Record the flare ring brightness separately from the halo.
- The tool misreads a bright occluder (cloud bank, white building). If the ridge is light against the sky at that hour, record the frame as unmeasurable instead of forcing a number.

## 5. Unchecked

- That the western ridge silhouette is dark enough against the dusk sky for the luma margin (default 40). Adjust `--margin` and record it.
- That the reference reports `matches_sun` true at altitudes near the horizon (the box centre can clamp).
- That a horizon-line edge stays horizontal across the 80 px box width at the chosen x.
