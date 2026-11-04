# Equipment pending-item color

An inventory-first Equipment candidate awaiting a destination slot uses orange text.
This state must not reuse the generic cursor-gold color.
Pending presentation identifies an exact inventory reference and item number.
It overrides that row's normal, focused, or equipped color until the pending state clears.
Other item copies, icons, outlines, and cursor colors retain their existing behavior.

The observed reference uses original retail DATs and the pinned baseline profile.
`artifacts/equipment-reticle-20261103/reference/provenance.json` records settings, game and executable identities, patches, and scenario.
`hands-restore-candidate.png` shows Hume M Gloves pending with Hands empty.
Its draw log records the pending glyph modulation as `80804020`, versus equipped rows' `80509050`.
The same original inventory and pending state appear in `native/hands-pending100.png` under that evidence directory.
The native row remains gold at RGB (255,214,92).

`artifacts/equipment-palette-20261103/palette-observations.json` records reusable evidence and current identity checks.
The reference pending glyph crop has 261 bright orange samples, with median RGB (255,157,117).
The native crop has 328 bright samples, with median RGB (255,214,92).
Crop bounds and color filters are recorded for reproducibility.
The new semantic pending color targets the observed reference median.

Reuse EquipmentUiPlugin's existing text-color projection and the shared item text palette.
Retain its exact-instance matching and precedence; change only the selected palette role.
No input, command, layout, or font owner changes.

Acceptance requires a matched pending-gloves native capture at 100% UI scale.
Its bright-core RGB median must be within ten levels per channel of the recorded reference median.
The selected item must remain orange while pending and revert after cancellation or confirmation.
Confirm one gear action, original gear restoration, and no color leakage to unrelated items or cursor roles.
A projection test must cover exact identity, stale item numbers, precedence, and pending-state cleanup.
Existing Equipment interaction, caption, badge, and reticle checks must remain green.

This is a scoped palette correction, not numerical fidelity for whole glyphs or all item-list colors.
Reference glyph blending varies with its background and differs from the native font renderer.
Those broader font, blending, and equipped-color comparisons remain separate work.
