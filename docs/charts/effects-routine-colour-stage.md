# Routine colour stage charts

Read from game 30261102_0 (`build/reference-november/generated`, `FFXiMain.unpacked.dll`, image base 0x10000000) and its DAT files.

## Routine colour stage on an actor body

Scenario: `Routine colour stage clor on a monster caster under strong scene ambient (outdoor day): body colour during the 0.8 s stage`.

### Question

Which actor colour does a routine colour stage (types `0x29` and `0x2A`) change, with what formula and over what time?
How does it enter the final lighting of the body, does it saturate, and is a player drawn by another rule?

### Rule

- The stage holds four bytes, red, green, blue and alpha. 128 is neutral. They go into one stored actor colour, which is `80 80 80 80` at actor setup.
- `0x29` writes the colour of the routine's source actor. `0x2A` writes the colour of its current target.
- Each byte moves linearly from the value the actor has when the stage starts to the stage value, over the stage duration. The result is truncated to an integer.
- A new colour stage replaces the running one and starts from the current value. So an interrupted fade never reaches its target.
- The colour stays at the last value. These two stage types do not restore it when they end.
- Other writers can restore it. Stages `0xB1` and `0xB2` write neutral to the source or target whose server status is 2 or 3 (defeated).
  The test reads `f_10084390`, entity `+0x170`, inside `f_100618a0`.
- A lock stage (`0x88`) from another routine makes a new colour stage do nothing. The lock restores neutral when it ends.
- Red, green and blue become the D3D material ambient of the body: `Ma = byte / 128`, from 0 to 1.99.
- The material diffuse stays 0.5. Emissive and specular are 0. The texture factor colour stays neutral.
- The body vertex declaration has position, normal and one texture coordinate. It has no vertex colour, so the material is used.
- Vertex light: `lit = clamp(Ma * (Ga + light ambient) + 0.5 * sum(light diffuse * max(0, N.L)))`, each channel clamped to 0..1.
- `Ga` is the render-state ambient, `byte / 255`. The byte is the zone environment ambient colour times 128. So environment colour 1.0 gives 0.502.
- Pixel: `clamp(2 * texture * lit)`. A second stage multiplies by twice the neutral texture factor, so it changes nothing. Fog follows.
- The stage scales only the ambient part of the light. The visible change therefore grows with scene ambient, and direct light dilutes it.
- Saturation: vertex light clamps at 1, and the doubled texture clamps again. With `Ga` at most 0.502, ambient alone stays at or below 1.
- The alpha byte also feeds opacity. `a = alpha / 128`, times a camera distance factor. When `a < 0.8` the draw gets `1.25 * a`, else 1.0.
- A second fade value (spawn and despawn) multiplies that value before the draw.
- A player and a monster use the same colour store and the same body draw. Seven actor vtables share the setter and the getter.

### Shipped use of the lock and reset stages

A scan of every routine chunk in the 30261102_0 install (304287 routines):

- `0x88`: 497 stages in 175 files, all 3 words. Most are `main`, `maix`, `jh01`, `jh02`, `js01` and `js02`. The commonest duration is 10.
- `0xB1`: none.
- `0xB2`: 9 stages in 7 files, all 2 words, for example `ROM/11/2.DAT` `sub0` and `ROM/155/119.DAT` `main`.

A new colour stage ends the running colour task in `f_1005f6c0`, blocked or not, so a blocked stage leaves the colour where it was.
The blocked stage's own task writes nothing: `f_1005f820` ends it on its first update.
The destructor `f_1005f990` writes a final value only for tasks built with its restore flag, which `0x29` and `0x2A` do not set.
Only a lock present when a stage starts blocks it; a task that already runs is not checked again. No client run has checked this.

### Other stages that build the colour task

The constructor takes a channel and a finish-on-end flag. Six stage types call it.

| Stage | Actor | Channel | Flag | Handler |
|---|---|---|---|---|
| `0x29` / `0x2A` | source / target | main colour (actor vtable `+0x2C` get, `+0x30` set) | 0 | `0x1005BD1C` / `0x1005BD7A` |
| `0x46` / `0x47` | source / target, class `CXiSkeletonActor` only | overlay colour (`+0x40C` get, `+0x60` set) | 0 | `0x1005B22B` / `0x1005B2A4` |
| `0xA0` / `0xA1` | source / target | main colour | 1 | `0x1005B2EE` / `0x1005B34C` |

- A new task ends a running task of its own channel only.
- A foreign `0x88` lock blocks either channel. The lock restores only the main colour when it ends.
- With the flag, the destructor writes the stage colour. So a cut or replaced fade jumps to its final colour.
  A new fade then starts from that colour.
- A blocked task with the flag also writes the stage colour, when its first update destroys it.
- Shipped: no `0xA0`, and one `0xA1` stage, in `ROM/199/85.DAT` (file 61548) routine `clor`: black, duration 8.

