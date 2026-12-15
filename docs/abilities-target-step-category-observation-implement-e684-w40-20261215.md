# Abilities target step, Ranged Atk. refusal, and Magic category row memory

Paired observation for `kuluu-next-zdd.29.28`, actor `implement-e684-w40`, 2026-12-15.

## Identities

- Reference: xi-on-anything pin `4cb22de`, game `30261102_0`, baseline settings, 1280x720.
- Kuluu: worktree branch `implement-e684-w40`, debug `native-window` build, sha256 prefix `c58c83650ed7b18a`, baseline menu profile.
- Server: local LSB slot 0. Both characters are WAR1 with 771 spells learned, in zone 230.
- Frames: `build/implement-e684-w40/f/` (not in Git). Each `NAME_ref.png` and `NAME_kuluu.png` pair was captured with `scripts/pair_drive.py capture`.

## Job Abil. target step draws no menu window

1. Commands, Abilities, Job Abil., then Enter on Mighty Strikes.
2. The reference enters the target step. The Help bar reads `Mighty Strikes | Select target of ability.`
3. The reference draws no menu window: the Commands, Abilities category, and Job Abil. list windows are all hidden (`a03-ms-target`, `t04-tgt`).
4. The result is the same when a real target was set before the menu opened.
5. Escape returns to the Job Abil. list with Mighty Strikes focused (`a04-ms-cancel`). A second Escape returns to the category page (`a10`).

The earlier Kuluu build kept the Abilities category page drawn and unfocused during this step.
The fixed build draws no window (`v02`) and returns to the list on Escape (`v03`).

The Pet Command target step is different. The reference keeps the Abilities category page drawn and unfocused while Stay waits for its target.
Evidence: `build/implement-0013-w32/ref/pc_stay_tgt_ref.png`. `InputMode::ability_target_parent` now parks the category page only for a Pet Command list.

## Ranged Atk. with the player as target

1. Target self (F1), then Commands, Abilities, and Enter on Ranged Atk.
2. The reference starts no target step. It writes `You must specify a valid target.` in chat mode 123.
3. The category menu stays open with Ranged Atk. focused (`a07-ranged`).
4. With no target, the result is the same: `docs/abilities-category-transition-observations.json`.

The earlier Kuluu build started a target step. The fixed build prints the same line and keeps the category menu (`v06-ranged`).

## Magic category row memory

1. Commands, Magic, move to a category, then Escape out to the world.
2. Open Commands and Magic again.
3. The reference reopens the category page on the last row, for example Trust (`s01-magic`) and Songs (`s02-magic-mem`).

The earlier Kuluu build always reopened on White Magic. The fixed build reopens on the last row (Ninjutsu, `v01`).
The memory follows the same owner rule as the Abilities category and Config rows in `commands_row_memory.rs`. A character change resets it.
