# Mixed lock hold run sheet: ak76, jo28, yzry, sgqb, 9mxi, 2xn8, 43ya

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Author: survey-f8a8-w76, 2026-12-02. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result from this hold carries the label `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).
Scorer: the coordinator. Do not edit the scorecard. Write results to `docs/lock-bundle-mixed-paired-observations-<date>.json`
and comment on each bundle Bead and each owner Bead.

## Scope

One lock hold covers every open or partial gap in `docs/feature-census-gaps.json` whose `needs` is one of the seven bundles.
That is 44 gaps. Style: `docs/lock-bundle-8nbt-runsheet-20261202.md`. Camera and capture method: section 2 of that sheet.

| Bundle | Gaps (census index) |
| --- | --- |
| ak76 | 220, 314, 502, 506, 524, 531, 696, 707, 766* |
| jo28 | 231, 370, 445, 704 |
| yzry | 589 |
| sgqb | 617, 619*, 642, 719* |
| 9mxi | 150, 304, 371, 387, 388, 408, 443, 444, 447, 520, 521, 527, 534, 536, 550, 581, 686 |
| 2xn8 | 272, 311 |
| 43ya | 361, 362, 363, 364, 413, 414, 493, 494 |

`*` These three had no fixture. Resource Beads were filed and the gap `needs` now names them:
766 to `kuluu-next-vxne.45` (0x11B fixture), 719 to `kuluu-next-dwfc.4.16` (zone 16 door NPC row), 619 to `kuluu-next-dwfc.5.16`
(identify the action that plays the flag-set 0x2E emitters). Each bundle Bead tracks its new Bead. Run these three only after the
resource Bead lands. Sections G766, G719 and G619 give the manual route to use until then.

## Findings that shape the plan

1. Overlay and SQL changes need one map restart. Stage all overlays first, restart once, then log in.
2. `place <char> <fixture>` needs the character offline. Place both characters before the first login of each launch.
3. GM chat lines are 136 bytes at most. Space them 3 s apart. After a cross-zone `!pos`, send a second in-zone `!pos`.
4. `!immortal` acts on the current target. Clear the target first.
5. The zone-102 and zone-191 emitter poses come from `docs/emitter-positions-20261202.md`. `camera_view.py` (xjqd) is done.
6. Petra possession is client state, not an item. Fixtures `ballista-0x0e6-mode2-petra3` and `-petra0` set the 0x0E6 mode 2 PetraCount (w83). Server Petra rules stay server-side. G696 covers both halves.
7. Mog Cowboy award, Smithy trade logic and Geas Fete payout have synthetic routes (w83): `synAward`, `synSettle` and `gfReward` 2. The amounts, valid sets and prizes are probes, not retail rules. The sections give the steps.
8. The fault proxy rewrites `zone_settings` for every zone. Run G707 last.
9. Lobby scenarios (G272) need their own launches and the lobby provider. They cannot share the in-world launch.

## Order of work

| Step | What | Launch |
| --- | --- | --- |
| 0 | Offline SQL, overlays, `place`, one map restart | none |
| 1 | In-world launch L1, zones in this order: 230, 231, 232, 234, 236, 237, 243, 245, 247, 256, 261, 280, 288, 289, 291, 70, 104, 37, 100, 102, 191, 283, 16 | L1 |
| 2 | Lobby launches L2.1 to L2.n (G272) | L2 |
| 3 | Fault proxy launch L3 (G707) | L3 |
| 4 | Cleanup and `lock release` | none |

Kuluu needs `--graphics-profile saved` for: G581, G521, G502, G766 (looks), G589, G617, G619, G642, G719, G707.
Timing capture (30 fps burst, `capture_windows.py`): G589 (60 fps), G719, G617, G707, G581 (still only), G521 (opening motion). (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
All other gaps use isolated Minimum graphics at 30 FPS (`scripts/run-client.py` default) and HUD or chat reads.

## 1. Before the hold

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; check `uptime` (load under 6).
2. Build once: `python3 scripts/cargo.py build`. Record the commit and the SHA-256 of `target/debug/kuluu`.
3. Lease a pair and ports: `python3 scripts/lease.py acquire --pool pair` (use `sv*` pairs), plus one reference port and one
   key-drive port. For L2, lease `proxy-port:54310`.
4. Take the lock alone. Stop on `held by`: `python3 scripts/synthetic_provider.py lock acquire --ttl 4h --note mixed-9mxi-ak76-jo28-yzry-sgqb-2xn8-43ya`.
5. Offline staging (step 0). Run each line, then place both characters:
   - `python3 scripts/synthetic_provider.py sql "UPDATE char_points SET fellow_point=500 WHERE charid IN (<ref>,<nat>)"` (G493)
   - `python3 scripts/synthetic_provider.py sql "UPDATE char_currency ... mog_segments=6789 ..."` (G370). Use the column list from the
     fixture `currency-mog-segments-0x118` `staging` field. Read it with `python3 scripts/synthetic_provider.py encode currency-mog-segments-0x118` first.
   - Start both characters in zone 230 with `place <char> title-npc-talk-674-675`.
6. Restart the map once: `docker compose -p xi-survey restart map`. Check `docker logs xi-survey-map-1` for `Cannot open file`.
7. Credentials: `python3 scripts/synthetic_provider.py creds <login>.json build/synthetic-provider/creds/{ref,nat}.json`.
8. Launch L1:
   - Reference: `XI_CONTROL_PORT=<port> FFXI_MOTIONLOG=<file> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement --credentials build/synthetic-provider/creds/ref.json --character <ref> --server-ports 59431,59430,59001`
   - Kuluu: `KULUU_UNFOCUSED_CONTINUOUS=1 FFXI_KEY_DRIVE=127.0.0.1:<port> python3 scripts/run-client.py --menu-profile baseline --graphics-profile saved --credentials build/synthetic-provider/creds/nat.json --character <nat> --server-ports 59431,59430,59001,59002 --server 127.0.0.1`
9. Record the effective settings once: baseline profile, no texture pack, addon or overlay. Match the Kuluu saved settings
   to the reference (1280x720, same Clipping Plane). Record unmatched ones.
10. Packet injection: `python3 scripts/synthetic_provider.py inject-command <fixture ...> [--delay S]` prints the GM lines to type.
    Send them from the GM character. Observe on both clients. Use `render` when a fixture needs a live id or index.

Read the reference through the control port: `xi.packets.last(...)`, `chat_send`, `lua game.entity(idx,'Field')`.
Talk to an overlay NPC by walking to its `!pos` and pressing the confirm key on both clients, with the same keys in the same order.

## 2. L1 in-world gaps, in zone order

Rule for every row: both clients, same inputs, same order. Take one screenshot per prompt and per list page.
Cleanup column "SQL" means that `lock release` resets the database. "Restore" means do it before release.

### Zone 230 Southern San d'Oria

| Gap | Bundle | Fixture and pose | Ordered inputs | Capture | Expected | Cleanup |
| --- | --- | --- | --- | --- | --- | --- |
| 304 NPC title | 9mxi | `title-npc-talk-674-675`, `!pos 83.91 -0.011 117.566 230` (heading 29). Then `title-announce-0x027-8990`, `-8994`, `-8994-hidden` | 1. Talk to Moozo-Koozo, bit 31 clear, record. 2. Talk, bit 31 set, record. 3. `inject-command` each 0x027 fixture and read the chat line | Screenshot per prompt; chat log | Same menu rows, same announcement text and the hidden variant shows no line | SQL |
| 534 Erudite Moogle | 9mxi | `erudite-moogle-talk-3637-3638`, `!pos 26 2.1 -5.1 230` (heading 216) | 1. Talk. 2. `!exec player:setLocalVar('synS',7)`, talk again. 3. Choose a purchase, read the balance. Repeat for each `synS` preset in the fixture `staging` | Screenshot per menu page | Same rows and order. Deduction by `synU` 0 | `!exec player:setLocalVar('synS',0)` |
| 704 Master Level sync | jo28 | Party of two. `master-level-unlocked-0x061`, `-locked`, `-highlight-0x061`, `std-message-324-master-level-sync` | 1. Form a party. 2. Inject unlocked. 3. Use Level Sync, read lines 235-238 and colours. 4. Inject locked and highlight, repeat | Chat screenshot and `xi.packets.last` | Same lines and colours in both clients | Disband |
| 581 Valentine | 9mxi | No fixture. `!exec GetNPCByID(17719826):setStatus(xi.status.NORMAL)`, same for 17719827 and 17719656 to 17719659. `!pos -160 -2 54 230` | 1. Run the six `!exec` lines, 3 s apart. 2. `!pos`, then second `!pos`. 3. Reference: `lua game.entity(530,'ServerId')`, `'Name'`, `'Render.Flags0'`, `'Movement.LocalPosition.X'`. 4. Capture model 1293 at (-160.3, -2.0, 54.3) and the Valentione NPCs | Still frames, saved graphics, same camera (`camera_view.py`) | Same decoration and NPC set. Recipe: `docs/provider-gap-staging-recipes-20261202.md` gap 576. Trial Bead f6s0.27.1.1 | `setStatus(xi.status.DISAPPEAR)` on each id |
| 314 and 506 Trust Ascension | ak76 | Mog House. Level 99: `!setplayerlevel 99`. `!addkeyitem 3361`, `!addkeyitem 3375`. Fixtures `trust-ascension-points-0x08e`, `-after-spend`, `-cap`, `-empty`, `trust-ascension-equipment-0x08f-zero`, `-probe`, `-slots`, `trust-ascension-celestite-0x08f` | 1. Enter the Mog House. 2. Open Status > Trust Ascension. 3. Inject 0x08E, open each alter ego point menu, spend. 4. Inject `-after-spend`, then `-cap`, then `-empty`. 5. Inject 0x08F fixtures, record the Celestite and equipment page | Screenshot per page | Same point text, caps and Celestite rows | `!setplayerlevel` restore; SQL |

Do all four Mog House steps in one visit to save zone changes.

### Zone 231 Northern San d'Oria

| Gap | Bundle | Fixture and pose | Ordered inputs | Capture | Expected | Cleanup |
| --- | --- | --- | --- | --- | --- | --- |
| 413 Fellow style | 43ya | `rendezvous-point-talk-779-781`, `!pos 108.392 -0.199 -11.292 231` (heading 190). Presets `synS` (race, name, personality) and `synU` | 1. Talk. 2. Pick Combat Style, answer the prompt. 3. Run each `synS` preset. 4. Ask for the fellow, read the reply | Screenshot per prompt | Same menu order and text | `setLocalVar('synS',0)` |
| 414 Fellow appearance | 43ya | Same overlay | 1. Talk. 2. Appearances row, queries 13951 to 13965. 3. Headwear and fashion rows | Screenshot per page | Same list rows. Lists past 13965 are not traced. Record that | `setLocalVar('synS',0)` |
| 231 Gauges | jo28 | `objective-countdown-hms`, `objective-phase-help-rows`, `di-fence-*` (packet-only) | 1. `inject-command objective-countdown-hms --delay 5`. 2. Read the HUD countdown. 3. `objective-phase-help-rows`. 4. `di-fence-clear` and the fence fixtures | 30 fps burst for the countdown | Same hh:mm:ss format and rows | Inject `di-fence-clear` |
| 524 RoE auto-accept | ak76 | `roe-activelog-0x111-slots-43-62`, `-development-slot42`, `-empty` (packet-only) | 1. Open Records of Eminence Current list. 2. Inject slot 42, read the list order (slots 63, 42, 0-29). 3. Inject `-empty` | Screenshot per state | Same list order and auto-accepted row | Inject `-empty` |
| 531 Vana'Bout | ak76 | `vanabout-plaudits-0x110`, `roe-plaudits-0x110`, `-zero` | 1. Open RoE, inject 0x110 and 0x111 (slots 43-62). 2. Open the Vana'Bout row. 3. Inject `-zero` | Screenshot per page | Same objectives, Plaudits, persona text | Inject `-zero` |

### Zones 232, 234, 236, 237

| Gap | Bundle | Fixture and pose | Ordered inputs | Capture | Expected | Cleanup |
| --- | --- | --- | --- | --- | --- | --- |
| 408 Gobbie Mystery Box | 9mxi | Zone 232 `gobbie-habitox-presets-797-816`; zone 234 `gobbie-bountibox-presets-6000-6014`; zone 230 `gobbie-mystrix-presets-4000-4014`; staging `gobbie-box-staging-406-408` | 1. Run the staging GM lines. 2. At each NPC trade the tally item. 3. Step the presets in order. 4. Key trade, read the image flow | Screenshot per preset | Same rows, same text order | SQL |
| 447 Hot and Cold | 9mxi | Zone 234 `keturah-talk-546-550`, `!pos 26.761 0.871 -92.187 234` (heading 44). Then zone 104: `!zone 104`, inject `zone-msg-hotcold-104-8646` to `-8657` | 1. Talk to Keturah, record menus. 2. `!zone 104`, second `!pos`. 3. Inject each text with `--delay` steps of 3 s. 4. Read the chat line | Screenshot per menu; chat log | Same field text and menus. Marker distance needs a server pick. Record limit | `!zone 230` |
| 550 Ancestry Moogle | 9mxi | Zone 236 `ancestry-moogle-talk-479-480`, `!pos 52 8.5 -223.5 236` (heading 64) | 1. Talk. 2. Pick the inspect row on each page. 3. Equip a gear piece, repeat | Screenshot per page | Same rows. Ancestry data is a trial Bead item (9mxi note) | SQL |
| 686 Smithy Moogle | 9mxi | Zone 237 `smithy-moogle-talk-1057`, `!pos -82.82 2.0 -28.5 237` (heading 64) | 1. Talk (1057). 2. Trade a valid item (1058, then 1059). 3. Trade an invalid item | Screenshot per prompt | Same prompts. Settlement route (w83, synthetic): `!additem 9949 2`, `!additem 20663`, `!exec player:setLocalVar('synSettle',1)`. Trade 20663 (valid), Hume M Boots (invalid), 20663 without Iris. Each event end prints the option. If the yes option is not 1, set `synYes`. Record the item and Iris change. Eligibility and reward values are probes | `!exec player:setLocalVar('synSettle',0)`, `!additem` items removed |

### Zones 243, 245, 247, 256, 261

| Gap | Bundle | Fixture and pose | Ordered inputs | Capture | Expected | Cleanup |
| --- | --- | --- | --- | --- | --- | --- |
| 493 Fellow points | 43ya | Zone 243 `ajahkeem-fellow-points-10104-10106`, `!pos -33.15 0 -57 243` (heading 64). `currency-fellow-points-0x113` | 1. Talk. 2. Read the balance (500 from SQL). 3. Buy an item, read the new balance. 4. Currency page: inject 0x113 | Screenshot per page | Same balance text and price rows | SQL |
| 387 and 388 Venture Roll | 9mxi | Zone 245 `venture-roll-game-table-talk-10073-10075`, `!pos -55 4.999 -69.3 245` (heading 227). `venture-roll-seat-names-0x05d` | 1. For `vrScen` 1 to 4 (rules, join, leave): `!exec player:setLocalVar('vrScen',N)`, talk. 2. For `vrScen` 5 to 8 (double up, hold, bust, collect): talk, take each prompt. 3. Inject 0x05D seat names | Screenshot per prompt | Same layout for 0x05C and seats | `setLocalVar('vrScen',0)` |
| 527 Stinknix | 9mxi | Zone 245 `stinknix-shop-20070-20071`, `!pos -51.072 5.149 -119.2 245` (heading 177) | 1. Talk. 2. Open the shop, record rows. 3. Buy an item, then try with no Celestite (`synC`, `synPrice`) | Screenshot per page | Same rows. Retail stock is unknown. Record it | SQL |
| 370 Mog Segments | jo28 | `currency-mog-segments-0x118` (SQL balance 6789), `battle-msg-824-moogle-segments`, `odyssey-sheol-segment-award-7249` | 1. Open the Currency 2 page. 2. Inject message 824 with `inject-command`. 3. Read the line | Screenshot and chat log | Same balance format and line 824 text. The award event is unidentified. Record that | SQL |
| 371 Moogle Amplifier | 9mxi | Zone 247 `rabao-segment-exchange-2001`, `!pos 3 8 117.5 247` (heading 64). `odyssey-gaol-amplifier-line-7259` | 1. Talk (2000-2010). 2. Amplifier menu (12208, 12239). 3. Inject line 7259 | Screenshot per page | Same menu and lines | SQL |
| 520 Orvail Box Key | 9mxi | Zone 256 `shabi-talk-5300`, `!pos 26 -0.15 -99 256` (heading 128) | 1. Talk. 2. Buy a key. 3. Talk again at once (refusal needs a variable) | Screenshot per prompt | Same dialogue events 12782-12789. Hourly refusal is partial; record | SQL |
| 521 Adoulin NM box | 9mxi | Zone 261 `adoulin-nm-box-ceizak-5005`. `!additem 1065`. `!exec` `setPos` the box actor 17846757 near the player, `setStatus(0)` | 1. Place the box. 2. Talk (event 5005). 3. Record the opening motion with a 30 fps burst | `capture_windows.py` 30 fps, 5 s, saved graphics | Same opening motion. Eligibility and reward are not producible | `setStatus(xi.status.DISAPPEAR)` (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`. |

