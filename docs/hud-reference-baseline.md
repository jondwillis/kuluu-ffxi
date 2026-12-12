# HUD reference baseline

Bead: kuluu-next-q7y.1. Observation only. No implementation came from binary research.

Settings provenance warning (2026-10-28): the reference port has non-original graphics and replacement font textures.
The launcher previously inherited enabled scene/HDR/FXAA/fog settings, 120 FPS, and bundled replacement textures.
These captures did not record those effective settings and must be revalidated before treating their typography or appearance as retail-faithful.
Keep the measurements as build-specific evidence. Use the launcher's `--reference-profile baseline` for new comparisons.

## Identity

| Item | Value |
| --- | --- |
| Date | 2026-10-28 |
| `FFXiMain.dll` | `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4` |
| `FFXi.dll` | `9053d4106160a073a215dcd1d9045c804a27f459c6cb7cacec74eaefaf827bc7` |
| Reference pin | `4dfbba806872dbc1c87c5064cef7af30fef5f014` |
| Reference checkout | `feca21f0ad3393a44d6b87f328949f805cecd60e`, with unrelated local audio edits |
| Reference app | `bee21f75454defc2087f987681e114696918699a0e23d2268851d417bf7e4876` |
| Native build | `target/release/kuluu` at `862aa3a`, `4a971c600c457e5e449b0c9cf1b585baf2963901b537508847ff852c13e63e98` |
| Server | Local LSB trial, Southern San d'Oria (zone 230) |
| Character | Launchtwo, WAR1, HP 34 (reference run) and 49 (native run), MP 0, TP 0 |

Reference settings: 1280x720 windowed framebuffer, `windowed.reg`, silent audio, control-port capture.
Native settings: user `graphics.json` with `fullscreen: true`, `ui_scale: 1.0`, `job_display: false`, `chat_layout: Unified`.
The native viewport was 1728x1084.5 logical pixels at scale factor 2.

A windowed native run at `FFXI_WINDOW_SIZE=1280x720` with default settings produced black captures.
That defect is tracked in kuluu-next-hn1. The geometry below therefore uses the fullscreen native run.

## Scenarios

Captures are in `artifacts/hud-baseline-20261028/` and are not in Git.

| Scenario | Reference | Native |
| --- | --- | --- |
| Solo, chat with lines | `ref-01-solo-idle.png` | `nat-01-solo-idle.png` |
| Chat editing | `caret-05-middle-insert.png` (historical, same hashes) | `nat-02-chat-editing.png` |
| Target over Solo | `ref-03-target-over-solo.png` | `nat-03-target-over-solo.png` |
| Chat after local lines | `ref-04-chat-active.png` | `nat-04-chat-active.png` |
| Main menu, help bar, network | `ref-05-menu-help.png` | `nat-05-menu-help.png` |

## Reference layout at 1280x720

All panels share one grid.

- Left column: x 16 to 1149. Chat and the help bar use it.
- Right column: x 1152 to 1263. Target, Solo, Network, and Commands use it.
- Gutter: 2 px. Margins: 16 px left, top, and right; 17 px bottom.
- Chat and Solo share the bottom border row (y 702).
- Help and Network share the top row (y 16 to 44).
- Solo: 112x32. Target: 112x42. The gap between stacked panels is 4 px. Titles straddle the top border inside that gap.

Panel chrome:

- No side borders. A light top rule fades out at both ends. The panel title sits on the rule, centered.
- A light violet bottom rule.
- Translucent navy fill with horizontal scanlines. The fill darkens toward the bottom.
- White text with a dark outline. Both Solo values have an outline.
- Solo name truncates with an ellipsis ("Launcht..."). The HP value is on the name line, right-aligned over the bar.
- The full-HP bar is pink-red. The dim MP bar sits below it. Its right-hand numeral stayed zero at MP 0 with TP 462 and 162.
  The original zero-TP fixture could not identify the numeral. Original code draws MP here. Enabling `/partyinfo showtp` adds a separate TP number. The Solo WHM1 reference showed 12 MP throughout off/on/off. Only the on frame added a separate 0 TP to its left. [Resource field evidence](solo-party-resource-observations.json) [Paired combat observations](solo-combat-native-comparison.json)
