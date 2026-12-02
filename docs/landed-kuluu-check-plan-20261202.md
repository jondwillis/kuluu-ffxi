# Landed, awaiting a Kuluu check: plan (2026-12-02)

Worker: survey-e1c4-zz41. Planning only. No client launch, no source edit, no Bead change.
Input: `python3 scripts/parity_scorecard.py --check-beads` (36 open Beads, 9 with non-matched rows, 27 with 0 rows).
The "rows" count in that output is the count of non-matched rows whose `bead` is the id.
A Bead can own matched rows and still show 0.

Pin: reference `4cb22de`, game `30261102_0`, baseline profile. Main HEAD at planning time: `a92a5235`.
Every code commit below is an ancestor of `ca9ac92e`, which is an ancestor of HEAD.
One Kuluu build from current main covers all code commits.
Use main at or after `34e83ac5` so the typed-attack fix `44411c0a` is also in the build.

## Classes

- A: stored reference evidence covers the scenario. A Kuluu-only capture can score it.
- B: needs a live paired trial, or the evidence is missing or stale, or no Kuluu consumer exists yet.
- C: no non-matched row for the commit. Either the commit changed no observable behaviour, or it is an evidence, scoring, or harness commit. Proposed rows are listed where behaviour changed.

Result: A 1, B 10, C 25.

Earlier checks already cover part of this list.
`docs/landed-kuluu-retrial-observations-20261202.json` (survey-485f-w43, Kuluu `fe313e89`) scored the ability-recast row and ruled `vxne.4` unrelated, `vxne.6` not re-trialable and level-up mixer not scorable.
Bead comments from implement-572a-w2 (build `71ef3bde`) cover the HUD presentation plugins.

## Group 1: Kuluu-only capture on xi-trial (class A)

One build from main HEAD, isolated Minimum graphics 30 FPS, `scripts/run-client.py`, a leased trial account, GM fixture restored byte-identically.

| Bead | Commit | Row | Evidence and section | Fixture and inputs | Expected output |
| --- | --- | --- | --- | --- | --- |
| zm81.23 (also covers the level-up row owned by zm81.6) | 31f66651 | audio: "Level-up sound: mixer gain and positional cue" (different, `november-instrumented-audio`) | `docs/se-mixer-reference-observations-20261201.md` (Q1 to Q3, tables T and P); `artifacts/zm81.6-paired-audio/ref/client.log`; `docs/zm81.6-paired-audio-observations-20261201.json` | Character at xi-trial, GM level-up (`!addexp` across a level). Set Sound Effects Volume 100, then 63. Camera eye held clear of geometry. Log SE requests with the audio log. Five level-ups per setting | se012094 then se000007, pan 0, each once. At slider 100: about -298..-367 and -350..-547 hundredths of dB. At slider 63: about -1221..-1302 and -1280..-1463. Onset applies the slider twice for about 20-30 ms (first-frame quirk) |

Caveat for the A row: implement-d353-audio live check (SHA a414ac18) found centred, pose-dependent gain but no per-cue attenuation parity and no first-frame step yet.
Expect the row to stay `different` until the onset fix lands.
The capture still records the current numbers against the stored law, so run it with the fix, not before.
The owner is the audio session (implement-d353-audio). Any session may run the capture.

Optional in the same launch, no reference needed (Kuluu-only, class C):

| Bead | Commit | Check |
| --- | --- | --- |
| t9qt.12 | 0118f7b7 | Before/after process CPU on the idle HUD (the Bead states 46.4-46.8 versus 47.6-47.7 percent for parking). Hover, focus and clipping still work on hidden and reopened windows. No scorecard row. Row `performance: idle frame pacing` is owned by 4m38 |

## Group 2: live paired trial on xi-trial (class B)

One leased reference client and one Kuluu client, baseline profile, one main-HEAD Kuluu build.

