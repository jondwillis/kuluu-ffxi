# Home Point bind effect static research (2026-12-02)

Census gap 578: "Home Point: set home point bind effect appearance and timing". Owner Bead: `kuluu-next-f6s0.20`.
Worker: `survey-e1c4-zz43` (survey mode, static research only).

The scorecard row "Home Point: set home point" matched only the menu flow.
`docs/event-homepoint-live-observations.json` lists "Bind effect appearance and timing" as unverified.
This document records what the client data and the pinned executable say about that effect.
A live burst capture must still confirm the appearance and the timing. See [Live capture scene](#live-capture-scene).

## Provenance

| Item | Value |
| --- | --- |
| Host | JonathaMini8044.lan (Mac mini) |
| Reference | `reference/xi-on-anything` at `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, no local changes |
| Game | `build/game-installs/30261102_0` |
| FFXiMain.dll SHA-256 | `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb` |
| Code evidence | Recomp output for the unpacked DLL (image base `0x10000000`), read as evidence only |
| Data evidence | Event, model and sound DATs decoded with scratch scripts (not committed) |
| Server data | LSB trial server scripts and NPC records, used for identifiers only |
| Kuluu source | `main` at `9ac9e7d1` (read only) |
| Client launch | None. The host had no client capacity. No setting or profile applies. |

The earlier live trial (`docs/event-homepoint-live-observations.json`) used game `30261006_0` and reference `feca21f0`.
Only `30261102_0` is installed on this host. DAT equality between the two builds is not verified.

### Files read

| Content | Path under the game install | SHA-256 prefix |
| --- | --- | --- |
| Event DAT, Bastok Markets (zone 235) | `ROM/21/44.DAT` | `d4522597d72509e6` |
| Dialog DAT, Bastok Markets | `ROM/25/44.DAT` | `9aaca73d825a0437` |
| Home Point model, NPC file 1351 | `ROM/3/25.DAT` | `107a0ac5c7fe7e16` |
| Bind sound, SE 16023 | `sound/win/se/se016/se016023.spw` | `565abc348d1242ef` |
| Crystal hum, SE 9013 | `sound/win/se/se009/se009013.spw` | `c975e26c8c31d0b5` |

### Identities

| Item | Value | Source |
| --- | --- | --- |
| Zone | Bastok Markets, zone 235 | server zone data |
| NPC | Home Point #1, server id 17739860 (`0x010EB054`), actor index 84 | server `npcs.yaml`, earlier live trial |
| NPC look | standard model 51, so NPC model file 1351 | server `npcs.yaml`; Kuluu `look_resolver.rs` maps model `m` to file `m + 1300` |
| Event | 8700, in event DAT block 56 (actor 17739860) | event DAT |
| Block tags | 65535, 586, 587, 8700 | event DAT |
| Menu text | dialog 6501 (intro), 6502 (set confirmation) | event DAT immediates |
| Server finish handling | option low byte 1 sets the home point and sends "Home point set!" | server `globals/homepoint.lua` |

The server sends no effect packet for the bind. The client event bytecode starts the effect by itself.

## Reference behaviour

### Event bytecode

Event 8700 runs a menu loop. It shows "What will you do?" with QUERY (`0x24`) and QUERYWAIT (`0x25`).
Row 1 ("Set this as your home point") calls a subroutine. The subroutine does these steps in order:

1. It shows dialog 6501 and waits for confirmation (MESWAIT, `0x23`).
2. It asks dialog 6502 with QUERY. The default row is 1 ("No"). It waits with QUERYWAIT.
3. If the answer is "Yes" (row 0), it continues. "No" returns to the menu.
4. It disarms the cancel path (opcode `0x42`).
5. It writes the finish option 1 with two SETBITWORK (`0x40`) opcodes.
6. It runs SCHEDULOR (`0x2C`). Actor 1 is the event entity (the crystal). Actor 2 is the local player. The key is `bind`.
7. It sets a work flag and returns.
8. The loop head sees the flag and runs EXECEND (`0x21`). Then the event ends.

No WAITSCHEDULOR (`0x53`), emote or player motion follows the SCHEDULOR.

### Opcode semantics

These guest addresses locate the evidence in the recomp. They are locators, not contracts.

| Item | Guest address | Observed behaviour |
| --- | --- | --- |
| Event opcode dispatcher | `0x100BC280`, jump table `0x100BC960` | Dispatches opcodes `0x00` to `0xDA`. |
| SCHEDULOR `0x2C` | `0x100B4C20` | 13 bytes. Resolves two actor operands and a 4-byte key. Starts the routine. Does not yield. |
| EXECEND `0x21` | `0x100B34E0` | Marks the event as ended and yields the pass. |
| WAITSCHEDULOR `0x53` | `0x100B4E00` | Yields while the named routine plays. Event 8700 does not use it. |
| Generic actor routine start | `0x10084C30` (model virtual slot `0x298`) | Finds a Scheduler resource by key in the actor's own resource tree. Starts it with actor 1 as caster and actor 2 as target. |
| Player actor routine start | `0x100CEE40` (same slot) | Tries the player's own tree first. Falls back to the global resource tree. |
| Routine instance setup | `0x10056C70`, `0x100573E0` | Speed is 1.0. A 0.7 speed applies only when a fourth argument is set; SCHEDULOR does not set it. |
| Routine update | `0x10057E10` | Each frame subtracts the frame step from a delay accumulator. Runs stages while the accumulator is 0 or less. |
| Stage dispatch | `0x10057FB0`, jump table `0x1005DC1C` | Generator stage `0x02` finds a type 5 resource by key. Sound stage `0x0A` finds a `sep` resource by key. |

SCHEDULOR checks that both actors exist and are ready (bit 9 of the actor flags at `+0x120`).
If either check fails, it does nothing and gives no error. The event continues.

SCHEDULOR and EXECEND run in the same event pass.
The event ends at once. The bind routine continues on its own after the event ends.

### Routine clock

A tick is 1/60 s. The frame step is `max(60 / fps, 1)` ticks (see `docs/water-surface-research-20261202.md`, R3).
At 30 FPS the step is 2 ticks. At 60 FPS it is 1 tick.
Above 60 FPS the step stays at 1 tick per frame. Thus the reference plays routines faster than real time above 60 FPS.

A stage's delay gates the stages after it. A stage fires at the sum of the delays of the stages before it.

### The `bind` routine

The Home Point model file 1351 holds two Scheduler resources: `bind` and `aper`.
`aper` is the crystal's ambient look. It loops the hum (SE 9013) and shows the idle crystal generators. It is not part of the bind.

`bind` has a total delay of 58 ticks. Its stages, in order:

| Order | Stage | Resource | Delay (ticks) | Duration field | Attach | Fires at |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | start marker | none | 0 | none | none | tick 0 |
| 2 | sound on caster (`0x0A`) | `sep` `6023` → SE 16023, one-shot | 0 | 0 | caster (crystal) | tick 0 |
| 3 | generator (`0x02`) | `pou1`: mesh `pou1`, curve `p0ca` | 24 | 10 | 1 (source: crystal) | tick 0 |
| 4 | generator | `tub0`: texture `tubu`, tracks `t0ca`, `t0cg`, `t0cr`, `t0sx` | 0 | 34 | 2 (target: player) | tick 24 (0.40 s) |
| 5 | generator | `pou0`: mesh `pou1`, curve `p0ca`, track `t0cr` | 0 | 10 | 2 (target: player) | tick 24 |
| 6 | generator | `sil2`: mesh `sil `, curve `s1ca` | 34 | 10 | 2 (target: player) | tick 24 |
| 7 | end | none | none | none | none | tick 58 (0.97 s) |

SE 16023 is mono, 48000 Hz, 153856 samples. It plays for about 3.21 s and does not loop.

The attach values 1 and 2 come from Kuluu's legacy-cited `AttachType`. They are not verified against the recomp.
The meaning of the generator duration field is not verified.

### Ordered rule

When the player answers "Yes" to the set confirmation:

1. In the same event pass, the client writes finish option 1, starts `bind` on the crystal with the player as target, and ends the event.
2. At tick 0 the bind sound (SE 16023) starts at the crystal. The `pou1` generator starts on the crystal.
3. At tick 24 (0.40 s) three generators start on the player: `tub0`, `pou0` and `sil2`.
4. At tick 58 (0.97 s) the routine reaches its end stage. Particles that are still alive may remain until their own lifetimes end.
5. The sound ends at about 3.21 s.
6. The server reply "Home point set!" arrives after the finish packet. Its arrival does not gate the effect.

The event does not wait for the routine. The player regains control when the event ends, while the effect still plays.

## Kuluu current behaviour

Kuluu source at `9ac9e7d1`, read only.

| Area | Kuluu behaviour | Location |
| --- | --- | --- |
| Bytecode | Event 8700 "Yes" emits one `EventCue::ActorMotion` with the crystal, the player and key `bind`. A test covers it. | `ffxi-event/tests/home_point_bind.rs`, `ffxi-event/src/cue.rs` |
| Session | Maps the cue to `CutsceneCue::ActorMotion` and arms a pending motion hold (15 s maximum). | `kuluu-session/src/event_dialog.rs` |
| Routine lookup | Looks up the key in the actor's own routines only. It has no global-tree fallback. | `kuluu-render/src/scheduler_runtime.rs` (ActorMotion dispatch) |
| Failure path | Every failure writes `CutsceneMotionDone`, so the event does not stall. | same |
| Event end | A normal event end keeps unfinished event routines running. A reset removes them. | same |
| Stage timing | A stage fires at the sum of the prior delays. | `ffxi-dat/src/scheduler.rs` |
| Sound stage | Stage `0x0A` with 8 words decodes as sound on caster. | `ffxi-dat/src/scheduler.rs` |
| Attach | Attach 1 uses the caster joint point. Attach 2 uses the target joint point. | `ffxi-dat/src/particle_gen.rs`, `kuluu-render/src/particle_sim.rs` |
| Clock | Routine ticks are wall-clock elapsed seconds × 60. | `kuluu-render/src/scheduler_runtime.rs` (`stage_delay_60_fires_after_one_second`) |

The Kuluu structure agrees with the reference rule above. No Kuluu capture of the bind exists yet.

### Differences

| Difference | Reason class | Reasoning |
| --- | --- | --- |
| Clock: Kuluu uses wall-clock time. The reference uses `max(60 / fps, 1)` ticks per frame. | `undecided` | Equal at 30 and 60 FPS. Above 60 FPS the reference runs fast; that looks like a `reference-defect`. A human must choose. |
| Player-class SCHEDULOR has no global-tree fallback in Kuluu. | `needs-fix` | Does not affect the Home Point, because actor 1 is an NPC. It affects events where actor 1 is a player. |
| Readiness guard: Kuluu does not check the actor-ready flag. | `undecided` | Kuluu reports done when no entity exists. The effect of an unready but present actor is not known. |
| Attach meanings 1 and 2 rest on a legacy citation. | `undecided` | Needs recomp or live confirmation. |
| Generator duration semantics. | `undecided` | Needs recomp or live confirmation. |
| Pending motion hold after SCHEDULOR. | `undecided` | The reference does not wait after SCHEDULOR. Confirm that Kuluu does not delay EXECEND or the finish packet. |

## Open questions

1. Does the bind look match the static timeline? Record the crystal pulse at tick 0 and the player effect at tick 24.
2. Which attach points do the generators use? Confirm crystal for `pou1` and player for `tub0`, `pou0` and `sil2`.
3. What do the duration fields mean? Record when each generator's particles fade out.
4. Does the reference stop the routine when the event ends? Static evidence says no.
5. Does the sound play at the crystal position, with 3D attenuation?
6. In which frame does the client send finish option 1 (c2s `0x05B`), relative to the effect start?
7. Do the `30261006_0` DATs match `30261102_0` for files 1351 and the zone 235 event DAT?
8. Does the player regain movement before the effect ends?

## Live capture scene

Use this scene for a paired burst capture. It answers questions 1 to 6 and 8.

- Server: `xi-trial` (shared). The scene touches only the leased character's own home point.
- Character: a leased trial character in Bastok Markets that has Home Point #1 registered.
  Save the character's current home point first. Restore it after the trial and verify the restore.
- Position: stand 2 to 3 yalms from Home Point #1 (server id 17739860, near `-344, -10, -155`). Face the crystal.
- Camera: default third-person camera, with the crystal and the player both in frame.
- Reference: the launcher's baseline profile. Verify effective settings. Sound on.
- Kuluu: `scripts/run-client.py --graphics-profile saved` with matched settings. Sound on.
- Frame rates: one run at 60 FPS and one run at 30 FPS in each client.
- Inputs: touch the crystal, choose "Set this as your home point", confirm dialog 6501, move to "Yes", then press confirm.
- Capture: burst-capture at least 90 frames from the "Yes" keypress. Record audio for 3.5 s from the same point.
- Packets: run a packet listener. Record the frame of c2s `0x05B` (option 1) and of the "Home point set!" message.
- Movement: press a move key at about 0.5 s after "Yes". Record whether the player moves while the effect plays.

## Proposed follow-up work

These are proposals for the parent. Each needs its own Bead with an owner and checks.

- Paired burst re-trial of the row, with the scene above. Owner: survey.
- Attach type confirmation for generator attach values 1 and 2. Owner: the particle simulation in `kuluu-render` (`particle_sim.rs`).
- Routine clock step policy (`max(60 / fps, 1)` against wall clock), after a human decision. Owner: the scheduler runtime plugin in `kuluu-render`.
- Player-class SCHEDULOR fallback to the global Scheduler tree. Owner: ActorMotion dispatch in the scheduler runtime plugin.
- SCHEDULOR readiness guard. Owner: ActorMotion dispatch in the scheduler runtime plugin.
