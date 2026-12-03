# Open census gap routes (survey-f8a8-w36, 2026-12-02)

Non-client work. No client, build, account lease or server lease was used.
Gaps are named by scenario text. Indexes in `docs/feature-census-gaps.json` shifted by one after the
request was written (for example Gold World Pass one-time use is now 699). Indexes below are the current ones.

## Identity and common rules

- Game: `build/game-installs/30261102_0`. Reference pin `4cb22de`. Profile: launcher baseline. Verify effective settings first.
- Server facts were read from the running `xi-trial-map-1` (`/server/scripts`, read-only) and by SELECT on
  `xi-trial-database-1` (`docker --context xi-trial exec -i xi-trial-database-1 sh -c 'mariadb -uroot -p$MARIADB_ROOT_PASSWORD -N $MARIADB_DATABASE -e "..."'`).
  LSB gives routes only. It is not a behaviour authority.
- Procedure for every route: lease accounts (`scripts/lease.py`, stop on "held by"), log the characters out,
  `sh scripts/trial-staging/dump.sh BEFORE.sql '<charids>' '<accids>'`, stage, run, then
  `python3 scripts/trial-staging/gen_restore.py BEFORE.sql '<charids>' '<accids>' > restore.sql` and
  `sh scripts/trial-staging/sql.sh < restore.sql`. The before-dump covers every table with a `charid` column.
  "Restore tables" below name the tables the route changes.
- GM commands: one per 2 s or more. Clear the target before commands that act on the target.
- Trial characters (SELECT, 2026-12-02): pairs `Surveytwor/Surveytwon` (11, 12) up to `Surveysevr/Surveysevn` (22, 23).
  All have `chars.gmlevel` 5. `r` is the reference side, `n` the Kuluu side.
- Lock bundles from `python3 scripts/next_batch.py --mode survey --batches 12`: 4y3c (content fixtures), 9mxi, ak76
  (packet injection), 43ya, jo28, 2xn8 (lobby, Gold World Pass), vw15 (server clock, shared rows), yzry.

## Summary

| Gap (scenario) | Idx | Owner Bead | Server | Result |
| --- | --- | --- | --- | --- |
| Party battle music, party-claimed monster | 621 | zm81 | xi-trial | route; field zones have no mobs, use zone 93 |
| Ferry and airship spline kind 0x3E | 657 | f6s0.30.1 | xi-trial | route (Selbina ferry) |
| Abyssea Visitant icon and time | 667 | f6s0.27.71 | xi-trial | route (timer readout) |
| Abyssea Atma infusion | 668 | f6s0.27.48 | xi-trial | route |
| Nyzul Isle floors | 669 | f6s0.27.72 | xi-trial | route (recipe w22 plus script facts) |
| Salvage beyond entry | 670 | f6s0.27.73 | xi-trial | route (recipe w22) |
| Limbus | 671 | f6s0.27.74 | lock | needs kuluu-next-4y3c |
| Trust dismissal when a player joins | 672 | f6s0.51 | none | flagged unproducible on LSB |
| Trust dismissal, battlefield and Mog House | 673 | f6s0.51 | xi-trial | route |
| Alliance nameplate colour | 675 | f6s0.36.1 | xi-trial | route (recipe w22) |
| Orchestrion paging | 682 | zm81.14 | xi-trial | route |
| Party Icon Display, alliance peer | 683 | vxne.20 | xi-trial | route (recipe w22), injected alternate under ak76 |
| Gold World Pass one-time use | 699 | f6s0.32.5 | xi-trial | route (recipe w22 plus account step) |
| Gold World Pass Kuluu no-pass | 700 | f6s0.32.5 | xi-trial | already paired in zz24, see below |
| Speaker window splmsg2 | 702 | 0v2r | xi-trial | route |
| Speaker window idle shrink | 703 | 0v2r | xi-trial | route |
| Target header icon precedence | 713 | bobe | xi-trial | route |
| Event door 0x4F values | 721 | dwfc.8.5 | xi-trial | route (candidates located) |
| Zone 80 `!cs 155` camera | 726 | dwfc.5.1 | none | already scored (survey-scene3); no route needed |

