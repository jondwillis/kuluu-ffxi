# Spell castability check for /magic, /ninjutsu and /song

Observable specification for `kuluu-next-1yjl.51`. Survey `survey-485f`, 2026-12-02. Static research plus reuse of paired trials. No new live trial.

## Identity

- Reference pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`, runtime 0.2.40.
- `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- Unpacked image `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`.
- Static source: `build/reference-november/generated/all/*.c` (November generated C). The `reference/xi-on-anything/generated` tree in the checkout is a September build; do not use it.
- Spell DAT: file id 81, `ROM/118/114.DAT`, section `mgc_`, 100-byte records, 1024 slots. Required levels at record offset 14 (24 x u16, indexed by job code). Job mask at offset 92 (u32).
- Command error line: chat mode 157, `>> <typed line>` then `...A command error occurred.` (evidence `docs/action-shorthand-observations.json`).
- Function locators below are evidence only. Kuluu code must come from this specification.

## Observed behavior

Evidence: `docs/action-shorthand-observations.json` (rows for /ninjutsu, /song, /magic, trial reference-v81..v83 and the NIN/BRD rows) and `docs/solo-items-commands-paired-observations-20261128.json` case `l-e-abbreviations`.

- Unknown spell name: command error, no packet.
- Spell not learned ('Utsusemi: Ichi', 'Valor Minuet', 'Cure'), with or without `<me>`: command error, no packet.
- Learned spell of the other kind: `/ninjutsu "Valor Minuet" <me>` as BRD and `/song "Utsusemi: Ichi" <me>` as NIN: command error, nothing sent.
- Learned spell the job cannot cast: `/ninjutsu` or `/magic "Cure"` as NIN: command error, nothing sent.
- l-e-abbreviations (WHM99/WAR49): `/ninjutsu "Utsusemi: Ichi" <me>`, `/song "Valor Minuet" <me>`, `/ma "Utsusemi: Ichi" <me>`, `/so "Cure" <me>` each print the command error. That case does not record whether the spells were learned, so it does not separate the learned and job branches.
- Valid casts (NIN `/ninjutsu "Utsusemi: Ichi" <me>`, BRD `/song "Valor Minuet" <me>`) send 0x01A category 3 and print `starts casting`.
- Kuluu today prints the server refusal `Surveynat cannot cast Utsusemi: Ichi.` because it sends the request.

## Data source (static finding)

The client decides from a mix of three inputs. All three are client state, not server replies.

1. Spell record from the spell DAT: required level per job (24 x u16), job mask u32, kind word (offset 2).
2. Learned-spell bitfield: the 0xAA handler (registered as opcode 0xAA, callback `f_100f0200`) copies 128 bytes from packet offset 4 into a client cache and sets a ready byte. Bit `id & 7` of byte `id >> 3` means learned. Locator for the getter: `f_100f01e0`.
3. Own job tuple: four consecutive bytes (main job, main level, sub job, sub level) from CLISTATUS 0x061. Locator: the dword at `0x104867f0`. A supplementary per-job u16 cache from MISCDATA 0x063 subtype 5 feeds the level-99 branch.

Locators: command handler `f_1007b710` (command ids 37, 41, 42 map to category filters 0, 4, 5 by a table); name lookup `f_1022ca40`; job helper `f_1022cde0`. Same logic as the October evidence in `docs/ordinary-spell-admission-observations.json`, predicate 9.

## Rule order (name lookup, then job helper)

Inputs: typed name, category filter (`/magic` any, `/ninjutsu` kind 4, `/song` kind 5), learned check on.

1. Scan the 1024 records. Skip a record whose kind differs from a nonzero filter. Match the typed name against the record's name. No match gives result -1 (unknown, or other kind).
2. If all 24 required-level words are 0xFFFF, result -1. No job can ever cast the spell.
3. If the learned cache is ready and the spell bit is clear, result -2.
4. Job helper (when the learned flag is on, including for learned spells). Accept when:
   - the mask bit for the main job is clear and either main level >= required[main] or sub level >= required[sub]; or
   - the mask bit for the main job is set, main level >= 99 and required[main] <= supplementary[main job].
   Otherwise result -2.
