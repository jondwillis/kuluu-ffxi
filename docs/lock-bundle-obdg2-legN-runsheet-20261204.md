# Lock bundle obdg.2 leg N run sheet (monster families ahriman and skeleton)

Author: survey-a0a0-w68, 2026-12-04. Label for every result: `synthetic provider (not LSB-produced behaviour)`.
Server: own local slot (`local any lock acquire`). Pins: reference `4cb22de1` baseline (`--reference-root build/reference-november`), game `30261102_0`.
Pair: Surveyref (reference) and Surveynat (Kuluu), leased. Screen is locked: control `screenshot` for the reference, key-drive `screenshot` for Kuluu. No timed frames, so the swing timing `kuluu-next-dwfc.4.15` is skipped.
Recipe: [section 9 corrections](lock-bundle-obdg2-runsheet-20261203.md) and [w18 evidence](lock-bundle-obdg2-paired-observations-20261204-w18.json). GM lines 3 s apart, `!exec` under 130 bytes, read back with `printToPlayer`, nil-check the spawn result.

Gaps run here: "Monster-family animation coverage beyond the sampled actors".
Open gaps of this bundle that leg N does not run (timed frames, other fixtures or other builds): "Party battle music: Kuluu played track (103 or 109) at each observer distance from a party-claimed monster", "Party battle music: solo control (observer not in the party) plays slot 2 track 101, and the reference boundary at 44.6 and 45.57 yalms", "Config > Misc. 3: Weapon Effect ON/OFF during weapon-skill action visuals (Fast Blade with a glowing weapon)", "Screen-space distortion on enemy-target effects (Slow, Silence, Paralyze, Bind) and a confirmed ring-class draw", "Locked-on analog stick travel at 150 degrees and its mirror in open ground", "Config > Chat Filters: System Lv. 3 Countdowns, lot results and others' synthesis/fishing results filters", "Config > Chat Filters: chatfilters_1 bits 0-1 suppression of others' melee lines", "Config > Chat Filters foes rows 30-35: isolate the line each row hides (party and non-party fights)", "Config > Log Window 1/2 routing of For Self resist rows".

## Members (run order, one hold, reference role then Kuluu role)

| # | Family, fixture | Inputs | Capture | Scores |
| --- | --- | --- | --- | --- |
| 1 | held Forest Funguar `kuluu-next-ktv1` gate | `!mobhere 17187262`, hold line, place 2.4,-0.8 | mob held 20 s at melee range in both clients | fixture gate |
| 2 | ahriman `ahri`, West Ronfaure, probe ids 17187365 to 17187381 | `!spawnmob` per id, 3 s apart; first species `Ahriman` held; idle, engage (reference `/targetnpc`, `/attack <t>`; Kuluu agent `engage`), `!mobskill 550` | idle, melee, Hypnosis screenshots, chat lines | family model, melee, action |
| 3 | skeleton `skel`, Enchanted Bones 17187084 | same as 2, skill 478 | same | family model, melee, action |

Stop at the first fixture failure and record it. Release the server, clients and leases at the end.
