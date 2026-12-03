# Re-trial plan, 2026-12-03

Author: survey-4ce9-w24. Non-client planning pass. No client was launched and no lease was taken.
Inputs: `python3 scripts/parity_scorecard.py --check-beads` (84 Beads "landed awaiting a Kuluu check"), `docs/parity-scorecard.json`, `docs/feature-census-gaps.json`, `scripts/next_batch.py`, `bd show`, `git log --grep`.

## Reading this plan

- Current reference pin: `reference/xi-on-anything` at `4cb22de1` (game 30261102_0, the "november" identity). Rows with identity `october` were captured on an older pin and need revalidation.
- All 84 listed Beads are open or in_progress, not closed. The check lists open Beads that a recent commit cites. The citing commit is usually a research or scoring commit.
- Only 25 of the 84 Beads own scorecard rows that are still unsettled. The other 59 own no unsettled row; they land research, fixtures, tooling or code.
- 67 unsettled rows belong to the 25 Beads (matched and excluded rows are not counted). 11 of those rows belong to held Beads. 56 rows remain in the 12 batches below.
- "Evidence" lists the row `evidence` paths found in this checkout. "ABSENT" marks a cited path that does not exist here, so only a fresh reference trial or recovery of the artifact can cover it.
- Fixtures come from the gap `reachability` field in `docs/feature-census-gaps.json` and the Bead text. Character names come from the lease taken at launch; none is fixed here.
- Launch each batch once with `python3 scripts/run-client.py` (Minimum, 30 FPS default). Use `--graphics-profile saved` only for B7 and B12 timing.
- Rows in a Kuluu-only batch are re-captured against stored reference evidence. Reference-needed rows need a live paired trial.
- Lease state at write time: `server:lock` and accounts `jwnat1102`, `jwref1102` are held by survey-4ce9-w21 (kuluu-next-4y3c); `sv2nat1114`, `sv2ref1114` by survey-4ce9-w22. Batches B5, B6 (0x037) and B8 need `server:lock`.

## Batches

### B1. Chat Filters and Effects lists (config) (7 rows)

