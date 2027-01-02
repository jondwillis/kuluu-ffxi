# Fishing status changes, early bite packet and ground checks

Bead `kuluu-next-dwfc.2`. Contracts `fishing.hook-packet-order`, `fishing.unrelated-phase-none`, `fishing.terminal-requests`, `fishing.missing-geometry` and `fishing.packet-sense`.

## Identity

- Reference: pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`, baseline profile, `--timing`.
- Static read: `FFXiMain.unpacked.dll`, SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`.
- Kuluu: main `9df2669e4`, baseline menu profile, `--timing`.
- Server: local slot with every zone loaded and a c2s packet log. Date 2027-01-02. The host was heavily loaded, so no time below is a timing measurement.
- Characters: Surveythrr (reference) and Surveythrn (Kuluu), Hume M. Willow Fishing Rod 17391, Little Worm 17396, fishing skill set to 20.
- Fishing spot: Selbina, `!exec player:setPos(44.5,1.04142,-44.5,64)`. Dry spot: `(20,-7,-10)` heading 64; both clients print "You cannot fish here." there.
- Evidence: `artifacts/implement-ae58-w18/` (`map-c2s.log`, `s*-ref-tap.json` with c2s 0x110 payloads, `kuluu.log`, `s*.log`, drivers).

## Status rule

Read from the fishing machine at `0x10089100`, with its status table at `0x100897F8`:

1. Statuses 56 to 62 run the normal phases.
2. Statuses 0, 5 to 55 and above 62 end fishing in any phase. The client frees the fight, returns to the wait phase and sends nothing.
   Statuses 6, 38 to 43 and 50 to 53 return before this step, so they leave the phase as it is.
3. Statuses 1 to 4 select the release phase, but only when a second flag is set. Each trial with status 3 sent no packet.

| Input | Reference | Kuluu |
| --- | --- | --- |
| Status 0 during the bite wait (`!exec player:setAnimation(0)`) | No c2s 0x110 | Mode 2 when the old wait ends, then mode 4 |
| Status 0 three seconds into the fight | No further c2s 0x110 in 38 s | Mode 5 (6), mode 3 (300), mode 4 |
| K.O. during the bite wait (`!hp 0`) | No c2s 0x110; stays K.O. with status 3 | Mode 2, then mode 4; own status becomes 0 |

K.O. three seconds into the fight (`!hp 0`), observed 2027-01-02 on the local server with Kuluu `1404ed96f`:
the reference sent no further c2s 0x110 in 45 s, hid the gauge and stayed K.O. with status 3.
Kuluu sent mode 5 (6), mode 3 (300) and mode 4, and its own status became 62, then 0.

One cast for each row. LSB normally also sends s2c 0x052 when it ends fishing, and Kuluu obeys that packet.

## Bite packet rule

Read from the 0x115 handler at `0x1009FD30` and the fish action sender at `0x1009FB50`:

1. The handler stores the packet when no fight record exists. It tests neither the status nor the phase.
2. A later 0x115 is ignored while a record exists.
3. Sending a new fish action drops a stored record.
4. The fight starts from the stored record when the wait ends and mode 2 goes out. The fight clock does not run before that.
5. In the fight phase without a record, the client ignores Enter and Esc.

Trial: fixture `fishing-0x115-fight-golden-intuition100` injected one to three seconds into the wait, a server bite later, then Enter.
The reference sent mode 3 with 100 and intuition 100, so it used the early packet. Kuluu sent 33 and intuition 35, the server's packet.

## Ground checks

- In the fight, the reference repeats the water test of `/fish` every 64 frames. On failure it sends mode 3 (200).
  Trial: a move to the dry spot three seconds into the fight. The reference sent mode 3 (200) about three seconds later. Kuluu sent nothing until mode 3 (300) at the time limit.
  Moves to `(40,1.04142,-44.5)` and to heading 192 at the fishing spot gave up in neither client; both spots accept `/fish`.
