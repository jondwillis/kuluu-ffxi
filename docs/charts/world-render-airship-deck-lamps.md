# Airship deck lamps (kuluu-next-fk50.223)

## Docked airship door lamps are unlit

Question: at the Port Bastok berth, what draws the flame and halo of the two door lamps in Kuluu, and why are they off in the reference?

Sources: ship model file 31004 (ROM/62/113.DAT, game 30261102_0), zone 236 file 336, frame `a3_kuluu.png` and census `c_dock.json`
in `artifacts/implement-d433-w256` (Kuluu `e5344e35b`), and static reading of the pinned reference (`4cb22de1`). Nothing was run.

### Owner

- The owners are generators `spl1` and `spl2` in directory `ship/splt` of file 31004. An earlier version of this chart named the `ship/hiku` generators. That was wrong.
- Both link the sprite sheet `splt` with texture `splt`: a warm four-point star with a bright centre. The Kuluu frame shows this star at both lamps.
- Setup: attach mode 1, joint 0, flag word `0x1000` (auto-run), element life 0, scale 0.35, no blend word (additive).
  Positions are (-3.5, -0.83, -2.31) and (-3.5, -0.83, 2.32). They have no time, weather or distance rule.
- The Kuluu census lists both, as kind `actor`, directory `splt`, with one live element each:
  (-32.65, 5.53, -75.57) and (-33.35, 5.53, -80.14).
- A pinhole camera behind the player (focal 860, x -45.4, yaw 0) puts them within 0.2 pixels of the lamps' screen x (523 and 843).
  Two points cannot prove a three-parameter fit, but the fitted camera is plausible and the texture agrees.
- The "flame" is inferred to be the bright star centre over the lamp glass of the hull mesh `fune`. No second generator is near.
- The stage 42 record says that no census row is near a lamp. That projection was wrong. No class of generator is missing from the census for these lamps:
  it walks every generator of the particle simulator. It does not list footmarks, water ripples, zone cloud sheets or zone point lights.

### Rule

1. The dynamic ship constructor (`0x100C41F0`, called only from the actor build `0x1008F740`) compares the ship's model selector with a table at `0x1035E648`.
   The table holds 0, 1, 2, 5 and 6, then -1. On a match it sets bit 1 of the actor record's word `+0x130` (`0x100849E0`), before it opens the model.
2. The model file is selector + `0x791C`. So the table names files 31004, 31005, 31006, 31009 and 31010: the five files that hold `spl1` and `spl2`.
3. The ship build (`0x100C4410`) then runs the model-load callback (`0x100C4290`), which calls the auto-run start (`0x10085060`).
   That start first reads bit 1 of `+0x130` through virtual slot `+0x124` (`0x10084A10`). When the bit is set, it returns and starts no generator.
4. The resume path (`0x10085020`) calls the same start, so it starts none either.
5. No routine of file 31004 names `spl1` or `spl2`, so they never start. Routine `main` names the other 12 auto-run generators of these files (the `hiku` exhaust), so they still run.
   Each ship sequence calls `main`, directly or through `mai1`.

The rule reads the model selector only. It has no time, weather, dock or distance condition: the lamps stay unlit in flight too, and all generators of the model are treated alike.

### Measured

At the Port Bastok berth both generators had one node, no instance and no element in the reference, in two readings
(`artifacts/implement-d433-w263/splt_ref_census.json`, `splt_ref_census2.json`; `docs/stage44-check-implement-d433-w263-20261227.json`).
The ship actor's bytes `+0xB0` to `+0xB3` were 0. The gate bit is in the actor record, not in the actor, so that reading agrees with the rule. The bit itself was not read.

### Actors that keep their start

- Carpenters' Landing barge, selector 16 (file 31020): not in the table. `effe/smk1` starts at model load, and the reference held 4 to 6 live elements.
- Ferries, selectors 3 and 4 (files 31007 and 31008): not in the table. Their wake generators start at model load, and their sequences end them. This is a reading, not a measurement.
- NPCs such as Enigmatic Footprints (model 2326): another constructor builds them, and the ship constructor is the only one that reads the table.
  The reference held four of its generators live (`docs/actor-auto-run-generator-observations-20261129.json`).

### Kuluu

`transport_effects_need_routine` (`ffxi-dat/src/vehicle.rs`) holds the table. The ship loader marks such a body with `NoModelLoadStarts`,
and `spawn_actor_auto_run_particles` then skips the model-load starts. Resource-build starts and routine starts do not change.

### Check

In Kuluu at zone 236 `!pos -40 9 -77.3` with the ship docked, the census lists no `splt` element and the lamps are unlit.
With the ship under way, the `hiku` exhaust still shows. At Carpenters' Landing `!pos -150 -5 38`, `effe/smk1` still holds 3 to 7 elements.
