# Effects and cutscene trigger map (static research, 2026-12-02)

Survey worker: survey-485f-h80. Mode: static research only. No client was launched.

## Identity

- Reference: `build/reference-november/generated`, xi-on-anything 4cb22de.
- Game: install `build/game-installs/30261102_0`, FFXiMain.dll d809ebe3.
- Server scripts: upstream LandSandBoat checkout at commit ab44f8e0 (read only). LSB is used only to find a route to an event. It is not a behaviour authority.
- Scratch scanners: `artifacts/survey-485f/h80/` (not in Git). `evscan.py` walks every zone event DAT. `camscan.py` finds camera chunks by attach mode. `reach.py` maps spell, ability, item and zone file ids to generator and stage criteria (43138 rows). `gen.py` decodes generator headers.
- Prior scans reused: `artifacts/fmc2-survey/genscan-30261102_0.json`, `artifacts/fmc3-survey/*-30261102_0.json`, `artifacts/fmc4-survey/scan_out.json`, `artifacts/survey-485f/w50/tools/genops.json`.
- Handler VAs come from `docs/reference-citation-formats-scheduler-contracts.json` (FM-C4) unless a VA is given here.

## Trigger conventions

- Spell effect file = 0xAF0 + spell_list animation. Ability = 0x113C + animation. Item = 0x1330 + animation below 100, else 0xDCA5 + animation.
- Zone model file = zone + 100 (zone < 256), else zone + 83635. Zone event DAT = 5820 + zone, else 84735 + zone.
- An `auto_run` generator (flags 0x1000 at body +0x68) in a zone model runs at zone load at its DAT base position. Generators under `weat/<tag>` run only in that weather: `clod` clouds, `suny` sunshine, `fine` clear.
- `!cs <id> <params>` calls `player:startEvent`. The event block is the last NPC triggered, otherwise the player. Many retail zone-in events exist only in NPC blocks; the escutcheon paired trial played `!cs 3581` from such a block in the reference (`docs/escutcheon-proximity-observations-20261122.json`). Kuluu resolves the block through `EventDat::block_for_event` (own, master, sole owner, wildcard). Record which block plays in both clients.
- All routes use GM commands on the worker's own character only. No route changes server time, server weather, or shared NPCs or mobs.

## dwfc.5.1 Camera attach modes 2, 3, 6, 15

Handlers: mode 2 0x1003c1b0 (target locator, bits 10..15); mode 3 0x1003c0bc (caster position, target basis); mode 6 0x1003c130 (target locator bits 10..15 and caster locator bits 4..9); mode 15 0x1003c555 (current camera matrix, translation cleared). A missing actor gives identity (0x1003c5f0). Kuluu attaches modes 1 and 3 to the caster and plays other modes in world space (`kuluu-render` scheduler runtime).

- **Modes 3 and 6 (best).** Zone 80 Southern San d'Oria [S], event 175. Its cutscene file 57184 (ROM/231/64.DAT) plays camera chunks e060, e061, e068, e069, e167 (mode 3) and e093, e094, e098, e099, e161 (mode 6). Event 175 has 7 owner blocks (Mayakov, Gindaff, Phillarceaux and unnamed actors), no master block. LSB starts it from the Lion_Springs door in WotG mission "Where It All Began" with params 80 72.
  - Route: `!zone 80`, `!cs 175 80 72`.
  - Expected: mode 3 shots follow the caster position with the target's basis. Mode 6 shots aim between the two locators. Kuluu shows those shots from a fixed world frame.
  - Capture: video of the full event in both clients; note shot cuts by index; record the event block that plays.
- **Mode 3 alternative.** Zone 80 event 155 (camera w350), the zone-in event of WotG "Fate in Haze". Route: `!zone 80`, `!cs 155`.
- **Mode 2.** Zone 230 Southern San d'Oria, event 955 loads file 57183 (ROM/231/63.DAT) with camera k020. LSB starts it from Amaura in "Her Memories: Of Malign Maladies".
  - Route: `!zone 230`, `!pos -84.4 -6.9 91.1 230`, target Amaura, `!cs 955 649992904 0 0 0 156286100 19935 0 4`.
  - Expected: the k020 shot tracks the target locator. Kuluu shows it in world space.
