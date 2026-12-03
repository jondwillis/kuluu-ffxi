# LOD switch sites and indoor bit: static routes

Beads: `kuluu-next-dwfc.8.1` (LOD switch distance), `kuluu-next-fk50.53` (indoor lighting bit).
Author: survey-f8a8-w52, 2026-12-02. Static DAT research. No client launch, no lease, no live trial.
Companion docs: `docs/world-render-gap-routes-20261202.md` (Plan D, gap routes) and `docs/zone-render-lod-stage-static-research-20261202.md` (band compare).

## Identity

- Host MacBookPro.lan. Kuluu `main` at `d32d5768`. Reference pin `4cb22de1` (not run).
- Game `30261102_0`. The install read (`~/Library/Application Support/kuluu/installs/retail/...`) matches `build/game-installs/30261102_0`. Zone DAT `ROM/0/120.DAT` has the same SHA256 in both.
- Readers (all read-only, no game bytes written to Git):
  - `ffxi-dat/examples/zone-lod-placements.rs`: every MMB placement with LOD triple, flag, mesh count and model size.
  - `ffxi-dat/examples/zone-indoor-bit.rs`: the word at record offset 0 of every `0x2F` environment record, per zone.
  - `ffxi-dat/examples/collision-triangles.rs`: floor triangles (existing).
  - `scripts/lod_route_search.py`: finds isolated LOD placements and flat 62 yalm lines from the first and third tools.
- Build: `python3 scripts/cargo.py build -p ffxi-dat --examples`.

## 1. LOD switch sites (dwfc.8.1)

### How the data maps to the walk

- A placement uses LOD when `special_effects & 1`. Its `near`, `mid` and `far` floats are world yalms. The client squares them once (`ffxi_dat::mzb::MmbLodThresholds`).
- The pick uses the squared distance from the camera eye to the placement translation, not the player. The high band holds up to `near`, the medium band up to `mid`, the low band beyond `mid`.
- Equality stays in the nearer band. There is no hysteresis (`docs/zone-render-lod-stage-static-research-20261202.md`).
- The eye trails the player when walking toward the model. The switch therefore appears at a player distance about one camera back-distance below the threshold. Read the eye row with `FFXI_MOTIONLOG` to get the exact figure.
- `levels` is the number of distinct meshes behind the h, m and l slots (`resolve_mmb_lod_set_with`). Only placements with `levels >= 2` change geometry.
- `near`, `mid` and `far` are authored per placement. The same model name can carry different triples in different zones.

### Search rules

- Placement uses LOD, `levels >= 2`, high mesh extent at least 6 yalms (scaled bounding box).
- A switch distance (`near` or `mid`) lies in 24 to 56 yalms, so the switch falls inside the 62 to 18 yalm walk with camera slack.
- No other placement origin lies within 15 yalms of the 62 yalm segment (10 yalms for the third site).
- Floor found every 2 yalms along the line, total height range at most 0.6 yalm, from collision triangles.
- Other placements include all MMB placements, also grass and small clutter.
- Zone sweep: zones 100 to 130, 134 to 171, 230 to 267 and 280. At 15 yalms only zones 100 and 101 qualify. Dense foliage removes the rest. At 10 yalms zones 108 and 238 also qualify.

### Candidate placements

All positions are zone coordinates, the same space as `!pos`. Rotation byte is the `!pos` heading (0 is +x, rising toward -z). The line ends at the placement, so the 62 to 18 yalm walk is the first 44 yalms of it.

| # | Zone | DAT | Placement | Position | Levels | near / mid / far | Model extent (x,y,z) |
|---|---|---|---|---|---|---|---|
| A | 100 West Ronfaure | `ROM/0/120.DAT` (file 200) | `_ron_w10_m` | (158.51, -59.55, 169.95) | 3 | 30 / 50 / 160 | 29, 24, 30 |
| B | 101 East Ronfaure | `ROM/0/121.DAT` (file 201) | `_ron_w10_m` | (282.02, 0.14, -642.02) | 3 | 40 / 50 / 160 | 23, 19, 23 |
| C | 238 Windurst Woods | `ROM/0/78.DAT` (file 338) | `_win_w01m` | (-124.00, 0.00, 12.00) | 3 | 40 / 60 / 200 | 26, 26, 24 |

Spare, same rules at 10 yalms: zone 108 South Gustaberg (`ROM/0/90.DAT`) `_con_w05_m` at (409.76, 24.44, 241.83), near 20, mid 40, far 300, 3 levels, tall (36 yalms).
Spare at 15 yalms: zone 100 `_ron_w06_m` at (82.00, -60.00, 162.00), 2 levels, near 30, mid 50, start `!pos 144.00 -60.00 162.00 100 128`.

Expected switches by eye distance: A high to medium at 30, medium to low at 50. B at 40 and 50. C at 40 and 60. The walk covers both switches for each site when the camera back-distance is under about 12 yalms.

### Start poses and camera

Start `!pos` gives the 62 yalm point. Walk heading equals the `!pos` rotation byte. Stand on the line, step 4 yalms at a time toward the model, and note the step where the mesh changes.

| # | Start pose | Walk heading | Floor range on line |
|---|---|---|---|
| A | `!pos 158.51 -59.50 231.95 100 64` | 64 (toward -z) | 0.50 yalm |
| B | `!pos 282.02 0.00 -704.02 101 192` | 192 (toward +z) | 0.50 yalm |
| C | `!pos -70.31 2.50 -19.00 238 149` | 149 | 0.12 yalm (10 yalm clearance) |