- The reference also tests water from mode 2 while it waits for the bite data. [Bite-wait trial](#water-test-in-the-bite-wait).
- `/fish` on the dry spot directly after a zone-in. The reference refused its first accepted `/fish` and each later one.
  Kuluu cast, because its gate passes while the zone collision is not loaded, in two of two zone-ins. In the first it later printed "You didn't catch anything.", and then it refused.

## Water test in the bite wait

Paired trial 2027-01-02, Bead `kuluu-next-dwfc.2.28`. Evidence: `artifacts/implement-ae58-w55/`.

- Reference: the pin and game above, `--timing`. Kuluu `ed1642174` (`build/implement-ae58/kuluu-stage2`), `--timing`.
- Server: local slot, every zone loaded. `FISHING_ENABLE = false` was set after the cast and before mode 2, then reloaded.
  The server then rejects every c2s 0x110, so it sends no s2c 0x115 and no status change, and it logs one line for each rejection.
- Characters: Surveyfour (reference) and Surveyfoun (Kuluu). Six seconds or more after both mode 2 packets, both moved with `!exec player:setPos`.

| Move in the bite wait | Reference c2s 0x110 | Kuluu c2s 0x110 |
| --- | --- | --- |
| Dry spot `(20,-7,-10)` | Mode 3 (para 200) 318 frames after mode 2, then mode 4 24 frames later | None in 47 s |
| Wet spot `(40,1.04142,-44.5)` (control) | None in 47 s | None in 47 s |

- The mode 3 packet reached the server about 2 s after the move command. 318 frames at 30 FPS is five 64-frame periods.
- The reference stayed at status 56. It sent mode 4 without a status change from the server, 0.8 s after mode 3.
- One trial for each move. The host was loaded, so no time above is a timing measurement.
- Not observed: Esc or Enter between mode 2 and s2c 0x115.

## Release after a give-up

Bead `kuluu-next-dwfc.2.29`. Static read of the machine at `0x10089100` in the recomp of the pin above,
unpacked DLL SHA-256 `5c6c462ba3d316c0980687fc4264f58afcd344b3cadf2e4bef3949286c5d5dde`.
Phase bits 8 to 10 of the actor word at `0x13C`: 0 wait, 1 fight with the bite-data wait, 2 result wait, 3 release.

| Mode 3 cause | Phase after mode 3 | Mode 4 |
| --- | --- | --- |
| Esc or Enter in the bite wait before mode 2 (201), `0x100892A1` | release | Without a wait for a status |
| Lost water, before or after s2c 0x115 (200), `0x10089373` | release | Without a wait for a status |
| Esc, Enter or the time limit in the fight, `0x100894B3` | result wait | Only when the status leaves 57 |

- The release phase queues mode 4 at once unless the status is 56 to 62 and a routine `fsh2` to `fsh6` plays.
  So a result status that arrives before the send holds Release until its routine ends.
- The result wait moves to release on statuses 58 to 62, and on any status other than 57.
- Observed: lost water in the bite wait with no server answer, mode 4 24 frames after mode 3.
  Lost water in the fight with an answer, mode 4 108 frames after mode 3 (`artifacts/implement-ae58-w18/s3c-ref-tap.json`).
- Early reel before mode 2 with no server answer, 2027-01-02: mode 4 29 frames after mode 3. Evidence: `artifacts/implement-ae58-w68/`.
  The tap recorded each packet twice, 12 to 15 frames apart, with identical bytes; the server logged one line for each packet.
  By inference, `packet_out` fires when a datagram is built and resends unacknowledged packets.
  So these frame counts are datagram times, in steps of 12 to 15 frames, not the time the client queued mode 4.
- Kuluu uses 24 frames as the delay. Not observed: a fight give-up with no server answer.

## Kuluu check of the fixes

2027-01-02, Kuluu `1404ed96f`, baseline menu profile, `--timing`, local server with every zone loaded. Evidence: `artifacts/implement-ae58-w43/`.

- Status 0 in the wait and in the fight: no further c2s 0x110, and the gauge hidden. K.O. in the wait: no c2s 0x110, status 3 stayed.
- Early 0x115: Enter sent mode 3 with 100 and intuition 100, and the gauge stayed hidden in the wait. After Esc in the wait, the next fight sent intuition 28.
- Dry spot in the fight: mode 3 (200) 2.2 s after the move line. The two wet moves sent nothing.
- `/fish` after a zone-in on the dry spot: "You cannot fish here." in two of two zone-ins, and no cast. A cast at the water spot still worked.

## Fight music and cue

Scenario: `Fishing fight music and bite cue from s2c 0x115 flags`. Paired trial 2027-01-02, Bead `kuluu-next-dwfc.2.26`.

Identity: reference pin `4cb22de1`, game `30261102_0`, `build/reference-sound-log`, `--timing --silent-audio`, `FFXI_SOUND_LOG=1`.
Kuluu main `9df2669e4`, `--timing --sound --master-volume 0.001`. Local server, shim image `xi-survey-shim:73e01519`, Selbina spot above.
Fixture `fishing-0x115-fight-serve-known`; flag bytes 1 and 2 are `render ... --set 0x12:u8=N --name fight-flagN`, named in `fish-fight.cfg`.
One fight for each client and flag byte. The reference 0x115 bodies carried 0, 1 and 2. Evidence: `artifacts/implement-ae58-w26/`.

The Kuluu column is the build before the fix. Kuluu `1404ed96f` played 129, 136 and 129, returned to 112, and requested 41014 only for byte 2.

| Flag byte | Reference song in the fight | Reference after the release | Reference cue | Kuluu |
| --- | --- | --- | --- | --- |
| 0 | 129 | 112 (Selbina) | none | 112 throughout, no cue |
| 1 | 136 | 112 | none | 112 throughout, no cue |
| 2 | 129 | 112 | `se041014` opens at the 0x115 | 112 throughout, no cue |

- The reference opened song 129 or 136 about 2 s after the 0x115. It opened the zone song again about 2 s after Esc, before status 0.
  The host was loaded, so these are not timing measurements.
- The cue sound is in ROM/306/50.DAT, spell effect table file 3705 (`0xAF0 + 0x389`), which holds routine `main`.
- Cue frames, 2027-01-02, flag byte 2, one fight for each client at Kuluu `1404ed96f`: both drew one white glow above the player's head.
  It had the same place and size, and lasted about 1 to 1.5 s in each. The captures were at different Vana'diel times, so its tint is not compared.
  Particle detail below the capture rate of 5 to 8 frames a second is not compared.

Static read:

- At fight start the client writes music slot 7, the fishing slot: song 129 when bit 0 of the flag byte (body 14) is clear,
  song 136 when it is set. Write at `0x100898B5`, table at `0x1035C578`.
- The music selector at `0x10093E50` plays slot 7 when the own status byte is 38 or 57. It skips that branch when the low 12 bits
  of the actor word at `0x10C` are 12; that word is not identified. When the slot is 0, the current song continues (`0x10093F68`).
- When bit 1 of the flag byte is set, the 0x115 handler plays resource `0x389`, routine `main`, on the player (`0x1009FE7B`).
  It does this when the packet arrives. Kuluu starts the cue with the fight, which differs only for an early 0x115.

Unknown: whether the server also sets slot 7.

Stage 4 check, 2027-01-02, Kuluu `0adc25f33`, baseline menu profile, `--timing`, local server with `--why fishing`.
Evidence: `artifacts/implement-ae58-w68/`. Kuluu logs a request when it builds the datagram.

- Dry spot in the bite wait: mode 3 (200) 1.17 s after the move, then mode 4 0.80 s later. Wet control: only mode 2.
- Early reel with no server answer: mode 3 (201), then mode 4 0.51 s later. No mode 2.
- Early reel with a server answer: mode 3 (201), status 62, mode 4 3.69 s later. Not compared with the reference here.
- Fight run to the time limit: mode 2, mode 5 (6), mode 3 (300), mode 4 3.64 s after mode 3.
