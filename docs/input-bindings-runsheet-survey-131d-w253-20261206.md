# Input bindings runsheet (survey-131d-w253, 2026-12-06)

Bead: `kuluu-next-f6s0.68` (children `.68.3` Attack key, `.68.4` pad assignments, `.68.5` pad Start window observation; `.68.1` slash key is only touched by the A5 sweep). No client was launched for this survey.
The sheets are unrun. Every expectation below is a prior observation or a question to answer.

Gaps covered:

- input: Key Assignment Commands list (Attack, Weapon Skills, Pet Commands, Ranged Attack, Call For Help, Check)
- input: Gamepad default button assignment of the 13 pad functions
- input: Key Assignment assignable keys beyond letters, digits, period and comma, and storage scope
- input: Fixed keyboard shortcuts outside Key Assignment (Tab with the other player 10 yalms off)
- targeting: Key Assignment Target cursor up, down, left and right keys

## Evidence read

- `docs/key-assignment-observations-20261124.json` (vxne.8.1): row lists, capture rules, Default prompt.
- `docs/readback-and-menu-gated-paired-observations-survey-67d9-p20-20261205.json`: key probes, Target cursor trial.
- `docs/key-assignment-paired-observations-survey-67d9-p18-20261205.json`: menu drift note.
- `docs/settings-bindings-paired-observations-survey-131d-w239-20261207.json`: pad, Tab and fixed-key sweeps.
- `docs/config-page-observations.md`: Config navigation rules.
- Recomp (`reference/xi-on-anything`): a search for the menu names `k1assign` and `k2assign` found no host source.
  The Key Assignment code lives only in the generated game translation. This survey did not read it.
  Behaviour comes from the observations above. Static reading stays a follow-up if a trial leaves a question open.
- Kuluu side: `kuluu/src/view_native/config_pages/key_assignment.rs` and `kuluu/src/keybinds_store.rs`.
  Kuluu saves assignments in one file, `keybinds.json`, in the shared config directory. This is per install, not per character.
  The module comment says the tables did not drive the active key map (vxne.8.6). Part A step A4 tests that, so do not assume it.

## Why menu navigation failed before

The Config pages wrap on Up and Down, and each page remembers its cursor.
The category row, the main menu page and the Misc. 2 field row are all remembered.
A fixed count of key presses is correct only on the first pass of a session.

The sheets use two paths:

1. First pass, fresh session: `menu_goto Config`, Enter, `menu_goto "Misc. 2"`, Enter, Down x5 to the Key Assignment row.
   Read `cursor.label` and capture after each hop. The count to Misc. 2 is a recorded result (CAT_DOWN) when `menu_goto` finds no label.
2. Later passes: the page keeps the Key Assignment row. Enter on the category, then Left x3 to anchor on Movement.
   Record whether Left clamps or wraps at the first button.

Never replay the first-pass count on a later pass. If a capture shows the wrong row, close with Escape x3 and run the later-pass path.
The sheets need a session with no Config page opened. Restart both clients if a run left a cursor elsewhere.

## Part A: bind a key on both clients

File: `docs/runsheet-scripts/input-bindings-A-bind-survey-131d-w253.jsonl` (checked with `scripts/check_pair_script.py`: 0 problems).

Probe row: Commands list row 8, Open Main Menu (default `-`). The result is readable without OCR:
after the bind, `G` opens the main menu (`menu==menuwind` on the reference, `input_mode==menu` on Kuluu) and `-` does not.
The Commands list applies under every Keyboard Size, so the sheet runs at whichever size both clients share.

| Step | Action | Expected (reference, p20 and vxne.8.1) |
| --- | --- | --- |
| A1 | Open Commands list, Down x8 | Row 0 on open, no wrap at the ends |
| A3 | Press `g` | Row shows `[G]` at once, no capture mode |
| A3b | Press `g` again, then again | Clears, then assigns |
| A3c | Row 9, press `g`, then back to row 8 and press `g` | `g` moves rows, row 8 clears |
| A4 | Escape x3, press `g`, Escape, press `-` | `g` opens the menu, `-` does nothing |
| A5 | Key sweep on row 8 with a capture after each | See below |
| A6 | Default, Yes | Row 8 returns to `[-]` |
| A7 | `g` then `-` | `-` opens the menu again |

