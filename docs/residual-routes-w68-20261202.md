# Residual routes, survey-f8a8-w68 (2026-12-02)

Static research only. No client launch, no lease, no database write.
Gaps: Zeruhn fade (`kuluu-next-fk50.15.3`) and ferry spline (`kuluu-next-f6s0.30.1`).
Both routes run on xi-trial. No new Bead is needed.

## A. Lit river with the op 0x2E fade band (North Gustaberg, zone 106)

Source: zone DAT `ROM/0/123.DAT` of install `30261102_0`.
The generators `kt01` to `kt13` are river tiles with section 3 payload near 60, far 100.
The Zeruhn river uses near 80, far 100, so the far edge is equal and the near edge is 20 yalm lower.
The scene is outdoor, so it is lit in Vana daytime (Vana 06:00 to 18:00).
Wait for Vana day before any capture. Dusk and night darken both clients.

Distances below are camera to tile centre, from the tile bounds in the MMB header.
The renderer adds the scaled bounding radius (fk50.71), so treat each distance as an estimate.
Re-measure with `FFXI_MOTIONLOG` and the eye row before the paired read.

### Standing positions

Use `!pos x y z 106` with no rotation byte. Then set the view with `scripts/camera_view.py`.
Use the same `--look-rot` and `--pitch` in both clients.

| Id | `!pos` | Role | Line of sight to tiles 1 to 6 (distance, yalm) |
|----|--------|------|------------------------------------------------|
| A1 | `!pos -300 40 390 106` | Canyon rim, far side of the band | 119, 95, 73, 79, 105, 138; all six clear in the ray test |
| A2 | `!pos -280 103.75 440 106` | River bed, inside the near edge | tile 1 at 58, tile 4 at 63 clear |
| A3 | `!pos -280 102.75 450 106` | River bed, second near sample | tile 1 at 55 clear |

Notes:
- A1 spans the full band. Tiles 3 and 4 sit at 73 to 79, below 80. Tiles 1, 5 and 6 sit beyond 100.
- A1 clear result holds only at eye y 40.0. At eye 1.6 yalm above the floor the ray test reports blocks. Raise the eye with the in-game camera and check the view first.
- A2 and A3 give the near reference, inside the fade-in. They view the tile edge-on, as in Zeruhn. Use pitch -0.3.
- Step the eye along the rim in 10-yalm steps in x or z between A1 and the bed to move tiles across 60 and 100.

### camera_view arguments

```
python3 scripts/camera_view.py reference --port <port> --pitch -0.25 --look-rot 192 --motionlog <FFXI_MOTIONLOG>
python3 scripts/camera_view.py kuluu --help
```

- A1: look-rot 192 (toward +z along the canyon), pitch -0.25.
- A2 and A3: look-rot 192 and pitch -0.3.
- Rotation byte convention: 0 = +x, 64 = -z, 128 = -x, 192 = +z.
- The reference camera chase distance is about 5.6, the Kuluu one 4.0. Use the motionlog eye row to align distances.

### Pairing steps

1. Confirm Vana daytime and the baseline profile in both clients.
2. `!pos` to A1, set the view, capture both clients with the eye row.
3. Move to A2 and A3 and repeat.
4. Count lit tiles and compare luminance step positions with the 60 and 100 yalm distances.
5. Water colour already differs (needs-fix, fk50.15.3). Compare tile presence and fade position, not colour.

## B. Selbina ferry boarding (zone 248)

### Cause of the w66 result

Boarding is not an on-enter trigger. The w66 runs expected one.
Source: the xi-trial image, read through `docker --context xi-trial exec`.

- `/server/data/zones/selbina/zone.yaml` and `npcs.yaml` define the transport, its cuboid trigger area and the ship NPC. LSB data drives transports from YAML, so no script toggle disables them.
- `/server/scripts/globals/transport.lua` and `/server/scripts/zones/Selbina/Zone.lua` define `onTransportEvent`.
- The map server runs `TransportDepart`, then `sendTransportEvent`, then Lua `onTransportEvent`. This happens at departure. It applies to characters inside the boundary area at that moment.
- Transports are enabled in `/server/settings`. Nothing in the settings disables them.
- Cycle: 1152 s (8 Vana hours), offset 920 s. Arriving 41 s, docked 192 s, closing 1 s, then departure.
- The w66 clients were out of the cuboid at departure. One was relaunching the zone at 06:40:19 to 06:40:21. The reference walked at height 1.04, outside the cuboid y range.
- A ship model needs the client to hold look size 4, model word 4 and animation 18 for the 0x00E entity. The client then loads transport DAT 31008 (`ROM/62/117.DAT`). `ffxi-dat/src/vehicle.rs` `size4_model` selects the loader (file id 31004 plus selector) unless the animation is 55 (static).
- The hull is probably posed through the arrival and departure animation paths. This is unverified. Capture from cycle second 920 to 961 and after departure.

### Conclusion

Boarding is producible on xi-trial without a lock overlay. The earlier "no event" result was a timing and position error, not a server fault.

### Steps

1. Lease a trial account as usual. Place the character inside cuboid 485 at the dock (`!pos` on the dock plank, y at floor height, not above it).
2. Compute docked start at cycle second 961 and departure at the end of the 192 s dock window, from the Humilitie announcement.
3. Stay still inside the cuboid through departure. Do not zone or relaunch.
4. Expect `onTransportEvent` at departure, then the ride and the 0x3E spline on the client.
5. Capture the client entity row (type, model word, animation) during arrival and after departure in both clients.
6. If no ship model draws while the entity row matches, the draw path is the finding. Record it against `kuluu-next-f6s0.30.1`.

The lock server overlay is not needed. The route does not need a new Bead.
