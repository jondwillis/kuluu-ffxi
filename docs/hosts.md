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
| Shared services | none | Beads, shared leases, trial server, lock server |

Build the reference app on the host that runs it.
A build on the MacBook requires macOS 27, because the final link sets no deployment target.
A build on the mini targets macOS 15 and runs there.

## Shared services

The mini serves these on its Tailscale address `100.83.177.9`. They are not reachable from the LAN.

- **Beads:** Dolt server on port 3307, database `kuluu_next`. LaunchDaemon `com.kuluu.beads-dolt` starts it at boot.
  The mini backs it up nightly at 03:30. The MacBook copies that backup at 04:15.
  Keep `bd` at the same version on every host: 1.3.4 from Homebrew, schema v66. The server runs Dolt 2.7.8; `bd` 1.3.4 needs 2.6.0 or later.
  Upgrade `bd` on both hosts together. A newer `bd` refuses an older schema, and an older `bd` refuses a newer one.
  Back up first, then run `bd migrate schema` once, from one host only.
  The LaunchDaemon runs `~/.local/bin/dolt`, a symlink to `/opt/homebrew/bin/dolt`. Keep that path.
  The application firewall allows each Dolt build by its resolved Cellar path. Allow the new path after each Dolt upgrade.
  Without that rule, stealth mode drops connections and clients time out with no server log entry.
  `launchctl bootout` can fail inside `screen` or tmux. Run it from a plain login shell.
- **Shared leases:** database `kuluu_coord` on the same server. `scripts/lease.py` keeps build directory and port leases on each host.
  It keeps every other lease, such as accounts, `server:lock`, weather, re-trial families, and sessions, in the shared store.
- **Trial server:** Docker Compose project `xi-trial`, from `scripts/trial-server/compose.yaml`, under OrbStack.
  Ports: auth 58431, lobby data 58430, lobby view 58001, search 58002, map UDP 58430, database 34309.
  `zone_settings.zoneip` is `100.83.177.9`, so clients reach the map server directly over Tailscale.
  Use it for low-risk trials: UI, menus, inventory, and GM commands that touch only leased characters.
- **Lock server:** Docker Compose project `xi-survey`, from `scripts/synthetic-provider/compose.yaml`. It is the exclusive server for
  trials that change server time (`!addtime`), need zone interaction, or need no other players. See [the synthetic provider](synthetic-provider.md).
  Ports on the tailnet address: auth 59431, lobby data 59430, lobby view 59001, search 59002, map UDP 59430. Database 34409 is on the mini loopback only.
  It is stopped by default. `synthetic_provider.py lock acquire` takes the `server:lock` lease, starts it, and checks memory.
  `lock release` resets its database from the baseline, stops it, and frees the lease. Waiters queue first in, first out.
  The VM has about 11.7 GiB and each map server needs about 2.8 GiB. A guard watches `xi-trial-map-1` RestartCount.
  Measured start time (2026-12-01, map loads 300 zones): 144 s from `compose up` to login probe; 163 s for the whole `lock acquire` with a baseline restore.
- **Git:** GitHub `origin`, branch `kuluu-main`. Local `main` tracks it. Publish commits with `python3 scripts/hub_push.py`.
  Take the other host's commits with `hub_push.py --sync`. `hub_push.py --status` reports the difference.

## Per-host setup

- **Trial relay:** `scripts/trial_relay.py` forwards loopback TCP ports 58431, 58430, 58001, and 58002 to the trial server.
  It also forwards 59431, 59430, 59001, and 59002 to the lock server, which refuses connections while stopped.
  LaunchAgent `com.kuluu.trial-relay` runs it. Launchers keep `--server 127.0.0.1`, which Kuluu's certificate pin requires.
  A relay started before the lock ports existed serves only 58xxx. Restart it when no client uses the lobby:
  `launchctl kickstart -k gui/$(id -u)/com.kuluu.trial-relay`. Until then, `trial_relay.py --only lock` can run beside it.
  `synthetic_provider.py` lock commands run their Docker steps on the mini; on other hosts they forward over ssh.
- **Local server:** a host other than the mini can start a short-lived copy of the lock server on loopback ports 57xxx.
  `python3 scripts/synthetic_provider.py local lock acquire` starts it and `local lock release` removes it.
  The mini stays the primary. See [the synthetic provider](synthetic-provider.md#local-server) for when to use it and what it costs.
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
  The verify skill, section Host capacity, gives the load and memory limits and their per-host overrides.
