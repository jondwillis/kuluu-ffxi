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

- One pass of `lp00` lasts 59 frames, about one second. Elements are born at frames 0, 22 and 44
  (`bou2`) and 0, 25 and 50 (`bou3`) of a pass. The uneven spacing makes the summed alpha pulse.
- The reference keeps eight pillar actors. Each update moves them to the eight ring places that
  the camera direction selects. No undrawn pillar exists, and a new colour leaves none of the old.
- Both meshes author vertex byte 0x80. The reference doubles vertex bytes only for files read in
  the zone load, and it reads actor models on demand. A pillar thus uses 0x80/255.

The glow pulse in the reference comes from this data. Kuluu adds no wave of its own.

## Computed

A pixel model of a blue pillar at 70.5 px per yalm, minimum/median/maximum over a pass:

| Vertex colour | Glow above 20 percent | Core, green 150 or more (raw) or 190 or more (doubled) |
| --- | --- | --- |
| Doubled | 36/39/40 px | 6.2/7.8/9.2 px |
| Raw | 23/28/29 px | 2.2/3.8/4.8 px |

The doubled row equals the Kuluu build that lost the pulse. The raw row equals the reference.
A pillar holds about three live elements of each generator, so eight pillars hold about 24.

## Not established

- Whether the pillar loops run in phase. Kuluu starts all pillars on the same frame.
- The curtain between pillars is not part of these models. Kuluu keeps its screen estimate.
