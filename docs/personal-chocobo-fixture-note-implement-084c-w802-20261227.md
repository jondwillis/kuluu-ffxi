# Fixture: a non-yellow personal chocobo

For kuluu-next-f6s0.30.26. Read from the server sources in `build/lsb-server` (commit 73e01519); not run.

## Route

The GM command `!chocobo <colour> [head] [tail] [feet]` registers a chocobo on the character and mounts it.
It is `scripts/commands/chocobo.lua`, permission 1. Colours are `yellow`, `black`, `blue`, `red` and `green`.

`!chocobo green head tail feet` gives ChocoboIndex 2 and a property word whose low 12 bits are `0x849`, plus the speed and minute bits.
Kuluu's rule reads it as race config 36, head 1, body 7, hands (tail) 1, legs 0, feet 1.

The same line works in both clients, because the server sends the words:

| Character | Index | Property words |
| --- | --- | --- |
| Own | s2c 0x037 | s2c 0x067 type 2 |
| Another player | s2c 0x00D `Flags1` | s2c 0x00D |

## Check

1. Both characters stand together outside a town, on the shared server.
2. Run `!chocobo green head tail feet` on the first character. Compare its own view and the other client's view.
3. Dismount. Both views must show the green chocobo running off, not a yellow one.
4. Run `!deleffect 252`, then `!mount 0`. Both views must show the plain yellow chocobo.
5. Run `!chocobo black` for the colour alone.

## State left behind

`!chocobo` writes the registered chocobo to the character's saved data. A later `/mount` uses it.
Use a leased trial character.