| Bead | Commit | Why live | Fixture and inputs | Compare |
| --- | --- | --- | --- | --- |
| 0cy.9 | 505a8fd2 | Motion. The head-on row is matched (`artifacts/0cy9-wall-c9e1`). Oblique slide and concave corner have no row and no stored reference file, only 10 Hz traces in the Bead text | Port San d'Oria zone 232, wall at y -142, x 17.12, rot 0, Numpad 8 held 4 s, five runs, then rot 215 and 165 for oblique and concave. Trace `kuluu_render::self_facing`; reference `xi.game` pose getters | `artifacts/0cy9-wall-c9e1/comparison.json` and `headon-five-runs.json` for head-on. Heading change per 1/256 turn during the slide. Propose rows `movement: oblique wall slide facing` and `movement: concave corner jitter` |
| f6s0.19 | a841184b (colours, already matched) | Remaining row: `/attack <stnpc>` while engaged opens Switch Target. Needs a build with `44411c0a` | West Ronfaure, engaged with a mob, second mob in range; `/attack <stnpc>` | Switch Target list and help line. Owner f6s0.19.4 is already running it on `34e83ac5` |
| zdd.32.17 | 07ec150e (tests only) | The 2026-11-09 pair is on the October pin. Stale | BLU 16/0 fixture, learned 517 and 547, zone 231. Commands > Magic then root Magic > Blue Magic. Add BLU-sub, missing-source and reconnect variants (child 32.17.1) | Quick Commands > Magic shows Metallic Body only. Root Magic > Blue Magic shows Metallic Body and Cocoon. No scorecard row. Propose family jobs: "Blue Magic lists for BLU main at 16/0" |
| 6fme.1 | 023cc486 (scoring only) | Output envelope needs a connected pad. Implementation is in progress, not landed | Connected controller, patched virtual-gamepad reference (p3ap branch `codex/virtual-gamepad-lg9-13`), Effects Screen shaking OFF and ON, a chat `<call>` line | Motor values 0 / 1560 / 40000 at level 4 / 10 / 256 (guest poll `0x10456de0`); call pulse 2 s at motor 18748. Rows: three input rows |
| 0x8c.4 | c5ff0af3 | Row 2 only: battlefield forced time-up text. xi-trial cannot stage it | Charming Trio solo battlefield, forced time-up. Needs the lock server (Group 3) | `Time left` text in mode 209 purple. Row 1 (ability recast) is already matched by w43 |
| vxne.6 | 6752e5d7 | Not re-trialable. The commit only fixes the 26 slider positions (Kuluu PASS in w43 and 572a-w2). The row needs a consumer for `character_models` | Wait for vxne.15 (observer root) and a consumer. Then lock bundle 8nbt, West Ronfaure fixed tree sightline, slider max/min/mid/max | Far-tree silhouette count. Row stays `different` |

Suggested order on one xi-trial lease: 0cy.9, then f6s0.19, then zdd.32.17. They need no shared fixtures with each other.

## Group 3: xi-survey lock server (class B and harness commits)

Acquire leases first with `scripts/lease.py`. Stop on "held by". Use `python3 scripts/synthetic_provider.py lock acquire --note <bundle>`.
Label evidence "synthetic provider, not LSB-produced behaviour".

| Lock bundle | Beads and commits | Needs | Compare |
| --- | --- | --- | --- |
| 43ya, 9mxi (event overlays, one stage covers all presets) | 43ya eed96d8f, ce2h d2502df5, w7m7 eb864b99, f6s0.28.14.1 ff21718a, f6s0.28.14 members | The new fixtures themselves. Their unit check is `python3 scripts/test_synthetic_provider.py`. The trial is the paired run of each member Bead | Each member Bead gets a paired result per preset. These commits have no row of their own |
| 43ya event NPC motion | f6s0.18.11.8.2.1 05e99ce4, f6s0.18.11.8.5 f0896efe (rows 0, class B) | Per-frame NPC positions: second move request before the first arrives, resume point, completion order; MOVE2 (0x5A) slope walk where height follows x and z, and 0x1F walk that still snaps height. Compare Bastok Mines event 1 with Mog Garden event 2044 (comment of implement-d353-keep) | Reference evidence is static only (`docs/event-motion-ownership-observations.json`, `docs/event-motion-projection-observations.json`). Propose rows `npc: event NPC second move request preempts the first` and `npc: MOVE2 three-axis travel on a slope` |
| 4y3c | f6s0.27.61.1 a86236f8 | Mob overlays for Campaign physician and general, Besieged Level 12 and Limbus NM | Action and message path of the generic NPC action rows |
| 8nbt (time of day and water) | fk50.68 b4c25f6d (class B, rows 0); f6s0.61 15cecc52 (docs only, rows await a fix) | fk50.68: a daytime reference frame of a melee hit (`hit9 g090/g093`) or Attohwa `dkrs` rings, with pose and Vana time, then a Kuluu capture at the same pose. Four earlier Kuluu-only attempts found no visible site. f6s0.61: Valkurm Dunes stationary surf cadence on both clients | Propose row `world-render: textured D3m blend 0x49 destination brightening`. f6s0.61 already has its row (different) |
| yzry | zm81.6 6b7fbbcc (K.O. collapse clip set) | Two characters, early revive, K.O. clip timing against pending cue deadline | Propose row `combat: K.O. collapse stays on its clip set when the battle set flips` (the existing audio K.O. row is matched) |
| lobby provider (xi-survey host) | q8gx fb767f87 | Run `scripts/lobby_provider.py` fixtures; check `python3 scripts/test_lobby_provider.py` | Unlocks owners f6s0.32 children and 7m8.27.x |

