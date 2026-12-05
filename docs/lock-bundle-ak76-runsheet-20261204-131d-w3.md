# Run sheet: 0x00E door kind and 24 byte label, network indicator jitter, loss and blackholes (bundle kuluu-next-ak76)

Author: survey-131d-w3, 2026-12-04. Fixture repaired by survey-131d-r4 (lit hour, smoke step, FFXI_AGENT_LISTEN, tested generator). Label `synthetic provider (not LSB-produced behaviour)`.
Base: [w48 observations](lock-bundle-ak76-0x00e-long-name-paired-observations-20261204-w48.json), [w21 observations](lock-bundle-ak76-0x00e-name-variants-paired-observations-20261204-w21.json), [name rule research](npc-0x00e-name-selection-research-20261204-w12.json), [run sheet 20261203 block B5](lock-bundle-ak76-runsheet-20261203.md), [network research](network-indicator-research-20261202.md), [fault proxy](fault-proxy.md).
One local server slot, one pair reservation. About 75 min.

## Members and state

| Bead | Gap | State |
| --- | --- | --- |
| `kuluu-next-ak76.1` | s2c 0x00E residual: door-kind name and the full-length reference label for a 24 byte rule D name | READY. Fixture `turnclip-0x00e-spawn-2712` rendered per w48 (extended to 96 bytes). |
| `kuluu-next-ucg3.19.3` | Network indicator under jitter, upstream loss, blackholes and zone change | READY. `scripts/fault_proxy.py` and the B5 schedule exist. Runs last: it rewrites `zone_settings`. |
| `kuluu-next-yxn4.73` | Dialog formatter 7F 93 | No unscored leg: gaps 682 and 793 scored 2026-12-02 and the w34 rows hold. Not run. |

## P0

1. `python3 scripts/hub_push.py --sync`; `BEADS_ACTOR=survey-131d-w3 python3 scripts/host_capacity.py reservations`.
2. `BEADS_ACTOR=survey-131d-w3 python3 scripts/synthetic_provider.py local any lock acquire --ttl 2h --note kuluu-next-ak76`. Record the slot, the ports and the host.
3. `BEADS_ACTOR=survey-131d-w3 python3 scripts/lease.py acquire reference-port:<n>`, `kuluu-keydrive-port:<n>`, and `proxy-port:54310` for N1.
4. Credentials: `local N creds <login>.json build/survey-131d-w3/ref.json` and `nat.json`. Launch the reference with `scripts/run-reference.py` and Kuluu with `scripts/run-client.py`, baseline profile, `--server-ports` as printed. Launch Kuluu with `FFXI_AGENT_LISTEN=/tmp/survey-131d-r4-kul.sock FFXI_KEY_DRIVE=127.0.0.1:<port>` so the `!` GM lines go through the agent socket ([agent socket](kuluu-agent-socket.md)); `pair_drive.py` needs it. Stop at the first setup failure.

## R1. Zone 235 Bastok Markets (gap: door-kind name and 24 byte label)

Cause of the w3 setup failure: the frames were night-dark (luma about 14) and `!addtime` alone does not move the reference clock, which resyncs only at zone-in ([airship research](airship-attendant-research-20261202.md)). The positions and packet layout are the ones that w21 and w48 drew at (-158.4, -4.839, -117), so the fixture position is not at fault.
Packets come from `scripts/ak76_00e_packets.py` (tests: `scripts/test_ak76_00e_packets.py`). It writes 96-byte packets (header 0x300E) 3 to 4 yalms from the standing point and prints the `!inject` line. Same packet for both clients: the ids are static zone 235 ids, not per-character.

Lit start, in each client, one GM line per step, 2 s apart, under 130 bytes:

1. `!addtime <seconds>`, then `!time`. Aim for Vana'diel 10:00 to 14:00 (an absolute offset, one Vana'diel minute is 2.4 s). Then `!zone 234` and `!zone 235` so the reference resyncs. Wait 12 s.
2. `!pos -158.4 -4.839 -117 235 15` (facing the fixture actor at (-155, -114)).
3. Capture a frame in each client. Gate: mean luma above 60 in both. If not, repeat step 1 with another hour. Do not continue dark.

Smoke (one actor, both clients, before anything else):

1. `python3 scripts/ak76_00e_packets.py smoke`, type the printed `!inject` line in each client, resend every 0.7 s for 4 s. Burst capture 25 fps or more.
2. Pass: an actor labelled `Turner` is visible in both (w21 V1: matched). If either client shows no actor, stop and record which one, the luma, and `docker logs` of the map container for "Cannot open file". Do not run R1a or R1b.
3. Confirm the reference control port still answers (`ping`) after the capture. If it closed, record the stderr tail of the reference before relaunching once.
4. `!zone 235` and `!pos` again to clear the smoke actor.

Render step sets one GM line per step; the old `render --set` route still works but the script is the source of the 96-byte layout.

1. R1a label at a visible spot: `python3 scripts/ak76_00e_packets.py long24 --slot 0`, then `--slot 1` and `--slot 2` (positions and ActIndex 1001 to 1003). One per step, `!zone 235` and `!pos` between them. Capture the whole reference label and the Kuluu label. Expected from w48: reference 22 characters or more, Kuluu 14.
2. R1b door kind: `python3 scripts/ak76_00e_packets.py door` (look kind 2, ActIndex 2033; w21 V6 drew no actor in either client). To use a real door model, read one with `local N sql "SELECT npcid, polutils_name, look FROM npc_list WHERE zoneid=235 AND polutils_name LIKE '%Door%'"` and re-run with `--name`; model patching needs `synthetic_provider.py render turnclip-0x00e-spawn-2712 --set 48:u16=2 --set 50:u16=<model>`. Capture both clients. If neither draws an actor, record that and stop.
3. Restore: zone out with `!zone 234` and back, or `lock release`.

## N1. Network proxy (last). Gap: Network indicator under jitter, upstream loss, blackholes and zone change

Use the schedule of block B5 in [run sheet 20261203](lock-bundle-ak76-runsheet-20261203.md). Local slot: map the slot's map UDP port to the proxy port 54310, then `local N sql "UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=54310"`. Run the reference first, then Kuluu, each with a fresh proxy and a log in `build/survey-131d-w3/`. Capture the HUD every 1 s. Optional zone-line walk after the schedule.

## Cleanup

`/shutdown` both clients and confirm the PIDs end. Stop the proxy. `local N lock release`. `lease.py release`. `host_capacity.py release --actor survey-131d-w3`.

## Corrections from survey-131d-w5 (2026-12-04)

- On a local slot, run the generator with `--out-dir ~/kuluu-local-server-N/packets`. The default directory is not mounted into a slot server.
- `!pos` takes no rotation. Drop the trailing `15`; it is read as a player name and the command fails. Order is x, height, depth.
- The standing point (-158.4 -4.839 -117) is dark under a roof. Use the zone-in point `!pos -177 -8 -29.3 235` (lit, heading east). Place actors 3.5 yalms east at (-173.5..-174, -8, -29.3, -26.3 or -32.3), off the line behind the self plate.
- Results: [paired observations](lock-bundle-ak76-paired-observations-20261204-131d-w5.json).