- The chat panel shows a channel tab ("Say") on its top rule. Its height follows its line count.
- The chat log hides after idle time. Space toggles its visibility. Space does not open input.
- With a menu open, Network gets a titled frame beside the Help bar. Without one, it is unframed text.
- While zone data streams in, the Help bar shows "Downloading data" and Network is framed and titled.

## Reference text and fill measurements

Measured at 1280x720 with UI resolution equal to the window. Heights include the dark outline.

| Item | Measurement |
| --- | --- |
| Panel title ("Solo") | glyph rows 668 to 674, 7 px; centered on the top rule at 671 |
| Target title | 9 px glyph rows (622 to 630) on the rule at 625 |
| Solo name ("Launcht...") | rows 673 to 685; truncated with an ellipsis |
| Solo HP value ("34") | rows 678 to 686, 9 px; on the name line |
| HP bar | x 1185 to 1251, y 684 to 688 (67x5) |
| Chat lines | 16 px pitch; glyph rows span 10 to 13 px |
| Chat fill | about 0.5 alpha under the top rule, near opaque at the bottom |
| Scanlines | 4 px period, panel-anchored: dark rows 1 and 2 (mod 4) below each panel's top rule, one row later on the help bar's 2-row rule; corrected 2026-10-29 from an earlier 2 px reading |

Opacity comes from a regression of inside pixels on adjacent outside pixels (`inside = a*fill + (1-a)*background`).
It is an estimate; the bottom rows have little background variation.

## Native layout observed

- Solo: x 1613 to 1720.5, y 1004 to 1059. Box border on all sides.
- "Solo" title and a duplicate target distance (`d=3.6y`) sit above the box. The distance text covers the top border.
- White "Launchtwo" overlaps the bright green HP bar. The HP value "49" is white on green.
- MP value "0" is faint gray. No MP bar shows at MP 0.
- Target: x 1523 to 1720.5. It is wider than Solo, so the column edges do not align.
- Chat: flush at x 0, with a fixed height. Its bottom (1035.5) does not align with Solo (1059).
- Help bar: flush at the top and left edges, y 0 to 23.
- Network: y 0 to 28, flush to the top-right corner. It is taller than the help bar, and the two frames share x 1618.
- Native `/echo` reports "not supported yet". The reference echoes locally.
- Native Space opens chat input. On the reference, Space toggles the log.

## Fidelity measure

Run:

```sh
scripts/hud_fidelity.py docs/hud-reference-baseline.json \
  --image CAPTURE=PATH ...
```

The geometry score is the mean intersection over union of each reference panel against the candidate panel.
Each reference box keeps its nearest-corner anchor. A box that crosses the viewport center on an axis stretches between both edges.
Boxes keep their pixel size (`--scale fixed`, the default) or scale by viewport height over 720 (`--scale height`).
The target is 0.90 or higher.

Gates are separate and do not average into the score:

- No two panels overlap by more than half a pixel.
- No text box intrudes into another panel or into a listed zone, such as a border row.
- Text contrast is 4.5:1 or higher. The ratio is between the 95th and 5th luminance percentiles in the text box. Outlined glyphs pass by their outline.

The reference passes every gate.

## Scaling law

`scripts/run-reference.py --window WxH --ui WxH` sets the reference window and UI resolution.
Captures are in `artifacts/hud-baseline-20261028/scaling/`.

- UI resolution equal to the window (1728x1080): rules, margins, and right-column panels keep their 1280x720 pixel positions from the nearest edges. The left column stretches to fill the width.
- UI resolution 1280x720 in a 1728x1080 window: the UI canvas stretches non-uniformly, by about 1.35 horizontally and 1.5 vertically.

Native `ui_scale` 1.0 draws logical pixels at a fixed size, so `--scale fixed` is the matching comparison.
The historical native run applied a 0.9 multiplier; its 16 px margin rendered as 14.4 logical pixels.
Current production uses `settings.ui_scale.max(0.25)` directly, following correction `8c69b8b`.
At `ui_scale` 1.0, HUD metrics retain their logical size during resize. Bevy applies display DPI separately.
These source facts do not revalidate the historical scores below.

## Results

