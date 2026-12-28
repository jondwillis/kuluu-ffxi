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

The MacBook mounts the mini's volume at `/Volumes/Kuluu`, so it can read the mini's clone, branches, and `artifacts/`.
Before you file a row or gap for another session's Bead, read that session's unpushed work there.
Example: `git -C /Volumes/Kuluu/src/kuluu grep '"<bead-id>"' main -- docs/parity-scorecard docs/feature-census-gaps`.
When the volume is not mounted, run the same command over ssh to the mini's address below. Only read there: the clone belongs to the session that runs on it.

Build the reference app on the host that runs it.
MacBook patched reference builds at the pin 4cb22de1 (built 2026-12-27): `/Users/jon/src/kuluu/build/reference-vpad-4cb22de1` (virtual gamepad) and `/Users/jon/src/kuluu/build/reference-sound-log` (sound log).
The earlier builds `/Users/jon/src/xi-ref-idlemask`, `/Users/jon/src/xi-ref-userdir`, and `/Users/jon/src/xi-ref-vpad` (virtual gamepad, exe sha256 `75b23616...2d177bb`) are no longer on its disk.
Rebuild another at the pin from `scripts/reference-patches/`. The mini holds `/Volumes/Kuluu/src/xi-ref-vpad`.
Launch a virtual gamepad build with `python3 scripts/run-reference.py --reference-root <root> --virtual-gamepad --controller-trial-seed`.
`/Users/jon/src/xi-ref-candidate` is a pin-update candidate, not the pinned reference. Do not score rows with it.
A build on the MacBook requires macOS 27, because the final link sets no deployment target.
A build on the mini targets macOS 15 and runs there.
Mac mini reference build with the term filter folder: `/Volumes/Kuluu/src/xi-ref-userdir`, exe sha256 `0ef1d23f...a49efa`.
Launch with `python3 scripts/run-reference.py --reference-root /Volumes/Kuluu/src/xi-ref-userdir --ffxiuser-dir <folder>`. Launch verified 2026-12-07 (`kuluu-next-vufv`): the log shows `[recomp] ffxiuser -> <folder>`.
The fork's mirror remote on the mini is `Jonathans-Mac-mini-8044.local:/Volumes/Kuluu/git/xi-on-anything.git`. See the [pin update procedure](reference-pin-update.md).

## Devices under test

A device under test runs Kuluu builds made on a host. It has no clone, no build slots, and no trial server.

| | Steam Deck LCD |
| --- | --- |
| Role | device-under-test |
| OS | SteamOS 3.9, Desktop Mode and Game Mode |
| Access | ssh over the tailnet |
| Driver | `scripts/deck.py` |

`scripts/deck.py` reads the ssh destination from `~/.config/kuluu/deck.json` on each host, as `{"host": "..."}`.
The file is untracked. `KULUU_DECK_HOST` overrides it. Accept the Deck's host key once on each host before the first run.

The commands are `status`, `deploy`, `session game|desktop`, `launch`, `pad`, `screenshot`, `logs`, and `stop`.
The script docstring gives the options. `pad` drives a virtual gamepad on the Deck (`scripts/deck/virtual_pad.py`).
The Deck belongs to a person. Ask first when `status` shows a running client or a Game Mode session that you did not start.

- Send all pad tokens of one launch in one `pad` call. After the pad closes, Steam moves the controller to another slot.
  Kuluu then reads the old slot's successor, and a second `pad` call moves nothing. `stop` and `launch` again.
