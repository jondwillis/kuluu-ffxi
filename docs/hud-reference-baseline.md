# HUD reference baseline

Bead: kuluu-next-q7y.1. Observation only. No implementation came from binary research.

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
- White text with a dark outline. HP and TP values are white with an outline.
- Solo name truncates with an ellipsis ("Launcht..."). The HP value is on the name line, right-aligned over the bar.
- The full-HP bar is pink-red. The MP bar is dim under it. TP shows at the right end below the bar.
- The chat panel shows a channel tab ("Say") on its top rule. Its height follows its line count.
- The chat log hides after idle time. Space toggles its visibility. Space does not open input.
- With a menu open, Network gets a titled frame beside the Help bar. Without one, it is unframed text.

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
Each reference box keeps its nearest-corner anchor. It scales by viewport height over 720 (`--scale height`) or not at all (`--scale fixed`).
The target is 0.90 or higher.

Gates are separate and do not average into the score:

- No two panels overlap by more than half a pixel.
- No text box intrudes into another panel or into a listed zone, such as a border row.
- Text contrast is 4.5:1 or higher. The ratio is between the 95th and 5th luminance percentiles in the text box. Outlined glyphs pass by their outline.

The reference passes every gate.

Results on 2026-10-28:

| Scenario | Score, height | Score, fixed | Native gate failures |
| --- | --- | --- | --- |
| solo-chat-idle | 0.320 | 0.308 | distance text covers the Solo border; HP value contrast 2.11 |
| target-over-solo | 0.534 | 0.192 | the same two failures |
| menu-help-network | 0.157 | 0.226 | none; the shared Help/Network edge is a geometry difference |

## Unresolved

- Scaling law. A reference capture at a second resolution must show whether panels scale with viewport height or keep fixed pixels.
- Chat width. The reference chat fills the left column. The score's corner anchoring overestimates its width under height scaling.
- The name-over-bar treatment is measured only by geometry. The reference name also touches the bar top by about 3 px.
- Font metrics. The reference uses an outlined bitmap-style font. The native font face and its glyph baselines are not matched.
- Opacity values and scanline period are observed visually, not yet measured.
- The windowed native capture defect blocks a matched 1280x720 native capture.
