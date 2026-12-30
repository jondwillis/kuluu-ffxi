# Sprite roll from the ordering key (sec3 0x59)

Read with `scripts/reference_function.py` from game build 2026-11-02, install `build/game-installs/30261102_0`.
Bead kuluu-next-fk50.274. This is a static read; no live read of an element's angle has checked it.

## Question

In the Selbina pier scene, what turns the four long rays of each lamp flare to its own angle?

## Data

Generators lt07 to lt14 of DAT 348 (`ROM/1/43.DAT`) link the D3M `ltcu` with a screen billboard (setup word 0x0001).
Their sec2 0x09 rotation is zero, and they carry no rotation variance, rate or track.
They carry sec2 0x30 -3 and sec3 0x59 with the floats 0.0872639 and 0, which is 5 degrees and 0.

## Rule

The element update (function 0x1004A980, jump table 0x1004E03C) has opcode 0x59 at 0x1004AF85.
It takes the element's ordering key (element field 0x12C), multiplies it by the first float and adds the second.
It takes `fmod` of that by one turn, subtracts half a turn, and stores it as the element's Z rotation (field 0xE8).
The third payload word is not read.

The ordering key is the one that sec3 0x5A reads (`ParticleGeneratorDef::order_key`).
For a lamp flare it is the view depth in yalms minus 3.
So the rays turn 5 degrees for each yalm of camera depth, and lamps at different depths show different angles.
It is not a random start angle or a spin over time.

## Reach

A scan of the sec3 sections of every DAT in the install found 380 generators with 0x59, in 44 files.
The rates run from 0.13 to 30 degrees for each yalm.
Most link a D3M named `ltcu`, `ligh`, `hit6`, `twnl`, `aria` or `lig2`.
None of them also carries a sec3 rotation updater or rotation track, so no order between the two exists in the data.

## Live check

Read element fields 0xE8 (Z rotation) and 0x12C (ordering key) of lt07 to lt14 in the reference with a fixed camera.
`scripts/reference_particle_census.py` does not report either field. Its `world_axes` show the drawn turn.
In Kuluu, take equal-camera frames and compare the ray angle of each lamp.