## 621 Party battle music inside and beyond 45 yalms (kuluu-next-zm81)

- Static contract: `docs/event-music-research-20261202.md` F3. Slot 3 is party battle music. The party-claim flag
  `0x10481c9c` is set at `0x1008deb8` for a party-claimed mob within 45.0 yalms of the local player. Slot 2 is solo battle.
- Problem found: the zm81 plan names West Ronfaure. The xi-trial and xi-survey databases hold no mob spawn in any field zone.
  SELECT: `mob_spawn_points` has 6642 rows over 21 zones, none in zone 100. Only instance, Assault and a few normal zones have mobs.
- Fixture: 2 accounts (one party), 1 client per side, any race, job WAR or MNK, level 99 (`!changejob`). Both GM.
- Zone: 93 Ruhotz Silvermines. Mobs `Sapphirine_Quadav` ids 17158192 to 17158197 near (-41,0,41), (-37,1,39), (-38,1,43), (-26,1,53).
  SELECT: `select mobid,mobname,round(pos_x),round(pos_y),round(pos_z) from mob_spawn_points where mobid between 17158192 and 17158197`.
- Server: xi-trial, leased characters only. No lock.
- GM commands (A is the engager, B the observer; 2 s apart):
  1. Both: `!zone 93`. Form a party in the clients (A invites B, B joins).
  2. A: `!immortal`. `!pos -41 0 41`. Find a spawned quadav with `!getid Sapphirine_Quadav` and target it.
  3. B: `!pos` to 30 yalms from the mob (for example x -41, z 71 if walkable, else any ring at 30 by `!where` on both), then 60 yalms.
  4. A: engage the mob and keep the claim. B stays unengaged, in the party, at each distance for 20 s. Repeat at 44, 46 yalms.
  5. Control: A solo (B not in party, same 30 yalms). Expect slot 2.
