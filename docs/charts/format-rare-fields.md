# Rare fields of the DAT formats

Read with `scripts/reference_function.py` from game 30261102_0 (`FFXiMain.dll`, image base 0x10000000) and from a scan of the DAT files of the same install.
No client ran. Each section answers one open question of the format audit.

## Bits 30 and 28 of a zone model piece

The count word of a piece holds flags in its high bits.

- Bit 30 matters only in the door and lift pass. With it, and while a special area is active, the piece takes the light and fog of that area.
- 14 installed pieces set it: the crystal models `ems0` to `ems5` of `ROM/0/62.DAT` and `ROM/0/100.DAT`.
  Generators draw those models. The door pass never does, so the bit has no effect.
- Bit 28 is stored, and no draw path reads it. 129 installed pieces set it.
- Kuluu: unused. It ignores both bits.
- Where: parser store `+0x22` (bit 30) and `+0x26` (bit 28); test in `f_10185370` at `0x1018566c`; caller `f_1017c3b0`.

## Order of the weekday and moon phase colours

- The weekday entry and the moon phase entry each multiply the stored element colour by the byte over 128, alpha included.
- Both factors act on the same stored colour, so their order changes the result by rounding only.
- The time and distance fade then multiplies the alpha, and that factor is at most 1.
- Kuluu: agrees. The rule was measured in `docs/celestial-modulate-observations-implement-084c-w30-20261224.json`.
  The rows `Moon disc tint at Selbina` for the weekdays are matched.
- Where: update commands `0x4E` at `0x1004DDB6` and `0x4F` at `0x1004DBEB`, both in `f_1004a980`.

## Generator header +0x60

- The field is a float: the time window of the generator. A scheduled stage writes its own duration over it.
- All 335703 installed generators store 0.
- Kuluu: unused. It reads the low half as an integer, which gives the same 0.
- Where: generator object `+0xD0`, for example `0x10049713`. Evidence: `artifacts/implement-2d89-w328/format/gen60.out`.

## Sound element +0x1B0 and +0x1B4

- `+0x1B0` is the near distance and `+0x1B4` the far distance, in yalms from the camera eye.
- The sound is full up to near, falls in a straight line to 0 at far, and is silent beyond it.
- A stored 0 takes a default: 3 for near and 30 for far.
- Creation command `0x4C` writes far from its first word and near from its second. The third word is not read.
- Kuluu: agrees, defaults included (`sfx_attenuation_calc3d`). Height and rail rules are in [Sound elements](effects-sound-rail-and-height.md).
- Where: command `0x100502D1`, update `f_100364e0`, distance `f_10036c70`, defaults `0x103526EC` (near) and `0x103526E8` (far).
