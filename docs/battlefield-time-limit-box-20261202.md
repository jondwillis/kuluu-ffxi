# Battlefield time-limit box (research, 2026-12-02)

Actor `survey-485f-h47`. Bead kuluu-next-ucg3.4.
Static research plus a review of stored executable evidence. No client was launched for this note.
Companion contract: `docs/objective-utility-0x075-observations-20261201.json` (kuluu-next-ucg3.20).
That file holds the 0x075 wire layout and 16 injected reference cases. This note does not repeat them.

## Evidence identity

- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
- Game: 30261102_0. `FFXiMain.retail.dll` sha256 `d809ebe3...7d48fb`.
- Static input: `build/reference-november/generated` (build 2026-11-02, game 30261102_0).
  `FFXiMain.unpacked.dll` sha256 starts with `9ffe724cc88e61a1`. Image base 0x10000000.
- Method: the per-instruction comments in the generated C were read as a disassembly listing.
  Strings were read from the unpacked image. Behaviour is described below in plain words.
  No generated code is copied, and Kuluu must not transcribe it.
- Stored executable evidence (baseline profile, 1280x720, trial server, Balga's Dais 146, Charming Trio):
  - `artifacts/parity-survey-61fc/w4/pairs/b25.png`, `b26.png` (2026-11-14, Surveyfour / Surveyfoun).
  - `artifacts/parity-survey-61fc/w8/pairs/bg5-1.png`, `bg6-1.png` (2026-11-14).
  - `artifacts/parity-survey-e366p/b18/ref2/` frames `enter1-2`, `win1-7`, `exit1-8`, `tu1-14`, `ko1-ko310`
    and `ref-chatlog-b18.json` (2026-11-17, Surveyref; effective settings matched).
  - Kuluu receipt log `artifacts/parity-survey-e366p/b18/nat2/client.log` (same scenarios, Surveynat).
    Each received map buffer is logged with its sub-packet opcode list. Bodies are not logged.
- Injected reference cases: `artifacts/survey-d4e1/w3/ref/` (2026-12-01, see the companion contract).
- Server lead only: vendored LSB `vendor/server/src/map/packets/s2c/0x075_battlefield.{h,cpp}`.
  The vendored tree has no battlefield sender. Upstream LSB sends it (bead comment, survey-503c-w1b).
  Server code is not a correctness authority for client behaviour.

Function locators below are for this pin and this game build only. Keep them out of Kuluu source.

| Role | Locator |
|---|---|
| 0x075 receipt: store Mode, store countdown (Timestamp, Duration, DurationWarn) | `0x10098e99`, `0x10098eb4` call the setters `0x100878b0`, `0x100878d0` |
| Objective state block (countdown part) | `0x104819b0` Mode, `+4` Timestamp, `+8` Duration, `+0xC` DurationWarn, `+0x24` Flags |
| Per-tick open/close of the countdown window | `0x100873b0` |
| Countdown window object, menu name `cnttime` (string `0x1037063c`) | global `0x1057933c`, ctor `0x1012d940`, vtable `0x10334558` |
| Countdown draw (text, colour, pulse, hourglass) | `0x1012da60` |
| Countdown placement | `0x1012dbf0` |
| Remaining seconds: max(0, end - now) | `0x10103ba0`; clock `0x10103b30` |
| Server clock offset set from the zone-in packet 0x00A | `0x100fb007` -> `0x10103af0` |
| Time formatter (`%d:%02d` / `%d:%02d:%02d`, string `0x10370708` / `0x1037e5a8`) | `0x101ca990`; caller format `" %s"` at `0x1036d010` |
| Cast-time bar, menu name `casttime` (string `0x1035e2a8`) | global `0x10579334`; placement `0x1012d4f0` |
| Engaged HP/MP/TP gauge window (TP colour steps at 1000/2000/3000) | global `0x105793a4`, vtable `0x10337320` |
| Macro palette shift-right-by-0x82 sites (one per palette window) | `0x101a4e96`, `0x101a5516`, `0x101a5e65`, `0x101a6542` |
| Macro Palette Position setting byte (config id 158 = 0x9e) | menu manager `+0xb6` (`0x10622aa6`), setter `0x10161cb0` |

## 1. What drives the box

**Rule.** The box is the countdown section of s2c 0x075 (objective utility). Nothing else writes its inputs.

- Only the 0x075 receipt path writes Timestamp, Duration and DurationWarn (single caller of each setter).
  Zone change zero-fills the whole block (observed, companion contract case `zone-change`).
- The box is open while Mode is nonzero and Flags bit 0x01 is set. A per-tick check opens or closes it.
- Remaining seconds = max(0, Timestamp + Duration - now).
  "now" is the client's server clock: a local tick clock plus an offset set from the zone-in packet 0x00A.
  Its base is earth Unix seconds minus 1009810800 (the Vana'diel epoch). This was confirmed live in the injected cases.
  Kuluu already holds this clock: `kuluu-session` `ServerVanaClock`, synced from 0x00A `game_time`
  (`ffxi_vocab::vana_time::VANA_EPOCH_UNIX = 1_009_810_800`).
- The client counts down locally. It redraws every frame from that clock. No periodic server update is needed.
  - Observed (b18, frame mtimes against shown time): enter1 14:36:24 "14:59"; enter2 +22 s "14:38";
    win1 +138 s "12:41"; win4 +407 s "8:12"; win7 +513 s "6:26". Each matches 899 s minus elapsed time to the second.
  - Observed (injected `countdown` case): one packet, then a countdown once per second with no further packet.
- The server can rebase the countdown at any time with a new 0x075 (new Timestamp and Duration).
  - Observed: after `!setbattlefieldtime 1` (b18 seq 122) the reference box read "0:00" during the time-up fade (`tu1.png`).
    Without a resend it would still read about 14 minutes.
  - Kuluu receipt log: a lone 0x075 buffer at 23:00:53, just after the same GM command. Body not logged.

**Captured packets on the trial server (Kuluu receipt log, Charming Trio).** Bodies are not recorded,
so the flags below are inferred from the reference frames and the single-writer rule.

| Time (UTC, 2026-11-17) | Buffer opcodes (abridged) | Scenario | Inferred meaning |
|---|---|---|---|
| 22:36:21 | `... 0x029 0x02a x4 0x075 0x05c ...` | Entry 1 (entry messages in the same buffer) | Countdown start, Duration 900 |
| 22:46:12 | `0x00d 0x067 0x00e ... 0x037 0x067 0x075` | Win, warp out in the same zone | Clear (box closes) |
| 22:59:52 | as entry 1 | Entry 2 | Countdown start |
| 23:00:53 | `0x075` alone | `!setbattlefieldtime 1` | Countdown rebased (short Duration) |
| 23:00:58 | `... 0x037 0x067 0x075 0x052` | Time up, expulsion | Clear |
| 23:05:20 | as entry 1 | Entry 3 | Countdown start |
| 23:09:03 | `... 0x037 0x067 0x075 0x052` | Wipe, expulsion after 3 min | Clear |

The win and loss exits stay in zone 146 (no 0x00A in those buffers). So the box closes on the 0x075 clear, not on the zone reset.
The injected `clear-empty` case shows that an all-zero 0x075 closes the box.

## 2. When the box appears and disappears

| Event | Box | Status |
|---|---|---|
| Entry (0x075 with Flags 0x01) | Opens at once, showing Duration minus elapsed time ("14:59" in `enter1.png`). It opens before the battlefield status icons arrive. | observed (b18, w4, w8) |
| During the fight | Counts down locally once per second | observed |
| Below DurationWarn (0 means 60 s) and above 0 | Red text with an alpha pulse | observed with injected packets; source-derived threshold. Not seen in a real battlefield. |
| "Time left: (0:00:30)" / "(0:00:10)" chat warnings | No box change. These are separate chat messages (mode 209). | observed (b18 seq 123-124) |
| Remaining reaches 0 before the server acts | Grey "0:00". The box stays open. | observed (injected `countdown-expired`, b18 `tu1`) |
| Win: the crate opens, then warp out | Kept through the win and crate. Closed by the 0x075 clear at the warp. | observed (win1-7, exit1-8) |
| Time up | "0:00" during the fade, then closed by the clear | observed (tu1, tu2-14) |
| Party wipe | Kept while K.O. ("14:21" in `ko1`). Closed at the 3-minute expulsion. | observed (ko1-2, ko31-310) |
| Run away (exit circle) | Closed at exit (w4 notes: "goes away on exit"). The packet order was not captured. | observed (frames only) |
| Zone change | All objective state is zeroed | observed (injected `zone-change`) |
| Re-entry | A new 0x075 replaces the old countdown completely | observed (b18 entries 2 and 3 started at 15 minutes) |
| Disconnect, logout | Not traced in source. Kuluu clears on its own session end. | unobserved |

## 3. Text and presentation

- Text is `" " + time`. Time is `m:ss` below 3600 s and `h:mm:ss` from 3600 s.
  Examples: 899 -> " 14:59", 59 -> " 0:59", 3600 -> " 1:00:00", 5025 -> " 1:23:45". Minutes are not zero-padded below one hour.
  The h:mm:ss branch is **source-derived**. No observed battlefield lasted 60 minutes or more.
  Do not reuse the Kuluu status ribbon formatter (`1h00`). That is a different contract.
- The text is right-aligned in the box. An hourglass icon sits at the box's left inside edge.
- Colour, in FFXI 0x80 = full intensity:
  - remaining = 0: grey (0x60, 0x60, 0x60), no pulse;
  - 0 < remaining < DurationWarn: red (0x80, 0x40, 0x40) with an alpha pulse;
  - otherwise: neutral (0x80, 0x80, 0x80), which is white.
- Pulse (source-derived detail): alpha restarts at full each time the shown second changes.
  It then fades with frame time and restarts if it falls below a low floor. The observed effect is a once-per-second throb.
- Frame: a small framed bar with a dark blue striped fill, about 128 x 24 px at 1280x720. Draw it with Kuluu-owned scalable chrome and hourglass art.

## 4. Placement

All values are in HUD units before the client's screen transform. At 1280x720 in the baseline they matched pixels closely.

- The box is in the upper-left slot at x 16, y 47 (observed bounds about x 16-144, y 46-70 in `enter2.png`).
- When the engaged HP/MP/TP gauge shows, the box moves down to y 94, below the gauge (source-derived).
- When the cast-time bar shows, the box sits directly below the cast-time bar's bottom edge (source-derived).
  The cast-time bar itself uses the same slot (x 16, y 47, or y 94 under the gauge).
- When the top Help strip shows (for example the K.O. strip), the box sits below it (observed in `ko1`; injected `help-over-rows`).
- Objective progress rows draw below the box (observed, companion contract `rows-with-countdown`).
- The battlefield status icons start right of the box on the same row (observed: b25, b26, enter2, win1-7, ko1).
  Without the box the ribbon starts at the left margin.
  The source mechanism for this icon offset was not located. The four macro palette windows query the box directly.
  The status icon drawer does not query the box object, the countdown state or the window name.
  Kuluu already lays out the engaged gauge and the ribbon as siblings in one flex row (kuluu-next-gs5u).
  The box joins that row as a sibling before the ribbon.
  The order with both the gauge and the box is unobserved.

## 5. Macro palette shift (separate mechanism, source-derived)

The Ctrl/Alt macro palette windows start 0x82 (130) HUD units right of the left edge under these conditions,
depending on Config > Misc. 2 > Macro Palette Position (config id 158):

- Dynamic (0): shift while the engaged HP/MP/TP gauge **or the countdown box** is open;
- Static (1): always shift;
- forced off (-1) by the client on narrow UI widths: no shift.

Kuluu `kuluu-render/src/hud/macro_bar.rs` `MacroPaletteLayout::left_inset` considers only the gauge.
The countdown term is filed separately as kuluu-next-ucg3.4.1.

## 6. Kuluu state (source check, main at f058da2f; unchanged at 9befef3e)

- `ffxi-proto` has no 0x075 constant or decoder. `kuluu-session` drops 0x075 in its default dispatch arm.
  The receipt log still records it in buffer opcode lists.
- `kuluu-session` has `ServerVanaClock` (0x00A `game_time`) in the same base as the 0x075 Timestamp.
- No battlefield countdown state, event or plugin exists.
  The status ribbon is `kuluu-render/src/hud/status_ribbon.rs` in `HudRegion::StatusIcons`, a flex row shared with the engaged gauge.
- kuluu-next-ucg3.20 owns the single 0x075 decoder and the shared objective state.
  ucg3.4 owns the countdown presenter and reads that state.

## 7. Open questions

- Which DurationWarn the trial server sends for Charming Trio. Collect the raw body at entry.
- The packet order for voluntary Run away, and the clear's exact body (all-zero or Mode nonzero without 0x01).
- The source mechanism of the status icon offset, and the ribbon position when the gauge and the box show together.
- The macro palette shift under the countdown box (source-derived, not observed).
- The h:mm:ss branch (source-derived, not observed).
