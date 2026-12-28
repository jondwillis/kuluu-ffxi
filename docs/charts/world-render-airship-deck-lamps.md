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

1. The ship build (`0x100C4410`) passes the opened model file to the model-load callback (`0x100C4290`).
   The callback starts each auto-run generator with an actor attach mode (`0x10085060`), unless the actor is suspended or its state byte `+0xB2` has bit 1.
2. A generator whose elements have life 0 emits one element when its emission count is 0 (`0x1004A60E`). The element stays until something ends it.
3. The ship's routines `seq0`, `seq1`, `main`, `mai1`, `quit` and the `prop` routines never name `spl1` or `spl2`. So no stop stage and no catch-up rule ends them.
4. Kuluu applies the same start rule: `ActorAutoStart::of` and `spawn_actor_auto_run_particles` in `kuluu-render-effects/src/particle_sim.rs`.

By this reading, both generators run in the reference too. The recorded reference frames show no star. The static rule and the frames disagree.

### Unknowns

- Why the reference shows no star. Not checked: the ship's suspended state, the sprite lookup, the drawn position, and the order of the hull and the element.
- Do not remove `spl1` and `spl2` in Kuluu, or add a day or dock condition, before the check below. The file has no such condition.
  Files 31005, 31006, 31009 and 31010 have the same pair.

### One measurable check

In the reference at zone 236 `!pos -40 9 -77.3`, with the ship docked for more than 60 s and a frame of the unlit lamps:
`python3 scripts/reference_particle_census.py --port PORT --id splt --elements`.

- No instance: the start did not run. Read the ship actor's `+0xB2` and `+0xB3`.
- An instance with no element: the element creation failed.
- An element at another position: the attachment frame differs. Compare it with the two Kuluu positions above.
- An element at the lamp: the draw is hidden. Take a draw log and compare the order of the hull and the `splt` quad.
