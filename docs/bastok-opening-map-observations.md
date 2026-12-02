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

## Ordinary player map at two positions

A separate trial opened the player map without key item 386, then acquired the item and reopened the map. Both clients showed the missing-map screen before acquisition. Both then showed the Bastok map at K-8.

Move from world X/Z (117, −68) to (97, −58), with height approximately 1. Close and reopen the map after moving. At 1280 × 720, three reference landmarks stayed at the same horizontal position and moved 35 pixels down. The same Kuluu landmarks moved 34–35 pixels right and 40 pixels down.

Kuluu showed the same displacement when the opening event preceded map acquisition. These measurements establish the discrepancy for the recorded first-open paths. They do not identify its cause.

The reference used baseline launch `baseline-0wqgxo8n` with all 36 FX settings verified. The Kuluu executable SHA-256 was `7e525e97eb724df6fbc0bb55b6ead954004d976e2bc5a232575da371890541d3`. Its 2560 × 1440 captures were resampled to 1280 × 720 for comparison.