## Group 4: no Kuluu check (class C)

| Bead | Commit | What it is | Row action |
| --- | --- | --- | --- |
| 1yjl.20 | dd6e3340 | Paired observation file only. Two `different` rows (Attacks by you / Attacks by party) wait for a fix | None. The fix Bead owns the re-trial |
| vxne.4 | 889198d5 | Code: chat filters sent at reference offsets, Keyboard Size defaults to Compact 2, Config remembers its category, opening Enter skips the first row. The chat filter send row is already matched (w36, Kuluu `ca9ac92e`). w43 ruled the two effect rows unrelated | Propose three rows in family config: "Config opens on the last used category", "opening Enter does not toggle the first row", "Keyboard Size defaults to Compact 2". Capture the reference evidence under `artifacts/parity-survey-61fc/g3/ref1` before scoring. The existing Keyboard Size row is owned by vxne.8.6 |
| f6s0.61 | 15cecc52 | Docs only (scheduler observations). Row waits for a fix | None. Owner implement-d353-water |
| kg6z | 627409e1 | Scoring commit, row `missing` | None |
| 0x8c.9 | eb25196b | Skill text for the SDL-event route | None |
| 7m8.9 | 43a6194c | Plugin extraction. 572a-w2 PASS on build `71ef3bde` | None. Closure needs the per-panel omission composition test |
| 7m8.9.17 | 75da5925 | Plugin extraction. w44 live check done. Gate pairing belongs to f6s0.29.3 | None |
| dwfc.3, dwfc.7 | a04b9abb, 0ecb2b08 | Citation audit JSON | None |
| f6s0.24 | ed4e5edd | Evidence file. All six rows already matched. Mog Locker, Layout, gardening and Porter are still unobserved | Observation task. Rows come from that task |
| f6s0.28 | be97ac0f | Static research of item detail badges (Rare, Ex, Alt, Aug, Tmp) | Propose family items rows: "item detail badge order and Alt flag". Then a Kuluu-only item detail capture against the table in `docs/item-badge-research-20261202.md`. One related row (party level-sync card) is `different` under ucg3.8 |
| f6s0.32 | 84a96981 | Evidence file. Three lobby rows already `different` (7m8.27.1, f6s0.32.1) | None |
| lg9.5 | 791b236a | Scoring commit. Three config rows matched. Pad stick direction needs the virtual-gamepad reference (p3ap) | None |
| osxd | a2bddf89 | Fault proxy. Check: `python3 scripts/test_fault_proxy.py` | None. Used by ucg3.19 trials |
| p3ap | b99a7cf7 | Launcher force-feedback override. Check: `python3 scripts/test_reference_controller_seed.py`. The patched adapter build is still not persistent | None. Feeds 6fme.1 and lg9.5 |
| p4j0 | 30f8daba | Release workflow uses the Cargo provenance wrapper. Check: a Windows CI release job run, not a Kuluu launch | None |
| qi9c | 66c3abed | Collision locator. Check: `python3 scripts/test_collision_obstacles.py`, then walk into one candidate in Kuluu | None. Feeds the convex-wall follow-up 0cy.11 |
| ucg3.19 | 517e8d0a | Static research. The baseline row is matched. Percentage under load needs the fault proxy | None for now |

## Held by another session

| Bead | Assignee | Note |
| --- | --- | --- |
| 6fme.1 | implement-d353-f8 | Lease expired 3 hours ago. The owner implements and then runs the pad trial. Do not run it from a survey |
| f6s0.61 | implement-d353-water | The owner fixes the surf motion, then re-trials |
| 0x8c.4 | implement-e0d9 | No update since 2026-11-27. Row 1 is done. Row 2 can go to any session with the lock server |
| 0cy.9 | implement-c9e1 | No update since 2026-11-27. Comments come from implement-3cb8-w4. Any session can run Group 2 |
| 0x8c.9 | survey-uncharted95 | No update since 2026-11-29. Nothing to check |

## Batches to run next

1. xi-trial paired (Group 2): 0cy.9, f6s0.19 (remaining row, with f6s0.19.4), zdd.32.17. One main-HEAD build, one reference client, one launch pair.
2. xi-survey bundle 43ya and 9mxi (Group 3): 43ya, ce2h, w7m7, f6s0.28.14.1, f6s0.18.11.8.2.1, f6s0.18.11.8.5.
3. xi-trial Kuluu-only audio (Group 1): zm81.23 with the level-up row of zm81.6, after the onset fix. Add t9qt.12 CPU numbers in the same launch.

Then xi-survey 8nbt (fk50.68) and yzry (zm81.6 K.O.). Both need a daytime or timing reference capture first.
