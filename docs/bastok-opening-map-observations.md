# Bastok Mines opening map

The November client displays an area map during Bastok Mines event 1. Start the event in zone 234 and accept the default dialogue choices. After Gumbah introduces Arva, wait for the map to settle.

The help bar has an empty title cell followed by “Bastok Mines”. The marker list at upper right contains Arva. The map has no command menu. Earlier dialogue remains in the bottom chat log. The centered dialogue panel and its advance prompt disappear while the map is open.

## Capture conditions

| | Reference | Kuluu comparison |
|---|---|---|
| Host | MacBookPro | JonathaMini8044.lan |
| Game | 30261102_0 | 30261102_0 |
| Source | xi-on-anything 4cb22de1 | Kuluu 10741e0c, binary SHA-256 prefix 07d19455 |
| Display | Baseline, 1280 × 720, all 36 effective FX controls checked | Reference Minimum, 1280 × 720, UI scale 1.0, 30 FPS |
| Fixture | Surveysevr, zone 234, event 1 | Surveythrn, zone 234, event 1 |

The reference DLL SHA-256 was `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
The reference reported player position (117, −68.031, 0.994357) in its own coordinate order. Character positions can differ between fixtures.

## Image comparison

The Kuluu capture retained a centered Gumbah dialogue panel at both 2 and 4.5 seconds. Three background landmarks shifted right and down. The offsets below use screenshot coordinates measured from the top left.

| Reference patch (x, y, width, height) | Landmark | Kuluu displacement (right, down) |
|---|---|---|
| 516, 54, 69, 63 | Upper shop icon | 23, 57 |
| 1107, 310, 77, 77 | Right alchemy icon | 20, 55 |
| 852, 205, 205, 50 | Ore Street label | 21, 56 |

Both settled frame pairs yielded the same displacements. Each comparison minimized mean absolute grayscale difference after contrast normalization within each patch. These measurements describe this scenario at the recorded resolution.

## Arva's map position

The November event DAT is `ROM/21/43.DAT`, SHA-256 `abd18df934dc22485ee31f41357e02eeda5a2ccc7834a6f873a87eaef5e17cf0`. Actor `0x010ea001`, event 1, opens the map at program offset `0x65b`. Opcode `0xC8` selects zone 234, submap 0, with its tutorial flag set. It supplies no center coordinates.

The next instruction, `0x8B` at `0x662`, names Arva. Its four resolved operands are 234, 0, −40211 and −8110. They select the zone and marker slot, then give east and north coordinates in thousandths of a world unit.

November's marker setter uses the active map record. The map opener first searches the requested zone and submap, then tries submap zero in that zone. A marker on the same open event map keeps its submap. A marker naming another zone requests that zone's record. With no open event map, the client selects the marker's zone temporarily, writes the marker and closes the temporary map.

The marker setter skips its position and activation writes when the active record index is negative. The name setter still writes the label to that slot. An inactive slot stays inactive. An active slot keeps its previous position. Names hold up to 15 bytes before the terminating zero.

In the opening event, the marker replaces category 1, slot 0. The open map passes that slot's stored position to the view-position routine. Repeated labels need not identify the same slot.

For a map record with nonzero signed scale byte `d`, the width is `2560 / abs(d)` world units. Scale each authored coordinate by 0.001 to obtain world units. Use the following calculation on the 512-unit map sheet. Here `trunc` rounds toward zero.

```text
pixels_per_world_unit = 512 / width
marker_x = trunc(east  * pixels_per_world_unit + 0.5)
marker_y = -trunc(north * pixels_per_world_unit + 0.5)
sheet_x  = marker_x - record.x_offset
sheet_y  = marker_y - record.y_offset
```

Bastok Mines record 143 has scale byte 4 and offsets (−272, −208). Arva's stored point is (−31, +5). Its top-left-relative position on the map sheet is **(241, 213)**, or **(0.470703125, 0.416015625)** in normalized coordinates.

The image is `menumap/m_234_00`, file ID 5481, `ROM/18/64.DAT`, SHA-256 `d6766bf5ebd52db7a7c8179816dd92f8ac83af2d95e372799108d6e9d141df0d`. Its dimensions are 512 × 512. The image flag is `0xB1`. A 32-bit compression-level word follows the 57-byte header. Its value is 10 in this map. The palette begins at byte 61 and the indices follow 256 four-byte entries.

Kuluu at commit `9c0d6bd5` reads the palette at byte 57, shifting its color table by one entry and its image by four texels. Its continuous projection gives (240.3312, 201.012) for the same event operands.

### Visible position

An event-map open for a nonnegative zone uses mode 1. The common initializer reads ordinary saved zoom from slot `0x8A`. Mode 1 then sets both current and target zoom. Its multiplier is 1.0 for a valid record without a map key item, and 1.75 for every other valid record. Bastok Mines requires key item 386. At 1280 pixels wide, each sheet pixel therefore occupies 1280/512 × 1.75 = 4.375 screen pixels.

The record lookup at `0x101f8a90` returns `0x180` for signed byte 6 equal to zero or positive with an unrecognized high nibble in byte 4. Kuluu represents this result as `ZoneMapRecord.key_item == None`. A negative byte 6 returns `0x17F` and selects 1.75. Mode 1 applies this test at `0x101fb53f`.

If both the requested record and floor zero are missing, mode 1 closes the map before assigning either zoom. The event-open wrapper at `0x100b2570` skips initialization for the same mode and zone when the requested submap matches its cached request or is negative. This preserves the current zoom. The comparison uses the requested submap, including when its first lookup fell back to floor zero.

Seven background patches located each client's decoded map sheet independently in its settled frame. The reference fit used the palette at byte 61. The Kuluu comparison used its decoder's byte 57. The fit maximized mean normalized grayscale correlation using bilinear sampling and independent horizontal and vertical scale. Both frames were measured at 1280 × 720.

| Measured position | Reference | Kuluu at `9c0d6bd5` |
|---|---|---|
| Screenshot pixels per sheet pixel, horizontal and vertical | 4.375, 4.373 | 4.350, 4.353 |
| Screen position of each client's logical Arva point | 504.1, 359.1 | 506.8, 361.7 |
| Mean patch correlation | 0.851 | 0.842 |

The base view sets its horizontal anchor to the viewport width times 200/512, truncated toward zero. The vertical anchor is half the viewport height. Event-map setup repeats the horizontal calculation and uses the midpoint of the available vertical bounds. A full 1280 × 720 viewport therefore starts at (500, 360).

The reference's bright green Arva glyph centers near (502.6, 363.3), about (−1.5, +4.2) screenshot pixels from the fitted sheet point. The marker drawing path rounds the zoomed position and centers the sprite using its frame bounds when marker flag 0x10 is clear. Its bright core can differ from the sprite's geometric center. The viewport clamp in this capture remains unverified.

### Parchment opacity

The parchment dominates the settled event map. Faint world details remain visible, including nameplates in Arva's Port Bastok view. Its rendered colors are approximately half the corresponding sheet values.

The comparison sampled a grid outside the roster and chat log. It excluded horizontal edges where a three-pixel step changed the decoded red channel by more than one.

| Median rendered channel divided by sheet channel | Red | Green | Blue |
|---|---:|---:|---:|
| November reference | 0.498 | 0.500 | 0.506 |
| Kuluu with the ordinary map backdrop | 0.550 | 0.549 | 0.545 |

The Kuluu executable SHA-256 was `0759133fff607c64eb7e43ce89400fa36432b1b57da17c7f3476b359228b20f3`. Its fitted Arva sheet position was within 2.6 pixels per axis of the reference at 1280 × 720.

Arva's event 603 gives a fixed-camera control. Select the current-area map with the eighth event parameter set to 1. The client displays Bastok Mines, returns to Arva, then displays Port Bastok with Gwinar in the fourth green roster slot.

Fitting the settled Bastok frame against its decoded sheet and the uncovered scene separates their contributions. Across RGB channels, the map contributes 47.4% and the scene contributes 5.4–5.5% of their sRGB values. The median absolute residual is 0.25 on a 0–255 scale. Applying the same fit to opening event 1 gives 47.3–47.5% map and 4.7–4.9% scene against its preceding frame.

Kuluu blends in linear light. The Bastok map stores palette alpha 128. Over a black backing, the half-opacity image contributes 0.252 in linear light. The reference's sRGB weights therefore need different linear-light settings. Across four captured world backgrounds, image alpha 0.408 and black backing alpha 0.909 predict a median error of one sRGB level.

An offscreen Kuluu render used the uncovered Arva frame behind each decoded map.
The Bastok Mines median and 90th-percentile channel errors were 1.23 and 2.59 sRGB levels against the fitted reference blend.
Port Bastok measured 0.93 and 2.41 levels.
These measurements cover one fixed camera and background.

### December 2 paired trial

The baseline reference above and Kuluu executable `3b4a6cb2548e850a04bdbf1d7c4dd12229201bbe95a721b6bae585fd3d1faf74` used game `30261102_0`.
Compare `ref-map-settled-a.png` with `calibrated-event-{a,b}.png` in `artifacts/implement-d353-map/` at 1280 × 720.
The reference and Kuluu scales both measured 4.375 horizontal pixels per texel.
At sheet position (241, 213), the fitted screen coordinates were (504.1, 359.1) and (501.6, 361.5).
Across both settled frames, median absolute RGB errors were 1.0, 1.0 and 1.8 levels out of 255.
Both clients showed the Bastok Mines title, Arva marker and roster, and the dialogue history without the command menu.
In Kuluu, the next line appeared while the map remained open. Dismissing the map revealed Gumbah again.
The corresponding captures are `calibrated-event-after-line.png` and `calibrated-event-after-close.png`.

### Marker colors

The November position and focus routines address slot `10 × category + index`. Arva occupies slot zero of category one. The event opens that green marker page. Its first roster dot and the dot beside Arva on the map both have light green bodies, dark rims and white highlights. Other roster dots on the page are dark green with smaller highlights.

In West Ronfaure, the player's first saved marker occupies slot zero of category zero. The map and roster dots are pale pink with dark rims and white highlights. Empty slots on that page are dark crimson. The selected row's frame surrounds its dot and name. Both occupied and empty rows retain the color of their category.

The West Ronfaure captures are `parity-survey-ad08/ref-marker-saved-20261127.png` and `ref-two-markers-saved-20261127.png`. The Bastok capture is `implement-d353-map/ref-map-settled-b.png`. Each frame measures 1280 × 720. These observations cover categories zero and one.

The November initializer at `0x101f9630` and loader at `0x101f9829` select glyph 3 for category zero and glyph 4 for category one. The map reads this selector at `0x101efdbf`. All ten slots in a category share its glyph.

Kuluu captures `implement-d353-map/joint-player-marker-roster.png` and `joint-event-b.png` were resampled from 2560 × 1440 to 1280 × 720. The player marker and occupied slot are pale pink, with dark crimson empty slots. The Arva marker and occupied slot are light green, with dark green empty slots. Kuluu's scalable highlights and outlines preserve these distinctions in both views.

### Original executable evidence

The inspected November unpacked DLL has SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`. Its dispatcher at `0x100bc280` identifies the tutorial and marker handlers at `0x100b9370` and `0x100b9490`. Map initialization at `0x101fb1e0` selects the table record with `0x101f8a40`.

