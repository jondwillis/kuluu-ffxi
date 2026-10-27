---
name: reference-client
description: Build, launch, inspect, and drive the pinned xi-on-anything reference through its local control port or MCP server.
---

# Reference client

Use `reference/xi-on-anything` as the executable reference. Preserve its pin.
Use Beads for work and evidence. Keep `/Users/jon/src/ffxi` files unchanged.

## Launch

The project MCP server is `xi_reference`, configured in `.codex/config.toml`.
Its stdio executable is `reference/xi-on-anything/tools/xi_mcp.py`; Python's standard library is sufficient.
Restart the MCP connection after configuration changes. Verify the tools are available before claiming connection success.

`game_launch` uses `scripts/run-reference.py` with the local trial defaults.
Alternatively, run `python3 scripts/run-reference.py --accept-agreement` from the repository root.
Check for an existing client first. Keep one driver per process.

The launcher uses the retail install, loopback trial server, and private credentials under the ignored reference build directory.
The credential file is `build/milestone-evidence/local-login.json`, relative to the reference.
Its fields are `user` and `password`; permissions must be `0600`.
Never print credentials, put passwords in command arguments, or copy them into tracked configuration.
Authentication uses `--user` and `FFXI_PASSWORD`. Authentication alone does not prove lobby or zone entry.

Trial ports: auth TCP 58431, data TCP 58430, view TCP 58001, map UDP 58430.
Inspect running containers before assuming these mappings still apply.
The launcher forces 1280x720 windowed output and isolated runtime settings.
It mutes audio by default. Pass `--sound` for normal audio.

`FFXI_AUDIO=0` mutes SDL streams while preserving audio timing on native desktop hosts.
`FFXI_CONTROL=1` enables port 54300; larger values select another loopback port.
`XI_CONTROL_PORT` must match the client's control port.
Control starts on the first game frame, after authentication; it cannot operate the host sign-in form.

`--accept-agreement` enables the requested `FFXI_ACCEPT_AGREEMENT=1` option.
Use it only with authorization to accept the agreement.
It requires control and sends one Enter after the observed agreement menu remains stable for 30 frames.
Unknown menus remain interactive. It does not select a character automatically.

## Observe and drive

Prefer `game_state`, `game_screenshot`, and bounded `game_keys` calls over desktop focus and input.
Inspect the screenshot before choosing a character or responding to a dialog.
Observe again after each action; do not replay an unchecked sequence.
Use `game_release_keys` after interrupted holds. Use `game_quit` for normal shutdown in a zone.

Observed on build 2026-09-03 with local account `cleanup1022`:

| Menu | Observed screen | Action after inspecting pixels |
| --- | --- | --- |
| `ptc8lice` | User Agreement | Authorized Enter accepts; optional auto-accept handles this once. |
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

## Failures and evidence

A macOS menu can block the SDL game loop. A stack sample identified `NSMenuTrackingSession` during a reported freeze.
Windowed restart and internal control recovered that session; the underlying menu behavior was not fixed.
If control stops answering, inspect logs and process health before issuing more input.
App bundles redirect logs to `~/Library/Application Support/FFXIRecompile/FFXI/host64.log` without a terminal.
Sanitize credentials, session values, and tokens before saving shareable logs.
Record reference revision, local patch hashes, game hashes, settings, server image, and scenario in Beads.
Keep unverified compatibility and acceptance criteria open.
