# 0x00E despawn bit 0x20, then a partial 0x00E (2026-12-26)

Bead: kuluu-next-w7r7.68. Laptop, local LandSandBoat server slot 2, packet injection with `!inject` (synthetic, not server-produced).

## Identity and method

- Reference: pin `4cb22de`, root `build/reference-november`, game `30261102_0`, baseline profile, character Surveyref.
- Kuluu: `kuluu-e7d827663` (`build/implement-084c-stage22c/bin/`), baseline profile, character Surveynat. One client ran at a time.
- Zone 234, `!pos 112.5 0.994 -58`, both cameras facing east.
- Packets: 0x00E with SendFlg `0x30` (despawn), then about 12 s later SendFlg `0x01` (position only, moved 2 to 2.5 yalms).
- Two actors. *Server-known* is Home Point #2 (id 17735749, index 69). *Server-unknown* is an injected actor (id 17736680, index 1000),
  spawned from a copy of a server full update (SendFlg `0x0F`, model 51).
- Evidence: `artifacts/implement-084c-w651/`. Reference `j-strip.png`, `k-strip.png`, `tap-c2s.json`, `tap-s2c.json`.
  Kuluu `km-strip.png`, `ks-strip.png`, `kz-strip.png`.

## Results

| Step | Reference | Kuluu |
| --- | --- | --- |
| After `0x30`, both actors | not drawn, Tab skips it; the record stays, with a hide flag | not drawn, Tab skips it; the record is removed |
| Partial, server-unknown, zero body after the position | record deleted; not drawn; Tab skips it; no c2s 0x016 | record created again with no model; not drawn; **Tab targets it** |
| Partial, server-unknown, body still holding model 51 | same as above | **drawn again** at the new position; Tab targets it |
| Partial, server-known, zero body | client sends c2s 0x016 for index 69; the full reply redraws it; Tab targets it | record created with no model; not drawn; Tab skips it; no redraw |

- The reference's redraw of the server-known actor comes from the server's reply, at the server's position.
  The partial alone draws nothing.
- Kuluu reads the model bytes of a partial that does not flag a look block. The reference ignores them.
- Kuluu sends c2s 0x016 only after events and in its keepalive path (`build_subpacket_actor_request`), not for this case.

## Not observed

- A mob, and a partial that the server itself produces after bit 0x20. The server's partial body content was not checked.
- Why the reference sent no 0x016 for index 1000. An index outside the zone's actor list is one possibility.
- Why Kuluu's Tab skips the model-less record at index 69 and takes the one at index 1000.
