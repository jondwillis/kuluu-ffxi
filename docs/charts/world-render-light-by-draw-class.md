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
| Effect with lighting on | sun and moon of the terrain set | none; the lamp slots are turned off | terrain ambient |
| Effect with lighting off | none | none | none |

- A door or lift is a placed piece whose link id starts with `_` or `@`. A second pass draws these pieces.
- Each piece takes the light, ambient and fog of its own area. A piece without an area takes those of the zone.
- The area `subl` also takes the light of an indoor zone. See [The area that the zone's light also reaches](world-render-zone-lit-area.md).
- A lift (`@`) never has an area. The loader clears the area of every linked piece outside the `_` family.
- A lit effect of an actor takes the area of that actor. Another lit effect takes the zone set.

## Data

- 6441 doors and lifts are placed, and 2313 of them list lamps. None lists a lamp whose id starts with `c`.
  So the missing test in the door pass changes nothing.
- Two lifts name an area in the file (`@6l0` and `@6l1`, `ROM/1/37.DAT`). The loader clears it.

## Kuluu

Agrees. Zone pieces, doors and lifts share one material with the area and the lamp list of the piece.
Kuluu applies the `c` test to doors too, which no installed file can show.
The lit effect shader has no lamp term. The actor rules are in [Actor light and shadow charts](world-render-actor-light-and-shadow.md).

## Where

- Zone piece `f_1017df90`; id test at `0x1017e1c2`. Door and lift pass `f_1017c3b0`, draw `f_10185370`; the groups come from `f_1017bf20`.
- Area list `f_10188150`, clear at `0x101881a3`. Effect `f_100467e0`, lamp slots off from `0x10046da4` to `0x10046e33`.
- Evidence: `artifacts/implement-2d89-w328/format/doorlamp3.out`.

## Unknown

- Which zones use the render modes with one directional light.
