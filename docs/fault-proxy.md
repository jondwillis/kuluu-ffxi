# Network fault proxy

`scripts/fault_proxy.py` forwards UDP and TCP between one client and one server.
It adds delay, loss and timed blackholes. Use it for network-indicator and session-loss trials.
Bead: `kuluu-next-osxd`. It uses the Python standard library only.

## Run

```
python3 scripts/fault_proxy.py run --seed 1 --log /tmp/fp-<owner>.jsonl --sock /tmp/fp-<owner>.sock \
  --map udp:PORT_A:100.83.177.9:58430 --map tcp:PORT_B:127.0.0.1:58430
```

- Give one `--map proto:LISTEN:HOST:PORT` flag for each forwarded port. Repeat the flag as needed.
- Run one proxy for each client. SIGINT and SIGTERM stop it and remove the control socket.
- `--seed` makes loss and jitter repeatable. `--schedule FILE` replays a JSON list of steps.

A schedule step has this form: `{"at_s": 10, "action": {"cmd": "blackhole", "dir": "s2c", "seconds": 18}}`.
Other actions are `{"cmd": "set", "dir": "s2c", "key": "loss", "value": 0.3}` and `{"cmd": "clear"}`.
`at_s` counts from proxy start.

## Control

Use `--sock` on `ctl` when `run` used a non-default socket.

```
fault_proxy.py ctl --set s2c.loss=0.3          # keys: delay_ms, jitter_ms, loss
fault_proxy.py ctl --blackhole s2c 18          # drop for 18 s from now
fault_proxy.py ctl --blackhole s2c 18 --after 5  # start 5 s from now
fault_proxy.py ctl --clear
fault_proxy.py ctl --status
```

Directions are `c2s`, `s2c` and `both`. Delay and jitter keep TCP order. UDP jitter can reorder packets.

## Log

`--log` appends JSON lines. Each line has `ev`, `mono` (monotonic seconds) and `wall` (Unix seconds).
Events: `start`, `map`, `fault` (every change, including scheduled starts), `stats` and `stop`.
`stats` appears each second that has traffic. It holds `fwd`, `drop` and `bytes` for each direction.
Line the `wall` field up with client capture times.

## Limits

- TCP loss and blackhole drop chunks, so the stream breaks. Use them to force a lobby or session loss.
- A fault applies to all maps of that proxy instance. The proxy has no per-port faults.
- One instance serves one client: `UdpFront` keeps one client address and one upstream socket.
- Both clients have run through a map UDP proxy (`docs/lock-bundle-ak76-paired-observations-w103-20261203.json`, `network-loss-delay`).
  A lobby TCP map has no recorded client run. Launch lines: `docs/runsheets/gap-local-server-survey-b64a-w16-20261227.md`, Hold 2.

## Leasing a port

`scripts/lease.py acquire reference-port:<port>` is for reference control ports.
The lease tool treats any resource that ends in `port:<N>` as a local port lease.
Use a neutral name, for example `proxy-port:54300`.
Pick an unused port, and acquire it before you start the proxy. Release it afterwards.

```
BEADS_ACTOR=<owner> python3 scripts/lease.py acquire proxy-port:54300 --note kuluu-next-osxd
BEADS_ACTOR=<owner> python3 scripts/lease.py release
```

Stop and abort if the output says `held by`.

## Pointing a client at the proxy

| Client | Redirect | Source |
| --- | --- | --- |
| Kuluu | `--server-ports AUTH,DATA,VIEW,SEARCH` sets the four lobby ports. The host stays `127.0.0.1`. | `scripts/run-client.py:91`, `:129` |
| Reference | `--server-ports AUTH,DATA,VIEW` sets the three lobby ports. The host stays `127.0.0.1`. | `scripts/run-reference.py:393`, `:502` |
| Reference host | The host accepts `--authport`, `--dataport` and `--viewport`. | `reference/xi-on-anything/host/host64.c:1324` |

Both launchers fix the host to `127.0.0.1`. Kuluu pins its certificate to loopback (`scripts/trial_relay.py:2`).
The proxy therefore listens on loopback. The TLS auth port needs a TCP map. The proxy only copies bytes, so TLS passes through.
The defaults point at the shared trial relay: 58431, 58430, 58001, 58002 (`docs/hosts.md:51`).
For example, map `tcp:54300:127.0.0.1:58430` and launch with `--server-ports 58431,54300,58001,58002`.

### Map server address

No launcher flag sets the map server address. The lobby sends the map IP and port in its packets.
The server takes them from `zone_settings.zoneip` and `zoneport` (`scripts/trial_relay.py:11`, `docs/hosts.md:37`).
The trial server sets `zoneip` to the Tailscale address `100.83.177.9`. The synthetic provider sets it from `XI_SURVEY_HOST` and
the data port (`scripts/synthetic_provider.py:236`, `:457`; `docs/synthetic-provider.md:29`).
The map port is the same as the data port, 58430 or 59430 UDP (`docs/hosts.md:36`, `:41`).

So a TCP-only proxy for the lobby does not intercept map traffic. Clients still send map UDP straight to `zoneip:zoneport`.
To fault the map link, the lobby must advertise the proxy address. Two options remain open:

1. Set `zone_settings.zoneip` and `zoneport` to the proxy for the trial. The synthetic provider already rewrites them on staging.
   Do not change those scripts without the owner of `scripts/synthetic_provider.py`.
2. Rewrite the map address inside the lobby TCP stream in the proxy. This needs packet knowledge. It is not built.

The proxy must bind the address that `zoneip` names. A loopback bind works only if `zoneip` is `127.0.0.1`.

## Remaining live acceptance (`kuluu-next-osxd`)

1. Lease a proxy port, and the trial accounts and lock server that the trial needs.
2. Choose option 1 or 2 above so that the map address reaches the proxy. Record the choice.
3. Start the proxy for the reference. Run `scripts/run-reference.py --server-ports ...`. Apply `--blackhole s2c 18`, then `--set s2c.loss=0.3`.
4. Repeat for Kuluu with `scripts/run-client.py --server-ports ...`.
5. Capture both network indicators. Align them with the proxy log by `wall` time.
6. Link this page from the triage of `kuluu-next-ucg3.19`, `kuluu-next-ucg3.19.2` and `kuluu-next-f6s0.32.3`.
