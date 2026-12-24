# Self knockback and event door trigger map (static research, 2026-12-02)

Survey worker: survey-485f-h84. Mode: static research only. No client was launched. No lease was taken. No server state was changed.

## Identity

- Reference: `build/reference-november/generated`, xi-on-anything 4cb22de. Unpacked image `FFXiMain.unpacked.dll` sha256 prefix 9ffe724cc88e61a1.
- Game: install `build/game-installs/30261102_0`.
- Kuluu: commit 482dbbe2. The Kuluu files read are unchanged since f5187829.
- Server: xi-trial LandSandBoat image sha256:3177d4f6aeff, git commit 73e01519. Read only: `/server/data/zones/*/{mobs,npcs}.yaml`, `/server/scripts/zones/Port_Bastok/npcs/_6k8.lua`, `Heavens_Tower/npcs/_6q1.lua`, `Port_Jeuno/npcs/_6u4.lua`, `Lower_Jeuno/npcs/_6t2.lua`, `_6tc.lua`, `/server/scripts/enum/key_item.codegen.lua`, and the `mob_skills` and `mob_skill_lists` tables. LSB only gives a route. It is not a behaviour authority.
- Kuluu files read: `kuluu-session/src/session/mod.rs` (`decode_battle2_knockbacks`), `kuluu-render/src/scheduler_runtime.rs` (`dispatch_knockback_stages`, `tick_knockbacks`), `kuluu-render/src/ffxi_actor_render.rs` (`begin_knockback`, `advance_knockback`, `SelfKnockback`), `kuluu/src/view_native/input.rs` (knockback lock), `kuluu-render/src/zone_doors.rs` (`trigger_zone_doors`, `trigger_event_doors`).
- Event DAT scan: the scratch walker `artifacts/survey-485f/h80/evlib.py` (not in Git), with opcodes 0x4C, 0x4D, 0x4F, 0x8E, 0x8F and 0xAB added. It found 1894 reachable door-status hits.

## Trigger conventions

- Zone event DAT file = 5820 + zone. 0x4C and 0x4D act on the actor that owns the running block (VM state +2). A door opens in an event only when that event runs in the door's own block.
- Routes use GM commands on the worker's own leased character only. They do not change server time, weather, or shared NPCs or mobs.

## dwfc.7.7 Self knockback

### Wire

- s2c 0x028, per target result: `hitDistortion` (2 bits), then `knockback` (3 bits, level 0..7). Kuluu decodes both and skips Miss results (`decode_battle2_knockbacks`). It sends `AgentEvent::Knockbacks`.
- No follow-up packet carries the shove. The scheduler stage of kind Knockback (sub 0x5E) starts it. Its payload is u16 +8, s16 +0xA, f32 +0xC, f32 +0x10, f32 +0x14 (`docs/reference-citation-formats-scheduler-contracts.json`).

### Reference contract (static)

- Stage handlers 0x1005ac05/0x1005ac32 and 0x10060caa/0x10060ccb choose one of two paths.
  - **Level path** (stage u16 +8 == 0): 0x100aa8e0 takes the level (< 8) and reads 12-byte rows at 0x1035cc60. Each row has velocity, damper and timer. It then calls 0x100aa940.
  - **Authored path**: 0x100aa940 takes velocity, damper and timer from the stage fields. A nonzero s16 +0xA reverses the direction.
- Level table at 0x1035cc60 (velocity in yalms per 1/60 s tick, damper, timer ticks):

  | Level | Velocity | Damper | Timer | Total distance | Duration |
  |---|---|---|---|---|---|
  | 1 | 0.0833 | 0.075 | 5 | 1.41 y | 0.78 s |
  | 2 | 0.1667 | 0.15 | 5 | 1.76 y | 0.48 s |
  | 3 | 0.1667 | 0.15 | 10 | 2.59 y | 0.57 s |
  | 4 | 0.1667 | 0.15 | 18 | 3.93 y | 0.70 s |
  | 5 | 0.1667 | 0.125 | 30 | 6.15 y | 1.00 s |
  | 6 | 0.1667 | 0.1 | 35 | 7.31 y | 1.22 s |
  | 7 | 0.1667 | 0.05 | 45 | 10.61 y | 2.05 s |

