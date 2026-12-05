# Run sheet: fishing release delay for rod break, monster, fsh7-9 and other races

Author: survey-131d-r23, 2026-12-05. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Beads: kuluu-next-f6s0.29.4 (gap "craft: Fishing release delay: rod break, monster and fsh7-9 results"), kuluu-next-dwfc.2.5 (gap "craft: Release delay for rod break, monster and fsh7-9 results and other races").
Related: kuluu-next-f6s0.29.19 (result provider), kuluu-next-f6s0.29.20 (Kuluu sends no Release for a server-set result), kuluu-next-de0d (monster route).
Method rules: [verify](../.agents/skills/verify/SKILL.md), [bead-cycle](../.agents/skills/bead-cycle/SKILL.md), [environment](../.agents/skills/bead-cycle/references/environment.md).
Provider: `lsb` local slot (ephemeral). Pins: reference `4cb22de1` baseline, game `30261102_0`. The runner writes a paired-observations file and comments on dwfc.2.5. The scorer decides rows and reason classes.

## State of the evidence

Already scored (do not redo): status 62 results (no-bite, give-up, timeout) matched on Hume M and F, Tarutaru M and F, Galka, Mithra, Elvaan M and F. Line break (60) differs on every one of those races, needs-fix dwfc.2.5 (reference about 5.0 s, Kuluu about 3.6 s). Sources: [Hume M](fishing-paired-observations-20261202.json), [Tarutaru M](fishing-paired-observations-survey-fish-w16-20261204.json), [Galka, Mithra, Elvaan](fishing-paired-observations-survey-fish-w19-20261204.json), [Mithra re-measure](fishing-paired-observations-survey-fish-w24-20261204.json), [Hume F, Tarutaru F](fishing-paired-observations-survey-67d9-p8-20261205.json), [Elvaan F](fishing-paired-observations-survey-67d9-p11-20261205.json).

Measured reference result-to-idle delays (Hume M, [w9](lock-bundle-survey-131d-r3-paired-observations-20261204-survey-131d-w9.json), [w16](lock-bundle-survey-131d-r3-paired-observations-20261205-survey-131d-w16.json), [p21](craft-fishing-residuals-survey-67d9-p21-20261205.json)):

| Result | Reference s | Kuluu s |
| --- | --- | --- |
| 58 caught | 5.1-6.2 (n=13+8) | 3.57-3.66 |
| 59 rod break | 4.9-5.3 (forced only, n=3) | 3.65 (natural, n=1) |
| 60 line break | 4.2-5.3 | 3.5-3.65 |
| 61 monster | 3.5-3.63 (natural, n=3); 4.1-4.2 forced | 2.84 (n=1) |
| 62 stop | 3.3-4.0 | 3.5-3.6 |

Server-set results during a fight: the reference releases after the result motion, Kuluu sends no Release and idles after the fight timeout (about 27 s). That is f6s0.29.20, not a delay difference.

Do not paired-run the rows below before the implementation lands. Check `git log -3 -- kuluu-session/src/fishing.rs` and `grep -n FINISH_SECS kuluu-session/src/fishing.rs`. While one 3.25 s constant remains (it did at survey time), a paired run only repeats the recorded differences. The rows stay different, needs-fix. Run the legs below to fill missing cells, or after the fix for the re-trial.

## Missing cells and what produces them

| Cell | Producible | Route |
| --- | --- | --- |
| Reference natural 59 (rod break) | Not yet. 0 in 21+12 casts | Leg A: unverified table route |
| Kuluu natural 61 re-sample, other races | Yes | Leg B |
| Reference and Kuluu natural 58 and 61 on non-Hume-M races | Yes | Leg B, race loop |
| Forced 58-62 mid-fight, both clients | Reference yes. Kuluu blocked until f6s0.29.20 | Leg C |
| fsh7-9 | No | See "Unproducible" |

## Shared staging (every leg)

1. Take the slot and pair. `BEADS_ACTOR=<actor> python3 scripts/host_capacity.py reserve --actor <actor> --pair --ttl 90m`, then `python3 scripts/lease.py acquire --pool pair --note kuluu-next-dwfc.2.5 --ttl 30m`. Empty pool: `python3 scripts/provision_trial_pair.py --pairs 2` (pre-authorized; `--race N` for a leg B race).
2. `python3 scripts/synthetic_provider.py local any lock acquire`. Note slot N. `python3 scripts/synthetic_provider.py local N creds` gives the slot accounts.
3. Fixture recipe, fixture `fishing-monster-db-selbina-248` (zone West Ronfaure 100), through `python3 scripts/synthetic_provider.py local N sql "<SQL>"`:
   - `UPDATE fishing_mob SET rarity=60000 WHERE mobid=17186819`
   - `UPDATE fishing_mob SET areaid=1 WHERE mobid=17186819` (required: areaid 0 gave no monster in 12 casts, areaid 1 gave 2 in 15)
   - `docker compose -p <slot project> restart map`, then relog both clients. Check `!exec print(GetMobByID(17186819) ~= nil)` is true.
   - Revert: `UPDATE fishing_mob SET rarity=1000, areaid=0 WHERE mobid=17186819`. `local N lock release` resets the database anyway.
