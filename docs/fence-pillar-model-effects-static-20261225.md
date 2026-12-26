# Objective fence pillars are model effects

Source: static reading of the reference at pin 4cb22de1, game 30261102_0
(kuluu-next-f6s0.27.23.20), and the two DATs read with Kuluu's parser.

## Rule

- Each pillar of the s2c 0x075 fence is the effect of an NPC model: model 2446 (file 52741,
  ROM/322/125.DAT) when the fence is red, and model 2456 (file 52751, ROM/338/74.DAT) when blue.
- The `efon` routine starts the looping routine `lp00`. `lp00` runs generator `bou3` at frame 0
  and generator `bou2` at frame 59, each for 59 frames.
- `bou3` emits every 25 frames, scale (1.6, 2.4, 1.6), alpha blended, alpha track `b0ca`.
- `bou2` emits every 22 frames, scale (1.0, 2.2, 1.0), additive, alpha track `b1ca`.
- Both particle lives are 60 frames. Both meshes are crossed vertical planes centred on the
  floor point, so they face no camera.

The glow pulse in the reference comes from this data. Kuluu adds no wave of its own.

## Not established

- Whether the pillar loops run in phase. Kuluu starts all pillars on the same frame.
- Whether an undrawn pillar's effect keeps running. Kuluu keeps it running and hides the mesh.
- The curtain between pillars is not part of these models. Kuluu keeps its screen estimate.