### Zone 280 Mog Garden

Reveal the actors first: `!exec for i=17924128,17924150 do local n=GetNPCByID(i) if n then n:setStatus(0) end end`.

| Gap | Bundle | Fixture and pose | Ordered inputs | Capture | Expected | Cleanup |
| --- | --- | --- | --- | --- | --- | --- |
| 361 Coastal net | 43ya | `mog-garden-coastal-net-1005` (actor 17924149) | 1. Talk (1005). 2. Trade (1004). 3. Read the catch text | Screenshot per prompt | Same prompts | SQL |
| 362 Flotsam | 43ya | `mog-garden-flotsam-1065` (actor 17924150) | 1. Talk (1065) with an item in p0. 2. Dispose, read the result | Screenshot per prompt | Same prompts | SQL |
| 363 and 364 Chacharoon | 43ya | `mog-garden-chacharoon-1075` (actor 17924231; talk 1075, text 8607, query 8609) | 1. Talk. 2. Walk the first query. 3. `!exec player:setLocalVar('synS',N)` for each preset. 4. Pick the cheer row (`synU` answer) | Screenshot per prompt | Same rows to the first query. Later creature flows are not producible. Record that | `setLocalVar('synS',0)` |

### Zones 288, 289, 291

| Gap | Bundle | Fixture and pose | Ordered inputs | Capture | Expected | Cleanup |
| --- | --- | --- | --- | --- | --- | --- |
| 443 Geas Fete | 9mxi | Zone 288 `grimslight-talk-900`, `geas-fete-qm-affi-register-9200-9708` | 1. Talk to Grimslight. 2. Each ??? admission point (event 9200, selector `gfRefuse`). 3. Affi and Register of Deeds | Screenshot per prompt | Same costs, refusals and key-item text. Payout (w83): `!addcurrency escha_silt 1000`, `!exec player:setLocalVar('gfReward',2)` before the Yes, then read lines 7713 and 7715 and reopen Status > Currencies 2. Amounts are probes | `setLocalVar('gfRefuse',0)`, `setLocalVar('gfReward',0)` |
| 444 Vorseal | 9mxi | Zone 289 `dremi-talk-9700-9704`; zone 291 `vorseal-shiftrix-9700-9704`. Selector `vsScen` 1 to 12 | 1. For each `vsScen` N, talk to Dremi. 2. In zone 291 repeat at Shiftrix | Screenshot per prompt | Same eligibility, purchase and activation text | `setLocalVar('vsScen',0)` |
| 445 Domain Invasion | jo28 | Zone 289 `!pos 0 -43.775 -238 289`, then `!naga`. `di-fence-blue-naga`, `di-fence-clear`, `di-participating-7772`, `di-elvorseal-receive-7607` | 1. `!zone 289`, `!pos`, `!naga`. 2. Inject the fence, then Unity and Elvorseal text fixtures. 3. Read chat | Screenshot and chat log | Same fence, same notices | `di-fence-clear` |