Scores use `--scale fixed`. Gate results used contrast images where text boxes were measured.

| Scenario | Native build | Score | Native gate failures |
| --- | --- | --- | --- |
| solo-chat-idle | `862aa3a` | 0.326 | distance text covers the Solo border; HP value contrast 2.11 |
| target-over-solo | `862aa3a` | 0.192 | the same two failures |
| menu-help-network | `862aa3a` | 0.235 | none; Network overlaps the help bar row and shares its edge |
| target-over-solo-q7y2 | `eed0b70` | 0.144 | none |
| solo-chat-idle-q7y3 | q7y.3 grid | 0.353 | none |
| target-over-solo-q7y3 | q7y.3 grid | 0.000 | none |
| menu-help-network-q7y3 | q7y.3 grid | 0.404 | none |

After q7y.3, the panels share one grid: 16 px margins (14.4 rendered), a 2 px gutter, one column width, one bottom edge, and one top row.
The score stays low for three measured reasons:

- The native column is 198 rendered pixels wide; the reference column is 112.
- The native bottom edge is 54 px up, because the chat input line draws under the chat stack. The reference draws input inside the chat frame, 18 px from the bottom.
- Native fonts (12 to 14 px) make every panel taller than the reference.

The target-over-solo score is 0 because these offsets leave no overlap between projected and actual boxes.

## Revalidation with reference enhancements disabled

Bead: kuluu-next-q7y.7. Captures are in `artifacts/hud-baseline-20261028/reference-baseline-profile/`.
The earlier reference captures used the port's `local-runtime` settings.
These use `scripts/run-reference.py --reference-profile baseline` (the default): FX and modern settings off, no bundled textures, and empty texture and DAT override directories.
`baseline-runtime/reference-profile.json` records the effective environment and arguments.

Config > Advanced > Graphics shows the Legacy renderer, anti-aliasing off, texture filtering off, HDR off, and neutral tone mapping.
Advanced > Interface shows Stretched nameplates, which its help text describes as the game behavior.
The HUD font is the same outlined italic face in both profiles, so the font was not replaced.

| Measurement | Result |
| --- | --- |
| Rules, panel edges, column grid, top row | unchanged within 1 px |
| Glyph rows (titles, names, HP value) | unchanged within 1 px |
| HP bar, MP bar, and fill colors | unchanged |
| HP bar end caps | changed: rounded caps without bundled textures, square caps with green tips before |
| Full chat log | changed: 148 px (top rule 555) instead of 164 px (539) |

The native full-log height follows the baseline value.
Against the baseline-profile captures, the offscreen harness scores 1.000 on all three scenarios with all gates passing.

## Controlled image similarity

User decision (2026-10-28): fidelity needs both geometry >= 0.90 and SSIM, with SSIM taken only on opaque or fixed-scene regions; its threshold may sit somewhat below 0.90.
`HUD_CAPTURE_CONTENT=refb` makes the harness match the baseline-profile captures (Launchtwo HP 49, target Gondebaud).
`scripts/hud_fidelity.py --ssim-region opaque` scores only the lower 40% of each panel, where the reference fill is opaque.

Results on 2026-10-29 (geometry 1.000 in all three scenarios):

| Panel | SSIM, whole panel | SSIM, opaque band |
| --- | --- | --- |
| Solo | 0.189 | 0.325 |
| Target | 0.204 | 0.326 |
| Chat | 0.309 | 0.230 |
| Help | 0.410 | 0.551 |
| Network | 0.157 | 0.222 |

The opaque-band SSIM does not meet the target yet. Measured causes:

