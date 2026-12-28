# Map refusal on carriers charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000).

## Map hotkey on a lift deck

Scenario: `Map hotkey on a lift deck, and whether a map is refused on ships or other lifts`.

This chart is partial. The carrier test was not found, so the gap stays open.

### Question

Which test refuses the map, does the map hotkey pass the same test, and on which carriers is it true?

### Rule

- The hotkey handler queues the text command `/map`. So the hotkey meets whatever refuses the typed command.
- The `/map` handler refuses with a message when bit `0x100` of the player restriction word is set.
- Otherwise it opens the map at the player position, unless the map window is already open.
- The only writers of bit `0x100` that were found run at zone-in, chosen by a login state field of the packet.
  No writer of that bit was found for boarding a lift or a ship.

### Where it was read

- Hotkey handler `f_101acd40` (action `0xba`, context `0x3f`), string `/map` at `0x1037bc3c`.
- `/map` handler `f_1007d2c0`, map open `f_101f8e20`.
- Restriction word `[0x104e0f48]+0x3c40c`, read `f_100fc2b0`, set `f_100fc2d0`; zone-in cases in `f_100fae40` (jump table `0x100fb790`).

### Unknowns

- The test that refuses the map on the Metalworks lift. It is not shown to be bit `0x100`.
- That action `0xba` is the bound map hotkey.
- Whether the command dispatcher or the map window (`f_101fb060`, map lookup `f_101827a0`) refuses on a carrier.
- Which lifts and ships refuse.
