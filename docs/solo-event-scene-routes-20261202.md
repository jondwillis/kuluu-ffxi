# Solo event scene routes (static research, 2026-12-02)

Survey worker: survey-f8a8-w24. Fixture group: `solo-event-scene`. No client, build or lock was used.

## Identity

- Game: `build/game-installs/30261102_0`. Reference pin 4cb22de (static handler evidence is in the cited docs).
- Server: read-only `xi-trial-map-1` scripts (`/server/scripts`). LSB gives a route only. It is not a behaviour authority.
- Scratch scanners (not in Git): they read dialog DATs (`zone + 6420`) and event DATs (`zone + 5820`). Event ids follow the nearest tag. Treat each hit as a locator. A trial must confirm the scene.
- Dialog DAT path: `ROM/<n/128>/<n%128>.DAT`, n = file id - 3411. Event DAT: n = file id - 3323.
- Actor id low 12 bits are the NPC index. Zone block actor is 2147483632.
- GM rule: commands without an argument act on the current target. Clear the target first.
- Block rule: `!exec player:startEvent(N)` runs in the last NPC triggered, else the player. When many blocks own N, trigger the owner NPC first, then cancel, then send the GM command. Record the block that plays.
- Fixture rule: use a leased character. Save its rows first (`scripts/fixture_restore_sql.py`). Restore after the run.

## Summary

| Gap | Owner Bead | Route | Lock server |
| --- | --- | --- | --- |
| 7F 38 | f6s0.18.54 | zone-in event 30035 with ROV mission 1-1 | no |
| 7F 34 00 | f6s0.18.54 | zone 230 Authere event 597 with `BrothersCS` 1 | no |
| Prompt-less line | f6s0.18.54 | zone 235 Home Point #1 event 8700 | no |
| Chat-log segments | f6s0.18.54 | zone 234 event 6013 (Bountibox) | no |
| Event door | dwfc.8.5 | zone 236 door event 141 | no |
| Weather 0x77/0x78 residual | dwfc.6.4 | zone 126 `!cs 1` after `!setweather` | yes, bundle 4y3c |
| Camera attach modes | dwfc.5.1 | zone 80 `!cs 155` or `!cs 175 80 72`; zone 230 event 955 | no |
| Title loop | dwfc.5.9 | `scripts/title_idle_capture.py` | no |

## 7F 38 (kuluu-next-f6s0.18.54)

- Message: zone 230 msg 16257 of `ROM/25/39.DAT`, "The crystal resonates deep within your soul!", ends `7F 38 C8 00`. The same line exists in zones 231, 232, 234 to 241 (zone 231 msg 18743, zone 234 msg 16298).
- Event: 30035. Several actors own it per zone, for example 17719990 (index 566) in zone 230. LSB starts it as the zone-in event of RoV mission 1-1 (`missions/rov/1_01_Rhapsodies_of_Vanadiel.lua`). It needs `ENABLE_ROV` (on) and main level 3 or more, outside a Mog House.
- Prerequisite: current mission = ROV 1-1 (`!addmission 13 0` per the script header). Test the state on the character first.
- Route: `!zone 234` (or 230, 235, 236). The scene starts on zone-in. If it does not, trigger the Unity NPC once, cancel, then `!exec player:startEvent(30035)`.
- Expected, reference (static rule): the line waits 200 sixtieths (3.33 s), no prompt arrow, Enter does not skip.
- Expected, Kuluu (static): `Manual`; waits for Enter. Time both with no input, then with Enter at 1 s.
- Chat log: record the log line count and mode.
- Side effect: event finish completes the mission (next is RESONANCE). Restore the mission rows from the saved dump. Do this once per character, so use a fresh pair.
- Alternates: zones 102 (actor 17195733, event 16, msg 12474), 108 (event 5) and 117 (event 43) carry a different `7F 38 C8 00` crystal line. They are NPC-block events, not LSB routes.

## 7F 34 00 (kuluu-next-f6s0.18.54)