4. Characters: Hume M or the race under test, level 99, Willow Fishing Rod 17391 (`!additem 17391`, equip to range) and Little Worm 17396 x60 (`!additem 17396 60`, equip to ammo). Fishing skill row 48 value 200 as in the p21 record.
5. Position, both clients: `!pos -367.755 -9.64 -448.463 100`. Reference accepts `/fish` at heading 1.34. w33 could not turn the reference to that heading with arrow keys or `!pos` (no rotation argument). Stage the facing before login instead: with the reference character logged out, set `chars.pos_rot` for heading 1.34 rad (rot byte about 55; check the sign against a state readback) together with `pos_zone=100` and the bank coordinates (`pos_y` is height). Read `player.heading` after login and confirm `/fish` before Leg B. Kuluu needs one 0.4 s turn with key `d` to reach heading 76. Carpenters' Landing is a second spot (zone 2, `UPDATE fishing_mob SET rarity=60000 WHERE mobid=16785409`, bank `-184.10 -0.837 109.79` rot 16), but there the reference refused the first spot at `72.25 -0.167 -420.29`.
6. Launch with `scripts/run-reference.py` (add `--skip-agreement`; without it the lobby launch timed out twice) and `scripts/run-client.py` with `FFXI_AGENT_LISTEN` and `FFXI_KEY_DRIVE` set. Use `run-client.py --executable` on a target no build touches. Set the Kuluu keyboard preset to Standard.
7. Wait about 30 s after zone-in before any chat capture. Kuluu marker-save startup chat lines (kuluu-next-njzd) fill the log until then. Count chat only after that wait, or filter the lines by text.
8. Attach one Kuluu agent socket client only. A second one blocks `pair_drive` GM lines. Space GM lines 2 s apart.
9. Connection flags for every `pair_drive.py` call: `--ref-port <P> --agent <sock> --key-drive <K>`.

## Input rules (both clients)

- Cast on Kuluu with the agent command `{"cmd":"fish"}`. Typed `/fish` through key-drive produced no cast. Cast on the reference with `python3 scripts/slash_line.py reference --port <P> '/fish'`.
- Kuluu arrows: `python3 scripts/kuluu_fish_bot.py --agent <sock> --key-drive <K> --left left --right right`. The default numpad4/numpad6 do nothing under Standard. The bot reads `fishing_progress` and `self_server_status`, taps one key per arrow, taps Enter at fish_hp 0, and stops at the result status. Its output is `{"result": N, "keys": M}`.
- Never tap numpad4 or numpad6 outside a fight. Each stray tap turns the character about 130 heading bytes and breaks the water gate for the next `/fish`. The key-drive port takes one TCP connection at a time: open and close per tap, so a held connection blocks the cast.
- Reference arrows: `python3 scripts/reference_fishing_arrow_clock.py --port <P> install --plan c150 --enter-after-zero-ms 1000`, then `read --out raw.json`, `remove`. Use `fight --out evidence.json --plan c150 --enter-after-zero-ms 1000` for a single cast. It retries `/fish` until 0x115 arrives.
- Enter on the reference: the tool never presses Enter unless asked (before survey-131d-n45 the sheet said it did; it did not). Without Enter every fight ends at the 30 s timeout as 62. `--enter-after-zero-ms 1000` injects Enter (DIK 0x1C, 100 ms hold) once, 1.0 s after stamina reads 0: the catch attempt, which yields 58, 59 or 61. `--enter-after-hook-ms 3000` injects Enter 3.0 s after s2c 0x115 (w36 used 2.4-4.4 s after status 57): that is an early Enter and always ends as 60 line break. Never use the hook form for Leg A or B.
- Esc during the fight is the give-up control. It is already matched; use it only to reset a stuck fight.

## Measurement (both clients)

