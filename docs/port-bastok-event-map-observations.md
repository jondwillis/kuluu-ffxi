# Port Bastok in Arva’s map tour

Arva’s event 603 in Bastok Mines opens the local map, returns to the scene, then opens Port Bastok.
The player stays in Bastok Mines. The second map shows Gwinar in the fourth green roster slot and beside the marker on the sheet.

The MacBook Pro ran November reference commit `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`, at 1280 × 720.
The FFXiMain.dll SHA-256 was `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`. The launcher’s 36 baseline rendering settings were verified.
Select the current-area map with event parameter eight set to 1. The settled reference frame is `artifacts/implement-d353-map/arva-foreign-settled.png`.

In the original Bastok Mines event DAT, the Gwinar placement in block 48 has operands 236, 3, 38349 and −230827.
The first two select Port Bastok and the fourth slot. The coordinates give sheet point (303, 392) using the original integer marker projection.
The map table’s row 145 selects file ID 5483, divisor 4 and offsets (−272, −208).
The Port Bastok sheet is `ROM/18/66.DAT`, SHA-256 `43ef51d319f61a5d8053cb5a67cc0c0c9426688fbe58d13634910e1681c54fe2`.

Six patches fit the reference sheet at 4.3748 × 4.3752 screen pixels per texel, with origin (−821.25, −1354.75) and correlation 0.980.
Gwinar’s authored point projects to (504.3, 360.3). The first roster slot is empty; the fourth is lit and labeled Gwinar.
Kuluu build `4b8fe5e3` drew the entire sheet at 2.4999 × 1.4061 pixels per texel and origin (0.77, 0.23), with correlation 0.998.
Its roster showed Arva from the live zone. Both images were measured at 1280 × 720 equivalent.

A fixed-scene Kuluu GPU replay exercised both installed sheets with the production event map and roster systems.
The replay used the uncovered reference frame as the camera background and the original event marker records as input.
On Port Bastok, Gwinar projected to (501.3, 361.7), and the fourth roster slot showed his name.
The Port Bastok map interior had median and 90th-percentile absolute sRGB errors of 0.93 and 2.41 levels against the reference blend model.
This replay covers sheet placement and composition for that camera. The live event transitions require a separate trial.

The live baseline client verified the same sequence in Arva event 603, from Bastok Mines through the uncovered scene to Port Bastok.
Kuluu executable SHA-256 was `3b4a6cb2548e850a04bdbf1d7c4dd12229201bbe95a721b6bae585fd3d1faf74`. The character stayed in Bastok Mines with ordinary zoom set to 1750.
The foreign event sheet fit 4.3748 × 4.3770 screen pixels per texel at origin (−823.75, −1354.08), with correlation 0.875.
Gwinar projected to (501.8, 361.7). The fourth roster slot showed his name, and the first slot was empty.
After exiting the event, ordinary Change Map showed all of Port Bastok at 2.4998 × 1.4060 pixels per texel, with correlation 0.936.