- **Mode 15. Exclusion proposed.** The install has one mode-15 camera: `rtes` in ROM/231/62.DAT (chunk offset 1904). Its only referent is scheduler `rtes` (chunk 7808) in the same file. No event opcode in any zone event DAT names `rtes` (evscan, 289734 hits). File 57182 is loaded only by zone 89 event 28, which names r* routines other than `rtes`. Installed data does not reach mode 15.
- Server: xi-trial. No lock bundle.

## dwfc.5.3 Negative particle life

The reference reads sec2 0x01 life as s16 and ends a negative-life element on its first update. Kuluu reads u16 and keeps it about 32788 frames.

- **dis1 (best).** North Gustaberg (106), ROM/0/123.DAT (file 206), `f_gu/mode/taki`. auto_run, kind 0x22 (distortion, mesh `dist`), base (500.05, -1.74, 618.28), life -32748, bound 0.
  - Route: `!zone 106`, `!pos 500 -2 618 106`. Face the waterfall.
  - Expected: the reference draws no dis1 distortion. Kuluu accumulates distortion elements near the waterfall.
  - Capture: still frames at 0 s, 10 s and 60 s after arrival in both clients, same camera.
- **b164.** Pso'Xja (9), ROM3/0/8.DAT (file 109), `d_ga/effe/brmn`, continuous, mesh `crhn`, base (123.5, 13, -295), life -32268, bound 50. Routines brmn and brmp are started by event opcode 0x2D in zone 9 event DAT ROM3/0/75.DAT, actor 0x10091C0, events 0 and 2 (ips 6760 and 6747). This is a gate barrier; its owner is not confirmed. Use dis1 first.
- Server: xi-trial. No lock bundle.

## dwfc.5.6 Generator kinds 0x23, 0x2C, 0x5A, 0x5C

- **0x2C.** Yughott Grotto (142), ROM/1/8.DAT (file 242), auto_run generator `wave` under `d_gh/effe/miz1`, base (434.9, -38.3, -23.8). Horlais Peak (139) has another.
  - Route: `!zone 142`, `!pos 435 -38 -24 142`.
  - Expected: the reference draws the wave elements. Kuluu rejects kind 0x2C and draws nothing there.
- **0x5A.** File 5036 (`yam_`, generator mt00), loaded by opcode 0x62 p=24 in Throne Room (165) master-block event 32004 (Shadow Lord phase change). Files 5069 to 5071 (`kam_`, `jir_`) also carry 0x5A; 5069 is loaded by Stellar Fulcrum (179) event 65535.
  - Route: `!zone 165`, `!cs 32004 1`.
- **0x23.** File 5024 (`uran`, generator g012, auto_run in the effect file), loaded by opcode 0x62 p=12. Loaders: Heavens Tower (242) event 10001 (3 owner blocks, no master; not used by LSB), and event 65535 of cutscene-only actors in Ru'Lude Gardens (243, actor 0x10F3053) and Altar Room (152).
  - Route: `!zone 242`, `!cs 10001`. Record which block plays.
- **0x5C (dam0, cur0, mis0).** ROM/0/27.DAT (file 27), loaded at start-up: 0x10072f0a pushes file 0x1B; schedulers damv, misv and curv go to 0x1047e2b8 (0x10072f2c), 0x1047e2d0 (0x10072f47) and 0x1047e2cc (0x10072f61). f_1009e090 plays them at 0x1009e296..0x1009e2e0 through 0x10056c70 when mode word [[0x10457bd8]] is 0x60 (0x1009e0cf). Callers 0x1018de1c and 0x1018de4d are on the action-message queue. f_1009e700 picks type 1 damv, 2 curv, 3 misv from message tables 0x10359330 (actor is player), 0x10359730 (target is player) and 0x1035ab30 (others). A nonzero message filter classifier 0x100ad950 skips the effect.
  - Route: any zone. Melee a training mob (hit and miss), and cast Cure on self.
  - Expected: a damv, misv or curv generator 0.33 to 0.44 above the target, life 46 to 48 frames. Kuluu rejects kind 0x5C.
  - Open: a w50 note says this path needs a live actor attachment pointer. That is not verified. Confirm in the trial.
