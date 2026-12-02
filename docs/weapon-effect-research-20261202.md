# Weapon Effect: static research (census gap 213)

Worker survey-e1c4-zg, 2026-12-02. Owner Bead `kuluu-next-vxne.6.5`.
Implementation Bead `kuluu-next-vxne.6.9`.
Static research only. No client was launched; the host was overloaded.
Guest addresses below are findings. They are not paired evidence.

## Sources

- Reference pin `reference/xi-on-anything` at
  `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`,
  build key `2026-11-02` (config_get `0x10194e20`, config_set `0x10194e00`).
- Recomp disassembly comments in `generated/all/funcs_*.c`. Jump tables
  read from `generated/FFXiMain.unpacked.dll`. Read as evidence only.
- Prior work reused, not repeated:
  - `kuluu-next-vxne.6.5` notes (survey-503c-w4b, 2026-11-29) and comments
    (survey-e1c4-wq, survey-485f-h31, survey-485f-w35).
  - Paired trial `docs/config-visuals-decisive-paired-observations-20261202.json`
    case `weapon-effect` (w35, Fermion Sword, WAR 99, West Ronfaure).
  - Two scorecard rows already scored from w35 (see Proposed rows).
  - `docs/config-world-visuals-paired-observations-20261201.json` (w32 null
    result with Spharai) and recipe `relic-weapon-glow` in
    `docs/trial-staging-recipes-20261201.json`.
- Kuluu source at `ad2a9111`.
- No web source was needed. Community entity-status names are hints only.

## Findings

### 1. Config slot, choices, default, page write

- The field is FsConfig option 190 (`0xbe`).
- Registration: `0x10196620`..`0x10196627` in `0x101951c0`
  (`funcs_028.c:23444`), through `0x10196a30`. The entry has type 4,
  range 0..1 and initial value 0.
- Values: 0 = ON (default), 1 = OFF.
- Page handler `0x1019cf90` (`funcs_028.c:71052`) owns Misc. 3. Choice ids
  1 and 2 select case `0x1019cfc1` (byte table `0x1019d0f0`, jump table
  `0x1019d0d4`). The case stores `choice != 1` with config_set
  (`0x1019cfc1`..`0x1019cfd0`). So choice 1 (ON) stores 0 and choice 2
  (OFF) stores 1. Ids 1 and 2 are the first field, which agrees with the
  Kuluu page order.
- Observer: `0x101aa330` registers `0x1019d1e0` for `0xbe`
  (`0x101aab74`..`0x101aab7e`, `funcs_029.c:79833`). That observer calls
  `0x1019d110`, which only mirrors the value into the Misc. page cache
  (case for `0xbe` stores to page `+0x20`). It is not a game applier.
- Result: a change takes no immediate game action. Game code polls the
  value at the next weapon draw.

### 2. What the option gates

All gate code is in `funcs_013.c`. Actor field `+0x840` holds one "armed"
bit per equipment slot (bits 8..17, slots 0..9) and one bit for the `!f`
pair (bit 18). Slot 0 is the main hand and slot 1 the sub hand.

- Draw start, `0x100d5fe0` (`funcs_013.c:168415`). If the slot is armed:
  - slot 0 names `!w01` (`0x31307721`), slot 1 names `!w11`
    (`0x31317721`); other slots return.
  - It reads option `0xbe` (`0x100d6017`). If the value is not 1 (ON), it
    starts the routine on the actor through `0x100cef00`.
  - With OFF, or after a successful start, it clears the armed bit
    (`0x100d6039`..`0x100d604c`). A failed start with ON leaves it armed.
- Sheathe start, `0x100d6180` (`funcs_013.c:169347`). If the slot is not
  armed, it starts `!w02` (slot 0) or `!w12` (slot 1) and, on success,
  sets the armed bit. It does not read option `0xbe`.
- Sheathe path, `0x100d60e0` (`funcs_013.c:168988`). It walks the actor
  scheduler list at `+0x674` and calls `0x1002c730(index, 1, arg)` on
  entries tagged `wep` plus the slot digit (`0x706577 | ('0'+slot)<<24`).
  Then it calls `0x100d6180`. `0x100d60c0` runs it for slots 0..8.
- Re-evaluate path, `0x100d5f10` (`funcs_013.c:167909`). Same walk with
  flag 0. Then, if the actor is drawn (`0x10084390` returns mode
  `+0x170 == 1`) and flag bit 6 of `[+0x70]+0x128` is clear, it calls the
  draw start. Otherwise it calls the sheathe start.
- Reload path, `0x100cf100` (`funcs_013.c:117492`), called from
  `0x1008c480` and `0x100973f0`. For slots 0..9: if `+0xb2 == 0`, the actor
  is drawn, vfunc `+0x320` is nonzero and `0x100d6240(slot)` is false, it
  calls the draw start. Otherwise it calls the sheathe start.