### Packet-only gaps (run in any zone after the zone steps)

| Gap | Bundle | Fixture | Ordered inputs | Capture | Expected | Cleanup |
| --- | --- | --- | --- | --- | --- | --- |
| 220 Ballista match | ak76 | `ballista-0x0e6-mode1`, `-mode2-scoreboard`, `ballista-0x00d-self-gatebreach-on-team3`, `-on-team5`, `-off-team3`, `ballista-0x037` fixtures, `zone-msg-ballista-104-*` | 1. `!setallegiance 2`. 2. Inject mode 1, then mode 2 (u16@4 = 129). 3. In zone 104 inject the zone-msg lines. 4. Inject each gate-breach 0x00D | HUD screenshot; chat | Same scoreboard, chevron and lines (76.DAT 209-215, 219) | `!setallegiance 0` |
| 696 Ballista Scout | ak76 | `ballista-0x0e6-mode3-rook`, `-mode3-no-rook`, `zone-msg-ballista-104-7389`, `-7390` | 1. Inject mode 3 with a Rook (bearing line). 2. Inject with Rook 0. 3. Inject 7389 and 7390 (Petra obtained and lost lines). 4. Petra (w83): zone 104, `!setallegiance 3`, inject `ballista-0x0e6-mode2-petra3`, type `/echo <petra>`, try Sprint and Scout, inject the mode 3 Rook fixture again, then inject `ballista-0x0e6-mode2-petra0` and repeat. Control with `!setallegiance 0` | Chat and HUD screenshot | Same bearing and no-Rook lines. Petra count line and Sprint and Scout availability are unobserved. Conflict predicate unknown | `!setallegiance 1` |
| 502 Temenos ??? | ak76 | `temenos-qqq-0x00e`; `marker-gate-0x00e-*`, zone 37 `!pos 588 0.5 57.5 37` | 1. `!zone 37`, second `!pos`. 2. Inject the 0x00E (actor 16929269). 3. Vary the animation byte with `render --set` | Still frame, saved graphics | Same ??? colour per animation byte | `!zone 230` |
| 311 Maintenance | 2xn8 | GM only | 1. `!exec player:messageSystem(8,30)`. 2. `(35,30)`. 3. `(257)`, `(258)`, `(259)`. 4. Inject the 0x04D SERVER_MESSAGE setting. Space each 3 s | Chat screenshot per line | Same text and colour. Login-time notice is in G272 | none |
| 766 Style Lock unlock | ak76 | `style-lock-0x11b-unlock-0` and `style-lock-0x11b-lock-1` (`kuluu-next-vxne.45`, size 8, byte +4). Section 7 has the full steps | 1. Set Style Lock Static with the Robe, equip another body on the wearer. 2. Capture Config Misc. 3 and both looks. 3. `inject-command style-lock-0x11b-unlock-0` on the wearer client only. 4. Capture again, wait 95 s. 5. Inject `-lock-1` | Screenshot per step, saved graphics; c2s packet log | Same readback and look. Packet is invented input: size 8 is a probe | Inject `style-lock-0x11b-lock-1` |

