# Open small-group gaps that need a private server or a synthetic provider

Author: survey-b64a-w16, 2026-12-27. File-only preparation. No client, server, lease or build was used.
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline`, 1280x720.
Server data: `vendor/server` HEAD `73e01519`. Every "Expect" line is a prediction from the named source.
"Unchecked" marks a fact that only a live step can confirm.

## Common steps

- Each hold is one `BEADS_ACTOR=<actor> python3 scripts/synthetic_provider.py local any lock acquire --why <cause>`.
- Lease a pair, claim the owner Bead, and use private account copies (`local N creds SOURCE OUT`). Launchers take the slot ports.
- Script start: `scripts/pair_drive.py preflight`. Overlay and injected behaviour is not LSB-produced; say so on each row.
- Targeting: `scripts/reference_target.py` and Kuluu `/target <name>`. Record a `golden` from the reference side only.
- Restore: `local N lock release` drops the private database. Stop any proxy first.

| Hold | `--why` | Gaps |
| --- | --- | --- |
| 1 | overlay | Fellow ×3, Adoulin ×2, Einherjar ×2, Harvest Festival, Vana'Bout hold |
| 2 | db | network proxy ×4 and Blue Magic no-reply (rewrites `zone_settings`; run last or alone) |
| 3 | db | fishing ×2 |
| S | inject, shim image | Alter Ego Points before 0x08E |
| P | none | lobby ×4 (`lobby_provider.py`, no LSB hold) |

## Hold 1. Overlays (`--why overlay`)

Acquire once with `--settings harvest-festival-2005-settings`. Event overlays mount from the registry fixtures (unchecked: how many mount together).

### 1a. Adventuring Fellow, three gaps (`kuluu-next-f6s0.27.15.3`)

Updated by survey-b64a-w19 from a static walk of the pinned event DATs. Unvalidated in a client.
Dialog ids are zone 231 ids for personality 3 (`p7` 3089). `!exec` lines are `!exec player:setLocalVar('<name>', <n>)` from both characters.

Fixture `rendezvous-point-talk-779-781`, actor 17723650, `!pos 108.392 -0.199 -11.292 231`.
Set `rpScen` 1 and `rpZone` 1 first. Every Talk is: Talk, "Yes.", page two lines, top query 13948.
The base menu run is proven (`docs/npc-event-overlays-paired-observations-survey-b64a-w5-20261226.json`).

| Step | Inputs from the top menu | Expect | c2s `0x05B` options |
| --- | --- | --- | --- |
| F1 | row 3 battle, row 2 "Combat signals." | query 13643, 4 rows, default 0 | 7, 9 |
| F2 | row 0 (low health), then row 0 "Yes" | 13685, query 13644, 13734 | 7, 9, 257 |
| F3 | repeat with rows 1 and 2; answer row 1 "Not really." | 13697, 13709 | 1025 (row 1 No), 1281 and 1537 (row 2) |
| F4 | signals row 3 "Other combat concerns." | 13721, query 13731, 13734 | 1793 (Yes), 2049 (No) |
| F5 | battle row 4 "Weapons skills." | 14234, query 14244, 2 rows, default 0, 13734 | 7, 16 (No), 272 (Sure) |
| F6 | row 0 of the battle menu "I've changed my mind." | top query returns | 7 |
| Q1 | row 2 quests, nothing set | 13649, top menu; no quests submenu | 6 |
| Q2 | `rpQuest` 1, row 2; repeat with 2, 5, 14 | 14065; 14077 and 14089 (item names); 14125; 14222 | 6 |
| Q3 | `rpQuest` 0, `rpEmpty` 1, row 2 | 14004 and 14016, top menu | 6, 15 |
| C1 | `rpEmpty` 0, row 1 "Let's chat.", 6 times | one topic of 13842 (231 only), 13878+13890, 13902+13914, 13926+13938 | none |
| K1 | row 5 "I need {item}." | 13806 "You lost it?", top menu without row 5 (hide 0x20) | 4 |

- F steps need no selector: the script reads no reply parameter there. Each submenu returns to the top query after its last option.
- Do not set `synU2` for these steps; it hides battle rows (w5 observation).
- C1: the topic is the client's random draw, so compare the set of lines, not one run. With `rpZone` 0, one draw of four prints nothing.
- K1: the already-given line 13818 needs Talk `p4` bit 0, which is scenario `rpScen` 7. Expect no option there.
- Correction to the research doc: no zone 231 fellow event references query 13949. The quests row has no submenu.

Fixture `promyvion-fellow-talk-53-58`, local server only.

| Step | Inputs | Expect |
| --- | --- | --- |
| P1 | `!pos 167.428 0 -59.931 18`; Talk on the Rendezvous Point | event 53 is a bare END: no line, no menu |
| P2 | `rpReveal` 1; Talk again; target index 367 (`reference_target.py --index 367`); `rpProm` 53; Talk | unchecked: the actor draws and targets. 7255 arrival line; c2s 167772160 |
| P3 | `rpProm` 54; Talk; query 7324 row 1 "Not just yet." | 7278, 7314, then END option 0 |
| P4 | Talk; row 0, then query 7361 row 0, then row 1 on a second run | 7327, 7351, 7364; END options 1 and 2; c2s 0 after 7324 |
| P5 | `rpProm` 55 to 58, and `rpWord` 12305, one Talk each | same structure; other wording |

- Holla: `!pos 84.995 0.039 96.853 16`, index 335. Mea: `!pos -99.496 0 186.042 20`, index 380.
- Which actor and event the retail server starts is inferred. If the unnamed actor cannot be targeted, record that and stop at P1.
- Compare: `menu`, `cursor.row`, rows, default row, `chat`, c2s `0x05B`. Golden `fellow-battle-submenu`, `fellow-quests`, `fellow-promyvion`.

Live notes, survey-b64a-w24, 2026-12-27:

- Kuluu `/targetnpc` picked the A.M.A.N. Liaison or Linkshell Concierge. Tab to target id 17723650.
- The reference needs `reference_target.py --name "Rendezvous Point"` before each Talk.
- Paired: F1-F6, Q1, K1, one C1 topic. Not run: Q2, Q3, P1-P5.

### 1b. Adoulin, two gaps (`kuluu-next-f6s0.27.59.2`), zone 256

Updated by survey-b64a-w26 from a static walk of the pinned events, checked with a small script interpreter. No client has run these parameters.
Every "Expect" cell is a prediction. `!exec` lines are `!exec player:setLocalVar('<name>', <n>)` from both characters. Zoning clears them.
Actors: Task Delegator 17825848 at (-86.6, 3.324, 18.0); Forri-Porri 17826147 at (59.3, -0.75, -68.5); Ornery Dhole 17826146 at (72.5, -0.75, -82.5).
Compare: `menu`, `cursor.row`, header number, rows, default row, `chat`, c2s `0x05B`. Golden `adoulin-task-delegator`, `adoulin-forri`, `adoulin-dhole`.

#### Task Delegator, event 2007

The event reads registration from start parameter p0 only. The `PIONEERS_BADGE` key item does not change it.
`synTdP0` 121 is: registered, seen before, 7 imprimaturs, coalition rank 0. 3705 is the same with rank 7.

| Step | Stage | Inputs | Expect | c2s `0x05B` |
| --- | --- | --- | --- | --- |
| T1 | all 0 | Talk | 7323, 7331 refusal, 7333, 7362 | 0x40000000 |
| T2 | `synTdP0` 121 | Talk | 7323, 7324, menu 7354 "(7 imprimaturs)": Undertake, Check distribution time, Explanation, End (Report and Cancel hidden) | none yet |
| T3 | same event | row Undertake | 7378: Procure materials., Clear the way., None of the above. No star on either row | none yet |
| T4 | same event | Procure | 7363, list 7379: Procure: Ceizak Battlegrounds., Cancel. | none yet |
| T5 | same event | Cancel; None of the above; End | 7378, then menu 7354, then 7362 | 0x40000000 |
| T6 | `synTdP0` 3705 | Talk; Undertake; Procure; then repeat with Clear | rows Ceizak, Hennetiel, Morimar, Yorcia, Marjami, Kamihr, Cirdas Caverns, Outer Ra'Kaznar, Cancel | none yet |
| T7 | same event | Ceizak; One; "Of course!" | 7381, 7383, 7365, query 7366 "(Total: 7)": One, Two, Three, Hang on; 7367 default "No way."; 7368 (used 1, 6 left), 7369 | 595968 (0x91400) |
| T8 | `synTdP0` 121, `synTdP1` 1 | Talk; row Cancel an in-progress assignment | menu now has Cancel; 7356; type menu shows Procure materials. and None of the above. only | Escape: 0x40000000 |
| T9 | `synTdP0` 121, `synTdP1` 0, `synTdTime` 3600 | Talk; Check distribution time | update option 3; 7360 "3600 seconds"; menu again | 3 (update) |
| T10 | `synTdP0` 113 (not seen) | Talk; End | 7334-7352, 7353 "a total of 3 imprimaturs", then the menu with 7 | 0x40000000 |

- The event sets the star parameters to 0 before 7378 and 7379, so no start value draws a star on these rows.
- T9 with `synTdTime` 0 gets no reply and the event waits. Release with `!release`.

#### Exchanges, events 7548 (Forri-Porri) and 7547 (Ornery Dhole)

Events 7600 and 7599 are the no-key-item refusal (12365, 12366). The exchanges are 7548 and 7547.
The header number is start parameter p3. No packet and no `!addcurrency` value fills it.
The header name is a constant of the event: Corpuscles for Forri-Porri, Obs. Frag. for Ornery Dhole.
Neither event sends an update. The purchase is the end option; the server must debit and give the item.

Forri-Porri: `synForriEvent` 7548, `synForriP3` 4567, `synForriP2` 4.

| Step | Stage | Inputs | Expect | c2s `0x05B` |
| --- | --- | --- | --- | --- |
| X1 | - | Talk | 12090, menu 12043 "(Corpuscles: 4567)": Nothing, Proceed with the exchange, Ask about mweya plasm | none yet |
| X2 | same event | Ask about mweya plasm; Nothing | 12091, 12092, menu again, end | 0x40000000 |
| X3 | - | Talk; Proceed; Materials | 12266, then page 12035: None, three materials (items 3974, 3975, 3976; prices 500, 2500, 100000), Next page | none yet |
| X4 | same event | first item; "1."; Yes | 12269 rows 1 to 12, 12041, 12042 default No | 16777226 (0x100000A) |
| X5 | `synForriP3` 100 | as X4, then Escape | 12106 "You do not have enough mweya plasm corpuscles!", item page again | 0x40000000 |
| X6 | `synForriP3` 4567, `synForriP2` 0 | Talk; Proceed; Materials; Escape | prices 1500, 7500, 300000 | 0x40000000 |
| X7 | `synForriP1` 134217472, `synForriP2` 4, `synForriP3` 45670 | Talk; Proceed; Equipment; first area; first item; Yes | area list 12264 (six areas), 16 items and Next page, first item 27776 at 17500, then 12265 (arcane glyptic) | 16777227 (0x100000B) |
| X8 | `synForriP1` 0 | Talk; Proceed; Equipment; first area | None and Next page only (the w24 empty page) | - |

Ornery Dhole: `synDholeEvent` 7547, `synDholeP3` 3456, `synDholeP2` 255.

| Step | Stage | Inputs | Expect | c2s `0x05B` |
| --- | --- | --- | --- | --- |
| D1 | - | Talk | 12072, menu 12043 "(Obs. Frag.: 3456)": Nothing, Proceed with the exchange, Ask about obsidian fragments | none yet |
| D2 | same event | Ask about; Nothing | 12073, 12074, menu again, end | 0x40000000 |
| D3 | - | Talk; Proceed | page 12035, no category menu: None, three stones (3954, 3955, 3956; prices 50, 100, 500), no Next page | none yet |
| D4 | same event | first stone; No; None; Nothing | 12041, 12042, item page, menu, end | 0x40000000 |
| D5 | - | Talk; Proceed; second stone; Yes | 12041, 12042 | 261 (0x105) |
| D6 | `synDholeP2` 65280 | Talk; Proceed; Escape | prices 150, 300, 1500 | 0x40000000 |
| D7 | `synDholeP2` 255, `synDholeP3` 10 | Talk; Proceed; first stone; Yes | no short-balance line: the event does not compare the balance | 5 |

- `synDholeP2` 0 shows only None.
- `synDholeP4` 1 starts the menu with augmentation rows (12277). It was not walked.

Live notes, survey-b64a-w31, 2026-12-27 (1b paired in full, 1f and 1a not run):

- Stand at (-84.6, 3.324, 16) for the Task Delegator, (59.3, -0.75, -71) for Forri-Porri, (72.5, -0.75, -85.6) for Ornery Dhole (`pair_drive.py face`).
- At (-84, 18), beside the east wall, Kuluu looks out through the wall (`kuluu-next-dwfc.27`).
- Kuluu targets the NPC with `/targetnpc` from those spots; Tab can cycle past it.
- After each dialog line wait about 8 s on a loaded host, or one client lags one press behind the other.

Live note, survey-b64a-w24: `!addkeyitem PIONEERS_BADGE` came before the Forri-Porri exchange. The overlay alternated events per Talk.

### 1c. Einherjar, two gaps
- Chamber list (`kuluu-next-f6s0.27.69.2`): run the commands of `einherjar-runtime-enable` (zone 78, gate 17097343 at (486, -227.6, -20)),
  or the `einherjar-entry-hazhalm` overlay. Grant the Wing II, Wing III and Odin feather mask key items (ids unchecked: read the research doc).
  Trade Smoldering Lamp 5413; page chambers; pick 10 and 11; record accept or refusal. Compare c2s `0x05B` option. Golden `einherjar-chambers`.
- Fade-in (`kuluu-next-f6s0.27.69.8`): quiet host (`host_capacity.py`), 5 Kuluu runs of event 4 with `--timing`; compare with the stored reference runs (1.08 to 1.17 s).
  No reference launch is needed.

### 1d. Harvest Festival (`kuluu-next-f6s0.27.35`), Southern San d'Oria (230)
- Start: `!additem 4510 4`, `!additem 17565` (Trick Staff), `!additem 13916` (Pumpkin Head); `!pos 70 2 -1 230`.
  NPCs: Machielle 17719303, Corua 17719304, Phamelise 17719305, Apairemant 17719306 (72.675, 2.000, -0.167), Pourette 17719493.
- Inputs: (1) frame each NPC, capture. (2) trade treats until a ghost or skeleton costume prints the hint (7401).
  (3) equip the Trick Staff, trade until the upgrade branch gives 17566. (4) fill the bag to 80 and trade: refusal line.
- Compare: model captures, `chat`, inventory, costume id. Golden `harvest-refusal`, `harvest-hint`.
- Expect (`globals/harvest_festivals.lua`, earlier record `docs/survey-485f-w25-...`): 33 percent reward roll; NPC models 46 to 50.
  Kuluu `/item` trade failed on 2026-12-01; use the trade window or agent `npc_trade`.

### 1e. Vana'Bout hold-to-confirm (`kuluu-next-f6s0.21.8`)
- Fixture `roe-activelog-0x111-vanabout-removed-slot43` (packet injection) and `vanabout-plaudits-0x110`; open the slot 43 objective, choose Remove.
- Inputs: hold Enter on Yes until it completes; repeat and release at half.
- Compare: gauge fraction against time (`scripts/burst_capture.py`), c2s `0x10D` time, sound requests (silent logs).
  Sound needs the reference sound build (see the shared-server sheet, "Needs more than the two clients").
- Expect: reference fills about 38 percent per second; ids 0002 and 0003 (static).

### 1f. Ionis ordinary guard (`kuluu-next-f6s0.35.11`), zone 256

Added by survey-b64a-w26 from a static walk of events 1200 and 1201 (`ROM9/5/53.DAT` block 269). No client has run it.
Fixture `ionis-guard-fleuricette-1200-1201`, actor 17826164. `!pos -152.5 4 -17 256`, `!addcurrency bayld 100`, `/target Fleuricette`.
Every "Expect" cell is a prediction from the static read. Choice, debit, effect duration and coalition bits are overlay values.
`!exec` lines are `!exec player:setLocalVar('<name>', <n>)` from both characters. Zoning clears them.

Each Talk on 1201 prints 12367 "My name is <speaker> and it is my duty..." and opens query 12368 "What do you need?".
Its rows are: Would you cast Ionis on me?, Can you tell me Ionis's effects?, What exactly is Ionis?, Absolutely nothing. Default row 0.
No event sends an update, so each event sends one c2s `0x05B` end packet with the option below.

| Step | Stage | Inputs | Expect | c2s `0x05B` |
| --- | --- | --- | --- | --- |
| I1 | `synNoBadge` 1 | Talk | 12365 "I do not believe you have <key item 2157>", 12366 (speak with Brenton); no menu | 0 |
| I2 | `synNoBadge` 0, `synBayld` 6 (shows 5) | row 0 | 12370 (fee 10), 12371, query 12372 "(Bayld: 5)" rows Cast away! / Not so fast., default 1 | none yet |
| I3 | same event | row 0 "Cast away!" | 12374 (not ample bayld), top query again; no effect, no debit | none yet |
| I4 | same event | row 3 "Absolutely nothing." | event ends | 0x40000000 |
| I5 | `synBayld` 0 | Talk, row 0, then row 1 "Not so fast." | top query again with no line; then Escape | 0x40000000 (cancel) |
| I6 | - | Talk, row 1 "Can you tell me..." | 12376, query 12377 rows None., Pioneers', Peacekeepers', Couriers', Scouts', Inventors', Mummers' | none yet |
| I7 | all `synP` 0 | coalition row 1 (Pioneers') | 12378 with Pioneers', 12379 "do not add any additional effects", then 12376 and the query again | none yet |
| I8 | `synP1` 17, `synP2` 3 | Escape; set; Talk, row 1; coalition rows 1 and 2 | 12380 "Moderate Attack Enhancement" only; 12381 "Minor Defense Enhancement" then "Minor Magic Defense Bonus" | none yet |
| I9 | - | coalition row 0 "None.", then top row 2 "What exactly is Ionis?" | top query; 12386, 12387, 12388; top query | none yet |
| I10 | - | row 0, row 0 "Cast away!" | 12373 (10-bayld donation), casting effect 497, farewell motion, event ends; Ionis icon; balance 90 | 1 |
| I11 | after I10 | Talk, row 0, row 0 | the same lines; the overlay has no active-effect refusal. Record the icon and balance | 1 |

- I10 optional: `synGrantLine` 1 prints 12389 "You have been imbued with the power of Ionis!". Event 1201 does not reference it; its use by the server is inferred.
- The "none of the coalitions are advanced enough" line 12369 is unreachable: event 1201 sets its flag to 0 just before the test.
- Compare: `menu`, `cursor.row`, default row, rows, `chat`, speaker label, c2s `0x05B`, status icon, `!exec` bayld readback. Golden `adoulin-ionis-guard`.
- Known difference: zone above 255 speaker names (`kuluu-next-n2df.15`). Do not score it again.

## Hold 2. Network faults (`--why db`)

Method: `docs/fault-proxy.md` and steps 1 to 4 of `docs/lock-bundle-ak76-runsheet-20261203.md`.
Launch lines below are from the code of `run-client.py`, `run-reference.py` and `fault_proxy.py` (survey-b64a-w19).
Both clients have run through a map UDP proxy before: w103 `network-loss-delay` in `docs/lock-bundle-ak76-paired-observations-w103-20261203.json`.
A lobby TCP map has no recorded client run.

`N` is the slot. Lobby ports: auth `57431+10N`, data `57430+10N`, view `57001+10N`, search `57002+10N`. Slot 0 is used below.

Map link (UDP). The clients take the map address from the lobby, so no launcher flag routes it:

```sh
BEADS_ACTOR=<actor> python3 scripts/lease.py acquire proxy-port:54310 --note kuluu-next-<bead>
BEADS_ACTOR=<actor> python3 scripts/synthetic_provider.py local 0 sql "UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=54310;"
python3 scripts/fault_proxy.py run --seed 1 --sock /tmp/fp-<actor>.sock --log build/<actor>/fp-ref.jsonl --map udp:54310:127.0.0.1:57430
BEADS_ACTOR=<actor> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement --credentials <ref creds> --character <ref> --server-ports 57431,57430,57001
BEADS_ACTOR=<actor> python3 scripts/run-client.py --menu-profile baseline --credentials <kuluu creds> --character <kuluu> --server-ports 57431,57430,57001,57002
```

- Run the proxy in the background. Faults: `python3 scripts/fault_proxy.py ctl --sock /tmp/fp-<actor>.sock --set s2c.delay_ms=3000`.
- One proxy instance serves one client: `UdpFront` keeps one client address and one upstream socket. A second client takes its replies.
- Run the reference first. Stop its client, stop the proxy, start a new proxy with `--log build/<actor>/fp-kuluu.jsonl`, then launch Kuluu.
- Route before login, with both clients stopped. Unchecked on a lazy local server: that it loads a zone whose `zoneport` is the proxy port.

Lobby link (TCP), for the late-session row. Add `tcp` maps and give the launchers the proxy ports for data and view:

```sh
python3 scripts/fault_proxy.py run --seed 1 --sock /tmp/fp-<actor>.sock --log build/<actor>/fp-lobby.jsonl \
  --map tcp:54311:127.0.0.1:57430 --map tcp:54312:127.0.0.1:57001 --map udp:54310:127.0.0.1:57430
