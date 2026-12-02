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

November's marker setter uses the active map record. The map opener first searches the requested zone and submap, then tries submap zero in that zone. The marker setter skips its position write when the active record index is negative. In this event the marker replaces category 1, slot 0. The open map then focuses that slot's stored position. Repeated labels need not identify the same slot.

For a map record with nonzero signed scale byte `d`, the width is `2560 / abs(d)` world units. Scale each authored coordinate by 0.001 to obtain world units. Use the following calculation on the 512-unit map sheet. Here `trunc` rounds toward zero.

```text
pixels_per_world_unit = 512 / width
marker_x = trunc(east  * pixels_per_world_unit + 0.5)
marker_y = -trunc(north * pixels_per_world_unit + 0.5)
sheet_x  = marker_x - record.x_offset
sheet_y  = marker_y - record.y_offset
```

Bastok Mines record 143 has scale byte 4 and offsets (−272, −208). Arva's stored point is (−31, +5). Its top-left-relative position on the map sheet is **(241, 213)**, or **(0.470703125, 0.416015625)** in normalized coordinates.

The image is `menumap/m_234_00`, file ID 5481, `ROM/18/64.DAT`, SHA-256 `d6766bf5ebd52db7a7c8179816dd92f8ac83af2d95e372799108d6e9d141df0d`. Its dimensions are 512 × 512. Kuluu's continuous projection at commit `9c0d6bd5` gives (240.3312, 201.012) for the same operands.

### Visible position

Seven background patches located the decoded map sheet independently in each settled frame. The fit maximized mean normalized grayscale correlation using bilinear sampling and independent horizontal and vertical scale. Both frames were measured at 1280 × 720.

| Measured position | Reference | Kuluu at `9c0d6bd5` |
|---|---|---|
| Screenshot pixels per sheet pixel, horizontal and vertical | 4.375, 4.374 | 4.350, 4.353 |
| Screen position of each client's logical Arva point | 486.6, 359.2 | 506.8, 361.7 |
| Mean patch correlation | 0.850 | 0.842 |

The reference's bright green Arva glyph centers near (502.6, 363.3). The measured displacement from its logical point is about (+16, +4) screenshot pixels. The map focus and the glyph center therefore require separate comparisons. The glyph's drawing origin and viewport clamping remain unverified.

### Original executable evidence

The inspected November unpacked DLL has SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`. Its dispatcher at `0x100bc280` identifies the tutorial and marker handlers at `0x100b9370` and `0x100b9490`. Map initialization at `0x101fb1e0` selects the table record with `0x101f8a40`.

The placement path at `0x101fa360` uses `0x101f8b80` for quantization. Scale lookup occurs at `0x101f8bd0`. Conversion at `0x1031326c` explicitly selects truncation. The sheet conversion at `0x101f8b00` subtracts the two record offsets. On the open-map path, `0x101fa3f0` reads the stored coordinates and passes them to the view-position routine at `0x101f0f60`.

## Ordinary player map at two positions

A separate trial opened the player map without key item 386, then acquired the item and reopened the map. Both clients showed the missing-map screen before acquisition. Both then showed the Bastok map at K-8.

Move from world X/Z (117, −68) to (97, −58), with height approximately 1. Close and reopen the map after moving. At 1280 × 720, three reference landmarks stayed at the same horizontal position and moved 35 pixels down. The same Kuluu landmarks moved 34–35 pixels right and 40 pixels down.

Kuluu showed the same displacement when the opening event preceded map acquisition. These measurements establish the discrepancy for the recorded first-open paths. They do not identify its cause.

The reference used baseline launch `baseline-0wqgxo8n` with all 36 FX settings verified. The Kuluu executable SHA-256 was `7e525e97eb724df6fbc0bb55b6ead954004d976e2bc5a232575da371890541d3`. Its 2560 × 1440 captures were resampled to 1280 × 720 for comparison.
