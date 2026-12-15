# Weapon Skl. Option box by opening path

Bead: kuluu-next-zdd.29.28.3. Actor: implement-e684-w40. Date: 2026-12-15.
Reference: xi-on-anything pin 4cb22de, game 30261102_0, baseline settings.
Server: local LSB slot 0, West Ronfaure (zone 100). Reference character Shadecheck, WAR.
Frames stay outside Git, in `build/implement-e684-w40/f/` on host jon.

## Observation

One paired launch, Kuluu beside the reference.

| Case | Path | Weapon skill list | Reference Option box | Frame |
|---|---|---|---|---|
| A | Commands > Abilities > Weapon Skl., not engaged | empty | `Option` box with `+ :Sort` and `Manual` | `w01-ws-empty_ref.png` |
| B | Commands > Abilities > Weapon Skl., not engaged | Fast Blade (Bronze Sword, sword skill 175) | `Option` box with `+ :Sort` and `Manual` | `w07-ws-sword_ref.png` |
| C | Engaged battle menu > Abilities (five rows, no Job Traits) > Weapon Skl. | Fast Blade | no Option box; TP box only | `w12-ref-cats_ref.png`, `w13-ref-ws-engaged_ref.png` |
| D | Ctrl+W | Fast Blade | no Option box; TP box only | `w08-ctrlw_ref.png` |

The archived survey frame `artifacts/survey-8409-d/ref/p05-ws.png` agrees with B.
It shows ten sword skills from the Commands menu with the Option box.

Case C agrees with the matched combat row of kuluu-next-zdd.29.66.

## Rule

- The Commands menu path draws the Option box on Weapon Skl., with or without skills.
- The world-command (engaged) path and Ctrl+W draw no Option box on Weapon Skl.
- The Option box is display only here. The `+` key sort flow stays limited to Job Abil.

## Category row across a zone change

The weapon skill list refreshed only after a re-zone or an equip change.
After the re-zone the reference reopened the Abilities category on Weapon Skl. (`w06-cats_ref.png`).
Kuluu reopened it on Job Traits (`w04-ws-list_kuluu.png`, `w06-cats_kuluu.png`).

## Kuluu before the change

Kuluu drew no Option box on Weapon Skl. in cases A and B (`w01-ws-empty_kuluu.png`, `w07-ws-sword_kuluu.png`).
Kuluu has no Ctrl+W weapon skill shortcut. That gap belongs to its own scorecard row.

## Kuluu after the change

Kuluu debug build sha256 prefix `82852c04f3c3bec7`, same session as the reference frames.

| Case | Kuluu frame | Result |
|---|---|---|
| A | `v11-ws-empty_kuluu.png` (relaunch on the restored baseline character) | Option box beside `No abilities available.`, TP box |
| B | `v01-ws-cmd_kuluu.png` | Option box beside Fast Blade, TP box |
| C | `v06-eng-cats_kuluu.png`, `v07-eng-ws_kuluu.png` | five category rows; no Option box, TP box |
| Zone | `v02-cats_kuluu.png`, `v04-cats_kuluu.png` | category page reopens on Weapon Skl. after `!zone 100` |
