# Re-trial runsheet for landed Beads (survey-67d9-rt01, 2026-12-06)

Hands-off: steps marked (focus) hold `focus:<host>`; the menu bar shows HANDS OFF.

Checked runsheet. Tick each box when done. Source: `python3 scripts/next_batch.py --mode implement` section "Landed, awaiting a Kuluu check" and `python3 scripts/parity_scorecard.py --check-beads` at HEAD 2b5b8673.
No game process was started to write this file.

## Evidence check (re-trial step 1)

No existing paired capture covers the landed behavior of the three runnable groups.
Each cited Kuluu capture ran on a build that does not contain the landing commit (checked with `git merge-base --is-ancestor`):

- dwfc.4.17: landing 7cef3407; last Kuluu run a0994672 (2026-12-06 03:51) does not contain it.
- f6s0.27.27.1: landing 07cfdf55; last Kuluu run 07767cb8 does not contain it.
- dwfc.5.1.1: landing fc7b292f; the only Kuluu run is from 2026-12-02, before the fix.

The reference half can be reused for pin 4cb22de1, game 30261102_0, baseline profile, where the notes below say so.

Landed Beads that need no Kuluu capture (table at the end): the rows still open for them either were paired after the landing commit and still differ, or name behavior the landing commit does not touch. Re-running them cannot move a row. They need a code change first.

## Shared setup (all groups)