- A saved account can be on the Deck's launcher. Do not press `a` there unless the trial has its own credentials.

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
  The plist sets `Nice` -5, so Dolt runs ahead of builds and clients. A plist edit takes effect at the next `bootstrap` or boot.
  A reload stops Beads for every host. Run `bootout` and `bootstrap` back to back; error 5 from `bootstrap` can mean the old job is still unloading, so retry.
  LaunchDaemon `com.kuluu.renice-orbstack` sets OrbStack Helper to nice -5 at load and every 5 minutes. OrbStack starts as a login item and has no plist.
  Use the absolute form `renice -5 -p PID`. On macOS `renice -n -5` lowers the current value by 5 each run.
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
- **Git setup:** run this once in each clone. The pre-push hook scans every push, including a plain `git push`.

  ```sh
  git checkout main && git branch -u origin/kuluu-main main
  ```

  `hub_push.py` sets `core.hooksPath` to the main worktree's `.githooks` on each run, including the session-start `--status`.
  A push to `kuluu-main` or `main` then also runs `scripts/ci_gate.py`, the CI checks, in a gate worktree under the Git directory.
  The first run in a clone builds that worktree from nothing and takes about 20 minutes on 4 cores.
  Start `python3 scripts/ci_gate.py` in the background once, so that the first push does not wait for it.

  The pre-commit hook formats staged Rust files with rustfmt, and publishing refuses a changed Rust file that is not formatted.
  `python3 scripts/rust_format.py --fix` formats working files. Do not run `cargo fmt`; it also rewrites `vendor/`.
  `hub_push.py` defines the `rustfmt` merge driver in each clone, so older branches merge across a format change.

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

## Troubleshooting

### Map UDP forward stops delivering

The OrbStack UDP forward for the map server can go stale after the map container restarts.
It happened on `xi-trial` after the 2026-12-01 restart and again on 2026-12-03.

- Symptoms: reference `FFXI-3001`; Kuluu `zone_id` 0 or `no server packets for 60s`; map log `pending session expired, client did not connect`.
  The lobby TCP ports still work.
- Check: send a datagram to `100.83.177.9:58430` with `nc -u`. Watch `Udp InDatagrams` in `/proc/net/snmp` of `xi-trial-map-1`. A stuck counter confirms it.
- Fix, on the mini: `cd /Users/jon/kuluu-trial && docker compose -p xi-trial up -d --no-deps --force-recreate map`.
  Wait for `map-server is ready`, then recheck the counter.
- Standing approval (user, 2026-12-03): run this fix without asking when the check confirms a stale forward.
- The lock server `xi-survey` showed the same failure on `100.83.177.9:59430` (counter stuck at 6; `rm -sf` and `up` did not fix it once).
  Recreate its map container and run the same counter check before lock work.
  If the forward stays broken, the OrbStack or host UDP forward on the mini needs repair.
  A workaround that worked on 2026-12-02: release `server:lock`, then use the local lock server on the MacBook (see [the synthetic provider](synthetic-provider.md#local-server)).

### Connect forward loops to itself

After an OrbStack restart (2026-12-01), the `xi-trial` connect forward `100.83.177.9:58001` looped back to itself.
About 950 OrbStack-owned `ESTABLISHED` connections ran `100.83.177.9:* -> 100.83.177.9:58001`. The container saw 0 sessions on 54001.
Every login hung at `setting up connection`, while 58430 and 58431 still worked.

- Diagnose: `lsof -nP -iTCP:58001 -sTCP:ESTABLISHED`, plus the container `/proc/net/tcp` count for `:D2F1`.
- Fix (user-approved once; ask before repeating): `cd ~/kuluu-trial && docker compose -p xi-trial up -d --no-deps --force-recreate connect`.
- The `kuluu-trial` directory is on the mini. Its path was not checked from the MacBook.

## Paired trials on the mini

Paired trials work on the mini (checked 2026-11-30). Differences from the MacBook:

- Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-root reference/xi-on-anything --reference-profile baseline --accept-agreement --credentials <ref json> --character <Name>`.
  `--reference-root` is required. The `build/reference-november` root in `reference/baseline.json` is absent on the mini, and the mini app hash differs from the MacBook's.
- Kuluu: `FFXI_KEY_DRIVE=127.0.0.1:<port> FFXI_AGENT_LISTEN=<sock> KULUU_WINDOW_HIDDEN=1 FFXI_WINDOW_SIZE=1280x720 python3 scripts/run-client.py --executable <worktree>/target/debug/kuluu --credentials <json> --character <Name> --menu-profile baseline`.
- A cold Kuluu build takes about 15 min on the single slot.
- Agent shells have no Accessibility permission, so they send no OS pointer input. Pointer-only scenarios need a user session.
- Key-drive names are lowercase. Unknown names are dropped silently. See [trial driving notes](../.agents/skills/verify/references/trial-driving.md).
- The driver helpers `artifacts/survey-503c-t1/drv` are not in this clone. Rewrite them or recover them from the mini.
