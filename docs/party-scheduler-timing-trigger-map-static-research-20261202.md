# Party, scheduler and timing trigger map (static research, 2026-12-02)

Survey worker: survey-485f-h81. Mode: static research only. No client was launched. No server state was changed.

This map makes six census gaps trialable by one later paired worker. It does not repeat the gaps that survey-485f-h80 owns (dwfc.5.1, 5.3, 5.6 to 5.13, 6.4). Those are in `docs/effects-cutscene-trigger-map-static-research-20261202.md`.

## Identity

- Host: MacBook. Static reads only.
- Reference: `build/reference-november/generated`, xi-on-anything 4cb22de.
- Game: install `build/game-installs/30261102_0`, FFXiMain.dll d809ebe3, unpacked image 9ffe724c.
- Kuluu source: `main` at c16bdfde. Read only.
- Server data: xi-trial `xidb` (read-only `SELECT`) and `/server/scripts/globals/transport.lua` (read only). LSB data finds routes only. It is not a behaviour authority.
- Scratch scanners: `/tmp/h81/` (not in Git). `scan.py` walks scheduler stages in every DAT. `fid.py` maps file ids to ROM paths. `pe.py` reads the unpacked DLL. `show.py` prints stage lists.
- Handler VAs for scheduler opcodes come from `docs/reference-citation-formats-scheduler-contracts.json` (FM-C4) unless a VA is given here.

## Conventions

- Spell effect file = 0xAF0 + spell_list animation. Ability effect file = 0x113C + animation.
- Scheduler stage: word0 = opcode and length, +4 delay (u16), +6 duration (u16), +8 name.
- Global system effect DAT `ROM/0/0.DAT` holds the casting aura loops and their stops.
- Race skeleton DATs `ROM/10/0.DAT` to `ROM/10/7.DAT` hold the release routines (`shwh`, `shbk`, `shit` and others).
- A "tick" is one sixtieth of a second. The reference frame pacer hands out ticks. Kuluu converts real time to ticks.
- All routes use GM commands on the worker's own two leased characters only. The two characters can party. No route changes server time, weather, or shared mobs or NPCs.

## Frame pacer facts used below

- Frame pacer 0x10012b05..0x10012c98 keeps a 4-sample mean of elapsed sixtieths. It truncates the mean and clamps it to [divisor, 20].
- `frame_dt` 0x10014cf0 returns max(game+0x28, 1.0). All scheduler, gauge and skeleton clocks read it.
- Truncation dilates game time under load. A frame that took 2.9 sixtieths is handed 2.
- The reference host `frame.c` offers `FFXI_FRAMELOG=1`. It logs fps, mean delta and the sixtieths handed out each second.
- `FFXI_FPS_LIMIT=n` caps frames. Divisor 0 runs 120 FPS at double game speed. "Uncapped" is a host option that substitutes the real dt. Neither is baseline.
- Kuluu: `kuluu-render/src/scheduler_runtime.rs` uses `ROUTINE_FPS` 60 (line 122) and `SKELETON_FRAME_DIVISOR` 2 (line 125). The tick is dt × `ROUTINE_FPS` (lines 426, 3147, 3437). `ffxi_actor_render.rs:126` uses `FRAME_RATE` 30 for motion playback (line 3473).
- Kuluu `kuluu-render/src/hud/preparation_clock.rs:62-65` samples millis × 0.06, truncates the mean and clamps it to [1, 20]. This copies the pacer rule for the cast gauge only.

## (a) dwfc.4.12 0x5F with two same-model actors

Question (FX-C3 Q3): does 0x5F stop the named resource on every actor, or only on the issuing actor? The 0x5F walk 0x10056EB0 does not filter by owner actor. Kuluu stops only the issuing actor's entry.

- **Primary trigger.** Two party characters cast white magic at overlapping times. Both are WHM1 and cast Cure (spell 1, effect file 0xAF0 + animation).
  - A starts Cure at t = 0. B starts Cure at about t = 1.0 s.
  - Both play the white casting aura loop `ner2` (generators `gn20`, `gn21`) from `ROM/0/0.DAT`.
  - A releases at about t = 2.0 s. A's release routine runs main → 0x3C `shwh` → `stwh` → 0x5F `ner2`.
- **Expected reference (if the walk is unfiltered).** B's white aura ends at A's release, about 1.0 s before B's own release at about 3.0 s.
- **Kuluu.** Only A's aura stops. B's aura continues until B's release.
- **Black variant.** Both cast Stone (BLM1). The chain is `stbk` → 0x5F `ner1`.
- **Secondary cases.** Two same-race characters fishing (`fsh*` loops). Scavenge (ability effect 4433, routine `proc`).
- **Measure.** B's aura visibility from A's release to B's release. Use high-cadence frames (at least 30 per second) of B in both clients. Record each cast start and release time from the chat log or packet log.
- **Route.** Any safe zone with room, for example West Ronfaure (zone 100) near the gate. Party A and B. `!changejob WHM 1` on each if needed. Target self or each other.
- Server: xi-trial. No lock bundle.

