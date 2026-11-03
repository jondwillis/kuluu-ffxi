# Equipment wardrobe badges

`EquipmentUiPlugin` owns the grid's wardrobe decorations. Each badge follows the equipped container and slot reference. The preview storage and item number do not determine its source.

The observed container mapping is `8, 10, 11, 12, 13, 14, 15, 16` for wardrobes 1 through 8. Inventory, empty equipment and unknown references have no badge.

The decoration combines two original DAT elements through `UiElementAtlas`:

| Part | Group | Frames | Size |
| --- | --- | --- | --- |
| Corner gradient | `menu    framesus` | 188, 189, 190, 191, 204, 205, 206, 207 | 16×16 |
| Numeral | `font    fontshp` | 17–24 | 9×11 |

The colors are blue, yellow, green, red, purple, light blue, white and black. The gradient loader preserves the corner's vertex modulation and rotation. The numeral contains its own dark edge. A shared contrasting text fallback covers unavailable art.

The pinned draw uses a common opacity multiplier of 1.5 on the client's 128-unit alpha scale.

The selected corner shifts one pixel upward and leftward; its numeral stays fixed. Both use absolute children above the item icon. They contribute no cell size or interaction target.

Updates follow current snapshot identity and menu focus. Cross-bag swaps replace the decoration. Unequip, absent references and screen closure hide it. Despawning a cell removes its children. The atlas retains shared sprite handles for later cells.

The baseline evidence used reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e`, retail-2026-09 DATs, verified baseline rendering settings and a 1280×720 viewport. All eight source numbers were equipped and captured on the same local character. Capture provenance and original draw records are under `artifacts/equipment-audit-20261103`.