- Fixture: Two leased trial characters (A observes, B fights a training mob); Config > Chat Filters rows 13, 32-41 and Config > Effects relation toggles; Kuluu Minimum 30 FPS
- Mode: Kuluu-only
- Beads: `kuluu-next-fljh` (Kuluu code landed), `kuluu-next-vxne.4` (Kuluu code landed)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `fljh` | config: Chat Filters 'Special actions started on/by you' and 'Special action effects on/by you' ON hide the starts-cas | different / nov | `docs/chat-filters-paired-observations-20261202.json`; ABSENT: `artifacts/survey-485f/w36/` | Kuluu capture; reference recovery for ABSENT evidence |
| `fljh` | config: Config > Chat Filters: other-player battle lines hide with Attacks by others and Attacks evaded by others ON ( | different / nov | `docs/chat-filters-damage-matrix-paired-observations-20261202.json`, `docs/config-chat-filters-paired-observations-w78-20261203.json` | Kuluu-only |
| `fljh` | config: Chat Filters 'Special action effects on/by you' (row 13) ON alone hides the own Provoke line during a fight | different / nov | `docs/config-chat-filters-paired-observations-w78-20261203.json`, `artifacts/survey-f8a8-w78/` | Kuluu-only |
| `fljh` | config: Chat Filters foes rows 32-35 and others special rows 36-37 toggled alone while observing another player's figh | different / nov | `docs/config-chat-filters-paired-observations-w78-20261203.json`, `artifacts/survey-f8a8-w78/` | Kuluu-only |
| `fljh` | config: Chat Filters others rows 38-41 toggled alone while observing another player's fight hide its hits, its misses, | different / nov | `docs/config-chat-filters-paired-observations-w78-20261203.json`, `artifacts/survey-f8a8-w78/` | Kuluu-only |
| `fljh` | config: Chat Filters row 36 hides another player's starts-casting line | different / nov | `docs/config-chat-filters-foes-w99-20261203.json`, `artifacts/survey-f8a8/w99` | Kuluu-only |
| `vxne.4` | config: Config > Effects: source and target relation toggles suppress battle effects | different / nov | `docs/config-client-local-paired-observations-20261128.json`, `docs/retrial-vxne4-vxne6-zm816-paired-observations-20261202.json`, `docs/config-effects-scope-party-damage-paired-observations-20261202.json`; ABSENT: `artifacts/parity-survey-61fc/g3/notes.md` | Kuluu capture; reference recovery for ABSENT evidence |

### B2. Log Window mode, full-screen log, speaker panel (8 rows)

- Fixture: Client-local for F/Enter/PageUp/tab strip/numpad +; two leased characters for the Link menu (B speaks) and the held-Tell speaker panel
- Mode: Kuluu-only for rows with evidence; fresh reference for rows with missing evidence
- Beads: `kuluu-next-0v2r` (no Kuluu code)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `0v2r` | chat: F opens Log Window mode with title and help line | different / oct | `docs/unverified-retrial-20261112.json` | Reference revalidation (october pin) |
| `0v2r` | chat: Enter in Log Window mode opens the full-screen log with a tab strip | different / oct | `docs/unverified-retrial-20261112.json` | Reference revalidation (october pin) |
| `0v2r` | chat: Chat log scroll-back with Page Up/Page Down and return to the newest line | different / nov | none present; ABSENT: `artifacts/parity-survey-61fc/g1/notes.md` | Kuluu capture; reference recovery for ABSENT evidence |
| `0v2r` | chat: Full-screen log: tab strip switches between channel views | different / nov | none present; ABSENT: `artifacts/parity-survey-61fc/g1/notes.md` | Kuluu capture; reference recovery for ABSENT evidence |
| `0v2r` | chat: Full-screen log: numpad + advances the channel tab | different / nov | `docs/config-client-local-paired-observations-20261128.json`, `artifacts/survey-e1c4-xr/`; ABSENT: `artifacts/survey-8409-c/ref1` | Kuluu capture; reference recovery for ABSENT evidence |
| `0v2r` | chat: Full-screen log: Enter on a player's line opens the Link character menu (Tell, Request, Cancel Request, Copy t | different / nov | `docs/two-client-social-paired-observations-20261201-w8.json`; ABSENT: `artifacts/survey-d4e1/w8/` | Kuluu capture; reference recovery for ABSENT evidence |
| `0v2r` | chat: Full-screen log: each channel tab filters the log to its channel, and system lines appear only on Window 1 | different / nov | `artifacts/survey-e1c4-xr/` | Kuluu-only |
| `0v2r` | chat: Speaker panel: a held Tell is pinned as a bordered top row in its own colour once the log is full | different / nov | `docs/two-client-social-paired-observations-20261202.json` | Kuluu-only |

### B3. Log Out and Shut Down prompt, /logout countdown (6 rows)

- Fixture: Solo leased character; Root menu Log Out and Shut Down; /logout while engaged needs a training mob in the zone
- Mode: Reference needed for countdown timing and engaged refusal; Kuluu-only for prompt rows
- Beads: `kuluu-next-vtci` (no Kuluu code)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `vtci` | root-menu: Root menu row Shut Down | different / nov | `docs/lobby-session-paired-observations-20261128.json` | Kuluu-only |
| `vtci` | root-menu: Root menu row Log Out: confirm prompt | different / oct | none present | Reference revalidation (october pin) |
| `vtci` | session: /logout countdown lines and kneel | different / oct | none present | Reference (timing) |
| `vtci` | session: /logout refused while engaged in battle | different / nov | none present; ABSENT: `artifacts/parity-survey-61fc/g6/notes.md` | Kuluu capture; reference recovery for ABSENT evidence |
| `vtci` | session: Shut Down Yes: kneel and countdown lines every 5 s with the root menu kept open, then exit | different / nov | `docs/lobby-session-paired-observations-20261128.json` | Reference (timing) |
| `vtci` | mog-house: Host /logout in the Mog House: reference prints no chat text or countdown; session ends in about 3-5 s | different / nov | `docs/orchestrion-visitor-mh-logout-paired-observations-20261202.json`, `artifacts/zz63/kuluu/lo1.png` | Kuluu-only |

### B4. Pad right-stick camera rates (5 rows)

- Fixture: Client-local, patched virtual-gamepad build of the reference and a pad-injection route in Kuluu; no server fixture
- Mode: Needs reference (virtual-gamepad identity; Beads is a specification with no Kuluu code)
- Beads: `kuluu-next-lg9.5` (no Kuluu code)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `lg9.5` | input: Gamepad right stick small deflection (0.25 and 0.30) does not turn the third-person camera | different / nov-virtual-gamepad | `docs/virtual-gamepad-paired-observations-20261202.json` | Reference (virtual-gamepad build) |
| `lg9.5` | input: Gamepad right stick diagonal 0.30 per axis does not move the third-person camera | different / nov-virtual-gamepad | `docs/virtual-gamepad-paired-observations-20261202.json` | Reference (virtual-gamepad build) |
| `lg9.5` | input: Gamepad right stick turn rate above the dead zone is linear in deflection without renormalization | different / nov-virtual-gamepad | `docs/virtual-gamepad-paired-observations-20261202.json` | Reference (virtual-gamepad build) |
| `lg9.5` | input: Camera keys held together with the right stick | different / nov-virtual-gamepad | `docs/virtual-gamepad-paired-observations-20261202.json` | Reference (virtual-gamepad build) |
| `lg9.5` | config: Config > Mouse/Cam.: third-person right-stick camera rate on a diagonal tilt | different / nov-virtual-gamepad-34d136d | `docs/lockon-analog-mixed-stick-paired-observations-20261202.json` | Reference (virtual-gamepad build) |

### B5. Dialog formatter codes 7F 93, A4-A8, AB/AC (8 rows)

- Fixture: Lock server (server:lock, bundle kuluu-next-9mxi / kuluu-next-ak76): talk to the named NPCs; Brenner row needs the packet-injection provider (fixtures brenner-0x0e*)
- Mode: Kuluu-only (stored November reference present); Kuluu has no formatter change landed
- Beads: `kuluu-next-yxn4.77` (no Kuluu code), `kuluu-next-yxn4.73` (no Kuluu code)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `yxn4.77` | chat: Codes 7F AB/AC: Zebada (Uleguerand Range) ENM timer line with Vana'diel and Earth date strings | different / nov | `docs/text-expander-code-paired-observations-20261202.json` | Kuluu-only |
| `yxn4.77` | chat: Zone dialog 7F A4/A5 minute and second fields (zone 110 message 12275) | different / nov | `docs/message-codes-item-help-paired-observations-20261202.json` | Kuluu-only |
| `yxn4.77` | chat: Zone dialog 7F A6/A7/A8 month, day and hour fields (zone 182 message 7283) | different / nov | `docs/message-codes-item-help-paired-observations-20261202.json` | Kuluu-only |
| `yxn4.77` | chat: Zone dialog 7F AC Vana'diel date and 7F AB Earth date (zone 230 ENM message 10020) | different / nov | `docs/message-codes-item-help-paired-observations-20261202.json` | Kuluu-only |
| `yxn4.77` | chat: Zone dialog 7F AC/AB with a zero value (zone 80 Sigil message 12964) | different / nov | `docs/message-codes-item-help-paired-observations-20261202.json` | Kuluu-only |
| `yxn4.73` | chat: Zone dialog 7F 93 with an empty string keeps the following comma (Smilebringer 11011, East Ronfaure) | different / nov | `docs/message-codes-item-help-paired-observations-20261202.json` | Kuluu-only |
| `yxn4.73` | chat: Zone dialog 7F 93 substitutes its string argument (Smilebringer 11011 with 'Survey', synthetic provider) | different / nov | `docs/ak76-lock4-paired-observations-20261202.json` | Kuluu-only |
| `yxn4.73` | instances: Brenner: zone text 7472 captured-the-Flamme line shows the capturing player's name (synthetic provider) | different / nov | `docs/ak76-lock4-paired-observations-20261202.json` | Kuluu-only |

### B6. Fishing location check, refusal colour, waiting panel, 0x037 hook timer (8 rows)

- Fixture: Selbina fishing spot with rod and bait (reachable-with-staging); the 0x037 row needs an injected s2c 0x037 (lock bundle kuluu-next-4y3c, synthetic provider)
- Mode: Kuluu-only for location, refusal and panel rows; fresh reference for hook timer and bite gauge timing
- Beads: `kuluu-next-f6s0.29.3` (no Kuluu code), `kuluu-next-dwfc.2.3` (no Kuluu code)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `f6s0.29.3` | slash-commands: /fish with no argument, outdoors | different / nov | `docs/selbina-fishing-location-observations-20261120.json` | Kuluu-only |
| `f6s0.29.3` | craft: Fishing location acceptance by distance to water | different / nov | `docs/selbina-fishing-location-observations-20261120.json` | Kuluu-only |
| `f6s0.29.3` | craft: Fishing wait state shows no panel | different / nov | `docs/selbina-fishing-location-observations-20261120.json` | Reference (timing); Kuluu capture |
| `f6s0.29.3` | craft: Fishing bite: stamina gauge and direction cue presentation | different / nov | `docs/selbina-fishing-location-observations-20261120.json` | Reference (timing); Kuluu capture |
| `f6s0.29.3` | craft: Fishing: /fish refused away from water ('You cannot fish here.' pink, mode 123) | different / nov | none present; ABSENT: `artifacts/parity-survey-61fc/g5/notes.md` | Kuluu capture; reference recovery for ABSENT evidence |
| `f6s0.29.3` | craft: Fishing: location refusal ('You cannot fish here.') takes precedence over a missing rod or missing bait | different / nov | `docs/fishing-branches-paired-observations-20261202.json` | Kuluu-only |
| `f6s0.29.3` | craft: Fishing bite gauge label when no hook-size message arrives (item hook) | different / nov | `docs/fishing-branches-paired-observations-20261202.json` | Reference (timing); Kuluu capture |
| `dwfc.2.3` | craft: Fishing: injected s2c 0x037 status 56 with timer 300 rearms the hook wait to about 300 s (u16 read) | different / nov | `docs/lock-bundle-4y3c-paired-observations-w77-20261202.json`, `artifacts/survey-f8a8-w77/hook_ref_300.json` | Reference (timing); Kuluu capture |

### B7. Scheduler 0x75 weapon visibility (Bard, COR Light Shot, Hot Shot) (4 rows)

- Fixture: Solo on xi-trial: BRD with an instrument, COR with Light Shot while engaged, Hot Shot WS id 208 with the dwfc.4.13 setup; Kuluu at saved graphics for 3D timing
- Mode: Needs reference (0.5 s timing and animation); stored evidence supplies the baseline
- Beads: `kuluu-next-dwfc.4.13` (no Kuluu code)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `dwfc.4.13` | combat: Bard song: instrument shown in hand during the song (0x75 duration-0 show slot 2, Cornette) | different / nov | `docs/solo-field-render-paired-observations-20261202.json` | Reference (timing, animation) |
| `dwfc.4.13` | combat: COR Light Shot while engaged: main and sub weapons hidden during the action (0x75 duration-0 hide, return timi | different / nov | `docs/combat-weapon-hide-paired-observations-20261203.json` | Reference (timing, animation) |
| `dwfc.4.13` | combat: Hot Shot weaponskill: both hand weapons hide when the action starts, the gun shows, and the weapons return aft | different / nov | `docs/lock-hold-w67-paired-observations-20261202.json`, `artifacts/survey-f8a8-w67/` | Reference (timing, animation) |
| `dwfc.4.13` | combat: Hot Shot weaponskill: the gun appears about 0.5 s after the swords hide (0x75 slot-2 stage, 15 routine frames  | different / nov | `docs/hotshot-slot2-timescale-paired-w79-20261203.json`, `artifacts/survey-f8a8-w79/` | Reference (timing, animation) |

### B8. Event NPC overlays and narration (3 rows)

- Fixture: Lock server synthetic provider: Dremi (dremi-talk-9700-9704), Archanne memory recall (archanne-memory-recall-10007), Bastok Mines event 1 narration
- Mode: Kuluu-only (fade and narration pacing already paired on stored evidence); yxn4.89 fade timing deserves a live check
- Beads: `kuluu-next-f6s0.18.60` (no Kuluu code), `kuluu-next-f6s0.27.17.4` (no Kuluu code), `kuluu-next-yxn4.89` (no Kuluu code)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `f6s0.18.60` | npc: Event message 7F 34 NN narration: unboxed left subtitle presentation | different / nov | `docs/event-narration-7f34-paired-observations-20261202.json` | Kuluu-only |
| `f6s0.27.17.4` | npc: Dremi eligible query menu row visibility (synthetic provider) | different / nov | `docs/9mxi-lock-bundle-paired-observations-3-20261202.json` | Kuluu-only |
| `yxn4.89` | npc: Archanne memory recall row choice with a nonzero update reply: screen fades to black, the event ends with no t | different / nov | `docs/fellow-marker-lock-paired-observations-zz73-20261202.json`, `artifacts/zz73/` | Kuluu-only |

### B9. Party invite with alter ego, Auto-Translate Items (2 rows)

- Fixture: Party row: leader character with an alter ego out plus invitee; Auto-Translate row is client-local (any LSB item in the bag)
- Mode: Kuluu-only; both Beads landed without Kuluu code
- Beads: `kuluu-next-f6s0.51.1` (no Kuluu code), `kuluu-next-kg6z` (no Kuluu code)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `f6s0.51.1` | party: Party invite sent by a leader with an alter ego out: reference refuses with 'You are not authorized to perform | different / nov | `docs/trust-abyssea-paired-observations-zz81-20261202.json`, `artifacts/zz81/` | Kuluu-only |
| `kg6z` | chat: Auto-translate: Items category lists recently seen items in name order | missing / nov | `docs/auto-translate-items-research-20261202.md`, `artifacts/survey-e1c4-ym/` | Kuluu-only |

### B10. Config graphics binding: clipping plane and character models (1 rows)

- Fixture: LSB trial, crowd of more than 26 PCs (crowd provider kuluu-next-gqop is held; use two or more characters until it frees)
- Mode: Kuluu-only
- Beads: `kuluu-next-vxne.6` (Kuluu code landed)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `vxne.6` | config: Config > Misc. 2: Clipping Plane slider; Config > Misc.: Character Models Displayed slider | different / nov | `docs/config-field-consumer-trials-20261120.json`, `docs/config-distance-pitch-paired-observations-20261201.json`, `docs/retrial-vxne4-vxne6-zm816-paired-observations-20261202.json`, `docs/config-clipping-models-paired-observations-zz74-20261202.json` | Kuluu-only |

### B11. Audio: level-up gain/pan and Orchestrion paging (2 rows)

- Fixture: Solo character that levels up (GM level change) with --sound and instrumented audio; Symphonic Curator in Mog House for Orchestrion
- Mode: Needs reference for audio gain (instrumented-audio identity); Orchestrion paging Kuluu-only but Beads landed no code
- Beads: `kuluu-next-zm81.6` (Kuluu code landed), `kuluu-next-zm81.14` (no Kuluu code)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `zm81.6` | audio: Level-up sound: mixer gain and positional cue | different / nov-instrumented-audio | `docs/zm81.6-paired-audio-observations-20261201.json`, `docs/se-mixer-reference-observations-20261201.md`, `docs/retrial-vxne4-vxne6-zm816-paired-observations-20261202.json` | Reference audio pairing |
| `zm81.14` | audio: Symphonic Curator song list: rows per window and Next page paging | different / nov | `docs/indoor-orchestrion-recipe-paired-observations-20261202.json` | Kuluu-only |

### B12. Zone render timing: shisai item use, title-screen clip loop (2 rows)

- Fixture: Title screen loop is client-local; Shisai Kaboku item use needs the item in the bag at a zone with the NPC effect
- Mode: Needs reference (clip duration and motion; evidence files absent from this checkout)
- Beads: `kuluu-next-dwfc.5.9` (no Kuluu code)

| Bead | Row (family: scenario) | Status / identity | Evidence | Needs |
|---|---|---|---|---|
| `dwfc.5.9` | world-render: Shisai Kaboku item use: black stick, glow orbs and golden burst | different / nov | `docs/effects-planAB-paired-observations-w51-20261202.json`; ABSENT: `artifacts/survey-f8a8-w51/t_` | Reference (timing, motion) |
| `dwfc.5.9` | world-render: Title screen loop: clip start-to-start durations per routine | different / nov | none present; ABSENT: `artifacts/survey-19ec-tc1/clips.jsonl` | Reference (timing, motion) |

Rows listed in batches: 56.

## Code landed, no unsettled scorecard row

These Beads changed Kuluu code, but no unsettled row names them. One smoke capture per area is enough. Fold each into the nearest batch launch.

- `kuluu-next-7m8.9` Extract selectable HUD presentation plugins and shared skin ownership. Commit `43a6194c`. Kuluu files: `kuluu-render/src/hud/entity_hover_card.rs`, `kuluu-render/src/hud/item_bag_tabs.rs`, `kuluu-render/src/hud/mod.rs`, `kuluu-render/src/hud/presentation.rs`.
- `kuluu-next-7m8.9.17` Extract selectable fishing eligibility ownership from renderer bootstrap. Commit `75da5925`. Kuluu files: `kuluu-render/src/fishing_spot.rs`, `kuluu-render/src/lib.rs`.
- `kuluu-next-f6s0.18.11.8.2.1` Project canonical event NPC transforms without autonomous walk prediction. Commit `05e99ce4`. Kuluu files: `ffxi-event/src/cue.rs`, `ffxi-event/src/runner.rs`, `ffxi-event/src/vm.rs`, `ffxi-event/src/vm/scene.rs` and more.
- `kuluu-next-f6s0.18.11.8.5` Preserve three-axis travel for the event MOVE2 opcode. Commit `f0896efe`. Kuluu files: `ffxi-event/src/cue.rs`, `ffxi-event/src/vm.rs`, `ffxi-event/src/vm/scene.rs`, `ffxi-event/src/vm/scene/movement_state_tests.rs` and more.
- `kuluu-next-f6s0.19` Observe the first playable combat loop from target selection through defeat. Commit `58079b2c`. Kuluu files: `kuluu-render/src/hud/chat_panel.rs`, `kuluu-session/src/session/battle_log_mode.rs`.
- `kuluu-next-fk50.68` Particles: textured D3m at blend byte 0x49 (DESTCOLOR/SRCALPHA, white TFACTOR colour) has no Kuluu h. Commit `b4c25f6d`. Kuluu files: `kuluu-render/src/ffxi_particle_material.rs`, `kuluu-render/src/particle_sim.rs`.
- `kuluu-next-t9qt.12` Decide whether hidden HUD windows park out of Bevy's UI passes. Commit `0118f7b7`. Kuluu files: `vendor/bevy_ui/src/accessibility.rs`, `vendor/bevy_ui/src/auto_directional_navigation.rs`, `vendor/bevy_ui/src/experimental/ghost_hierarchy.rs`, `vendor/bevy_ui/src/experimental/mod.rs` and more.
- `kuluu-next-zdd.32.17` Receive source-qualified Blue Magic selections. Commit `c41f06dd`. Kuluu files: `kuluu-session/src/blue_magic_sources.rs`.
- `kuluu-next-zm81.23` Audio: level-up cues se012094/se000007 need the reference per-cue mixer gain and a pan term. Commit `31f66651`. Kuluu files: `ffxi-dat/src/scheduler.rs`, `kuluu-render/src/audio/weapon_draw.rs`, `kuluu-render/src/scheduler_runtime.rs`.

Suggested folds: HUD plugin extraction (7m8.9, t9qt.12) into B1 or B10 as a HUD-unchanged check; fishing plugin (7m8.9.17) into B6; event MOVE2 and NPC transforms (f6s0.18.11.8.*) into B8; K.O. and sounds (zm81.23) into B11; combat log colours (f6s0.19) and Blue Magic (zdd.32.17) already matched.

## Excluded: held by another session

Held means `in_progress`, or a holder named in the `--check-beads` listing that does not start with `survey-4ce9`.

| Bead | Holder | Unsettled rows |
|---|---|---|
| `kuluu-next-6fme.1` | in_progress, implement-d353-f8 | 4 |
| `kuluu-next-1yjl.20` | in_progress (known held) | 3 |
| `kuluu-next-8nbt` | in_progress, implement-d353-water | 0 |
| `kuluu-next-gqop` | in_progress, survey-cr1 | 0 |
| `kuluu-next-0cy.9` | claimed implement-c9e1 | 1 |
| `kuluu-next-0x8c.4` | claimed implement-e0d9 | 1 |
| `kuluu-next-f6s0.61` | claimed implement-d353-water | 1 |
| `kuluu-next-rvly.5` | claimed survey-ad08 | 1 |
| `kuluu-next-0x8c.9` | claimed survey-uncharted95 | 0 |
| `kuluu-next-fk50.46` | claimed survey-uncharted95 | 0 |
| `kuluu-next-f6s0.18.54` | claimed survey-e1c4-zz56 | 0 |
| `kuluu-next-xjqd` | claimed survey-f8a8-w29 | 0 |

## Beads landed without Kuluu code

The citing commits for these Beads touched no `.rs` file. Their scorecard rows stay `different` or `missing` until Kuluu code lands. A Kuluu capture only reconfirms the difference. Fixture and tooling Beads are marked.

Beads with unsettled rows (a code change is still owed):

- `kuluu-next-0v2r` (8 rows): Match the Log Window mode and the full-screen log. Landing: `51353ebb Pair splmsg2 on Window 2 and idle shrink on xi-trial; Kuluu has no speaker panel; split def`.
- `kuluu-next-f6s0.29.3` (7 rows): Match the reference fishing location check, refusal colour and waiting panel. Landing: `c2c28eaf Record fishing gap static research: hook timer, refusal order, fight scoring, release gate,`.
- `kuluu-next-vtci` (6 rows): Confirm Log Out with the reference Yes/No prompt and drop the native logout status lines. Landing: `80472147 Score Orchestrion visitor playback and Mog House /logout rows (zz63; kuluu-next-zm81.14, ku`.
- `kuluu-next-lg9.5` (5 rows): Specify whether Mouse/Cam axis choices reverse the pad stick camera. Landing: `791b236a Score Config mouse-drag camera axis direction and mark the camera-axis gap partial (survey-`.
- `kuluu-next-yxn4.77` (5 rows): Dialog formatter: date and time codes 7F A4-A8 and 7F AB/AC (Earth and Vana'diel time stri. Landing: `9641a455 Score formatter-code paired rows: 0x80 matched, AB/AC and empty key item expansions differ `.
- `kuluu-next-dwfc.4.13` (4 rows): Scheduler: 0x75 weapon part visibility differs from handler 0x1005BE14 (duration 0, nonzer. Landing: `47576285 Record paired COR Light Shot weapon-hide trial: sheathed matched, engaged different (kuluu-`.
- `kuluu-next-yxn4.73` (3 rows): Dialog formatter: code 7F 93 is 2 bytes, Kuluu skips 3 and drops the next character. Landing: `03e7a020 Record formatter-code trigger research on chat census gaps (kuluu-next-yxn4.73, .77, .78)`.
- `kuluu-next-dwfc.5.9` (2 rows): Scheduler: random blocks charge only the 0x3E closer delay, and 0xAF opens an expansion-ga. Landing: `54083c04 Record survey-fx3 attempt on scheduler census gaps (kuluu-next-dwfc.5.9, kuluu-next-dwfc.5.`.
- `kuluu-next-dwfc.2.3` (1 rows): Fishing 0x037 hook timer width and status gate (u16 at +0x4A, transition into status 0x32 . Landing: `c2c28eaf Record fishing gap static research: hook timer, refusal order, fight scoring, release gate,`.
- `kuluu-next-f6s0.18.60` (1 rows): Bastok Mines event 1 narration draws a boxed centred window instead of unboxed left subtit. Landing: `b1b70f75 Pair 7F 34 narration pacing and presentation on Kuluu (survey-f8a8-w17); file kuluu-next-f6`.
- `kuluu-next-f6s0.27.17.4` (1 rows): Event VM: keep the parameter extension work table (0x1700-0x171F, X slots) across events f. Landing: `bdece5c7 Fix vorseal fixture key item hide bit; record Dremi X27 persistence reason (kuluu-next-f6s0`.
- `kuluu-next-f6s0.51.1` (1 rows): Party invite from a leader with an alter ego out: refuse with 'You are not authorized to p. Landing: `050922a4 Apply zz81 Trust invite and zz80 Einherjar rows; score gap 610 (kuluu-next-f6s0.51.1, f6s0.`.
- `kuluu-next-kg6z` (1 rows): Fill the Auto-Translate Items category from an item-info cache and encode item tokens. Landing: `627409e1 Score Auto-Translate Items category as missing (survey-e1c4-yj, kuluu-next-kg6z)`.
- `kuluu-next-yxn4.89` (1 rows): Event end after a fade-out scheduler (0x45 fdo1) and opcode 0x30: keep the screen black; d. Landing: `b0dabe54 Correct Archanne fade row from zz76 static research (kuluu-next-yxn4.89)`.
- `kuluu-next-zm81.14` (1 rows): Observe Orchestrion selection and visitor playback. Landing: `80472147 Score Orchestrion visitor playback and Mog House /logout rows (zz63; kuluu-next-zm81.14, ku`.

Beads with no unsettled rows and no Kuluu code (research, scoring, fixtures, harness, build):

- `kuluu-next-43ya` [fixture/tooling]: Lock bundle: fellow and Mog Garden event-overlay provider (Rendezvous Point, Ajahkeem, gar
- `kuluu-next-4y3c` [fixture/tooling]: Lock bundle: content mechanism fixtures (Maze, Campaign, Besieged, Adoulin, Reive, Voidwat
- `kuluu-next-9mxi` [fixture/tooling]: Lock bundle: event-overlay NPC batch (Venture Roll, Chocobo Races, Geas Fete, Vorseal, Orv
- `kuluu-next-9n67` [research/scoring]: Trial fixture: leased pair characters need a free inventory slot and a level-1 job for ite
- `kuluu-next-ak76` [fixture/tooling]: Lock bundle: synthetic packet-injection batch (Brenner 0x0E6, Trust Ascension 0x08F, Vana'
- `kuluu-next-ctw2.3` [research/scoring]: Redesign the lighting and shadow options as one coherent model: billboards, lamps, ambient
- `kuluu-next-dqg` [research/scoring]: Record live zone and disconnect cleanup evidence for reactor forced movement and fishing
- `kuluu-next-dwfc.2` [research/scoring]: Audit legacy fishing contracts against the pinned client
- `kuluu-next-dwfc.2.2` [research/scoring]: Revalidate fishing fight arithmetic against the November pin (October evidence identity di
- `kuluu-next-dwfc.2.9` [fixture/tooling]: Reference fishing arrow window: stamp arrow onset and key press on one clock
- `kuluu-next-dwfc.3` [research/scoring]: Audit legacy event VM and dialogue contracts against the binary
- `kuluu-next-dwfc.4.15` [research/scoring]: Scheduler timing: paired auto-attack swing (at00) duration at 30 FPS needs a mob and a den
- `kuluu-next-dwfc.5` [research/scoring]: Audit legacy DAT and installation format claims against the binary
- `kuluu-next-dwfc.5.10` [research/scoring]: Scheduler: 0x05 Motion loop count is byte +0x1E & 0x7F and the +0x1F high nibble plays hal
- `kuluu-next-dwfc.5.5` [research/scoring]: Particles: sec3 0x2E kill bit is dropped; 103 shipped records end the element beyond the f
- `kuluu-next-dwfc.7` [research/scoring]: Audit legacy actor movement and camera contracts against the reference
- `kuluu-next-dwfc.7.8` [research/scoring]: Movement keys and stick input during a running event or dialog: establish the reference ga
- `kuluu-next-dwfc.8.1` [research/scoring]: Trace zone placement LOD band selection and placement transform order in the pinned recomp
- `kuluu-next-dwfc.8.10` [research/scoring]: Kuluu harness: report the drawn LOD level per zone placement through the agent socket
- `kuluu-next-f6s0.20` [research/scoring]: Observe Home Point, Survival Guide and Waypoint travel menus in both clients
- `kuluu-next-f6s0.21.4.2` [research/scoring]: Vana'Bout paired trial: root row state, Plaudits header, list, detail, removal hold and fi
- `kuluu-next-f6s0.24` [research/scoring]: Observe Mog House services: Mog Locker, storage moves, Layout, gardening and Porter Moogle
- `kuluu-next-f6s0.27` [research/scoring]: Record which instanced and regional content entries are reachable on the trial server
- `kuluu-next-f6s0.27.17.2` [research/scoring]: Escha Vorseal paired trial: Dremi menus, gratuity, purchase, return, KI prices, temporary 
- `kuluu-next-f6s0.27.2` [fixture/tooling]: Find an observable source for content the trial server does not implement: Voidwatch, Ball
- `kuluu-next-f6s0.27.51` [research/scoring]: Synthetic provider: Ajahkeem Fellow Points exchange overlay and 0x113 balance (zone 243 ev
- `kuluu-next-f6s0.27.61.1` [fixture/tooling]: Synthetic provider: GM-spawned mob-script overlay for Campaign physicians and generals, Be
- `kuluu-next-f6s0.27.69.2` [fixture/tooling]: Paired trial: Einherjar reservation, entry, chamber warnings, expiry and lamp help (events
- `kuluu-next-f6s0.27.70.5` [research/scoring]: ffxi-dat sysmes: decode code 0x7F 0xB7 so basic message 828 '<category> attribute increase
- `kuluu-next-f6s0.28` [research/scoring]: Observe vendors, the Auction House, Bazaar and delivery in both clients
- `kuluu-next-f6s0.28.14.1` [fixture/tooling]: Paired trial: Shabi Orvail Box Key offer, purchase, refusal and the Rabao Mog Segment exch
- `kuluu-next-f6s0.28.17.1` [research/scoring]: Paired trial: Erudite Moogle exchange on the erudite-moogle-talk-3637-3638 overlay
- `kuluu-next-f6s0.29.4` [research/scoring]: Fishing: verify the remaining rod results (rod break, line break, monster, fsh7-9), other 
- `kuluu-next-f6s0.32` [research/scoring]: Observe the path from title screen to zone-in in both clients
- `kuluu-next-nokr` [fixture/tooling]: Host capacity: gate launches on load and memory, with an exclusive hold for pacing-critica
- `kuluu-next-osxd` [fixture/tooling]: Network fault proxy: add delay, loss and cuts between a client and the trial server
- `kuluu-next-p4j0` [fixture/tooling]: Provide verified Cargo provenance locking on Windows
- `kuluu-next-q8gx` [fixture/tooling]: Synthetic lobby and login provider for roster, rename, world list and settings-backup stat
- `kuluu-next-ucg3.19` [research/scoring]: Survey network HUD percentage response and recovery
- `kuluu-next-vxne.15` [research/scoring]: Observe model and clipping distance limits in Config
- `kuluu-next-vxne.6.5` [research/scoring]: Pair Config Weapon Effect with weapon-action visuals
- `kuluu-next-vxne.9.4` [research/scoring]: Observe Config Global Chat Language Filter ON/OFF effect
- `kuluu-next-w7m7` [fixture/tooling]: Synthetic fixture: start Erudite Moogle events 3637/3638 on the actor block that holds the
- `kuluu-next-yxn4.79` [research/scoring]: Text expander: 7F 80 case modes 1-4 (Kuluu only capitalises)

## Anomalies

- No listed Bead is closed. The task wording "closed Beads" does not match the data: 80 are open and 4 are in_progress.
- 59 of 84 Beads own no unsettled row, so most of the list needs no capture at all.
- Evidence paths absent from this checkout: `artifacts/parity-survey-61fc/` (g1, g3, g5, g6), `artifacts/survey-8409-c/ref1`, `artifacts/survey-d4e1/w8/`, `artifacts/survey-485f/w36/`, `artifacts/survey-19ec-tc1/clips.jsonl`, `artifacts/survey-f8a8-w51/`, `artifacts/survey-al1/`, `artifacts/parity-survey-e366p/b18/`. Rows that cite only these need a fresh reference trial.
- Four rows carry identity `october` and predate the November pin: two in B2 (F opens Log Window mode; Enter opens the full-screen log) and two in B3 (Log Out confirm prompt; /logout countdown).
- `docs/unverified-retrial-20261112.json` is the evidence for two 0v2r rows; its name marks them unverified.
- f6s0.27.2 owns nine `excluded` rows; they are not planned.
- B4 rows use identities `november-virtual-gamepad` and `november-virtual-gamepad-34d136d`. They need the patched reference build and a Kuluu pad-injection route.
- B11 level-up row uses `november-instrumented-audio`. Pair it with an instrumented-audio Kuluu capture.
