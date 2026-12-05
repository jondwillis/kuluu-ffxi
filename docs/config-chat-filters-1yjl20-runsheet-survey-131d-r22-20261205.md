# Config > Chat Filters residual gaps run sheet (kuluu-next-1yjl.20)

Author: survey-131d-r22, 2026-12-05. File-only preparation. Nothing here was run. No client, lease or lock was used.
Bundle for the checker: kuluu-next-obdg.2 (the lock bundle the two-client-social gap names). Scorer: the coordinator.
Write results to `docs/config-chat-filters-1yjl20-paired-observations-<actor>-<date>.json` and comment on kuluu-next-1yjl.20.
Pins: reference `4cb22de1`, game `30261102_0`, baseline profile. Kuluu: record HEAD and the SHA-256 of `target/debug/kuluu`.

## Gaps covered

1. "Config > Chat Filters: System Lv. 3 Countdowns, lot results and others' synthesis/fishing results filters" (group two-client-social).
   Open parts: Lv. 3 Countdowns, others' synthesis and fishing. Lot results was paired by survey-67d9-p23: row ON hid no lot or obtain line in either client.
2. "Config > Chat Filters: allies rows 24-29, NPC rows 42-45 and Campaign-Related Data suppress their lines" (group settings-bindings).
   The wire words are matched (`docs/config-reachable-paired-observations-survey-67d9-p19-20261205.json`). Line suppression is unobserved.

Row numbers follow `docs/chat-filter-option-words.md` (the reference order). The Kuluu list in `kuluu-render/src/hud/config_page/list_pages.rs` has the same order.
Note: `docs/chat-filters-two-client-paired-observations-survey-67d9-p22-20261205.json` calls Lot results "row 48". By the reference order it is row 47, Others' synthesis is 46, Campaign is 48.

## Prior evidence read

- `docs/config-chat-filters-system-bazaar-w94-20261203.json`: Lv. 1 and Lv. 2 paired on the reference. A `/logout` printed no countdown line within 9 s.
- `docs/chat-filters-two-client-paired-observations-survey-67d9-p22-20261205.json`: party of two, held Forest Funguar 17187262, `addTreasure(4096)` made a pool; `/lotall` printed nothing.
- `docs/two-client-social-fixtures-20261203.md` F1 (held mob, pool lines) and the `alliance-three-client` staging in `docs/alliance-three-client-paired-observations-20261201.json`.
- `docs/settings-bindings-paired-observations-survey-67d9-p27-20261205.json`: ally and NPC lines were not reachable on the shared server.
- Wire: rows 24-29 are B24, B18-B22; rows 42-45 are B25, B10-B12; row 46 is B26; row 47 is B27; row 48 is C10; row 55 is the System Lv setting (all in `docs/chat-filter-option-words.md`).

## Needs per row

| Rows | Message to produce | Stimulus | Second character | Lock server |
| --- | --- | --- | --- | --- |
| 55 Lv. 3 Countdowns | countdown text, if any | P1 to P3 below | none | P1 no, P3 yes |
| 46 Others' synthesis (and fishing) | other player's synthesis result line | S1 | one crafter (the pair) | no |
| 47 Lot results | lot and obtain lines | done (p23); re-run only if the pool route changes | the pair, partied | no |
| 24-29 allies | ally special action, effects, hit, miss, evade, damage-taken lines | A1 | a third party of at least one character, in the observer's alliance | yes (held mob) |
| 42-45 NPCs | NPC special action, effects, hit, miss lines | N1 to N3 | none or one | yes (held mob) |
| 48 Campaign-Related Data | campaign chat lines | none found | n/a | not producible (see below) |

Rows 42-45 labels are a guess at the line class; which row each candidate hits is part of the observation. Record the line text and the row that hides it.

## Not producible so far

- Row 48 Campaign-Related Data: LSB sends only the 0x071 influence packet (`build/lsb-server/src/map/packets/s2c/0x071_influence_campaign.cpp`). It sends no campaign chat line and no GM command starts a campaign fight.
  Mark the row `not-producible` with that cause. It needs a synthetic-provider injected line. File a Bead for the provider only after the coordinator agrees.
- Row 45 Missed attacks by NPCs: scored only if N1 to N3 give a miss line. Else mark it unobserved with the attempt count.
- Fishing half of row 46: needs a rod, bait, a fishing zone and the LSB `addfish.lua` command state. Treat as optional; the synthesis half is the required evidence.
- Lv. 3 Countdowns: if P1 to P3 all print no line in the reference, record `no producible countdown line`. Do not score the row from the Config page alone.

## Fixture

1. Lease: `BEADS_ACTOR=<actor> python3 scripts/lease.py acquire --pool pair --note kuluu-next-1yjl.20`. Each client uses one account; account leases print names and credential paths.
2. Alliance rows (A1) need a third character that fights. Run it as a headless Kuluu partner or a third pair (`--pool pair` twice). If the pool is empty, `python3 scripts/provision_trial_pair.py --pairs 2` is pre-authorized.
   Stage party and alliance by SQL as in the alliance record above (zone 230 staging, three partyids sharing one allianceid). Restore from the dump afterwards.
