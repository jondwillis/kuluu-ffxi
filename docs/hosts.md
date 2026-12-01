# Kuluu hosts

Two machines develop Kuluu at the same time. Each machine has its own clone, builds, and clients.
Shared state lives on the Mac mini, which is always on, and on GitHub.

## Machines

| | MacBook | Mac mini |
| --- | --- | --- |
| Hardware | M1 Max, 64 GB | M1, 16 GB |
| macOS | 27 | 15.3 |
| Clone | `/Users/jon/src/kuluu` | `/Volumes/Kuluu/src/kuluu` |
| Cargo build slots | 2 | 1 (`KULUU_BUILD_SLOTS=1` in `~/.zshenv`) |
| Shared services | none | Beads, shared leases, trial server |

Build the reference app on the host that runs it.
A build on the MacBook requires macOS 27, because the final link sets no deployment target.
A build on the mini targets macOS 15 and runs there.

## Shared services

The mini serves these on its Tailscale address `100.83.177.9`. They are not reachable from the LAN.

- **Beads:** Dolt server on port 3307, database `kuluu_next`. LaunchDaemon `com.kuluu.beads-dolt` starts it at boot.
  The mini backs it up nightly at 03:30. The MacBook copies that backup at 04:15.
  Keep `bd` at version 1.0.5 on every host. A newer `bd` can migrate the shared schema.
- **Shared leases:** database `kuluu_coord` on the same server. `scripts/lease.py` keeps build directory and port leases on each host.
  It keeps every other lease, such as accounts, the server clock, weather, re-trial families, and sessions, in the shared store.
- **Trial server:** Docker Compose project `xi-trial`, from `scripts/trial-server/compose.yaml`, under OrbStack.
  Ports: auth 58431, lobby data 58430, lobby view 58001, search 58002, map UDP 58430, database 34309.
  `zone_settings.zoneip` is `100.83.177.9`, so clients reach the map server directly over Tailscale.
- **Git:** GitHub `origin`, branch `kuluu-main`. Local `main` tracks it. Publish commits with `python3 scripts/hub_push.py`.
  Take the other host's commits with `hub_push.py --sync`. `hub_push.py --status` reports the difference.

## Per-host setup

- **Trial relay:** `scripts/trial_relay.py` forwards loopback TCP ports 58431, 58430, 58001, and 58002 to the trial server.
  LaunchAgent `com.kuluu.trial-relay` runs it. Launchers keep `--server 127.0.0.1`, which Kuluu's certificate pin requires.
- **Docker context:** `xi-trial` reaches the trial containers from either host, for example
  `docker --context xi-trial exec -i xi-trial-database-1 ...`. On the MacBook it connects over SSH.
- **Git setup:** run these once in each clone. The pre-push hook scans every push, including a plain `git push`.

  ```sh
  git checkout main && git branch -u origin/kuluu-main main
  git config core.hooksPath "$(pwd)/.githooks"
  ```

- **Private files:** trial credentials under `reference/xi-on-anything/build/milestone-evidence/` and
  `artifacts/network/login.cert` are ignored files. Copy them between hosts over SSH. Never commit them.

## Checks and failures

- `bd ready`, `python3 scripts/lease.py list`, `python3 scripts/trial_relay.py --check`, and `docker --context xi-trial ps`.
- When the mini is off or off the tailnet, `bd`, shared leases, and trials fail on both hosts.
  `lease.py` exits 4 for a shared lease. Report the outage. Do not record shared state in another store.
- OrbStack starts at login on the mini. After a reboot, log in to the mini to restore the trial server.
- Record the host with CPU, timing, and energy measurements. The two machines differ.
- Client launches on each host pass a capacity gate. Run `python3 scripts/host_capacity.py` for its state.
  The verify skill, section Host capacity, gives the budget and its per-host overrides.
