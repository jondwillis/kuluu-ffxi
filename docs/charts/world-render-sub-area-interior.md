# World render: sub-area interiors

Charted 2026-12-27 from the game build 2026-11-02 translation and its installed data. No client ran.

## What loads and what drops a sub-area interior

Question: what loads a sub-area interior (example: zone 231, sub-area 357), and what makes the client drop it?

### Rule

Data. The zone DAT holds region records in its type 0x36 chunks: count at data offset 0x30, then 0x40-byte records from 0x40.
Each record has a position (0x00), rotation (0x0C), size (0x18), four-character name (0x24) and a 32-bit value (0x2C).
A record whose name starts with `m` or `M` is an interior region, and the value at 0x2C is a sub-area id.
The id can be 0. Such a region means "no interior".
When the client builds its region list, it leaves out an `m` record whose 32-bit value at offset 0x0C is not zero (101751e0).

Each in-game frame (function 10014390), with the client's own actor present:

1. The client tests the actor's position against the interior regions in record order (10182b10, 101776c0).
   A region is a box: record position, rotation, and full size (each half extent is half the size value).
2. The first region that holds the point gives its id. With no region, the result is -1 and nothing changes.
3. The client requests that id for interior slot 1 (10179ff0). A request is taken only while no load is in progress.
   - The current id: nothing changes.
   - 0, with an interior loaded: the client unloads the interior and sends c2s 0x0F2 with state 1, sub-map 0.
   - Another non-zero id, with a matching region record (10178f80): the client loads file `id + 100`
     (`id + 0x144F7` for ids 600 to 699), replaces the interior in the slot, and sends c2s 0x0F2 with state 1 and the id (10179d90, 10179d60).

So distance, time, and leaving the door region are not clear conditions. Entering a kept region with id 0, or with another id, is one.
In zone 231 (file 331, chunk `t_sa`), region `m6f9` gives 357: position (27.2, -2.5, 6.8), yaw 0.79, size 13 x 5 x 10.
Its value at 0x0C is zero, as for the other 12 interior regions of the zone.
The two records with id 0, `m6fk` and `m6fl`, hold 503 and 502 there, so the client never tests them.
So zone 231 has no region that clears an interior. Walking cannot drop 357; only another interior region replaces it.
This agrees with the recorded walk of survey-b64a-w48, which saw no clear at (2.8, 30).

Other inputs that change the interior:

- s2c 0x05B or 0x065 (handler 1009ee60) with mode 7, for the client's own character, unloads slot 1 (10179ff0 with id 0) and sends the same c2s 0x0F2.
- Zone login: a non-zero sub-map number in the login packet that differs from the zone number loads that interior (10094190, 1018d090).
- Event instructions (100b8630, 100b8660) wait for a load or load a named interior (1018d070) with no packet. One sub-operation of 100b8660 sends c2s 0x0F2 with state 2.
- A zone change rebuilds the zone, so the old interior does not survive it.

### Inputs

Own actor position, the zone DAT region records and their order, the current interior id, a load in progress, the packets above.

### Read

10014390, 10182b10, 101776c0, 101751e0 (region build),
10179ff0, 10179d90, 10179ed0, 10179d60, 100fc7d0, 1009ee60 and its jump table at 1009f29c, 10094190, 100b8660.
Zone 231 records from `ROM/1/32.DAT` of the 2026-11-02 install.

### Unknowns

- The position accessor (vtable slot 0x1BC) was not followed. The rule assumes it returns the actor's position, read twice.
- The role of the face tests (10177e70) when both points are equal; the rule assumes that they never hit.
- The wider life of function 10014390. It is the only walking-time caller of the lookup, but its caller chain was not followed to the frame loop.
- What server or event sends s2c mode 7, and what the event sub-operation with state 2 means on screen.
- The extent of the interior geometry relative to the door region. It decides what a player can see when the interior drops.

## Interior effect directories (kuluu-next-fk50.257)

The lanterns of the ferry docked at Selbina are not generators of the ship file (31007, 31008) or of the zone file 348.

- Data: sub-area 485 (file 585) holds auto-run generators `lt01` to `lt04` in `r_1s/effe/ship`, and point lights `l_01`, `l_02` in `r_1s/mode`.
- Measured: at Selbina `!pos 20 -2.39 -63` with the ferry docked, the reference census holds the four `ship` generators running (stage 57).
  Kuluu held none of them, while it drew the interior's meshes.
- Kuluu: `zone_particles` starts the static and haze generators of the active interior and drops them when the interior leaves.
  The interior's point lights already load through `ZonePointLights`.
- Not read: the reference code that starts an interior block's generators.
