# Event message prompt codes 7F 31 to 7F 38: static research

Bead: `kuluu-next-f6s0.18.54`. Survey worker `survey-e1c4-zz34`, 2026-12-02.
This is static research only. No client was launched. A paired live trial is still necessary.

## Provenance

- Host: Mac mini. Static reading only.
- Reference: `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`. The tree has no local changes.
- Game build: `30261102_0`. `FFXiMain.dll` sha256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Unpacked image: `generated/FFXiMain.unpacked.dll`, sha256 prefix `9ffe724cc88e61a1`. Image base `0x10000000`.
- Evidence source: `generated/all/funcs_*.c` and the per-instruction comments in that output.
  The C was read as evidence. This document describes behaviour in our own words. It does not copy code.
- DATs: `build/game-installs/30261102_0`, read-only. File ids were resolved through `VTABLE*.DAT` and `FTABLE*.DAT`.
  - Zone dialog DAT id: zone + 6420 (zone < 256), or zone + 85335.
  - Event DAT id: zone + 5820 (zone < 256), or zone + 84735.
  - The container layouts come from `ffxi-dat/src/dmsg.rs` and `ffxi-dat/src/event_dat.rs`.
- Message-to-event mapping: a byte scan of each event block for the message opcodes 0x1D, 0x48 (id at +1), 0x2B, 0x49 (id at +5) and 0xB0 (id at +10).
  The id resolves through the block reference table when bit 15 is set.
  The event id is the nearest event tag offset at or before the hit. This is a locator, not a decoder. A live trial must confirm each scene.
- The scan scripts stayed in the session scratchpad. They are not in Git.

| DAT | Path | sha256 prefix |
| --- | --- | --- |
| Bastok Mines (234) dialog | `ROM/25/43.DAT` | `61bcf27839f318fc` |
| Bastok Mines (234) event | `ROM/21/43.DAT` | `abd18df934dc2248` |
| Bastok Markets (235) dialog | `ROM/25/44.DAT` | `9aaca73d825a0437` |
| Bastok Markets (235) event | `ROM/21/44.DAT` | `d4522597d72509e6` |
| Southern San d'Oria (230) dialog | `ROM/25/39.DAT` | `d76c2d2a57fabe36` |
| Southern San d'Oria (230) event | `ROM/21/39.DAT` | `9af8ffee2523e77e` |
| Northern San d'Oria (231) dialog | `ROM/25/40.DAT` | `dda11dcc09f75c4e` |
| Northern San d'Oria (231) event | `ROM/21/40.DAT` | `447ec72a25469870` |
| Lower Delkfutt's Tower (184) dialog | `ROM/24/121.DAT` | `5bc38e6b97aa2a38` |
| Lower Delkfutt's Tower (184) event | `ROM/20/121.DAT` | `5008f94b40a16816` |
| Bastok Markets [S] (87) dialog | `ROM/24/24.DAT` | `af46792092e8015a` |
| Bastok Markets [S] (87) event | `ROM/20/24.DAT` | `0c9b287646536554` |

## Guest address locator

