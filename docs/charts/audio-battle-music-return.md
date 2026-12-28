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

Static read, 2026-12-28, game 30261102_0. No client was run for it. The times below come from earlier paired runs.

Question: what starts and ends the defeat track, and the grey name of a defeated actor?

### Rule

- The selector takes slot 5 while the own entity live status is 2 or 3. It does not read HP.
- The name colour takes the defeated row on the same test, for every actor.
- A packet status change fills only a pending status.
- The entity update copies it to the live status on the first update when both tests pass:
  1. The actor's busy count is zero.
  2. The actor has no model or motion load outstanding. Look types 3, 4 and 5 skip this test.
- No branch is special for dead to idle. The transition function has no state to step from a defeat, so it passes at once.
- So a Raise ends the defeat when the busy stage of the Raise action ends, not when the get-up routine ends.
- That stage is routine command `0x20` in `main` of the Raise effect file. It starts at frame 0 and holds the target.

| Raise effect | File | Hold (frames at 60 per second) | `stnd` starts | `stnd` ends |
|---|---|---|---|---|
| Raise | 3311 | 230 (3.83 s) | 29 | 229 |
| Raise II | 3312 | 260 (4.33 s) | 57 | 257 |
| Raise III | 3296 | 268 (4.47 s) | 64 | 264 |
| Arise | 3647 | 320 (5.33 s) | 64 | 264 |

- For the first three, the hold ends 1 to 4 frames after the get-up routine. For Arise it ends 56 frames after it.
- The get-up routine `stnd` holds no busy stage of its own.
- The status byte is a second condition. The LSB server clears it on the first tick later than 2 s after the accept.
  That is before the hold ends, so the hold decides. With no Raise action, such as a script that restores HP, the byte decides.
- The track stops when the live status changes, after the usual slot-switch fade.

### Check against the measured times (Raise III)

| Event | Rule | Measured |
|---|---|---|
| Name leaves grey, from the start of `std0` | (268 - 64) / 60 = 3.40 s | 3.52 to 3.77 s |
| Defeat track stops, from the K.O. | routine start 0.96 s + 4.47 s + about 1.2 s fade and stop = 6.6 s | 6.68 s |

- The routine start is the Raise sound at 1.26 s less its authored 18 frames.
- The end of `main` at frame 320 is excluded. It would give 4.27 s and 7.5 s.
- The name record is docs/solo-combat-paired-observations-survey-b64a-w109-20261227.json.

### Other status changes and other actors

- The gate is one function for every actor, so another player's name follows the same rule on each observer.
- It covers every status change, not only a defeat: sit, rest, engage, disengage, mount and the fishing states.
  Leaving some of these also steps extra states, such as the sheathe after a battle.
- A start of a defeat waits for the same count, so a swing that still holds its target delays the grey name and the track.
- A count that does not change for 1800 ticks (30 s) is cleared.
- An action packet also raises the count of its actor and targets while its file loads. The routine start lowers it again.

Confidence: high for the gate and the Raise hold, because the code, the DAT data and two measured times agree.

### Where it was read

Selector `f_10093e50`, name colour `f_1008db40`, dead test `f_10097a60`, pending status +0x16c (`f_1009d0f0`), live status +0x170.
Apply step `f_1008e9a0`, transition `f_1008b460` (count test at 0x1008b49b, pass at 0x1008c39f), actor ready test `f_100d12d0`.
Busy count +0x11c (`f_10083320`), its timer +0x11e, raise `f_100a4140`, lower `f_100a4160`.
Stage `0x20` at 0x1005a367, task `f_100601f0`. Load hold `f_100a9230`, released by `f_100a8fb0`.

### Unknowns

- No run logged +0x16c, +0x170 and +0x11c per frame, so the frame of the change is computed and not observed.
- The measured name time is 0.12 to 0.37 s later than the rule. The frame interval of the capture and the ready test were not separated.
- An event can set its own status (+0x174). It passes the same gate, but no event case was followed.
- A flag on the actor's model (+0x100) skips the count test. It comes from entity +0x1d0 bit 10, whose source was not read.
- The delay that a killing swing adds to the start of the defeat was not measured apart from the track fade.
- When a retail server clears the status byte after an accept.