- Motion: velocity stays constant while the timer runs. After that, each tick multiplies it by (1 − damper) until |v| < 0.003. A step is skipped while the victim is within 0.9 yalm of the source. Direction is 3D, from the source to the victim. Distance and duration do not depend on the stage duration on the level path. Totals in the table are computed from this model.
- Read again from the same generated C and unpacked image on 2026-12-24 (implement-084c-w50). These points refine the lines above.
  - Payload: u16 +8 selects the path. A nonzero s16 +0xA negates the velocity on both paths. The authored path takes velocity = f32 +0xC times 1/60 (0x1032c160), damper = f32 +0x10 and timer = f32 +0x14 ticks (0x1005ab90..0x1005ac05). A timer of 0 becomes 1 (0x100aaa76).
  - Order in one tick (0x100aab70): the timer drops by 1, the victim moves by the velocity, then the velocity decays if the timer is 0 or less. The shove ends when |v|^2 < 9e-6 (0x1032f83c). The level totals in the table follow from this order.
  - The 0.9 y floor applies only when the signed velocity is negative (0x100aabed, 0x100aac80). The step is skipped when the position after the step is within 0.9 y of the source position at shove start. A push away is never skipped.
  - Kuluu still reads +0xC as the knock-down clip length, an unverified research/xim lead. The reference reads it as the authored velocity.
  - A nonzero s16 +0xA also swaps the front clip `bf0?` and the rear clip `bb0?` (0x1005aba5..0x1005abe2).
- Input lock: 0x100a4140 increments entity +0x11c when the shove starts. 0x100a4160 decrements it when the shove ends. The knockback motion code calls both between 0x100a8f2c and 0x100a965f. A watchdog value 0x708 (1800 ticks, 30 s) is set at +0x11e.

### Kuluu handling

- `dispatch_knockback_stages` runs on StageKind::Knockback. It uses a 2D direction (target − source) and `animation_frames = stage.flinch_duration`. `begin_knockback` and `advance_knockback` move the actor level/16 yalm per frame for (animation frames + 8) frames, at 60 FPS, with no damping. Constants cite research/xim.
- `tick_knockbacks` moves the self shove into `SelfKnockback.pending`. `input.rs` lets the lock win over movement keys and passes the shove to the walker. The enhancement `enhanced-ignore-knockback-self` suppresses it.
- Differences from the reference: distance scales with the stage duration (L1 with a 20-frame stage: 1.75 y, reference 1.41 y; L7: 12.25 y, reference 10.61 y). Kuluu has no exponential tail, no 3D direction, no authored path, no reverse flag and no 0.9 y floor. The lock lasts for the frame count, not until the motion ends.

### Route

- **Best (xi-trial, natural).** Zone 100 West Ronfaure. Tunnel Worm (level 1, not aggressive). Its skill list holds Full-Force Blow (skill 424, knockback 1, single target, range 7) among 6 skills; the mob picks one at random.
  - Staging: use a low-level leased character with no weapon, or `!setplayerlevel` on that character, so the worm lives long enough to reach TP. Engage the worm alone and wait for Full-Force Blow. Restore the level afterwards.
  - Alternative: Walking Sapling in zone 106 North Gustaberg or 107 South Gustaberg. Sprout Spin (skill 685, knockback 2, AoE, range 15).
- **Forced (xi-survey only).** `!mobskill 424` or `!mobskill 685` on a claimed mob. This needs the server lock. Lock bundle kuluu-next-yzry already tracks dwfc.7.7. No new dependency is needed.
- Expected, reference: L1 shove of about 1.4 y in about 0.8 s, fast for 5 ticks then a long ease-out. Movement keys do nothing until the shove ends. L2 shove of about 1.8 y in about 0.5 s.
- Expected, Kuluu: constant-speed shove of about level × 1.75 y for a 20-frame stage, with no ease-out. Movement keys are locked for (animation frames + 8) frames.
- Capture: 60 FPS video in both clients with the victim and mob in frame. Record player position from the control port or the 0x015 position stream before and after. Hold a movement key during the shove to measure the lock. Record the 0x028 knockback level and the skill id.
- Server: xi-trial. No lock bundle for the natural route.

## dwfc.8.5 Event-opened door

### Reference contract (static)

- Writers: event opcodes 0x4C (0x100b6950) and 0x4D (0x100b6a00) write 8 and 9 to entity +0x174 (StatusEvent). They skip the write when entity +0x120 bit 0x4 is set (`docs/reference-citation-events-vm-contracts.json`).
- **The +0x120 bit 0x4 gate.** Opcode 0xAB (handler 0x100bac90, Kuluu `OP_RENDERFLAG`) sets and clears it on the block's own actor.
  - Sub 3 (0x100bad2a) sets bit 0x4. Width 2.
  - Sub 4 (0x100bad5b) waits while +0x174 == 0 and actor +0x1bc is busy. Then it clears bit 0x4. Width 2.
  - Sub 1 and 2 set and clear bit 0x2. Sub 5 and 6 set and clear bit 0x8.
