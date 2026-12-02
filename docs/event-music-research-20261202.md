# Event music research (census gap 157)

Survey worker `survey-e1c4-zi`, 2026-12-02. Owner Bead: `kuluu-next-zm81`.
Census gap 157: "Cutscene and event music changes".
This is static research. No client ran. No scorecard or census file changed.

## Sources

- Reference pin `reference/xi-on-anything` at `4cb22de`. Build 2026-11-02, game `30261102_0`.
- Generated C: `generated/all/funcs_003.c`, `funcs_010.c`, `funcs_012.c`. Unpacked image: `generated/FFXiMain.unpacked.dll`.
- The recomp is evidence only. This document describes behavior. It does not reproduce recomp code.
- Game event DATs: zone event file id is 5820 + zone, through `FTABLE.DAT`.
  Examples: zone 231 is `ROM/21/40.DAT`, 232 is `ROM/21/41.DAT`, 245 is `ROM/21/54.DAT`.
- LSB packet header `vendor/server/src/map/packets/s2c/0x060_musicvolume.h` (wire layout hint only).
- Reused paired evidence (2026-12-01, survey-485f-w18). Not repeated here:
  - `docs/cutscene-music-paired-observations-20261201.json`.
  - Scorecard rows: zone-master cutscene music (matched), script 0x5D fade (`kuluu-next-4srj`),
    cutscene end timing (`kuluu-next-x9qz`), zone-change fade (`kuluu-next-zm81.20`),
    battle, party, mount, Mog House, day/night, Orchestrion rows (matched), `/mutebgm` (`zm81.17`).
  - `docs/survey-485f-h6-seasonal-gate-research-20261201.json:49` (handler registration list).
- Legacy `research/XIClient` citations in `kuluu-render/src/audio.rs` stay unverified.
  The findings below give canonical addresses for the same contracts.

## Findings

### F1. Music state

- The client keeps 8 music slots. Track ids are u16 at `0x10487194[slot]`.
  Slot volumes are bytes at `0x1048673c[slot]`.
- Slot meaning: 0 zone day, 1 zone night, 2 solo battle, 3 party battle, 4 mount,
  5 defeat, 6 Mog House, 7 fishing or minigame.
- Game init `f_10093720` (`funcs_010.c:81410`) sets all tracks to 0 and all volumes to 0x7f.
  It sets current track `0x104840cc` to 0xFFFF and current slot `0x104840cf` to 8.

### F2. Paths that write a slot

1. Zone-in `f_10094190` (`funcs_010.c:85278`).
   - It copies 5 u16 values from the zone record into slots 0-4 (loop `0x10095240`-`0x1009525c`).
     This is 0x00A body offset 0x52 (packet offset 0x56), "MusicNum".
   - It sets slot 5 to track 111 (`0x1009525e`). Defeat music is fixed in the client.
   - If predicate `0x10097d50` is true, it sets slots 2 and 3 to track 70 (`0x10095270`-`0x1009527b`).
     The predicate is true when 0x00A body offset 0x84 (packet 0x88) is non-zero,
     or when byte `0x104867f0` equals 0x17. Neither field is identified yet.
   - Mog House branch: slot 6 is track 126 (`0x1009434d`).
     In zone 724 it sets flag `0x10481b3d`, which disables the Mog House priority.
2. Packet 0x05F, handler `0x100999f0` (`funcs_010.c:128637`), registered at `0x1009465b`.
   - Wire: offset +4 u16 slot, +6 u16 track. Slot 8 or above is ignored.
   - It writes the track and sets the current track to 0xFFFF. It does not change slot volume.
3. Event opcode 0x5C subs 0x00-0x07 and 0x80-0x87 (F5).
4. Slot 7 writers `0x10088c4f` and `0x100898b5`. They pick track 129 or 136
   from tables `0x1035c564` and `0x1035c578`.
- No other writer exists. The client does not save or restore slots at event start or end.

### F3. Audible slot selector

- `f_10093e50` (`funcs_010.c:83710`) runs every frame from `f_10096640` (`0x10096baf`).
  It also runs during events. Event status 4 does not count as battle.
