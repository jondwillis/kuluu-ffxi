# Own character in Mog House views chart

Read from game 30261102_0 with `scripts/reference_function.py`. It confirms the reading by implement-2d89-w159 and adds the readers of the flag.

## Own character in the pot view

Scenario: `Mog House pot view with the own character between the fixed camera and the pot`.

### Question

The pot view puts a fixed camera close to a flowerpot. What does the client draw when the own character stands between the two?

### Rule

- The client hides the own character for the whole time that a Mog House view is open. The distance to the camera does not matter.
- The views are the Layout (mode 1), the flowerpot view (mode 3) and the dress view (mode 4).
- Opening a view sets a hide flag on the own character's model. Going back to mode 0 clears it.
- The step from mode 0 to mode 2 is not handled there.
- The model keeps several such flags together. The per-frame walks over all models skip a model while any of them is set.
- A held or attached model copies the flag from its parent, so it goes away too.

### Where it was read

View update `f_101d6360`: set at `0x101D6427`, clear at `0x101D63EB`. Mode setter `f_101d4950`. Pot camera `f_101d5ad0`, dress camera `f_101d5d30`.
Flag tests: model walk `f_10082d70` (`0x10082DC7`, `0x10082E3A`, `0x10082E65`), visibility test `f_10083430` (`0x100835BB`).
Copy to an attached model: `0x100CB368`.
The Layout trial saw the character disappear: `docs/mog-layout-reference-observations-20261216.json`.

### Unknowns

- No trial had the character in front of the camera in the pot view or the dress view.
- Whether the shadow of the character goes away too.
- What mode 2 is.