## (b) dwfc.5.14 0x3C child actor

Question: which actor does the 0x3C child routine run on? The Bead records it as a blocking target-side link that resolves on the parent's target, like 0x09. Kuluu (`ffxi-dat/src/scheduler.rs:940`) maps 0x3B and 0x3C both to `BlockingSubRoutine` and runs it on the caster.

- **Trigger.** A (WHM1) casts Cure on party member B.
- **Expected reference.** The 0x3C `shwh` child resolves on B. The release motion `shot`, the `eis4` effect and the `stwh` burst (`gn2s`, `gn20`, `gn21`) appear on B's side. The `ner2` stop then applies through the target.
- **Kuluu.** All of it plays on A.
- **Measure.**
  - Which character plays the `shot` motion and the burst.
  - Whose aura stops at the release.
  - Whether B's Cure sparkle (`tgt0`, main delay 3) waits for the child's 0x3B `wash` stage.
- **Alternative.** Protect (WHM7). `tgt0` is at delay 39. It needs `!setplayerlevel` or `!changejob WHM 7` on the worker's own character.
- **Single-character fallback.** Dia or Stone on a field mob. The mob skeleton has no `shwh`, so the reference must use 0x100CE480 or the global resource. Record what draws.
- Server: xi-trial. No lock bundle.

## (c) zm81 Party battle music inside and beyond 45 yalms

Question (FX-C3 Q7): which rule selects party battle music? It is resolved statically.

- **Reference rule.**
  - Function 0x1008db40 (nameplate colour and music flag) sets flag 0x10481c9c when a mob is claimed by the party and is within 45.0 yalms (constant 0x1032e6bc). The distance is the 3D distance from the local player.
  - Music slot selector 0x10093ede..0x10093f7b reads the flag. The flag is reset at 0x10096a36.
  - Engaged and in a party gives slot 3. Engaged solo gives slot 2. The flag also gives slot 3 while not engaged. Otherwise day (hours 6 to 17) gives slot 0 and night gives slot 1.
  - The other use of 45.0 at 0x100a859a is an angle. 0x1025037a is unrelated.
- **Kuluu.** `kuluu-render/src/audio.rs` matches structurally. `BATTLE_SOLO_SLOT` 2, `BATTLE_PARTY_SLOT` 3, `PARTY_CLAIM_MUSIC_RADIUS_YALMS` 45.0 (line 396). `party_claim_in_music_range` uses 3D distance < 45 and `nameplate_color::is_party_claimed`. `in_party` is party size > 1. Day hours are [6, 18). The paired trial must confirm the timing and the boundary.
- **Route.** West Ronfaure (zone 100). Party A and B. A engages a weak field mob and keeps it alive (low damage, or `!hp` on A only).
  - B does not engage. B stands at about 30 yalms from the mob, then walks out to about 60 yalms, then back.
  - Control: A claims solo (no party) and engages. Expect slot 2.
- **Expected.** B plays slot 3 (track 103 in this zone) inside 45 yalms. Beyond 45 yalms B plays the slot 0 or slot 1 field track for the current hour.
- **Measure.** B's track by recorded audio and the B-to-mob 3D distance at each switch. Kuluu logs the engage signals; the reference needs position readout from its control port.
- Server: xi-trial. No lock bundle.

## (d) dwfc.4 Scheduler and skeleton timing at 30, 60 and 120 FPS

Question: are routine and motion durations real time at each frame rate?

- **Reference clocks.**
  - Scheduler dispatcher 0x10057FB0 (table 0x1005DC1C) advances stage delay and duration by `frame_dt`.
  - Skeleton clock 0x1001a8e0 adds rate(+0x36) × 0.5 × speed(node+0x28) × `frame_dt`.
  - At divisor 1 (60 FPS) and divisor 2 (30 FPS) both run in real time when frames keep up.
  - Under load, the reference runs slower by handed/60 per second. `FFXI_FRAMELOG` shows that ratio.
- **Kuluu.** Routines use dt × 60 and motion uses dt × 30. Both stay real time under load. This is a difference only under load. Reason class: `undecided`. No Bead is filed.
- **Kuluu open point.** `ffxi-dat/src/anim.rs` `Mo2Animation` has a speed field. Its use in Kuluu playback is not checked here. The motion observable below covers it.
- **Observables.**
  - Cure gauge fill over time: about 75 % at 2.0 s at both 30 and 60 FPS (see (e)).
  - `at00` melee swing motion: 1.633 s.
  - Transport `ship` route (0x27 list): 2700 ticks = 45 s.
  - Load variant: reference with `FFXI_FPS_LIMIT=24` at divisor 2. Expected game speed is 80 % (24 frames × 2 ticks = 48 of 60).