- Priority:
  1. Slot 6 in a Mog House, except zone 724.
  2. Slot 5 when the player is dead (`0x10097a60`).
  3. Slot 4 when mounted and slot 4 is not 0.
  4. Slot 7 when player status is 0x26 or 0x39 and the sub-state is not 0xC.
     If slot 7 is 0, the selector keeps the current music.
  5. Slot 2 (solo) or slot 3 (party) when engaged, or when the party-claim flag `0x10481c9c` is set.
     The flag is set at `0x1008deb8` for a party-claimed mob within 45.0 (`0x1032e6bc`).
     It is cleared each frame (`0x10096a36`) and in the selector (`0x10093f12`),
     except in the `/battlebgm` any-party mode.
  6. Slot 0 for Vana'diel hours 6 to 17, else slot 1.
- Play step:
  - No action when the slot's track equals the current track.
  - Return from battle or minigame (previous slot 2, 3 or 7) to the saved zone slot
    uses a "resume" request: fade time 60 and ramp time 60.
  - Every other change sends sound command 0xb, then requests fade time 60, ramp time 0.
  - Both use the music-change task (F4).

### F4. Music-change transition

- Request `0x10037350` (`funcs_003.c:96822`). It ignores a request for the track already requested
  (`0x10464af4`). It replaces any running change task. Fade time has a minimum of 30.
- Task update `0x10037400` (`funcs_003.c:97134`, jump table `0x10037708`):
  1. Optional save command 0xa on resume. Fade-out command 9 over the fade time.
  2. Wait the fade time. Send command 9 with time 0. Wait 4 frames.
  3. Stop command 6.
  4. Start the new track at slot volume (`0x100382a0`). Record it in `0x10464af0`.
  5. On resume only, ramp to the target volume over the ramp time (command 8).
- Normal result: fade-out of 60 ticks (about 1.0 s), about 4 frames of silence, stop,
  new track at full slot volume with no fade-in.
- The same task serves zone, battle, mount, 0x05F and event 0x5C changes.
- Cross-checks with stored evidence:
  - Zone change (w18 row): 1 s fade-out, stop, new track about 0.2 s later at full level.
  - 232 cs17: event song 159 was requested about 35.41 s and started at 36.68 s (1.27 s).
- Command time units appear to be 1/60 s. This is inferred from 1.0 s and 1.73 s observations.

### F5. Event VM music opcodes

- Dispatcher `f_100bc280` (`funcs_012.c:120763`), table `0x100bc960`.
- Operands with bit 0x8000 index the event block's immediate table.
- 0x5C MUSIC, `0x100b6e30` (`funcs_012.c:82397`). Sub-byte table `0x100b6f8c`, jumps `0x100b6f74`:

  | Sub | Operands | Effect | Length |
  |---|---|---|---|
  | 0x00-0x07 | track u16 | Slot (sub & 7) gets track, volume 0x7f, forced reselection | 4 |
  | 0x80-0x87 | track u16, volume u16 | Slot gets track, volume min(v, 0xff) | 6 |
  | 0xA0, 0xA1 | volume u16, time u16 | Live stream volume through `0x10037a30` | 6 |
  | 0xB0 | work var | Stores stream play status (`0x10247d20`) | 4 |
  | 0xB1 | none | Restarts the current track if the stream exists but is stopped (`0x100378b0`) | 2 |
  | other | | Returns without advance | 0 |

- 0x5D MUSICVOLUME, `0x100b7040` (`funcs_012.c:83025`). Operands volume, time. Length 5.
  It changes only the live stream volume. Slot volumes do not change.
  The level persists until the next track start.
- 0x9A MUSICREADWAIT, `0x100b6df0` (`funcs_012.c:82297`). It yields each frame
  until the current track equals the current slot's track and no change is pending.
  Then it advances 1 byte. It holds the event for the full transition (about 1.07 s).
- 0x69 and 0x6A set sound-effect group gains (`0x100b7a60`, `0x100b7af0`). They do not touch music.

