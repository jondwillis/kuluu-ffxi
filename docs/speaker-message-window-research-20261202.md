# Speaker message windows (spoolmsg, splmsg2): static research

Census gap: "Speaker message windows (spoolmsg, splmsg2) while the log is hidden or covered".
Owner Bead: `kuluu-next-0v2r` (Match the Log Window mode and the full-screen log).

## Provenance

- Actor: `survey-e1c4-yk`. Date: 2026-12-02. Host: Mac mini (`JonathaMini8044.lan`).
- Method: static reading of the generated C and its per-instruction assembly comments. No client launch.
- Reference pin: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
- Game: 30261102_0. `generated/build.json` build `2026-11-02`.
- `generated/FFXiMain.retail.dll` sha256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- `generated/FFXiMain.unpacked.dll` sha256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`. Image base 0x10000000.
- Local reference changes: none read. The `instantchat` addon patch is noted below; it is not baseline.
- Evidence status: static only. Every rule below needs a paired live trial before any scorecard row moves.

### Relation to earlier research

`docs/speaker-gmtell-trigger-research-20261201.md` (actor `survey-d4e1-w10`) found that the trigger is Chat Filters Hold.
Its Hold mode table agrees with this build.
Its sink-class locators do not resolve in the current generated tree.
That doc records an unpacked image sha256 that starts `5c6c462ba3d316c0`; the current image starts `9ffe724c`.
Use the locators in this document for the current tree.

## Locators

| Item | Address | Role |
|---|---|---|
| `spoolmsg` layout name | 0x1037094c | Speaker window for log 1 |
| `splmsg2` layout name | 0x10370960 | Speaker window for log 2 |
| `rem4line` / `rem4li2` | 0x10370924 / 0x10370938 | Related reminder windows (modes 0x98, 0xBE) |
| `fulllog` | 0x103709a4 | Full log layout |
| Menu registry entries | 0x1037397c / 0x103739a8 | `spoolmsg` / `splmsg2` (stride 0x2c) |
| Sink object globals | 0x1057938c / 0x10579390 | `spoolmsg` / `splmsg2` instances |
| Chat display | f_10129090 | Builds the line, then routes held lines to both sinks |
| Line attribute builder | f_10128850 | Sets speaker state at record +0x12; Hold jump table 0x10128bd8, index 0x10128c18 |
| Hold mask copy | f_101ac000 | Copies config 0x34 to chat manager +0x6404c |
| Chat Filters load / save / draw | f_10199520 / f_10199560 / f_101995a0 | Configs 0x32, 0x33, 0x34, 0x35, 0x47 |
| Chat Filters cycle / row state | f_10199650 / f_10199810 | Row table 0x1037aaf0, 4 bytes per row |
| Sink base class | ctor f_10138360, vtable 0x10334be0 | Shared list, draw and update |
| `spoolmsg` class | ctor f_10138220, vtable 0x10334b40 | Add slot 0x48 f_10138260; close slot 0x4c f_101382b0 |
| `splmsg2` class | ctor f_101382c0, vtable 0x10334b90 | Add slot 0x48 f_10138300; close slot 0x4c f_10138350 |
| Sink add | f_101383d0 | Wraps text, appends entries (ctor f_10138980, 0x150 bytes) |
| Sink promote | f_101385e0 | Marks pending entries shown, starts the slide |
| Sink draw | f_101384f0 | Bottom-up rows through shared row draw f_101636c0 |
| Sink frame update | f_10138670 (vtable slot 10) | Position, timers, open/close, height, pruning |
| Entry timer tick | f_101389e0 | Subtracts frame ticks; expires at 0 |
| Sink active test | f_10138950 | Open and not closing |
| Log objects | 0x10622af4 / 0x10622af8 | Log 1 (ctor f_10162e20) / log 2 (ctor f_10163150); built in f_10166d40 |
| Log scroll | f_10163b30 | Promotes a held line at 0x10163c6c |
| Log frame update | f_10163cb0 | Keep flag; row reservation at 0x101640f8 |
| Log mode change | f_10163070 | Mode 5 closes the sinks, opens `fulllog` |
| Log line time setter | f_10164470 | Config 0x11 (log 1), 0xC6 (log 2); constants 0x1032ad38 (3.0), 0x1032ace8 (60.0) |

## Rules found

### 1. Channels and trigger

- A line goes to the speaker windows only when its speaker state is 2 ("held").
- The state is 2 when the line's channel has its Chat Filters row set to Hold.
- The window does not open because the log is hidden or covered. Hold is the only trigger in this build.
- The display routine sends a held line to `spoolmsg` and then to `splmsg2`. Both receive the same text and attributes.
- Hold mask bits (config 0x34) map to log modes as follows.

| Hold bit | Mask | Log modes | Chat Filters row |
|---|---|---|---|
| 0 | 0x001 | 1, 9 | Say |
| 1 | 0x002 | 2, 3, 0x0A, 0x0B | Shout |
| 2 | 0x004 | 4, 0x0C | Tell |
| 3 | 0x008 | 5, 0x0D | Party |
| 4 | 0x010 | 6, 0x0E | Linkshell |
| 5 | 0x020 | 7, 0x0F | Emotes |
| 6 | 0x040 | 0xD2 | none |
| 7 | 0x080 | 0xD3, 0xD4 | Unity |
| 8 | 0x100 | 0xD5, 0xD6 | Linkshell 2 |
| 9 | 0x200 | 0xDB, 0xDC | Assist J |
| 10 | 0x400 | 0xDD, 0xDE | Assist E |

- Yell has no Hold bit. Its row cycles OFF and ON only.
- Modes 0x98 and 0xBE get state 1. That state feeds `rem4line` / `rem4li2`, not the speaker windows.
- The display routine exits early in two cases. The first is a display flag test combined with modes 0xC8–0xC9. The second is chat manager +0x64050 equal to 1. Held lines on those paths do not reach the sinks.

### 2. Chat Filters cycle

- Row states: OFF (shown), ON (filtered), Hold. The Tell row also uses config 0x47 for extra states.
- Say, Shout, Emotes, Assist J and Assist E cycle OFF → ON → Hold → OFF.
- Tell, Party, Linkshell, Linkshell 2 and Unity have no OFF bit in the row table. They cycle between shown and Hold.
- Row order: Say, Tell, Party, Linkshell, Linkshell 2, Assist J, Assist E, Unity, Emotes, Shout, Yell. This order matches the Kuluu page.

### 3. When a held line becomes visible in the window

- A held line first prints in the log as usual. The sink stores it as a pending entry.
- The log scroll step promotes the pending entry to shown under two conditions.
  - The log is full: alive rows are at least (maximum rows − panel rows).
  - The held line sits in the bottom panel-row region and is about to scroll out.
- Promotion clears the line's held state in the log, so one line promotes once.
- Each entry's timer starts at arrival and runs while it is pending. If the line does not scroll out within its time, it never appears in the window.
- Effect: a held line stays readable for about one line time, even when a flood of other lines pushes it out of the log.

### 4. Layout

- The window belongs to its log. `spoolmsg` follows log 1; `splmsg2` follows log 2.
- Each frame, the window takes its position from the owner log's layout.
- The window reserves rows inside the log area. The log draws max(reminder rows, speaker rows) fewer rows, capped at 4, and offsets its rows by 16 units per row.
- Rows are 16 units high. Height is (shown count × 16) + 4.
- Text starts 4 units from the left edge. The newest line is at the bottom; older lines stack upward.
- At most 4 rows are shown. A fifth row draws only during the slide-in step.
- A new row slides in from an 8-unit offset that falls 4 units per frame.
- Height grows 8 units per frame and shrinks 2 units per frame toward its target.
- The row text uses the same row draw routine as the log. Text, sender format and channel colour therefore match the log line.
- Long text wraps to log 1's width. `splmsg2` also wraps to log 1's width (log 1 is hard-wired). Up to 64 wrapped segments per line.

### 5. Lifetime

- Each entry's timer is one log line time in frames.
- The line time is config 0x11 (log 1) or 0xC6 (log 2) in seconds, floored at 3.0 s, times 60. A value of -1 for log 2 copies config 0x11.
- This line time is the Log Window Resize Time. Kuluu's measured formula 3.07 + 1.027 × level s agrees with the 3 s floor.
- An entry expires when its timer reaches 0. Expired entries and entries older than the 8 newest are deleted.
- When no shown entries remain, the window starts a 20-frame close. When entries arrive, it starts a 20-frame open.
- The window does not draw while closing or hidden. No per-row alpha fade was found; disappearance follows the window close state.
- While the panel is active, the log does not idle-shrink. The log's alive time budget stops decaying. The same keep applies when the oldest visible line is held and the sink still holds those lines.

### 6. Dismissal

- Timer expiry and the 8-entry cap remove rows.
- Switching log 1 to mode 5 (full log) closes the speaker windows and opens `fulllog`.
- Close for `splmsg2` (f_10138350) closes the `spoolmsg` layout name, not `splmsg2`. The full log therefore closes `spoolmsg` twice and leaves `splmsg2` open. This looks like a reference defect.

### 7. Config options

| Option | Config | Effect |
|---|---|---|
| Chat Filters Hold per row | 0x34 (mask), 0x47 (Tell extras) | Enables the window for that channel |
| Chat Filters OFF bits | 0x32, 0x33, 0x35 | A filtered line never prints, so it is never held |
| Log 1 Resize Time | 0x11 | Entry lifetime for `spoolmsg` |
| Log 2 Resize Time | 0xC6 (-1 copies 0x11) | Line time of log 2 |
| Log 1 / log 2 maximum rows | 0x0F / 0xB7 (4–24) | When the log counts as full |
| Log 1 / log 2 minimum rows | 0x10 / 0xB8 | Idle-shrink floor |
| Log mode (full log) | log mode 5 | Closes `spoolmsg` |

- Configs 0x9C and 0xC5 call an unidentified log routine. Their link to the panel is unknown.
- The recomp host's `instantchat` addon patches 0x10163b5c in the log scroll routine (`patches.json`). It changes scroll behaviour near the promote step. Keep it off for baseline trials.

## Open questions

1. Exact panel edge: top or bottom of the log frame, in screen terms. The row offset suggests the panel occupies the log's lower rows.
2. Whether the close or open state shows a visible fade, or only clips.
3. Whether `splmsg2` shows when log 2 is disabled, and whether its width follows log 1.
4. Whether the `splmsg2` close defect is visible after the full log closes.
5. The Tell row's config 0x47 states and their effect on Hold.
6. Which channel uses log mode 0xD2 (Hold bit 6, no row).
7. How the `instantchat` addon changes promotion.
8. How log 2's Resize Time (0xC6) affects `splmsg2`. Entries take the line time of their owner log, which is not yet confirmed for log 2.

## Kuluu comparison

Kuluu sources read: `kuluu-render/src/hud/chat_panel.rs`, `kuluu-render/src/hud/chat_log_settings.rs`, `kuluu-render/src/hud/config_page/list.rs`, `kuluu-render/src/hud/config_page/list_pages.rs`, `kuluu-render/src/hud/config_page/list_presenter.rs`, `kuluu/src/view_native/config_pages/server_fields.rs`.

| # | Difference | Kuluu now | Suggested status | Reason class |
|---|---|---|---|---|
| K1 | No speaker window | `ChatPanelPlugin` has no held-line panel. No consumer reads the Hold row state. | missing | `needs-fix` |
| K2 | Hold does not pin the log | `ChatPanelDecay` keep and hold inputs track interaction, not Chat Filters Hold. | different | `needs-fix` |
| K3 | Hold rows are not reserved inside the log | The log always draws its full row count. | missing (part of K1) | `needs-fix` |
| K4 | Chat Filters cycle | All 55 rows use `ListStates::Tri` (OFF → ON → Hold). The reference gives Tell, Party, Linkshell, Linkshell 2 and Unity a shown ↔ Hold cycle, and Yell OFF/ON only. | different | `needs-fix`; likely owned by the Chat Filters rows |
| K5 | Hold on the wire | `filter_words` treats Hold like OFF in 0x0DB. That matches the reference only if Hold is client-side. Not yet confirmed. | undecided | `undecided` |
| K6 | `splmsg2` close defect | Kuluu has no second window. | undecided | `undecided`; possibly `intentional` / `reference-defect` after a trial |
| K7 | Hold bit 6 has no row | Kuluu has no row either. | note only | none |

Kuluu already matches the inputs the window needs. Row order matches, and the Resize Time formula matches the line-time rule.

## Live paired scenarios (two characters on xi-trial)

Use the launcher baseline profile with `instantchat` off. Lease the trial accounts first. Character A observes; character B sends.
Record Chat Filters and Log Window settings before each scenario and restore them after.

1. Basic hold. On A, set Say to Hold and Resize Time to maximum. B sends one `/say`, then quickly sends at least 10 lines on a non-held channel. Expect the `/say` line to stay visible in a panel row inside A's log after it scrolls out.
2. No flood. Same setup. B sends one `/say` only. Expect no panel: the line expires in the log before it scrolls out.
3. Lifetime. Repeat scenario 1 at minimum Resize Time. Expect the panel row to vanish after about 3 s from arrival.
4. Cap. B sends more than 8 held lines in a flood. Expect at most 4 visible rows, newest at the bottom, and the oldest dropped.
5. Colour and format. Hold Shout or Linkshell instead of Say. Expect the panel row to keep the log's colour and sender format.
6. Full log. During scenario 1, open the full log on A. Expect `spoolmsg` to close. With log 2 enabled, check whether `splmsg2` stays.
7. Log 2. Enable log 2 and repeat scenario 1. Record the `splmsg2` position, width and lifetime.
8. Cycle. On the Chat Filters page, press Enter repeatedly on Tell, Party and Yell. Record each state sequence.
9. Idle hide. With reactive log on and a panel row showing, wait without input. Expect the log not to shrink until the panel closes.

Pair each scenario with the same Kuluu run once K1 is implemented. Until then, score Kuluu against scenarios 1–9 as missing.
