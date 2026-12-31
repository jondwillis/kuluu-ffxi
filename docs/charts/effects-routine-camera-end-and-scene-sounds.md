# Routine stages that end a camera route and that hold a scene sound

Read from game 30261102_0 with `scripts/reference_function.py` (image base 0x10000000). No client ran.
Counts: `artifacts/implement-2d89-w287/scan.py` and `scan.json`, over the installed files.

## Stage 0xB0: end a camera route by its name

Scenario: `Cutscene routine ends a camera route by name (routine stage 0xB0)`.

### Question

An earlier reading said that stage `0xB0` stops playing sounds. What does the name match, and what ends?

### Rule

- The stage does not touch a sound. The earlier reading was wrong.
- The name matches a camera resource (chunk kind 6). The search starts in the routine's own directory and goes on through its parents.
- Every running camera task on that resource ends at once, without a blend. Tasks on other resources go on.
- The actor and the routine that started the task do not matter. The camera manager holds one route, so at most one ends.
- A name that no camera resource has does nothing.
- All 525 uses, in 114 files, name a camera resource. None names a sound.
- 441 uses come in the same frame as the start of the next route. That route replaces the old one anyway, so the end changes nothing.
- 84 uses have no new route in their routine at that frame, so the end can show.
  File 70958 `s016` ends its 400-frame route `c017` at frame 310. File 30998 `kc00` ends the 3631-frame route of `rm00`.
- A route with one point and a duration of 0 makes no task, so the stage cannot end it.

### Kuluu

- Before: the stage was ignored. The camera went on along the old route until the route ran out or another one replaced it.
- `StageKind::CameraRouteEnd` now ends the route that a `0x04` stage of the same name started.
  Without a new route, the camera behaves as after a route that ran out.
- A stage with a delay waits in the queue of delayed routes. An end and a start of the same frame run in that order.
- The names are compared, not the resources. Two files with routes of the same name in one event would not be told apart.
- The clear at the event end, a zone change or a disconnect also clears the queued ends.

### Where to see it

- `!cs 67` in zone 257 (Eastern Adoulin) runs `s009`, `s011`, `s012` and `s016` of file 70958 without a branch.
- The chocobo races of zone 70 use file 30998. More events: `artifacts/implement-2d89-w287/events.txt`.

### Where it was read

- Handler `0x1005A12C`; the end of the tasks `0x1003CBB0`; the task class record `0x1032BB34` (`CMoCameraTask`).
- The start of a route, which refuses a single point without a duration: `0x1003C8A0`.

## Stages 0x8A and 0x8B: a sound in a numbered slot

Scenario: `Cutscene routine starts and stops a sound held in a slot (routine stages 0x8A and 0x8B)`.

### Question

Which resource plays, with which volume and loop? What happens to the zone or event music?
How does the sound stop, and what ends it without a stop stage?

### Rule

- Stage `0x8A` finds a sound resource (chunk kind `0x3D`) by name, in the routine's own directory and then its parents.
- It plays the sound as stage `0x60` does: a sound effect at the full level, in the centre, with no world position.
  It takes a voice of the sound effect pool and follows the sound effect volume. It is not streamed music.
- The zone or event music goes on without a change.
- The dword at `+0x20` is the slot, 0 to 7. The slot keeps the handle of the voice. A larger number does nothing.
- A second start in the same slot does not stop the first voice. The slot only forgets it.
- Stage `0x8B` stops the voice of its slot at once, without a fade. Its name must also match a sound, else it does nothing.
- A stop for a slot that never started a sound stops every voice of the named sound.
- The sound file states the loop. A one-shot plays to its end.
- Nothing else stops the voice: not the end of the routine or the event, and not a zone change.
- All 62 starts and 51 stops use slot 0.
- Loops: sound 2271 (file 30865 `seas`), 36099 (30980 `tvon`), 36108 (30991 `slow`), 34058 (30991 `s196`), 2052 (71007 `se10`).
  The other sounds are one-shots of 1 to 20 seconds. File 30856 plays the stereo jingles 36005 to 36012 this way.

### Kuluu

- Before: both stages were ignored, so these sounds were absent.
- `StageKind::SceneSound` and `StageKind::SceneSoundStop` now start and stop the voice. They use the sound effect player and its pool.
- A looping scene sound also ends with its event, at a zone change, at a disconnect, and with its actor. This is Kuluu policy.
  In the reference, a skipped stop stage leaves the loop on. A one-shot plays out in both clients.
- The end of the routine alone ends nothing, because `0x8B` usually lies in another routine.

### Where to hear it

- `!cs 174` in zone 26 (Tavnazian Safehold) runs `seas` and `seae` of file 30865 twice without a branch: the loop 2271.
- `!cs 3` in zone 10 runs `s007` to `s010` of file 30856: one-shots without a stop.

### Where it was read

- Start `0x1005B8A0`; stop `0x1005B97E`, through `0x10036B90` and `0x10247630` to `0x1024BD50`; slot table `0x1047CE74`.
- The fade is another sound command (`0x1024C330`), which stage `0x8B` does not use.

### Unknown

- A start that the voice pool refuses stores the handle -1. A stop of that handle would end every voice. Kuluu does not copy this.
- The start also records the voice as the current scene sound. Stage `0xA6` (2 files) ramps the volume of that sound; Kuluu ignores it.