- **Measure.** Wall-clock durations of the swing and the gauge with high-cadence frames, plus the reference `FFXI_FRAMELOG` lines for the same run.
- **Exclusion proposed: the 120 FPS reference arm.** Only "Uncapped" (a host option) or divisor 0 (double game speed) reaches 120 FPS. Neither is the baseline profile. Check Kuluu alone at 120 FPS for real-time durations.
- Server: xi-trial. No lock bundle.

## (e) ptu4 Cast-time bar against cast byte × 0.25 s

Question: is the Casting Time gauge duration the spell cast byte × 0.25 s? No.

- **Reference rule.**
  - Cast setter 0x1022c9e0 indexes the 100-byte spell record and reads byte +0xC. It multiplies the byte by 20 and calls the gauge open 0x1012d5d0 with mode 0.
  - Gauge update 0x1012d4f0 subtracts `frame_dt` each frame. So the full gauge lasts byte × 20 / 60 s.
  - The gauge opens at 0x1009e60f. It closes on spell completion at 0x1022ca30 and on action type 9 at 0x101f4b20.
  - The server finish therefore closes the gauge before it empties. Cure: byte 8, 160 ticks = 2.667 s full. The server `castTime` is 2000 ms, so the gauge closes at about 75 % plus round trip.
- **Other server cast times (read only).** Dia 1000, Banish 2000, Protect 1000, Fire 500, Stone 500 ms.
- **Kuluu.** The baseline matches. `preparation_lifecycle.rs:195-225` uses budget = preparation scalar × 20. A non-'ca' receipt ends the gauge. The scorecard row "menus-level-2: Magic: Casting Time gauge during a self-cast" is already matched (October identity).
  - `ffxi-dat/src/spell_info.rs` `CAST_UNIT_MS` 250 feeds only the action lock and the optional `enhanced-cast-bar` widget. That widget is a port addition outside the baseline.
- **Answers.** `docs/reference-citation-formats-misc-contracts.json` lines 428-434 and 1880-1964 mark the cast unit "open". The unit is 20 ticks (1/3 s) per cast byte.
- **Trigger and measure.** One character casts Cure, Dia and Fire at 30 and at 60 FPS. Record the gauge fill at close and the time to close. Expected close fill = 1 - (server castTime in ticks) / (cast byte × 20). Cure gives about 75 %. Read the Dia and Fire bytes from the spell DAT before the trial.
- No needs-fix Bead. Server: xi-trial. No lock bundle.

## (f) f6s0.30.1 Ferry and airship spline (kind 0x3E)

Question: what consumes kind 0x3E resources and where does the route play?

- **Reference consumer.** Scheduler stages 0x26 and 0x27, handler 0x1005C954. Stage 0x27 appears only in the transport DATs 31004 to 31025. Stage 0x26 ships in no installed DAT (scan of every DAT).
- **Selector.** Read the ship entity model word from the 0x00E entity update. The route DAT is 31004 + selector. Kuluu has `TRANSPORT_FILE_BASE` 0x791C (31004) in `ffxi-dat/src/vehicle.rs`. The xidb npc_list queries for the ship entities returned no rows, so record the selector during the trial.
- **Schedule (transport.lua).**
  - Selbina ferry arrives at Vana'diel minute 399 and departs at minute 479 of each 480-minute cycle (19.2 real minutes). Mhaura uses the same offsets.
  - `epochOffset` NEARING 265, DOCKING 290.
- **Route.** One character waits at the Selbina dock (zone 248) before minute 399. Board, ride the crossing (zone 220), and stay on board until the Mhaura dock (zone 249).
- **Measure.**
  - Vessel position and heading timeline along the 0x27 list in both clients.
  - Dock arrival time and the deck backdrop motion.
  - The route map view, compass and position text listed in the Bead.
- **Prior crossings.** w6 on 2026-11-14, survey-568a on 2026-11-22 and 2026-11-23, Manaclipper on 2026-11-28. Check their identities before reuse.
- **Exclusion proposed: stage 0x26.** It never ships in installed data.
- Server: xi-trial. No lock bundle. The crossing does not change server time.

## Lock server

No gap needs the lock server. All routes use the worker's own characters, real server time and stock spells.

## Run order for one paired worker

1. **Solo timing and cast (one character, 30 and 60 FPS).** (e) Cure, Dia and Fire gauge close fill. (d) `at00` swing and gauge fill. Then the reference `FFXI_FPS_LIMIT=24` load arm with `FFXI_FRAMELOG=1`. Kuluu alone at 120 FPS.
2. **Two-character party (West Ronfaure).** (a) overlapping Cure, then overlapping Stone. (b) A casts Cure on B, then Dia on a mob. (c) A engages, B walks 30 → 60 → 30 yalms; then the solo control.
3. **Transport crossing.** (f) Selbina to Mhaura, timed to minute 399. Also time the `ship` route for (d).

## Proposed exclusions

- dwfc.4: the 120 FPS reference arm. Only non-baseline host options reach it.
- f6s0.30.1: stage 0x26. No installed DAT contains it.
