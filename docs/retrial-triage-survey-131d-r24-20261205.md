# Re-trial triage, survey-131d-r24, 2026-12-05

Author: survey-131d-r24. File-only pass. No client, server, lease or lock was used. Nothing here was run.
Input: `python3 scripts/parity_scorecard.py --check-beads` (the `--check-census --summary` line "re-trial queue 3; landed awaiting a Kuluu check" counts rows and Beads; the lists print only with `--check-beads`).
The count moved from 54 to 55 Beads while this was written. Hub main at `104537ec`; every landing commit below is an ancestor of `origin/kuluu-main`.
Method rules: [bead-cycle re-trial pass](../.agents/skills/bead-cycle/SKILL.md#re-trial-pass), [verify](../.agents/skills/verify/SKILL.md), [trial driving](../.agents/skills/verify/references/trial-driving.md). Older plan with the same inputs: [retrial-plan-20261203.md](retrial-plan-20261203.md), [retrial-runsheets-20261204-survey-0a90-w11.md](retrial-runsheets-20261204-survey-0a90-w11.md).

## What the 57 is

- Re-trial queue: 3 rows whose owning Bead is closed. `kuluu-next-yxn4.82` (audio, 1 row) and `kuluu-next-bobe` (hud 1, nameplate 1).
- Landed awaiting a Kuluu check: 55 Beads, open or in_progress, cited by a commit from the last 30 days that changed more than record files.
  14 of them own 40 unsettled rows. 41 own none.
- "Landed" is weaker than it sounds. The citing commit is often a scoring, fixture or research commit, not an implementation.
  Of the 14 row-owning Beads, 7 have landed Kuluu code that the row covers, 2 have code that covers only part of the row, and 5 have no covering code (see the table).
- Rows triaged: 43 (40 + 3). Rows checkable now: 11 (groups K1 to K5, P1). Rows that wait on code, an observation or a harness: 32.

## Golden steps that exist

`docs/trial-goldens/` holds 3 goldens, all reference-only values. A Kuluu-only check runs `pair_drive.py golden NAME` with only Kuluu attached.

| Golden | Paths | Kuluu-checkable | Owner row |
|---|---|---|---|
| `floorless-hold-gustaberg-106` | `player.position.{x,y,z}` vs `published_self_pose.pos.*`, `zone.id` (tol 0.1) | Yes | 9wsn world-render row |
| `log-window-mode-menu` | `menu` = `logwindo` | No: Kuluu `pair_state` has no `menu` for the log window (reports `input_mode` `passive_cursor`) | 0v2r (rows already matched) |
| `log-window-fullscreen-menu` | `menu` = `fulllog` | No, same cause | 0v2r (rows already matched) |

No golden exists for any other row. Beads `kuluu-next-o90v` (state exposes only player and zone), `kuluu-next-j48h` (Kuluu key-drive `entities`, `chat_log`, `config`) and `kuluu-next-0bcz` (reference readback) are open and block golden steps for chat lines, actors and filters.
Other Kuluu-only checks compare against a recorded observation file by hand. They record Kuluu values and score nothing alone.

## Row-owning Beads: landed or not

| Bead | Rows | Covering Kuluu code on hub | Last paired result after landing | Class |
|---|---|---|---|---|
| `kuluu-next-9wsn` | 1 world-render | `7c3a7936`, `42ecd439`, `8ca41c7c` (the last two after the w9 trial) | w9 (build before `42ecd439`) differed | K1 |
| `kuluu-next-vtci` | 5 | `fe461031`, `e7754f23`, `b81e90b1` | w9 2026-12-05: prompt, Escape, Shut Down matched | K2 |
| `kuluu-next-0x8c.4` | 1 content | `8e8ec020` (duration text), `c5ff0af3` (mode 209 colour) | none after landing | K3 |
| `kuluu-next-bobe` (closed) | 2 | `e7ae4e28` (header T1 to T6, T8 to T11 matched) | local-server cases split to `kuluu-next-f17e` | K4 |
| `kuluu-next-f6s0.22.9` | 2 items | `e4a24989` | none; reference frame absent | P1 |
| `kuluu-next-0v2r` | 5 chat | `ac763d7f`, `d67500d3` (Log Window, full log; no Link menu, no speaker panel) | 6b9ad868 matched the Log Window, full log and scroll rows | Hold or P2 |
| `kuluu-next-yxn4.82` (closed) | 1 audio | `2ebbff05` (event menus only, not the Orchestrion) | Kuluu cannot place an Orchestrion | Hold |
| `kuluu-next-dwfc.2.5` | 12 craft | None. `FINISH_SECS` is still 3.25 in `kuluu-session/src/fishing.rs`. The citing commits are scoring commits | Every race differs | Hold |
| `kuluu-next-fljh` | 6 config | `fce35a5d`; `chat_filter.rs` untouched since | Re-trials 2026-12-03 and 12-04 still differ | Hold |
| `kuluu-next-vxne.4` | 1 config | `274d8735`, `889198d5` | 2026-12-02 still differs (vxne.4.4) | Hold |
| `kuluu-next-vxne.6` | 1 config | `342ff4f2`, `6752e5d7` | 2026-12-02 still differs (no consumer) | Hold |
| `kuluu-next-zm81.6` | 1 audio | `6b7fbbcc`, `31f66651` | 2026-12-02 gain still differs | Hold |
| `kuluu-next-0cy.9` | 1 movement | `505a8fd2` (2026-11-17) | 2026-12-02 rest heading still differs | Hold |
| `kuluu-next-f6s0.21.4` | 2 quests-roe | None. Commits are fixtures and records. Kuluu Quests row opens no window | n/a | Hold |
| `kuluu-next-f6s0.27.17.4` | 1 npc | None. `bdece5c7` changes fixture Lua only | n/a | Hold |
| `kuluu-next-f6s0.27.22.2` | 1 content | None. `efcd3ee7` adds server overlays only | n/a | Hold |

## Kuluu-only check batches (one launch per fixture)

Every group starts with the shared setup below. Score a row only after the check; a Kuluu-only run moves a row to matched only when its recorded reference half covers the same scenario, pin (4cb22de), game (30261102_0) and settings.

### Shared setup

```
python3 scripts/hub_push.py --sync
python3 scripts/cargo.py build            # binary target/debug/kuluu; record `git rev-parse HEAD` and its sha256
git merge-base --is-ancestor <landing-commit> HEAD && echo ok
BEADS_ACTOR=<actor> python3 scripts/host_capacity.py reserve --actor <actor> --pair   # exit 75 means queue
BEADS_ACTOR=<actor> python3 scripts/lease.py acquire retrial:<family>
BEADS_ACTOR=<actor> python3 scripts/lease.py acquire --pool pair --note <bead> --ttl 30m
```

Empty pair pool: `python3 scripts/provision_trial_pair.py --pairs 1` (authorised in memory). Local-server groups also take `python3 scripts/synthetic_provider.py local any lock acquire`; note slot N, and release with `local N lock release`.
Kuluu launch (one client per agent socket; scratch under `build/survey-131d-r24/`):

```
export FFXI_AGENT_LISTEN=build/survey-131d-r24/k.sock FFXI_KEY_DRIVE=<port>
python3 scripts/run-client.py --credentials <pair creds> --character <name> --menu-profile baseline --graphics-profile minimal-ui
P="python3 scripts/pair_drive.py --agent $FFXI_AGENT_LISTEN --key-drive $FFXI_KEY_DRIVE"
```

Local slot: add `--server-ports 59431,59430,59001,59002`. Wait 30 s after zone-in before reading chat (marker-save spam, `kuluu-next-njzd`).
Cleanup: `/shutdown`, end only your PIDs, release leases, `host_capacity.py release --actor <actor>`.

### K1. Floorless hold, North Gustaberg (kuluu-next-9wsn, 1 row)

Server: shared xi-trial. Character with GM level 1 or more. Kuluu only; the golden holds the reference values.
Row: world-render "North Gustaberg kt river line pose (-290 102 380 106): the player holds server y over empty space".
Precondition: the build includes `8ca41c7c` and `42ecd439` (the w9 build predates both).

```
$P chat '!pos -290 102 380 106' --side kuluu
$P wait 'zone.id==106' --timeout 60 --side kuluu
sleep 30
$P golden floorless-hold-gustaberg-106 --require-match          # idle, expect y 102 within 0.1
$P key numpad8 --hold 1.0 --side kuluu
$P golden floorless-hold-gustaberg-106 --require-match          # after a 1.0 s walk hold: x, y unchanged
$P capture --out build/survey-131d-r24/k1 --name k1 --side kuluu
```

Exit 6 means a difference. Camera check (eye within 0.2 yalm of the reference, 62 yalm before the fix) uses `scripts/camera_view.py` against the figures in `docs/residual-routes-paired-w82-20261203.json` pose U1. Matched only if golden passes at idle and after the walk and the eye matches.

### K2. Root menu Log Out, Shut Down and /logout (kuluu-next-vtci, 5 rows)

Server: shared xi-trial. Character at GM level 0 (a GM logs out at once; w9 reset gmlevel to 0 offline and restored 5 afterwards). Zone 230, then the Mog House for the last row. Reference halves are recorded: `docs/floorless-and-session-exit-paired-observations-implement-ec11-w9-20261205.json` (`vtci_session_exit`), `artifacts/parity-survey-61fc/g6/notes.md` (absent from this checkout, so the engaged row needs a fresh reference run), `docs/orchestrion-visitor-mh-logout-paired-observations-20261202.json` case B2.

| Row | Kuluu steps | Expected from the record | Action |
|---|---|---|---|
| root-menu: Log Out confirm prompt | Open Commands 2/2, Log Out. Read the help line, press Left then Escape | Help 'Quit FINAL FANTASY XI and return to title screen.' prompt 'Log out?' default No, Escape returns to Commands 2/2 | Re-check after `b81e90b1`; score matched if the help line matches |
| session: Shut Down Yes | Shut Down, Left to Yes, Enter, watch 40 s | Countdown 20, 15, 10, 5 s with the menu open, exit about 37 s after Yes | w9 already records matched (about 36 s). Score from the existing record |
| session: /logout countdown lines and kneel | `/logout` at rest, read chat, capture colour | Text and 5 s cadence match; reference lines are pale yellow | Stays different until `kuluu-next-yxn4.47` (white vs pale yellow) lands; confirm '/logout: requested' no longer prints |
| session: /logout refused while engaged | Engage a Lv150 mob (godmode on the mob side, `!exec` spawn), type `/logout` | Reference does nothing and prints nothing; stays in game | Needs a fresh reference run (g6 notes absent). Kuluu code comment at `slash_commands.rs:2775` says it refuses; check it |
| mog-house: host /logout | `!pos` into the Mog House, `/logout` | Reference prints no chat text or countdown; session ends in 3 to 5 s | Kuluu-only against case B2 |

Commands, one script per row (JSON-line steps, `$P script file.jsonl`):

```
{"do":"key","keys":["numpad-"],"side":"kuluu"}   # Commands; page 2 with the root-menu page flip keys (key_drive minus/equal, 62b3c9f9)
{"do":"menu-goto"}  # use: $P menu-goto "Log Out" --side kuluu
{"do":"key","keys":["enter"]}
{"do":"capture","name":"logout-prompt","out":"build/survey-131d-r24/k2","expect_change":true}
{"do":"key","keys":["escape"]}
{"do":"wait","expr":"input_mode!=chat","timeout":5}
```

Do not hold a GM character. Chat read needs `chat[i]` paths, which fail on Kuluu until `kuluu-next-j48h` lands, so read the log from a capture.

### K3. Time-left duration text (kuluu-next-0x8c.4, 1 row)

Server: local lock slot (synthetic provider), or xi-trial with a GM line if the packet route works there. The reference record is controlled: s2c 0x029 basic message 202 with seconds 59 and 3661 printed 'Time left: (0:00:59)' and '(1:01:01)' at log mode 209 (`docs/time-left-message-observations.json`). Kuluu already printed '(1:01:01)' at mode 209 before the colour fix.
Row: content "Battlefield forced time-up: time-left duration text". The row names a battlefield trial (reference 0:00:30 and 0:00:10, Kuluu empty). The controlled injection checks the formatter only.

```
python3 scripts/synthetic_provider.py local N render <message-202 fixture> --set ...   # see `synthetic_provider.py inject-command --help` for the packet fixture
$P chat '<printed !inject line>' --side kuluu
$P capture --out build/survey-131d-r24/k3 --name msg202 --side kuluu
```

Matched only if the controlled line matches (text and purple mode 209) and a solo forced battlefield time-up on Kuluu prints a non-empty duration. If the time-up leg needs the reference to re-anchor timing, keep the row different and record that.

### K4. Target header and plate markers, local lock server (kuluu-next-bobe, 2 rows)

Server: local lock slot with bundle ak76 (`docs/lock-bundle-ak76-plate-bi-runsheet-20261204-w59.md`, `docs/gap-731-header-icon-runsheet-20261203.md` T1 to T11). Open owner: `kuluu-next-f17e` (alleg6 bi0/5/7 header and plate, alleg2 plus seeking D3, T7, despawn clear).
Rows: hud "Conflict: Target window header icon for remote BallistaInfo 0-7"; nameplate "Conflict: remote plate with seeking flag under allegiance 2".
Reference halves exist: `docs/lock-bundle-mixed2-paired-observations-20261203-w34.json`, `docs/lock-bundle-ak76-plate-bi-paired-observations-20261204-w59.json`. The reference draws the red banner for BallistaInfo 1, the seeking capsule as secondary and a red name.
Kuluu steps: follow the w59 runsheet legs for bi0 to bi7 and alleg2 plus seeking; capture target header and plate per leg.
Do not score before the shared resolver outranks seeking with the team marker (the nameplate row says it is needs-fix D3). Check whether f17e landed; if not, record the run as a smoke check only.

### K5. Orchestrion song list window (kuluu-next-yxn4.82, closed, 1 audio row)

Not checkable. Kuluu has no Orchestrion placement UI (`kuluu-next-zm81.34`). The row's own text says so. See Blockers.

## Paired re-trial batches

### P1. Equipment ammo stack count (kuluu-next-f6s0.22.9, 2 items rows, build includes `e4a24989`)

Server: shared xi-trial, one pair (reference plus Kuluu). The cited reference frame `artifacts/parity-survey-61fc/w2/pairs/c-gun-equip.png` is absent, so the reference half needs a fresh capture. Fixture: `!additem <ranged ammo> 96`, equip it to Ammo, fire one ranged attack so the count reads 96 then 95. Rows: 'ammo stack count on the Ammo slot (96 then 95)' and 'item list: stack counts before stackable rows'.

```
export XI_CONTROL_PORT=<ref port>
P2="python3 scripts/pair_drive.py --ref-port $XI_CONTROL_PORT --agent $FFXI_AGENT_LISTEN --key-drive $FFXI_KEY_DRIVE"
$P2 chat '!additem <ammo id> 96'
$P2 key numpad- ; $P2 menu-goto Equipment --mirror-ref        # equipment screen, Ammo slot highlighted
$P2 capture --out build/survey-131d-r24/p1 --name ammo96 --expect-change
$P2 chat '/shoot <t>' ; $P2 wait 'player.status==0' --timeout 30
$P2 capture --out build/survey-131d-r24/p1 --name ammo95 --expect-change
$P2 key enter                                                   # open the item list for Ammo
$P2 capture --out build/survey-131d-r24/p1 --name ammolist --expect-change
```

Use `reserve --pair`. Score both rows on the frames (count position, number format, list stack prefix).

### P2. Log Window tab strip and filters (kuluu-next-0v2r, 3 of 5 rows)

Rows: 'tab strip switches between channel views', 'each channel tab filters the log...', 'Window 2 untouched default Resize Time'.
Not runnable yet. The tab filtering is unobserved in the reference (`kuluu-next-0v2r.1`, open since 2026-11-29), and the Resize Time row needs a fresh-launch read before and after an edit. Launch order when ready: two characters on xi-trial (speaker and observer), capture each tab with the reference, then repeat on Kuluu. The other 2 rows (Link menu, speaker panel) have no Kuluu code. See Blockers.

## Held rows and blockers (no check is useful)

| Bead | Rows | Blocker | Needs |
|---|---|---|---|
| `dwfc.2.5` | 12 craft | `FINISH_SECS = 3.25` and the 1.2 s early warning are unchanged. Citing commits (`ee3675b2`, `11e7b6e1`, `37ef92e0`, ...) are scoring commits. A paired run repeats the recorded differences | Implement, then run `docs/fishing-release-delay-runsheet-survey-131d-r23-20261205.md` Leg B. Kuluu forced results also wait on `f6s0.29.20` |
| `fljh` | 6 config | Last change `fce35a5d`; the 2026-12-04 re-trial found no commit since. Chat filter consumers sit in `kuluu-next-1yjl.20` (in_progress) | `1yjl.20` landing, then Runsheet `docs/config-chat-filters-1yjl20-runsheet-survey-131d-r22-20261205.md` |
| `0v2r` | 2 (Link menu, speaker panel) | No Kuluu code: Enter on a player line does nothing; no pinned Tell row | Implement; goldens `log-window-*-menu` also need a Kuluu `menu` path (`kuluu-next-o90v`) |
| `f6s0.21.4` | 2 quests-roe | Kuluu Quests row shows 'This command is not available yet.' and sends no c2s 0x10D | Implement the Quests window |
| `f6s0.27.17.4` | 1 npc | Kuluu clears the extension work table per event. Only the fixture changed (`bdece5c7`) | Implement (`ffxi-event/src/vm.rs` has another session's uncommitted edits; check ownership first) |
| `f6s0.27.22.2` | 1 content | Kuluu prints the clear-time lines at say; reference uses modes 151 and 190 | Implement |
| `vxne.4` | 1 | Reference removes the target effect with All effects and You to monster ON; Kuluu keeps it (vxne.4.4) | Fix |
| `vxne.6` | 1 | Clipping Plane has no visible effect; Character Models Displayed has no consumer | Fix |
| `zm81.6` | 1 | Level-up cue gain differs from the reference by up to 4 dB | Fix gain (zm81.23 landed a pan term; gain is open) |
| `0cy.9` | 1 | Reference rests holding the slid heading (-49.5); Kuluu relaxes to -38.8 | Fix |
| `yxn4.82` | 1 audio | Orchestrion cannot be placed in Kuluu (`zm81.34`) and the 3-row window fix covers event menus only | `zm81.34`, then Kuluu-only against `docs/orchestrion-song-paging-paired-observations-20261203.json` |

## The 41 Beads that own no unsettled row

None needs a row-scoring check. Group by what a check would be.

- Kuluu code landed, smoke check only, fold into the nearest launch above (10): `7m8.9`, `7m8.9.17`, `f6s0.18.11.8.2.1`, `f6s0.18.11.8.5`, `f6s0.19`, `fk50.68`, `t9qt.12`, `zdd.32.17`, `zm81.23`, `4kep` (motion playback report; also a harness). Run: launch Kuluu on xi-trial, open Equipment and the Commands menu, take one `capture`, and confirm no error in the agent log. The HUD ones (`7m8.9`, `t9qt.12`) fit K2; `7m8.9.17` (fishing eligibility) fits a Selbina `/fish` once; the event ones (`18.11.8.*`) fit any event on the lock slot; `fk50.68` needs a particle trial (`kuluu-next-fk50.68` row-less).
- Harness and tooling, nothing to check on Kuluu (15): `0bcz`, `3dac`, `9ko5`, `dwfc.2.9`, `e4n2`, `f6s0.66`, `gqop`, `nokr`, `o90v`, `osxd`, `q8gx`, `vxne.48`, `xjqd`, `z2vt`, `zu1w`. Close or keep open by their own acceptance. They do not count as re-trial work.
- Fixture, provider, build and research Beads whose landing commit is overlays or records (16, `p4j0` is the Windows Cargo lock build task): `43ya`, `f6s0.24.21`, `f6s0.27.10`, `f6s0.27.41.1`, `f6s0.27.61.1`, `f6s0.27.69.2`, `f6s0.27.80`, `f6s0.28.14.1`, `f6s0.28.18`, `fczk`, `rvly.35`, `sgqb`, `tbel.17`, `w7m7`, `wn9a`, `p4j0`. They run as survey legs from their own runsheets in `docs/lock-bundle-*-runsheet-*.md`, not as Kuluu checks.
  Open fixture blockers: `tbel.17` (third bazaar client), `rvly.35` (map markers 0x072/0x112), `sgqb` (time and weather gates).

## Counts

| Group | Beads | Rows | Server |
|---|---|---|---|
| K1 floorless hold | 1 | 1 | xi-trial, Kuluu only, golden |
| K2 session exit | 1 | 5 (1 scores from the w9 record, 1 stays different on yxn4.47) | xi-trial, GM level 0 |
| K3 time-left text | 1 | 1 | local slot |
| K4 target and plate markers | 1 (closed) | 2 | local slot, ak76 |
| K5 Orchestrion | 1 (closed) | 1 | blocked (zm81.34) |
| P1 equipment ammo | 1 | 2 | xi-trial pair |
| P2 log tabs | 1 | 3 | blocked (0v2r.1) |
| Held for code | 10 | 28 | none |
| No row | 41 | 0 | none |

Rows checkable now: K1 1, K2 5, K3 1, K4 2, P1 2 = 11. Rows blocked: K5 1, P2 3, held 28 = 32. Total 43.
Suggested launch order: K1 and K2 on one xi-trial pair (same server, one pair lease, two launches), then K3 and K4 on one local slot, then P1 on a pair.
