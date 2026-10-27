---
name: reference-client
description: Build, launch, inspect, and drive the pinned xi-on-anything reference through its local control port or MCP server.
---

# Reference client

Use `reference/xi-on-anything` as the executable reference. Preserve its pin.
Use Beads for work and evidence. Keep `/Users/jon/src/ffxi` files unchanged.

## Coordinate sessions

Treat each account on each server as exclusive to one active client.
Concurrent native and reference clients on the same server require different accounts, not merely different characters or control ports.
Before login, inspect active Beads work and running clients for an existing session on that server.
Do not infer account availability from an unused reference control port or a closed reference window.
Record session ownership and the server in Beads. Keep credential values in private files.
When ownership is unclear, stop before character login and resolve the conflict with the user.
Reuse an existing reference process only when its driver is available and its owner permits the observation.
Do not terminate another client's process, clear server sessions, or restart shared containers to obtain an account.
Release account ownership after normal logout or shutdown. A forced exit can leave a server reservation until timeout.

## Launch

The project MCP server is `xi_reference`, configured in `.codex/config.toml`.
Its stdio executable is `reference/xi-on-anything/tools/xi_mcp.py`; Python's standard library is sufficient.
Restart the MCP connection after configuration changes. Verify the tools are available before claiming connection success.

Launch with `python3 scripts/run-reference.py --accept-agreement` from the repository root.
The user authorizes agreement auto-accept for this workspace's local trial reference sessions. Do not request confirmation again.
For MCP, call `game_launch` with `args: ["--accept-agreement"]`; its configured executable is `scripts/run-reference.py`.
Check for an existing client first. Keep one driver per process.

The launcher uses the retail install, loopback trial server, and private credentials under the ignored reference build directory.
The credential file is `build/milestone-evidence/local-login.json`, relative to the reference.
Its fields are `user` and `password`; permissions must be `0600`.
Never print credentials, put passwords in command arguments, or copy them into tracked configuration.
Authentication uses `--user` and `FFXI_PASSWORD`. Authentication alone does not prove lobby or zone entry.

For a separate account, pass `--credentials /absolute/path/to/private-login.json` together with `--accept-agreement`.
For MCP, supply `args: ["--accept-agreement", "--credentials", "/absolute/path/to/private-login.json"]`.
Use an already provisioned account. Do not copy or overwrite another session's credential file.

Trial ports: auth TCP 58431, data TCP 58430, view TCP 58001, map UDP 58430.
Inspect running containers before assuming these mappings still apply.
The launcher forces 1280x720 windowed output and isolated runtime settings.
It mutes audio by default. Pass `--sound` for normal audio.

`FFXI_AUDIO=0` mutes SDL streams while preserving audio timing on native desktop hosts.
`FFXI_CONTROL=1` enables port 54300; larger values select another loopback port.
`XI_CONTROL_PORT` must match the client's control port.
Control starts on the first game frame, after authentication; it cannot operate the host sign-in form.

Include `--accept-agreement` by default for local trial sessions. It sets `FFXI_ACCEPT_AGREEMENT=1`.
For direct executable launches, set `FFXI_ACCEPT_AGREEMENT=1` and enable control.
It requires control and sends one Enter after the observed agreement menu remains stable for 30 frames.
Unknown menus remain interactive. Without `--character`, it does not select a character automatically.

### Named character launch

Pass `--character Example` to select an exact character without manual menu input:

```sh
python3 scripts/run-reference.py --credentials /absolute/path/private-login.json --character Example --skip-agreement
```

`--skip-agreement` aliases `--accept-agreement`; it accepts the observed agreement once.
Character selection alone never accepts the agreement.
The environment route is `FFXI_CREDENTIALS_FILE=/absolute/path/private-login.json FFXI_CHARACTER=Example`.
Explicit flags override these environment defaults.
Use `FFXI_ACCEPT_AGREEMENT=1` for explicit agreement consent through the environment.
Use `--no-accept-agreement` or `--no-skip-agreement` to override environment consent and keep the screen interactive.
Direct executable launches can use `FFXI_ACCEPT_AGREEMENT=1` with `FFXI_CHARACTER` and control enabled.
The wrapper loads local adapter sources through `FFXI_ADDONS_LUA`; direct launches need those sources or a rebuilt app.
For MCP, include `--character`, the name, and agreement flags in `game_launch.args`.
Keep credentials in the private file. Character names do not replace account usernames.
Automation uses observed menus, bounded input, and an exact name check before confirmation.
Inspect `game_state.character_launch` for its phase or stopping reason.
Missing names and unexpected dialogs stop automation without selecting a fallback.
Inspect a fresh screenshot after zone readiness before claiming rendered success.
Manual screenshot checks below apply when named launch automation is disabled.