- **Effective status.** 0x1008eb72 selects the status that drives an actor each frame:
  - It uses +0x16c (the wire status from s2c 0x00D/0x00E).
  - It uses +0x174 instead while actor +0x120 bit 7 is set and the event flag byte 0x104819a5 is nonzero.
  - When the selected value differs from +0x170 (applied status), the change path runs. 0x1008ba80 makes the same choice for the 0x10095680/0x100956a0 status predicates.
- **After the event.** The event teardown clears 0x104819a5 at 0x100ae87b. Zone reset clears it at 0x100939c7. The door then selects its wire status +0x16c again. If that differs from the applied event status, the change path runs and the door returns to the server state.
- **Commit exception.** 0x100ae3f0 loops over all 0x900 entity slots. For an entity with +0x138 bit 31 set, it copies +0x174 into +0x16c and +0x170, so the event state persists. Opcode 0x97 (0x100ba0c0) writes +0x138 and +0x13c of the entity at 0x1065dcbc only. The 0x00E path (0x1009ae81, 0x1009afc6) writes only bits below 31. A door that its event does not commit returns to its wire status.
- Packets: the door's s2c 0x00E status stays `close_door` (9) through the event. The event starts with s2c 0x032 (or 0x034 with parameters) naming the door NPC. It ends with the client's event-end c2s and the server's release. 0x038 and 0x030 are not used.

### Kuluu handling

- `trigger_event_doors` maps a Mount cue with `status_event` 8 or 9 to the open or close routine and stores `event_animation`.
- On CutsceneEnded, ZoneChanged or Disconnected, it only clears `event_animation`. It runs no routine.
- `trigger_zone_doors` acts only when the wire animation byte changes. The wire stays 9, so the door keeps the event pose until a new 0x00E value or a re-sighting.
- Kuluu does not model the 0xAB bit-0x4 gate (already a limit in `docs/reference-citation-events-vm-contracts.json`).

### Event-door candidates (scan)

Door blocks with an LSB trigger that starts the event directly:

| Zone | Door (npc id) | Event | Door ops | LSB condition |
|---|---|---|---|---|
| 236 Port Bastok | Departures Exit `_6k8` (17743957) | 141 | 0x4C only | key item 8 AIRSHIP_PASS and 200 gil |
| 242 Heavens Tower | Starway Stairway `_6q1` (17768475) | 105, 106 | 0x4C then 0x4D | Windurst citizen and key item 36 STARWAY_STAIRWAY_BAUBLE |
| 246 Port Jeuno | Departures Exit `_6u4` | 38 | 0x4C then 0x4D | key item 8 and 200 gil |

Event 141 in Port Bastok opens the door (0x4C at block offset 78), plays routines on the door (0x45 `c06i`, `fdo0`, `fdi0`), moves the player (0x47) and ends without 0x4D. It is the best test of the after-event state.

### Route

- **Best (xi-trial, own character only).** Port Bastok event 141.
  - Staging on the leased character: `!addkeyitem 8`; make sure it has at least 200 gil; `!zone 236`; `!pos -62 0.5 -8 236`. Face the Departures Exit door at (-59.26, 0.53, -7.92). Confirm the side before you trigger it.
  - Trigger: talk to the door. LSB starts event 141. It takes 200 gil if the player ends at x -58..-55.
  - Restore: `!delkeyitem 8`, restore gil if it was spent, and return the character to its fixture position.
- **Second (xi-trial).** Heavens Tower event 105 or 106. It needs nation Windurst on the leased character and `!addkeyitem 36`. It shows open then close inside the event.
- Expected, reference: the door swings open during event 141. After the event ends, the door returns to closed (wire status 9) with no new 0x00E. It is not yet known if it swings closed or snaps.
- Expected, Kuluu: the door swings open during the event and stays open after the event. It closes only after a later 0x00E change or a re-sighting.
- Capture: video of the door from event start to 10 s after the event ends, in both clients. Log s2c 0x032/0x034, 0x00E for npc 17743957, and the release. Record which block plays event 141.
- Server: xi-trial. No lock bundle.

## Open questions

1. dwfc.8.5: after the event ends, does the reference door play its close routine or snap closed? The static trace stops at the change path from 0x1008eb9a.
2. dwfc.8.5: the meaning of the 0x45 routines `c06i`, `fdo0` and `fdi0` that event 141 plays on the door. They may move the door leaves outside the status path.
3. dwfc.7.7: the trial must confirm the tick rate (1/60 s) and the 0.9 y floor. The floor also needs a close-range case.
4. dwfc.7.7: the authored path (stage u16 +8 != 0) and the reverse flag need a skill whose stage uses them. dwfc.7.4 covers reaction selection; this survey did not change its scope.