A5 keys: End, F2 to F4, F6 to F12, Numpad 0 to 4, 6, 7, 9, Numpad+, Numpad-, Numpad Enter, slash, period, comma, 7.
Reference-only (Kuluu key-drive has no name for them): `;` `=` `\` `'` backtick Insert.
Chords: Ctrl+G, Shift+G, Alt+G. Arrows: Right and Left on row 8.
Record each row text. Open point: Kuluu cannot take the punctuation keys until its key-drive accepts those names.

### A.5 Storage scope (shell, outside the script)

Question: does the reference save assignments per character, per install, or at logout only?
p20 found no changed file after a bind, so the save point is the open item. Use content hashes, not timestamps.

1. Before A0: `find <reference USER dir> -type f -exec shasum -a 256 {} + | sort -k2 > before.txt`. The USER dir is under the reference launch directory, `USER/<charid>/`.
2. Control: log out and back in with no bind (`/logout`, wait, relaunch). Save the hash list as `control.txt`. Files that differ from `before.txt` are logout noise.
3. Bind `g` on row 8 (A3). Log out and back in. Save `bound.txt`.
4. Files that differ between `control.txt` and `bound.txt` hold the assignment. Note the path: a `USER/<charid>/` path means per character, a path above it means per install.
5. Second character test: log the other leased character in, open Commands row 8. `[G]` means per install. `[-]` means per character.
6. Kuluu: hash `keybinds.json` before and after A3 (no logout needed). Then switch characters and read row 8. Expected: shared across characters.

Restore: A6, then repeat the logout cycle once so the saved file returns to default.

## Part B: Tab with the other player 10 yalms off

File: `docs/runsheet-scripts/input-bindings-B-tab-survey-131d-w253.jsonl` (0 problems).

w239 put both players at the same spot as the Hare. The reference picked the Hare. Kuluu picked the other player.
That overlap makes the order unclear. The sheet removes it.

| Case | Hare from actor | Other player from actor | Question |
| --- | --- | --- | --- |
| B1 control | 3 | 0 | Reproduce w239 |
| B2a Kuluu actor, B2b reference actor | 3 | 10 | Both pick the Hare? |
| B3 | about 10 | 3 | Does the nearer player win? |
| B4 | as B2 | as B2 | Does camera facing change the pick? |

