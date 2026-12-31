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