The placement path at `0x101fa360` uses `0x101f8b80` for quantization. Scale lookup occurs at `0x101f8bd0`. Conversion at `0x1031326c` explicitly selects truncation. The sheet conversion at `0x101f8b00` subtracts the two record offsets. On the open-map path, `0x101fa3f0` reads the stored coordinates and passes them to the view-position routine at `0x101f0f60`.

The marker naming routine is `0x101fa440`. The marker draw routine at `0x101efd80` applies projection, zoom and sprite frame bounds. The anchor calculations are at `0x101ef87c` and `0x101fb485`. The original raw-image loader at `0x1001da3f` reads the kind-3 compression level and advances past the word. The `0x91` image path starts its payload immediately after the header. See [the November texture upload observations](texture-alpha-upload-observations-20261129.json).

## Ordinary player map at two positions

A separate trial opened the player map without key item 386, then acquired the item and reopened the map. Both clients showed the missing-map screen before acquisition. Both then showed the Bastok map at K-8.

Move from world X/Z (117, −68) to (97, −58), with height approximately 1. Close and reopen the map after moving. At 1280 × 720, three reference landmarks stayed at the same horizontal position and moved 35 pixels down. The same Kuluu landmarks moved 34–35 pixels right and 40 pixels down.

Kuluu showed the same displacement when the opening event preceded map acquisition. These measurements establish the discrepancy for the recorded first-open paths. They do not identify its cause.

The reference used baseline launch `baseline-0wqgxo8n` with all 36 FX settings verified. The Kuluu executable SHA-256 was `7e525e97eb724df6fbc0bb55b6ead954004d976e2bc5a232575da371890541d3`. Its 2560 × 1440 captures were resampled to 1280 × 720 for comparison.
