# Effect stop stage chart

Read from game 30261102_0 with `scripts/reference_function.py`. It confirms the reading by implement-2d89-w142 and adds the case without a target.

## Effect stop stage with two targets

Scenario: `one caster casts the same effect on two targets while the first still runs (0x1E/0x2D stage selection)`.

### Question

One caster runs the same effect on two targets. The routine of the second cast reaches a stop stage (0x1E or 0x2D).
Which running effects does it end?

### Rule

- The stage names one generator resource. The client first classes it.
- A continuous generator, or one with no life, that is not attached to an actor: the stage ends all of its elements. Caster and target do not matter.
- Every other generator: the client walks the effects attached to the routine's caster. It ends an effect when both of these are true:
  - It was made from the same generator resource.
  - Its target is the routine's target, or it has no target.
- So the stop stage of the second cast leaves the effect on the first target running. That effect ends by its own routine or its own life.
- Stage 0x1E removes the live elements, sound elements included. Stage 0x2D only stops new elements, and the live ones finish.

### Inputs

The caster and target of the running routine, the generator resource that the stage names, and the caster, target and class of each running effect.

### Where it was read

Stage handler in `f_10057fb0`: case `0x10059C27`, class test `0x10059CE8`, stage number test `0x10059D0A`.
Selection `f_10053a00`: caster's list from `0x10053A49`, resource test `0x10053AE2`, target test `0x10053AED` to `0x10053B01`.
Element removal `f_100538e0`.

### Unknowns

- No trial showed two overlapping casts. The one attempt, two Blizzaga casts, had no live effect at its sample times.
- How often a player sees it. The two casts must overlap within the effect's life.
- Which shipped effects have no target.
