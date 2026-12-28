# Routine start on an actor that is not ready

Static chart, game 30261102_0 (`build/reference-november` translation). No trial.

## Scheduler routine on an actor whose model is not loaded

Question: when a server packet starts a routine on an actor whose model is not ready, does the client drop it,
hold it until the model is ready, or play it without the model?

### Rule

No start path holds or replays a routine. The result depends on where the routine is at the moment of the packet.

- No actor yet: s2c 0x038 starts nothing when either entity lacks bit 9 of `+0x120`.
  The client sets that bit when it stores the actor pointer, so the packet is dropped.
- Actor present, files still loading: the start runs at once. The lookup reads the actor's resource list, its other
  directories and then the common directory, and it skips a resource that is not loaded.
  - The routine is in the common directory: it starts immediately, without waiting for the model.
  - The routine is only in a file that is not loaded: nothing starts, and the packet's action context is freed.
    It does not start later.
- A started routine ticks without an actor ready test.

### Inputs

s2c 0x038 (or the routine name of s2c 0x028), entity flag word `+0x120` bit 9, load state of each resource.

### Where it was read

- s2c 0x038 handler `0x1009dee0`; flag writer at actor creation `0x100c3ec0`, also `0x100ab750`.
- Actor start, vtable `+0x298`: `0x100cee40` with lookup `0x100ce480`; the other actor classes use `0x10084c30`.
- Resource loaded test `0x10071060`. Routine start `0x10056c70`, tick `0x10057e10`.

### Unknowns

- What a body motion, generator or sound command of a running common routine does before the model is ready.
  Some opcodes skip an actor whose byte `+0xF8` is set (`0x1005e5d0`); its meaning was not read.
- Whether s2c 0x028 has a further actor test before it starts a routine. It was not followed for this question.
- Packets other than 0x028 and 0x038 that start a routine.
- The order of a routine packet against actor creation in the same frame.
