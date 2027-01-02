# Equipment lists

Equipment uses ten logical rows, including the selectable storage header at row zero.
The header scrolls with the items.
A viewport below row zero displays ten item rows.

`MenuStack` owns the item selection, source, pending instance, and `equipment_viewport`.
The viewport survives full inventory, grid preview, filtered lists, and pending item handoffs while it still fits.
A list that Enter on a slot opens starts with the viewport at the top, and the cursor keeps its line in the window.
Closing Equipment resets its item selection and viewport.
Grid-slot reopening memory is a separate behavior.

Up and Down clamp at the list boundaries.
The viewport follows only when selection crosses an edge; reversing direction retains its position.
Left and Right move the viewport by ten rows, clamped to the available scroll range.
Selection moves by the actual viewport delta.
If the viewport cannot move, the page key selects the corresponding first or last entry.

A shorter list clamps the viewport before selection.
Selection shifts by that viewport movement, preserving its visible row where possible.
For example, full-list selection 13 at viewport 11 becomes selection 2 when Main has three candidates and its header.
Growing the list preserves the existing viewport and selection.

`menu::equipment_item_rows` provides membership, exact-instance actions, and display ordering.
Both dynamic-menu refresh and postactivation projection use this function.
Projection refreshes rows before reconciling selection, including the first frame after pending-item confirmation.

`EquipmentListSet` prepares row geometry and hit indices after activation and before presentation.
Native mouse dispatch runs before this set.
Each rendered row captures its logical hit index, so later keyboard movement cannot reinterpret an old pointer target.
The feature reuses the shared row, icon plate, highlight, and scrollbar components.
The shared dispatcher does not expose independent interaction selection (`kuluu-next-7m8.26`).

The observed baseline is reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e`, with retail DATs and baseline launcher settings.
Its game hash, muted executable identity, effective settings, and controlled input steps are archived in `artifacts/equipment-paging-controlled-20261103/`.
One persistent adapter connection maintains pointer ownership without emitting movement between keyboard steps.
Earlier exploratory cross-connection cursor counts are excluded.
The current reference titles this screen "Equipment".
The native regular UI font remains an intentional difference.
Equipment orders candidates by the DAT sort value, then item ID.
Each filtered list starts from physical inventory slot order; the header stays outside sorting.
Equal copies use the pinned reference's deterministic permutation, which can reorder their inventory indices.
The sort uses first-greatest suffix placement for up to eight entries and middle-pivot partitioning for longer lists.
Executable reference probes cover 150 permutations across lengths zero through 80.

`EquipmentOrderSet` prepares cached item sort values after snapshot ingestion and before native menu input and Equipment projection.
It reuses `ItemIconCache` to acquire the existing `ItemTable`; each new item value is read once.
Missing roots retry when available, and new inventory items load their values before projection.
Without readable metadata, the existing category/item fallback remains approximate.
The ordering correction applies to Equipment; Items Auto keeps its separate policy.
