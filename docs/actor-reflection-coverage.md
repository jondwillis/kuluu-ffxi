# Actor reflection coverage

The pinned executable composes texture stages before testing actor alpha against 69/255.
Testing the base texture alone removes most of the Veridical Conflux crystal.

The default reflective path uses these operations:

| Stage | Colour | Alpha |
| --- | --- | --- |
| Base | Texture × lit colour × 2 | Texture alpha × factor alpha × 2 |
| Reflection | Current colour + current alpha × reflection colour | Current alpha + reflection alpha |

The default `cubemap spec` texture has source alpha 119 or 136.
Its generated remaining cube faces have alpha 128.
Therefore, its reflection stage keeps every base texel above the actor alpha cutoff.
Low base alpha weights reflection colour; it does not produce holes in this material.

The native actor renderer carries this coverage policy per mesh section.
Both lit and depth passes preserve default reflective coverage.
Ordinary sections still test base alpha at 69/255.
Sections with custom reflection selectors retain their previous policy pending separate evidence.
Arrival reveal and actor opacity remain independent of this setting.
Reflection colour and particle glow require separate rendering work.

## Evidence scope

Observed reference commit: `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Game build: `30260903_0`, with the launcher baseline profile and retail DAT assets.
The test used Selbina's unnumbered Conflux, model 2321, file 52616 (`ROM5/8/92.DAT`).
Its `cryst2` texture has 53,381 of 65,536 texels below the raw alpha cutoff.
All eight mesh groups enable default reflection.

Ignored artifacts under `artifacts/conflux-material-20261102/` contain the reference frame and isolated draw log.
Draws 508–526 identify the crystal geometry and its texture-stage operations.
The tracked implementation contains no guest addresses, binary layouts, or copied game assets.
