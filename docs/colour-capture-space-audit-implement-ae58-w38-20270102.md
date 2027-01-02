# Colour comparisons across colour spaces

Audit for `kuluu-next-2jj0.37`, 2027-01-02, actor implement-ae58-w38. Numbers and scripts are in `artifacts/implement-ae58-w38/`.

## What a stored image holds

| Image | MacBook (P3 panel) | Mac mini (sRGB display profile) |
| --- | --- | --- |
| In-client: reference control port, backbuffer, Kuluu key-drive shot or burst | client values | client values |
| Reference window, default capture (before 8b8153919) or `screencapture` | client values converted sRGB to P3 | client values |
| Kuluu window, default capture or `screencapture` | client values, unchanged | client values |
| Reference window, sRGB capture (8b8153919) | client values | client values |
| Kuluu window, sRGB capture (8b8153919) | shifted, as if P3 converted to sRGB | client values |

The premise "two window captures are comparable" is false on the MacBook. The reference window is colour managed and the Kuluu window is not.
On the MacBook, a colour comparison is valid between two in-client images, or between a Kuluu default window capture and a reference in-client image.
Every reference window against any Kuluu image is mixed. After 8b8153919, a Kuluu window capture is the shifted side.

### How far each part is established

- MacBook, reference window: measured by implement-ae58-w33 (static lobby, mean error 1.3 levels; `artifacts/implement-ae58-w33/capture-colour.txt`).
  A pair from early December gives the same sign (`survey-19ec-fv1`: error 6.5 read as P3, 24 unconverted).
- MacBook, Kuluu window: measured today (`live/patches.txt`). The add-server button is `[32,110,201]` in the key-drive shot and in `screencapture`.
  The sRGB capture reads `[2,112,207]`, which is that value converted P3 to sRGB. Pure cyan and the Patreon red agree in the shot and `screencapture`.
  The default ScreenCaptureKit buffer was not run on a Kuluu window. It is inferred equal to `screencapture`: both give display values.
- Cause of the difference between the clients: inferred. wgpu-hal sets no layer colour space. SDL3 is believed to tag its window sRGB.
- Mac mini: the current main display profile is `sRGB IEC61966-2.1` (`display_profiles.txt`).
  The 2026-12-18 calibration there found window and in-client captures within 2.5 percent per channel (`docs/selbina-exposure-capture-calibration-implement-08ef-w7-20261218.json`).
  Another display or profile on another date cannot be excluded.
- Before `capture_windows.py` (2026-12-02): `screencapture` PNGs carry the display profile. 36 of 57,031 local PNGs do. In-client PNGs dominate.
- Frames already deleted or on an unmounted tier cannot be classified by content. Host comes from the record's `host` field, then its evidence directory.

## Size of the error

`lumabound.txt`: for colours with a channel spread of 30 levels or less, the P3 coding moves a channel by at most 8 levels and luma by at most 3.5 percent.
For saturated colours it moves red by tens of levels. Luma verdicts on scene colours therefore barely move. Saturated channel claims can.

## Kuluu colour changes

`constants.py` lists 67 saturated constants whose comment names a reference sample. `gamut.py` shows which could be a P3 reading.
No constant now in the client was traced to a reference window frame, with one exception that is already replaced:

- Network arrow tokens `(115,152,94)` and `(130,172,106)` came from the w445 window frames. 406767934 and 7454e44e2 replaced them with backbuffer values.

The rest trace to in-client PNG frames, DAT values or draw logs, or cannot be P3 readings. Limits of this trace:
it covers constants whose comment names a sample, and several pre-December source frames are not on this host.
`(231,160,114)` and `(255,245,158)` are present in stored in-client reference frames. The other probes found a frame without the element (`probe.txt`).
No fix Bead is filed for a constant.

## Records

Counts (heuristic, `classify.py`): 756 records carry colour or brightness numbers. 202 are mini records. 484 name no window capture.
70 MacBook or unknown-host records name one; 61 of them have numeric colour text. Most of those compare nothing across the two clients, or compare in-client images.

Mixed comparisons found, recomputed with the reference value converted back (`recompute.py`, `w18.py`):

| Record | Recorded | Corrected | Result |
| --- | --- | --- | --- |
| `network-tints-translate-paired-implement-084c-w445-20261225` arrows | reference `(116,152,94)` | `(106,153,87)` | superseded by the w489 backbuffer values |
| `break-glow-and-dark-harvest-paired-implement-084c-w492-20261225` | rise ratio 0.86; lit 1.01, 0.98, 0.95 | 0.85; 0.98, 0.99, 0.95 | row holds |
| `break-body-overlay-paired-implement-084c-w747-20261226` | window 0.89 to 1.08 | 0.89 to 1.08 | row holds |
| `blizzard4-break-body-overlay-paired-implement-084c-w523-20261225` | glow 1.04, 1.06, 1.09 | 1.03, 1.06, 1.08 | row holds |
| `effects-particle-paired-observations-survey-0a90-w16-20261204` aura hue | 214 against Kuluu 224 | 211 against 224 | "different" then; row later re-measured |
| `lock-bundle-8nbt-paired-observations-w18-20261203` ground luma | 0.889 (frames) | 0.892 | no change |
| `effect-mob-recheck-paired-implement-1462-w64-20261222` model 2367 peak | 1.37, 1.27, 1.37 | 1.28, 1.33, 1.34 | still different |

Not recomputed:

- `lock-bundle-8nbt-paired-observations-survey-131d-w327/w334`: reference window against Kuluu key-drive. Brightness rows were re-measured on the mini.
  The moon tint-order row claims hue order only. The lamp rows claim onset times and warm-colour luma, which moves under 1 percent.
- `event-opening-fade-paired-implement-ad37-w24-20261216`, `event-screen-add-encoding-paired-implement-b978-w24-20261222`: fade luma and timing, near-neutral.

## Scorecard

554 rows carry a colour or brightness number; 153 give a triple or a per-channel claim; 54 of those rest on mini evidence.
No row changes status from the recomputed numbers. One row is added for the window colour space itself (`render`, different, needs-fix).
The rows of `kuluu-next-dwfc.6.26` and `kuluu-next-dwfc.4.82` rest on Mac mini PNG pairs and are not affected. They were not edited.

The creation-movie hair row was left to `kuluu-next-7m8.27.1.9`. Its stored reference walk is a window capture.
Check the capture space there: `(172,156,135)` read as P3 is `(175,155,132)`.

## Rule until the fix lands

`kuluu-next-2jj0.38` fixed the Kuluu window on 2027-01-02. The verify skill holds the current rule. This section applies to older builds.

Compare colour between two in-client images only. Both clients give them: reference control-port `screenshot`, Kuluu key-drive `screenshot` or burst.
