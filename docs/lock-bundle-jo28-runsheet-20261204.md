# Lock hold run sheet: 0x075 objective HUD, Domain Invasion text, Master Level 0x061 and Odyssey fixtures (bundle kuluu-next-jo28)

Author: survey-runsheet-w23, 2026-12-04. File-only preparation. Nothing here was run. No client, lease or lock was used.
Every result carries the label `synthetic provider (not LSB-produced behaviour)`.
Pins: reference `4cb22de1` (baseline profile), game `30261102_0`, lock server image `3177d4f6` (LSB `73e01519`).
Scorer: the coordinator. Do not edit the scorecard or the gap file. Write results to `docs/lock-bundle-jo28-paired-observations-<date>.json` and comment on each Bead below.
Shared steps come from the [mixed2 run sheet](lock-bundle-mixed2-runsheet-20261203.md): its section 3 (before the hold), section 4 (GM lines G01 to G35) and section 9 (after the hold).
Only the differences are written here. Lock bundle: `kuluu-next-jo28`.

## 0. Summary

| Item | Value |
| --- | --- |
| Open census gaps that name this bundle | 4 (section 1) |
| Legs | J1 Master Levels party-of-two highlight, J2 Rabao amplifier line, J3 Domain Invasion text (zone 289), J4 0x075 re-check only if Kuluu changed |
| Hold length | about 75 min plus 15 min optional. Request `--ttl 3h` |
| Local-server route | Preferred. Use `local any lock acquire` (section 2). Use the mini's `lock acquire` only when no host has a free paired slot |
| Not producible | Otherworldly Vortex box (gap 397 is scored; the 5005 event never starts in either client, see the bundle note of 2026-12-03). Do not retry it |
| Missing prerequisites | None blocks a leg. One Kuluu defect lowers J2's value (section 6) |

## 1. Members and open census gaps

Gap indices (0-based in `docs/feature-census-gaps.json`, at 2026-12-04). Re-derive by text if the file moved.

| Idx | Census scenario text (exact) | State today | Leg |
| --- | --- | --- | --- |
| 399 | Odyssey: qualify for the next enhanced amplifier after three consecutive reinforcement-point battles | partial; alias claim rests on static research; one paired sample needed | J2 |
| 474 | Domain Invasion elvorseal admission, Unity notices, battle phases and Domain Points | partial; text lines matched (a0a0-w2); fence posts differ under `kuluu-next-ucg3.20.1` | J3 (fence only, optional) |
| 860 | Status > Master Levels: highlight-0x061 variant with a party of two, focused row checked per frame | open; residual of 5ef9-w1 (cursor drift, one character per side) | J1 |

Gap 397 (Mog Segment award, currency half) and gap 242 (0x075 gauges) are scored. Do not repeat them.

| Member Bead | Role |
| --- | --- |
| `kuluu-next-f6s0.27.2.22` | Master Level fixtures. Leg J1 |
| `kuluu-next-f6s0.27.10` | Odyssey amplifier. Leg J2 |
| `kuluu-next-f6s0.27.16.2` | Domain Invasion paired trial. Leg J3 |
| `kuluu-next-jo28.1` | Bug: Kuluu drops the item name in the Gaol line. J2 re-trial scores it |
| `kuluu-next-ucg3.20.1` | Needs-fix owner for the 0x075 objective HUD and fence posts. J3 and J4 re-checks |

## 2. Commands (local server)

