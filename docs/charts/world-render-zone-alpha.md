# Alpha of a zone or model draw

Read with `scripts/reference_function.py` from game 30261102_0 (`FFXiMain.dll`, image base 0x10000000) and from the DAT files of the same install.
No client ran.

Scenario: `Zone pieces whose texture stores alpha above 0x80: overlay strength and cutout edge`.

## Question

How does the reference turn texture alpha and vertex alpha into the emitted alpha, for each class of draw?

## Rule

T is the stored texture alpha, V the stored vertex alpha, and F the factor alpha of the generator. Each is a byte divided by 255.

| Draw | Alpha |
| --- | --- |
| Zone piece | min(1, 4 T V) |
| Model of a generator | min(1, 4 F min(1, 2 T V)) |

- The zone draw clamps only the product. No factor takes part, and no small texture alpha becomes 0.
- The alpha is blended only for a piece with bit 31 of its count word.
- A model whose name starts with `_` is cut instead: a pixel stays when its alpha is above 0x60.
- The filter reads the stored texture alpha. So a cut edge moves outward when the solid texels store 0xFF and not 0x80.

## Data

A scan of all installed zone models read 125029 pieces: 28330 blended and 11007 cut ones with a readable texture.

- 239 placed cut pieces have a texture above 0x90. The Aht Urhgan forests, Oldton Movalpolos and Reisenjima bushes hold most of them.
- 1 blended ground patch in Meriphataud Mountains (`mel_gan2_coo1_m`, 4 places) has texture alpha 0xFF and vertex alpha 0x3F.
  Its alpha is 0.99. A clamp of the texture alone gives 0.49.
- 1 floor ring in zone 206 (`et_p02`) loses 0.20 on average with that clamp.
- The other placed pieces lose at most 0.03.

## Kuluu

Differed. The texture upload doubled the alpha, clamped it, and set values below 0x10 to 0. The shader then multiplied by the vertex alpha.
Now the zone texture keeps the stored alpha and the shader clamps the product. The depth pass has the same line.
The generator rule agrees; it has its own shader. Actors have a fixed test and are in the actor charts.

## Where

- Zone draw `f_1017df90`: bit 31 at piece `+0x20`; stage table MODULATE4X on alpha.
- Generator stages: notes of kuluu-next-y6mp.2.
- Evidence: `artifacts/implement-2d89-w328/zone-alpha/` (`placed.txt`, `mmb.json` and the scan scripts).
