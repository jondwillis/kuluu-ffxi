# Inline elemental symbols in item descriptions

Retail item descriptions encode elemental symbols as two-byte sequences.
The observed prefix is `EF`, followed by the element code below.
These sequences represent images, rather than printable Latin characters.

| Bytes | Element | `font    usgaiji` index | Texture |
| --- | --- | --- | --- |
| `EF 1F` | Fire | 0 | `font    elfire` |
| `EF 20` | Ice | 1 | `font    elice` |
| `EF 21` | Wind | 2 | `font    elwind` |
| `EF 22` | Earth | 3 | `font    elearth` |
| `EF 23` | Lightning | 4 | `font    elthunde` |
| `EF 24` | Water | 5 | `font    elwater` |
| `EF 25` | Light | 6 | `font    elholy` |
| `EF 26` | Dark | 7 | `font    eldark` |

The original group and textures reside in UI DAT file ID `39542`.
Each observed component has corners `(0,0)`, `(16,0)`, `(0,16)`, and `(16,16)`.
Its texture region covers the complete 16×16 image without flipping.

## Placement and blending

At 1280×720, each symbol draws a 16×16 logical-pixel quad and advances the text cursor by 16 pixels.
The following sign or digit begins at the quad's right edge.
The symbol's quad top matches the surrounding text glyph quads, rather than their visible ink bounds.
The observed text-row pitch is 16 pixels.

The Snowman Cap Equipment card draws Fire at `230.5..246.5 × 275.5..291.5`.
The following minus glyph starts at `246.5`.
Ice draws at `279.5..295.5 × 275.5..291.5`.
The Items card uses the same dimensions and relative alignment at a different dock position.

The draw records use neutral RGB with vertex color `c0808080` and source-alpha/inverse-source-alpha blending.
The texture stages modulate color and alpha by two.
The DAT components store `7f7f7f7f`; the existing shape loader's color adjustments produce the observed vertex color.
The full atlas element loader applies these adjustments, unlike an unmodulated raw sprite crop.

Signs, numbers, spaces, and ordinary prose remain text around the symbols.
For example, Snowman Cap describes `DEF:1`, Fire `-12`, Ice `+12`, then its ordinary enchantment line.
Symbol decoding does not change these values or their signs.

## Evidence and limits

The executable reference is commit `feca21f0ad3393a44d6b87f328949f805cecd60e` with its recorded control, pointer, and audio adapters.
It used retail DATs, verified baseline graphics, muted audio, and 1280×720 output.
Executable, game, and adapter hashes are archived under `artifacts/item-inline-elements-20261103/`.

Snowman Cap covers negative Fire and positive Ice.
Carpenter's Smock covers Wind and Earth; Tanner's Cuffs covers Lightning and Dark.
Bronze Moogle Belt covers Water, and Shaded Spectacles covers Light.
Equipment and Items captures, draw records, and independent DAT metadata corroborate the mapping.

These observations do not establish unknown control codes, other locale encodings, or symbol wrapping within long prose.
Native fallback and malformed-input contracts require independent specification.
Native implementation and rendered parity remain separate acceptance work.