Take no lease or lock until the build and the credentials step are ready. Stop on `held by`.

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `uptime` (load under 6); `python3 scripts/cargo.py build`.
2. `python3 scripts/lease.py acquire --pool pair`; lease two ports (reference control, key drive).
3. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 3h --note jo28`. It prints slot N and client ports. Use `local N` below. Record `local server` and the host in the evidence.
4. Gap 860 needs two characters per side. Create or reuse four characters on the private copy (two per client) with `local N creds` and `local N place`. Both pairs must be in one party.
5. Staging with all clients offline. Level 99 main job is needed for J1: `python3 scripts/synthetic_provider.py local N sql "UPDATE char_stats SET mlvl=99 WHERE charid IN (<ids>)"`. Save the pre-image first with `SELECT charid,mlvl,slvl FROM char_stats WHERE charid IN (<ids>)` to `artifacts/<actor>/jo28/stats-before.txt` (an output of this run, not in the repo yet).
6. `python3 scripts/synthetic_provider.py local N place <char> rabao-segment-exchange-2001` for the J2 pair. Restart the map once: `docker compose -p xi-local-N restart map` (check the project name with `local lock status`). Look for `Cannot open file` in the map log.
7. `python3 scripts/synthetic_provider.py local N creds <login>.json build/synthetic-provider/creds/<role>.json` for each character.
8. Launch (mixed2 section 3 step 8 with the fixes listed under "Fixture corrections"): reference `scripts/run-reference.py --reference-profile baseline --reference-root reference/xi-on-anything --accept-agreement ...`; Kuluu `scripts/run-client.py --menu-profile baseline --graphics-profile saved ...` without `--server`. Set `FFXI_AGENT_LISTEN=/tmp/<actor>.sock` and `FFXI_KEY_DRIVE=127.0.0.1:<port>`.
9. Print a line: `python3 scripts/synthetic_provider.py local N inject-command <fixture> [--delay 3]`. Fill live ids with `local N render`.
10. End: `local N lock release` (resets the database). Release the leases.

## 3. Fixture and overlay prerequisites

| Fixture id | In registry | Overlay or packet file | Exists |
| --- | --- | --- | --- |
| `std-message-324-master-level-sync` | yes | packet fixture | yes |
| `master-level-unlocked-0x061` | yes | packet fixture | yes |
| `master-level-locked-0x061` | yes | packet fixture | yes |
| `master-level-highlight-0x061` | yes | packet fixture | yes |
| `rabao-segment-exchange-2001` | yes | event overlay, actor 17789079 | yes |
| `odyssey-gaol-amplifier-line-7259` | yes | GM-command recipe (SQL overlay_id on row 12900) | yes |
| `di-fence-blue-naga`, `di-fence-clear` | yes | packet fixtures | yes |
| `di-participating-7772`, `di-elvorseal-receive-7607`, `di-elvorseal-fade-7607`, `di-evaluation-7767`, `di-critical-mass-7786` | yes | text fixtures | yes |
| `unity-tabulation-begin-7041` | yes | text fixture | yes |
| `objective-rows-ffff`, `objective-help-behemoth`, `objective-help-close`, `objective-clear-empty` | yes | packet fixtures | yes |

Harness tools that exist: `scripts/synthetic_provider.py` (local, place, sql, inject-command, render, creds), `scripts/capture_windows.py`, key drive and agent socket.
Missing tool: none. Gap 860 depends on a party of two per side. If four characters cannot be staged, record `unpaired (blocked: one character per side)` and do not score.

## 4. GM lines used (all under 130 bytes, 3 s apart)

Ids G01 and G21 to G24 are from mixed2 section 4. New ones here:

| Id | Line | Bytes | Use |
| --- | --- | --- | --- |
| G01 | `!setplayerlevel 99` | 18 | Level 99 on each character in J1 |
| J-1 | `!zone 247` | 9 | Rabao |
| J-2 | `!pos 3 8 117.5 247` | 18 | Pilgrim Moogle pose; send a second in-zone `!pos` after the zone |
| J-3 | `!instance 12900` | 15 | Doomvoid instance in zone 129 (instanced; 298 and 279 are not and crash the map) |
| J-4 | `!exec player:messageSpecial(7259, 6608, 0)` | 44 | Gaol line, Choice1 0 |
| J-5 | `!exec player:messageSpecial(7259, 6608, 1)` | 44 | Gaol line, Choice1 1 |
| G22 | `!zone 289` | 9 | Escha Ru'Aun |
| G23 | `!pos 0 -43.775 -238 289` | 23 | Escha pose; repeat once |
| G24 | `!naga` | 5 | Naga scene (J3) |

J2 staging (offline, before launch, after step 6 of section 2): `python3 scripts/synthetic_provider.py local N sql "UPDATE instance_list SET overlay_id=1025 WHERE instanceid=12900"`, then restart the map. Save the pre-image (`overlay_id` NULL) in `stats-before.txt`; `local N lock release` resets it. Send J-3 only after J-2; with no `!zone` first. If the map log shows `Invalid zone for instanceid`, stop and report blocked. Fixture `odyssey-gaol-amplifier-line-7259` is now a GM-command recipe, not a packet.

Packet lines come from `inject-command` and are `!inject synthetic/<name>.bin` plus the character name (under 60 bytes).

## 5. Ordered legs

Clients stay logged in across J1 and J2. Order puts packet-only work first and the zone change last.

### J1 Status > Master Levels, party of two (gap 860)

| Step | Both clients, same order | Capture |
| --- | --- | --- |
| 1 | G01 on both characters; form a party of two per side | party list screenshot |
| 2 | Inject `std-message-324-master-level-sync`, then `master-level-locked-0x061`. Open Status > Master Levels | screenshot |
| 3 | Inject `master-level-highlight-0x061`; reopen the window; key-drive down once; screenshot per key press (cursor drift was the failure in 5ef9-w1, so read the focused row every frame with `world_input` or the control-port status) | frames |
| 4 | Inject `master-level-unlocked-0x061`; reopen | screenshot |

Score: gap 860. Cleanup: inject `master-level-locked-0x061`, disband.

### J2 Rabao Pilgrim Moogle, amplifier line (gap 399)

| Step | Both clients | Capture |
| --- | --- | --- |
| 1 | J-1, J-2, J-2 again | pose check |
| 2 | Talk to the Moogle (events 2000 to 2010); open the amplifier menu (items 12208, 12239); read the Gaol sub-menu line | screenshot per page; compare with `kuluu-next-jo28.1` (Kuluu drops the item name) |
| 3 | Run the repaired Gaol route (section 4, lines J-3 to J-5); read the chat line | chat log |

Score: gap 399 (one paired sample of the qualification message). The item-name loss is already known; step 2 re-trials it only after `kuluu-next-jo28.1` is fixed.

### J3 Domain Invasion fence only (gap 474, optional)

Run only if Kuluu changed under `kuluu-next-ucg3.20.1`. G22, G23, G23, G24; inject `di-fence-blue-naga`; screenshot the area; then the text fixtures 3 s apart (`di-participating-7772`, `di-elvorseal-receive-7607`, `di-elvorseal-fade-7607`, `di-evaluation-7767`, `di-critical-mass-7786`, `unity-tabulation-begin-7041`). Cleanup: `di-fence-clear`.

### J4 0x075 objective HUD (re-check, optional)

`objective-rows-ffff`, `objective-help-behemoth`, `objective-help-close`, `objective-clear-empty`, one screenshot each, only after `kuluu-next-ucg3.20.1` closes.

## 6. Evidence files

`docs/lock-bundle-jo28-paired-observations-<date>.json` (observations, settings, SHA-256 of `target/debug/kuluu`, server slot). Screenshots and logs under `artifacts/<actor>/jo28/` (named `ref-J1-s3-f<N>.png`, `kul-J1-s3-f<N>.png`, `chat-J2.json`). Comment on each Bead in section 1.
Settings: baseline profile, 1280x720, no texture pack or overlay, Isolated Minimum graphics at 30 FPS unless a row says saved graphics.

## 7. Handoff

No new Bead was needed. Prerequisite risks: four-character party (J1 step 1), recorded under `kuluu-next-f6s0.27.2.22`. The Otherworldly Vortex box (event 5005 never starts) is not producible and is not in any `needs`.