- `!f` pair, `0x100cf180` (`funcs_013.c:117780`), from `0x100cae60`
  (`0x100caf21`, when `+0x81c == 1`). If `0x100956c0(0xff)` is true it calls
  `0x100d6060` (`funcs_013.c:168692`): start `!f01` (`0x31306621`) on
  slot 0 when armed and the option is ON, then clear bit 18. Otherwise it
  calls `0x100d61f0` (`funcs_013.c:169571`): start `!f02` (`0x32306621`)
  when not armed, then set bit 18. `0x100956f0` tests entity mode
  `+0x170` against 6, `0x26`..`0x2b`, `0x32`..`0x35` and more. Community
  enums name these fishing states (hint only). This is likely a fishing
  rod effect. It is unobserved.

Consequences (source-derived):

- The gate has no local-player test. Every actor reads the observer's own
  setting, so OFF also hides other players' weapon glows at their next draw.
- OFF does not stop a loop that already runs. The loop ends on sheathe
  through the `wep` tag walk.
- OFF at draw clears the armed bit. ON then gives no glow until a sheathe
  re-arms the slot and a later draw starts it.
- The sheathe routines `!w02`/`!w12` are ungated. After an OFF draw the slot
  is unarmed, so the next sheathe still starts `!w02`. Any sheathe flash or
  sound in `!w02` is predicted to play with OFF.
- The gate functions have no weapon-skill branch. A weapon skill does not
  restart or stop the loop unless the action changes the drawn state.
  The weapon-skill visual itself is not gated by this option.
- Routines come from the weapon model DAT. h31 found them in 301 equipment
  DATs (41 slot/model pairs). Spharai (model 511) and Excalibur (model 320)
  have none, which explains the w32 null result.

Observed (w35 paired trial, reference only, Fermion Sword 20694 main hand):
sheathed shows no glow; draw shows a flash, then a looping white-blue blade
glow; OFF while drawn keeps the glow; redraw with OFF shows no glow; ON
without redraw shows no glow; ON plus redraw restores flash and glow;
sheathe removes the glow. This agrees with the static model above.

### 3. Kuluu today

- The field is `weapon_effect` in
  `kuluu-render/src/hud/config_page/pages/misc3.rs:7`, ON/OFF with ON as
  default. It is the first Misc. 3 field, as in the reference.
- The value lives in `ConfigFieldValues`
  (`kuluu-render/src/hud/config_page/mod.rs:346`). No system reads the key
  in `kuluu/` or `kuluu-render/`.
- `EngageRoutines` (`kuluu-render/src/ffxi_actor_render.rs:2411`) plays
  only the skeleton draw and sheathe routines `in n`/`out n`.
- The actor routine map comes from animation and battle DATs only
  (`derive_animation_sets`, `ffxi_actor_render.rs:369`..`399`). Weapon model
  DAT schedulers are not collected, so `!w01`/`!w02`/`!w11`/`!w12` cannot
  be looked up.
- Precedent for reuse: `kuluu-render/src/fishing_rod.rs:696` collects
  schedulers from a rod model DAT. `RoutineLookup::with_actor`
  (`kuluu-render/src/scheduler_runtime.rs:200`) accepts a per-actor map.
- No `!f01`/`!f02` handling exists.
- w35 confirmed the result: Kuluu draws Fermion Sword with no flash and no
  glow.

## Trial recipe

Fixture group `config-world-visuals`. Reuse the w35 staging
(`docs/config-visuals-decisive-paired-observations-20261202.json` fixture).
This recipe covers the cases w35 did not run.

1. Leases, alone first. Stop on "held by".
   `BEADS_ACTOR=survey-e1c4-zg python3 scripts/lease.py acquire --pool pair --note kuluu-next-vxne.6.5`.
   Take `server:lock` only if a map restart or mob insert is needed.
2. Settings. Reference: launcher baseline (`scripts/run-reference.py`),
   Minimum, 30 FPS; confirm Config pages on screen. Kuluu:
   `scripts/run-client.py`, Reference Minimum, 30 FPS, baseline profile.
   Record hashes, commits, host and settings. Keep Config Effects rows at
   their defaults.
3. Staging, leased characters only. Take a before-dump with
   `scripts/trial-staging/dump.sh`. Read `item_basic` flags for 20694
   (read-only) to learn if it is Rare. On each leased character:
   `!changejob WAR 99`, `!additem 20694`, equip main hand. For the sub hand:
   `!changejob NIN 99` and a second 20694 if not Rare; otherwise equip
   Fermion Sword in the sub hand with another sword in the main hand.
   Optional second item: Naegling `!additem 21621` (WAR 99, model 848).
   Go to West Ronfaure; pull a hare with `!mobhere`; make it unkillable
   and `NO_MOVE` as in w35. Set mob level before spawn if dynamic.