- Delay = time from the result status (`self_server_status` 58-62 on Kuluu, s2c 0x037 status byte at body 0x2C on the reference) to the next status 0. Take the Kuluu times from the agent event timestamps. Take the reference times from `scripts/reference_packet_tap.py` (`xi.clock` stamps).
- Record also the Release c2s 0x110 mode 4 time, the result chat line, and the rod slot before and after.
- Sample at host load below 5 (`python3 scripts/host_capacity.py`). Load 13 to 17 read 5-12 s on the reference.
- n of 3 or more per result per client. Report each sample and the mean. Tolerance for matched: 0.5 s.

## Leg A: natural rod break (59), reference first

Why w36 and p21 got no reference 59 or 61 in about 60 casts (survey-131d-n45, from the evidence files; the server fishing C++ is not in `vendor/server`, only `src/map/utils/fishingutils.h`, so the roll itself is unread):
- w36 injected Enter 2.4-4.4 s after status 57. An Enter during the fight is the line-break control, so those casts ended as 60 (n=26) and never reached the catch attempt. 59 and 61 are decided only at the catch attempt (stamina 0 then Enter), so the w36 method could not produce them.
- p21 did Enter 1.0 s after stamina 0, so it reached the attempt. Reference monster hooks ended as 62 "too large to catch with this rod" and Kuluu got one 59 on the same fixture. The header shows the server keeps a `rbreak` chance and a `lose` chance per hook (`fishresponse_t`) and a `breakable` rod flag with `brokenRodId`. Working hypothesis: at the attempt the server rolls rbreak first and otherwise reports 62 "too large", so 59 is a chance, not a gate. The p21 note "stamina 4 or less" is the arrow-play condition to reach the attempt, not the break condition.
- Monster 61 (w16, p21, w18) needs a `fishing_mob` hook and a won fight (stamina 0 then Enter). w36 never reached it for the same reason as 59.

Staging recipe, one change at a time, map restart after each SQL change (the fishing tables load at map start):
1. Read only first: `SHOW TABLES LIKE 'fishing_%'`, `SHOW CREATE TABLE` on `fishing_rod`, `fishing_catch`, `fishing_fish`, `fishing_mob`, `fishing_area`, `fishing_group`, `fishing_bait`, and `SELECT * FROM fishing_rod WHERE rodid=17391`. Record the column names; the names below are the header's field names and may differ in SQL.
2. Rod: for rod 17391 set `breakable=1`, `brokenRodId` to a valid item (the Broken Willow Rod), and lower `maxRank` and `minRank` to 0. This makes any hooked fish exceed the rod and raises the rbreak chance. Verify with a Kuluu cast first: Kuluu already produced 59 on the p21 fixture, so Kuluu is the control that the fixture can break a rod.
3. Fish pool: use the p21 fixture (`UPDATE fishing_mob SET rarity=60000 WHERE mobid=16785409`, zone 2 Snipper row, areaid 0, Central Landing bank (-184.10, -0.837, 109.79) rot 16) for 59. Prefer a row whose difficulty is far above the rod (largest `fishing_fish.difficulty` in the area) so rbreak is high. For 61, use the w16 fixture in West Ronfaure (rarity 60000 on mob 17186819, areaid=1, bank `!pos -367.755 -9.64 -448.463 100`), which gave reference natural 61 twice. Both areas must be re-checked with `/fish` accepted on both clients (the reference refused one spot in p21).
4. Character: skill 48 value 200 or higher (`!setskill`-style GM line used in p21), Willow rod 17391, Little Worm 17396 x60, level 99. Keep the same bait on both clients; bait power changes the hook.
5. Run: `fight --plan c150 --enter-after-zero-ms 1000` on the reference, `kuluu_fish_bot.py` on Kuluu (Enter at fish_hp 0). Take at least 20 attempts per client per fixture, same server slot, same fixture, same session. Count 58, 59, 61, 62 per client.
6. If Kuluu gives 59 and the reference gives none in 20 attempts under the same rbreak setting, the difference is real: record the counts and the server rows as evidence, and open the question of how the reference client reports the attempt (the packet 0x037 status byte, not a chat line). If both give 59 at similar rates, sample for the delay.
7. A broken rod leaves the slot on both clients: `!additem 17391` between casts. Kill monster spawns after each 61 (see Leg B step 4).

## Leg B: monster (61), natural, both clients, race loop

