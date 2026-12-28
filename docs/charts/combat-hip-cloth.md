# Player hip cloth motion files

Static chart, game 30261102_0 (`build/reference-november` translation and that game's DAT files). No trial.

## Hip cloth in the battle stance and swings

Question: the hip cloth of a player body has its own motion layer. Which motion file does the client take for
that layer in the battle stance and in each swing, by race, waist type, weapon class and off hand?
What plays when the table has no entry?

### Inputs

| Input | Source |
| --- | --- |
| race | actor race, 1 to 8. A value of 9 or more uses race 1. |
| waist type `w` | byte 9 of the `info` chunk (kind 0x45) payload of the worn body model. 0 counts as 1. |
| main motion class `m` | byte 3 of the main weapon model's `info` payload, signed |
| off-hand motion class `s` | byte 3 of the sub model's `info` payload, signed, for a dual wield only |
| dual wield | the sub model index is outside 0x000-0x03F, 0x075-0x08F, 0x1D7-0x1FF, 0x280-0x2BF and 0x49C-0x4AB (empty hand, shields, grips) |
| engaged | actor status 1 |

Body data holds `w` values 0, 1 and 2 (Hume male: 1, 86 and 169 of 256 models).
Hume male main weapon models hold `m` values 0 to 8 and 10.

### Files taken

Each file number below is a file id. The hip cloth files hold only motions whose name ends in `2`
(a few end in `6`). The body files hold the routines and the motions ending in `0` and `1`.

| Layer | One weapon (or shield, or none) | Dual wield, main hand | Dual wield, off hand |
| --- | --- | --- | --- |
| body | `B1[race] + m` | `BM[race] + m` | `BS[race] + s` |
| hip cloth | `W1[race][w] + m` | `WM[race][w] + m` | `WS[race][w] + s` |

In every table, `W[race][1] = body base + 128` and `W[race][2] = body base + 256`.
The image holds these values as separate tables.

| Race | `B1` (0x1035E754) | `BM` (0x1035E7C4) | `BS` (0x1035E78C) | idle base (0x10360410) |
| --- | --- | --- | --- | --- |
| 1 Hume male | 9672 | 40815 | 40431 | 7072 |
| 2 Hume female | 12848 | 42095 | 41711 | 10248 |
| 3 Elvaan male | 16024 | 43375 | 42991 | 13424 |
| 4 Elvaan female | 19200 | 44655 | 44271 | 16600 |
| 5, 6 Tarutaru | 22376 | 45935 | 45551 | 19776 |
| 7 Mithra | 25776 | 47215 | 46831 | 23176 |
| 8 Galka | 28952 | 48495 | 48111 | 26352 |

The hip cloth tables are at 0x1035E768 (`W1`), 0x1035E7D8 (`WM`) and 0x1035E7A0 (`WS`), 18 u16 entries each.

- The hip cloth also has an idle file, `idle base + 3` for `w` 1 and `idle base + 4` for `w` 2.
  The client loads it in the idle state and in the engaged state, and keeps it.
  It holds the movement motions such as `run2`, `mvb2` and `wlk2`. The battle files hold no such motion.
- The battle hip cloth file is loaded on top of it, only when the actor enters the engaged state.
- A one-weapon battle file holds `btl2`, `at02`, `at12`, `at22`, `ind2`, `otd2` and guard and dodge motions.
- A dual main file holds `btl2` and `arN2`. An off-hand file holds `alN2` and no `btl2`.
  Its in/out motions have their own names (`i0a2`, `o1a2` for main; `i1a2`, `o0a2` for off).
- So a swing's hip cloth motion comes from the file of the weapon in that hand: `WM` for the main hand, `WS` for the off hand.

### No entry

- A negative `m` or `s` gives no file number. The client loads no file for that hand, for either layer.
- A file number with no file is skipped. The idle hip cloth file stays loaded.
- Race 1 to 8 (5 and 6 share) have a body and a hip cloth file at every class 0 to 127, both waist types,
  in all three columns. No class in the weapon data reaches an empty entry.
- The tables have no range check above the block of 128.

### Where read

- `0x100D2D70` (hip cloth file number) and `0x100D2E30` (body file number).
- `0x100D16C0` (one weapon) and `0x100D1970` (dual) load the files. `0x100D14C0` is the idle load.
- `0x100D1070` chooses between them. `0x100D1190` maps status to the load state (table 0x100D127C).
- `0x100D0B50` reads the `info` bytes. `0x100D2F60` sets the dual-wield flag.
- File contents: read with a chunk walk of the files that `VTABLE`/`FTABLE` name.

### Unknowns

- The step from a swing routine's motion stage to the `2` motion of the loaded hip cloth file was not followed.
  The pairing rests on the motion names in the files.
- What the hip cloth draws when no loaded file holds the motion that plays.
- Actor status 3 takes the same load path with the idle body file (`idle base + 1 + byte 5` of the sub `info`)
  and the battle hip cloth file. The visible result was not followed.
