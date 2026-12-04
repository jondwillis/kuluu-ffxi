# Run sheet: plate marker precedence, BallistaInfo bi0..bi7 and seeking (bundle kuluu-next-ak76)

Author: survey-a0a0-w59, 2026-12-04. Label `synthetic provider (not LSB-produced behaviour)`.
Gap: "Plate marker precedence: BallistaInfo bi0..bi7 and seeking against allegiance 6 and 2 (D3)" (`kuluu-next-bobe`).
Local server slot 0, characters Shadecheck (reference) and Shadenative (Kuluu), zone 104 Jugner Forest.
Base: [w51 refusal run sheet](lock-bundle-ak76-refusal-runsheet-20261204-w51.md), [recipes](provider-gap-staging-recipes-20261202.md).

| Step | Input (reference, then Kuluu) | Record |
| --- | --- | --- |
| P0 | `!zone 104`, `!pos -594 -7.76 -442 104` | both in zone |
| P1 | Reference `!pos -584 -7.76 -442 104`, Kuluu `!pos -587 -7.76 -442 104`, `!setallegiance 3` on both | each sees the other 3 yalms ahead |
| P2 | Render each fixture per observer with live ids (reference sees id 8 index 1025, Kuluu sees id 7 index 1024) | fixture files |
| P3 | `!inject` `nameplate-0x00d-remote-alleg6-bi0` to `nameplate-0x00d-remote-alleg6-bi7` | remote plate glyph and name colour |
| P4 | `!inject` `nameplate-0x00d-remote-alleg2-seek` | glyph, secondary glyph, colour |
| P5 | `!setallegiance 1` on both, `/shutdown` | cleanup |

Capture 0.6 s or more after an inject on the reference: a shorter delay shows the previous state.
GM lines 2 s apart, all under 130 bytes. Pairs `kuluu-next-bobe`.
