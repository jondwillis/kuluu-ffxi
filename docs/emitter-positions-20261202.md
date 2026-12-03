# Emitter positions: La Theine wata and Dangruf Wadi 0x2C (2026-12-02)

Bead: kuluu-next-pscc. Consumer: kuluu-next-sgqb.

## Provenance

- Install: `retail` registered install. Read only; nothing copied into the repository.
- La Theine Plateau, zone 102: file id 202, `ROM/0/115.DAT`, sha256 `63a7f2474ec5c0fae8eec34f2a5f5d37ef95d55b8dec33bc1e9f43f433e872e2`.
- Dangruf Wadi, zone 191: file id 291, `ROM/0/52.DAT`, sha256 `01980b398442673af7ee11a683b131ee3941e9afd48f01fa49590aca3c4e79c3`.
- Tools: `ffxi-dat/examples/zone-generators.rs` and `collision-triangles.rs`, driven by `scripts/emitter_poses.py`. Kuluu commit base ac9a10b5.
- Positions come from the generator setup block (offset +16 of the standard setup record), in zone (MZB) coordinates. Kuluu places them without a further transform.
- Kind is the setup block byte at +29. Kuluu does not parse kind 0x2C (`LinkedDataKind::from_byte` returns `None`), so the geyser has no drawn owner there.
- The retail zone effect tree holds each wata chunk twice with identical position. The script collapses the copies.

## La Theine Plateau (zone 102), kind 0x0E sprite sheet, mesh `wat1`

| DAT path | kind | emitter x, y, z | floor y under emitter | stand x, y, z | rot byte | line |
|---|---|---|---|---|---|---|
| /f_la/effe/wata/wat7 | 0x0E | 398.297, 68.475, 310.983 | [] | [405.37, 70.68, 318.05] | 96 | `!pos 405.37 70.68 318.05 102 96` |
| /f_la/effe/wata/wta4 | 0x0E | 369.794, 51.375, 296.825 | [51.88, 51.88] | [379.45, 51.86, 294.24] | 139 | `!pos 379.45 51.86 294.24 102 139` |
| /f_la/effe/wata/wta2 | 0x0E | 371.794, 67.375, 304.801 | [68.47] | [364.07, 67.65, 306.87] | 11 | `!pos 364.07 67.65 306.87 102 11` |

All 26 wata emitters sit under `/f_la/effe/wata`. Run `python3 scripts/emitter_poses.py 102 --dirs wata` for the full list. wta1 and wta6 have no flat floor within 6 yalms.

## Dangruf Wadi (zone 191), kind 0x2C, mesh `wave`

| DAT path | kind | emitter x, y, z | floor y under emitter | stand x, y, z | rot byte | line |
|---|---|---|---|---|---|---|
| /h_gu/effe/ekn1/wave | 0x2C | -432.207, 5.349, 6.09 | [3.88, 3.88] | [-426.21, 4.1, -4.3] | 171 | `!pos -426.21 4.1 -4.3 191 171` |
| /h_gu/effe/ekn2/wave | 0x2C | -232.207, 5.349, 526.09 | [3.88, 3.88] | [-236.07, 4.0, 527.13] | 11 | `!pos -236.07 4.0 527.13 191 11` |
| /h_gu/effe/ekn3/wave | 0x2C | -472.806, 5.349, 206.19 | [3.89, 3.89] | [-472.81, 4.43, 192.19] | 192 | `!pos -472.81 4.43 192.19 191 192` |

The earlier guess (-133.1, 3, 133.2) is more than 300 yalms from every 0x2C emitter. It is not a geyser site.

## How the poses were chosen

- Stand point: 4 to 14 yalms from the emitter, on a collision floor within 6 yalms of the emitter y.
- Floor stays level (0.5 yalm) at four probe points 1.5 yalms away and one 3 yalms toward the emitter. This rejects ledge edges and pits.
- Heading is a rotation byte toward the emitter: 0 is +x, it grows toward -z, 256 per turn. This is the convention of `collision_obstacles.py`. It is not verified; confirm it in Kuluu first.
- Floor y is the nearest collision floor to the emitter y. Emitters sit within about 1.5 yalms of the floor. The y sign convention is the zone one, same as `!pos`.

## Open

- The poses use collision floors, not the server navmesh. Walk each pose once before a lock trial.
- Whether the wave generator draws at all, and under which gate, stays for kuluu-next-sgqb.
