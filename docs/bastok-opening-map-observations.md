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