Per race (Hume M done once; run Hume F, Tarutaru M and F, Galka, Mithra, Elvaan M and F as the pairs allow):
1. Shared staging with that race. Kuluu pair character from `provision_trial_pair.py --race N`.
2. Reference: repeat casts with the arrow plan until a result 61 (about 2 in 15) and 62 and 58 controls. Record the chat lines `caught a monster!` then `You didn't catch anything.`, and whether a crab (Tree_Crab 17186817 or the Land_Crab group) spawns and attacks.
3. Kuluu: same casts with the bot. Kuluu natural 61 was 2.84 s in one sample against 3.5-3.6 s on the reference; take n of 3 or more.
4. After each monster result kill the spawn so it cannot interrupt the next cast: `!exec for i=17186817,17186821 do local m=GetMobByID(i) if m then m:setHP(0) end end`.
5. The 58 and 62 results from the same casts fill the other race rows. 58 reference 5.1-6.2 s against Kuluu 3.6 s already differs on Hume M.

## Leg C: forced results mid-fight, 58 to 62

Reference side works. Kuluu side stays different until f6s0.29.20 lands, so run Kuluu only to confirm the fix.
1. Real cast on each client. Wait for status 57.
2. Render per character: `python3 scripts/synthetic_provider.py render fishing-0x037-result-59-rod-break --base <hex> --set 0x24:u32=<charid> --name r59--<char>`. Fixtures `fishing-0x037-result-58-caught`, `-59-rod-break`, `-60-line-break`, `-61-monster`, `-62-stop`. The base is the live 0x037 (reference: `xi.packets.last(false, 0x37)`). Without a base the other status fields are cleared.
3. Send the printed `!inject synthetic/r59--<char>.bin` line as a typed GM line. The agent chat route had no effect in w16. Reference injects 2.0 s after the hook; match the Kuluu inject to the same moment after 0x115, not 6.7 s later.
4. Server-set alternative, from survey-0a90-w40: `!exec player:setAnimation(<status>)` at 1.0 s into the fight. Both routes are server-set results.
5. No key presses. Record result-to-idle. Reference: 58 5.7-5.9, 59 4.9-5.3, 60 5.0, 61 4.1, 62 3.6-3.9 s.
6. After a fix, expect Kuluu Release within 0.5 s of those values.

## pair_drive.py steps per result

1. Before the cast: `python3 scripts/pair_drive.py state --path player.status` on both sides (expect 0).
2. Cast, then `python3 scripts/pair_drive.py wait 'player.status==57' --timeout 60 --side both`. Use `--pid` for each client so a dead producer fails the wait.
3. On the result: `python3 scripts/pair_drive.py wait 'player.status==<result>' --timeout 60`, then `capture --out <dir> --name r<result> --expect-change` (result motion frame on both clients, rod visible).
4. After the delay: `wait 'player.status==0' --timeout 30`, then `capture --out <dir> --name r<result>-idle`.
5. Compare: `python3 scripts/pair_drive.py compare --path player.status --path 'chat[-1].text' --loose`. The two status paths must agree. Record the chat text and rod slot too.
6. Golden: `python3 scripts/pair_drive.py golden fishing-result-<result> --path player.status --path 'chat[-1].text'` with only the reference attached records the values into `docs/trial-goldens/fishing-result-<result>.json`. With only Kuluu attached, run it again to check. Goldens cover state, not timing; keep the delay in the paired-observations file.
7. The path `player.status` is unchecked for fishing statuses. If `state` lacks it, read statuses from the Kuluu agent `self_server_status` events and from the reference packet tap, and use `compare` for chat text only.

## Unproducible branches

- fsh7-9: nudge motions that play during the arrow phase, not results, so they have no release delay (docs/fishing-rod-observations.json). Neither client drives them and no server input selects them. The gaps carry a proposed rescoping to nudge-motion observation; do not drop the clause without that evidence.
- Natural rod break on the reference: unproduced until Leg A finds a table route. LSB fishing is C++ over database pools, so a Lua overlay cannot choose a catch.
- Forced results on the Kuluu side before f6s0.29.20 lands: Kuluu never releases. Score nothing from them.
- Race and rod grid beyond Hume M for rod break and monster: only as far as Leg A and B produce them. A second rod (Bamboo 17389) was never run.

## Evidence record and closing

Write `docs/fishing-paired-observations-<actor>-<date>.json`: identities (reference pin, Kuluu executable sha256 and HEAD, slot, characters, host load), fixture SQL, each sample, rows with status and reason class. Expected rows: 59, 61 and 58 on each race. Comment the path on dwfc.2.5, and on f6s0.29.4 for the rod-break and monster rows. Do not mark rows matched from a single run, from forced-against-natural pairs, or from samples taken before the fix and the bot are in the same build.
Cleanup: `/shutdown` both clients, end only your own PIDs with SIGTERM, `local N lock release`, `lease.py release --all`, `host_capacity.py release --actor <actor>`.