### F6. Volume composition

- `0x10037a30` (`funcs_003.c:99943`) acts only if music is enabled (`0x10464aa5`) and a stream exists.
  It sends command 8 with volume x Config gain x mute gain.
- Config Music gain `0x103527f4` is set by `0x100372a0` (callers `0x101abc98`, `0x1019f47c`).
  The option applier `0x101abc20` uses option 10.
- Mute gain `0x103527f8` is set by `0x100372e0`. `0x1007f6c6` sets 0 after message 0x147 (`/mutebgm`).
  `0x101abca5` and `0x1019f46c` set 1.0.
- A track start or restart uses gain x 127 (`0x1032b34c`).

### F7. Packet 0x060

- Handler `0x10099a20` (`funcs_010.c:128706`), registered at `0x10094667`.
- Wire: offset +4 u16 time, +6 u16 volume. It calls `0x10037a30`, as for 0x5D.
- LSB defines the packet but does not send it. A test needs injection.

### F8. Event DAT usage (game `30261102_0`)

- 2778 events use "0x5C slot, then 0x9A". 52 use "0x5C 0x8x, then 0x9A".
- 154 events use 0x5C 0xA0 or 0xA1 (for example zones 102 and 182).
- 0x5C 0xB0 and 0xB1 appear in 4 events:
  - zone 210, actor 0x010D210D, event 210
  - zone 232, actor 0x010E80C8 (index 200), event 832, offsets 131 and 143
  - zone 236, actor 0x010EC170, event 479
  - zone 239, actor 0x010EF162, event 579
- Zone-master (0x7FFFFFF0) events that set slots 0 and 1, then use 0x9A:
  - 232 event 4: song 230 (offset 129)
  - 230 event 23: song from immediate 0x36, then 0x9A
  - 230 events 78, 38, 888; 231 events 51, 38; 245 events 70, 22, 154
- The paired events 231 cs70, 232 cs17, 232 cs22 and 245 cs33 contain no 0x9A.
  The stored evidence therefore does not cover 0x9A.

## Kuluu today

- `ffxi-proto/src/map.rs:770` and `:772` name 0x05F and 0x060.
- `kuluu-session/src/session/mod.rs`:
  - `1488-1495`: 0x00A MusicNum fills slots 0-4. Correct.
  - `2148-2155`: 0x05F slot and track. Correct.
  - `2156-2163`: 0x060 reads +4 as slot and +6 as volume. The reference uses +4 as time.
- `kuluu-render/src/audio.rs`:
  - `resolve_audible_slot` (`:261`) uses the reference priority. Zone 724 is not handled.
  - Defeat track 111 and Mog House track 126 match. The party-claim radius 45 matches.
  - No slots 2 and 3 override to track 70.
  - `drain_music_events_system` (`:535`) resets all slot gains on `CutsceneEnded`. The reference does not.
  - `apply_bgm_system` (`:597`) crossfades 1.5 s out and 1.5 s in (`BGM_FADE_SECS`) for every change.
- `ffxi-event/src/vm.rs`:
  - `3030-3061`: 0x5C handles 0x00-0x07, 0x80-0x87, 0xA0 and 0xA1.
    0xB0 and 0xB1 return `Unimplemented`. `ffxi-event/src/runner.rs:563` then stops the event.
  - `3063`: 0x5D emits a music volume change.
    `kuluu-session/src/event_dialog.rs:1817-1836` applies it to all slots with no ramp (`kuluu-next-4srj`).
  - `3125`: 0x9A advances at once.

## Trial recipe

- Server: xi-trial for rows P1-P5, P7-P9. The lock server for P6 (0x060 injection).
- Leases: `BEADS_ACTOR=<actor> python3 scripts/lease.py` for one trial account pair and the server clock.
- Reference: instrumented build in `/Volumes/Kuluu/src/xi-ref-audio` (pin `4cb22de` with
  `scripts/reference-patches/silent-sound-diagnostics.patch` and `silent-sound-volume-log.patch`).
  Launch `scripts/run-reference.py --reference-profile baseline --silent-audio` with `FFXI_SOUND_LOG=1`.
  Verify effective settings first.
