# World render: sub-area interiors

Charted 2026-12-27 from the game build 2026-11-02 translation and its installed data. No client ran.

## What loads and what drops a sub-area interior

Question: what loads a sub-area interior (example: zone 231, sub-area 357), and what makes the client drop it?

### Rule

Data. The zone DAT holds region records in its type 0x36 chunks: count at data offset 0x30, then 0x40-byte records from 0x40.
Each record has a position (0x00), rotation (0x0C), size (0x18), four-character name (0x24) and a 32-bit value (0x2C).
A record whose name starts with `m` or `M` is an interior region, and the value at 0x2C is a sub-area id.
The id can be 0. Such a region means "no interior".

Each in-game frame (function 10014390), with the client's own actor present:

1. The client tests the actor's position against the interior regions in record order (10182b10, 101776c0).
   A region is a box: record position, rotation, and full size (each half extent is half the size value).
2. The first region that holds the point gives its id. With no region, the result is -1 and nothing changes.
3. The client requests that id for interior slot 1 (10179ff0). A request is taken only while no load is in progress.
   - The current id: nothing changes.
   - 0, with an interior loaded: the client unloads the interior and sends c2s 0x0F2 with state 1, sub-map 0.
   - Another non-zero id, with a matching region record (10178f80): the client loads file `id + 100`
     (`id + 0x144F7` for ids 600 to 699), replaces the interior in the slot, and sends c2s 0x0F2 with state 1 and the id (10179d90, 10179d60).

So distance, time, and leaving the door region are not clear conditions. Entering a region with id 0, or with another id, is one.
In zone 231 (file 331, chunk `t_sa`), region `m6f9` gives 357: position (27.2, -2.5, 6.8), yaw 0.79, size 13 x 5 x 10.
Two later records give 0: `m6fk` (size 200 x 100 x 320 at -174.9, -26.8, 143.4) and `m6fl` (size 240 x 100 x 200 at 45.8, -26.3, 56.8).
`m6fl` covers the ground around `m6f9`. Record order makes the door region win inside it.
By this data, the interior drops as soon as the actor stands outside `m6f9` and inside `m6fl`.

Other inputs that change the interior:

- s2c 0x05B or 0x065 (handler 1009ee60) with mode 7, for the client's own character, unloads slot 1 (10179ff0 with id 0) and sends the same c2s 0x0F2.
- Zone login: a non-zero sub-map number in the login packet that differs from the zone number loads that interior (10094190, 1018d090).
- Two event instructions (100b8630, 100b8660) wait for a load or load a named interior (1018d070), and one sub-operation sends c2s 0x0F2 with state 2.
- A zone change rebuilds the zone, so the old interior does not survive it.

### Inputs

Own actor position, the zone DAT region records and their order, the current interior id, a load in progress, the packets above.

### Read

10014390, 10182b10, 101776c0, 101751e0 (region build; an `m` record with a non-zero first rotation component is left out),
10179ff0, 10179d90, 10179ed0, 10179d60, 100fc7d0, 1009ee60 and its jump table at 1009f29c, 10094190, 100b8660.
Zone 231 records from `ROM/1/32.DAT` of the 2026-11-02 install.

### Unknowns

- The position accessor (vtable slot 0x1BC) was not followed. The rule assumes it returns the actor's position, read twice.
- The role of the face tests (10177e70) when both points are equal; the rule assumes that they never hit.
- The wider life of function 10014390. It is the only walking-time caller of the lookup, but its caller chain was not followed to the frame loop.
- What server or event sends s2c mode 7, and what the event sub-operation with state 2 means on screen.
- The extent of the interior geometry relative to the door region. It decides what a player can see when the interior drops.