BEADS_ACTOR=<actor> python3 scripts/run-reference.py <as above> --server-ports 57431,54311,54312
BEADS_ACTOR=<actor> python3 scripts/run-client.py <as above> --server-ports 57431,54311,54312,57002
```

- Lease `proxy-port:54311` and `proxy-port:54312` too. Keep auth direct: the launchers name the server from the auth port for the stale-session check.
- A fault applies to every map of one proxy. Set it only for the step under test, then `ctl --clear`.
- `c2s.delay_ms` delays both the TCP maps and the UDP map.

Restore: stop the proxy, then `local 0 lock release`. It drops the private database, so the route goes with it. `lease.py release --all`.

| Gap (Bead) | Start and inputs | Fault | Compare |
| --- | --- | --- | --- |
| Late event reply (`0mto`) | zone 291 Dremi menu of `docs/domain-invasion-dremi-menus-survey-67d9-p65-20261205.json`, event 9701; choose a row that sends an update | `ctl --set s2c.delay_ms=3000` just before the choice; repeat 8000 | `chat`, `menu`, time control returns |
| No pending session (`b6ax`) | log in from the lobby | `ctl --set c2s.delay_ms=5000` on the lobby TCP map, so the server makes the session late (unchecked) | `0x00A` count and interval from the proxy log, screen |
| Second client, one relay (`luq3`) | first client in zone; log the second in; swap the order | none; needs `trial_relay.py` or another relay, since this proxy serves one client | map log `bad packet`, both `connection` states |
| Release withheld (`f6s0.18.28`) | Home Point menu update in zone 230 | `ctl --blackhole s2c 60` right after the update is sent | Escape, held screen, c2s sends, screen after `--clear` |
| Blue Magic no reply (`xfr0.9`) | `!changejob BLU 75`, `!addspell 524`; Set Spells, add one | `ctl --blackhole s2c 30` before Enter | c2s `0x102` times (tap), editor rows. Kuluu assumes 1 s, 10 sends |

`luq3` also needs a second host on the same relay for the recorded failure shape; a same-host run tests only the port reuse.
`fault_proxy.py` cannot run it: it serves one client for each instance.
Golden steps do not fit timing; record the proxy log and frames as evidence.

## Hold 3. Fishing (`--why db`)

- Stage with `synthetic_provider.py local N fishing-stage apply prep --char <name> --rod 17389 --bait 17395`
  (check `--help`; `--dry-run` prints the SQL). Selbina pier: `!zone 248`.
- Second rod and removal timing (`kuluu-next-f6s0.29.4`): a Tarutaru or Galka pair (`!racechange`), rod 17389 Bamboo, lugworm 17395.
  `/fish`, give up; `burst_capture.py` at 30 FPS from the status change to prop removal; also cast and fight once. Compare rod model and the prop's last frame.
- Pointer click in bite wait (`kuluu-next-dwfc.2.17`): needs a real pointer; see "Needs more than the two clients" in the shared sheet.
- Restore: `fishing-stage revert`, or release the hold.

## Hold S. Alter Ego Points before any 0x08E (`kuluu-next-f6s0.27.70.8`, needs a shim image)

Author: survey-b64a-w19, from code. Nothing here was compiled or run.

No way without a server rebuild works:

- LSB pushes 0x08E from C++ in `GP_CLI_COMMAND_GAMEOK::process` (`src/map/packets/c2s/0x00c_gameok.cpp`, `73e01519`).
  `CCharEntity::pushPacket` filters only synthesis results (`isPacketFiltered`), and its module hook `OnPushPacket` is C++ only.
  A Lua module has no hook on that path.
- `scripts/fault_proxy.py` drops or delays whole datagrams. It cannot read the encrypted map stream, so it cannot drop one packet.
- `!inject` adds packets. It cannot withhold one. Kuluu has no option that drops an inbound id.

Shim recipe. Add `scripts/synthetic-provider/lsb/synthetic_omit_alter_ego.cpp`, list it in `LSB_MODULES`, then run `build-image`.
The hook gets a const pointer to a mutable packet, as `synthetic_fish_result.cpp` uses it. It renames 0x08E to an id with no handler.

```cpp
#include "map/entities/char_entity.h"
#include "map/packets/basic.h"
#include "map/utils/moduleutils.h"