- Capture: frame sequences at the emitter or target. Server: xi-trial.

## dwfc.5.7 Batched 0x56 with sec3 0x2C

The 0x4E/0x4F part is scored by w50. This part needs a batched generator (flags 0x20000000) with a sec3 0x2C op.

- **Qufim Island (best).** Zone 126, `f_qu/effe/hubu`, generators hub3 (-116.3, -2.2, 428.0) and hub4 (-60.3, -2.2, 372.0), auto_run under `effe`. This shares the Qufim visit with dwfc.6.4.
  - Route: `!zone 126`, `!pos -116 -2 428 126`.
- **mos1 (named).** Yahse Hunting Grounds (260), `f_ya/weat/clod/mosq` and `weat/suny/mosq`, base (-449.0, -2.17, 362.85), flags 0x60001005 (auto_run, batched), kind 0x0E, life 180, bound 20. It runs only in clouds or sunshine.
  - Route: `!zone 260`, `!pos -449 -2 363 260`. Accept natural weather. If it is not clouds or sunshine, retry later. Do not use `!setweather` on the shared server.
- Others: Ceizak (261) mos1/mos2 (clouds), Arrapago Reef (54) `weat/snow`, Leafallia (281).
- Expected: one batch of elements per emission cycle with the sec3 0x2C motion. Capture video at the emitter in both clients.

## dwfc.5.8 Negative stage delay

FM-C4: walker f_10057E10 clamps a negative balance to 0 at 0x10057EB0 and reruns the walk in the same frame (0x10057F8C). Kuluu reads u16 and stalls about 18 minutes.

Seven shipped negative stages are in zone or ship files:

| Zone | Path in DAT | Routine |
| --- | --- | --- |
| 47 Open sea route to Mhaura | `s_gg/door/_1b0` | `into` (named) |
| 9 Pso'Xja | `d_ga/door/_i9x/pne4` | `pkid` |
| 54 Arrapago Reef | door routine | `llll` |
| 79 Caedarva Mire | door routine | `s004` |
| 133, 189, 275 Outer Ra'Kaznar | `d_me/door/m_up` | `d1s1` |
| 267 Kamihr Drifts | `f_ka/door/iced` | `e1cl` |
| ship file 56779 (ROM/186/94.DAT) | ship | `s001` |

- Route for `into`: board the Selbina to Mhaura ferry (zone 47 is the ship). The `_1b0` door routine runs on the ship. A GM route is `!zone 47` if the server allows direct entry.
- Expected: the stage after the negative stage fires in the same frame in the reference. In Kuluu the door or ship animation stops for about 18 minutes.
- Open: the event or packet that starts each door routine is not traced. Check event opcode 0x2D tags and door actor animation packets in the trial.
- Server: xi-trial. No lock bundle.

## dwfc.5.9 Random blocks: 0x3D opener delay and 0xAF title loop

Handler 0x1005D7D9 serves 0x3D and 0xAF. It removes the opener delay and charges only the 0x3E closer delay.

- **0x3D opener delay.** Item Marine Bliss (5882, ROM/263/43.DAT, routine `wate main`) and Shisai Kaboku (5881, ROM/263/97.DAT, `senk main`/`rnd1`).
  - Route: `!additem 5882`, use it on self.
  - Expected: the first random member starts one frame earlier in the reference than in Kuluu.
  - Capture: frame-stepped video at 30 FPS from item use; also a packet log for the action timestamp.