1. `python3 scripts/hub_push.py --sync`. Build one Kuluu binary at the then-HEAD with `python3 scripts/cargo.py build -p kuluu --features native-window`. Record `git rev-parse HEAD`, the binary SHA-256 and the ancestry of 7cef3407, 07cfdf55 and fc7b292f. One build serves groups A, B and C.
2. Startup smoke first. d958f633 reports a startup panic (bevy Update schedule cycle through the Vana'Bout removal systems) at 6ed0004c and f97f6b02. Launch the binary once and confirm it reaches the world before any pairing. If it panics, stop and report; every group is blocked and group D is the cause. Do not hide a panic by reverting another session's work.
3. `BEADS_ACTOR=<actor> python3 scripts/host_capacity.py reserve --actor <actor> --pair`. Exit 75 means queue, not failure. Shut clients down between groups.
4. Leases: `python3 scripts/lease.py acquire retrial:<family>` for the family scored (`world-render`, `content`). Re-read the family shard before scoring. Local-server groups need `python3 scripts/synthetic_provider.py local any lock acquire` and `local N lock release` at the end.
5. Drive both clients with `scripts/pair_drive.py`. Scratch to `build/<actor>/`. Write the evidence to `docs/<topic>-paired-observations-<date>.json` and score each row once, with `scripts/scorecard_store.py`, only on a paired result. A row that still differs gets its reason text updated and the Bead stays open or gets a follow-up.

## Lease state at writing (`python3 scripts/lease.py list`)

No `retrial:*` lease is held, so `retrial:world-render` and `retrial:content` are free.
Held and relevant: `local-server`, `account:jwnat1102`, `account:jwref1102`, `reference-port:54950`, `kuluu-keydrive-port:54951` by survey-67d9-p153 (about 1790 s left, w7r7). `account:sv5nat1114` and `account:sv5ref1114` by implement-7bb2-p1 (yxn4.7). `session:implement-7bb2`, `session:implement-462a`, `session:survey-131d`, `session:survey-67d9` are session leases.
A worker that needs a local slot or an account must acquire its own, alone, and stop on "held by" (lease gate).

## Rank order

Ranked by rows unlocked, then census gaps unblocked, with blocked groups last.

| Rank | Group | Family | Beads | Unsettled rows | Census gaps | Fixture | Reference relaunch |
|---|---|---|---|---|---|---|---|
| 1 | A | world-render (effects-particle) | dwfc.4.17 | 2 | 1 | promyvion-door-0g1-open-close-exec, local slot | n |
| 2 | B | world-render (solo-event-scene) | dwfc.5.1.1 | 1 | 1 (P1) | zone 80 `!cs 175 80 72` on xi-trial | y |
| 3 | C | content (unsupported-content-provider) | f6s0.27.27.1 | 1 | 1 | adoulin-nm-box-ceizak-5005, local slot | n |
| 4 | D | quests-roe | f6s0.21.4.4 (+ .4.3, .4.7 held) | 3 | 0 | Vana'Bout synthetic slots 43 and 44 | n (already recorded) |

Groups A to C each unlock fewer than four rows. Group D has the most rows but is blocked (below).
If one worker takes several groups, run B on xi-trial and A then C on local slots; A and C can share one local server only if the fixtures are staged one after the other.

---

## Group A: world-render, effects-particle (dwfc.4.17)

Lease `retrial:world-render`. One paired worker. Reference needed: n. Reference half is recorded: `docs/paired-door-dwfc417-impl-door2-w98-20261206.json` (pin 4cb22de1, game 30261102_0, baseline, runs r1 and r2).
Kuluu build must contain 7cef3407 (Door directories inherit zone effect meshes so Promyvion-Holla mar1 and mawa start on open).

- [ ] **kuluu-next-dwfc.4.17**, commit 7cef3407, census gap `world-render: Effect stop (0x2D) on a live generator or haze field`.
  - Rows (world-render, both `different`/needs-fix):
    1. `Promyvion - Holla door _0g1, GM !exec openDoor(20) (animation 8 then 9), camera facing the door: mar1 and mawa routine instances from the open routine and their 0x2D stop on clos`
    2. `Promyvion - Holla door _0g1, GM !exec openDoor(20) (animation 8 then 9), camera facing the door: open routine start time after the trigger`
  - Fixture: local synthetic-provider slot (not LSB-produced behaviour), `promyvion-door-0g1-open-close-exec`, zone 16 at (-279.97, 0.54, 274.0), door index 16843054 closed before each run. Two private accounts placed there.
  - Kuluu capture needed: new, with the landing commit. Kuluu chase camera yaw 0, pitch 0.15, distance 4, facing the door. Particle census every 0.33 s (`particle_census`, routines), frames at +1, 3, 6, 10, 15, 19, 21, 22, 23, 24, 26, 30 s. Two runs (r1, r2).
  - Ordered inputs: place both characters; one `!exec GetNPCByID(16843054):openDoor(20)` sent from the reference chat; t=0 at send return; the door closes itself after 20 s; sample until +30 s.
  - Expected (reference r1/r2): a second mar1 instance (nodes 2, live 3) from +0.63 s / +0.27 s, stopped at close (running 2 to 1 at about +21.1 s, live back to 1 at +22.24 s). mawa pair (nodes 3 then 4, live 1 to 3) from +1.98 s / +1.64 s, running 4 to 2 at +21.1 s, live 0 at +24.98 s. kra1 and krb1 stop already matched. Open routine start: +0.63 s and +0.27 s (Kuluu was +0.92 and +0.67 s).
  - Row 1 should move to matched if mar1 and mawa rows appear and stop on the same schedule. Row 2 is expected to stay different (the fix did not touch scheduling; decided needs-fix, Kuluu-side 0.3 to 0.4 s lag). Record the new lag; reopen or file a follow-up for row 2.
  - Reference relaunch: only if Kuluu timing lands within 0.1 s of the 0.5 s tolerance and the two stored reference runs are too few to decide. Then take two fresh reference runs under the same host load.
  - Census: closes the 0x2D stop gap if row 1 matches.

---

## Group B: world-render, solo-event-scene (dwfc.5.1.1)

Lease `retrial:world-render` (after A, or a second worker if the lease is free per family shard rules; they share the family). Reference needed: y for the framing gap, n for the stall row.
Kuluu build must contain fc7b292f (Start event actor contexts at speed 50 so zone 80 event 175 plays to its end).

- [ ] **kuluu-next-dwfc.5.1.1**, commit fc7b292f, census gap `world-render: Camera route attach mode 6 shot framing (e094, e098, e161) in zone 80 event 175`.
  - Row (world-render, `different`/needs-fix): `Southern San d'Oria [S] !cs 175 80 72: Kuluu stops cue and dialog output after the third Mayakov line (e040)`.
  - Fixture: stock LSB `xi-trial` (shared server), two leased characters, GM `!zone`, `!pos`, `!cs`, `!release`. Zone 80 Southern San d'Oria [S].
  - Ordered inputs: `!cs 175 80 72`; press Enter to advance each line (poll every 0.1 s, Enter paced, not held) for up to 150 s; read cue names, dialog lines, `cutscene_ended`. Capture with `capture_windows.py` at 30 fps for both clients. Release the event with `!release` at the end. (focus) Window grab or real input: wrap it with `python3 scripts/focus_cue.py hold --note <BEAD> -- <command>`.
  - Expected from the reference observation (`docs/solo-event-scene-paired-observations-20261202.json`, trial camera-175-stall): fade at about 6 s, then the Mayakov inn interior (doorway, stair, table shots), many lines, the scene ends and control returns. Kuluu before the fix: cues fo60, e050, fi60, e020, e030, e040 and three lines, then nothing for 150 s.
  - The stall row moves to matched when Kuluu reaches e094, e098 and e161 and sends `cutscene_ended`. The mode-6 framing gap also needs matching frames: the 2026-12-02 reference record holds only a prose description, so take a fresh timestamped reference capture of the same scene (reference relaunch y, pin 4cb22de1, baseline, game 30261102_0).
  - Open fixture risk: Kuluu framing may still differ (camera-155 and camera-955 are `different` for attach modes). If the stall is fixed but framing differs, score the stall row and file the framing difference under gap owner dwfc.5.1.
  - Census: unblocks the P1 gap on mode 6 shots.

---

## Group C: content, Adoulin Treasure Box (f6s0.27.27.1)

Lease `retrial:content`. Reference needed: n. Reference result recorded in `docs/adoulin-nm-box-survey-131d-w136-20261205.json` (pin 4cb22de, game 30261102_0, baseline): the box is gone in a frame 4 s after `!synadoulinbox off`. The frame is in `build/survey-131d-w136/fr_off/pair_ref.png` on the host that ran it and is untracked. If it is absent on the worker's host, take one fresh reference frame (this makes reference relaunch y, one scene only).
Kuluu build must contain 07cfdf55 (Hand child generators of dropped endless particles to the reaper on owner despawn). The cause is unconfirmed, so the fix may not clear the quad.

- [ ] **kuluu-next-f6s0.27.27.1**, commit 07cfdf55, census gap `content: Adoulin notorious monsters: reward-box eligibility, opening and expiry`.
  - Row (content, `different`/needs-fix): `Adoulin Treasure Box (Ceizak Battlegrounds 5005, model 969) removed with lid open: box disappears (synthetic provider)`.
  - Fixture: local synthetic-provider slot (not LSB-produced behaviour), `adoulin-nm-box-ceizak-5005`, `!synadoulinbox` model 969, box 17846757 (target index 485), Ceizak Battlegrounds. Delete item 1065 from both characters at cleanup.
  - Ordered inputs: Talk to the box (Enter on target) so the lid opens; about 1.5 to 2.4 s later `!synadoulinbox off` while the lid is open; capture at +1 s after Talk, +3 s and +15 s after the off.
  - Expected: no box and no pale translucent quad at 3 s and 15 s (reference draws nothing). Read the Kuluu agent socket for `entity_removed 17846757` and `event_ended`. Kuluu before the fix: `entity_removed` at 4.12 s, `event_ended` at 4.77 s, quad stays.
  - If a quad remains, dump `ParticleSimulator.generators` and the `Mesh3d` plus `FfxiParticleMaterial` entities at 3 s and 15 s (Bead next-check) and keep the row different.
  - The Talk-without-key row is already matched (zone text 7072). Do not repeat it.
  - Census: unblocks the expiry leg of the gap. The key-consumption and real notorious-monster eligibility legs stay retail-only.

---

## Group D: quests-roe, Vana'Bout (f6s0.21.4.4, f6s0.21.4.3): blocked, do not start

Reference needed: n (re-recorded 2026-12-06 by implement-7bb2-p2 in `docs/vanabout-detail-hold-paired-observations-20261206-7bb2-p2.json`).

- [ ] **kuluu-next-f6s0.21.4.4**, 3 rows (quests-roe): `Vana'Bout: fixed VBD row (Domain Invasion) opens no removal prompt`; `Vana'Bout slot 44 detail: completable row 2/1, Special Reward 30 plaudits, Remove objective Yes/No with cursor on Yes`; `Vana'Bout hold prompt: a 400 ms hold on Yes sends no c2s 0x10D and the gauge stays at 0 percent`.
  - Its own landed commit ade974b9 (list window keeps its place) is already paired and matched (f972574a). The three rows depend on kuluu-next-f6s0.21.4.7 (b590a4d8), which is in_progress by implement-7bb2: do not take it.
  - Kuluu half cannot start: startup panic at main HEAD (bevy Update schedule cycle). Kuluu also lacks the 0x10D encoder and uses a 1500 ms stand-in, so the hold row stays different even after startup is fixed.
  - Resume only after implement-7bb2 reports the schedule cycle fixed. Fixture then: local slot, synthetic provider slot 44 (2/1) and slot 43 (hold, id 0x0BAB), pin 4cb22de1, game 30261102_0. Expected: reference tap sends no c2s packet for holds of 0.3, 1.0 and 2.2 s; gauge fills in about 2.6 s; a full hold on slot 43 sends c2s 0x10D (8 bytes, objective id 0x0BAB); No returns to `Remove objective?` with cursor Yes.
- kuluu-next-f6s0.21.4.3 (0 rows, ce16fae3): Vana'Bout row enable and cursor after 0x111. Paired confirmation waits in f6s0.21.4.2. Fold into this group when it unblocks.

---

## Landed Beads that need no Kuluu capture now

| Bead | Rows | Commit | Why a new capture does not help |
|---|---|---|---|
| kuluu-next-fljh | 6 (config, all different) | fce35a5d | Paired after landing (survey-0a90-w13, 2026-12-04) and unchanged. `kuluu-render/src/chat_filter.rs` `battle_row_bit` still maps only log modes 20, 21, 25, 26, 28, 29, 32, 33. The 6 rows cover special actions (modes 52, 43, 65), others rows 36 to 41 and observer lines. They need a new consumer first. The self-rows row is already matched. |
| kuluu-next-0v2r | 2 (chat, different) | d67500d3 | Landed check 8ca3ea73 on the d67500d3 build re-confirmed the Log Window and full-screen rows matched. The two open rows are the held-Tell Speaker panel (unimplemented) and the untouched Window 2 Resize Time default (owner 0v2r.3, reference-defect isolation). |
| kuluu-next-dwfc.2.5 | 1 (craft, natural rod break 59, Hume M) | 8e213eca | The landing covers line break 60 and caught fish 58; 17 rows are matched after it. Row 59 is unmatched because Kuluu keeps the 3.25 s default (3.57 s against 5.07 s). It needs a 59 delay in `kuluu-session/src/fishing.rs` first. The provider gap f6s0.29.19 blocks the other results. |
| kuluu-next-vxne.4 | 1 (config, Effects relation toggles) | 889198d5 | Landed check 833e9c93 and recheck 7defa586: pages match. The remaining difference is the engaged You to monster target effect, owner kuluu-next-vxne.4.4. |
| kuluu-next-vxne.6 | 1 (config, Clipping Plane and Character Models consumer) | 6752e5d7 | Rechecked 2f8313ac and ef557058: slider matches, Clipping Plane and the models budget still differ (owners vxne.6.13, vxne.15). |
| kuluu-next-zm81.6 | 1 (audio, level-up mixer gain) | 6929a7fd | Re-tried after the landing (impl-lvl-w22, same-tick mirror): own cues match; the other character's se012094 still differs (-262 against -242, pan). Follow-up zm81.23 owns it. |

## Landed Beads with no unsettled scorecard row

No row to score, so no runsheet. Gaps named where the queue shows one.

| Bead | Commit | Note |
|---|---|---|
| kuluu-next-0v2r.1 | 914db0e1 | Tell and Linkshell 2 text; covered by chat rows already checked in 833e7e02. Channel selection controls are an observation task, not a landed check. |
| kuluu-next-fk50.95 | 5a6d2b84 | Opens census gap `world-render: Weather table 2 selection (fin1..dar1) per zone`. Fog split per draw class; needs a survey row and a draw-log pair (lock bundle 8nbt, fixture solo-field). Not a re-trial. |
| kuluu-next-fk50.68, zm81.23, vxne.15, f6s0.19, zdd.32.17, f6s0.18.11.8.2.1, f6s0.18.11.8.5, 7m8.9, 7m8.9.17, t9qt.12 | various | No scorecard row cites them. Closing and scoring wait for a Bead with a paired scenario in its design. |
| kuluu-next-yxn4.7, f6s0.21.4.7, f6s0.27.7.4, 0cy.17 | 45323124, b590a4d8, e09a2611, 3636deab | Held by implement-7bb2 or another live session. Skipped. |
