# Emote files of an alter ego with an NPC model

Read from game 30261102_0 (`build/reference-november/generated`, image base 0x10000000).

Scenario: `Emote packet names an alter ego with an NPC model: it plays the emote motion while linked`.

## Question

An NPC model has no race in its look. Which number selects its emote file, and which alter egos play nothing?

## Rule

The number is the race byte of the actor. For an NPC model, the `init` routine of the model file sets it with stage `0xB7`.
The value is 1 to 8, in the order of the look race. Server updates keep it
([Trust race](effects-stages-and-commands-ignored.md#trust-race-stage-0xb7)).

| Actor | Emote file |
| --- | --- |
| Equipped look, and client look size 6 | the race of the look; 9 and above count as 1 |
| NPC model with the alter ego flag and race 1 to 8 | the file of that race |
| NPC model with the alter ego flag and no race | none, but see the shared files below |
| NPC model without the alter ego flag | none, whatever its race is |
| Client look size 7 | as an NPC model |

The emote file is the base of the race plus the file offset of the emote:

| Race | Base | Waist file, body waist byte 1 | Waist file, body waist byte 2 or more |
| --- | ---: | ---: | ---: |
| 0 and 1, Hume male | 10056 | 10120 | 10184 |
| 2, Hume female | 13232 | 13296 | 13360 |
| 3, Elvaan male | 16408 | 16472 | 16536 |
| 4, Elvaan female | 19584 | 19648 | 19712 |
| 5, Tarutaru male | 22760 | 22824 | 22888 |
| 6, Tarutaru female | 22984 | 23048 | 23112 |
| 7, Mithra | 26160 | 26224 | 26288 |
| 8, Galka | 29336 | 29400 | 29464 |

- The waist file is a second file, always 64 or 128 after the first. It holds only the clips of slot 2, such as `che2` and `bow2`.
- It loads for each actor of the first two rows, a player included, when the signed waist byte of the body is above 0.
  Without it, slot 2 keeps the idle clip.

An actor that gets no file there can still use a shared NPC emote file, with or without the alter ego flag:

| Actor | Base |
| --- | ---: |
| NPC model 24 | 57305 |
| Client look size 7 with models 1976 to 1995 or 2003 to 2010 | 57241 |
| All others, and doors and transports outside the two lists | none: the emote has no motion |

## Blocking cases of a named alter ego

- The emotes are not linked, or the emote is `/aim` or `/bell`.
- The entity has no alter ego flag, is not loaded or drawn, is hidden or defeated, or its id differs from the packet.
- Its entry names the wrong actor index. The client finds the actor by index and then compares the id.
- Its call-in routine `spop` still waits. The field at `+0x8c4` of the model object holds the name of that routine.
  The model build sets it for an actor that arrives with its effect, and the client clears it when the routine starts on the loaded model.
  So an emote in the short time between the call and the burst is dropped, not delayed.

## Stock alter egos

The 122 alter egos of the LSB server all have an NPC model. 71 have a race: Hume male 9, Hume female 12, Elvaan male 12,
Elvaan female 5, Tarutaru male 9, Tarutaru female 6, Mithra 11, Galka 7.
The other 51 have none and play no emote, for example Lion (3011), Prishe (3017), Aldo (3034), Maat (3037) and Iroha (3111).
The full list is `artifacts/implement-ae58-w20/trust-races.json`, made by `trusts.py` beside it.

## Observation

Reference only, 2027-01-02, one packet that names both alter egos (synthetic provider, not LSB-produced behaviour):

| Actor | Race byte | `/cheer` frame extent | `/bow` frame extent |
| --- | ---: | ---: | ---: |
| Naji (3001) | 1 | 46 | 38 |
| Kupipi (3002) | 6 | 45 | 37 |
| Player, Hume male | 1 | 46 | 38 |

- Each extent is one less than the frame count of the clip in the file of that race.
- All three have waist byte 2 and played slots 0, 1 and 2.
- An earlier trace fits too: Zazarg (3028, race 8) has extents 45 and 38 (`artifacts/implement-ae58-w4/fix12-ref.json`, `fix1-ref.json`).

## Other uses of the race byte

- The weapon skill files and the server routine files of an NPC model use the same byte. Kuluu applies it there (kuluu-next-dwfc.4.69).
- The eye height of the camera lock takes 0.8 for race 5 and 6. Only the own character reaches it.
- No other motion file of an NPC model was found to depend on it. Ability and item motion files skip an NPC model (0x100d1070).

## Where read

- Emote file: 0x100d1c80. Case table 0x100d1f1c, race bases 0x1035e7fc, waist bases 0x1035e80e, shared bases 0x1035e834.
- Race byte: read by 0x10084420 at entity `+0xef`, set by 0x10084740 from stage `0xB7` (0x1005c1fb), cleared by the 0x00E handler at 0x1009c9be.
  The override of 0x10084420 exists only in the class at 0x1032e710, which no entity update builds.
- Shared file number: entity `+0xf6`, set at 0x1009cb2a, 0x1009ce1b and 0x1009ce45.
- Alter ego loop: 0x100a0992 to 0x100a0a95. Waiting routine: set by 0x100c56e0 from 0x1008f948, started and cleared at 0x100d113c.
- Live: `artifacts/implement-ae58-w20/live-race-bytes.txt`, `race-emo12-ref.json` and `race-emo1-ref.json`.

## Unknowns

- The 51 alter egos without a race, and the shared NPC files, were read and not tried.
