# Equipment grid selection memory

The selected Equipment grid slot survives returning to Commands and closing the complete menu.
The pinned reference also retained Ring2 across same-character logout and login within one process.
A fresh process started on Main.
Cross-character behavior and persistence across process restarts remain unobserved.

`EquipmentUiPlugin` retains only the grid slot in a private process-local resource.
It observes the Equipment ancestor while item and storage submenus are active.
A newly opened, zero-initialized grid restores the saved slot before input and dynamic row preparation.
An explicitly selected nonzero slot takes precedence.

The observer uses `CommandMenuMemorySet`, after `EquipmentResetSet` and before `EquipmentInputSet`.
The native host already orders menu memory before keyboard dispatch.
The existing reset owner closes active Equipment menus outside the zone without clearing this memory.

Item cursor, viewport, pending instance and storage source remain separate `MenuStack` state.
Their existing reset on Equipment exit remains unchanged.
No disk preference, input handler, gear command owner or additional UI node is introduced.

Reference observations use commit `feca21f0ad3393a44d6b87f328949f805cecd60e`, retail DATs, verified baseline settings and 1280×720 captures.
The original rendered records and identities are under `artifacts/equipment-audit-20261103`.
