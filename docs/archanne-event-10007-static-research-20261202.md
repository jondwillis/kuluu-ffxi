# Archanne event 10007: static research (2026-12-02)

Actor: survey-e1c4-zz76. Static research only. No client launches, no leases.
Beads: `kuluu-next-yxn4.87`, `kuluu-next-yxn4.88`, `kuluu-next-yxn4.89`.

## Identity and provenance

| Item | Value |
|---|---|
| Host | Kuluu Mac (`/Volumes/Kuluu/src/kuluu`), HEAD `1b6cbe9d` |
| Game build | `30261102_0` |
| Zone | Ru'Lude Gardens (243) |
| Event DAT | `ROM/21/52.DAT`, SHA-256 `e73aa76b1a886d772983f5302edd313e127167a8f152af5f759b1b535f2cc330` |
| String DAT | `ROM/25/52.DAT`, SHA-256 `df5de3dbe1fe6da8223b34bc23696336e05a2ce70d47b02cf75d6fb3a5a49e23` |
| Fade scheduler DAT 30904 | `ROM/62/110.DAT`, SHA-256 `780c35aa81b9b0aeac8ed53e3a85adb1e5cb743c58824d9a4c9ad1288e010186` |
| Reference pin | `reference/xi-on-anything` `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, clean |
| Reference image | `generated/FFXiMain.unpacked.dll`, SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`, base `0x10000000` |

The image hash differs from the `5c6c46…` hash in older docs. Addresses below apply to the `9ffe72…` image.

Archanne (`17772665`) is block 110 of the event DAT. The block carries events 65535 and 10007.
Event 10007 has 33 immediate refs and 551 bytes of code.
Scratch tools and the full listing stay out of Git under `artifacts/zz76/`.

Work operand notation in this doc:

- bit 15 set: immediate ref index (`0x80NN` is ref NN).
- below `0x50`: event-local work.
- `0x1000`: query result. `0x1001`: EndPara. `0x1002`-`0x1009`: event parameters p0-p7.

## Event 10007 control flow

1. `0x0001` WAITSCHEDULOR (`0x53`), tag `eton`. `0x000E` turns to the player.
2. `0x0013`: if p6 > p7, show message 10921 and end.
3. `0x0021`-`0x007F`: local mask starts at `0x7E`. Each p_n other than `0xFFFFFFFE` clears bit n+1.
4. `0x0080`: if no category remains, show 10921 and end. Else show 10920 (the price line).
5. `0x0092`-`0x00D1`: with one category left, jump direct to its submenu.
6. `0x00D4`: QUERY menu 12938, default 0, hide mask = local mask.
7. Submenu n (0-5): QUERY menu 12939+n with hide mask p_n.
8. Row 0 or cancel stores EndPara `0x40000000` and ends.
9. Other rows store EndPara `(n * 0x20) | row`, then go to `0x01FD`.
10. `0x01FD`: CANCEL_DISARM (`0x42`), SENDTAG send (`0x43 00`), SENDTAG wait (`0x43 01`).
11. `0x0202`: `02 02 10 11 80 00 10 02`. If update p0 != 0, jump to `0x0210`.
12. `0x020A`: show message 6540 ("You do not have enough gil."), then end at `0x0225`.
13. `0x0210`: the fade (see Q1). `0x0221` waits ref 32 = 60 units. `0x0224` is opcode `0x30`. `0x0225` EXECEND.

### p0 label inversion

The fade runs when the update reply carries **p0 != 0**. p0 = 0 shows message 6540.
These sources label the branches in reverse:

- `scripts/synthetic-provider/fixtures/archanne-memory-recall-10007/Archanne.lua` (`upd[1]` p0 0 is called the fade-out path).
- `docs/fellow-marker-fixtures-zz72-20261202.md` Part A.
- Bead `kuluu-next-yxn4.89` text ("p0=0 fades").