3. Lock server for held-mob rows (A1, N1 to N3, P3): `python3 scripts/synthetic_provider.py lock acquire --ttl 3h --note kuluu-next-1yjl.20`, or fold into lock bundle kuluu-next-obdg.2 with `bd dep add kuluu-next-obdg.2 kuluu-next-1yjl.20 -t tracks` if the coordinator agrees. Label every held-mob result `synthetic provider (not LSB-produced behaviour)`.
4. Launch both clients as in `docs/lock-bundle-obdg2-runsheet-20261203.md` sections 1 and Pitfalls: reference with `--reference-profile baseline --window 1280x720`, Kuluu with `FFXI_KEY_DRIVE`, `FFXI_AGENT_LISTEN=/tmp/<actor>.sock`, the saved graphics profile hides battle lines in a Log tab, so use the minimal-ui profile, as p22 found.
5. Driver: `P="python3 scripts/pair_drive.py --ref-port <port> --agent /tmp/<actor>.sock --key-drive <kport>"`. GM lines: one per 3 s, each character sends its own.
6. Mob and held-fight lines, from docs/two-client-social-fixtures-20261203.md F1: `!pos 147 -49.7 116 100`, `!mobhere 17187262`, then the setPos, NO_MOVE and setUnkillable lines, then `!getid` to guard the target, `!mobskill 308 17187262` and `!mobskill 309 17187262`. Create the mob only after both observers stand in the zone. Do steps 2 to 4 of F1 within 10 s.

## Reading chat

- Reference: the control `chat_log` (mode and text). A line prints three times in its chat box; count once. Record the mode of each line.
- Kuluu: no chat query exists (kuluu-next-j48h). Read every line from screenshots: `$P --side kuluu capture --name <step>-kul --out <abs dir>`, then open the PNG. Keep a capture before and after each stimulus.
- Pair every sample: `$P capture --name <step> --out <abs dir>` takes both sides. `pair_drive.py compare` and `golden` cover state paths only, not Kuluu chat.
- Learn the option path names once: `$P state --scene --path config`. Use the printed names in `compare` and `golden`, and do not invent them.

## Filter toggle steps (both clients)

Same on each side. Each row toggles with one Enter (Hold exists only on Tell, Party, Linkshell, Linkshell 2, Unity).
1. Open the menu: reference `$P --side ref key numpad-` (the numpad minus key); Kuluu `$P --side kuluu key minus`. Kuluu opens its menu only with `-`; it keeps its last Config cursor row, the reference Chat Filters page restarts at row 1.
2. `$P --side both menu-goto Config` where the label resolves; else key down and read the cursor with a capture. Open Chat Filters.
3. Move to the row by count from row 1 (row 24 is 23 downs). Capture the highlighted row before each toggle and confirm the label.
4. Enter once. Capture: the row reads ON. Esc out.
5. Restore at the end of each step group: toggle the row back OFF on both, then capture the page. The chat word state must read as the start (`chatfilters` words) in SQL on both characters.
6. Run each group in the order OFF, ON, OFF. A "hidden" result needs the same stimulus visible in the OFF run on the same client.

## Steps

### Group P: Lv. 3 Countdowns (row 55)

Aim: find any line that a countdown produces, then test whether Lv. 3 hides it.

- P1 (shared server, no lock). Reference: `/logout` and `/shutdown` with Lv. 3 OFF. The reference printed no line in w94 within 9 s; keep the log for 25 s. Cancel with `/logout` again or any move before it ends. Kuluu: same, read from screenshots.
  If either client prints a countdown line, run it again with row 55 ON and record shown or hidden. If neither prints one, record `no countdown line from /logout` and go to P2.
- P2 (shared server). `!exec player:countdown(20)` on each character, once. It draws a countdown bar in LSB (`GP_SERV_COMMAND_BATTLEFIELD::addCountdown`). Capture at 0, 3 and 10 s. Record bar and chat line separately. p23 saw no bar and no line outside a battlefield; repeat only after a `!pos` into a battlefield zone is staged.
- P3 (lock server). Enter a battlefield or instance whose timer sends countdown text, with both characters, then repeat P2 and the natural start timer, Lv. 3 OFF then ON. Pick the battlefield from `docs/lock-bundle-obdg2-runsheet-20261205.md` if it names one; otherwise record P3 as unrun with the missing source.
- Expected result: unknown. The reference is the oracle; Kuluu must match. If the reference hides a line with row 55 ON and Kuluu shows it, file needs-fix under kuluu-next-1yjl.20 (Kuluu does not link System rows yet, kuluu-next-1yjl.48).

### Group S: Others' synthesis and fishing (row 46)