## Observe and drive

Prefer `game_state`, `game_screenshot`, and bounded `game_keys` calls over desktop focus and input.
Inspect the screenshot before choosing a character or responding to a dialog.
Observe again after each action; do not replay an unchecked sequence.
Use `game_release_keys` after interrupted holds. Use `game_quit` for normal shutdown in a zone.

Observed on build 2026-09-03 with local account `cleanup1022`:

| Menu | Observed screen | Action after inspecting pixels |
| --- | --- | --- |
| `ptc8lice` | User Agreement | Default auto-accept handles this once; inspect the screen if it remains. |
| `loby2win` | Main lobby | Enter opens Select Character when highlighted. |
| `dbnamese` | Character list | Verify the selected name, then Enter. |
| `ptc6yesn` | Login confirmation | Verify the named character and highlighted Yes, then Enter. |
| `netbar` | Network transition | Wait and observe; do not send extra Enter presses. |

`login_status=2`, the expected player, and the expected zone establish control-side zone readiness.
Inspect a fresh game screenshot to establish rendered output separately.
Keep captures under `reference/xi-on-anything/build/milestone-evidence/`.

If MCP tools are not loaded, use the same pinned adapter directly:

```python
import runpy
m = runpy.run_path("reference/xi-on-anything/tools/xi_mcp.py")
print(m["GAME"].call("state", timeout=5))
# Screenshot returns inline base64; save it without printing that payload.
m["t_screenshot"]({"save_to": "/absolute/path/frame.png"})
m["GAME"].close()
```

For actions, call `GAME.call("keys", {"keys": ["enter"]})` after observing the relevant screen.
Do not use arbitrary native FFI as a diagnostic shortcut; a native fault can stop the control addon.
The loopback port permits Lua execution. Keep it local and disabled when unnecessary.

## Shut down owned clients

Shut down each client you launched when its required checks finish, including failed or interrupted checks.
Plan cleanup before launch and run it before reporting completion or switching to unrelated work.
Release held input before shutdown.
Use `game_quit` for normal in-zone shutdown through `/shutdown`.
For lobby sessions, use the normal application exit.
A logout to the lobby or a closed control connection does not establish process exit.
Verify that the exact owned process exits; wait for normal shutdown to finish.
If normal shutdown fails, inspect diagnostics before terminating only the owned process.
Record any forced exit and possible stale server reservation in Beads.
Never terminate another session's client or restart shared containers for cleanup.
Leave a client running only for a concrete remaining check or an explicit user request.
Record its owner, process identity, purpose, and shutdown responsibility in Beads before handing it off.
Report unresolved cleanup once, with its cause. Release the account reservation only after confirmed logout or shutdown.

## Failures and evidence

`FFXI-3201` reports that the character is already logged in. An active session or stale reservation can cause it.
Stop login attempts on this error. Preserve the other session and record the inspected dialog in Beads.
Continue with a separate account, or wait for a coordinated normal logout and reservation expiry before retrying.

A macOS menu can block the SDL game loop. A stack sample identified `NSMenuTrackingSession` during a reported freeze.
Windowed restart and internal control recovered that session; the underlying menu behavior was not fixed.
If control stops answering, inspect logs and process health before issuing more input.
App bundles redirect logs to `~/Library/Application Support/FFXIRecompile/FFXI/host64.log` without a terminal.
Sanitize credentials, session values, and tokens before saving shareable logs.
Record reference revision, local patch hashes, game hashes, settings, server image, and scenario in Beads.
Keep unverified compatibility and acceptance criteria open.