The observations agree with the bytecode. synU=1 sent p0=0 and showed 6540. synU=2 sent p0=1 and faded.
Correct the labels before the next paired trial.

## Q1 (yxn4.89): fade opcode, operands, duration, colour

### Bytecode

`0x0210`: `45 1f 80 f8ffff7f f8ffff7f 66646f31 11 80` (17 bytes), opcode `0x45` LOADEVENTSCHEDULER2.

| Field | Raw | Value |
|---|---|---|
| File work | `0x801F` | ref 31 = 200 → scheduler DAT 30704 + remap(200) = 30904 (`ROM/62/110.DAT`) |
| Actor 1 | `0x7FFFFFF8` | event entity |
| Actor 2 | `0x7FFFFFF8` | event entity |
| Tag | `fdo1` | fade-out scheduler |
| Duration work | `0x8011` | ref 17 = 0, so the authored DAT timing applies |

The authored `fdo1` program in DAT 30904 runs 60 frames (1 s) and ends fully black.
Kuluu test `ffxi-event/src/runner.rs:1881` pins that length; `kuluu-render/src/cutscene.rs:1492-1507` pins the black end.
The script then waits 60 units (`1c 20 80`, 1 s at 60 units/s). No fade-in follows in the script.

### Reference handlers

Dispatcher `f_100bc280` uses jump table `0x100bc960`.

| Opcode | Case stub | Handler |
|---|---|---|
| `0x45` | `0x100bc4b7` | `f_100b44c0`: sets base 30704 and calls shared loader `0x100b4390` |
| `0x1C` | `0x100bc36f` | `0x100b0870` (wait) |
| `0x30` | `0x100bc40f` | `0x100b5620` |
| `0x24` / `0x25` | `0x100bc3af` / `0x100bc3b7` | `0x100b2270` (QUERY) / wait |
| `0x42` / `0x43` | `0x100bc49f` / `0x100bc4a7` | CANCEL_DISARM / SENDTAG |
| `0x48` | `0x100bc4cf` | message |

Observed behaviour of loader `0x100b4390`:

- It reads both actor operands (`0x100afac0`, `0x100afb00`) and checks them against table `0x10481ca0`.
- It reads the fourcc at +0xB and the file work at +1 (`0x100af4b0`).
- With base 30704 it remaps the file number through `0x100b4350`.
- It reads the duration work at +0xF and starts the scheduler at `0x10062e20`.
- It advances the PC by `0x11` (`0x100b44aa`).

Opcode `0x30` (`0x100b5620`) clears flag byte `0x104892b0` and advances 1. Event reset sets it at `0x100aed4f`.
Event-end cleanup `f_100ae3f0` (`0x100ae84c`-`0x100ae874`) clears several state words only while the flag is 1.
So `0x30` keeps that state past the event end. This agrees with the screen staying black after the event.

### Kuluu decode and use

- `ffxi-event/src/vm.rs:241`: `OP_LOADEVENTSCHEDULER2 = 0x45`.
- `ffxi-event/src/vm.rs:2615-2629`: emits `EventCue::Scheduler { dat_id: SCHEDULER_DAT_ID_BASE + dat_id_helper(file), tag, duration }`. Decode is correct.
- `ffxi-event/src/cue.rs:121` (`SCHEDULER_FADE_DAT_ID = 30904`), `cue.rs:171` (`dat_id_helper`).
- `ffxi-event/src/vm.rs:878`: `WAIT_UNITS_PER_SEC = 60`.
- `ffxi-event/src/vm.rs:5836-5841`: test shows `0x30` is skipped as an unknown size-1 opcode. Kuluu has no latch.
- `kuluu-session/src/event_dialog.rs:3230-3236`: a fade-DAT scheduler holds the action for the DAT length. The cue goes to the renderer.
- `kuluu-render/src/cutscene.rs:530-541`: `apply_cue` starts the fade program for DAT 30904.
- **`kuluu-render/src/cutscene.rs:453-456`**: on `ViewerEvent::CutsceneEnded` it calls `fade.release(programs.fade_in())`.
- `ScreenFade::release` (`cutscene.rs` near 199-210) plays `fdi0` (30 frames). Its comment says the fade cannot outlive its event.

