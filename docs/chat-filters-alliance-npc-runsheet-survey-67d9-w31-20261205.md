# Chat Filters allies rows 24-29 and NPC rows 42-45: four-account runsheet (kuluu-next-brrx)

Author: survey-67d9-w31, 2026-12-05. File-only preparation plus one new tool (`scripts/headless_partner.py`). No client, server or lease was used. Nothing here was run live.
Serves gap: "Config > Chat Filters: allies rows 24-29, NPC rows 42-45 and Campaign-Related Data suppress their lines" (owner kuluu-next-1yjl.20). Wire words are matched (p19); line suppression is unobserved (p68, w85).
Row 48 Campaign-Related Data stays `not-producible` (LSB sends only the 0x071 influence packet). Do not spend time on it.
Row numbers follow `docs/chat-filter-option-words.md`. Pins: reference `4cb22de1`, game `30261102_0`, baseline profile; LSB `73e01519`.
Also read `docs/config-chat-filters-1yjl20-runsheet-survey-131d-r22-20261205.md` (groups A and N, toggle steps, reading chat). This sheet makes those two groups runnable in one hold.

## Accounts and roles

| Id | Account | Client | Role |
| --- | --- | --- | --- |
| R | leased pair, reference side | reference | observer 1, leader of party A |
| K | leased pair, Kuluu side | Kuluu window | observer 2, member of party B |
| H1 | `sv8ref1128` char Lobbyrone (charid 26), `survey8-ref-login.json` | headless Kuluu | party A member; fights for K's pass |
| H2 | `sv8nat1128` char Lobbykone (charid 28), `survey8-nat-login.json` | headless Kuluu | party B leader; fights for R's pass |

Lobbyrone and Lobbykone ran as headless partners in `docs/alliance-three-client-paired-observations-20261202.json`. Use other accounts from `docs/trial-characters.json` if the baseline lacks them (check in step 3).
A local slot holds private `xs` copies of the trial accounts, so no shared account lease is needed for H1 and H2. The leased pair names come from `lease.py acquire --pool pair`.
Alliance shape: party A = R + H1; party B = H2 + K. Observer R sees K and H2 as allies; observer K sees R and H1 as allies. One fight with H1 and H2 both active gives both observers party lines and ally lines at once, told apart by actor name.

## New tool: headless partners

`scripts/headless_partner.py` (test: `python3 -m unittest test_headless_partner` in `scripts/`, 7 tests pass).
It launches `kuluu play --character <name> --headless` with `--agent-listen`, a private credential file in the environment, the pinned certificate and the host capacity gate (`admit('kuluu')`). It also sends agent lines and stops a partner by the pid it started.

```sh
python3 scripts/synthetic_provider.py local N creds survey8-ref-login.json /abs/h1.json   # then survey8-nat-login.json for H2
python3 scripts/headless_partner.py launch --credentials /abs/h1.json --character Lobbyrone \
    --server-ports <auth,data,view,search from the acquire> --socket /tmp/h1.sock
python3 scripts/headless_partner.py send --socket /tmp/h1.sock --chat '!pos 147 -49.7 116 100' --read 2
python3 scripts/headless_partner.py send --socket /tmp/h1.sock --json '{"cmd":"engage","target_id":17187262}' --read 2
python3 scripts/headless_partner.py stop --socket /tmp/h1.sock
```

Socket paths stay under 103 bytes (use `/tmp/h1.sock`). Each `send` opens a fresh connection; attach no other client to a partner socket. `--chat` lines are capped at 120 bytes. `--pause` (default 3 s) spaces several lines.
Untried live: the first run proves it. If `launch` exits, read `/tmp/h1.sock.log`. A partner that ignores `stop` can be ended with the same pid file; after an unclean exit wait 90 s before the next login.
If the launch flags need a change, fix the script and its test, not this sheet.

## Fixture steps (one hold, about 2.5 h)

1. Capacity: `python3 scripts/host_capacity.py` shows room for one pair plus two Kuluu clients (headless sessions count as `kuluu`). Wait or pick another host if not.
2. Hold: `BEADS_ACTOR=<actor> python3 scripts/lease.py acquire --pool pair --note kuluu-next-brrx`, then `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-brrx`. Record slot N, ports and host. Run later server commands as `local N ...`. This is lock-server work and runs on the slot only.
3. Partner setup (before any partner login; `gmlevel` is read at login):
   `local N sql "select charname,gmlevel from chars where charname in ('Lobbyrone','Lobbykone')"`; if a row is missing, pick other accounts.
   `local N sql "update chars set gmlevel=5 where charname in ('Lobbyrone','Lobbykone')"`. `!exec` needs level 4. Local slot accounts are private copies, so this edits only the slot.
   Optional: after the update, `local N snapshot save brrx-gm5` (all clients logged out) lets later holds start from it.