### Routine `clor` (file 51103, `ROM/185/73.DAT`)

- `main` runs the routine `tgt1` once for each target, and `tgt1` runs `clor`. All colour stages there are `0x2A`.
- So the colour lands on each target of the action. A monster caster changes only when the action lists the monster as a target.
- `clor` stages, as start time / duration in 1/60 s: `(197,216,254)` at 0/20, `(43,42,60)` at 10/20, `(210,170,234)` at 15/20,
  `(3,2,7)` at 20/20, `(223,224,245)` at 30/20. Each alpha is 128.
- `tgt1` starts `clor` at its time 6. At its time 37 it writes neutral over 30. That is `clor` time 31.
- So the actor colour is about `(162,172,191)` at 10, `(132,139,158)` at 15, `(151,146,177)` at 20 and `(77,74,92)` at 30.
  It is about `(84,81,99)` at 31, and it returns to 128 at 61.
- The darkest value is about 0.6 of neutral. `(3,2,7)` is never reached, and `(223,224,245)` never settles.

### Predicted body colour

Texture 128 grey, environment ambient 1.0, so `Ga = 0.502`. The light terms are example inputs, not read values.

| Case | Neutral | `clor` time 10 | `clor` time 30 |
|---|---|---|---|
| No direct light | (128,128,128) | (162,172,191) | (77,74,92) |
| Direct term 0.4 after the 0.5 diffuse | (231,231,231) | (255,255,255) | (180,177,195) |

Without the replacing stages, a full `(3,2,7)` would give `(3,2,7)` with no direct light.

### Inputs

- Stage: type byte, size in words in bits 8..12, delay `u16` at `+4`, duration `u16` at `+6`, colour bytes at `+8`.
- The delay of a stage is the wait before the next stage. Delay and duration are scaled by the routine time scale.
- Zone environment ambient, zone lights, texture, vertex normal, camera distance.

### Where it was read

- Stage interpreter `f_10057fb0`: `0x29` at `0x1005bd1c`, `0x2A` at `0x1005bd7a`. Target loop `0x32` at `0x1005d8dd`. Routine call `0x03` at `0x1005946d`.
- Stepping `f_10057e10`. Source and target actor `f_10062770`, `f_100627d0`.
- Colour task: constructor `f_1005f6c0`, update `f_1005f820`, destructor `f_1005f990`. Lock task `f_1005f320`, `f_1005f3f0`.
- Actor setter and getter `f_100a4830`, `f_100a4840` (field `+0x660`). Alpha byte `f_100a4850`. Actor setup `f_100c5d60`.
- Body draw `f_100cbde0` (opacity), `f_1002b6e0` (material ambient, texture stages), material template `0x10352518`.
- Vertex declaration `0x10352628`, created in `f_1002d680`; mesh draw `f_1002dc10`.
- Lighting setup `f_100cb4e0`, environment ambient `f_1018a3d0`, render states and lights `f_1002a3b0`. Distance factor `f_100cd040`.

### Unknowns

- The diffuse, ambient and direction values of the zone lights, and the environment ambient of a real outdoor day.
- A render option can scale environment ambient below 0.8 on every channel (`f_1018a3d0`). Its value was not read.
- An actor field (`+0xa8`) selects one of two environment sets. What sets it for a player or a monster was not read.
- A flag-driven ambient pulse in `f_100cb4e0` (actor `+0x840`) also changes `Ga`. Its triggers are in `nameplate-lettering-size.md`, "Model pulse".
- Whether weapons, mounts or other attached models read the same stored colour.
- How the offscreen composite turns the draw opacity into screen opacity (`f_1001d3b0`).
- The entity update `f_100973f0` writes neutral while entity flag `+0x120` bit 9 is set and actor `+0x84` is 0.
  It skips entities whose identifier has a non-zero top byte, and colours with alpha 0. Which entities carry the flag is not read.
  It can end a kept tint on a player. That is the one point where a player may differ from a monster.
- Which mob skill or spell animation loads file 51103, and which targets the server lists for it.
- A recorded draw log shows a player back at neutral after a spell whose file has no restore stage. `f_100973f0` is a possible cause.
- Status states that write the stored colour were not surveyed.
- The measured colour on screen.

## Routine colour stage 0xA1

Scenario: `Routine colour stage 0xA1 (file 61548 clor): the target's first black dip and the jump to the final colour when the fade is cut`.

### Question

What does stage `0xA1` do to the target, which action plays the one shipped use, and when does its flag change the result?

### Rule

- `0xA1` runs the colour task of stage `0x2A` on the target's main colour, with the finish-on-end flag set. `0xA0` does the same on the source.
- The fade is the `0x2A` fade: linear from the current value to the stage colour over the stage duration.
- When the task is destroyed, a flagged task writes the stage colour. So a replaced fade ends on its final colour first.
- A flagged task under a foreign lock writes the stage colour too, when its first update destroys it.
- File 61548 is the Elvaan male weapon skill effect for result animation 257 (second per-race table, base 61547).
  No other race has `0xA0` or `0xA1` at animations 256 to 271.
