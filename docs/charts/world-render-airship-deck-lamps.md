# Airship deck lamps (kuluu-next-fk50.223)

## Docked airship lamps are unlit

Question: at the Port Bastok berth, why are the flame and halo lamps off in the reference while Kuluu draws them?

Sources: ship model file 31004 (ROM/62/113.DAT, game 30261102_0), zone 236 file 336, the LSB `port_bastok` zone and NPC data,
and the reference catch-up rule in `docs/ship-sequence-seek-static-implement-084c-w610-20261226.json`. That rule was not read again here.

### Owner

- Zone file 336 has no generator within 22 yalms of the spot except three water generators (`t_ba/effe/esea`). The lamps are ship effects.
- File 31004, directory `ship/hiku`, holds lamp generators with flag word `0x1000` (auto-run). None is continuous.
  - Flame or glow, mesh `hik1`: `g000` (-15.9, 3.3, 13.7), `g00a` (-15.9, 3.3, -13.3), `g00b`, `g00c`, `g002`, `g02d`. Element life 120 to 240 frames.
  - Second layer, mesh `hik2`: `g04a` (-15.9, 3.3, 13.7), `g04b` (-14.9, 3.3, -13.3), `g04c`, `g04d`, `g03a`, `g03b`. Element life 50 frames.
- `g001`, `g01a` to `g01c`, and `g02a` to `g02c` are not auto-run; routine `mai1` starts them for a limited time.
- The berth is `[-36.458, 6.365, -77.322, 128]`; the ship is the entity with model word 0, so file 31004.

### Rule

1. Routine `ship/hiku/main` starts `g0s1` and the twelve auto-run generators. Routine `ship/hiku/quit` stops them (stage 2D; `g0s1` uses 1E).
2. Arrival `ship/even/seq0` calls `quit` at frame 0, calls `mai1` at frame 750 (which calls `main` at frame 770),
   and calls `quit` again at frame 1740. A client that watches the whole arrival therefore ends with the lamps off.
3. A docked ship keeps the arrival animation and arrival start stamp. A client that enters then is at least 870 frames late,
   past the 600-frame seek threshold, so the sequence runs in catch-up.
4. In catch-up, a stage 02 that names an auto-run generator ends the running instance. It starts a new one only if
   stage duration (0 in `main`) plus element life reaches the present frame. So from age 1011 on, no lamp generator is running.
   Between ages 870 and 1010, only the longer-life `hik1` generators can restart, and `quit` at 1740 ends them.

### Unknowns

- Which two of these generators are the two lamps in the recorded frames. The match rests on the flame-plus-halo look and the positions.
- The look of the `hik1` and `hik2` meshes; they were not decoded.
- Why Kuluu draws them. Kuluu code read at `a3f8b03f7` has the catch-up rule, inlines `mai1`, `main` and `quit`,
  and its stop stage addresses auto-run instances. The observed build `fec83f0f7` already contained the catch-up change.
  No static cause was found. Nothing was run.

### One measurable check

In Kuluu at zone 236 `!pos -40 9 -77.3`, with the ship docked for more than 60 s, send the agent command
`{"cmd":"particle_census","id":"g0"}`. Do this once after entering the zone while docked, and once after watching an arrival.

- The rule predicts no `g000`, `g00a`, `g04a` or `g04b` with `emitting` above 0.
- If they are emitting, the catch-up or stop stage is not applied. Log `dispatch_stop_particle_stages` and the auto-run start order.
- If they are absent but a flame still draws, the census without a filter names the true owner near the door.
