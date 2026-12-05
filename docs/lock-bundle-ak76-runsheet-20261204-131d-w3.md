# Run sheet: 0x00E door kind and 24 byte label, network indicator jitter, loss and blackholes (bundle kuluu-next-ak76)

Author: survey-131d-w3, 2026-12-04. Label `synthetic provider (not LSB-produced behaviour)`.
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
4. Credentials: `local N creds <login>.json build/survey-131d-w3/ref.json` and `nat.json`. Launch the reference with `scripts/run-reference.py` and Kuluu with `scripts/run-client.py`, baseline profile, `--server-ports` as printed. Stop at the first setup failure.

## R1. Zone 235 Bastok Markets (gap: door-kind name and 24 byte label)

Both clients at Bastok Markets (-158.4, -4.839, -117). One GM line per step, 2 s apart, under 130 bytes.
Render per viewer with `local N render turnclip-0x00e-spawn-2712 --set <offset>:<type>=<value>` as in w21 and w48.
Burst capture 25 fps or more, resend every 0.7 s.

1. R1a label at a visible spot: spawn a rule D actor (0x01 at 0x34, 24 byte name from 0x35, ActIndex 1001) with the position fields 0x0C and 0x14 set a few units ahead of the facing, not beside the player. Capture the whole reference label and the Kuluu label. Expected from w48: reference 22 characters or more, Kuluu 14.
2. R1b door kind: read a door record of zone 235 with `local N sql "SELECT npcid, polutils_name, look FROM npc_list WHERE zoneid=235 AND polutils_name LIKE '%Door%'"`. Spawn a static ActIndex with look kind 2 and that door model, 0x01 marker name at 0x34. Capture both clients. If neither draws an actor, record that and stop.
3. Restore: zone out with `!zone 234` and back, or `lock release`.

## N1. Network proxy (last). Gap: Network indicator under jitter, upstream loss, blackholes and zone change

Use the schedule of block B5 in [run sheet 20261203](lock-bundle-ak76-runsheet-20261203.md). Local slot: map the slot's map UDP port to the proxy port 54310, then `local N sql "UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=54310"`. Run the reference first, then Kuluu, each with a fresh proxy and a log in `build/survey-131d-w3/`. Capture the HUD every 1 s. Optional zone-line walk after the schedule.

## Cleanup

`/shutdown` both clients and confirm the PIDs end. Stop the proxy. `local N lock release`. `lease.py release`. `host_capacity.py release --actor survey-131d-w3`.