- Its `main` runs `tgt1` for each target at 166/60 s. `tgt1` runs `clor` 25/60 s later, so `clor` starts at about 191/60 s.
- `clor` is `0x2A` stages with one `0xA1`: light grey-cyan at 0 (8), black by `0xA1` at 8 (8), cyan at 16 (8), black at 24 (8),
  cyan at 32 (6), black at 38 (6), grey-green at 42 (6), black at 48 (6), neutral at 54 (30). Units are 1/60 s.
- Each stage of this routine starts when the one before it ends or later, except black at 38. That stage runs 6 and is replaced at 42.
  So in this file the flag changes nothing when updates are exact: `0xA1` has reached black when the next stage starts.

### Inputs

Result category 3, result animation 257, actor race byte 3, the action's targets, lock tasks on the target.

### Where it was read

Stage handlers `0x1005B2EE` (`0xA0`) and `0x1005B34C` (`0xA1`) in `f_10057fb0`. Colour task `f_1005f6c0`, `f_1005f820`,
`f_1005f990`. DAT `ROM/199/85.DAT` routines `main`, `tgt1`, `clor`. Per-race table in `FFXiMain.dll`.

### Unknowns

- Which server action sends category 3 animation 257. LSB's weapon skill animation column holds 0 to 255.
- Whether an update lands between the end of `0xA1` and the next stage, so that the flag changes a frame.
- The measured colour on screen.

## Routine colour lock against overlay stages

Scenario: `Routine colour lock 0x88 against overlay colour stages 0x46 and 0x47 of another routine`.

### Question

Does a `0x88` lock block the overlay colour stages of another routine, and does a shipped pair overlap on one actor?

### Rule

- `0x46` and `0x47` start the colour task on the overlay channel of the source or target, for `CXiSkeletonActor` only.
- A new overlay task first ends the running overlay task. Then a lock of another routine task on that actor blocks it.
- So a blocked stage leaves the overlay colour where it is. It also stops a running overlay fade.
- "Another routine" means another routine task. A routine started by stage `0x03` is its own task.
  So a lock in a parent routine blocks the colour stages of its sub-routine.
- `0x88` locks the source actor only. The lock restores only the main colour when it ends.
- Overlay textures, offsets and UV stages are not blocked.

### Shipped pairs

Scan of the routine chunks of all 51578 FTABLE files of game 30261102_0 (292043 routines): 173 files hold `0x88`,
483 hold `0x46` or `0x47`, and 24 hold both. Files where the two are in different routine tasks of one action:

| File | Result (category 11) | Lock | Overlay stages in the sub-routine |
|---|---|---|---|
| 51111 `ROM/186/72.DAT` | animation 1464 | `main` at 0 for 100 | `cst0`, `0x46` at 0, 16 and 48 (colour `57 80 80 44` over 30 from 16) |
| 87023 `ROM/308/93.DAT` | animation 2280 | `cst0` at 0 for 270 | `ctx0`, `0x46` from 16 |
| 87010 `ROM/306/119.DAT` | animation 2267 | `main` at 0 for 170 | `tgt0` (called at 131), `0x47` at 3 and 7; same actor only on a self target |

A second scan of the same install looked for a blocked stage while an earlier colour task of the same channel still runs.
It walked each uncalled routine of the 175 files with `0x88`, one file at a time, with every `0x03`, `0x3B` and `0x57` call.
It ignored conditions and blocking holds. One hit: `ROM/245/35.DAT` (file 52675) `pop0`, `clri` against `clrw`.
The switch routine `mse0` calls them from separate blocks, so one run is read as taking one. The conditions were not decoded.
Pairs across two files or two actions were not scanned.

Any two actions can also overlap on one actor. The pairs above need one action only.
The scan did not cover pairs across two files, and it did not check the caller graph of the other 21 files with care:
in most of them the lock and the overlay stages sit in one routine, which its own lock does not block.

### Inputs

The actor's lock tasks, the routine task of each stage, the actor class.

### Where it was read

Lock stage `f_10057fb0` `0x1005B1DE`, lock task `f_1005f320`, `f_1005f3f0`. Overlay stages `0x1005B22B`, `0x1005B2A4`.
Colour task `f_1005f6c0` (owner compare on task field `+0x10`), set by `f_100747d0`. Routine start `f_10056bb0`, `f_10056ce0`.

### Unknowns

- No client run. The sub-routine case rests on the owner compare alone; a trial of file 51111 decides it.
- The default overlay colour of an actor, so what a fully blocked file 51111 shows on the body.
- How the overlay colour and texture reach the screen.