- Message: zone 230 msg 8124 of `ROM/25/39.DAT`, "Ah-choo!", reads `7F 34 00 7F 31`. Static rule: the bare `7F 31` after the timed code adds no wait. The line ends after about one window update.
- Event: 597 ("brothers cs"). LSB: `Southern_San_dOria/npcs/Authere.lua`, `!pos 33 1 -31 230`, runs when char var `BrothersCS` is 1. The scene has five owner blocks (Authere 17719357 holds the line).
- Staging: `!exec player:setCharVar('BrothersCS', 1)`, `!zone 230`, `!pos 33 1 -31` (no zone argument inside the zone), talk to Authere.
- Expected: the sneeze line vanishes without Enter in the reference. Kuluu (static): waits for Enter.
- Restore: the finish handler sets `BrothersCS` to 0. Confirm the var is the saved value.
- Alternates (all with the same "I will set your home point here." `7F 34 00 7F 31`): zone 234 msg 11251, actor 17735687 (index 7, Crying Wind, I.M.), event 32761. That is a conquest menu choice. Use it only if event 597 fails. Zone 119 msg 8280 follows LSB `Meriphataud_Mountains/npcs/qm1.lua` event 33 (needs `TheHolyCrest_Event` 4 and a trade).

## Prompt-less line (kuluu-next-f6s0.18.54)

- Static rule: a line with no 7F code ends after one window update. The text stays in the chat log.
- Primary: zone 235 Home Point #1, event 8700, actor 17739860 (index 84). Messages 6501, 6504, 6507 of `ROM/25/44.DAT` hold no 7F code. They are the help lines of the menu. Reference already ran this scene (`docs/event-homepoint-live-observations.json`): the line and menu appeared together.
- Route: `!zone 235`, `!pos -342 -10 -154` (no zone argument), talk to Home Point #1. Pick the help rows. Time each help line from open to close with no input at 30 fps.
- Gap in the old evidence: no frame timing. Record frame times and key handling for both clients.
- Alternate (unconfirmed): zone 234 event 604, sole owner actor 17735949 (index 269). Messages 16148 and 16150 have a `1F 0F` log-mode byte and no 7F code. No LSB route, so use `!exec player:startEvent(604)`. A trial must confirm the block.
- Restore: home point rows if the character set one. Save `chars.home*` first.

## Chat-log segments (kuluu-next-f6s0.18.54)

- Scene: zone 234 event 6013, Bountibox actor 17735872 (index 192), msg 16145 of `ROM/25/43.DAT`: part A, `7F 36 02`, part B, `7F 31`.
- Route: `!zone 234`, `!exec player:startEvent(6013)`. The scene is repeatable. It is not limited to one play.
- Expected, reference (stored, `docs/event-prompt-codes-paired-observations-20261202.json`): whole text as one log line at start (mode 150), then segment B as mode 152 at 1.95 s.
- Kuluu side open: read the chat log through the agent socket after the event. Count log lines per segment.
- Alternates: zone 87 event 34 (msg 12728, `7F 36 01`, zone block owner 2147483632) and zone 234 event 120 (msg 14218).
- Restore: none (no state change).

## Event door (kuluu-next-dwfc.8.5)

- Scene: zone 236 Port Bastok door "Departures Exit" `_6k8`, actor 17743957, event 141. Static: opcode 0x4C opens the door in the door's own block, then routines `c06i`, `fdo0`, `fdi0` run, then the player moves.
- Prerequisite: key item 8 (AIRSHIP_PASS) and gil of 200 or more.
- Route: `!addkeyitem 8`, `!zone 236`, `!pos -62 0.5 -8` (no zone argument). Face the door at (-59.26, 0.53, -7.92). Talk to it. The script takes 200 gil only if the player ends at x -58 to -55.
- Expected: reference door returns to closed (wire status 9) after the event, with no new 0x00E. Kuluu (static): the door stays open until a later 0x00E or a re-sighting.
- Capture: video from event start to 10 s after the end. Log s2c 0x032, 0x00E for npc 17743957, and the release.
- Restore: `!delkeyitem 8`, gil, position.
- Alternate: zone 242 events 105 and 106 (Windurst citizen, key item 36). Source: `docs/knockback-event-door-trigger-map-static-research-20261202.md`.

## Weather 0x77/0x78 residual (kuluu-next-dwfc.6.4)

