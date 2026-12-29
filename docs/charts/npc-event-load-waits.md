# Event waits on the map window, a mount model and an actor model

Read from game 30261102_0 with `scripts/reference_function.py` (image base 0x10000000). No client ran.

## Event waits on the closing map window, a mount model and an actor model

Scenario: `Event waits on the closing map window, a loading mount model and a loading actor model: script pause length`.

### Question

How long does each pause last, and what sets it? In what order do the script step, the window update and the model update run in a frame?

### Rule: order in a frame

- The task pass (0x10074c30) runs first. The actor task steps the entities and their event scripts there (0x10096640, 0x1008e9a0, 0x100bcd10, 0x100bccd0).
- The interface update (0x10160fd0) runs later in the same frame, then the interface draw (0x10160c70). All three are called once from the frame function 0x10011a00.
- One script step runs opcodes until an opcode yields. So a window change becomes visible to the script in the next frame.
- `8A` does not yield. A `B4 15` directly after it tests in the same step.
- Each of the three waits yields on every test, and `B4 15`, `7E` and `C1` also yield when they pass.
  So the opcode after a wait runs one frame after the wait passes.

### Rule: event opcode 0xB4 case 0x15, the closing map window

The pause has a fixed length. No file load is part of it. `8A` starts a close with two stages in sequence:

1. Fade. The window opacity value goes from 0 to 255 in steps of 16, one step for each interface update.
   Sixteen updates finish the fade. The next update, number 17, ends the window. The step does not scale with the frame time.
2. Frame unwind. The window's menu `mapframe` counts down from 25 ticks of 1/60 s, in the draw pass, by the whole ticks of the frame.
   The first draw pass that finds the count at 0 or less marks the menu. The next interface update destroys it and clears the pointer.

The first update of the fade is in the frame of the `8A`. The first count of the unwind is in the frame of update 17.

| Frame rate | Pointer cleared, frames after `8A` | Script passes `B4 15` | Next opcode |
|---|---|---|---|
| 30 | 30 | 31 frames, 1.03 s | 32 frames, 1.07 s |
| 60 | 42 | 43 frames, 0.72 s | 44 frames, 0.73 s |

- These counts hold for a map that was fully open, with a steady frame time, and with no zoom in progress.
- The opening fade goes from 128 to 0 in steps of 8. A close during it starts from the current value, so it is shorter.
- The end of the window waits for the fade, and for a zoom or a move of the map that is still in progress. A limit of 3 on the client's clock value ends that wait.
- With client configuration value 0xA4 not 0, the unwind count is 0. The pause is then 18 frames at any frame rate. The value at rest gives 25.
- With no map window, `B4 15` passes on its first test.

### Rule: event opcode 0x7E case 2, the mount model

- The test is only that the files of the mount model are in memory. The test has no counter and no minimum time.
- The script also waits while the actor has no mount model object, for example before the object exists. An actor that does not resolve passes.
- The object is created by the entity state update, and only after the rider's own model is ready.
- The pause is what is left of the load, in whole frames. See [the file load](#rule-the-file-load).

### Rule: event opcode 0xC1, the actor model

- The test is the same function as for the mount (0x100d12d0), on the actor's own model. It has no counter and no minimum time.
- An actor that does not resolve, or whose model is not in use, passes at once.
- When it passes, the client also releases the model's resource entries of kind 2.
- The pause is what is left of the load, in whole frames, as for the mount.

### Rule: the shared ready test

It is false while a model change is requested but not started, while a listed file is not loaded, while the skeleton file is missing or not loaded, and while the optional second file is not loaded.
A model change request is started in the model's own update (0x100d1070, called from 0x100c63d0). So a change made in one step is false at least until that update.

### Rule: the file load

- Each file that is not in memory gets a load task. The task takes at most one step in a frame, in the task pass:
  start, then wait for the file size and start the read, then wait for the read and build the file.
- So one file that is not in memory needs at least three task updates, even with a very fast disk. A file in memory needs none.
- The two waits depend on the disk. Only a limited number of loads start at once (a count above 16 holds the others), so a large cast can queue.
- The total is a count of updates plus disk time. It has no single fixed length in the code.
- A recorded trial measured 12 to 15 updates from a look change or a rebuild to a ready actor model, with the frame divisor 2
  (`docs/event36-loadwait-hold-reference-implement-084c-w306-20261225.json`). It covers opcode `80`, which uses the same ready test. It did not measure a mount.

### Inputs

The frame time, configuration value 0xA4, the fade value of the map at the close, and the load state of the model files.

### Where

- Script: dispatch 0x100bc280; `8A` 0x100b93c0 and 0x100b2a60; `B4 15` 0x100b1062; `7E` 0x100b8b80 with case 2 at 0x100b8cf7; `C1` 0x100b5510.
- Map window object [0x10664a40], class table 0x1033ba00: close 0x101fba30 and 0x101efb50, fade target 0x101f10a0, update 0x101fbf10 and 0x101f0670, end 0x101f9e80.
- Menu: end 0x1015fd60 and 0x1015fcb0, count start 0x10119c80, count step and mark 0x101189b0, destroy 0x1015fe70, pointer clear 0x1011a3d0.
- `mapframe` flags in the menu table at 0x10375630 (0x20042, so the unwind applies: 0x1015fb00). Count value 0x1036d1cc, set at 0x1019ab0b. Frame ticks 0x10014cf0.
- File load task: created at 0x100730e0, steps in 0x10072a70, called for each task by 0x10075000.
- Models: ready test 0x100d12d0 and 0x10071060; the mount slot 0x100a47e0 is a jump to it. Mount object creation in 0x1008f740.

### Unknowns

- The fixed counts are read from code. No frame count was measured.
- If the map picture failed to load, `8A` does not start the fade. What then clears the pointer was not traced.
- The clock limit of 3 is read as seconds. The import behind it was not traced.
- Which player setting is configuration value 0xA4 was not traced.
- How the measured 12 to 15 updates divide into fixed steps, chained files, and disk time was not traced.
- With all files in memory, whether the mount model is ready at the first `7E 02` test or one update later was not traced. It is at most a few frames.
- The order of the file load tasks and the actor task in the task pass was not traced, so a pause can be one frame longer or shorter.
