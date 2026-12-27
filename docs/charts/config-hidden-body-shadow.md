# Model limit and ground shadow charts

Read from game 30261102_0 (`build/reference-november/generated`, image base 0x10000000).
Axes are the game's own: y is negative upward, as in `!pos`.

## Shadow of a body over the model limit

Scenario: `Ground shadow under a body hidden by Character Models Displayed, at close range with matched lighting, limit 25`.

### Question

Does an actor whose body the model limit hides still get a ground shadow?
Is the shadow drawn by the call that draws the body? What else stops a shadow?
At what distance does the client stop drawing a body, and from which value?

### Rule

A body over the limit has no ground shadow. There is no separate shadow pass for it.

- The shadow is requested only as the last step of the body draw call, after the meshes.
- An actor refused by the limit never reaches that call. Its body and its shadow are both absent, at any range.
- Its pose is not updated by that step either.

The limit is a count, not a distance:

- The limit is config variable 60. It starts at 50 and is read again each time the actors are collected.
- The actor list is ordered by a per-actor depth value, smallest first, one bubble pass each time.
- A counter starts at 0. Each ordinary actor adds 1 and is drawn only if the new count is below the limit.
  So a limit of 25 draws at most 24 ordinary actors.
- Drawn without that test: the player's own actor, and actors with entity flag bit 7 or 8 at `+0x120`.
  After the draw, each of these adds 1 to the counter.
- Drawn even when the count is over the limit:
  - entity flag bit 27 at `+0x12c`, with one of two further flag tests
  - an actor linked at `+0x768` or `+0x76c` to an actor whose `+0x6a4` is 4
  - an actor whose last body draw issued at most one draw call, which includes a never-drawn actor
- No fixed body distance is part of this step. The distance at which bodies stop depends on how many actors are nearer.

Other conditions that stop the body and the shadow together:

- The depth value is below 0.
- A visibility test on the actor's bounds fails. Some actors and frames skip the test.
- The actor alpha is 0. Alpha is `min(1, f * fade)`, where `f` is `1.25 * a` for `a` below 0.8 and 1 otherwise.
  It is stored as 0 to 128.
- The actor's model is not ready.

Conditions that leave the body and remove only the shadow:

- Shadow setting (config variable 58) equal to 1.
- The actor value at `+0x66c` is 0.
- The actor is more than 2 above a point of the view object (`actor y - view y < -2`).
- The actor value at `+0x670` is 1 (not for the own-player form).
- One map state (value 0x21) with an actor value at `+0x174` of 8 or 9.
- For actors other than the own player: the last body draw issued at most one draw call.
- For actors other than the own player, by entity animation value:
  5 to 36 and 0x3d to 0x52 give no shadow, except as below; 0x25 to 0x3c and 0x53 give none.
  Values 5 to 36 and 0x3d to 0x51 keep a shadow when the actor is linked to the player's own actor.
- An actor that its entity does not list gets none if its linked actor has animation 1 to 4 or 0x54.

Shadow form and distance:

- The own player uses its own form. It gets none when its linked actor has animation 1 to 4 or 0x54.
- Other actors with animation 0 or 1 to 4 keep a shadow.
- Without setting 2, an actor nearer than 20 (value at `+0xbc`) gets the near form. Farther actors get the far form.
  An actor with a non-zero byte at `+0x17c` always gets the far form. Neither form is refused by distance in this function.

### Inputs

- Config variables 60 (limit) and 58 (shadow setting).
- Per actor: depth `+0x8c`, distance `+0xbc`, alpha `+0x664`, fade `+0x59c`, last draw-call count `+0x728`.
- Per entity: flags `+0x120`, `+0x128`, `+0x12c`; animation value (actor `+0xa4`).

### Where it was read

- Collection, order and limit read: `f_10082d70`; initial value 50: `f_10081a50`.
- Draw entry: `f_100cbd60`; setup, alpha, shadow form and limit test: `f_100cbde0` (test at `0x100ccd23`-`0x100ccdfa`).
- Body draw: `f_1002b6e0`; zero-alpha exit at `0x1002b8ef`; shadow request at `0x1002c211`.
- Shadow dispatch: `f_10033da0`, the only caller of `f_10186260` and `f_10187270`.
- Own-actor test: `f_100a4640`, `f_10081550`. Animation ranges: `f_100827a0` to `f_100829c0`.
- Fade ramp on `+0x59c`: `f_100c63d0`. Shadow setting write: `f_101abc20`.

### Unknowns

- That config variable 60 is the value the Character Models Displayed menu row writes. The menu was not followed.
- That config variable 58 is the menu's shadow setting, and what each of its values is called.
- How the depth value and `+0xbc` are computed. Their units are unconfirmed, and depth below 0 is read as behind the view.
- Whether the actor update hides or fades actors by distance. Only the fade ramp itself was seen.
- Setting 2 takes another shadow form under a test on the previous actor's distance. It was not resolved.
- Whether the shadow calls draw at once or record work for later.
- What `+0x66c`, `+0x670`, `+0x174`, `+0x6a4` and the three exemption flags mean.
- What the visibility test `f_1006c280` covers.