| Role | Address |
| --- | --- |
| Text expander. It copies prompt codes through unchanged | `f_100c1650`; 0x7F case at `0x100c17b9`; subcode index `0x100c2b38`, jump table `0x100c2a90` |
| Segment splitter. It cuts the text at the next prompt and sets the wait | `f_101280f0`; jump table `0x101285fc` |
| Message start (allocate, first segment) | `f_10127d80` → `f_10128050` |
| Chat-mode routing of modes 0x96/0x97 to the two event message managers | `f_10128f40`, compare at `0x101291af`; managers `0x104e3308`, `0x104e330c` |
| Confirm test (bit 1 and key 5) | `f_10127d10`; sound through `f_10037f50` |
| Timer tick (bit 2) | `f_10127d30` |
| Advance to the next segment | `f_10127f20` |
| End of message, next queued message | `f_10127e00` |
| Abort the whole queue (cancel key 6) | `f_10127e90` |
| Segment append to the window and the log | `f_10137a70` |
| Window clear (bit 0x4000) | `f_10137c00` |
| Window frame update | `f_101380d0` (vtable slot 0x28) |
| Window key handler | `f_10138030` (from slot 0x18, `f_10137ff0`) |
| Panel draw (4 rows) | `f_10137f40` |
| Row glyph draw | `f_101636c0` → `f_10163710` → `f_10163870`; image `[0x10622af0]` |
| Log glyph draw (line state 1) | `f_101638b0`; line state clear `f_1012a720` |
| Frame delta in sixtieths of a second | `f_10014cf0` |
| Window classes | base vtable `0x10334af0`; `rem4line` `0x10334a50`; `rem4li2` `0x10334aa0` |
| Message-active flag | `0x104893b8`; set to 1 by `f_100b2100` and `f_100b2200`; cleared by `f_10127e00` |
| MESWAIT (opcode 0x23) | `f_100b2dd0` |
| Opcode 0xB4 subcode 5 (auto-confirm) | `f_100b0a00`, case at `0x100b0c4a` |

## The observable rule

### Life of one event message

1. A message opcode prints a line with chat mode 0x96 or 0x97. It sets the message-active flag `0x104893b8` to 1.
2. The router sends modes 0x96 and 0x97 to two message managers. Each manager owns one window: `rem4line` (log 1) and `rem4li2` (log 2).
3. The manager allocates a message and calls the splitter for the first segment.
   The first segment is added to the window and printed to the chat log at once.
4. The splitter reads the text up to the next 0x7F byte. That 7F code ends the segment and sets the wait (table below).
5. When the wait ends, the client calls the splitter again on the rest of the text.
   - If the rest is empty, the message ends. An empty rest also includes a bare `7F 31` right after the previous prompt.
   - Otherwise the next segment is appended below the previous rows. Codes with bit 0x4000 clear the rows first.
6. When the message ends, the next queued message becomes current. If the queue is empty, the window closes and the flag returns to 0.
7. MESWAIT (opcode 0x23) holds the event script while the flag is 1. So the script continues only after every segment of the message has ended.

### Wait per prompt code

The splitter writes a mode word and a 64-bit tick count. A tick is 1/60 s.
Bit 1 of the mode word means "confirm advances". Bit 2 means "timed".
The timer subtracts the whole part of the frame delta in sixtieths, at least 1 per window update. At 30 FPS that is 2 per frame. It advances when the count reaches 0 or less.

| Code | Bytes | Mode | Ticks | Waits for confirm | Auto-advances | Confirm skips the timer |
| --- | --- | --- | --- | --- | --- | --- |
| no code before NUL | – | 0x8003 | 0 | – | yes, on the first window update (about one frame) | – |
| `7F 31` | 2 | 0x8001 | 0 | yes | no | – |
| `7F 32` | 2 | 0x4002 | 0 | no | yes, first update; clears the rows | no |
| `7F 33` | 2 (and a following 0x07 is skipped) | 0x4001 | 0 | yes; clears the rows on advance | no | – |
| `7F 34 NN` | 3 | 0x8002 | NN × 60 | no | after NN s | **no** |
| `7F 35 NN` | 3 | 0x8003 | NN × 60 | yes | after NN s | **yes** |
| `7F 36 NN` | 3 | 0x0002 | NN × 60 | no | after NN s | **no** |
| `7F 37` | 2 | 0x0001 | 0 | yes | no | – |
| `7F 38 NN MM` | 4 | 0x8002 | NN + 256 × MM (raw ticks, not × 60) | no | after the ticks | **no** |
| other 7F subcode | – | 0x8003 | 0 | – | the message ends at that point | – |

- NN is in whole seconds for 7F 34/35/36. The splitter multiplies it by 60.
- 7F 38 holds raw sixtieths. DAT values confirm it. `94 02` (660) is 11 s, `E0 01` (480) is 8 s, `38 04` (1080) is 18 s. `C8 00` (200) is 3⅓ s.
- 7F 34 and 7F 36 differ only in bit 0x8000. No reader of bit 0x8000 was found.
- Static total for the Bastok opening narration (table below): 54 s of timers. The live record `docs/event-mines-opening-live-observations.json` saw about 55 s.

