# World render: zone visibility list

Charted 2026-12-27 from the game build 2026-11-02 translation. No client ran.

## Camera eye and player over different collision objects

Question: which floor selects the zone's placement list, and what happens with no floor under the camera eye?

### Rule

The floor under the camera eye selects the list. The player's position is not an input.

1. Each frame the client takes the active camera position (camera offset 0x44) and casts a vertical segment into the zone collision
   (10014390, 101829c0): from 0.51 above the point to 100 below it. Positive y is down.
2. With no hit, it casts again from 0.51 below the point to 15 above it.
3. The hit nearest to the segment start wins (1016b8a0). The winning collision transform carries a reference to a placement list (offset 0xA8).
   The client keeps that reference for the frame (1016d720, then 1017a960 copies it into the draw state).
   Each grid cell entry starts with a section word. A section with 0x2000 is skipped by the cast.
   A section with 0x800 does not take part in the nearest-hit choice, so it never gives the list.
   It still counts as a hit, so no upward cast follows one.
4. The draw pass (1017cae0) has two geometry slots: the zone and the sub-area interior. For the first slot:
   - With a list, and a zone that carries visibility data (slot offset 0x34, set at load when the data count is not zero),
     it draws exactly the placements in the list. The list applies to this slot only.
   - Without a list, or without visibility data, it walks the zone's placement tree (root at slot offset 0x38, frustum tests in 1017de80).
   - Without a tree, it goes through every placement.
   The second slot always uses the tree or the full walk.

So with no floor under the eye, above or below, there is no list, and the zone is drawn by its tree. Nothing is hidden for lack of a floor.
The same hit also gives one flag bit (transform offset 0xA4, bit 2) that the interior manager applies to its objects (1018cbb0).

### Inputs

Camera position, zone collision (grid cells and transforms), the list reference of the hit transform, whether the zone has visibility data.

### Read

10014390, 101829c0, 1016b8a0, 1017a960, 1017a9f0, 1018cbb0, 10015250, 1017cae0, 1017aa00, 1017bbb0.
Constants at 103378d0 (0.51) and 103378d4 (15).

### Shipped section flags

A scan of the collision grids of zone ids 0 to 299 in the 30261102_0 install (228 zones with lists):
no section has 0x800 or 0x2000, and no grid cell has a second section.
So Kuluu reads neither flag. Sub-area interior and Mog House DATs were not scanned.

### Unknowns

- That camera offset 0x44 is the eye and not the look-at point rests on the draw state copying it as the view point; the view matrix build was not read.
- The second camera-ray caller (10013ad0) is assumed to be another mode of the same step.
- No zone DAT was read to show two floor objects with different lists, or which zones carry visibility data.
- The list items' type byte 0 or 1 skips an item in both paths; its meaning was not read.
- Whether interior collision objects carry lists. A list found over one still applies to the first (zone) slot only.