Each case presses Tab three times and Shift+Tab once and records the target after each press.
Read the reference target with `scripts/reference_target.py --port P --read`. The control `state().target` is wrong on this build.
Read Kuluu with the `target` field of `world_input` (the sheet's `state` steps).
A single `!pos` per player sets the spot. Read the real distances from `entities[...].pos` and adjust the `!pos` lines if the stated distances do not hold.
If both clients pick the Hare in B2 and the nearer player in B3, the order is distance-based and B1 is only the tie case.

## Part C: sub-target cursor with several candidates

File: `docs/runsheet-scripts/input-bindings-C-subtarget-survey-131d-w253.jsonl` (0 problems).

p20 had one player and one NPC in range, so the reference had one candidate and could not show movement.
The sheet uses `/ma "Dia" <st>` with three NO_MOVE Forest Hares in view. Dia is an enemy spell, so the candidates are the mobs.
Needs a job with Dia: `!changejob WHM 99`, then `!addspell 23` (check the id live). Confirm Dia in the spell list first.
A Cure session needs two other players. Do it only if a second pair is leased.

| Step | Action | Readback |
| --- | --- | --- |
| C1 | `/ma "Dia" <st>`, Right x3, Left, Up, Down | Arrow position by capture. Kuluu `input_mode` is `sub_target` |
| C2 | Bind T, G, B, M to Target Cursor Up, Down, Left, Right (Movement rows 14 to 17) | Capture of the four rows |
| C3 | Same session, bound keys, then the arrows again | Does the bound key move the arrow? Do arrows still move it? |
| C4 | Right once, Enter | Which mob takes the spell, from the chat line and the Target window |

The Movement list needs Compact 2 on both. A bind that did nothing in p20 (U on Left) may mean the row is inactive until the keyboard size applies it. C2 binds under Compact 2 for that reason.
Cancel with Escape in C1 and C3. C4 spends MP, so heal first.

Open point: Kuluu `world_input` shows `sub_target` but no candidate. The arrow position comes from captures.
A candidate field in `world_input` would make C1 and C3 numeric. Proposed as a follow-up below.

## Part D: gamepad state readback per function

Driver: `docs/runsheet-scripts/input-bindings-pad-survey-131d-w253.py` (compiles; not run).
`pair_drive` has no gamepad verb and the reference pad must stay on one control connection, so this is a separate script.
Setup: reference launched from the patched `xi-ref-vpad` build with `--virtual-gamepad --controller-trial-seed`, Kuluu key-drive port open.

w239 read `menu` and `input_mode` only. It cannot see functions that change no menu. Each remaining function gets its own probe:

| Function | Probe | Reading | Notes |
| --- | --- | --- | --- |
| Autorun | `autorun` | Position after 3 s, no stick | Stop with Numpad2 between buttons. A change of more than 2 yalms means autorun |
| View | `view` | Kuluu `camera`, reference frame capture | First person hides the own model. Capture before and after |
| Heal lock | `heal` | Reference `player.status` (33 resting). Kuluu `input_mode` and pose | Kuluu has no status path; add a capture of the rest pose |
| Hide Windows | `hide` | Frame capture before and after | HUD windows disappear |
| Logout | `logout` | Last two chat lines after 3 s | Cancel by walking (Numpad8) within 20 s. Never let it finish |
| Screenshot | `shot` | File stamp (below) | Reference and Kuluu screenshot folders |
| Start prompt `comyn` | `menu` | Capture of the prompt text | w239 never captured its content |
| L2 and R2 `mcr1long`, `mcr2long` | `menu` | Capture of the macro window | Names the palette that opens |

Screenshot stamp: `touch /tmp/shot-stamp`, run the probe for one button, then `find <screenshot dirs> -newer /tmp/shot-stamp -type f`. Run once per button, because a screenshot button writes a file and the others do not.

Run order: `menu` over all 13 buttons first (repeat of w239 with `comyn` and macro captures), then `autorun`, `view`, `heal`, `hide`, `shot`, `logout` last.
Run each probe over every button, not only the suspected one. A function can sit on any button, and w239 found the mapping differs.
Between probes: Escape x3, no target, no menu, character standing still. Heal and autorun leave state: press Numpad2 and Escape.

Buttons: south east west north left_trigger right_trigger left_trigger2 right_trigger2 select start mode left_thumb right_thumb. D-pad is covered by existing rows.

## Commands list actions (Part A add-ons)

The sheet does not rebind these. Test them as default keys after A7, with the Hare 3 yalms away:

- Attack `Ctrl+A`: w239 found the reference engages and Kuluu stays out (`.68.3`). At 11 yalms the reference prints "too far away". Re-trial after the fix.
- Check `Ctrl+C`: matched on a Hare. Add a player target.
- Ranged Attack and Call For Help are unbound. Bind each to a spare key on the Commands list (row 15 and row 16) and press it with a Hare targeted. Record the chat line. Use the A3 row path with Down x15 and Down x16.
- Weapon Skills and Pet Commands: `Ctrl+W` opened Abilities on both (matched). A bound variant needs TP or a pet and is not covered here.

## Census proposals

See the coordinator return. Short form: no state changes; the sheets are unrun.

## Restore

`Default` then `Yes` on both Key Assignment lists, Keyboard Size back to its original on each client, spells and job left on the disposable trial characters, both clients closed with `/shutdown`.