### Text that a prompt ends

- A segment is the text from the cursor to the next 7F prompt code. The splitter prints it to the chat log and appends it to the window.
- After `7F 31`, the splitter wraps the text at the log 1 width. If there is a fifth wrapped line, it shows four lines first.
  The rest comes as the next segment after confirm. The continuation gets the colour prefix and, for mode 0x96, a two-space indent.
- The window shows at most 4 rows, 16 units apart. The window height follows the row count.
- A timed code in the middle of an entry (for example `A 7F 36 02 07 B 7F 31`) shows A, waits 2 s with no skip, then appends B below A and waits for confirm.
- A bare `7F 31` right after a timed code (for example `text 7F 34 01 7F 31`) has no effect. The segment after the timer is empty, so the message ends after 1 s without confirm.
- A param byte can be 0x00. `7F 34 00 7F 31` and `7F 38 C8 00` consume that NUL as the param. The splitter continues after it.

### Input

- The window key handler pages the view by 4 rows when more than 4 rows exist. Then it sends key 5 to the manager.
- Key 5 advances only when the current mode has bit 1. A sound plays on that advance.
- Key 6 aborts the whole queue only while the cancel marker `0x10486c20` is 1. It sets the message-active flag to 2 and closes the layout. MESWAIT then sets its abort flags.
- The frame update also sends key 5 when input action 0x3E is tested (`f_10124f00(0x3e, 0x8b, 5, -1)`). The physical input is not confirmed. It is probably a mouse click.
- Opcode 0xB4 subcode 5, param 0, sets an auto-confirm flag (window +0x60) on both windows. While set, the window sends key 5 every frame. Param 1 clears it.
  So in that mode, 7F 31 and 7F 35 lines advance on the next frame.

### Glyph

- Each segment append stores a glyph flag on the window. The panel draw puts the glyph after the last row only when that flag is 1.
- For the second and later segments, the flag is bit 1 of the mode: 7F 31, 7F 33, 7F 35, 7F 37 and the no-code case.
- For the first segment of every message the flag is always 0. The start path clears the mode word before it reads it.
  This is a static oddity. A live trial must check it.
- The glyph image is the first image element of the log layout. It is drawn at the row text end minus 9, clamped inside the row, at row y plus 4, with colour 0x80808080.
- The chat log draw also puts the glyph on the first log line in line state 1 (header modes 0x98 and 0xBE). Every event segment line starts in state 1. The advance clears it.
  So, statically, the log marker shows on timed lines too, until they advance.

## DAT census, game 30261102_0

Scope: 294 zone dialog DATs that parse. Counts are prompt code occurrences in the displayed text of each entry.

| Code | Occurrences | Note |
| --- | --- | --- |
| 7F 31 | 1,276,613 | standard confirm |
| 7F 32 | 0 | |
| 7F 33 | 3 | zones 100 (2) and 233 (1) |
| 7F 34 | 11,240 | NN 1: 10,728 (mostly battlefield system lines); NN 0: 249 |
| 7F 35 | 1,233 | NN 1 to 8 |
| 7F 36 | 623 | mostly in the middle of an entry |
| 7F 37 | 0 | |
| 7F 38 | 84 | zones 281, 291, 261, 36, 277, the unity crystal line in each city |

Entry shapes that contain a timed code (7F 34/35/36/38):

| Shape | Entries |
| --- | --- |
| One segment, then a bare 7F 31 | 12,010 |
| One segment, the timed code ends the entry | 559 |
| Text after a timed code, final 7F 31 after text | 456 |
| Text after a timed code, then a bare 7F 31 | 6 |
| Text after a timed code, a timed code ends the entry | 25 |

## Candidate scenes