- Camera for both clients: pitch 0 (horizon), look-rot equal to the heading. Pitch 0 keeps the model trunk and canopy in frame along the whole walk.
  - Reference: `python3 scripts/camera_view.py reference --port PORT --pitch 0 --look-rot HEADING [--motionlog FILE]`.
  - Kuluu: `python3 scripts/camera_view.py kuluu --port PORT --pitch 0 --look-rot HEADING`.
- Run with `FFXI_MOTIONLOG` set on the reference so the tool reports the achieved pitch and the eye row. Compute eye-to-placement distance from that row, not from the `!pos` step.
- Daytime, clear weather, baseline profile, same draw-distance setting in both clients. The `far` value (160 to 200) lies beyond the walk, so the far cull does not interfere.
- Verify on the trial server that `!pos` lands on the floor. Floors come from the collision mesh alone. A tree with a collision cylinder on the line would show as a floor height jump; none was found within 0.6 yalm.

### Limits

- The 15 yalm clearance counts placement origins, not mesh extents. A 27 yalm wide tree can still overlap its own neighbours. Look at the first frame before the walk.
- Sites A and B may lie far from roads. Plan a fresh `!pos` back to a town after the walk.
- No live observation was made. Which band shows at which step is open until the paired walk.

## 2. Indoor bit (fk50.53)

### Where Kuluu reads the bit (read only)

- `ffxi-dat/src/weather.rs:140` sets `WeatherRecord.indoors = u32_at(0) == 1` for every `0x2F` environment record. The field comment at line 15 cites `research/xim` only.
- `kuluu-render/src/sun_moon.rs` uses it at lines 502, 558, 827 and 842 to replace the sun and moon arc with one static light, and at 948 for landscape lighting. `kuluu-render/src/weather.rs:619` uses it for the clear colour.
- `ZoneWeather::indoor()` (`kuluu-render/src/weather.rs:153`) is a different selector. It picks the `indo` directory set and always reads false. No zone DAT in the install has an `indo` directory, so that path has no data to select.
- The reference side of the bit is not traced. Citations stay `research/xim` until the reference check below.

### Static survey

Reader: `zone-indoor-bit` over zone ids 0 to 400 (298 zones with a zone DAT and environment records at `ROM*/x/y.DAT`, game `30261102_0`). It counts records whose first word is 1, separated by container: `weat` (zone default) and `ev*` (event scenes).

- Only the values 0 and 1 occur at offset 0.
- `weat` records all set (111 zones): 9 to 14, 16 to 23, 26 to 28, 33 to 38, 62 to 64, 68, 69, 72, 78, 86, 93, 129, 131, 133, 143, 148, 150, 152 to 155, 157 to 160, 162 to 164, 166 to 184, 189, 192 to 197, 199 to 204, 207 to 209, 211 to 214, 219, 222, 242, 251, 255, 258, 259, 268 to 277, 279, 281, 283, 284, 290, 298.
  These are dungeons, towers and Tavnazian Safehold (26), and not a clean "interior" list.
- `weat` records mixed (8 zones): 32, 73 to 77, 144, 293. Both values appear under `weat`.
- `weat` records all clear (178 zones). This includes all overworld fields and the nation cities, for example 100, 102, 230, 233 Chateau d'Oraguille and 243 Ru'Lude Gardens.
- Zone 287 has no environment records.
- Many outdoor zones set the bit only in `ev01` to `ev03` records (for example 2, 4, 5, 102, 230). Retail may use those during events; the trigger is untraced.
- Consequence for the earlier pairing (w53): Chateau d'Oraguille has the bit clear in every `weat` record. The match recorded there compares two bit-clear lights. It does not test the bit.
- The Mog House uses its own model DAT (`moghouse_model_to_mzb_file_id`). The tool takes zone ids only, so the bit is unread there.

### Proposed pair

| Role | Zone | DAT | Bit | Pose |
|---|---|---|---|---|
| Indoor | 172 Zeruhn Mines | `ROM/1/11.DAT` (file 272) | set in 4 of 4 `weat` records (`clod`, `fine`, `mist`, `suny`, all at 00:00) | `!pos -107.3 -1.32 18.3 172` (river site from Plan D) |
| Outdoor | 102 La Theine Plateau | `ROM/0/115.DAT` (file 202) | clear in all 39 `weat` records (`ev01` records set) | `!pos 369.8 51.4 296.8 102` (waterfall site from Plan D) |

- Zone 172 has one record per weather at 00:00, so its lighting does not follow the Vana hour. Zone 102 has records at 00:00, 05:00, 06:00, 12:00, 17:00 and 18:00 for most weathers, so its light changes.
- Compare at Vana 12:00 and at Vana 00:00 in clear weather in both zones. Expect the indoor zone to look the same at both times and the outdoor zone to differ.
- Keep the same player heading and camera pitch (`camera_view.py`) in both clients. Use a flat floor and a wall as the shaded features.
- Also take a third frame at Vana 06:00 in zone 102 to catch a sky change, because the transition window is what the indoor bit suppresses.
- Weather is server-chosen. Use `!setweather` under the lock lease only if natural weather does not give `suny` or `fine` in both zones (Plan E rules).
- Optional second indoor control: zone 26 Tavnazian Safehold sets the bit across all weathers and 7 times per day. It shows a bit set in an open-air city.

### Open

- Which `0x2F` selector retail uses for event scenes (`ev*`) and whether the bit takes effect there.
- Reference reading of the bit in a running client. A paired lighting trial at 172 and 102 cannot tell a lighting difference from a bit-reading difference without that read.
- The Mog House bit.
