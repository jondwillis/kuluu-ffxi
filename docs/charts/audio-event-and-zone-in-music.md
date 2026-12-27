# Event music and zone-in music charts

Read from game 30261102_0 (`build/reference-november/generated`, image base 0x10000000).
The music slots, the selector and the track change sequence are in [audio-battle-music-return.md](audio-battle-music-return.md).

## Event music opcodes and the level after an event

Scenario: `audio: Event music opcodes 0xB0/0xB1 (zone 232 event 832) and the music level after an event ends`.

### Question

What does each event opcode do to the music (slot, track, volume, fade time)?
What restores the music and its level when the event ends?

### Rule

0xB0 and 0xB1 are sub-opcodes of event opcode `0x5C`, not opcodes.

| Instruction | Width | Effect |
| --- | --- | --- |
| `5C 0s song` (s = 0..7) | 4 | Slot s takes the song. Its slot volume returns to 127. The selector runs again. |
| `5C 8s song vol` | 6 | Slot s takes the song and the volume (capped at 255). The selector runs again. |
| `5C A0 level time`, `5C A1 level time` | 6 | The playing stream ramps to the gain table value of the level over time/60 s. |
| `5D level time` | 5 | The same ramp. |
| `5C B0 var` | 4 | Writes 1 to the event variable when a stream plays, 0 when none plays, -1 with no sound object. |
| `5C B1` | 2 | When no stream plays, starts the last started song again, at level 127 times the user volume. |
| `9A` | 1 | The script waits until a pending track change has started. |

- A slot change has no fade time of its own. A new song uses the battle chart's change sequence: fade out, gap, then start at the slot volume.
- A slot that takes the song already requested changes nothing audible. A new slot volume for it does not apply.
- A slot that the selector does not use at present changes nothing audible.
- A ramp does not change the slot volume or the track. The level byte is taken modulo 128.
- `B1` ignores the slot volume and any earlier ramp.

After the event:

- The client restores nothing at event end. No event-end path writes the slots or ramps the stream.
- The slots keep the event's songs until the script sets them again, s2c 0x05F writes them, or a zone change resets them.
- A ramped level stays until a new track starts, another ramp runs, or the user changes a volume setting.

Zone 232 event 832 (`ROM/21/41.DAT`):

- The block of actor 0x10E80C8 sets slots 0 and 1 to the chosen song and waits with `9A`.
- It then loops: `B0` into a variable, `B1` when that is 0, a one-unit wait, and a check for the end.
  So a chosen song that stops is started again.
- The block of actor 0x10E80C7 ends the scene with `5C 00` and `5C 01` set to 107, the zone's track.
  This script instruction is what restores the zone music. Neither block ramps the volume.

### Inputs

- The event script operands; each is a constant or an event variable.
- The stream state of the sound object, the last started song, and the user volume factors.

### Where it was read

- Opcode table `f_100bc280`: `5C` is `f_100b6e30` (sub-op byte table 0x100b6f8c, cases 0x100b6f74), `5D` is `f_100b7040`, `9A` is `f_100b6df0`.
- Table entries 0xB0 (`f_100b1fa0`) and 0xB1 (`f_100bba70`) are unrelated to music.
- Stream query `f_10247d20`, restart `f_100378b0`, ramp `f_10037a30`, `f_10247da0`, commands `f_1024cee0` and `f_1024ca70`.
- Change request `f_10037350` drops a request for the song already requested. User volume setters `f_100372a0`, `f_100372e0`.
- Writers of the slot table 0x10487194: reset `f_10093720`, zone-in `f_10094190`, s2c 0x05F `f_100999f0`, `f_100b6e30`.

### Unknowns

- Whether the stream reports "not playing" when a song that does not loop reaches its end.
- Which of the offered songs in event 832 end by themselves, and how the loop ends on screen.
- Real ramp duration (the mixer tick is a sleep plus work) and the loudness curve of the gain table 0x10389ab8.
- Whether a routine or scheduler stage in a scene also changes music (`f_1024ee80`, `f_10251660` call the music functions).
- Which packet reaches the second ramp handler `f_10099a20`.

## Zone-in music override

Scenario: `audio: Zone-in music override to track 70 and the zone 724 track selector`.

### Question

At a zone entry, which conditions replace the server's track, and with what?

### Rule

The zone-in handler copies the five songs of s2c 0x00A into slots 0 to 4. It then applies these, before the selector runs:

- Slot 5 (dead) is always 111.
- Monstrosity: slots 2 and 3 (solo and party battle) become 70. Day, night and mount songs stay.
  It applies when the `IsMonstrosity` field of 0x00A (offset 0x7E) is not 0, or the main job is 23.
- Mog House: the selector plays slot 6, song 126, instead of every other slot.
  It applies when the 0x00A login state (offset 0x80) is 1, 4 or 5.
- Exception: with `MyroomMapNumber` (offset 0xAA) equal to 724, the Mog House plays by the normal selection of the server's songs.

724 is a Mog House model number, not a zone id.
A later s2c 0x05F writes any slot, including 2, 3 and 6, and these conditions do not apply again until the next zone entry.
The LSB server sends `IsMonstrosity` 31 for a monstrosity character. It never sends Mog House model 724.
It sends login state 1 with model 729 in the Feretory, so the client plays 126 there.

### Inputs

- s2c 0x00A: login state, `MyroomMapNumber`, `IsMonstrosity`, `MusicNum[5]`.
- The main job byte from s2c 0x061.

### Where it was read

- 0x00A handler `f_100fae40`: field copies from 0x100fb032, login state switch (table 0x100fb790), flag 0x100 set through `f_100fc2d0`.
- Zone-in `f_10094190`: Mog House branch 0x10094261 to 0x1009435d, song copy 0x10095240, override 0x10095267.
- Monstrosity test `f_10097d50`; job byte 0x104867f0, written by `f_100994a0`. Selector `f_10093e50`.

### Unknowns

- Whether the job byte already holds the new job at the first zone entry after login.
- Which Mog House uses model 724.
- Whether a job change without a zone change reapplies track 70. No such slot write was found.
