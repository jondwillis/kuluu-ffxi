# Equipment selected-cell reticle

The baseline Equipment grid shows one original DAT reticle on its selected cell.
Only grid focus shows it, including the pending-item destination step.
Item-list focus, Storage Options focus, and the storage modal hide it.
The underlying selected-cell tint remains visible while the reticle is hidden.

The source is `anc     anc_equi` from retail UI DAT 39542 (`ROM/119/51`).
All six frames contain the same four additive `menu    gauge` corners.
Together these span (-1,-1) through (33,33) relative to the cell origin.
Their source rectangle is (1,32,17,17), mirrored at each corner.
Their observed runtime vertex color is `0x91808080`.

A separate, normally alpha-blended `anc     anc` arrow spans (27,27) through (45,45).
Its authored corners are (38,45), (27,34), (45,38), and (34,27).
Its observed runtime vertex color is `0xc0808080`.
Source cells are (0,1), (0,22), (0,43), (32,1), (32,22), and (32,43), each 32 by 20.
Frames advance in this order, once per two baseline ticks: 15 steps per second and a 0.4-second cycle.
The animation clock continues across selection changes and temporary hiding.
Absolute initial phase is unspecified.
The reticle draws above icons and badges, extending outside its selected cell without changing layout or hit bounds.

Evidence is in `artifacts/equipment-reticle-20261103/`.
`reference/provenance.json` records the pinned commit, executable and game hashes, local patches, and settings provenance.
`reference/effective-settings.json` records the applied baseline settings.
The reference used retail DATs, empty overrides, control instrumentation, muted audio, and a 1280-by-720 viewport.
Readability began at its original GM0 pose and equipment on the local trial server.
`reference/steps.json` records ordered inputs, focus, equipment, and screenshots.
The original Hands item was temporarily unequipped, selected as a pending candidate, and restored before normal shutdown.

`static-timing-analysis.json` covers 120 consecutive frames.
The two-tick phase fit has MSE 0.00224; a one-tick fit has MSE 45.62.
Capture overhead produced 34.23 milliseconds per observed frame.
`input-phase-analysis.json` confirms continuous phase in all 91 stable visible frames across Sub, Range, Ear1, and item-pane hiding.
`dat-frame-map.json` confirms the ascending source-frame order.
`temporal-observations.json` summarizes these observations.
The four border corners remain static while the diagonal arrow animates.

Some initial captures entered menus before zone data finished or retained unexpected pointer focus.
Mislabelled `hands-grid`, `hands-unequipped`, and `hands-item-pending` are excluded.
`hands-grid-confirmed`, `hands-restore-candidate`, and `hands-original-restored` establish the corrected flow.

Acceptance requires native rendered checks at 100% and 150% UI scale.
Authored bounds must match within one logical pixel, with no extra layout extent or input owner.
The six frames, order, cadence, and continuous clock must match exactly.
Check keyboard and pointer selection, pending destination, item/header/modal hiding, close/reopen, and session teardown.
Existing icon, caption, badge, and menu-command behavior must remain intact.
Use the original additive and alpha policies without empirical color tuning.
Any remaining palette or whole-panel differences stay separately tracked.
