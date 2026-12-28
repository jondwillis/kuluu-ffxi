# Open effects and particle gaps, by zone

Author: survey-b64a-w14, 2026-12-27. Desk preparation only. No client, server, lease or build was used.
Social, chat, party, delivery and auction gaps are in [gap-two-client-survey-b64a-w14-20261227.md](gap-two-client-survey-b64a-w14-20261227.md).
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Kuluu `--menu-profile baseline`, 1280x720. `--timing` on both launchers.
Server data: `vendor/server` HEAD `73e01519`. DAT facts come from `build/game-installs/30261102_0`.
Every "Expect" line is a prediction from the named source. It is not an observation.
"Unchecked" marks a fact that only a live step can confirm.

## Common steps

- Lease a pair, claim the owner Bead, snapshot the `chars` rows.
- Use `pair_drive.py preflight`; match camera pose and Vana time before a burst.
- State paths: `entities[name=X]...`, `effect_draws`, `particles.<directory>.<id>.running`. Golden from the reference side only.
- Restore: `!costume 0`, `!delitem`, stop the synmob (`!synmob off`), release the local hold.

## Run order

A: one local hold in Cirdas Caverns (270) covers four gaps. B to G: one zone trip each. H: local night hold. I: no zone needed.

## A. Cirdas Caverns 270, local server

Why local: `synthetic_provider.py local N synmob --zone 270 --model <m>` seeds the mob; `!synmob hold <m>` fixes it in place.
It is synthetic-provider behaviour, not LSB behaviour. Pose of the recorded trials: `!pos -223 30.25 111 270`, rotation 0.

### A1. blureffect off on Atomos (`kuluu-next-3fzl`)
- Inputs: `!synmob hold 2325`; camera at a matched pose; capture; `/localsettings blureffect off` on both; capture; on again.
- Compare: outline ring and fixed ambient of the model, against on. Golden `atomos-blur-off`, path `chat`.
- Expect (`docs/atomos-rim-cause-implement-084c-w49-20261224.json`): off stops the outline (seen in Kuluu) and the ambient.
  The single gate for both in the reference is a static reading.

### A2. Cut-out texture under Shadows High (`kuluu-next-ctw2.3.1.5`)
- Mob: model 388 (Walking Tree, `data/zones/jugner_forest/mobs.yaml`). Desk scan of `ROM/5/46.DAT`: its DXT3 leaf textures
  have fully transparent texels (13.7 percent in `trent02`, 3 to 4 percent in the others).
- Inputs: Config > Misc > Shadows High on both; `!synmob hold 388` at 3 yalms; camera pitched down; capture.
- Compare: holes in the ground silhouette and its edge, by ratio on the shadow (method of the w386 record).
- Expect (static reading, `docs/ground-shadow-kinds-static-implement-084c-w386-20261225.json`): the reference draws solid; Kuluu shows holes.
  Unchecked: that the leaf triangles are large enough to see at 3 yalms.

### A3. Body tint from routine colour stages (`kuluu-next-dwfc.15`)
- Inputs: `!synmob hold` a humanoid mob, target it, `!injectaction 11 1456` (`injectaction <action> <animation>`; the actor is
  the GM, the target is the cursor target). Unchecked: that animation 1456 runs `clor` from this path, and on which actor.
  Capture a burst before, during and after, at a brightly lit spot.
- Compare: torso RGB, per frame. Golden `clor-tint`, path `effect_draws`.
- Expect (2026-12-20 `th6` reading): small change under dim ambient. Kuluu draws only alpha.

### A4. Normal melee hit with a player attacker (`kuluu-next-oloio`)
- Scored branch: a mob hitting a player runs `hit1` g010 to g013 in both (world-render row "Melee hit effect on the struck character").
- Left: the player attacks. `!synmob` (not `hold`), `/attack <t>`, make the mob unkillable.
- Inputs: `reference_particle_census.py --elements --routines` during 30 s of hits; Kuluu `particle_census` at the same rate.
  Sample faster than the hit lifetime (about 0.2 s); a 6 Hz census can miss it.
- Compare: generator names per hit on the mob (`hit1`, `damv`).
- Expect: conflicting. `docs/world-render-attohwa-pit-lighting-and-melee-hit-observations-survey-131d-w303-20261207.json` saw only
  `damv` as new reference rows while Kuluu ran g010 to g013. The injected hit of 2026-12-25 showed the same split.

## B. Batallia Downs 105: Ethereal Junction (`kuluu-next-b3hg`), shared

- Actor: npc 17207878 `Ethereal Junction` at (-636.72, -24.13, 404.17), model 2447, animation_sub 5 (`data/zones/batallia_downs/npcs.yaml`).
  Other zones hold the same model (Alzadaal 72 at (-113, -8, 113)). Earlier trials tried model 50, which is not this actor.
- Inputs: `!pos -630 -24 404 105`; orbit front, side and above over one full cycle (unchecked cycle length); capture bursts.
- Compare: dark faces, swirl, ground ring. Also check the frame against `artifacts/world-visual-20261108/ethereal-junction.png`.
- Expect: unknown. Unchecked: that the screenshot shows this actor, and that the NPC draws on the trial server (content `soa`).

## C. King Ranperre's Tomb 190: `ji` glyph textures (`kuluu-next-fk50.169`), shared

- Input found: zone effect directory `effe/190_/mt_d` (file 290) holds routines `mntr`, `moji`, `kill`; generators `moji`, `moj2`,
  `moj3` draw mesh `mtmj` with texture `m_dup ji`. The zone's event DAT `ROM/20/127.DAT` names `mntr` and `moji` in the block of actor
  17555994, events 11, 12 and 13. That actor is `Strange Apparatus` at (-260.01, 7.639, -142.053).
  The same pattern is in zone 191 (actor 17559917) and zone 200 (actor 17596803).
