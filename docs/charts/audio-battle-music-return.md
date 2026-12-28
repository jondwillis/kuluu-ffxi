# Battle music and zone track return charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Return of the zone track after battle

Scenario: `audio: Music level and position when the zone track returns after battle: ramp and restart versus continue`.

### Question

When the player disengages, does the zone track start again or continue?
What fades, over what time and by what law, and is there a delay? Does engaging use the same rule?

### Rule

Selection, run every frame:

- Zone music is slot 0 from Vana'diel hour 6 to 17 and slot 1 otherwise.
- Player status 1 (engaged) selects slot 2 when the party walk finds one entry, else slot 3.
- The client acts only when the selected slot holds a different song from the one it last selected.
  Equal songs in the zone and battle slots mean that nothing changes.

Engage (zone track to battle track):

- The client discards all saved song positions.
- It saves the zone track's current stream position, then starts the fade-out.
- The battle track starts from its beginning, at the full slot volume, with no fade-in.

Disengage, when the zone slot now selected is the slot that battle replaced:

- The battle track fades out. Its position is not saved.
- The zone track continues from the position saved at the engage. The saved position is used once.
- The zone track starts at the full slot volume. The client asks for a 60-frame volume ramp after the start,
  but the target equals the start level, so nothing fades in.

Both directions use one sequence, with no crossfade:

1. The mixer lowers the old track linearly in decibels over 50 mixer ticks. A tick is one 16 ms sleep plus work.
   The gain table gives about -2.9 dB at full volume and -44.6 dB at the fade target, with centred pan.
2. The game waits until a 60-unit frame countdown goes below zero (about 1 s; a unit is 1/60 s, at least 1 per update).
3. It sets the volume to zero, waits five more updates, and stops the stream.
4. On the next update it opens the new file and plays it. The new track starts about 1.1 s after the switch.

Cases that restart the zone track from its beginning:

- The Vana'diel hour crossed 6 or 18 in battle, so the other zone slot is selected. This also applies when both hold one song.
- The slot changed from 2 to 3 or back during battle, and the two slots hold different songs.
- Any s2c 0x05F arrived during battle, for any slot. It forces a new selection, which discards the saved position.
  The battle track is not restarted when its song is unchanged.
- The previous selection was not slot 2, 3 or 7, for example the mount slot 4 or slot 5.

Quick disengage, before the battle track has started:

- A new request deletes the pending one, so the battle track never plays.
- The zone track, part faded, fades out again, stops, and reopens at the position saved at the engage.

### Inputs

- Player entity status (offset 0x170). Status 1 is engaged.
- Five u16 song slots from s2c 0x00A: day, night, solo battle, party battle, mount. Client constants fill slot 5 (111) and slot 6 (126).
- s2c 0x05F: u16 slot at +4 (ignored when 8 or more) and u16 song at +6.
- Per-slot volume, 127 unless changed. The song id at offset 0x14 of the BGW header keys the saved position.
  220 of 225 installed `music*.bgw` files have the id of their file name there.

### Where it was read

- Selector `f_10093e50`, run by the frame routine `f_10096640` and after zone-in by `f_10094190`; reset `f_10093720`.
- Previous slot byte 0x104840cf, saved zone slot 0x104819a4, last selected song 0x104840cc, slot table 0x10487194, volumes 0x1048673c.
- s2c 0x05F handler `f_100999f0`. s2c 0x00A slot copy in `f_10094190` near 0x10095240.
- Change request `f_10037350`; request task states `f_10037400` (jump table 0x10037708), destructor `f_10037760`.
- Command queue `f_1024d690` and `f_1024d7a0` (table 0x10389ce0): 6 stop, 7 play, 8 and 9 volume ramps,
  10 save position `f_1024cf20`, 11 discard positions `f_1024cf50`.
- Stream open `f_1024c5f0` (restores the position), decoder `f_10248f70`, ramp tick `f_1024a110`, gain `f_10249f30`,
  gain table 0x10389ab8, tick thread `f_10247250`.
- Host: `runtime/portable/dsound.c` applies `SetVolume` in decibels; `runtime/portable/k32.c` honours `Sleep`.

### Unknowns

- How far the saved position is ahead of the audible position. The client saves the decoder position, not the play cursor.
- The real length of the fade on screen time, because it depends on the tick sleep, and how the fade sounds.
- When the client changes its own status after a disengage: before or after the server reply.
- Who sets the battle hold flag 0x10481c9c (`f_1008db40`) to any effect. The selector clears it before use
  unless the value behind 0x10457bd8 is 0x60; that case was not followed.
- Which party members the walk `f_100e8cc0` and `f_100e8db0` counts (trusts, alliance).
- What a slot with song 0 or a missing file does.
- Event opcodes and the seek command (12) that also change slots, volume or position.
- The five installed files whose header id differs from the file name.
- The volume setting that moves the start level. Recorded logs show -298 and -538 hundredths of a decibel.
- Why one zone-change log reads "fades in from -4351", a level near the fade target. It was not a battle return.

## Defeat slot

Static read, 2026-12-28, game 30261102_0. No client was run.

Question: what starts and ends the defeat track?

### Rule

- The selector takes slot 5 while the own entity live status is 2 or 3. It does not read HP.
- A packet status change fills only a pending status.
- The entity update copies it to the live status when the actor transition allows it.
- So an early raise accept does not stop the track while the K.O. and raise routines run.
- The track stops when the live status changes, after the usual slot-switch fade.

### Where it was read

Selector `f_10093e50`, dead test `f_10097a60`, pending status +0x16c (`f_1009d0f0`), live status +0x170.
Apply step `f_1008e9a0`, transition `f_1008b460`, actor ready test `f_100d12d0`.

### Unknowns

The branch of `f_1008b460` that completes a dead to idle change was not traced.
