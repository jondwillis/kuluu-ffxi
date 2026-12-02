# Config > Effects: All effects during battle and Screen shaking

## Sources

- Census gaps 196 ("Config > Effects: All effects during battle toggle scope") and 486 ("Config > Effects: Screen shaking toggle controls the screen-shake effect").
- Owner Bead `kuluu-next-vxne.4`. Children: `vxne.4.2` (survey), `vxne.4.3` (camera shake), `vxne.4.4` (battle predicate bug).
- Actor `survey-e1c4-zf`, 2026-12-02, Mac mini. Static reading only. No client launch, no server use.
- Reference `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes. Game `30261102_0`, FFXiMain SHA-256 `d809ebe3...`.
- Read: `generated/all/funcs_*.c` disassembly comments and `generated/FFXiMain.unpacked.dll` data tables.
- Kuluu source read at `6a26b59d`: `kuluu-render/src/effect_filter.rs`, `kuluu-render/src/hud/config_page/list_pages.rs`, `kuluu/src/view_native/config_pages.rs`, `kuluu-render/src/particle_sim.rs`, `kuluu-render/src/rumble.rs`.
- Reused, not redone: `docs/controller-vibration-research-20261202.md` (Screen shaking also gates effect vibration).
- Reused observations: `docs/config-client-local-paired-observations-20261128.json` (case effects-scope), `docs/config-world-visuals-paired-observations-20261201.json` (w32), `docs/config-visuals-decisive-paired-observations-20261202.json` (w35), `docs/feature-census-october-config-effects.json` (defaults).
- Web search found no retail description of either row. Behaviour below comes from the binary and the stored trials.
- Guest addresses are provenance. The text describes behaviour in our own words. No recomp code is copied.

| Address | File:line | Role |
| --- | --- | --- |
| `0x10199940` | `funcs_028.c:47573` | Page open: reads option `0x92` into the page; row count 0x12 (18) |
| `0x10199960` | `funcs_028.c:47627` | Page close: writes the page word back to option `0x92` |
| `0x10199980` | `funcs_028.c:47669` | Row draw: bit set draws the ON state, clear draws OFF |
| `0x10199a50` | `funcs_028.c:48088` | Enter: flips the row's bit (two states only) |
| `0x1037abd0` | DLL data | Row table, 4 bytes per row: bit index, then string id `0x99`-`0xaa` |
| `0x100adee0` | `funcs_012.c:17491` | Effect admission predicate (bit 0 scope plus relation bits 1-16) |
| `0x100adf90` | `funcs_012.c:17966` | Source and target category mask |
| `0x10331184` | DLL data | Relation table: 17 entries of (bit, source mask, target mask) |
| `0x100adf70` | `funcs_012.c:17872` | Screen shaking predicate (bit 17) |
| `0x10087070` | `funcs_009.c:36610` | Exempt state that forces the shake on |
| `0x10059aec` | `funcs_005.c:78555` | Admission call in scheduler stage opcode 0x02 (particle generator start) |
| `0x100916cf` | `funcs_010.c:67780` | Admission call in the actor-attached effect path (source = target = actor) |
| `0x1009e05a` | `funcs_010.c:175627` | Admission call for routine `hov1` only (`funcs_010.c:175589`) |
| `0x1004c0e4` | `funcs_004.c:121030` | Shake predicate call in particle element opcode 0x5F |

## Findings

### 1. Rows, slots, choices, defaults

1. The page is one settings word, option `0x92` (146). Row *n* (0-17) is bit *n* (row table `0x1037abd0`).
2. Rows in order: All effects during battle (bit 0), You/Monster/Party/Non-party PC to you/monster/party/non-party PC (bits 1-16, source-major), Screen shaking (bit 17).
3. Each row has two choices, OFF and ON. Enter flips the bit (`0x10199a50`). A set bit shows ON (`0x10199980`).
4. The page reads the word on open and writes it on close (`0x10199940`, `0x10199960`).
5. Default: every row OFF, so the word is 0 (reference capture, `docs/feature-census-october-config-effects.json`).
6. Sense: ON removes. A relation row ON removes that relation's effects. Screen shaking ON stops the shake (w35: Quake shakes with the row OFF, not with it ON).

### 2. What the relation rows and bit 0 gate

Admission rule (`0x100adee0`), evaluated with the word, a source actor and a target actor:

1. Bit 0 set: when the local player's entity status (`+0x170`) is 1 (engaged) or 3 (dead), test the relation rows. Otherwise admit the effect.
2. Bit 0 clear: test the relation rows in every state.
3. Relation test: remove the effect when a set row matches both the source category and the target category.
4. The table entry for bit 17 has empty masks, so Screen shaking never removes an effect here.
5. Result: bit 0 alone removes nothing. It limits the sixteen relation rows to battle and death. It is a scope switch, not a filter.

Category mask (`0x100adf90`), source and target are classified the same way, first match wins:

1. You: the actor is the local player.
2. Monster: the entity flag word `+0x120` has bit 13 set.
3. Party: a pet (target index 0x700 or higher) whose owner entity has flag `+0x1d0` bit 2 (value 4); or a server id found in the own party list (`0x100e8cc0`/`0x100e8db0`).
4. Non-party PC: everything else. This includes NPCs without the monster flag, other pets, and a missing actor.

Consumers of the admission rule (each also needs a nonzero word):

1. Scheduler stage opcode 0x02, particle generator start (`0x10059aec`). The check runs once, when the stage runs. Only schedulers with field `+0x90` nonzero are checked. A rejected stage does not start its generator. Source and target come from the scheduler's actor list.
2. Actor-attached effects (`0x100916cf`), for actors with flag `+0x134` bit 0. Source and target are both the actor, so only the diagonal rows apply (You->you, Monster->monster, Party->party, Non-party PC->non-party PC).
3. Routine `hov1` (`0x1009e05a`) between two actors.

Producers: the rule does not know spell, ability or weapon skill types. Any scheduler particle stage with `+0x90` set is in scope, including weapon skills, spells, abilities and mob TP moves. Ambient and zone effects have no actor relation; their scope is unknown (open question 3).

Observed (stored trials):

- Out of battle, self Cure (8409-c): You->you ON keeps cast sparkles and removes the result ring and aura. All effects + You->you ON draws everything. All effects alone draws everything.
- In battle, Dia on a hare (w32): All effects + You->monster ON keeps the target sparkle idle and removes it engaged. All effects alone keeps it engaged.

### 3. Screen shaking (bit 17)

1. The only consumer is particle element opcode 0x5F (`0x1004c0e4`). When bit 17 is set, the whole element is skipped for that frame.
2. The skip removes the camera shake and the effect vibration from the same element (controller research, section 3A).
3. Bit 0 and the relation rows do not affect shake. The relation rows remove the shake only by removing its generator.
4. Exempt state (`0x10087070`): the shake runs even with the row ON when global byte `0x10488ff8` is set, or local entity flags `+0x128` bit 15, `+0x12c` bit 13 or check `0x100956c0(0xff)` hold. This is probably an event or cutscene state (unconfirmed).
5. Measured (w35): Quake with the row OFF gives a damped camera jitter, 82 of 486 frames nonzero, peak 0.0004. Row ON gives 0 frames. Fire gives 0 in both.
6. Shake strength, falloff and tick rules are in `kuluu-next-vxne.4.3`.

## Kuluu today

| Mechanism | Kuluu source | State |
| --- | --- | --- |
| 18 rows, OFF/ON, default OFF | `list_pages.rs:251-325` | Present; list presentation matched (scorecard) |
| Relation admission at particle stage start | `particle_sim.rs:1952` calls `EffectGate::removes` (`effect_filter.rs:116`) | Present; also checks `StageKind::GeneratorHandOff` |
| Cast routines exempt | `effect_filter.rs:120` (routine name starts `ca`) | Heuristic; reference exempts by scheduler `+0x90`, mapping unknown |
| Bit 0 scope | `config_pages.rs:363-383`, `effect_filter.rs:126-133` | Keyed on own `bt_target_id != 0`. That value does not change on engage (w35). Bug `vxne.4.4`: use `SceneSnapshot.self_server_status` 1 or 3 |
| Dead state (status 3) | none | Not considered |
| Categories | `effect_filter.rs:52-73` | Pets and NPCs return no category and are never removed. Reference classes them as party or non-party PC |
| Missing target | `effect_filter.rs:142` | Counts as the source category. Reference classes it as non-party PC |
| Actor-attached diagonal path and `hov1` | none found | Not consumed |
| Camera shake | none | Absent (`vxne.4.3`) |
| Bit 17 gate on vibration | `rumble.rs:91-111` checks only `settings.vibration` | Absent |
| Shake exempt state | none | Absent |

## Trial recipe

Rules: lease accounts, ports and the server with `scripts/lease.py` first. Use xi-trial with existing passive Forest Hares (no spawn). Lock xi-survey before any `!spawnmob` or `!mobhere`.

Identity and settings: reference baseline profile, 1280x720, effective settings saved. Kuluu `scripts/run-client.py --graphics-profile saved` with matched settings, 30 FPS. Record executable hashes and the Effects page on screen.

Fixture: two leased characters per client pair. A (observer, WHM/BLM 99, Dia 23, Cure 1, Quake 210, Fire 144) and B (partner, WHM 99). West Ronfaure open field, hare 8 or more yalms ahead, camera clear. Readbacks: reference `xi.game.entity(xi.game.player_index(),'Status')`; Kuluu `KULUU_ANIM_LOG=1` line `ANIM_STATUS self_server_status`.

Ordered inputs (each case: idle cast, then engage with `!exec player:engage(GetMobByID(<id>):getTargID())`, confirm status 1, cast again):

1. T1 all rows OFF: A casts Dia on the hare. Expect the sparkle both times (control).
2. T2 You->monster ON, All OFF: expect removal idle and engaged.
3. T3 You->monster ON, All ON: expect sparkle idle, removal engaged.
4. T4 All ON alone: expect sparkle idle and engaged.
5. T5 Party->you ON + All ON, A at status 3: set A HP to 0 with GM, then B (in party) casts Raise on A. Prediction: the Raise effect is removed. Repeat with All ON alone as the control. Records whether dead counts as battle.
6. T6 categories, All OFF: B out of party casts Cure on B with Non-party PC->non-party PC ON; then invite B and repeat with Party->party ON. Then B as SMN 99 summons Carbuncle and uses Healing Ruby; test Party->party and Non-party PC rows.
7. T7 mid-effect engage: start a long effect while idle with T3 rows, engage before it ends. Reference prediction: a running generator is not removed.
8. S1 Screen shaking: repeat w35 Quake/Fire OFF/ON on Kuluu once `vxne.4.3` lands. Add one Quake inside an event state to test the exemption, if a repeatable event is found.
9. S2 vibration: with a pad and `padmode000` fields 1, 2 and 6 on, poll guest `0x10456de0` during Quake with the row OFF and ON.
10. Restore every row to OFF on both clients. Restore DB fixture rows. Release leases.

Capture: frames every 0.1-0.2 s around each cast, status readbacks with timestamps, camera sampler (reference fields per w35, Kuluu `view_rotation_quat_xyzw`), Effects page screenshots, restoration proof.

## Proposed rows

Proposals only. They do not change `docs/parity-scorecard.json`. Family `config`.

| # | Scenario | Proposed status | Reason class | Owner |
| --- | --- | --- | --- | --- |
| P1 | Config > Effects: All effects during battle ON alone removes no battle effect, idle or engaged | add after the T4 pair; reference observed, Kuluu predicted to match | none if matched | `vxne.4` |
| P2 | Config > Effects: All effects ON with You->monster ON removes the Dia target effect only while the player is engaged | different (reference w32 observed; Kuluu predicate never arms) | `needs-fix` | `vxne.4.4` |
| P3 | Config > Effects: with All effects ON, relation rows also apply while the player is dead (status 3) | add after T5 | `undecided` | `vxne.4.4` |
| P4 | Config > Effects: a party member's pet counts as Party for relation rows | add after T6 (Kuluu never removes pet effects) | `needs-fix` if confirmed | `vxne.4` |
| P5 | Config > Effects: non-monster NPC actors count as Non-party PC for relation rows | add after a trial | `undecided` | `vxne.4` |
| P6 | Config > Effects: Screen shaking ON stops the Quake camera shake | different (reference w35; Kuluu has no shake) | `needs-fix` | `vxne.4.3` |
| P7 | Config > Effects: Screen shaking ON also stops effect controller vibration | add after S2 (Kuluu rumble ignores bit 17) | `needs-fix` if confirmed | `vxne.4.3` / `kuluu-next-6fme` |
| P8 | Config > Effects: Screen shaking ON does not stop the shake in the exempt event state | add after S1 | `undecided` | `vxne.4.3` |

Re-trial note: the existing row "Config > Effects: You->you and All effects during battle scope on a self Cure out of battle" is still `different`. Commit `1480c1b3` addressed it; the w34 Kuluu check agreed with the reference. Queue it for a paired re-trial.

Mechanisms that can be implemented alone:

1. M1 battle predicate: arm the relation rows on own server status 1 or 3 (`vxne.4.4`). Affects P2, P3.
2. M2 category classification: pets by owner and party, NPCs and missing actors as Non-party PC (P4, P5). Needs T6 first.
3. M3 extra admission consumers: the actor-attached diagonal path and routine `hov1`. Needs a census of which Kuluu effects map to them.
4. M4 camera shake from opcode 0x5F, gated by bit 17 (`vxne.4.3`, P6).
5. M5 bit 17 gate on the 0x5F vibration contribution in `RumblePlugin` (P7). Independent of M4.
6. M6 exempt state that forces shake (P8). Depends on M4 and on identifying the state.

## Open questions

1. What is scheduler field `+0x90`? Does it explain why cast routines are exempt? Kuluu uses a routine-name rule.
2. Which actor-flag `+0x134` bit 0 effects use the diagonal path, and what is `hov1`?
3. Do ambient or zone effects reach any admission call with a null actor? A null target would count as Non-party PC.
4. What does owner flag `+0x1d0` bit 2 mean for pets: owner in party, or owner is the player?
5. Does status 3 mean dead in this build, as the readback label says?
6. What sets the shake exempt state (`0x10488ff8`, entity flags)? Is it event or cutscene camera?
7. Does the monster flag (`+0x120` bit 13) also mark some NPCs or trusts? Trusts (alter egos) are party members in the roster but may carry the flag.
