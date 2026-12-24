# Event VM opcode surface (kuluu-next-f6s0.67)

Static survey, 2026-12-04. No client was launched. Kuluu `ffxi-event` was read only.
No game asset, recomp output or raw dump is in this document.

## Identity

| Item | Value |
| --- | --- |
| Reference | `reference/xi-on-anything` pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` |
| Reference image | `generated/FFXiMain.unpacked.dll` (SHA-256 `5c6c462b...5dde`) |
| Kuluu | `ffxi-event/src/vm.rs`, `vm/scene.rs`, `opcode_meta.rs` at the dirty main worktree of 2026-12-04 |
| Method | Read the dispatcher jump table in the image. Compare with Kuluu match arms by script. |

## Reference dispatch (evidence)

- Dispatcher `f_100bc280` bounds the opcode at 0xDA and jumps through the table at `0x100bc960`.
  That is 219 slots (0x00..0xDA). Opcodes above 0xDA go to the same default.
- The table has 217 distinct targets. One is the default handler `f_100afc80`.
  Slots 0x00, 0xCA and 0xCB use it. These three are end-of-script in the reference. Kuluu treats them the same.
- The other 216 slots (0x01..0xC9 and 0xCC..0xDA) each have their own handler.
  This is the reference opcode surface: 216 dispatched opcodes.
- Each handler reads its own operands and sub-selectors. Handler addresses are in the throwaway table
  `/tmp/jt67.txt` (not in Git). Earlier surveys documented handler behaviour for 0x87, 0x88, 0x8C and 0xB3 in
  `docs/event-vm-opcodes-spell-keys-static-research-20261202.md`.

## Kuluu coverage (216 reference opcodes)

Classes come from the match arms in `step_inner`, the scene arm list `handles_scene_opcode`,
and the width fallback that steps by `OPCODE_META` size. The script only reads the arm structure.
It does not prove an arm does more than advance. Treat "semantic arm" as an upper bound.

| Class | Count | Opcodes |
| --- | --- | --- |
| Semantic arm (explicit handler) | 151 | see list A |
| Sub-selector family (width by sub, a few subs semantic) | 12 | 59 ENTITYSPEED, 5F SUBSCHED, 71 MENU, 75 LOADROOM, 7A REQRESET, 9D STRINGOPS, AB RENDERFLAG, AC STATUSSET, B4 WINDOW, B5 NAMESET, B6 LOOKSET, CC ITEMINFO |
| Width-skipped only (no behaviour) | 53 | see list B |
| Total | 216 | |

The reference-only end opcodes 00, CA and CB match Kuluu behaviour (`finished`). They are not counted above.

List A (semantic arm): 01 02 03 05 06 07 08 09 0A 0B 0C 0D 0E 0F 10 11 14 15 19 1A 1B 1C 1D 1E 1F 20 21 22 23
24 25 26 27 28 29 2A 2B 2C 2D 2E 31 32 34 35 37 38 39 3B 3C 3D 3E 3F 40 41 42 43 44 45 46 47 48 49 4A 4B 4C
4D 4E 4F 50 51 52 53 54 55 56 58 5A 5B 5C 5D 5E 62 63 66 67 68 69 6A 6B 6C 6E 6F 70 72 73 76 77 78 79 7D 7E
7F 80 82 87 88 89 8A 8B 8C 8D 8E 8F 90 98 99 9A 9B 9F A0 A1 A3 A6 A7 A9 B0 B2 B3 B8 BA BB BC BD C1 C4 C5 C6
C7 C8 C9 CD CE CF D0 D1 D2 D4 D5 D6 D7 DA.

List B (width-skipped, no behaviour): 04 12 13 16 17 18 2F 30 33 36 3A 57 60 61 64 65 6D 74 7B 7C 81 83 84
85 86 91 92 93 94 95 96 97 9C 9E A2 A4 A5 A8 AA AD AE AF B1 B7 B9 BE BF C0 C2 C3 D3 D8 D9.

Caveats:

- Some list B opcodes may be handled inside scene code paths not matched by the arm scan. Verify per opcode before an implement Bead.
- The width table `opcode_meta.rs` cites the community XiEvents docs. Those are nominations, not authority.
  Skipping by that width is unverified against the reference handler operand reads. A wrong width desyncs the script.
- The 12 sub-selector opcodes stop with `Unimplemented` on an undocumented sub. Which subs the reference reads is not enumerated here.

## Mapping to census rows

Source: `docs/feature-census-gaps/*.json` and `docs/parity-scorecard/*.json` text that names an event opcode.
Lobby opcodes (for example the lobby rename opcode 0x28) are a different protocol and are excluded.

| Opcode | Kuluu class | Scorecard rows (status, reason class) | Gap file |
| --- | --- | --- | --- |
| 0x71 MENU | sub-family | Chocobet quill entry limits (different, needs-fix); Brown casket number input (missing, needs-fix); Login Campaign quantity (missing, needs-fix); Temenos Furnace 1039 number prompt (different, needs-fix); Chululu password input (missing, needs-fix); Shami Kindred Crests quantity (different, needs-fix) | content, vendor |
| 0xB6 LOOKSET | sub-family | Ancestry Moogle: 10 rows (missing x9, different x1, all needs-fix) | lobby (parity) |
| 0xB3 RANKING | semantic arm | Chenon Fish Ranking: 4 rows (missing, needs-fix) | craft, npc |
| 0x87 | semantic arm | Ambleon Gold World Pass (missing, needs-fix) | npc |
| 0x83 | width-skipped | Port San d'Oria and Kazham ferry report and edge second (different, needs-fix) | transport |
| 0x77 / 0x78 | semantic arm | Cutscene weather override and restore, Beaucedine 151 (different, needs-fix) | world-render |
| 0xCC ITEMINFO | sub-family | Monstrosity Odyssean Passage zone list (different, needs-fix) | content |
| 0x30 | width-skipped | Archanne memory recall black screen (different, needs-fix) | npc |
| 0x24 QUERY | semantic arm | Query hide mask: resolved by static research | npc |
| 0x4F | semantic arm | Event door status values other than 8 and 9 | world-render |
| 0xAB RENDERFLAG | sub-family | Event door entity render gate (sub 3) | world-render |
| 0xAA | width-skipped | Scene clock holds a stale hour (open, kuluu-next-f6s0.27.7.4) | activities |
| 0x89, 0x8B | semantic arm | Field marker: Kuluu already emits both | activities |
| 0xBF | width-skipped | Race entry (s2c 0x074), owned by gap 150 / kuluu-next-f6s0.27.8 | activities |

Opcodes whose census mention is only an incidental use in a feature trial (0xB4 sub 0x11/0x12 for the Chocobet race card)
are listed under the owning feature row, not here.

## Unmapped

- 199 of 216 reference opcodes have no named census row, scorecard row or paired trial that names them.
  The mapped set is: 24 30 4F 71 77 78 83 87 89 8B AA AB B3 B4 B6 BF CC.
- No opcode has a per-opcode paired witness (one cutscene per opcode). The acceptance criterion of this Bead
  (observed via paired row, aliased, or excluded with evidence) therefore holds for 0 opcodes as a coverage claim.
  Individual feature rows above exercise 0x71, 0xB3, 0xB6, 0x77/0x78, 0x87 and 0xCC indirectly.
- The 53 width-skipped opcodes are the highest risk. Each can desync or silently drop behaviour. Reachability per
  opcode is unknown. An event DAT scan (as done for the rtes routine in the world-render gap) can rank them by use.

## Next check

1. Static: scan event DAT scripts (zone event data under the local game install) for opcode frequency, to rank list B and the
   sub-selector families by real use. Output a per-opcode first-use zone and event id (alias_sample candidate).
2. Per top-ranked opcode: pick one cutscene, run a paired trial (reference and Kuluu), and record a named row.
3. For each list B opcode, read the reference handler operand reads (jump table above) and confirm or correct the width.

## Filed gaps and audit (2026-12-04)

The handler of each list B opcode and each sub-selector family was read in the reference dispatcher table.
Player-visible opcodes that Kuluu skips are grouped into eight open census gaps, owned by kuluu-next-f6s0.67:

| Census gap | Opcodes |
| --- | --- |
| npc: Event actor render flags, blink, speech-frame stop and event-model swap (event opcodes 0x2F to 0xC0 set) change the actor as in the reference | 0x2F 0x33 0x61 0x74 0x7B 0x7C 0x81 0x84 0x86 0x92 0x94 0x95 0x96 0xA4 0xA5 0xC0 |
| npc: Event actor motion and orientation setters (event opcodes 0x91, 0xD3, 0xD8 and 0xAE subs 1 to 10) take effect on the actor | 0x91 0xD3 0xD8 0xAE |
| world-render: Event wind override (event opcode 0x97) and event weather change (0xAE sub 0) apply during the event and restore after it | 0x97 0xAE |
| world-render: Event scheduler waits and spawns (event opcodes 0xA2, 0x60 subs 0 to 2 and 0xAD) hold the script and start routines as in the reference | 0xA2 0x60 0xAD |
| mog-house: Event opens the Mog House menu (event opcode 0x85), or the layout menu in one state | 0x85 |
| items: Event item info window (event opcode 0x93) opens for the given item and closes when the value is 0 | 0x93 |
| map: Event map marker edits (event opcodes 0xA8 open map and reset a marker, 0xB9 edit or rename a marker) change the map as in the reference | 0xA8 0xB9 |
| audio: Event sound-effect concurrency raise (event opcode 0xD9) lets up to 20 sound effects play at once | 0xD9 |

The [discovery audit](../feature-census-discovery-audit.json) surface `event-vm-opcodes` gives all 216 opcodes one disposition:
11 observed, 166 shared mechanism, 36 gap and 3 excluded (0x04 and 0x6D skip their operand; 0x9E sets a flag that no reachable code reads).
A shared-mechanism opcode is a script mechanism that event rows exercise, not a per-opcode paired witness.

Corrections and width findings from the handler reads:

- 0x36 is no longer width-skipped: Kuluu has an arm that moves the own actor and snaps it to the ground.
- Operand widths that differed from the reference handlers, all now matched in `opcode_meta::sub_size`:
  0x60 (subs 0 and 1 advance 4, sub 2 advances 6, other subs 2; handler `f_100b73f0`), 0xAE sub 8 (6),
  0xBF subs 0x00 and 0x60 (8), 0x9D subs 7 (return width 6) and 0xC (8), and 0xB6 subs 0x16 (22) and 0x17 (4).
  An earlier form of this line gave the three 0x60 widths in the wrong order.
- A wrong width desyncs the script.
- 0x9E (2026-12-08, survey-131d-w386): the handler stores (byte @1 == 0) to a global flag and advances 2 bytes, as Kuluu does.
  A byte scan of the image finds four stores and one load. The load is in a 23-byte function (0x100bc260) that no call, pointer or export reaches.
- 2026-12-23 (implement-c399-w21): the width check of all 53 list B opcodes is in
  `docs/event-vm-list-b-width-check-implement-c399-w21-20261223.json`: 48 equal, 5 with a differing case.
  0xB1, 0xAE, 0xAF and 0xD3 step a width on unlisted cases where the reference does not advance (kuluu-next-f6s0.67.76).
  0xD3 and 0xD8 differ when their actor is not loaded (kuluu-next-f6s0.67.77).
  No shipped event is known to reach a differing case.
- 0x91 has a shipped use: zone 261 event 36 requests an entry that runs it (kuluu-next-f6s0.67.78).
