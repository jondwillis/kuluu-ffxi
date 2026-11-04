# Compact stack-count numerals

The Items list uses original `font    fontshp` frames 16–25 for digits 0–9.
Each glyph occupies 9 × 11 logical pixels and includes its outline.
Digits advance eight pixels and paint from right to left, preserving their one-pixel overlap.
The count ends one pixel beyond the compact plate and starts three pixels below its top.
One-digit and two-digit counts share that right anchor.

Stackable items show their quantity, including one.
Nonstackable items with quantity one have no numeral.
The Items projection reuses the existing item stack-capacity metadata.
Unknown items retain the nonstackable default.

`StackCountArtPlugin` consumes `StackCount` labels marked with `CompactStackCount`.
It replaces their fallback text and outlines only after all ten atlas digits load.
Missing providers, unsupported labels, or omission of the plugin retain the fallback.
Other item grids keep their existing quantity presentation.
The authored overlay owns no input, inventory actions, or row layout.
It disappears with its source, scope marker, or visible count.

These observations use reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e`, with retail assets and baseline settings.
The executable SHA-256 is `4564f999b9ac97b10b15edda8dae421d0a91bf031bf1efa9396d1eedb1396dac`.
The game SHA-256 is `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.
Evidence in `artifacts/stack-count-glyphs-20261103` covers Earth Crystal quantities 1, 2, and 12, plus Hare Meat quantity 1.
Focused and unfocused rows retain the same numeral placement.
The captures do not establish placement for other grid sizes or counts exceeding two digits.