Two characters in one zone, same area. A is the observer, B the crafter. Run reference observer first, then swap roles for Kuluu observer.
- S1.1 Both: `!pos 147 -49.7 116 100`. Check each other with a capture.
- S1.2 B: stage a recipe with `python3 scripts/two_actor_pool.py synth <items>` (read-only recipe query and the crafter's `!additem` lines). One simple recipe, one crystal, as the tool prints. B: `!additem 4096 1`, `!additem 4 1` are its default lines.
- S1.3 A: row 46 OFF. B synthesizes. Capture A's log before, at the end of the animation, and 5 s later. Record the exact line (success, or failure).
- S1.4 A: row 46 ON. B repeats the same recipe (restage items). Same captures. Hidden or shown.
- S1.5 A: row 46 OFF (restore).
- Expected result: unknown. LSB acts on the bit only server-side (w94), so the observer's line may be absent in both states. If it is absent with OFF, record `no line to filter` and mark the row unobserved.
- Fishing (optional): needs the LSB `addfish.lua` command state and a water zone; skip unless S1 shows a line on the reference.

### Group L: Lot results (row 47), only if the pool route changed

- L1 Party A and B: `/pcmd add <B name>` from A, `/join` on B. Kuluu `/pcmd add` printed nothing in p22; use the reference as the inviter.
- L2 Row 47 OFF. A: `!exec player:addTreasure(4096)`. B: open the Treasure Pool, lot (the reference menu route; Kuluu key route). Read the lot line on A.
- L3 Row 47 ON on A. Repeat. Expected (p23): no line hidden in either client. The row stays as scored; do not rerun unless asked.

### Group A: Allies rows 24-29 (lock server, third character)

Stimulus: a member of another party in the observer's alliance acts in a fight against a held mob. Observer is the subject character; the ally C fights.
- A1.1 Stage the alliance by SQL (partyid and allianceid for the three characters, zone 230), then log in; confirm the observer's party list shows the alliance (capture).
- A1.2 Move to the fight spot: `!pos 147 -49.7 116 100` on all three. Spawn and hold the mob with F1 lines; C engages it with `!exec GetMobByID(17187262):updateEnmity(player)` sent by C.
- A1.3 C: `!godmode` (so C survives), then attacks and `!mobskill 309 17187262` and `!mobskill 308 17187262` each 3 s apart, up to 10 tries. The observer must be near enough to see C. Record lines by class: ally special action started (row 24), effects (25), hit (26), miss (27), evade (28), damage taken (29).
- A1.4 Observer toggles rows 24-29 ON together, repeats A1.3, then each row alone for the classes observed in OFF. Capture each pass. "Hidden" = the same line class absent with the row ON.
- A1.5 Run the reference observer first, then the Kuluu observer; the mob is global, so respawn between passes (`!despawnmob`, spawn again, send the hold lines again).
- Expected result: unknown. Matched when both clients hide the same line classes. Rows with no observed line class stay unobserved (not matched).
- Safety: the reference crashed in a party state in w2; take non-party samples first for any other row, and keep the alliance step last.

### Group N: NPC rows 42-45 (lock server)

Which actor counts as an NPC for these rows is itself unobserved. Try each candidate; stop when a line appears.
- N1 Trust: `!exec player:spawnTrust(<trust id>)` from the observer (see the LSB command files `addalltrusts.lua` and `trustengage.lua` for the id source), engage the held mob. Trust lines may belong to party rows 18-23; record which row hides them.
- N2 Pet: a job with a pet (`!changejob BST 99`, `!exec player:spawnPet(<id>)`) fighting the held mob; the pet's lines are the candidate.
- N3 Mob versus mob: `!exec GetMobByID(<a>):updateEnmity(GetMobByID(<b>))` with two held mobs; the lines belong to foes rows 30-35 and show whether any NPC row catches it. Record it as a negative control only.
- For each candidate that gives a line: rows 42-45 OFF, then ON together, then one alone. Same read as group A.
- Row 45 and others without a line: `not observed`, with the attempts listed.

### Group C: Campaign-Related Data (row 48)

`not-producible` on LSB (see above). Record: row 48 toggles and the word C10 matched (p19). No suppression test. Do not score the row.

## Compare, golden and scoring

- `$P compare --path config.<option> ...` after each toggle, using the paths from `state --scene --path config`. Both sides must show the same state.
- `$P golden chatfilters-<group>-<row> --path <config path>`: with the reference attached it records into `docs/trial-goldens/`; with only Kuluu attached it checks Kuluu. Commit the golden with the evidence file.
- Each result row in the evidence JSON: row number, stimulus, line text, reference mode, Kuluu screenshot path, OFF result, ON result, verdict (`matched`, `different`, `no line to filter`, `not-producible`), and the reason class for any difference.
- The coordinator scores. A row with no observed line is `unobserved`, not `matched`.

## Restore and cleanup

- All rows back to OFF on each client; capture the final Chat Filters page.
- `!despawnmob 17187262`, `!pos` both back, then `/shutdown` each client; wait 90 s before a relaunch on the same account.
- SQL: compare `chats` filter words and any staged party rows with the dump; re-apply the restore script after all logouts, as in the alliance record.
- Release leases: `python3 scripts/lease.py release --all`, `lock release` for the lock server, `python3 scripts/host_capacity.py release --actor <actor>`.
