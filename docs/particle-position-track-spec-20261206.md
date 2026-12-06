# Particle position-track specification (Bead kuluu-next-fk50.118, 2026-12-06)

Evidence:

- Paired census `docs/kuluu-check-0x039-fk50111-impl-nam4-w90-20261206.json`, case "nam4 start" (reference pin `4cb22de`, game `30261102_0`).
- Static read of `build/reference-november` in `docs/reference-citation-formats-particle-gen2-contracts.json` (`native_contracts.position_tracks`, `native_contracts.samplers`).
- Confirmed for this Bead: eased sampler 0x100547a0 instruction comments, sec3 0x0F applier 0x1004b975, and the constants 0x1032961c = 1.0 and 0x10329a08 = 0.5 in `FFXiMain.unpacked.dll`.

No client was launched for this change.

## Record

A sec2 0x21, 0x22 or 0x23 KeyFrameValueSetup binds a keyframe track to the element position x, y or z.

| Payload offset | Field |
| --- | --- |
| +4 | Keyframe FourCC (chunk kind 0x19) |
| +8 | Flags word. `flags & 0xF` nonzero selects the eased curve. |

Shipped data uses nibble values 0 and 1 for position tracks. Higher bits (0x20, 0x40, 0x80) occur and do not change the curve.

## Sampling

- Progress is element age divided by element life, in frames.
- The applier (sec3 0x0F, 0x10, 0x11) samples the track with the key-0 value forced to 0.
- Each frame the position channel becomes the spawn-time channel value plus the sample. The spawn value includes the op 0x01 base and any spread.
- Values are in DAT units (yalms). Kuluu maps the offset through `vel_basis`, as for other DAT-frame values.

### Curves

Let `(t0, v0)` and `(t1, v1)` be the keys that bracket the progress `p`, and `f = (p - t0) / (t1 - t0)`.

- Linear (nibble 0): `w = f`.
- Eased (nibble nonzero): `w = 2f^2` while `f < 0.5`, else `w = 1 - 2(1 - f)^2`.
- Value: `(1 - w) * v0 + w * v1`.

The eased curve is a quadratic ease-in-out inside each segment. It passes through every key.

## Worked example: ROM9/0/9.DAT 4bl1

- Base x -480, life 1000 frames, x track `b4px` eased, keys (0, 0), (0.428, 30.88), (1.0, 28.0).
- Predicted x at ages 10, 168, 282, 356, 392: -479.97, -470.48, -456.31, -450.87, -449.56.
- Reference census at the same ages: -479.97, -470.5, -456.3, -450.85, -449.55.
- Before this change Kuluu replaced the channel with the absolute key value. The element moved linearly from -480 toward +30.88.

## Scope

- 7791 shipped position-track records in 5765 generators. 3201 records set the eased nibble.
- 4947 of those generators have a nonzero base or spread. Kuluu positions change where its spawn value is nonzero.
- Kuluu folds an unattached zone auto-run generator's base into the generator origin. For those, only spread changes the position.
- Routine-started and actor-attached generators keep the base in the spawn value. They change most, as 4bl1 did.
- Other keyframe tracks (scale, colour, alpha, rotation) still sample linearly. Their eased nibble is Bead kuluu-next-dwfc.5.12.

## Kuluu implementation

- `ffxi_dat::particle_gen::KeyFrameCurve` selects the curve. `KeyFrameTrack::sample_curve` samples it.
- `ParticleGeneratorDef::position_track_curves` holds the curve for each axis.
- `kuluu-render` `track_position` computes spawn + `vel_basis` * sample.
- Test: `particle_sim::tests::position_track` checks 4bl1 against the reference census (needs `FFXI_DAT_PATH`).

## Kuluu check

Repeat the nam4 and nam3 pairs in the evidence file. Expect 4bl1 x and 3os1/3bl1 y to follow the reference values within one frame of age.
