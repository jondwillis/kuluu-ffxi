# Stage 51 on-screen checks

Author: implement-d433, 2026-12-28. Nothing here was run. The branch was uncompiled when this was written.
Build: branch `implement-d433-w317`, binary `kuluu-stage51` in the build directory of worktree implement-d433-w63.
Reference: pin 4cb22de1, game 30261102_0, baseline, 1280x720.
`docs/runsheets/stage45-checks-implement-d433-w286-20261227.md`, "Before the first launch", gives the shell names and the probe, score and golden commands.
The last "Next check" note of each Bead holds the full inputs. This sheet gives the order and the expected result.
A row that says "differs" moves to matched only from a paired comparison within 0.9.

| L | Server | Clients | Flags | Beads |
| --- | --- | --- | --- | --- |
| 1 | local, `--why empty-zone` | Kuluu, then one headless partner | `--timing` | 88twm (first), w7r7.189, wounw, zdd.125, 7r9p1 |
| 2 | shared | pair | `--timing` | 88twm for another player, f6s0.29.4.2, f6s0.29.4.3 |
| 3 | shared | pair | default | mwmc.3.9, f6s0.37.9, 1yjl.20.5 |
| 4 | shared, `zone:100` lease | pair | default | fk50.228 |
| 5 | shared, `zone:<id>` lease | pair | `--timing` | dwfc.5.2.1 |
| 6 | shared through `fault_proxy.py` | Kuluu only | default | zdd.7.4 |

## L1: Kuluu only

1. 88twm: `!addallmounts`, `/mount Raptor`. Key-drive `model_draws` must give 27 of 27 visible meshes for the mount id (rider id with bit 31). Look at the frame.
   Repeat with one more mount that is no chocobo, then with a chocobo (30 of 30).
2. w7r7.189: Valor Minuet with no instrument. `sk10` loops to the release. With an instrument, `sf00` and `sf10` are unchanged.
   At risk: casts whose charge routine has a settle stage; run Cure, Dia and one summon.
3. wounw: Change Map on a zone with several maps lists the name with [1] and [2]. Then a zone with one map: no number.
4. zdd.125: Root menu, cursor on Map. The help text is the menu help DAT text.
5. 7r9p1: a search result with a name of 79 units is whole. Use the stored search reply of the Bead.

## L2: shared pair, motion

1. 88twm: the reference character mounts a Raptor beside Kuluu. The mount is drawn, and the rider goes from `idl` to `6hi0` with no `chi`. Then the reverse view.
   This also gives the own-view comparison that f6s0.30.32 still needs.
2. f6s0.29.4.2: the reference fisher gives up. Within 0.5 s of the reference, Kuluu shows `idl?` on slots 0 to 2 with no `dp?` or `fh1?` layer.
3. f6s0.29.4.3: the fisher is a character with a three-layer idle. Slot 2 shows the same clips as the reference; never `idl2` or a held `rx02`.
   Then `/sitchair` and a chocobo mount with the same character: slot 2 is `ci?2` and `chi2` or `run2`.

## L3: shared pair, menus and party

1. mwmc.3.9: the No.2 link list, own row and pearl row, then an owner's view of a pearlsack holder. Compare which rows are listed and which are dim.
2. f6s0.37.9: main target Ephauge in zone 230, `/wave <stnpc>` with the candidate off the main target. The candidate's name pulses and the main name is steady.
3. 1yjl.20.5: `/hidetrust on` with another player's alter ego, wait 10 s, `/hidetrust off`. No body, name or effect while hidden. Answer the Bead's two unknowns.
   Then call an own alter ego with `/hidetrust on`: it appears with its call-in effect.

## L4 to L6

- fk50.228: both clients as Rabbit. Own action lines use the species name. The other player's lines keep the character name. After leaving monster form the character name returns.
- dwfc.5.2.1: two main weapons of motion class 0, trouser body then robe body, two swings of each hand. Same pose, and the hip cloth moves in the main swing.
- zdd.7.4: reply delays of 8 s and 20 s print the comment lines of `artifacts/implement-d433-w321/zdd74/`.
