# Linkshell observations

This register collects existing local trials for `kuluu-next-ww3q`.
It does not establish behavior outside the recorded scenarios.

## Reference identity

The `ref-ls1`, `ref-sh11`, `w6/ref1`, and `g1/ref2` trials used baseline 1280 × 720 output.
Their identity files report clean reference commit `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
The executable SHA-256 was `34e15b0104e885b7a808c309722ab278ffaebbda85f20050075d99fd5ff09f36`.
The game `FFXiMain.dll` SHA-256 was `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
Each trial's `effective-settings.json` reports a baseline match.
The launcher flags select empty texture and DAT overrides.
These identities match `reference/baseline.json` at the time of this register.

## Menu states

The following observations come from the comments on `kuluu-next-ww3q`.
The `ref-ls1` fixture held item 512, an unopened New Linkshell.
Frames are under `artifacts/parity-survey-20261111/sheets/`.

| State | Observed result | Evidence | Implementation owner |
| --- | --- | --- | --- |
| Held unopened shell | The enabled root row opens a Linkshell window with a New Linkshell row. | `ls-14.png` | `kuluu-next-mwmc.2` |
| Shell side menu | The row opens Name Link. and Drop. | `ls-16.png` | `kuluu-next-mwmc.3` |
| Naming form | The form has a name field, R/G/B sliders, OK and Cancel. | `ls-20.png`, `nl-01.png` | `kuluu-next-mwmc.3` |
| Named shell | The row shows Linkshell and the name; its side menu offers Set as No.1, Set as No.2 and Drop. | `u53_55.png` | `kuluu-next-mwmc.3` |
| Equipped shell | The row turns green; its side menu offers Link List, Unequip and Create Pearl. | `u56_59.png` | `kuluu-next-mwmc.3` |
| Members and pearl | Link List shows members; Create Pearl adds a Linkpearl row. | `u60_63.png`, `u64.png` | `kuluu-next-mwmc.3` |

The naming field accepted 20 characters in `ref-sh11`.
Escape returned through the observed menu states.
The paired Kuluu trial had a disabled root row, so it did not reach these states.
In a current-pin trial, Drop on an unopened shell opened a confirmation window.
It asked `Dispose of this item?`, with Yes on the left and No selected on the right.
Confirming No returned to the Linkshell list with the item still present.
Evidence and trial identity are under `artifacts/ww3q-eq53/disposable/`.
The empty state was rechecked with the November reference in Port San d'Oria.
With no Linkshell items held, the enabled row opened a window with two empty-state messages.
Enter kept that window open; Escape returned to the focused root row.
The trial identity, effective settings, screenshots, and cleanup are under `artifacts/ww3q-eq53/empty2/`.

## Mixed inventories

A reference trial on 2026-11-17 staged two groups on one character (`kuluu-next-mwmc.4`).
Identity: pin `4cb22de`, game `30261102_0`, baseline launch `baseline-t7cau66b`, 1280 × 720, Southern San d'Oria.
Inventory indexes 12 to 16 held: Linkpearl `kgb`, Pearlsack `kga`, Linkshell `kga`, Linkshell `kgb`, Linkpearl `kga`.
Evidence is under `artifacts/mwmc4-a40b/` (frames `b01`, `c*`, `d*`, `e*`, `f*` and their sheets).

| State | Observed result | Evidence |
| --- | --- | --- |
| Nothing equipped | Five white rows in inventory index order. Each row shows the item kind, then the group name. | `b01-list.png` |
| Unequipped item | Shell, Pearlsack and pearl each open Set as No.1, Set as No.2 and Drop. | `sheet-a.png` |
| Shell `kga` as No.1 | Its row is green with the slot marker. The `kga` sack and pearl are dim; `kgb` rows stay white. | `c01-a1.png` |
| Shell `kga` as No.1, shell `kgb` as No.2 | Both shells are green with markers 1 and 2. All other rows are dim. | `c02-a1-b2.png` |
| Enter on a dim row | Nothing opens, for a dim Pearlsack and a dim pearl. | `c03-sack-dim-enter.png`, `d06-pearlb-dim-enter.png` |
| Pearlsack as No.1 | Its row is green with the marker. Its menu is Link List, Unequip and Create Pearl. The `kga` shell and pearl are dim. | `sheet-d.png` |
| Set as No.1 with No.1 occupied | The side menu closes and a question opens: `Switch to this linkshell group?`, Yes on the left, No selected. The help bar is empty. | `e02-pearlb-as1-occupied.png` |
| No | The list returns with no change and no packet. Up and Down do not move the answer; Left selects Yes. | `sheet-f.png` |
| Yes | The client sends the usual c2s 0x0C4 equip and 0x0E1. The new item takes the slot and the old item returns to white. | `f03-yes.png`, `f04-switched.png` |

The group name stays white on a dim row. The row icon shows the group colour for shells and pearls.
The trial server builds the name bytes of an item from its `signature` column; rows staged without it arrive unnamed.
The first launch (`baseline-n9nkuut8`) showed those unnamed rows with an empty name column (`a01-list.png`).
Not observed: linkshell items in other containers, a pearl in No.2, and the question for slot No.2.
The fixture rows, the equipment row and both test groups were removed offline; the snapshots `pre-7.txt` and `post-7.txt` are equal.

