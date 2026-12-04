# Lock bundle obdg.2 leg O run sheet (monster families yagudo, evil weapon, antlion, slime, ahriman)

Author: survey-a0a0-w74, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`). Pins: reference `4cb22de1` baseline (`--reference-root build/reference-november`), game `30261102_0`.
Pair: leased `sv*` pair; Screen is locked: control `screenshot` for the reference, key-drive `screenshot` for Kuluu. `FFXI_AGENT_LISTEN=auto`. No timed frames, so the swing timing `kuluu-next-dwfc.4.15` is skipped.
Recipe: [section 9 corrections](lock-bundle-obdg2-runsheet-20261203.md) and [leg N](lock-bundle-obdg2-legN-runsheet-20261204.md) ([w68 evidence](lock-bundle-obdg2-legN-paired-observations-20261204-w68.json)).
GM lines 3 s apart (never under 2 s), `!exec` under 130 bytes, read back with `printToPlayer`, nil-check the spawn result.

Gaps run here: "Monster-family animation coverage beyond the sampled actors".
Open gaps of this bundle that leg O may not run (timed frames, other fixtures or other builds): "Party battle music: Kuluu played track (103 or 109) at each observer distance from a party-claimed monster", "Party battle music: solo control (observer not in the party) plays slot 2 track 101, and the reference boundary at 44.6 and 45.57 yalms", "Config > Misc. 3: Weapon Effect ON/OFF during weapon-skill action visuals (Fast Blade with a glowing weapon)", "Screen-space distortion on enemy-target effects (Slow, Silence, Paralyze, Bind) and a confirmed ring-class draw", "Locked-on analog stick travel at 150 degrees and its mirror in open ground", "Config > Chat Filters: System Lv. 3 Countdowns, lot results and others' synthesis/fishing results filters", "Config > Chat Filters: chatfilters_1 bits 0-1 suppression of others' melee lines", "Config > Chat Filters foes rows 30-35: isolate the line each row hides (party and non-party fights)", "Config > Log Window 1/2 routing of For Self resist rows".

## Ids (read in `build/lsb-server` at `73e01519`, `data/zones/<zone>/mobs.yaml`; the Pyracmon rows with no region are not loaded, which is why leg N saw `Invalid mob ID`)

| Family | Zone | Id | Template, model, skill list | Skill |
| --- | --- | --- | --- | --- |
| yagudo | West Sarutabaruta 115 | 17248409 | Yagudo Initiate, model 580, list 270 | 620 Sweep |
| ahriman | Beaucedine Glacier 111 | 17231898 | Bat_Eye, model 264 (ahri), list 4; Pyracmon rows have no region | 550 Hypnosis |
| antlion | Attohwa Chasm 7 | 16805992 | Hunter Antlion, model 1347, list 26 | 275 Sand Blast |
| evil weapon | Batallia Downs 105 | 17207635 | Evil Weapon, model 451, list 110 | 513 Smite of Rage |
| slime | Castle Oztroja 151 | 17396050 | Ooze, model 292, list 229 | 432 Fluid Toss |

## Members (run order, one hold, reference role then Kuluu role)

| # | Family, fixture | Inputs | Capture | Scores |
| --- | --- | --- | --- | --- |
| 1 | held Forest Funguar `kuluu-next-ktv1` gate | already passed in w17; the family hold line replaces it | none | fixture gate |
| 2 | yagudo `yagu` and ahriman `ahri` | `!pos` into the zone, `!spawnmob ID`, place 2.4,-0.8, hold line, engage, `!mobskill` | idle, melee, action screenshots and chat lines | family model, melee, action |
| 3 | antlion, evil weapon, slime | same | same | same |
| 4 | W1, W2, W4, W5 | screenshot-checkable only | see evidence file | see evidence file |

Stop at the first fixture failure and record it. Release the server, clients and leases at the end.