### Zones 70, 100, 102, 191, 283, 291, 16 (3D and timing)

| Gap | Bundle | Fixture and pose | Ordered inputs | Capture | Expected | Cleanup |
| --- | --- | --- | --- | --- | --- | --- |
| 150 Chocobo Races | 9mxi | Zone 70 `alangriche-talk-420-429-450`, `!pos -499.454 0 -371.542 70` (heading 64). Also `cr074-*`, `cr069-*`; zone 212 `chocobet-clerk-talk-212`, `chocobet-odds-0x073` | 1. Talk (420-429, 450). 2. Registration prompts. 3. `chocobet-odds-0x073` | Screenshot per prompt | Same rows. Registration params need decoding first. Record | SQL |
| 536 Mog Cowboy | 9mxi | Zone 100 `mog-cowboy-talk-71-78`, `!pos -143.343 -59.835 233.347 100` (heading 193) | 1. Talk (71-78). 2. Open the exchange rows | Screenshot per page | Same rows. Award route (w83, synthetic): `!additem 2677 12`, `!exec player:setLocalVar('synAward',1)`, Talk, pick a prize, answer Giddy-up. The overlay prints the option (static trace: 601, 701, 1001) and exchanges `synCost` cards for `synPrize`. Prize table is a probe | `!exec player:setLocalVar('synAward',0)`, SQL |
| 589 Self knockback | yzry | Zone 100, engaged Tunnel Worm (id 17186834, check live). `!setplayerlevel 1`. Pose near (-252, 317, -57). Skill 424 | 1. `!setplayerlevel 1`. 2. Engage the worm. 3. Clear the target of GM. 4. `!mobskill 424 <worm id>`. 5. Hold a movement key during the shove. 6. Repeat on both clients. Alternative: skill 685 Sprout Spin in zone 106 or 107 | 60 fps video, saved graphics | Same displacement and movement lock. Watcher tools: `docs/knockback-event-door-paired-observations-20261202.json` | `!setplayerlevel` to the saved level; `!pos` out |
| 494 Fellow summon zone 102 | 43ya | `fellow-0x00e-spawn-zone102`, `zone-msg-fellow-refusal-102-6403`, `-6633`, `-8004`; `!pos 345 24.1 -33.5 102` | 1. `!zone 102`, second `!pos`. 2. `!setallegiance` as in the fixture. 3. Inject 0x00E fellow. 4. Inject each refusal | Screenshot per line | Same spawn and lines. Refusal id 12385 and area list: retail-only | `!setallegiance 0` |
| 617 wata sway | sgqb | Zone 102 `!pos 364.07 67.65 306.87 102` (wta2, heading 11); `!pos 379.45 51.86 294.24 102` (wta4, heading 139); `!pos 405.37 70.68 318.05 102` (wat7, heading 96) | 1. `!pos` to each pose, 3 s wait. 2. `camera_view.py` on both clients. 3. 30 fps burst 10 s per pose. 4. Weather 0, 6 (Wind) at Vana 07:52 and 23:00 (`!addtime`, `!setweather`) | `capture_windows.py` 30 fps, saved graphics | Spray drawn and sway equal, or not drawn in both | `!setweather 0`, `!addtime 0` (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`. |
| 642 Generator kinds | sgqb | 0x2C poses: zone 191 `!pos -426.21 4.1 -4.3 191` (171), `-236.07 4.0 527.13 191` (11), `-472.81 4.43 192.19 191` (192). Yughott mist: `!pos 435 -38 -24 142`. Cure on self for 0x5C | 1. Visit each pose, camera step, 30 fps burst. 2. In 142 view the mist. 3. Cast Cure on self, capture the heal number | 30 fps burst, saved graphics | Kuluu has no 0x2C parser, so a missing effect is a known `needs-fix` row. Record the pose and the parser state | `!zone 230` |
| 619 0x2E fade | sgqb | No action plays file 693: it is the map model of map 593, which LSB never sends (`kuluu-next-dwfc.5.16`, `docs/distance-fade-kill-flag-static-research-20261203.md`). R1 zone 173 Korroloka smoke sk06 at (-29.0, 0.95, -29.35), flag set, near 8, far 12: `!pos -31 1.2 -31 173`. R2 zone 250 Kazham windows br00/br01 (flag set, singleton) beside br02/br03 (flag clear) at (-3, -8, -99.5..-114.5), near 30, far 40, Vana'diel 19:20 to 05:05 (`!addtime`) | R1: face the emitter; step west along z -35 to x -35, -40, -45, -50; burst per step; record the camera eye. R2: at night, step away from the windows to 25, 35, 45 yalms and back. Both clients | 30 fps, saved graphics | Same fade band and same absence beyond far. The kill flag is a no-op on singletons (R2) and only shortens finite-life elements beyond far (R1); the optional R1 re-entry check (back inside 12 yalms within about 2 s) may show held puffs in Kuluu only (`needs-fix`, dwfc.5.5) | `!addtime 0`, `!zone 230` |
| 719 Effect stop 0x2D | sgqb | Zone 16, door `_0g1` (npcid 16843054, index 302). `promyvion-door-0g1-open-close-exec`; fallback `promyvion-door-0g1-0x00e-open-8`, `-close-9` (`kuluu-next-dwfc.4.16`). The image publishes the door in `promyvion_holla/npcs.yaml` (content `cop`), so no SQL is needed. Section 7 has the full steps | 1. `!zone 16`, second `!pos -279.97 0.54 274 16`. 2. `!exec GetNPCByID(16843054):openDoor(20)`. 3. Start capture at t0 + 19 s. 4. Stop at t0 + 27 s. Both clients | 30 fps, saved graphics | Same tail: emission stops, live particles play out. Kuluu resolves no door sub-directory routine, expected `needs-fix` | `lock release` resets |

## 3. L2 lobby scenarios (G272, bundle 2xn8)

Tools: `scripts/lobby_provider.py run --fixture scripts/lobby-provider/<name>.json --listen 54310,54311,54312,54313 --upstream 59431,59430,59001,59002`.
Fixtures: `lobby-error`, `multi-character`, `race-change`, `rename-required`, `two-worlds`. Scenarios S1 to S13 are in
`docs/lobby-expansion-notices-research-20261202.md`. Use `--select-error 214|215` or `--login-error N` where a scenario needs it.
Restart the provider and both clients between masks. Point the clients at port 54310 (`--server-ports 54310,54311,54312,54313`).
Per scenario: 1. Start the provider. 2. Launch both clients to the lobby. 3. Screenshot the login and the select screens.
4. Read the reference entitlement words `[0x10457B44]` and `[0x10457B48]` through the control port.
Expected: same notice text and same blocked or allowed states. The `lobby-error-select` shim needs `build-image xi-survey-shim:73e01519`
and `shim enable lobby-error-select --code <N>`. Use it only if the provider fixtures leave S-rows open.
Cleanup: stop the provider, release `proxy-port:54310`.

## 4. L3 network indicator (G707, bundle ak76)

Run last. Follow `docs/network-indicator-research-20261202.md` section 4 (schedule file, steps 1 to 10, expected readings).
1. Place both characters in zone 230 at `159 -2 158.7` (heading 227).
2. `python3 scripts/synthetic_provider.py sql "UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=54310"`.
3. `python3 scripts/fault_proxy.py run --map udp:... --schedule sched.json`. Drive it with `fault_proxy.py ctl`.
4. Launch both clients with saved graphics at 30 FPS. Capture the indicator per step.
Expected: the same percentage and colour per loss step. Restore: stop the proxy, `lock release` resets `zone_settings`.

## 5. Gap sections for the three resource-Bead gaps

- G766: fixtures landed (`kuluu-next-vxne.45`). Steps in section 7.
- G719: fixtures landed (`kuluu-next-dwfc.4.16`). The `_0g1` row needs no SQL: the image publishes it. Steps in section 7.
- G619: resolved by `kuluu-next-dwfc.5.16` (survey-f8a8-w87). File 693 (ROM9/6/116) is the map model of map 593, an event-only Adoulin interior.
  No spell, ability, weapon skill or mob skill loads it, and LSB never sends map 593. All 103 flag-set 0x2E records are zone-static.
  Use routes R1 (Korroloka sk06) and R2 (Kazham br00..br03 at night) in the section 2 row. Rule and evidence: `docs/distance-fade-kill-flag-static-research-20261203.md`.

## 6. After the hold

1. Run every restore in the cleanup column. Reset the GM level if changed.
2. `python3 scripts/synthetic_provider.py lock release`. Confirm that `zone_settings` is restored.
3. `python3 scripts/lease.py release` for each lease you took. Never use `--all`.
4. Write `docs/lock-bundle-mixed-paired-observations-<date>.json`. Record per gap: status, reason class and the evidence paths.
5. Comment on each bundle Bead and each owner Bead with the result path.

## 7. Fixture steps for G766 and G719 (added by survey-f8a8-w86)

Both steps run under bundle Beads that track their resource Beads: G766 under `kuluu-next-ak76`, G719 under `kuluu-next-sgqb`.
Take the lease and lock as in section 1. Both clients use the baseline profile, saved graphics, 30 FPS, matched settings.

### G766 Style Lock unlock, s2c 0x11B (bundle ak76)

- Staging: any town. Wearer (client A) and observer (client B) stand 3 yalms apart. Wearer: Config Misc. 3 Style Lock = Static with the Robe worn, then equip a different body.
- Inputs: (1) capture wearer Config Misc. 3 and the look from both clients. (2) On the wearer client type `python3 scripts/synthetic_provider.py inject-command style-lock-0x11b-unlock-0`. (3) Capture again. (4) Wait 95 s on the observer client, capture. (5) Inject `style-lock-0x11b-lock-1` to restore. Repeat with the clients swapped.
- Captures, both clients: Config Misc. 3 screenshot, wearer and observer screenshot per step, c2s packet log (any reply to the injection).
- Scoring rule: matched when both clients show the same Config readback (Normal after step 2, Static after step 5) and the same wearer and observer looks at each step. A difference gets a reason class. Packet size 8 and the lack of a server update to the observer are fixture limits: do not score them as client differences.

### G719 Effect stop 0x2D, door _0g1 (bundle sgqb)

- Staging: `!zone 16`, `!pos -279.97 0.54 274 16`, second `!pos` in zone. Check `!exec player:printToPlayer(tostring(GetNPCByID(16843054)))` does not print nil. If it prints nil, use the packet fallback.
- Inputs: (1) idle in view of the door for 10 s. (2) Both clients: `!exec GetNPCByID(16843054):openDoor(20)` within 1 s of each other (t0). (3) At t0 + 19 s start a 30 fps burst on both. (4) The server sends animation 9 at t0 + 20 s. (5) Stop at t0 + 27 s. Fallback: inject `promyvion-door-0g1-0x00e-open-8`, wait 20 s, inject `-close-9`.
- Captures, both clients: 30 fps burst t0 + 19 s to t0 + 27 s, the 0x00E packet log times, the audio of the close (se02 at about +0.83 s).
- Scoring rule: matched when both clients stop spawning new particles at animation 9 and let live ones finish, or both draw none. Kuluu is expected to draw no swirl because it does not resolve the nested door routines: record `different` with reason class `needs-fix`.
