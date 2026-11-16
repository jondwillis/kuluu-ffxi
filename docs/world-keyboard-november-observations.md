# November World confirmation observations

These observations supplement `world-keyboard-arbitration-observations.json`.
They cover one ordinary West Ronfaure scene, not all selection conditions.

The reference used commit `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` without local changes.
Its executable SHA-256 was `34e15b0104e885b7a808c309722ab278ffaebbda85f20050075d99fd5ff09f36`.
The game `FFXiMain.dll` SHA-256 was `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
The baseline settings matched their readback, with a 1280 × 720 window and empty overrides.

Shadecheck stood at approximately `(-432, -50.24, 368)` in West Ronfaure.
Initially, Enter selected an Orcish Fodder while no menu was open.
Escape cleared that selection; an ordinary 1.5-second Right input turned the view.
The guarded selection probe then reported inactive primary and secondary selections and no context callback.
Main Enter opened Commands with Chat, Magic, Abilities, Trust, and Items.
The probe still showed no active selection.
After Escape, Numpad Enter from the same bounded state opened those five rows as well.
These results establish the observed fallback in this scenario, not the absence of all nearby entities.
The reported player heading stayed zero despite the visible turn, so exact heading remains unqualified.

A Kuluu trial used existing executable SHA-256 `2730534749ed29ea` on the same game build.
Shadenative was staged at the same location and received the same turn input.
Main Enter selected Aaveleon; after Escape, Numpad Enter opened five-row Commands without a target.
The trials were sequential, and dynamic actors and exact heading equivalence were not established.
This comparison is diagnostic and does not establish a matched fidelity row.

The reference and Kuluu clients exited normally and their accounts went offline.
Each character's checked position and other staged fields were restored.
The reference probe, screenshots, settings, identities, and cleanup are recorded on the Bead.
The Kuluu build predates the current source; current-source verification remains open.