4. Credentials for R and K: `local N creds <leased source> <abs out>` each. Launch R and K as in the r22 sheet "Fixture" steps 4 and 5 (reference `--reference-profile baseline --window 1280x720`; Kuluu minimal-ui with `--chat-keep-visible`, `FFXI_KEY_DRIVE`, `FFXI_AGENT_LISTEN=/tmp/<short>.sock`, `--server-ports` from the acquire).
5. Launch H1 and H2 with `headless_partner.py launch` (above). Confirm each by `send --json '{"cmd":"snapshot"}' --read 3`.
6. Stage position by SQL before any login, for all four characters: `local N sql "update chars set pos_zone=100,pos_x=147,pos_y=-49.7,pos_z=116 where charid in (...)"` (West Ronfaure, open ground). Never use `!pos` to change zone. Set `XI_CONTROL_PORT` to the leased `reference-port` and pass it to `pair_drive.py --ref-port`. Capture R and K to confirm all four are in view.
7. Stage jobs on H1 and H2 (casters give "special action" lines; melee gives hit, miss and evade lines): `!addallspells`, `!changejob WHM 75` (17 bytes), `!mp 2000`. Check the job in a headless `snapshot`.
8. Esc out of Config before testing. The reference applies a Chat Filters row to new lines only after you leave every Config level (four Esc presses); a pass taken with the menu open shows every line and is void. Do this after each toggle on both clients.
   Chat Filters: every row OFF on R and K at the start. Capture rows 24-29 and 42-45 on both. Save the Chat Filters word state (`chatfilters` columns) with `local N sql` for restore evidence; the slot is deleted on release so no SQL restore is needed.

## Phase N: NPC rows 42-45 (no party yet)

Superseded: use `docs/chat-filters-npc-rows-battle-source-runsheet-survey-67d9-w32-20261205.md` (`!synnpcfight`, kuluu-next-ij6n). It explains why N1-N3 gave no line.

Take non-party samples first: the reference crashed once in a party state (w2). Observers R and K stand at the fight spot, unparted.
Trust Shantotto (`spawnTrust(896)`) gave no attack line in 150 s (p68), so it is not retried here. Candidates, in order; stop at the first that gives a line:

- N1 mob versus mob. Mobs: Forest Funguar 17187262 (index 446) and 17187261 (index 445), both level 5 to 6, in the same zone as the observers.
  H1: `!mobhere 17187262` then the three F1 lines of `docs/two-client-social-fixtures-20261203.md` (setPos 2 yalms ahead, NO_MOVE, setUnkillable; 101, 101 and 89 bytes). Do them within 10 s of the spawn.
  H2: `!mobhere 17187261`, same lines for 17187261. Place the two mobs 3 yalms apart, 8 to 10 yalms from R and K.
  Start the fight: `!exec GetMobByID(17187261):updateEnmity(GetMobByID(17187262))` (61 bytes) and the reverse. LSB `updateEnmity` engages any non-NPC entity, so a mob target is accepted.
  Both mobs are set unkillable, so the fight runs. Watch 60 s. Record every line class and its reference mode.
- N2 pet. H1 `!changejob SMN 75`, `!addallspells`, `!mp 2000`, then `!exec player:spawnPet(xi.petId.CARBUNCLE)` (41 bytes) or the avatar spell by menu. Fight the held mob 17187262 with H1 engaged (`!exec GetMobByID(17187262):updateEnmity(player)`, 47 bytes). A pet of another player may count as a party-class or NPC-class actor; the observation decides.
- N3 trust of another player. H1 `!exec player:spawnTrust(896)` and engage as above. Only if N1 and N2 give nothing.
- For each candidate that gives a line: row set OFF, then rows 42-45 ON together on both clients, then repeat the same fight and compare hidden classes. Then one row alone for each class seen. Record the class text, mode, and which row hides it.
- A class with no line is `unobserved` with the list of attempts. Row 45 (missed attacks by NPCs) needs a miss line.

## Phase A: allies rows 24-29 (last, in the party state)

