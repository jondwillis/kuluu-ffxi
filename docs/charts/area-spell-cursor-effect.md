# Area spell cursor: the drawn effect

Read from game 30261102_0 (`reference/xi-on-anything/generated`, `FFXiMain.unpacked.dll`, image base
0x10000000) and its DAT file 52743 (`ROM/328/76.DAT`). No live trial confirms the composed picture yet.

## Ring and disc

Scenario: `Area spell cursor on a hostile sub-target (Banishga <stnpc>) draws the blue ground disc and ring`.

### Rule

- A spell's range loads a sub-actor of kind 0x52 with DAT file 52743. A ground target loads kind 0x53.
- The range runs routine `clp0` and the ground target runs `clp1`. Each restarts every 60 frames.
- `clp0` starts generators `cc00` and `cc01` at frame 0 and `cd00` at frame 18. `clp1` uses `fc00`, `fc01`, `fd00`.
- Each element lives 120 frames, so two elements of each generator overlap. It stands 0.8 yalm above the actor.
- The sub-actor's scale is (r, 0.15 r + 1, r) for a range of r yalms, and (r, 1, r) for a ground target.
- Mesh vertex colours are the raw bytes over 255. The texture is `jiws`. No element writes depth.
- The depth test is on. The meshes are level, so the ground and actors cut them.

| Layer | Mesh | Blend | Element colour (bytes) | Scale | Alpha track | Texture offset |
|---|---|---|---|---|---|---|
| `cc00` ring | `cla0`: wall of radius 1, height -1 to 1 | alpha (0x44) | 48 48 128 | 1 1 1 | `ac0a`: 0, 0.42 at 21% and 47%, 0 | none |
| `cc01` glow | `cla1`: wall, height -0.75 to 0.75 | additive (0x48) | 58 48 128 | 1 0.8 1, random yaw | `ac1a`: peak 0.44 at 28% | U 0.002 each frame, V track `ac0v` 0.24 to 0.74 |
| `cd00` disc | `dsc0`: flat annulus, radius 0.364 to 1 | alpha (0x44) | 38 38 98 | x and z 0.2 to 1 at 50% (`ad0x`) | `ad0a`: 0.30 at 50%, 0.32 at 54%, 0 at 100% | none |

- The wall vertex alpha is 128 in a band of height -0.017 to 0.017 and at most 19 outside it, down to 0.
  That band is the ring line, and the rest is the faint glow above and below it.
- The disc vertex alpha is 0 at the inner edge, 89 near the outer edge and 128 on it. The middle stays clear.
- One disc grows to the ring in one second, then fades there during the next second.

### Where it was read

- Area state on the actor: `f_1009ade0` and `f_1009af60`. Sub-actor creation: `f_1008f740`, kinds 0x52 and 0x53.
- DAT file id 0xCE07: `f_100d2f60`.
- Radius and scale: `f_100ca310` (range) and `f_100ca730` (ground). Constants `0x1032be5c` (0.15), `0x1032a61c` (1.0).
- The radius is `f_1009aec0`; the ground radius is `f_1009af20`. Both read the table at `0x10365488`.
- Scale vector use: `f_100c63d0`.

### Unknowns

- The ground-target radius source (`f_1009af20`, actor word +0x138 bits 27 to 30). Kuluu keeps 6 yalms.
- The reference draws the element yaw from `rand()`. Kuluu spreads it by the emission number.