5. Result >= 0 continues to target parse and the cast. Result -1 or -2 makes the handler fail, and the line gets the command error. Both failures look the same to the player.

Notes:
- If the learned cache has not arrived, step 3 is skipped and the job helper still runs. Kuluu's existing `spells_known: None` behaviour already matches that.
- The levels are compared as unsigned 16-bit values. 65535 stays a present value. Main level 99 is a byte compare, so master-level style values are not involved.
- Sub-job rule: level comparison uses the sub job's own required level and the sub level. Sub level 0 never satisfies a required level of 1 or more.

## Observed versus source-derived

| Branch | Status |
| --- | --- |
| Unknown name | observed |
| Not learned | observed |
| Other kind | observed |
| Learned, main job cannot cast (NIN, Cure) | observed |
| Required level above main level | source-derived only |
| Sub-job satisfies the level | source-derived only |
| Mask bit set and main level 99 with supplementary operand | source-derived only |
| All required levels 0xFFFF | source-derived only |
| Learned cache not yet received | source-derived only |
| `/ma` on a Ninjutsu or Song spell the job can cast | unobserved |

## Kuluu state today

- `ffxi-dat/src/spell_info.rs` already parses the record: `required_levels_by_job`, `required_level_for_job`, `job_permission_mask`, kind. Tests cover word positions.
- `kuluu-session` parses 0x0AA into `spells_known` and `spells_known_received`. The slash handler reads it through `SlashFacts.spells_known` (`parse_cast` in `kuluu/src/view_native/slash_commands.rs`). It already refuses an unlearned spell.
- `received_clistatus_jobs` (main job, main level, sub job, sub level) and `received_miscdata_job_operands` exist in the session snapshot.
- `contextual_spell_included` in `kuluu/src/view_native/text_input/catalogue_menu.rs` already implements the job-level rule for the Magic list.
- Missing: `SlashFacts` carries no job tuple, no operands, and no `SpellStatic` lookup. `SpellVocabulary` (`SpellEntry { id, kind, name }`) has no job data. `parse_cast_of_kind` checks only the kind.

## Required paired cases (reference and Kuluu, same fixture)

Fixture: shared xi-trial, GM-staged, snapshots restored after. Inputs typed through the key driver, chat read from frames.

| Case | Setup | Input | Expected |
| --- | --- | --- | --- |
| A | WHM99, Utsusemi: Ichi learned (`!addspell 338`) | `/nin "Utsusemi: Ichi" <me>` | command error, no 0x01A. Separates the job branch from the unlearned branch. |
| B | WHM99, Utsusemi: Ichi not learned | same | command error. Control. |
| C | WHM99/WAR49 | `/so "Cure" <me>`, `/ma "Cure" <me>` | first: command error (kind). Second: casts. |
| D | WHM20 with a level-30 spell learned | `/ma "<spell>" <me>` | command error (level). Then raise to 30: casts. |
| E | WAR50/WHM25 and a WHM level-20 spell learned | `/ma "<spell>" <me>` | casts through the sub job. At sub level below the spell level: command error. |
| F | NIN99 | `/ma "Utsusemi: Ichi" <me>` | records whether `/ma` casts a Ninjutsu spell. |
| G | Any job with a spell whose levels are all 0xFFFF and learned by GM | `/ma` it | command error. |
| H | Login, before 0x0AA arrives | `/ma "Cure" <me>` | records whether the job check still runs. Hard to stage; optional. |

Tolerance: exact line text, chat mode 157, and presence or absence of 0x01A.

## Acceptance checks for implementation

1. Unit: castability from a `SpellStatic`, the job tuple and the operands matches steps 2 to 4, with rows for main level, sub level, mask and 0xFFFF.
2. Unit: `/ma`, `/ninjutsu` and `/song` with an incastable spell give the command error and no cast intent. A castable spell still yields the cast.
3. Unit: no job tuple received means no refusal on job grounds.
4. Kuluu check: cases A to C as WHM print the command error line pair.
5. Paired re-trial of cases A to G against the stored reference line. Only that trial moves the scorecard row.