- Done earlier: Beaucedine event 151 differs (blizzard and restore absent in Kuluu).
- Open branch: zone 126 Qufim Island, master event 1: 0x77 at ip 114 sets weather 14 (thunder, hour 255); 0x78 at ip 444 restores. Natural Qufim weather is thunder, so the branch shows no change.
- Route (lock server only, `!setweather` changes shared weather): hold `server:lock` on xi-survey. `!setweather 0` (clear), `!zone 126`, `!cs 1`. Capture weather during the event. After 0x78 the reference restores the zone weather (clear). Kuluu does not restore it.
- Second leg: repeat in Beaucedine (zone 111, `!cs 151`) under `!setweather 12` (snow) to see the restore target.
- Restore: `!setweather` back to the saved value. Release the lock.
- Lock bundle: `kuluu-next-4y3c` already tracks `kuluu-next-dwfc.6.4`. No new link was needed.

## Camera attach modes (kuluu-next-dwfc.5.1)

Camera chunks (kind 0x06) by mode, from a full install scan:

| File | Chunks | Mode |
| --- | --- | --- |
| `ROM/231/64.DAT` (57184) | e060, e061, e068, e069, e167 | 3 |
| `ROM/231/64.DAT` | e093, e094, e098, e099, e161 | 6 |
| `ROM/231/63.DAT` (57183) | k020 | 2 |
| `ROM/231/63.DAT` | j020, j070 | 3 |
| `ROM/231/55.DAT` (57175) | w350, w242 | 3 |
| `ROM/231/54.DAT` (57174) | y080 | 3 |
| `ROM/174/22.DAT` | rm00 to rm06, cho0 | 3 |
| `ROM/160/3.DAT` | c248 | 3 |
| `ROM/231/62.DAT` (57182) | rtes | 15 |

- Mode 15: no event names `rtes`. Propose exclusion (see the static map).
- Triggers for 57174, `ROM/174/22.DAT` and `ROM/160/3.DAT` are not identified. Do not use them yet.
- Modes 3 and 6: zone 80 Southern San d'Oria [S]. The earlier paired run (w65) of `!cs 175 80 72` gave no verdict: the reference held a dialogue scene and Kuluu showed the world. Cause is probably the block. Event 175 has seven owners. Event 155 has three (indices 643, 651 and the large director 684, actor 17105580, 50 KB). Both events include the director.
  - Route A (mode 3 first, fewer owners): `!zone 80`, target NPC index 684 or trigger it, `!cs 155`.
  - Route B (modes 3 and 6): `!zone 80`, trigger NPC index 684, `!cs 175 80 72`. Wait for the scene with no Enter for 60 s. Record the block that plays in each client.
  - Expected: mode 3 shots follow the caster position with the target basis. Mode 6 aims between locators. Kuluu draws them from a fixed world frame.
- Mode 2: zone 230 event 955 (Amaura), `!zone 230`, `!pos -84.4 -6.9 91.1`, target Amaura, `!cs 955 649992904 0 0 0 156286100 19935 0 4`. Camera k020.
- LSB has no WotG start for 155 or 175 in these zones, so all of the above are GM only.
- Capture: video of the full event, shot cuts by index. Source: `docs/effects-cutscene-trigger-map-static-research-20261202.md`, `docs/effects-cutscene-remainder-paired-observations-20261202.json`.
- Restore: position only.

## Title screen loop (kuluu-next-dwfc.5.9)

- Static: `ROM/0/23.DAT` routine `loop` holds a 0xAF random block (members gated on expansion masks 1, 2 and 3). The reference picks one member per pass. Kuluu runs all members.
- Route: no server state and no character. Launch with no character so neither client signs in: `python3 scripts/run-reference.py --accept-agreement` and `python3 scripts/run-client.py --graphics-profile saved` (with `FFXI_KEY_DRIVE=<port> KULUU_UNFOCUSED_CONTINUOUS=1`). Then run `python3 scripts/title_idle_capture.py --ref-port P --ref-pid N --kuluu-port Q --kuluu-pid M --out artifacts/<dir> --seconds 180 --fps 4`.
- Expected: several loops (3 minutes or more). Record the clip order per pass. Record the expansion mask (`0x10457B44`) and the Kuluu install mask.
- Open work after capture: identify each clip (`mov*`, `ex*`) from the frames.
- Restore: close both clients.
- Lock: none.
