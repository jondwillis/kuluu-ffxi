# Lights of each class of draw

Read with `scripts/reference_function.py` from game 30261102_0 (`FFXiMain.dll`, image base 0x10000000) and from the DAT files of the same install.
No client ran.

Scenario: `Lights and ambient of a zone piece, a door or lift, an actor and a lit effect`.

## Question

Which directional lights, lamps and ambient does each class of draw take?

## Rule

| Draw | Directional lights | Lamps | Ambient and fog |
| --- | --- | --- | --- |
| Zone piece | sun and moon of the terrain set | its own list of 4, without the ids that start with `c` | terrain ambient and fog |
| Door or lift | the same | its own list of 4, with no test of the id | the same |
| Actor | one, from the entity set | one, from the ground under it | entity ambient |
| Furnishing model in a Mog House | the same, always of the zone's own record | one, `l_01` | terrain ambient and fog of the zone |
| Furnishing model or ship elsewhere | the same | none of its own | the same |
| Effect with lighting on | sun and moon of the terrain set | none; the lamp slots are turned off | terrain ambient |
| Effect with lighting off | none | none | none |

- A door or lift is a placed piece whose link id starts with `_` or `@`. A second pass draws these pieces.
- Each piece takes the light, ambient and fog of its own area. A piece without an area takes those of the zone.
- The area `subl` also takes the light of an indoor zone. See [The area that the zone's light also reaches](world-render-zone-lit-area.md).
- A lift (`@`) never has an area. The loader clears the area of every linked piece outside the `_` family.
- A furnishing takes nothing from its floor. The draw looks for the lamp `l_01` while the client has its Mog House object.
  That object is made when the login record opens a Mog House. Without the object or the lamp, the first lamp slot is turned off.
- A lit effect of an actor takes the area of that actor. Another lit effect takes the zone set.

## Data

- 6441 doors and lifts are placed, and 2313 of them list lamps. None lists a lamp whose id starts with `c`.
  So the missing test in the door pass changes nothing.
- None of the 16 Mog House files gives a piece an area. In 14 of them the lamp of most pieces is `l_01`, so a furnishing looks like its floor.
  Al Zahbi (file 314) and Adoulin (file 392) have no `l_01`. Their rooms use `lgt1`, so their furnishings take no lamp.
- Two lifts name an area in the file (`@6l0` and `@6l1`, `ROM/1/37.DAT`). The loader clears it.

## Kuluu

Agrees. Zone pieces, doors and lifts share one material with the area and the lamp list of the piece.
Kuluu applies the `c` test to doors too, which no installed file can show.
The lit effect shader has no lamp term. The actor rules are in [Actor light and shadow charts](world-render-actor-light-and-shadow.md).

Furnishings, built, not compiled: a Mog House furnishing now takes area 0 and `l_01`. Before, it took the area and the lamps of its floor.
The two agree in most places of 14 houses. This explains the recorded bed in a San d'Oria house, which was lit like the floor:
without a lamp Kuluu drew it at (30, 27, 24), the reference at (92, 71, 46). In Al Zahbi and Adoulin the change makes furnishings darker.
No paired picture shows that yet.

## Where

- Zone piece `f_1017df90`; id test at `0x1017e1c2`. Door and lift pass `f_1017c3b0`, draw `f_10185370`; the groups come from `f_1017bf20`.
- Furnishing draw `f_10185a90`, only called from `f_100c4c20`; lamp search `f_10179d30`. Mog House object `0x1066438c`, made at `0x100942e4`.
- Area list `f_10188150`, clear at `0x101881a3`. Effect `f_100467e0`, lamp slots off from `0x10046da4` to `0x10046e33`.
- Evidence: `artifacts/implement-2d89-w328/format/doorlamp3.out`.

## Unknown

- Whether a lamp that the last zone piece left in slot 2, 3 or 4 also lights a furnishing. The furnishing draw sets slot 1 only.
- Which zones use the render modes with one directional light.