"Zone block" means the event is in the zone actor block (actor 2147483632) or the zone director block.
Such events start with GM `!exec player:startEvent(N)` in that zone, as the Bastok opening trial did.
NPC-block events need that NPC as the event entity. The trial worker must confirm the launch.

| Variant | Zone | Event | Actor | Message ids | Text and code | Solo scene |
| --- | --- | --- | --- | --- | --- | --- |
| 7F 34, ends the entry | 234 Bastok Mines | 1 | 17735681 (director) | 10480–10488 | nine narration subtitles; NN 5, 7, 7, 5, 7, 7, 6, 5, 5 | `!zone 234`, `!exec player:startEvent(1)`. Already run live (`docs/event-mines-opening-live-observations.json`) |
| 7F 34 NN + bare 7F 31 | 230 Southern San d'Oria | 75 | zone block | 9090, 9092 | "Hmm." `7F 34 01 7F 31` | `!zone 230`, `!exec player:startEvent(75)` |
| 7F 34 NN + bare 7F 31 (alt) | 236 Port Bastok | 70 | 17743962 | 7435 | "Incoming ship! Everyone off the bridge!" `7F 34 01 7F 31` | NPC-block event; confirm the launch |
| 7F 34 00 + bare 7F 31 | 234 Bastok Mines | conquest guard event (scan gives 32761) | 17735687 Crying Wind, I.M. | 11251 | "I will set your home point here." | trigger the guard; confirm the branch |
| 7F 35 NN + bare 7F 31 | 184 Lower Delkfutt's Tower | 28 | zone block | 7662–7666 | "Hello, my name is Luto Mewrilah." `7F 35 04 7F 31` | `!zone 184`, `!exec player:startEvent(28)` |
| 7F 35 (alt, city) | 234 Bastok Mines | 6002 | 17735872 Bountibox | 16122 | `7F 35 01 7F 31` | NPC-block event |
| 7F 36 in the middle | 87 Bastok Markets [S] | 34 | zone block | 12728 | "..." `7F 36 01 07` "Is it possible ..." `7F 31` | `!zone 87`, `!exec player:startEvent(34)` |
| 7F 36 in the middle (alt, city) | 234 Bastok Mines | 120 | 17735710 Abd-al-Raziq | 14218 | "..." `7F 36 02 07` "What a relief..." `7F 31` | NPC-block event |
| 7F 38 | 231 Northern San d'Oria | 30035 | 17723826 Unity_Master | 18743 | "The crystal resonates deep within your soul!" `7F 38 C8 00` (3⅓ s) | NPC-block event; also in 230/232/234–241 |
| no prompt | 235 Bastok Markets | 8700 | 17739860 Home Point #1 | 6504, 6507, 6501 | no 7F code | Home Point #1 trigger. Already run live (`docs/event-homepoint-live-observations.json`): the line and the next menu appeared together |

## Kuluu comparison

Kuluu sources read: `ffxi-dat/src/dmsg.rs` (`StringDat::prompt`, `DialogPrompt`), `ffxi-event/src/runner.rs`,
`kuluu-session/src/event_dialog.rs` (`arm_auto_advance`, `tick`, `step`), `kuluu-render/src/hud/dialog.rs`,
`kuluu/src/view_native/text_input/mod.rs` (`confirm_dialog_choice`) and `ffxi-event/src/vm.rs` (opcode 0xB4).

