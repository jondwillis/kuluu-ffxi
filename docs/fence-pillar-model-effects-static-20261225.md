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

- `lp00` is 59 frames long and starts again after 62 frames, 1.06 s at the reference's 34.2 ms update
  (docs/routine-loop-pass-length-implement-2d89-w218-20261229.json). Elements are born at frames 0, 22 and 44
  (`bou2`) and 0, 25 and 50 (`bou3`) of a pass. The uneven spacing makes the summed alpha pulse.
- The reference keeps eight pillar actors. Each update moves them to the eight ring places that
  the camera direction selects. No undrawn pillar exists, and a new colour leaves none of the old.
- Both meshes author vertex byte 0x80. The reference doubles vertex bytes only for files read in
  the zone load, and it reads actor models on demand. A pillar thus uses 0x80/255.

The glow pulse in the reference comes from this data. Kuluu adds no wave of its own.

## Mog House furnishings

Source: static reading of the reference, game 30261102_0 (kuluu-next-dwfc.25). Not run live.

- A resource file is read and its meshes are prepared in one synchronous call (VA 0x100731B0).
  The mesh load pass doubles vertex bytes only while the zone renderer's zone-read flag is set.
- That flag is set and cleared by the zone DAT read (VA 0x10179D90).
- A furnishing actor reads its model file when it is made (VA 0x101CE980). The room's per-frame
  update (VA 0x101D5FF0, in the in-game state) or Layout makes it, once an item is placed.
- The room's constructor reads only the furnishing table (file 0x809A, VA 0x101D46F0).
- Furnishing models are thus read on demand, and their effect meshes keep the authored bytes.
  A plant's model is read the same way (VA 0x101CF030).

## Computed

A pixel model of a blue pillar at 70.5 px per yalm, minimum/median/maximum over a pass:

| Vertex colour | Glow above 20 percent | Core, green 150 or more (raw) or 190 or more (doubled) |
| --- | --- | --- |
| Doubled | 36/39/40 px | 6.2/7.8/9.2 px |
| Raw | 23/28/29 px | 2.2/3.8/4.8 px |

The doubled row equals the Kuluu build that lost the pulse. The raw row equals the reference.
A pillar holds about three live elements of each generator, so eight pillars hold about 24.

## Not established

- Why the outer halo of `bou3` is about 20 percent weaker in the reference than the pixel model.
- The curtain between pillars is not part of these models. Kuluu keeps its screen estimate.