4. Inputs and captures, fixed camera, 30 Hz frame capture:
   - A. ON, sheathed 3 s; engage 5 s; sheathe; record the sheathe frames.
   - B. Weapon skill: `!exec player:setTP(3000)`, then Fast Blade. Capture
     from draw to 3 s after the skill.
   - C. OFF while drawn 5 s; sheathe and record any sheathe flash and the
     sound log; redraw 5 s.
   - D. Observer scope: reference OFF, Kuluu-side character draws its
     Fermion Sword. Capture the partner from the reference view. Repeat
     with reference ON and a fresh partner redraw.
   - E. Sub hand: NIN dual wield, ON, draw 5 s; check both blades.
   - F. Re-arm: ON after OFF draw, then zone out and back while sheathed;
     draw. Also unequip and re-equip while sheathed; draw.
   - G. Optional `!f01`: fish with a rod at a fishing spot, ON and OFF.
     Record any rod effect. Treat a null result as information.
5. Kuluu: repeat A to F with the same inputs.
6. Restore. Log out. Replay the restore from the before-dump; check the
   after-dump equals it. Restore both Config stores from copies. Release
   leases.

## Proposed rows

These are proposals. The owner Bead decides. The two existing rows stay:

- "Config > Misc. 3 Weapon Effect ON: ... Fermion Sword 20694 ... draw flash
  then a looping blade glow ... ends on sheathe": different, needs-fix,
  `kuluu-next-vxne.6.9`.
- "Config > Misc. 3 Weapon Effect OFF takes effect at the next draw ...":
  different, needs-fix, `kuluu-next-vxne.6.9`.

New proposals (family `config`; status is the expected observation):

| Scenario | Expected status | Reason class | Mechanism |
| --- | --- | --- | --- |
| Config > Misc. 3 Weapon Effect OFF hides another player's weapon glow at that player's next draw; the observer's setting decides | different | needs-fix | M4 |
| Config > Misc. 3 Weapon Effect ON: a sub-hand weapon with an effect routine (dual-wield Fermion Sword) glows on draw like the main hand | different | needs-fix | M2 |
| Config > Misc. 3 Weapon Effect OFF still plays the sheathe routine's flash and sound after an OFF draw | undecided until observed | undecided | M2 |
| Config > Misc. 3 Weapon Effect ON: a weapon skill keeps the drawn blade glow running without restarting it | different | needs-fix | M2 |
| Config > Misc. 3 Weapon Effect: zoning or re-equipping while sheathed re-arms the glow for the next draw | different | needs-fix | M5 |
| Config > Misc. 3 Weapon Effect gates the fishing-state rod routine `!f01` | undecided until observed | undecided | M6 |

Mechanisms, one per independently implementable piece:

- M1. Weapon model routine source. Collect schedulers from the main and sub
  weapon model DATs into a per-actor lookup, as `fishing_rod.rs` does.
  Prerequisite for M2 to M6.
- M2. Per-hand draw/sheathe state with one armed flag per hand. Draw starts
  `!w01`/`!w11` when armed and ON, then disarms. Sheathe ends running
  weapon-tagged instances and starts `!w02`/`!w12`, then arms.
- M3. Config gate. Read Weapon Effect only at the draw start. No applier
  on change. Existing OFF row.
- M4. Observer scope. Apply M2 and M3 to every actor with a weapon model,
  not only the local player.
- M5. Re-arm on reload. Re-evaluate both hands on zone-in, model reload and
  equipment change, per the drawn state.
- M6. Fishing `!f01`/`!f02` pair on slot 0, gated by the same option.

Cleanup for the Bead design: end owned weapon routines on sheathe, weapon
change, actor despawn, zone change and disconnect.

## Open questions

- Does the `!w02` sheathe flash and sound play after an OFF draw? Static
  code says yes.
- Does a weapon skill or a job ability change the drawn mode and so re-run
  the draw start? The weapon-skill path was not traced.
- What do `0x1002c730` flags 0 and 1 do to a tagged instance: stop at
  once, or fade through `!w00`?
- Does zoning in while drawn start the glow at once through `0x100cf100`?
- What are `+0xb2`, vfunc `+0x320`, `0x100d6240` and flag bit 6 of
  `[+0x70]+0x128` in the reload and re-evaluate paths?
- Which rod models carry `!f01`/`!f02`, and what is `+0x81c`? A scan of rod
  model DATs answers the first part.
- Is Fermion Sword 20694 Rare? This decides the dual-wield staging.