Predicted Kuluu result: 1 s fade to black, event end, then a 0.5 s fade-in. The reference stays black.
The divergence is the release at `cutscene.rs:453-456` and the skipped `0x30`. It is not the `0x45` decode.
The zz73 Kuluu log (`artifacts/zz73/nat-launch.log`) shows only `cutscene session closed exit=ScriptEnded`. It does not log scheduler cues.

## Q2 (yxn4.88): menu 12941 rows and mask width

String DAT row counts (row 0 is "Nothing." in each submenu):

| Menu | Rows | Note |
|---|---|---|
| 12938 | 7 | category menu |
| 12939 | 15 | |
| 12940 | 28 | needs bit 27 |
| **12941** | **21** | rows 0-20; row 20 is "Trust (Maat)." |
| 12942 | 11 | |
| 12943 | 5 | |
| 12944 | 12 | |

The masks are 32-bit. Menu 12940 needs bit 27, and EndPara uses a stride of 32 per category.

Kuluu mask handling is 32-bit and has no cap:

- `ffxi-event/src/vm.rs:2399-2411`: OP_QUERY reads the hide mask as a full `u32`.
- `ffxi-event/src/runner.rs:508`: filter is `*id >= u32::BITS || c.hide_mask & (1 << id) == 0`.

**The 16-row cap is in the input path:**

- `kuluu/src/view_native/text_input/mod.rs:2311` (in `handle_dialog_key`, line 2253): `.min(kuluu_render::hud::dialog::MAX_OPTION_ROWS)` clamps the cursor to index 15.
- `kuluu-render/src/hud/dialog.rs:205`: `pub const MAX_OPTION_ROWS: u32 = 16;`. The row pool is spawned at `dialog.rs:284`.

The cap matches the observations. Preset 3 (row 5 hidden) ends at row 16. Preset 2 ends at row 15.
`kuluu-render/src/hud/event_query.rs` (`QUERY_VISIBLE_ROWS = 3`, lines 166-173) is not involved.

## Q3 (yxn4.87): literal `{Num:6}`

Message 10920 contains `0x0A 0x06`, which the dmsg decoder emits as `{Num:6}`.

- **`kuluu-session/src/event_dialog.rs:2404-2409`**: `substitute_nums` resolves `{Num:N}` with `params.get(index)`. A missing index leaves the marker. The doc comment states this intent.
- `event_dialog.rs` test `leaves_num_marker_when_param_missing` (near 5637-5640) pins it.
- `ffxi-event/src/vm.rs:1088-1096`: `params()` returns only `store[2..][..param_len]`. `param_len` is the trigger parameter count (`vm.rs:1044`).
- `EventTrigger.params` is empty for 0x032 (`event_dialog.rs:167-169`). The image default event carries no parameters.

Cause: slot 6 is absent, not zero. The reference reads the zeroed Work_Zone word and prints `0`.
A 0x034 trigger that carries an explicit 0 already prints `0` in Kuluu.
`{PaddedNum:N}` and date markers already read an absent slot as 0 (`event_dialog.rs:2410-2411`).
The Bead framing ("value is 0") is close but imprecise. The fix target is the absent-slot rule for `{Num:N}`.

## Open questions

1. What state the `0x30` latch preserves. Candidates are `0x104840c8` and `0x10486c20`. A live trace can confirm the black-screen owner.
2. Whether Kuluu shows the fade-out then fade-in. A live Kuluu trial with cue logging is needed.
3. Whether the image default trigger is 0x032. The parameter count of the default trigger is unverified.
4. Whether menus beyond 16 visible rows scroll in the reference. Kuluu has no observed reference layout for them yet.
