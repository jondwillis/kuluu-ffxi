# Southern San d’Oria map marker actions

The November reference retained the last chosen submenu row across empty and placed slots. Deleting a marker retained its name.

The Mac mini ran unmodified reference commit `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` against game `30261102_0`.
The SHA-256 of FFXiMain.dll was `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
The launcher applied its baseline profile at 1280×720. The effective rendering settings are in `artifacts/d353-marker/effective.json`.
The trial used a private copy of the character’s reference save and the owned Southern San d’Oria map.

| Action on the first slot | Reference result | Frame in `artifacts/d353-marker/` |
| --- | --- | --- |
| Open the empty slot in this session | The pointer highlights dimmed Mark. | `empty-menu.png` |
| Select Markers, place the marker, accept its name, then reopen the slot | The pointer highlights Delete, the second row. | `set-submenu.png` |
| Select Check and reopen the slot | The pointer highlights Check, the first row. | `reopen-check.png` |
| Select Change Name, type Lake, confirm and reopen | The slot reads Lake. The pointer highlights Change Name, the third row. | `rename-typed.png`, `reopen-rename.png` |
| Select Delete | The icon dims immediately. The slot still reads Lake. | `deleted.png` |
| Open the empty slot, select Markers and place the marker again | The pointer first highlights Markers. The name editor opens with Lake and the caret after the e. | `empty-after-delete.png`, `retained-name.png` |

Kuluu’s Southern San d’Oria trial at commit `05b098a7` also opened the placed slot on Delete after placement.
Its baseline menu trial used Minimum graphics at 15 FPS and 1280×720. See `artifacts/map-retrial-mini-20261130/14-setsub.png`.
The Kuluu name-retention check recorded on `kuluu-next-7m8.20.4` also retained the slot name after deletion and repopulated the editor.
The earlier West Ronfaure repeat trial opened an empty slot on Markers. Initial focus comparisons must include the previously selected submenu row.