- **0xAF title loop.** ROM/0/23.DAT routine `loop`, 0xAF block at 0x109a0 with members gated on expansion bits 1, 2 and 3 (account mask 0x10457B34+0x14, install mask +0x10).
  - Route: title screen. No server state needed.
  - Expected: the reference picks one member per pass. Kuluu runs every member.
  - Capture: title screen video for several loops in both clients, same account expansions.

## dwfc.5.10 Motion loop byte

Handler 0x1005CB23: loop count is byte +0x1E & 0x7F; the +0x1F high nibble selects half-clip mode.

- Named routine ROM/192/98.DAT (file 58829, `art0`): its trigger class is not identified. File 58829 is in the event-scene range near the evte files; no zone event opcode in the scan names it.
- **Reachable hits.** File 4992 ROM/155/120.DAT `it_d s000`: Instant Warp scroll (item 4181) and the Bastok gate glyph items 4187 to 4189. Files 3954 to 3956 (`mych cst0`) and 4281 (`owm_ cst0`) are spell or ability animations.
  - Route: `!additem 4181`, use it. The warp moves the character; capture the cast animation before the warp.
  - Expected: the motion loops the authored byte count. Kuluu loops 128 to 8193 times, so the pose holds until the next stage overrides it.
- Server: xi-trial.

## dwfc.5.11 Position proxies 0x15 and 0x22

Handler 0x1005892B (0x22/0x23) builds a 0x440-byte proxy actor (0x100ABEA0), copies position and rotation, and rebinds the caster or target to it. Kuluu maps 0x16 and 0x23 to Unknown and has no runtime consumer.

- **0x22 (best).** Level-up effect file 3310 (ROM/13/35.DAT, routine `lvup main`). Stage 0x22 is first, then the g0s0 and g000 generators. Level-down file 3309 is similar.
  - Route: on the worker's own character, `!givexp <amount>` enough to level. Start running before the level-up and keep running.
  - Expected: the reference leaves the effect at the position where it started. Kuluu draws it attached to the moving character.
  - Open: the link from the level-up message (0x2D, message 9) to file 3310 is not traced. Confirm the effect plays in the trial.
- **0x15.** Fira (file 3691, `g_fi cas0`, 0x15 is the second stage), Blizzara and Thundara. Absorb-TP (2925) and Absorb-INT (3076) carry 0x22.
  - Route: cast Fira on a moving mob, or on a training target while it moves.
- Capture: video with a fixed camera. Server: xi-trial.

## dwfc.5.12 Eased keyframe tracks

Tracks with flag word (payload + 8) & 0xF nonzero are eased.

- **Spells (best).** Protect (`prot`: bar0, bar1, hou0), Shell (`shel`: mah2, yur0; w50 has Shell captures), Curaga (`carl`: juj*), Flash, Sneak (`sile`: wa*).
  - Route: cast Protect and Shell on self in any zone.
  - Expected: element size, colour and position follow the eased curve. Kuluu interpolates linearly. Compare mid-segment frames.
- Named 1nma (Ceizak 261, root `kil1`) and i1da (Morimar 265, door root `clos`): no event starter found. The `kil1` 0xC5 in the zone 261 event loads a different file.
- **sun2 time-of-day.** This track depends on the game hour. Use lock bundle 8nbt (time of day) or vw15 (server clock). Do not change the shared clock.
- Server: xi-trial for the spells. Lock server for sun2.

## dwfc.5.13 Position tracks 0x21..0x23

The reference offsets the spawn value by the track (key 0 forced to 0). Kuluu replaces the spawn value. No reachable spell carries a position track.

- **East Ronfaure (best).** Zone 101, `f_ro/effe/sakn`, generators gyj2 (381.0, -38.0, 45.1) and gyj4 (419.0, -16.7, -166.0), auto_run (probably jumping fish).
  - Route: `!zone 101`, `!pos 381 -38 45 101`.
  - Expected: elements move relative to their spawn points. In Kuluu they collapse to the track path near the generator origin.