- Kuluu: `scripts/run-client.py --sound` with private `audio.json` master 0.0,
  `RUST_LOG=audio=info,kuluu_session::event_dialog=debug`.
- Normalize both logs with `scripts/audio-event-log.py`. List event blocks with `scripts/event_dat_blocks.py`.
- Packet trace: Kuluu logs "0x05F MUSIC packet" and "LOGIN MusicNum". Event opcodes are client-local and send no packet.
  No reference packet logger exists; `scripts/fault_proxy.py` logs faults only.
- Scenarios:
  1. `!zone 232`, `!cs 4` (song 230, then 0x9A). Measure the fade, stop and start times,
     and the delay from song start to the next dialog. Repeat `!zone 230`, `!cs 23`.
  2. Engage and disengage a mob in zone 230. Record the fade-out and resume ramp for P2.
  3. Zone 232 NPC actor 0x010E80C8 (index 200), event 832, for 0xB0 and 0xB1.
     `!cs 832` may need that NPC as target. Find the NPC name first.
  4. `!zone 245`, Lower Jeuno cs104 branch with no restore. Use `!addtime` to cross the 06:00 or 18:00 boundary for P8.
  5. Repeat 232 cs17 and record the stream volume after the event ends for P5.
  6. Lock server: inject 0x060 with time 120 and volume 32. Confirm a 2 s ramp on the live stream.
- Avoid the w18 confound: drive dialog with a fixed, logged Enter cadence.

## Proposed rows

All rows are proposals for family `audio`. None is added to the scorecard here.

| # | Proposed row | Status | Reason class | Mechanism |
|---|---|---|---|---|
| P1 | Event song change (0x5C): about 1 s fade-out, stop, new song at full level, no fade-in | different | needs-fix | Shared music-change transition task |
| P2 | Battle and mount swaps use the same fade-out; return to zone music uses a 60-tick resume ramp | unverified | undecided | Same task, resume variant |
| P3 | 0x9A holds the event until the new song plays (about 1.07 s) | different | needs-fix | Event VM wait on transition state |
| P4 | 0x5C 0xB0 reads stream status; 0xB1 restarts a stopped track | missing | needs-fix | Event VM opcodes plus stream status query |
| P5 | 0x5D level persists until the next track start; no reset at event end | different | undecided | Live stream volume, separate from slot volume |
| P6 | Packet 0x060 sets live stream volume with a time (+4 time, +6 volume) | different | needs-fix | Session decode fix plus stream volume ramp |
| P7 | Zone-in sets battle slots to track 70 on the 0x00A 0x84 flag or mode 0x17 | missing | undecided | Zone-in slot defaults |
| P8 | No client restore at event end; event song stays until zone-in or 0x05F | unverified | undecided | Slot ownership (no snapshot) |
| P9 | Zone 724 sets the Mog House flag without Mog House music priority | missing | undecided | Selector exception |

- P1 shares its mechanism with `kuluu-next-zm81.20` (zone change). One transition owner fixes both.
  Keep separate rows because the triggers are independently testable.
- P5 interacts with `kuluu-next-4srj` (ramp shape). P5 covers only persistence and scope.
- Status "different" for P1 and P3 rests on static evidence and Kuluu source. A paired trial must confirm it.

## Open questions

1. Resume path: does command 0xa/0xb resume the zone track position, or restart it?
2. Command 8 and 9 time unit: 1/60 s is inferred, not proven.
3. Identity of 0x00A body offset 0x84 and of mode byte `0x104867f0` value 0x17.
4. NPC names for the four 0xB0/0xB1 events. `vendor/server` is partial.
5. Meaning of player status 0x26 and 0x39 and sub-state 0xC for slot 7.
6. Source and trigger of slot 7 tracks 129 and 136.
7. The cs17 "rise" from -9896 to -4595 hundredths dB during fade-out after a 0x5D duck.
8. cs70 event-song onset (+11.4 s reference vs +2.2 s Kuluu) is still confounded by Enter cadence.