Form the alliance in this order. Each step is checked by a capture of both party lists. Agent lines go to the partner socket with `headless_partner.py send --json`.
1. Party A: R sends `/pcmd add <H1 name>` (reference inviter). H1: `{"cmd":"party_respond","accept":true}`.
2. Party B: H2 sends `{"cmd":"party_invite","name":"<K name>"}`. K accepts on its agent socket with `{"cmd":"party_respond","accept":true}` (Kuluu `/pcmd add` printed nothing in p22, so Kuluu never invites).
3. Alliance: R sends `/acmd add <H2 name>`. H2: `{"cmd":"party_respond","accept":true}` (H2 leads party B). Confirm the allied list window on R and K. This is the formation used for kuluu-next-f6s0.26.3 (`docs/alliance-kick-leader-paired-observations-20261202.json`).
4. Held mob: H2 `!mobhere 17187262`, the three F1 lines, then `!getid` to check the id (H2 must target the mob first). Mob index 446.
5. Fight: H1 and H2 both engage (`{"cmd":"engage","target_id":17187262}`), then each casts Dia (spell 23) for effect lines: `{"cmd":"action","target_id":17187262,"target_index":446,"kind":{"kind":"cast_magic","spell_id":23,"pos_x":0,"pos_y":0,"pos_z":0}}`. Both `!godmode 1` first.
   Mob skills at the allies: `!mobskill 308 17187262` and `!mobskill 309 17187262` (one per 3 s, up to 10) give "special action started" and damage-taken lines. A level 5 mob may miss a level 75 target often: set `!setmoblevel 60` with the mob targeted, or fight at a lower job level (`!changejob WHM 20`) if no hit or evade line appears.
   Melee gives rows 26 to 28 (hit, miss, evade); casting gives rows 24 and 25; mob hits on the ally give row 29.
6. Read lines by actor name: H1 is a party member of R and an ally of K; H2 is a party member of K and an ally of R. Party rows (18-23) should hide the party-member lines, ally rows (24-29) the other pair. Record both so the classing is visible.
7. OFF pass, then rows 24-29 ON together on both clients, repeat step 5 (respawn the mob between passes: `!despawnmob 17187262`, redo step 4), then each row alone for the classes seen in OFF. Capture each pass on R (chat_log, mode) and K (screenshots, no chat query: kuluu-next-j48h). "Hidden" means the same class absent with the row ON.

Run the reference observer's pass and the Kuluu observer's pass in the same fight; each reads its own log. A paired result needs the same class seen on both clients in the OFF pass.

## Cleanup and scoring

- Rows back OFF on R and K (capture the page). `!despawnmob` the mobs. `/shutdown` R and K; `headless_partner.py stop` for H1 and H2. Wait 90 s before relogin.
- `local N lock release`, `python3 scripts/lease.py release --all`, `python3 scripts/host_capacity.py release --actor <actor>`.
- Evidence: `docs/config-chat-filters-alliance-npc-paired-observations-<actor>-<date>.json`: per row, stimulus, line text, reference mode, Kuluu screenshot path, OFF and ON result, verdict (`matched`, `different`, `no line to filter`), server slot, host, executable hashes. Mark the held mob `synthetic provider (not LSB-produced behaviour)`.
- The coordinator scores. A row with no observed line is `unobserved`, not `matched`.

## Open questions

- Which actor class the reference files as NPC in rows 42-45 (mob versus mob, pet, trust). The order above tries the cheapest first. If none gives a line, file a precise harness bead for a provider that makes an NPC-type actor attack; none exists in the LSB scripts read here.
- Whether Lobbyrone and Lobbykone exist in the local baseline with usable levels, and whether `headless_partner.py launch` logs them in as written (untested live).
- Whether H1 and H2 reach level and MP for Dia after `!changejob WHM 75` with no `!addallspells` delay; confirm with a headless `snapshot` before the fight.
- The reference may crash in the party state (w2). Phase N runs first for that reason; keep Phase A last and record a crash as a result.

## Run notes (survey-67d9-p75, 2026-12-05, kuluu-next-brrx)

Phase A ran live. Evidence: `docs/config-chat-filters-alliance-row43-paired-observations-survey-67d9-p75-20261205.json`.
- Alliance formed as written: `/pcmd add Lobbyrone` from R then `party_respond` on H1; H2 `party_invite` K and K `party_respond` on its agent socket (`headless_partner.py send` works on it); R `/acmd add Lobbykone`, H2 `party_respond`. Both clients showed the alliance.
- Fixture: `!mobhere 17187262`, then setPos, NO_MOVE and setUnkillable lines (3 s apart), `!exec GetMobByID(17187262):updateEnmity(player)` from H2, then agent `engage` (send it twice; it can answer "out of range"). Casting Dia: the `cast_magic` action with spell 23. `!mobskill 308|309 <id>` from H2 gives readies, effect and damage lines at H2.
- The mob despawns about two to three minutes after the fight stalls, and `!mobhere` right after `!despawnmob` on the same id did not respawn it. Use the second mob 17187261 (index 445) for a fresh one.
- The reference chat log holds the last 50 lines only. Put a marker line (`/say MARK-x`) before each pass and dump the log within 40 s.
- Row 27 (missed attacks by allies) needs an ally miss line (mode 164) while ON; 17 ally attacks gave none. Use a higher-defence target or more attacks.