- Alternatives: La Theine Plateau (102) `f_la/effe/rott` rt01 (400, 70, 356) and rt03; Uleguerand Range and Bearclaw Pinnacle `f_xa/effe/suit`; Promyvion zones.
- Named 4bl1 (`kil4`) and 3os1 (`kil3`) in Foret de Hennetiel (262): no starter found.
- Server: xi-trial.

## dwfc.6.4 Event weather 0x77 and 0x78

0x77 handler f_100b8710 reads hour at +1 and weather at +3. The clock path is 0x100b873f..0x100b8783. The weather path sets 0x1048988b and calls 0x100940b0 (0x100b878e..0x100b8796). 0x78 handler 0x100b87b0 releases the clock only if 0x1048988a is set, always calls restore 0x100940f0 (0x100b87c8), and advances 1. 0xC9 handler 0x100b87e0 releases the clock only. 0x100940f0 pushes word [0x10487190] to 0x100940b0.

- **Qufim Island (best).** Zone 126, master-block event 1. 0x77 at ip 114 sets weather 14 (thunder) with hour 255 (no clock hold). 0x78 at ip 444 restores.
  - Route: `!zone 126`, `!cs 1`.
  - Expected: the reference shows thunder from ip 114 to ip 444, then the natural weather. Kuluu does not apply the operand or does not restore at 0x78.
  - Capture: video of the event and 10 s after it; packet log for 0x057 weather packets.
  - Condition: natural weather must not be thunder.
- Alternatives: Beaucedine Glacier (111) event 151 (blizzard, hour 17, holds the clock) and 152; Misareaux Coast (25) events 556 to 558; Caedarva Mire (79) event 29; Ru'Lude Gardens (243) event 10009; Lower Delkfutt's Tower (184) events 22 and 36; Monarch Linn (31) events 32000 and 32001.
- Server: xi-trial. The event weather is client local; no lock bundle.

## Exclusions and lock needs

- dwfc.5.1 mode 15: exclusion proposed. One installed instance (`rtes`, ROM/231/62.DAT) has no event or scheduler path from any zone event DAT.
- dwfc.5.12 sun2: needs lock bundle 8nbt or vw15.
- dwfc.5.7 mos1: depends on natural weather (clouds or sunshine). Qufim hub3/hub4 is the weather-independent route.

## Trial plan by zone visit

| Visit | Route | Gaps | Server |
| --- | --- | --- | --- |
| Title screen | Idle on title | 5.9 (0xAF) | none |
| Qufim Island 126 | `!zone 126`; `!cs 1`; `!pos -116 -2 428 126` | 6.4, 5.7 | xi-trial |
| Southern San d'Oria [S] 80 | `!zone 80`; `!cs 175 80 72`; `!cs 155` | 5.1 modes 3, 6 | xi-trial |
| Southern San d'Oria 230 | Amaura; `!cs 955 649992904 0 0 0 156286100 19935 0 4` | 5.1 mode 2 | xi-trial |
| North Gustaberg 106 | `!pos 500 -2 618 106` | 5.3 (dis1) | xi-trial |
| Yughott Grotto 142 | `!pos 435 -38 -24 142` | 5.6 (0x2C) | xi-trial |
| Throne Room 165 | `!cs 32004 1` | 5.6 (0x5A) | xi-trial |
| Heavens Tower 242 | `!cs 10001` | 5.6 (0x23) | xi-trial |
| East Ronfaure 101 | `!pos 381 -38 45 101` | 5.13 | xi-trial |
| Open sea route 47 | Ferry or `!zone 47` | 5.8 (`into`) | xi-trial |
| Any zone | Protect, Shell; melee and Cure; `!additem 5882`; `!additem 4181`; `!givexp`; Fira | 5.12, 5.6 (0x5C), 5.9 (0x3D), 5.10, 5.11 | xi-trial |
| Yahse 260 (optional) | `!pos -449 -2 363 260` in clouds or sunshine | 5.7 (mos1) | xi-trial, natural weather |
| sun2 | Time-of-day scenario | 5.12 (sun2) | lock bundle 8nbt or vw15 |
| none | Excluded | 5.1 mode 15 | none |