#include <fstream>

namespace
{
constexpr uint16 ALTER_EGO_OPCODE = 0x08E;
constexpr uint16 UNUSED_OPCODE    = 0x1FF; // inferred: neither client handles it
} // namespace

class SyntheticOmitAlterEgoModule : public CPPModule
{
    void OnInit() override
    {
    }

    void OnPushPacket(CCharEntity* PChar, const std::unique_ptr<CBasicPacket>& packet) override
    {
        if (packet->getType() == ALTER_EGO_OPCODE && std::ifstream("synthetic/alter-ego-omit.cfg"))
        {
            packet->setType(UNUSED_OPCODE);
        }
    }
};

REGISTER_CPP_MODULE(SyntheticOmitAlterEgoModule);
```

Ordered inputs:

1. `python3 scripts/synthetic_provider.py build-image --tag <tag>` on an admitted host. Acquire with `XI_SURVEY_SHIM_IMAGE=<tag>`, `--why inject`.
2. Before either login, create `packets/alter-ego-omit.cfg` in the slot's stage directory (`$XI_SURVEY_ROOT/packets`).
3. Log in both characters in a Mog House. Tap c2s `0x0C1`, `0x0C2` and s2c `0x08E`. Record that no `0x08E` arrives.
4. `!addkeyitem 3361`, `!addkeyitem 3375`, `!changejob WAR 99`. Do not zone.
5. Status > Trust Ascension > Alter Ego Points > first group. Then second group. Enter on Max HP.
6. Delete the cfg file, zone once, and repeat step 5 as the control: the table now arrives.

Expect: the reference sends `0x0C2`, rows are dim with no NEXT, and Enter does nothing
(reference-only record A3 in `docs/packet-inject-batch2-paired-observations-survey-b64a-w8-20261226.json`).
Kuluu asks no question and dims the columns (`alter_ego_points/tests.rs`).

## P. Lobby provider (`kuluu-next-f6s0.32.*`, `7m8.27.18`)

`python3 scripts/lobby_provider.py run --fixture <file> --listen <auth,data,view,search> [--select-error N]`; point both launchers at those ports.
The reference needs a loopback listen set it does not share with another worker.

| Gap | Fixture and inputs | Compare | Expect |
| --- | --- | --- | --- |
| Create and Delete after refused select (`f6s0.32.1.19`) | `multi-character.json --select-error 208`; select, OK, title, Create Character to the world stage; then Delete Character | world list, `menu`, rows | Kuluu passes on stage 26 (w682); the reference half is missing |
| Rename submit (`f6s0.32.6`) | `rename-required.json`; type an invalid name, a taken name (`replies.rename` stage 313), an accepted name; log in | box text, roster, login | unknown reference. Reference typing failed on 2026-12-01; verify the control port types first |
| Rename error 305 (`f6s0.32.12`) | same fixture with `rename_error 305` replying as case G of `docs/login-refusal-research-20261202.md` | refusal box, a 3115 follow-up, screen after OK | reference showed FFXI-3305 then the list |
| Progress bar (`7m8.27.18`, closed Bead) | refused name check and one list fetch on Kuluu only | name-check fill against 24/31; sign-in steps 14 to 21 of 21 | `docs/lobby-progress-bar-fill-20261226.json` holds the reference half. Code in main at `9014b7ff0` |

The progress bar row needs no reference launch: compare fresh Kuluu frames with the stored record and score it.