| # | Reference (static) | Kuluu | Status |
| --- | --- | --- | --- |
| 1 | `text 7F 34/35 NN 7F 31` ends after NN s. The bare 7F 31 gives an empty segment. 12,010 entries | `prompt()` returns `Manual` because the last code is 7F 31. Kuluu waits for Enter | differs |
| 2 | 7F 34, 7F 36 and 7F 38 ignore confirm | Enter sends `EndEventChoice` on any frame, so it dismisses an Auto frame | differs |
| 3 | 7F 35 accepts confirm or the timer | Auto frame, Enter accepted. Matches when 7F 35 ends the entry | matches statically |
| 4 | A timed code in the middle shows the first part, then appends the rest | One frame with the whole entry, `Manual` | differs |
| 5 | 7F 38 NN MM waits NN + 256 × MM sixtieths, no skip | `Manual` (waits for Enter) | differs |
| 6 | `7F 34 00 7F 31` ends after about one frame | `Manual` | differs |
| 7 | No code: ends after one window update. The text stays in the chat log | `Unprompted`, 0 s auto-advance | close; frame-level timing not compared |
| 8 | 7F 31 text over 4 wrapped lines pages by 4 rows | No paging found in `kuluu-render/src/hud/dialog.rs` | unverified |
| 9 | 7F 32/33 clear the rows | Treated as `Manual`; no row clearing. No 7F 32 in DATs; 3 7F 33 entries | low priority |
| 10 | Opcode 0xB4 subcode 5 toggles auto-confirm on both windows | 0xB4 05 is stepped over as a 3-byte no-op | differs |
| 11 | Panel glyph only on later segments with bit 1. Log marker on every state 1 line | "▼ Enter to continue" on every Manual frame. Nothing on Auto frames | unverified until the live trial |
| 12 | Timer counts whole sixtieths per window update, at least 1 | `f32` seconds, decremented by the session tick | close; per-line overhead not compared |

Note on row 12: each reference line also spends some frames on message start, removal and MESWAIT.
That can explain part of the 1.6 s lead in `kuluu-next-f6s0.18.47`. This is a hypothesis.

## Open questions for the live trial

1. Does the first segment of a message show the panel glyph? The static result says no.
2. Does the chat log marker show on timed lines while they wait?
3. Which physical input is action 0x3E?
4. What does bit 0x8000 change, if anything (7F 34 against 7F 36)?
5. Is a line with no prompt visible for one frame before the next opcode runs?
6. How many frames pass between the timer end and the next line, including MESWAIT?
7. Where does the `rem4line` window draw during the Bastok narration? The record says "unboxed white text at the left". This matches a panel placed by opcode 0x67/0x68 while the log is hidden.

## Paired trial steps

Use the baseline reference profile and verify effective settings first. Use Kuluu with `--graphics-profile saved` and matched settings, because this is a timing trial.
Lease the account, the ports and the server clock with `scripts/lease.py`. Record host, game hash, reference commit and settings.

1. Bastok Mines event 1 (7F 34 ends the entry). Do not press keys. Record the frame of each subtitle start and end. Expect NN s plus a small overhead per line.
   Repeat and press Enter once in each subtitle. Expect no early advance in the reference.
2. Southern San d'Oria event 75 (7F 34 01 + bare 7F 31). Do not press keys. Expect the reference to continue after 1 s. Kuluu currently waits.
3. Lower Delkfutt's Tower event 28 (7F 35 04 + bare 7F 31). Run once with no input: expect 4 s per line. Run once pressing Enter at about 1 s: expect an early advance.
4. Bastok Markets [S] event 34 (7F 36 in the middle). Record whether the second part appears below the first after 1 s, and whether Enter during that second changes anything.
5. Northern San d'Oria event 30035 (7F 38 C8 00). Expect 200 ticks (3⅓ s) and no skip on Enter.
6. Bastok Markets Home Point #1 event 8700 (no prompt). Record the frames between the line and the menu.
7. In each step, capture the panel and the chat log at each wait. Record the glyph position for the first segment and for later segments.

## Proposed follow-up work

These are proposals for the parent. Each needs its own Bead with an owner and checks.

- Prompt policy per segment: split entries into segments at each prompt code. Give each segment its own wait (confirm, timer, or both) from the table above.
- Confirm gating: Enter advances only 7F 31/33/35/37 segments and no-code segments. 7F 34/36/38 ignore it.
- Bare 7F 31 after a timed code ends the message after the timer.
- 7F 38 raw sixtieths timer.
- Opcode 0xB4 subcode 5 auto-confirm flag.
- 4-row paging for long 7F 31 segments, and row clearing for 7F 32/33.
- Glyph placement after the live trial answers questions 1 and 2.
