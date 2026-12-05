#!/usr/bin/env python3
"""Print the lines that stage a second actor in a treasure pool and in a synthesis (kuluu-next-9ko5).

Chat Filters System Lv. 3 rows (lot results, others' synthesis) need two characters on one local
server: a party with a treasure pool, and a crafter whose result line the observer receives.
This script prints GM lines and read-only SQL. It never connects to a server and changes nothing.
Run the output on a local synthetic-provider server only (docs/two-client-social-fixtures-20261203.md F1).
The recipe query is read-only; confirm the picked recipe on the local server before the paired trial.
"""

import argparse
import sys

GM_LINE_LIMIT = 136  # The map server rejects longer GM chat lines.
CRYSTALS = {'fire': 4096, 'ice': 4097, 'wind': 4098, 'earth': 4099, 'lightning': 4100, 'water': 4101,
            'light': 4102, 'dark': 4103}
SKILL_COLUMNS = ('Wood', 'Smith', 'Gold', 'Cloth', 'Leather', 'Bone', 'Alchemy', 'Cook')


def _check(line):
    if len(line) > GM_LINE_LIMIT:
        raise ValueError(f'GM line is {len(line)} bytes, over {GM_LINE_LIMIT}: {line}')
    return line


def pool_lines(item_id=4096, lead='A', member='B'):
    """GM lines that party two characters and put one item in the shared treasure pool."""
    if not isinstance(item_id, int) or item_id <= 0:
        raise ValueError(f'item id must be a positive integer, got {item_id!r}')
    return [
        f"{lead}: !pos 147 -49.7 116 100   (and {member}: the same, so both share one zone and area)",
        f"{lead}: /pcmd add <{member} name>; {member}: /join   (the party must exist before addTreasure)",
        f"{lead}: " + _check(f'!exec player:addTreasure({item_id})'),
        f"{member}: open the Treasure Pool and lot; expect the 'lot' line on {lead} with System Lv. 3 OFF/ON",
    ]


def recipe_sql(crystal='fire', limit=5):
    """Read-only query for the simplest recipes on a crystal: fewest and lowest craft requirements first."""
    if crystal not in CRYSTALS:
        raise ValueError(f'crystal must be one of {sorted(CRYSTALS)}, got {crystal!r}')
    skills = '+'.join(SKILL_COLUMNS)
    return (f"SELECT ID,{','.join(SKILL_COLUMNS)},Ingredient1,Ingredient2,Ingredient3,Ingredient4,"
            f"Result FROM synth_recipes WHERE Crystal={CRYSTALS[crystal]} AND Desynth=0 AND Ingredient2=0 "
            f"ORDER BY ({skills}),ID LIMIT {int(limit)};")


def synth_lines(item_ids, crystal='fire', crafter='B', observer='A'):
    """GM lines that give the crafter the crystal and the ingredients from the recipe query."""
    if crystal not in CRYSTALS:
        raise ValueError(f'crystal must be one of {sorted(CRYSTALS)}, got {crystal!r}')
    lines = [f'{crafter}: ' + _check(f'!additem {CRYSTALS[crystal]} 1')]
    for item in item_ids:
        if not isinstance(item, int) or item <= 0:
            raise ValueError(f'item id must be a positive integer, got {item!r}')
        lines.append(f'{crafter}: ' + _check(f'!additem {item} 1'))
    lines += [f"{crafter}: stand in {observer}'s sight, open Synthesis, place crystal and items, synthesize",
              f"{observer}: record the others' synthesis line with bit26 ON and OFF (same crafter, same recipe)"]
    return lines


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest='action', required=True)
    pool = sub.add_parser('pool')
    pool.add_argument('--item', type=int, default=4096)
    sub.add_parser('recipes').add_argument('--crystal', default='fire')
    synth = sub.add_parser('synth')
    synth.add_argument('--crystal', default='fire')
    synth.add_argument('items', type=int, nargs='+')
    args = parser.parse_args(argv)
    try:
        if args.action == 'pool':
            lines = pool_lines(args.item)
        elif args.action == 'recipes':
            lines = [recipe_sql(args.crystal)]
        else:
            lines = synth_lines(args.items, args.crystal)
    except ValueError as error:
        parser.error(str(error))
    print('\n'.join(lines))


if __name__ == '__main__':
    sys.exit(main())