- Scanlines: fixed in kuluu-next-tzx (4 px, panel-anchored); opaque-band SSIM after the fix: Help 0.790, chat 0.603, Target 0.461, Solo 0.416, Network 0.227.
- HP bars: implemented in kuluu-next-vty. Solo fill ends match the reference within 2 px across stable-HP frames (the reference's own scatter around a linear fill), main fill rows within 2 levels, value colors step at 75/50/25%. Target fill extent matches exactly (x 1184-1247); its edge rows differ by up to 47 where the reference shades a capsule highlight along x.
- Opaque-band SSIM after scanlines and bars: Target 0.860, Help 0.790, chat 0.603, Solo 0.602, Network 0.227.
- Glyphs: FiraMono is an intended difference (kuluu-next-q7y.9).
- Chat lines differ in content between the captures.

Both native corrections follow their observations in a later session, as AGENTS.md requires.

## Unresolved

- The name-over-bar treatment is measured only by geometry. The reference name also touches the bar top by about 3 px.
- Font face: FiraMono is an intended difference, approved on 2026-10-28 (kuluu-next-q7y.9).
- The windowed native capture defect (kuluu-next-hn1) blocks a matched 1280x720 native capture.
- The reference character changed between sessions (level 1 HP 34, then level 2 HP 49).
- Panel chrome (kuluu-next-q7y.6, `hud/chrome.rs`): fill, scanlines, rules, and the idle unframed Network follow the reference. Lower fill means match within 1 level (Solo (40,36,75) vs (40,36,76)). Bar end-cap art is not drawn.
- The reference full-HP bar is pink (255,155,155); native keeps its green HP ramp. Only the 100% color is observed.
- Commands now preserves both reference page orders. Nine unavailable screens render muted and ignore confirmation (kuluu-next-q7y.10).
  Graphics and optional Debug remain native additions after Communication.
  Inspected captures: `artifacts/hud-baseline-20261028/p1-continuation/menu1/` and `menu2/nat-05-menu-help.png`.
- Fidelity requires geometry and image similarity, per the 2026-10-28 user decision.
  Measure SSIM only on opaque regions or matched fixed scenes.
  The provisional controlled-region SSIM threshold is 0.85, recorded before future measurements.
  Prior translucent-scene SSIM values do not establish acceptance.


## P1 continuation on 2026-10-28

Commands preserves both reference page orders. Nine unavailable entries are muted and inert.
The baseline FiraMono selection remains intentional.

The harness exports computed text foreground colors alongside layout bounds.
The edge-contrast check uses those colors to exclude unrelated colored bars from its glyph mask.
Older captures retain the luminance-only fallback. Thresholds remain unchanged.
Ten measurement controls pass, including colored bars, missing glyphs, and unoutlined text.
This measurement correction does not establish readability acceptance.

Fresh bright-scene results use the original production stroke, after experimental changes were reverted:

| Display scale | Geometry | Remaining edge-contrast failures |
| --- | --- | --- |
| 1 | 1.000 | Solo name 2.77 |
| 2 | 0.988 | Solo name 2.90; Solo title 2.53 |

Evidence: `artifacts/hud-baseline-20261028/p1-continuation/measured-bright-x1/` and `measured-bright-x2/`.
The edge-contrast threshold remains 3.0. Readability acceptance remains open.

A private local test account and character, Readability, were created for party checks.
Two reference clients formed a party using `/pcmd add Readability` and `/join`.
The reference displayed the remote member's name and zone instead of resource bars.
Captures: `ref-party-leader.png` and `ref-party-member.png` under the continuation evidence directory.
Native invite/join controls are absent; `kuluu-next-5te` tracks that prerequisite.
Live native party comparison remains unverified. All owned reference clients exited after checks.


## Native readability correction: kuluu-next-cwp

Outlined status text now uses opaque rasterization for glyphs and stroke copies.
FiraMono, font sizes, stroke offsets, layout, and HudPlugin ownership remain unchanged.
This native readability choice produces sharper pixel edges. Reference appearance acceptance remains open.

Twenty-four rendered scenarios pass the unchanged overlap and contrast gates.
Coverage includes bright and dark scenes at display scales 1 and 2.
Six-member bright-scene captures cover truncated long names, zero resources, and full values.
The minimum edge ratio is 9.93; the threshold remains 3.0.
Solo computed-layout exports are identical before and after this correction at both scales.
Inspected full frames and enlarged status crops confirm legible glyphs and separated rows.

Evidence: `artifacts/hud-baseline-20261028/opaque-outline/`, including `results.json`.
The `crisp-x1`, `crisp-x2`, `dark-x1`, `dark-x2`, and `party-x1/x2` directories contain retained results.
Earlier dense-sample and stroke-only experiments failed and are excluded from acceptance.
Live native party verification, controlled SSIM, and reference bar palette acceptance remain open.