## Chat and membership

`artifacts/parity-survey-61fc/w6/notes.md` records a two-client slot 1 trial.
Both characters held the same shell; the reference member list showed six members.
Reference-to-Kuluu and Kuluu-to-reference messages were delivered.
The reference displayed the `[1]` prefix; the Kuluu capture omitted it.
Reference zone-in displayed the shell message; Kuluu did not.
The reference `/lsmes` displayed that message; Kuluu reported the command unsupported.
Frames: `w6/pairs/c-ls01.png`, `c-ls05r.png`, `c-ls06n.png`, and `p00.png`.
The menu and member frames are `w6/ref1/ls11.png` and `ls13.png`.
Kuluu build identity and fixture details are in the notes.
`kuluu-next-zdd.60` owns the prefix and zone-in differences.
`kuluu-next-1yjl.23` owns the message command.

`artifacts/parity-survey-61fc/g1/notes.md` records a two-client slot 2 trial.
Both held a Linkpearl staged into slot 2 of the same second shell.
The reference printed `[2]` for its own and received messages, and delivery worked both ways.
Kuluu omitted the prefix and used a different own-echo format.
Reference modes were 213 and 214 for the observed chat lines and 217 for the zone-in message.
The screenshots are `g1/l2rc.png` and `g1/l2nc.png`.
The scorecard's older paths under `ref2` and `nat2` do not name these cropped files.
The uncropped files are `g1/ref2/l2r.png` and `g1/nat2/l2n.png`.
`kuluu-next-zdd.60` owns the observed differences.

A current-pin two-member trial used a newly created isolated shell.
Its owner selected the Linkpearl holder in Link List.
The member menu offered Tell, To Sack, and Kick.
Selecting To Sack returned to the shell list and changed the member's item to a Pearlsack.
The member menu then offered Tell, To Pearl, and Kick.
Selecting To Pearl returned to the shell list and changed the item back to a Linkpearl.
Evidence and trial identity are under `artifacts/ww3q-eq53/isolated/`.
This establishes the owner's observed controls; other ranks and permissions remain untested.

A separate November reference trial moved an existing equipped Linkshell from slot 1 to slot 2.
The equipped row displayed a `2` marker, and the shell message appeared with a `[2]` prefix.
The message was bright green in that capture; no calibrated color measurement was made.
The trial then returned the same shell to slot 1.
Screenshots and identity are under `artifacts/ww3q-eq53-slot2/trial/`.
A second trial equipped the same shell's Linkpearl as No.2.
The pearl row gained the `2` marker and the shell message appeared with a `[2]` prefix.
The matching Linkshell row was dim while that pearl was equipped.
The trial then unequipped the pearl and restored the Linkshell to No.1.
Screenshots and identity are under `artifacts/ww3q-eq53-slot2/pearl/`.

## Limits and fixture record

### Naming and discard branches

The November baseline trial used Surveytwor in the Southern San d'Oria Mog House.
Reference pin `4cb22de1a`, game `30261102_0`, 1280×720, and empty texture and DAT overrides.
The character held the existing Surveyls shell and pearl and one disposable New Linkshell.

- Confirming OK with an empty name kept the form open and focus on OK.
- Left from OK focused the blue slider. Left from Cancel focused OK.
- Unequip on a Linkpearl in slot No.2 showed “Activate Linkshell item and participate in its chat channel.”
- Drop on the New Linkshell opened the confirmation with blank help and focus on No.
  Confirming Yes removed the item, highlighted the last remaining row, and printed the discard line.

Frames and state snapshots are recorded in `kuluu-next-mwmc.3.3`.
The trial restored the shell to No.1 and left the pearl unequipped.
Packet emission, occupied No.2 replacement, and other containers still need observation.
The Kuluu comparison entered the world, but its backbuffer capture was black.

`ref-ls1` and `ref-sh11` cleanup records report normal exit and offline accounts.
The first naming trial left the named shell and pearl on its survey character.
The `w6` and `g1` notes record cloned and staged shell fixtures.
The `g1/ref2` cleanup record reports normal exit and an offline account.
These records do not prove that all shell inventory or database mutations were reversed.
Consult the trial notes and current leases before reusing those characters.

The new empty-state trial changed no fixture fields and exited normally.
Both slot 2 trials restored the original slot 1 equipment and exited normally.
Their inventory item IDs and slots matched their pre-trial values.
Both cleanup records report an offline account and an absent owned process.
The Drop trial used a newly added item 512 and removed it after selecting No.
The remaining inventory, equipment, and position matched the pre-trial record.
Its owned process exited normally and the account was offline.
The isolated rank trial created one test shell and three temporary inventory items.
After both clients exited and their accounts went offline, those items and their equipment rows were removed.
The test shell row was removed after confirming no remaining item referred to it.
The second character's vertical position changed by 0.007 and was restored offline.
Inventory slots, equipment, and the checked positions then matched their pre-trial values.

The recordings do not establish confirmed Drop effects or all pearlsack permissions.
They do not establish naming, equip, and Create Pearl packet contracts.
The Linkshell window implementation remains missing in the recorded Kuluu builds.
Each difference above is `needs-fix`; no enhancement is specified.
