# Equipment header hover

Hovering Storage Options from the Equipment grid enters the full inventory pane without activating it.
Pane entry restores the remembered inventory cursor, including a remembered item row.
Further movement within the header selects cursor zero.
The grid selection remains remembered while its reticle hides.
Primary press does not activate Storage Options; release opens its modal after header focus is established.
Hover and press submit no equipment command.

Fresh baseline evidence is under `artifacts/equipment-header-hover-20261103/reference`.
`provenance.json` records reference pin, binary and game identities, patches, retail assets, muted audio, and viewport.
`effective-settings.json` records applied baseline settings.
Readability used original GM0, pose, and five equipment items on the local trial server.
Scenario readiness required original Defense 24 before menu input.
No fixtures, gear actions, or server settings changed.

Ordered scenarios in `steps.json` establish these transitions:

- Initial Main grid to header hover restores header focus in the full inventory pane.
- Keyboard Down three times selects Hume M Gloves, inventory row three.
- Pointer entry at Feet restores Main; further movement selects Feet.
- Header entry restores the Gloves row, despite the pointer lying over the header.
- Further header movement selects Storage Options.
- Primary hold retains inventory focus; release opens the storage modal.

The first-entry behavior matches the existing item-row pane-entry memory contract.
The native header handler currently returns early instead of applying that contract.
Reuse EquipmentUiPlugin and EquipmentInputSet; allow header hover through the existing pane-entry path.
Keep activation, captures, pending-item clearing, modal ownership, and the sole command dispatcher unchanged.
Do not change release behavior when no pointer motion established header focus; this scenario remains unobserved here.

Acceptance requires exact pane and remembered-cursor transitions after each settled input.
Native hover must hide the grid reticle and show exactly one item/header list pointer.
Primary hold must submit no activation; release must open one storage modal.
No equipment command or authoritative gear change is permitted.
Verify keyboard return, subsequent header motion, original equipment, and normal process exit.
This correction adds no layout or scale-dependent geometry.