- Inputs: `!pos -260 7 -144 190`; target Strange Apparatus; Enter (event 11, `Strange_Apparatus.lua`); walk its options; capture
  the monitor. Trade path: event 13.
- Compare: glyph strokes, alpha, mirroring of the monitor text, in matched frames. Golden `strange-apparatus-glyphs`, path `chat`.
- Expect (decode notes on the Bead): text lines right-aligned as decoded. Unchecked: which option runs `moji`.
- Route that works (survey-1bba-w10, 2026-12-28): `!pos -260 7 -144 190`; `pair_drive.py face -260 7 -145 -260.01 -142.05`; `/targetnpc`;
  Enter and finish event 11; `!cs 13 0 0 1474 0 0 0 0 0`; Enter once on the first message, then wait. The monitor and `moji` run.
  The eighth value must be 0; with 190 the event prints a refusal and ends. Events 11 and 12 have no `moji`. Fix: `kuluu-next-fk50.242`.
- The Bead shows a claim by `implement-084c-w522` with no live lease. Check before you claim it.

## D. Bastok Mines 234: Survival Guide departure colour (`kuluu-next-f6s0.20.39`), shared

- Start: Survival Guide at (20, 0, -115) (`npcs.yaml`): `!pos 20 0 -117 234`. Register on the first talk; `!setgil 100000`.
- Inputs: the rows "Survival Guide: Bastok Mines to Zeruhn" (`npc.json`) give the menu route. Depart; burst from the confirm to the fade.
  Do it once watching the own character and once watching the partner depart.
- Compare: departing body RGB over frames 199 to 260 of sub0.
- Expect (`docs/effect-scheduler-opcodes-20-b2-56-20261221.json`): 0xB2 resets the tint to neutral. Kuluu logs it as unhandled.
  A visible change is not proven.

## E. West Ronfaure 100: Little Comet item motion (`kuluu-next-f6s0.38.4`), shared

- Start: `!pos 147 -49.7 116 100`; `!additem 4169 2`.
- Inputs: `/item "Little Comet" <me>` with `scripts/burst_capture.py` on a lightly loaded host. Control: one ordinary item use.
- Compare: motion start and length against the log line and the burst.
- Expect: unknown. The November record holds log and burst only.

## F. West Ronfaure 100: ranged weapon effects and sounds (`kuluu-next-f6s0.22.13`), shared with `lease.py acquire zone:100`

- Start: weapons: bow 17153 with arrow 17318; gun 21272 with bullet 17343; chakram 17284 (`item_equipment.sql`, `item_weapon.sql`;
  models 40, 143, 27). `!changejob RNG 99`. Stage a mob with `!mobhere <id>` unkillable.
- Inputs: `/ra <t>` from a side camera; burst at the shot; sound logs. `--sound` on both.
- Compare: muzzle flash, bow and throw effects, sound ids.
- Expect (Bead, 2026-12-26): reference runs `calg`, `hwso`, `lc03`, `ls03`, `shlg`, `daml`, `damv`, `ldad`, `sho1`, `lgot`;
  Kuluu `routine_census` listed none; no flash seen from behind. Wind-up timing already has a pending row on `implement-084c-stage39`.

## G. Behemoth's Dominion 127: thunder bolt distance (`kuluu-next-fk50.78`), local, `--why weather`

- Why local: `!setweather 14` changes the zone for everyone.
- Start: `!pos -270.985 -19.557 63.525 127`, rotation 0, default follow camera (pose of `docs/thunder-lightning-paired-observations-20261129.json`).
- Inputs: `!setweather 14`; capture 60 s on each; log each `thd1` element distance (reference generator element probe; Kuluu particle trace).
- Compare: bolt height, peak brightness, fade distance, at matched element distance.
- Expect (same record): reference strong to about 262 units, faint at 294 to 303, none at 308 or more. Kuluu looked smaller and dimmer.

## H. South Gustaberg 107: footmark element count (`kuluu-next-uv3r`), local, `--why time`

- Why local: night needs `!addtime`. Set the clock before login.
- Start: `!pos 580 2.5 -325 107` (sand row `docs/footstep-dust-sand-paired-observation-20261212.md`). Unchecked: the surface and pose of the
  original 2026-12-13 census.
- Inputs: Config > Misc. 2 > Footstep Effects ON; run forward 4.5 s; `reference_particle_census.py --elements` once solo and once paired.
- Compare: live element count and element ages, solo against paired, against Kuluu `particle_census`.
- Expect (gap basis): solo at most 9, 20 frames apart; paired peak 15 to 19. A host-load effect is possible.

## I. Any zone

### I1. Routine on an actor whose model is not loaded (`kuluu-next-dwfc.4.2`), local, synthetic provider
- Inputs: render one `0x00E` spawn and one `0x038` routine packet for the same actor and inject them with no delay
  (`synthetic_provider.py render` and `inject-command`). Unchecked: that the model load is still pending when the routine arrives;
  no registry fixture exists for this yet.
- Compare: routine skipped, or played late, after the model appears (`motion_trace.py`).
- Expect (`docs/home-point-bind-effect-research-20261202.md`, static): the reference skips it. Kuluu has no readiness check.

## Scored at this pass

- Opcode 0x78 with a kind 0x3D resource (`kuluu-next-3njr`): it is the footstep sound stage of the `dead` routine; paired row exists.

## Held by another session at writing

`kuluu-next-fk50.151` (particle sheet orientation, `implement-084c-w735`).