- Observe: B's music track. Reference: launch `scripts/run-reference.py --reference-profile baseline --silent-audio` with
  `FFXI_SOUND_LOG=1` on the instrumented root `/Volumes/Kuluu/src/xi-ref-audio` (patches `silent-sound-diagnostics` and `silent-sound-volume-log`).
  It logs each `.bgw` open. Kuluu: `--sound`, private `audio.json` master 0.0, `RUST_LOG=info,audio=info`. Music transitions still log.
  Normalise with `scripts/audio-event-log.py`. Record B to mob distance (both clients' position) at each switch.
  Method precedent: `docs/zm81.6-paired-audio-observations-20261201.json`, `docs/cutscene-music-paired-observations-20261201.json`.
- Expected (static): slot 3 inside 45 yalms, zone slot 0 or 1 beyond, slot 2 for the solo control. Fade 1 s out, about 4 frames silence.
- Alternate that needs the lock bundle ak76: inject a 0x00E mob with a claim id of a party member at chosen distances. Use it only if no mob is reachable.
- Restore tables: `chars` (position), `char_stats` and `char_jobs` (job), `accounts_parties` (delete both charids), `char_effects`.

## 657 Ferry and airship spline, kind 0x3E (kuluu-next-f6s0.30.1)

- Static: scheduler stage 0x27, handler `0x1005C954`, only in transport DATs 31004 to 31025. Section (f) of
  `docs/party-scheduler-timing-trigger-map-static-research-20261202.md`. Route DAT is 31004 plus the ship model selector read from 0x00E.
- Fixture: 1 account per side, 1 client per side (two clients ride together or on separate runs), gil 200.
- Server: xi-trial, no lock. The route uses the real server clock. Optional lock bundle vw15 only to shorten the wait with `!time`.
- Schedule (`/server/scripts/globals/transport.lua`, route SELBINA_MHAURA): arrives Vana 06:40, departs 08:00, 16:00, 24:00.
  Docked window is 80 Vana minutes, 3.2 real minutes. One 8 Vana hour cycle is 19.2 real minutes.
- Ticket: key item 101 `FERRY_TICKET`. Selbina Lucia (event 221, `!pos 30.552 -2.558 -30.023`) sells it for 100 gil. A GM can use `!addkeyitem 101` instead.
  Boarding is a transport event: `onTransportEvent` in `zones/Selbina/Zone.lua` starts event 200 while a ticket is held, then `setPos` to zone 221
  (ship bound for Mhaura). Position after the return trip is (32.5,-2.5,-45.5).
- GM commands: `!addkeyitem 101`, `!zone 248`, `!pos 32.5 -2.5 -45.5`. Wait at the dock until the departure window, step into the dock area.
- Observe in each client, sampled at 1 Hz or better from the board event to the Mhaura arrival (zone 249):
  ship entity position and heading (0x00E), model selector, the 0x27 spline list from DAT `31004 + selector`, deck backdrop motion,
  dock arrival time, camera after zone-in, route map and compass (the Bead's other rows).
- Alternate (airship): `docs/port-jeuno-airship-crossing-observations-20261122.json` fixtures. A direct `!zone 223` is not a crossing.
- Record the selector (xidb `npc_list` has no ship rows). Stage 0x26 is a proposed exclusion (no DAT carries it).
- Restore tables: `char_unlocks` (key item 101), `char_inventory` (gil), `chars` (position, zone).

## 667 Abyssea Visitant timer readout and 668 Atma infusion

Evidence: `docs/abyssea-visitant-atma-paired-observations-20261202.json` (w5 run 2: icon paired, first Atma menu paired).
Open: Visitant status-window timer readout, and completing an infusion with its lines.

- Fixture: 1 pair (reference and Kuluu account), 1 client per side, any race, job 75 or more.
- Server: xi-trial, leased characters only.
- GM commands: `!addallatma`, `!addkeyitem 1271`, `!addkeyitem 1272`, `!addkeyitem 1439`, `!addkeyitem 1440`, `!addkeyitem 1441`,
  cruor 5000 (`!addcurrency`, usage line shows the argument order), `!zone 132` (Abyssea La Theine), `!pos` next to the Conflux Surveyor.
- 667 steps: target Conflux Surveyor (reference `/target`, Kuluu Tab to entity index 614). Enter, Request Visitant status, 30 min, Confirm.
  Then open Main Menu > Status and the status effect list. Record the Visitant row and the remaining time text in both clients at 0, 60 and 300 s.
  Visitant is effect 285 in `char_effects` (SELECT-only check: `select effectid,duration,tick from char_effects where charid=<id>`).
- 668 steps: after the Visitant step, target the Atma Infusionist (entity index 616). Pick one Atma and choose Infuse, then Confirm.
  Record the ATMA_INFUSED line and its price, the status-effect row for effect 287, the second and third infusion, Purge one and Purge all.
  Script: `xi.atma.onEventFinish` option bits (1 infuse, 2 purge, 3 reinfuse, 5 history). Reinfuse needs a previous infusion.
- Do not use `/shutdown` on Kuluu through the chat. Stop the Kuluu client by PID (w5 note).
- Restore tables: `char_effects` (delete 285 and 287), `char_unlocks` (key items), `char_points` (cruor), `char_vars` (`ABYSSEA_HISTORY_ATMA*`), `chars`.

## 669 Nyzul Isle floors and 670 Salvage beyond entry (kuluu-next-f6s0.27.72, .73)

Recipe: `nyzul-salvage-instance` in `docs/trial-staging-recipes-20261202-w22.json`. Added script facts (read 2026-12-02 from
`/server/scripts/zones/Nyzul_Isle/instances/nyzul_isle_investigation.lua`):

- Floor 1 is a free floor. A 9 s timer on the entrance Rune of Transfer calls `instance:setProgress(15)` (line 29).
  `onInstanceProgressUpdate` at progress 15 runs `xi.nyzul.activateRuneOfTransfer`. Click the Rune to reach floor 2.
- For floor 2 and later, `!exec player:getInstance():setProgress(15)` makes the same call. The `getInstance` and `setProgress` calls exist in the script. The `!exec` form itself is unverified.
- Each floor sets an objective stage with `OBJECTIVE_TEXT_OFFSET + stage` and `WELCOME_TO_FLOOR`. Record both lines per floor.
- 1 client per side on one account each. The instance is per player, so the two sides can run at the same time.
- Restore tables: `chars`, `char_jobs`, `char_stats` (job change), `char_vars`.

## 671 Limbus (kuluu-next-f6s0.27.74)

LSB has no Limbus battlefield or NPC on this image (w22 survey 2026-12-01). It needs the synthetic provider overlay of bundle
kuluu-next-4y3c. `triage.needs` is set to `kuluu-next-4y3c`. Renewed multi-player Limbus needs 2 clients per side.

## 672 Trust dismissal when another player joins (kuluu-next-f6s0.51): unproducible on LSB

- Evidence: `docs/trust-abyssea-paired-observations-zz81-20261202.json`. With a trust out, an invite from or to that player is refused
  by the server in both directions ("You are not authorized to perform that action" and "You cannot invite that person at this time"). A join never completes.
  The trust is dismissed by the server, so the client has no dismissal to show.
- Retail is outside the project's evidence. A route would need a server that lets a trust holder join. The injection bundle ak76 can only send
  a despawn to the client. That tests client handling of a packet, not the retail trigger.
- Not changed: gap state. Flagged for the caller.

## 673 Trust dismissal on battlefield and Mog House entry (kuluu-next-f6s0.51)

Recipe: `trust-dismiss-gm` in `docs/trial-staging-recipes-20261202-w22.json`. Findings from zz81 change the plan:
Bastok Markets refuses trusts ("You cannot call forth alter egos here"), so a city Mog House door cannot hold a trust.

- Mog House: try a zone that allows trusts and has a Mog House door. Candidates are not verified. Check `zone_settings` flags and the Bastok Markets refusal text first.
- Battlefield: pick a battle in `/server/scripts/zones/*/bcnms` or `/server/scripts/battlefields` that needs only a key item or mission, in an outdoor trust zone.
  Stage with `!addkeyitem`, `!addmission` or `!completemission`. Summon with `!addalltrusts <name>` then Magic > Trust.
- 1 client per side. xi-trial, leased characters only. If no battle qualifies, record blocked with the cause (zone and trust refusals).
- Restore tables: `char_spells` (trusts), `char_unlocks`, `char_vars`, `accounts_parties`, `chars`.

## 675 Alliance nameplate colour and 683 Party Icon Display for an alliance peer

Recipe: `alliance-three-client` in `docs/trial-staging-recipes-20261202-w22.json`. It is complete. Roles:

- Four characters. Reference leader R (for example Surveyfivr) with partner P1 in party A. Kuluu leader K (Surveyfivn) with partner P2 in party B.
  Partners are headless Kuluu clients on other pairs (for example Surveysixn and Surveysevn), so the Kuluu side forms the alliance only as an invitee.
- Server: xi-trial. GM positions only. All four in one town zone within 9 yalms. The `chars` UPDATE puts them at one spot.
- Steps: R invites K to the alliance (K must lead a party first). K types `/join`. Then R looks at P2 and K looks at P1 (other-party alliance members).
- 675 observe: nameplate colour of the other-party member in each client, against a non-party PC (blue) and an own-party member (cyan). Party half is matched (survey-8409-k).
- 683 observe: toggle Config > Misc. 3 Party Icon Display (option 194) ON and OFF. Put a 0x076 party buff on the peer (WHM partner casts Protect or `!addeffect <id>`). Record the alliance panel row of the peer.
- Alternate for 683 without an alliance: bundle ak76 member `kuluu-next-vxne.20.1` injects s2c party list packets. Use it if the live alliance fails.
- Restore tables: `accounts_parties` (delete all four charids), `chars`, `char_effects`, `char_stats`.

## 682 Orchestrion song list paging (kuluu-next-zm81.14)

Static source: `docs/orchestrion-research-20261202.md` O2 and the trial recipe. The list is event text 6776: a header row "Don't change at all", 16 track rows,
"Previous page", "Next page", 4 pages. Page 4 rows 8 to 16 are placeholders "#56" to "#64". Option value `page*256 + row*16 + instrument`.

- Fixture: 1 pair, owner only (visitor not needed for paging). Reference owner and Kuluu owner both on xi-trial.
- GM commands: `!additem 426` (Orchestrion). Sheet music key items so all pages unlock: `!addkeyitem` 2152 to 2154, 2341, 2342, 2564, 2790 to 2792, 3136, 3191,
  3226 to 3228, 3268, 3329 to 3332, 3344, 3350, 3360 (`key_item.codegen.lua`). Place the Orchestrion in Mog House 1F through Layout.
  For a Kuluu owner copy the placed rows by SQL (Layout placement is `kuluu-next-f6s0.24.3`, open). Visible GM level must be 0 (`!togglegm`) so locks apply; with GM on the list may unlock differently, so record both.
- Steps: open Mog, Orchestrion, instrument, list. In each client page forward with "Next page" to page 4, then "Previous page" back, and wrap the cursor at the first and last rows.
  Record rows per page, row order, page-4 placeholders, cursor wrap, and the "Select this song" prompt.
- Server: xi-trial. No lock.
- Restore tables: `char_inventory` (Orchestrion rows, flags), `char_unlocks` (key items), `char_flags`/`chars` (visible GM level).

## 699 Gold World Pass one-time use and 700 no-pass branch (kuluu-next-f6s0.32.5)

Recipe: `gwp-onetime-nopass` in `docs/trial-staging-recipes-20261202-w22.json`.

- 700 (Kuluu no-pass) is already paired in `docs/gold-world-pass-remainder-paired-observations-20261202.json`, scenario `no-pass-branch-ambleon`:
  both clients print the same text ("Please choose this option after forming a two-person party..."). The gap looks closable by scoring. Flagged for the caller.
- 699 needs a character-less account. Lobby error 339 rejects a non-first character on an account that already has one. `provision_trial_pair.py` always clones a character.
  Create a disposable account with the `accounts` INSERT in `scripts/provision_trial_pair.py` (`clone_sql`, bcrypt through `htpasswd -niBC 10`) and no `chars` row.
  Use a new login name. Do not touch existing accounts.
- Stage the pass for the dealer `@i`: `INSERT INTO char_world_passes (code,inviter,expiry,invitee,joined,invitee_claims,inviter_claims) VALUES (@base+4,@i,UNIX_TIMESTAMP()+604800,NULL,0,0,0)`
  (columns checked against the live table 2026-12-02). Take the 10-digit code from Ambleon's outstanding-pass line (Port San d'Oria zone 232, event 710) or from `@base+4`.
- Steps: on the creation account, open character creation in each client (Kuluu uses `char_create.rs`). Type the code. First creation succeeds and the row gets `invitee` set.
  Create a second character on a second disposable account with the same code. Record the refusal. Also test an expired row
  (`UPDATE char_world_passes SET expiry=UNIX_TIMESTAMP()-60`) and an unknown code. Static lobby errors are 316, 317 and 339 (unverified).
- Server: xi-trial for one disposable account per side. If creation hits the shared lobby limits, use lock bundle 2xn8.
- Restore tables: `char_world_passes` (range `@base..@base+9`), `accounts`, and every `charid` table of the created characters (DELETE), then the dealer dump restore.

## 702 Speaker window on a second log window and 703 idle shrink (kuluu-next-0v2r)

Recipe: `speaker-window-chat` in `docs/trial-staging-recipes-20261202-w22.json`. Static source and scenarios 1 to 9:
`docs/speaker-message-window-research-20261202.md`. Trigger is Config > Chat Filters Hold for the channel, not a hidden log.

- Clients: reference subject, Kuluu subject, one speaker (headless Kuluu on another pair). Southern San d'Oria (zone 230), within 10 yalms.
- Server: xi-trial. GM: `!zone 230`, `!pos` to one spot, `!givels Surveyls <name>` for linkshell lines.
- Config: baseline, `instantchat` addon off. Chat Filters: set Say (or Linkshell) to Hold. Log Window 2 enabled, Resize Time at maximum for 702, then at minimum for 703.
- 702: the speaker sends one `/say`, then at least 10 lines on a non-held channel. Record whether a `splmsg2` panel appears on log 2, its position, width and lifetime.
  Open the full log and record whether `splmsg2` stays (static suspects a reference defect, K6).
- 703: log reactive on, one held line showing, leave the subject idle. Record per-frame timestamps of the panel close (20 frames open and close, height shrink 2 units per frame)
  and when the log shrinks. Static: the log does not idle-shrink while the panel is active. Lifetime is Resize Time, floored at 3 s.
- Kuluu side: no speaker panel and no second window exist (K1, K6). The Kuluu run records "missing". Kuluu feature Bead: `kuluu-next-0v2r.2`. The route is runnable now, so no `needs`.
- Restore: Config settings restore (record before). `char_inventory` (pearl), `accounts_sessions` linkshell fields.

## 713 Target window header icon precedence (kuluu-next-bobe)

Paired Ballista part is scored (ak76-lock2 B1). Residual: away, anon, mentor, GM, NPC, self, against the new-adventurer `?`.

- Fixture: three clients: subject S (headless Kuluu, one pair), reference viewer R, Kuluu viewer K. Self target: each viewer sets its own flags.
- Server: xi-trial, leased characters. Every flag is a per-character setting, so no lock is needed. (The request names a lock server; none of these changes shared state.)
- Staging per state (2 s apart): `!exec player:setNewPlayer(true|false)` (script spec `CBaseEntity:setNewPlayer`; unverified as a `!exec` call),
  `!setmentor 1` (0 clears), `!togglegm` (visible GM level toggles), `/away` and `/anon` typed in the subject's client.
  Matrix: new only; new+away; new+anon; new+mentor; new+GM; away+anon; mentor+GM; all set; none set.
- Targets: S from R and K (`/target <name>`), a town NPC, and self (`/target <me>`).
- Observe: the header icon at the top right of the Target window, name colour, and precedence order in each client.
  SELECT-only: `select charid,gmlevel,mentor from chars where charid in (...)` and `select * from char_flags where charid in (...)`.
- Restore tables: `chars` (mentor, gmlevel), `char_flags` (gmModeEnabled, gmHiddenEnabled), and the new-player state via the dump restore.
  Reset `/away` and `/anon` by relog.

## 721 Event door 0x4F values (kuluu-next-dwfc.8.5, dwfc.8.5.1)

Already has `needs` `kuluu-next-dwfc.8.5.1` and the survey-scene3 state (zone 236 event 71 gave nothing observable). Locators for the untried candidates
(static, `scripts/event_dat_blocks.py` on `ROM/21/*.DAT`, event DAT n = zone + 2497):

| Zone | Event | Event DAT | Block | Actor id | Index |
| --- | --- | --- | --- | --- | --- |
| 246 Port Jeuno | 10010 to 10013 | ROM/21/55.DAT | 1 | 17784936 (0x010F6068) | 104 |
| 232 Port San d'Oria | 700 | ROM/21/41.DAT | 87 | 17727598 (0x010E806E) | 110 |
| 240 Port Windurst | 10002 | ROM/21/49.DAT | 1 | 17760420 (0x010F00A4) | 164 |

None of the three actors is in `npc_list` on xi-trial. Treat the ids as locators from the DAT, not as server NPCs.

- Route: `!zone <zone>`, find the actor by id in the 0x00E list of both clients (or by name near the matching door), trigger the NPC, then send the event number if needed
  with the trigger-first rule (`!exec player:startEvent(N)` runs in the last NPC triggered).
- Observe: the door pose during and after the event, the 0x00E door status values, and whether the entity gate bit (+0x120) hides the door.
  Skip any event whose writing actor is not spawned in both clients (the event 71 result).
- Server: xi-trial. Restore: position and key items only.

## 726 Zone 80 `!cs 155` camera: no route needed

The gap is already "scored 2026-12-02 (survey-scene3)": camera chunk w300 has attach word 0x0 (mode 0), so forcing world space changes nothing.
The black frame has another cause (kuluu-next-dwfc.5.1). The existing route is in `docs/solo-event-scene-routes-20261202.md` (camera attach modes).
