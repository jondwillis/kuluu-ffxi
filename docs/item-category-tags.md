# Item category rows

The shared item-detail formatter places an observed category immediately before the race text.
Weapon categories use parentheses; armor categories use square brackets.
No separator follows the closing delimiter.

| DAT slot mask or skill | Category |
| --- | --- |
| Head `0x0010` | `[Head]` |
| Body `0x0020` | `[Body]` |
| Hands `0x0040` | `[Hands]` |
| Legs `0x0080` | `[Legs]` |
| Feet `0x0100` | `[Feet]` |
| Neck `0x0200` | `[Neck]` |
| Waist `0x0400` | `[Waist]` |
| Both ears `0x1800` | `[Ear]` |
| Both rings `0x6000` | `[Ring]` |
| Back `0x8000` | `[Back]` |
| Sword skill `3` | `(Sword)` |
| Archery skill `25` | `(Archery)` |
| Fishing skill `48` | `(Fishing Tackle)` |

Other recognized weapon skills retain their existing names and parentheses.
Shields without a skill category keep the bare race line.
Unknown armor masks also retain that fallback.
Moogle Suit uses `[Body]`; its restrictions on other gear do not change its category.

Fishing rods and bait omit the level/job footer.
Other equipment retains the footer, and non-equipment retains its existing description-only formatting.
Charge lines keep their existing independent formatter.

`hud::item_detail` owns these strings through the existing `ItemStatic` and `ItemDetail` contracts.
Equipment, Items, and other detail-card consumers reuse the same formatter.
The correction adds no plugin owner, metadata field, or screen-specific text patch.

## Evidence scope

Reference observations use commit `feca21f0ad3393a44d6b87f328949f805cecd60e`, retail DATs, verified baseline graphics, muted audio, and 1280×720 output.
The recorded control, pointer, and audio adapters remain enabled.
Captures and identities are archived in `artifacts/item-category-tags-20261103/`.
The category contact sheet covers eleven equipment and fishing cases.
Equipment also directly compares Copper Ring's category row.
Earlier captures cover the existing Hands, Legs, and Feet categories.

Fresh Equipment and Items captures confirm weapon parentheses.
An earlier report of square weapon delimiters was a visual misreading.
The correction preserves weapon delimiters.

The native regular detail-card typeface remains an intentional difference.
Fixture signature rows, Equipment list names, and inline elemental icons require separate work.
This correction does not establish those behaviors or complete detail-card fidelity.
