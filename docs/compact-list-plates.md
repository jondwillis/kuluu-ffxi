# Compact item-list plates

## Reference observations

Items and Equipment draw ten 16-by-16 plates at an 18-pixel row pitch.
Equipment includes its Storage Options row in that count.
Empty plates retain two vertical pixels between neighboring rectangles.
Reference Items plate bounds begin at (18.5,52.5) and end at (34.5,230.5).
Focused Equipment uses the same relative geometry with a different panel origin.
Each plate samples the full original 32-by-32 DXT1 `menu    itemslot` texture.
`menu    framesus` frame 6 contains the ten authored plate quads.

Evidence and identities are recorded under `artifacts/equipment-row-plates-20261103`.
`reference-plate-quads.json` records all ten rectangles in each reference menu.
`research-verification.json` records baseline settings, game and executable hashes, local patches, and native before-state.
The comparison used original gear, retail assets, 1280-by-720 viewports, muted audio, and separate local accounts.
Both clients exited normally without gear or server changes.
The initial Magic and earlier Status captures are excluded; confirmed Items captures use observed root index three.

`texture-fit.json` compares the decoded source with the last empty Items plate.
Bilinear source sampling and gamma-space alpha blending give MSE 0.408 against the captured pixels.
The observed runtime alpha is 97/255 before texture-alpha MODULATE2X.
The existing atlas uses the authored alpha, producing 192/255 versus the observed 194/255 after modulation.
That existing conversion gives MSE 1.546 and remains unchanged.
Normal plate compositing must use gamma-space alpha over the panel body.
A linear-light blend would introduce a brightness regression.

## Kuluu presentation

`ListCursorPlugin` draws the shared Bevy fill and bevel on compact slots in the baseline profile.
The November Mog Case reference shows ten gray squares in the empty pane and item icons beside the occupied rows.
Moving focus emphasizes the active slot and row while the empty slots retain their bevels.
`ClientDatArtPlugin` selects the original normal plate through `UiElementAtlas` for comparison.
Add explicit compact constructors for Items and Equipment; retain the unobserved Trade geometry and appearance.
The compact slot allocates 16 pixels; its row and hit region retain 18 pixels.
A two-pixel horizontal gap places the label beside the icon.
Items removes its extra two-pixel inter-row gap, which currently produces a 20-pixel pitch.
Its list frame uses a three-pixel top inset instead of the existing eight-pixel inset.
That moves the first plate from y57 to y52, matching the observed y52.5 origin.
Render item icons at 16 pixels, preserving their identity, focus gain, counts, and existing origin cancellation.
Equipment icon placement becomes absolute so its bitmap covers the compact plate instead of overflowing the border content box.
The existing selected-slot CSS colors and icon gain remain owned by the cursor plugin.
In the comparison profile, normal DAT plates replace the Bevy decoration after complete resources arrive.
Focused slots retain their existing focus rendering; the new normal plate hides for that state.

A shared UiAlphaMaterial performs the original gamma-space alpha composite against the nearest panel's mean body.
The chrome provider owns body sampling; asset loading never guesses a scene-dependent color.
The normal plate is noninteractive and contributes no flex size.
Parent teardown removes decorations, and late providers retry without duplicate owners.
Missing material or DAT providers preserve the compact CSS fallback.

Acceptance requires ten 16-pixel plates at an 18-pixel pitch in native Equipment full/filtered lists and Items.
Plate sizes and relative pitch must match exactly; existing panel origins may differ by at most two logical pixels.
Check bottom rows, focused/unfocused states, icons, text clipping, counts, pointer selection, and close/reopen at 100% and 150% scales.
For the client-DAT comparison, normal empty-plate core colors must remain within five RGB levels of the gamma-space source composite.
Verify late providers, one decoration per slot, unchanged Trade construction, viewport behavior, and session cleanup.
Record broader panel-origin, focused-art, font, and palette differences separately instead of claiming whole-window fidelity.
