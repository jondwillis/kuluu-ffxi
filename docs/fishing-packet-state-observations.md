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
3. Statuses 1 to 4 select the release phase, but only when a second flag is set. The trial with status 3 sent no packet.

| Input | Reference | Kuluu |
| --- | --- | --- |
| Status 0 during the bite wait (`!exec player:setAnimation(0)`) | No c2s 0x110 | Mode 2 when the old wait ends, then mode 4 |
| Status 0 three seconds into the fight | No further c2s 0x110 in 38 s | Mode 5 (6), mode 3 (300), mode 4 |
| K.O. during the bite wait (`!hp 0`) | No c2s 0x110; stays K.O. with status 3 | Mode 2, then mode 4; own status becomes 0 |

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
- `/fish` on the dry spot directly after a zone-in. The reference refused its first accepted `/fish` and each later one.
  Kuluu cast, because its gate passes while the zone collision is not loaded, in two of two zone-ins. In the first it later printed "You didn't catch anything.", and then it refused.

## Fight music and cue

Scenario: `Fishing fight music and bite cue from s2c 0x115 flags`. Static read only; no trial.

- At fight start the client writes music slot 7, the fishing slot: song 129 when bit 0 of the flag byte (body 14) is clear, song 136 when it is set. Write at `0x100898B5`, table at `0x1035C578`.
- The music selector plays slot 7 while fishing. When the slot is 0, the current song continues. Selector at `0x10093F68`.
- When bit 1 of the flag byte is set, the 0x115 handler plays resource `0x389`, routine `main`, on the player.
- Kuluu decodes the flag byte and no code uses it. Its fishing slot is filled only by s2c 0x05F, so the song does not change.

Unknowns: how the cue looks or sounds, when the song returns to the zone song, and whether the server also sets slot 7.
