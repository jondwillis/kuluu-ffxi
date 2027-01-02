# Damage callback started on the target

Read from game 30261102_0 (`FFXiMain.dll`, image base 0x10000000) and its DAT files.

## Result of an action whose damage routine runs on the target

Scenario: `Damage number over the player hit by a monster skill whose routine starts the damage stage on the target (Final Heaven)`.

### Question

Which action result does stage `0x2B` release when stage `0x09` started its routine on the struck actor?

### Rule

- A running routine holds a reference to the action's results (routine `+0x90`). The results do not belong to an actor.
- A stage that starts another routine passes that reference to the new routine (0x10056BB0). The actor of the new routine has no effect on it.
- Stage `0x2B` (case at 0x100593B4) releases the next unreleased result of its own routine's reference (0x1018DDE0).
- So a `0x2B` on the struck actor releases the number, the log line and the reaction of the caster's action.

### Files

- The global `mdam` (`ROM/0/0.DAT`) holds one `0x2B` and no other stage.
- Most spell and monster skill files start `mdam` with `0x03`, on the caster.
- 101 files start it with `0x09`, on the target: 50 spell files, and 51 monster skill files. Files 3094 and 51103 (`ROM/185/73.DAT`, skill animation 1456) are examples.
- No other routine that `0x09` starts reaches a `0x2B` in the spell and skill files.

### Observed

Animation 1456 was injected twice as a category 11 action on the player, with one point of damage and message 185.
The reference shows the number over the player 3.6 to 4.0 s after the cast.
Kuluu showed no number in the same film, 2.8 to 4.8 s after the cast, and it printed the damage line.
Cause in Kuluu, read from its code: it looked for the result under the struck actor, so the number waited for the 8 s limit.
