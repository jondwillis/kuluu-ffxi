---
name: reference-client
description: Build, launch, inspect, and drive the pinned xi-on-anything reference through its local control port or MCP server.
---

# Reference client

Use `reference/xi-on-anything` as the executable reference. Preserve its pin.
Use Beads for work and evidence. Keep `/Users/jon/src/ffxi` files unchanged.
Keep reference changes small and suitable for upstream review.
Read [recomp notes](references/recomp-notes.md) before you choose a generated tree, build a reference variant, sample motion, or test character creation.

## Reference recomp modifications and baseline settings

The executable reference is a static recompilation, not an untouched retail client.
It translates the original `FFXiMain.dll` to C and runs it on its own platform layer and game host.
The host adds options and assets that the original client never had.
Config > Advanced controls non-original rendering, lighting, shadows, atmosphere, water, display, interface, and addon options.
Bundled texture packs replace game textures, including fonts; DAT overlays and addons can introduce further differences.
Fresh defaults and saved settings can enable these modifications.
The user reports disabling them intentionally in the original experiment worktree; do not assume another checkout inherits that setup.

Use `scripts/run-reference.py --reference-profile baseline --accept-agreement` for baseline observations.
Baseline is the launcher's default. Enhanced reference trials require explicit `--reference-profile enhanced` and separate evidence labeling.
Each launch owns `build/milestone-evidence/launches/<profile>-<unique>/runtime` settings and a sibling `windowed.reg`.
Each launch also starts with a new, empty `USER` folder (`runtime/user-settings`), so Title Config, Config and macros show the game defaults.
To keep settings across a restart, pass `--user-dir build/<actor>/<name>` to both launches. To start from a saved Title Config, pass `--tig-dat <file>`.
Baseline uses generated settings and an empty texture/DAT override directory.
It disables known scene/post effects, replacement packs, automatic addon loading, nameplate reshaping, extended draw distance, and forced near LOD.
It requests unit nameplate scale and unmodified interface shape.
The launcher paces it at 15 FPS (`--fps-divisor 4`) to save CPU. Pass `--timing` for the game's 30 FPS pacing.
Timing, motion, animation, particle, audio, and packet-order evidence needs `--timing`; `reference-profile.json` records the pacing.
The existing window/UI resolution options still control capture dimensions.
Necessary host/control adapters remain; this profile does not prove all port differences are eliminated.

Before collecting evidence:

- Inspect the exact `reference-profile.json` path printed by the launcher, effective runtime settings, and a fresh rendered frame.
- Record the profile, Config > Advanced state, font/texture provenance, addons, overlays, frame pacing, and capture dimensions.
- Treat `live_verified: false` as a generated launch configuration, not proof that the client applied it.
- Recheck after changing Advanced options; isolate enhanced experiments from baseline captures.
- Revalidate earlier captures with missing settings provenance before using them for retail appearance or timing claims.

Enhanced launches seed `modern.cfg` and `addons.cfg` from `local-runtime` without changing those sources.
They seed `fx.txt` from explicit `FFXI_FX_FILE`, or the selected reference's `build/milestone-evidence/cache/fx.txt`.
Relative FX paths resolve against the selected reference root.
Known scalar environment requests appear under `inherited_profile_requests`; they do not prove live application.
Host setting edits remain launch-local; the launcher does not promote them back to legacy seeds.
Existing enhanced `xi`, `ashita`, and `windower` provider directories remain shared through explicit links.
Their installations and addon-owned writes are not isolated; inspect `shared_provider_roots` in the manifest.
Enhanced textures retain their existing source through explicit `--textures`; the host reads that source without copying it.
Derived asset caches remain shared and are recorded separately from private host settings.
Historical `baseline-runtime` evidence remains unchanged and is not a launch input.
The launcher passes the folder with the host's `--user-dir` option and refuses a build without it.
It does not read or write `<install>/USER`, unless `--tig-dat` names a file there; it then only reads that file.
A direct launch without `--user-dir` uses `<install>/USER`, which every reference on the host shares.
A frame from such a launch shows saved settings, not defaults.

The port reads `modern.cfg` from its data directory and `fx.txt` from `FFXI_FX_FILE` or its cache.
Some controls, including `fx` and `filter`, ignore file values; the baseline launcher supplies their environment overrides.
Post effects and water displacement have separate controls, so disabling only the main effects switch is insufficient.
Disabling bundled packs also requires excluding data-directory packs and DAT overrides.
Do not delete assets or change the pinned source to reset these options.
For direct or alternate launches, establish equivalent effective settings before calling the result baseline evidence.
The manifest's `modern.cfg` entry lists each baseline key and each omitted key with its reason.
The host writes `game_shadows` only while it holds Config > Shadows at Off for sun shadows; the baseline omits it.
Checked on pin `4cb22de`, runtime 0.2.40, game `30261102_0`, macOS Metal. The Vulkan renderer paths are unobserved here.

## Before changing client behavior

Classify Kuluu defects separately from reference-derived behavior changes before applying this gate.
For Kuluu-only bugs, record the reproduction, expected behavior, implementation owner, and acceptance checks in Beads.
Use targeted Kuluu checks and rendered before/after evidence when relevant.
Reference execution and disassembly are useful diagnostics, not prerequisites for these corrections.
Missing reference observations must not block their implementation or verified Kuluu-bug closure.
Keep unresolved fidelity comparisons separate; Kuluu checks do not prove reference parity.
These corrections can proceed in the current session when their specification does not depend on binary research.

Apply the remaining gate to reference-derived behavior, fidelity acceptance, and extractions that require a reference baseline.
Apply it regardless of the Bead's wording.
Read [verify](../verify/SKILL.md) and [client-plugins](../client-plugins/SKILL.md) before implementation.
Observation-only work does not need them.
Read-only inspection and isolated diagnostic probes may identify gaps; they do not establish reference behavior.
One exception: a [census chart](../bead-cycle/references/survey.md#charting-a-gap) of the pinned game is enough to implement the rule it states, not its unknowns.
Fidelity acceptance still needs the paired trial.

1. Identify the affected observable behavior, scenarios, and required baseline dependencies.
2. Inspect existing executable evidence before launching another session.
3. Check evidence against the pinned reference, game hashes, local patches, settings, server, initial state, and inputs.
4. Reuse it only when those identities and scenario coverage remain applicable; otherwise obtain missing executable observations first.
5. Record an observable specification in Beads before editing affected production implementation.
6. Implement from the recorded observable specification. Do not transcribe recomp output or disassembly into Kuluu, as `AGENTS.md` requires.

Packets and DATs are interoperability contracts, so Kuluu may encode their wire and file formats directly.
Prefer deriving those layouts from data at build or run time when practical. Record their provenance either way.
Review source reuse separately from behavioral observation.

The specification must include:

- Evidence paths, source/build/game identities, local changes, settings, and scenario prerequisites.
- Ordered inputs and initial state, including targets, inventory, party, camera, and UI state where relevant.
- Observed outputs, state transitions, timing, visible presentation, and packets where relevant.
- Known uncertainty, suspected reference translation defects, and unobserved branches.
- Baseline behavior, intentional enhancement differences, and the comparison checks required after implementation.
- Per-scenario tolerances or exact-match requirements chosen before implementation.

Source comments, server behavior, historical Beads, and the current Kuluu client are leads, not executable-reference observations.
A baseline profile label or passing regression test does not satisfy this gate.

For plugin extraction, establish the affected reference baseline and capture the Kuluu before-state before moving ownership.
Preserving current behavior does not prove that behavior matches the reference.
For enhancements, establish the baseline being extended and specify intended differences before implementing them.
For host-only capabilities without a reference counterpart, record that boundary and define unaffected-baseline checks.
Harness, documentation, and build-only work needs direct checks when it changes no observable game behavior.

If required reference evidence is unavailable, add linked observation work before reference-dependent implementation.
Do not add blocking reference dependencies to independently specified Kuluu bug corrections.
Preserve account reservations and permissions; continue independent investigation or unrelated work while blocked.
Do not invent observations, classify unknown behavior as vanilla, or defer required observation until after implementation.
Keep suspected reference defects explicit; faithful behavior does not require silently reproducing an unexplained translation failure.

## Timing and title-screen tools

- `scripts/reference_packet_tap.py --port <port> install --ids 0x028`, then `read --out tap.json`, records incoming packets with a frame counter and `t_mono`. `t_mono` is the clock of `scripts/capture_windows.py`. The control JSON keeps six digits, so the tool sends times as strings and converts the clock offset itself.
- `scripts/title_idle_capture.py` records both clients at the title. Launch both without `--character`. The reference then stops at its lobby menu, Kuluu at the sign-in screen.
- `scripts/reference_title_clips.py --port P --seconds 1500 --out clips.jsonl` logs the title clip (`mov*`, `ex*`), its zone, start time and cycle. It is read-only and takes the clip list from the `loop` routine in `ROM/0/23.DAT`.
- `scripts/turn_clip_models.py` lists NPC models whose `@tl0` and `@tr0` routines use half-clip Motion stages.

## Coordinate sessions

Treat each account on each server as exclusive to one active client.
Concurrent Kuluu and reference clients on the same server require different accounts, not merely different characters or control ports.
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
A candidate root in the upstream layout keeps it at `tools/debug/xi_mcp.py` ([pin update](../../../docs/reference-pin-update.md)).
Restart the MCP connection after configuration changes. Verify the tools are available before claiming connection success.

Launch with `python3 scripts/run-reference.py --accept-agreement` from the repository root.
The user authorizes agreement auto-accept for this workspace's local trial reference sessions. Do not request confirmation again.

For direct launches, select the app through `reference/baseline.json`.
Verify its `runtime.json` build and executable identity against the selected game.
The source submodule's app can target a different game build.
The source pin alone does not establish executable compatibility.
To update the pin or build identity, follow [the pin update procedure](../../../docs/reference-pin-update.md).
For MCP, call `game_launch` with `args: ["--accept-agreement"]`; its configured executable is `scripts/run-reference.py`.
Check for an existing client first. Keep one driver per process.

The launcher uses the retail install, the trial server through its loopback relay, and private credentials under the ignored reference build directory.
Build the reference app on the host that runs it; [Kuluu hosts](../../../docs/hosts.md) explains why.
The credential file is `build/milestone-evidence/local-login.json`, relative to the reference.
Its fields are `user` and `password`; permissions must be `0600`.
Never print credentials, put passwords in command arguments, or copy them into tracked configuration.
Authentication uses `--user` and `FFXI_PASSWORD`. Authentication alone does not prove lobby or zone entry.

For a separate account, pass `--credentials /absolute/path/to/private-login.json` together with `--accept-agreement`.
For MCP, supply `args: ["--accept-agreement", "--credentials", "/absolute/path/to/private-login.json"]`.
Use an already provisioned account. Do not copy or overwrite another session's credential file.

Trial ports: auth TCP 58431, data TCP 58430, view TCP 58001, map UDP 58430.
Inspect `docker --context xi-trial ps` before assuming these mappings still apply.
The launcher forces 1280x720 windowed output and isolated runtime settings.
By default, the launcher requests `SDL_AUDIODRIVER=dummy`. This pinned build omits SDL's dummy and disk audio backends. DirectSound cannot open a device, so the game follows its no-device path and opens no music or sound files.
Pass `--sound` to use the system audio backend. The launcher clears inherited `SDL_AUDIODRIVER` and sets `FFXI_NULL_AUDIO=0`.
Pass `--silent-audio` only with the patched reference null sink. The launcher checks its executable marker and enables `FFXI_NULL_AUDIO=1`.
It also sets `SDL_AUDIODRIVER=dummy` to keep other SDL calls from opening system output. This build rejects those calls because its dummy backend is absent.
The sink advances the software mixer and discards samples. It opens music and sound files without output. The launcher records the requested mode and environment in `reference-profile.json`.

The launcher keeps the user's keyboard focus. It sets SDL's no-activate hints, so the host does not make its window key.
macOS still activates the app when the launching terminal is frontmost; `scripts/launch_focus.py` then reactivates the previous app.
Pass `--focus` (or `FFXI_LAUNCH_FOCUS=1`) only when a person will operate the window.
`--focus` holds the `focus:<host>` lease and shows the hands-off cue until the reference window is in front; see the [verify skill](../verify/SKILL.md#focus-lease-and-hands-off-cue).
The window opens visible on the desktop. The guest receives its activation messages either way.
Do not activate a client window from a script or desktop tool unless the check requires real pointer or keyboard focus.

The pinned app does not read `FFXI_AUDIO`; that variable alone leaves sound on.
For direct launches, use `SDL_AUDIODRIVER=dummy` for this build's no-device path, or use the patched app with `FFXI_NULL_AUDIO=1` for silent streaming.
`FFXI_CONTROL=1` enables port 54300; larger values select another loopback port.
`scripts/run-reference.py` sets `FFXI_CONTROL` from `XI_CONTROL_PORT` and ignores an inherited `FFXI_CONTROL`.
When `XI_CONTROL_PORT` is unset, it picks your leased port or the first free unheld port from 54300, and prints it.
It leases that `reference-port:<port>` itself, so two launches never share a port.
It refuses a port that something listens on, or that another owner or launch holds, and names the holder.
Set `XI_CONTROL_PORT` to the printed port. Drivers use the same variable.
Set `XI_CONTROL_CHARACTER` to your character name. `pair_drive.py` and `slash_line.py` then refuse another client.
The macOS app keeps stdout on its pipe when started from one, so `--pol-status stdio` reaches the launcher.
Keep reading that pipe, or redirect stdout to a file, so the game never blocks on a full pipe.
Control starts on the first game frame, after authentication; it cannot operate the host sign-in form.

`run-reference.py` accepts the agreement by default and sets `FFXI_ACCEPT_AGREEMENT=1`. An early Enter at that screen gives FFXI-3101.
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
Use `FFXI_ACCEPT_AGREEMENT=0`, `--no-accept-agreement`, or `--no-skip-agreement` to keep the agreement screen interactive.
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

After compaction or a subsystem switch, reread only the section you are about to use.
Do not rely solely on an earlier summary.

Use MCP `game_state` for player, zone, menu, and target state; use `game_entities` for nearby loaded actors.
Use documented `xi.*` getters through `game_lua` for additional fields after checking existing response coverage.
Use `game_screenshot` for rendered output. State readbacks do not establish visibility or pixel correctness.
Treat OS-window capture and internal backbuffer capture as separate capabilities; desktop lock alone does not rule out internal capture.
Require advancing `xi.ui.capture_result()` serials, successful readbacks, and inspected fresh pixels before relying on that path.
Zone readiness can precede actor loading. Inspect required subjects before scenario inputs; early zone-entry images do not establish model readiness.
Confirm each getter's scope; an absent actor target does not exclude a scene-object selection.
Read Config option values and the model-pass counter with `python3 scripts/reference_readback.py --port PORT --option 0x3c --models`.
It is read-only and refuses an unrecorded reference commit, game build, or code signature.

Match MCP or the direct control adapter to the owned process and control port.
A default-port connection may reach another session; do not send a probe merely because that endpoint responds.
When MCP targets another port, use the pinned adapter with the owned `XI_CONTROL_PORT` instead of changing another session's configuration.

`game_lua` runs in the client addon host. Chat `!exec` runs server Lua and can produce server-side effects or audit entries.
Client Lua is not inherently read-only; use documented getters for inspection and classify setters or actions as mutations.
MCP and the direct adapter reach the same reference control service; neither exposes Kuluu state.
Use server commands only for a necessary server-owned operation, such as fixture creation or motion.
For loaded-actor eligibility or client interpretation, query client state rather than inferring it from server data.
Use CUA for required pointer input when existing controls cannot deliver it; keep client probes as the state evidence.
See [Kuluu probe selection](../verify/SKILL.md#choose-the-state-probe) for Kuluu socket and full-snapshot coverage.

### Target a named NPC

`python3 scripts/reference_target.py --port P --name Eddy` targets a loaded NPC and prints the Target window Name and ServerId (kuluu-next-0unk).
Use `--index N` for the real target index that `entities` lists. The entity needs a rendered actor, so stand near it.
The control `target` command works with the real index. Index 1 or a name through chat `/target` left the target unchanged.
`state().target` and `xi.game.target('Targets[0].Index')` read the wrong structure and stay at 3887118678. Do not use them as a target readback.
The tool reads `xi.game.target_window` instead. Confirmed live 2026-12-05 on Port San d'Oria: Eddy, Anton, and the drawn Target window agree.

### Avoid and recover from the Tab hang

The reference can spin forever on a Tab while two other actors stand on one spot (kuluu-next-zfiw).
The usual cause is `!mobhere` or a copied `!pos` that puts a mob on the paired client. About half of camera views trigger it.

- Avoid: keep every actor except your own at least 1 yalm from the others before Tab, Shift+Tab, or numpad 0. Move the mob or the paired client.
- `pair_drive.py` and `reference_text.py` refuse Tab while such a pair is loaded. Direct control-port and MCP keys have no guard.
- Set `KULUU_TAB_STACK_OK=1` only when one of the two actors cannot be targeted, such as a hidden NPC.
- Recognise: the key call never returns, later control calls fail, and the process uses about 100% CPU.
  `sample <pid> 2` shows `f_1015a270` above `f_10083b40` or `f_10083d00` on the main thread.
- Recover: the hang does not end, even when the mob despawns, and SIGTERM has no effect. Save the sample, then run `kill -9 <pid>`.
  End only the client that your session launched, by its process id. Never use `pkill` or `killall`.
- Then check that the server dropped the account session before you relaunch.

### Typed chords and virtual gamepad

The pinned control adapter accepts modifier chords through `game_keys`, such as `ctrl+a`.
Its existing `keys` command also accepts `keys:["ctrl+a"]` with bounded hold and gap durations.
The numpad minus that opens the main menu is `subtract` (checked 2026-12-12, kuluu-next-zqlo.17). An unknown name such as `minus` does nothing and reports no error.
Use the owned control connection and observe the result after each input.

### Camera pitch and yaw

`scripts/camera_view.py` sets the same camera view on both clients (kuluu-next-xjqd).
The reference turns with Arrow Left and Right (0.0558 rad per frame) through the `key` command.
Pitch uses a synthetic right-button drag, pushed as SDL3 events through the `lua` command.
Reference pitch 0 is the horizon and the zone-in view is -0.359. Look rotation is a `!pos` rotation byte.

```
camera_view.py reference --port P --pitch 0 --look-rot 64 --start-rot R   # R is the !pos rotation
camera_view.py kuluu --port K --pitch 0 --look-rot 64                      # key-drive port
```

Launch the reference with `FFXI_MOTIONLOG=<file>` and pass `--motionlog` for closed-loop correction and a measured result.
`!pos` resets the camera, so run the tool after it. This server's `!pos` takes `x y z zone [player]`; it sets no rotation, so use `--motionlog` and leave `--start-rot` out.
Verified live 2026-12-02 (kuluu-next-xjqd): Arrow Right raises the rotation byte, motion-log pitch is negative looking down, and the right-drag works through `SDL_PushEvent(ffi.cast('void*', e))`. Cast the event pointer: another `lua` caller's `XgEv*` cdef stays bound for the session.
A held arrow turns about 4 frames past key-up and a bare tap turns 0.11 rad.
The pitch gain is near 0.0075 to 0.0099 rad per px, but it can vary 2 to 3 times and change sign. The closed loop re-estimates it at each pass.
A closed loop that ends outside tolerance prints `converged: false` and `final_error`, and exits 2. Do not use that view.
Kuluu clamps chase pitch to +/-1.521. The `kuluu` output states it as `kuluu_pitch_clamp`.
Result at La Theine 397.6 311.2: reference pitch -0.013 and look rotation 1.61 rad (target 1.571); Kuluu pitch 0.000 and yaw -3.1416. The scene matches at the horizon.
Give the Kuluu chase rig 1.5 s to ease before the readback.

### Waypoint walks on foot

`scripts/waypoint_walk.py` walks one client along state x/y waypoints in a closed loop and writes a trace JSON.
Each tick it reads the position and the walk heading, then turns or walks. Its header gives the deadband, slow-down, radius, timeout, and stuck rules.
Do not steer by the state `heading`. It changes only while the character walks, and steering by it oscillated in trial w41.
The reference walk heading comes from the `FFXI_MOTIONLOG` camera row (`--motionlog`). Without it, the tool walks a probe step and steers by displacement.
Kuluu reads `camera.chase_yaw` and sets the yaw through key-drive. Both sides walk with `--walk-key` (default `numpad8`).

```
waypoint_walk.py reference --port P --motionlog F --wp -74,77 --wp -89,100 --wp -88,112 --trace ref.json
waypoint_walk.py replay ref.json kuluu --key-drive K --trace kuluu.json      # same route; --follow-path 3 follows the visited path
pair_drive.py script steps: {"do":"walk","waypoints":[[-74,77],[-89,100],[-88,112]],"out":"DIR","name":"berth","motionlog":"F"}
```

Exit 0 is arrived, 3 timeout, and 7 `stuck` or `steer_failed`. A stop at a collision is an observation: compare the `final_pos` of both traces.
Live 2026-12-05 (kuluu-next-z2vt, survey-131d-w89): 3 of 3 reference runs from `!pos -67.7 11 75.5` (Port Jeuno, `!zone 246` first) arrived at about (-88.4,112.2) in 17 to 20 s, and a Kuluu replay reached (-88.05,112.09). Traces: `docs/waypoint-walk-port-jeuno-berth-reference-20261205.json` and `-kuluu-`. The character turns toward the camera over a step, so the walk right after a turn drifts from the camera heading; with a camera reading the tool does not count that step as a steer failure.

### Slash lines: /item, /ja, /equip

Verified live 2026-12-03 (kuluu-next-vtd2, pin 4cb22de, game 30261102_0, xi-trial, chars 9 and 10).
`python3 scripts/slash_line.py reference --port P '<line>'` sends the line with control `chat_send` and prints the log lines it caused. Its `kuluu` form is in [the verify skill](../verify/SKILL.md#slash-lines-through-key-drive).
Do not use the Items menu `Use` confirm or the typed chat line for this. `chat_send` runs the line as typed and needs no menu.

| Line | Result |
| --- | --- |
| `/item "Flarelet" <me>` | `X uses a flarelet.`; the stack drops by 1 in `char_inventory` within about 3 s. |
| `/ja "Warcry" <me>` | `X uses Warcry.` and the effect line. Needs a loaded job. |
| `/equip body "Hume Tunic"` | `Equipment changed.`; `char_equip` slot 5 holds the inventory slot. |

Rules:
- Quote item and ability names, and end an item or ability line with `<me>`. An unquoted or unknown name prints `>> /ja ...` then `...A command error occurred.`.
- A fixture character with stale job rows can print that error for every ability (`state` shows job 0, level 0, HP 37). Send `!changejob WAR 99` once; the next `/ja` then works. Dump the character first and restore it after.
- `/equip` slot words and refusals are in `docs/equip-command-observations.json`. A worn or unheld item prints nothing.
- Wait about 3 s before reading `chat_log`; the server reply arrives after the command.
- Send each line once. A GM line (`!additem 6457 3`) goes through the same `chat_send`.
- Shut down with `chat_send` `/shutdown`; then confirm `accounts_sessions` has no row for the account.

### Filtered chat lines and log windows

Verified live 2026-12-02 (kuluu-next-7aba, pin 4cb22de plus patches, game 30261102_0, xi-trial, char 17).
Control `chat_log` is already after the Config > Chat Filters battle rows. A filtered line never reaches `text_in`.
Together, rows 14 to 17 (Attacks by you through Damage you take) gate modes 20, 21, 28 and 29. They were toggled as one group.
A new row value applies when you leave the Chat Filters screen, not when you press Enter on the row.

`scripts/reference-patches/chat-line-windows.patch` adds the log windows of each line.
On that build each `chat_log` line also has `windows` (`[1]`, `[2]`, `[1,2]` or `[]`) and `split`.
`split` is true while the second log window shows. Log 2 accepts chat modes while hidden, so read `windows` with `split`.
Call `{"cmd":"chat_log","args":{"since":N,"limit":500}}`. In Lua, call `xi.chat.line_windows()` inside a `text_in` handler.
It returns nil outside that handler and on builds without known routing. [The patch README](../../../scripts/reference-patches/README.md#chat-line-log-windows) lists what the check omits.

### Fog and light state per draw

`scripts/reference-patches/fog-light-drawlog.patch` applies at the plain pin. It adds two lines per draw to an `FFXI_DRAWLOG` capture.
`fogrs` gives the fog render states, LIGHTING and AMBIENT. `lights` gives each enabled light's type, diffuse colour and world direction.
On the Mac mini, `/Volumes/Kuluu/src/xi-ref-fog` holds that build. Lease `build:<clone>` and pass it as `--reference-root`.
Create `<path>.go` to capture one frame. [The patch README](../../../scripts/reference-patches/README.md#fog-and-light-draw-log) gives the format.
To read the scene light without a patch, use `xi.memory` at `[0x1065DCBC] + 0x14C`. `docs/scene-light-record-20261203.json` gives the layout.

### Particle elements per generator

Run `python3 scripts/reference_particle_census.py --port PORT --id wata` for live particle counts per generator id.
It is one read-only `lua` action. It walks the resource handle table and keeps generator chunks (kind 5).
For each generator it follows the live element list and counts its length.
`--id` keeps rows whose generator id or parent directory id matches. Omit it for every generator.
A clone is named `clon` and its parent is the source generator. The script counts each clone in its source's row.
So `--id` with a directory id also finds clones, and `clones` counts them.
It refuses an unrecorded reference commit, game build, or code signature.
Each row gives `nodes`, `clones`, `running`, `instances` (running or with elements), `live_particles`, and `first_particle_local`.
`first_particle_local` is the first element's integrated position vector. Its frame is not yet established.
The script's `PINS` table holds the offsets and their provenance. The Kuluu counterpart is the agent socket `particle_census` command.
Add `--elements` to list every live element newest first with `instance`, `age_frames`, `remaining_frames` and `world`.
It also adds `instance_list`: clone and running flags, live count, and the linked `caster` and `target` actors.
An actor gives `server_id`, `effect_block`, and, when xi.game resolves it, `name` and `local_position`.
Add `--routines` to list running effect routines (schedulers) and to decode config option 0x92 as `effect_filter`.
Each routine gives `id`, `directory`, the current command `opcode`, `step` and `arg`, `context`, `elapsed`, `wait`, and actors.
`context` true means opcode 2 checks option 0x92 before it clones a generator. `effect_filter.hidden` names the pairs that option hides.
The clone, link, and routine fields come from static reading only. They were not yet read from a running reference.
The element life offsets (+0x110 remaining, +0x114 total) were observed live at La Theine wta4 on 2026-12-05 (survey-67d9-p4), not read from code.
Counts and positions were paired with the Kuluu `particle_census` with `elements:true` on 2026-12-05.

### Motion playback per actor

`python3 scripts/motion_trace.py reference --port PORT install --ids SID` checks code signatures, then adds a read-only `frame` listener.
Each frame it walks the actor's skeleton motion lists and records clip, frame, loops left, rate, and end override per node.
`read --out FILE` converts the ring to the shared trace shape; `remove` drops the listener.
Add `--joints 36,2` to also record each joint's published world matrix and its parent's; `read` adds the local rotation.
The script's `PINS` table holds the offsets and their static provenance. The Kuluu counterpart is the agent socket `motion_trace` command.
The reference half ran live on 2026-12-13 (`docs/skeletal-marked-bone-blend-observations.json`). The paired check is kuluu-next-4kep.

### Chat line and picker input

`keys` and `key` inject DirectInput state only. The chat line reads characters as WM_CHAR and Tab or Backspace as WM_KEYDOWN.
The host posts those only from SDL events. Injected keys therefore act on the world, even when `xi.chat.input()` reports open.
Typing state is `xi_chat_typing` (chat state 4 or 5); `chat_input` sets the buffer and never opens the line.
Until the host has a typed text command (`kuluu-next-e4n2`), push SDL key and text events through the `lua` command.
Use `scripts/reference_text.py --port P text|keys ...` for text and scancodes (tab, enter, backspace, up, down, pageup, pagedown).
`text` without `--keys` is refused in zone with no menu open and the chat line closed. A menu field needs `keys enter` first; the tool does not detect edit mode.
The auto-translate picker moves only on these SDL keys; the control `keys` command does not move it.
Open the line with `RTEXT_KEYS=1 rtext.py <trial> '/p '`, then `rseq.py <trial> tab` opens menu `fep`.
Observe `state` after each step. Close menus first; a menu can stop the line from opening.
For the Kuluu half of a paired trial, drive the client through its sockets. See [the Kuluu agent socket reference](../../../docs/kuluu-agent-socket.md).
Talk to an NPC with the `action` command and an id, not Tab. Send GM text with `chat` kind 0, not the chat line.

The default pinned reference does not expose a virtual gamepad control API.
Use that API only with an explicitly selected, patched reference build and confirmed adapter capability.
On the Mac mini, `/Volumes/Kuluu/src/xi-ref-vpad` holds that build: `scripts/reference-patches/virtual-gamepad.patch` at the pin.
Its protocol is in `docs/control-gamepad.md` of that checkout. Inspect it before a trial.
Launch with `--reference-root /Volumes/Kuluu/src/xi-ref-vpad --virtual-gamepad --controller-trial-seed`.
The launcher checks the build's marker and sets `FFXI_VPAD=1` and `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1`.
Add `--rumble-log <file>` to record each host rumble call.
See [the registry contract](../../../docs/reference-controller-trial-registry.md) for source validation and provenance.
The seed does not establish retail defaults; verify original-game consumption after attachment.
On the owned control connection, send `{"id":1,"cmd":"gamepad_state","args":{}}` before attachment.
A `no command` error identifies an absent command; the patched handler reports that the connection must attach first.
This probe detects the handler, not successful native attachment or gameplay behavior.
Keep one connection open through `gamepad_attach`, button or axis input, observation, and `gamepad_detach`.
The owning connection's EOF removes its virtual device; a reconnect must attach again.
Use typed commands, not arbitrary native FFI. Keep the virtual device from competing with a hardware pad.
SDL state readback verifies host device state, not original-game input mapping.
The host patch and Kuluu adapter both accept SDL-oriented stick Y values; negative Y means up.
The patch accepts the Kuluu key-drive names (Bevy's: `left_trigger` is the shoulder) and SDL's names. Its pairing table is in `docs/control-gamepad.md`.
Record patched build identity and host changes separately from the pinned game identity.
Paired gameplay observations remain necessary for default mappings and confirm/cancel swapping.
For pad input that must reset the Auto-Disconnect idle timer, add `--padmode-xinput 0`. The idle check counts only buffered DirectInput joystick events, not XInput polls (kuluu-next-vxne.48).

### Fishing fight arrows

To answer a fight arrow, send `numpad4` or `numpad6` with `keys` and hold it for 120-200 ms.
The Left and Right arrow keys do not change the fish gauge. `kuluu-next-dwfc.2.8` holds the evidence.

The default pinned reference has no guest `\ffxiuser` folder, so Config > Term Filter On always reports the missing list.
`scripts/reference-patches/ffxiuser-dir.patch` adds `--ffxiuser-dir`. Pass `--ffxiuser-dir <folder>` to the launcher with that build as `--reference-root`.
The folder holds the test `prohibited.txt`. Its format is on Bead `kuluu-next-vxne.39`.

Prefer `game_state`, `game_screenshot`, and bounded `game_keys` calls over desktop focus and input.
Inspect the screenshot before choosing a character or responding to a dialog.
Observe again after each action on a screen not yet observed in this session; do not replay an unchecked sequence.
On an observed screen, send one bounded key batch and confirm the result with `game_state`.
Save screenshots to files and inspect crops; inspect a full frame only when layout is the question.
Use `game_release_keys` after interrupted holds. Use `game_quit` for normal shutdown in a zone.

Observed on build 2026-09-03 with local account `cleanup1022`, and again on game `30261102_0` at pin `4cb22de` (2026-11-14):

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

If MCP tools are unavailable or target another session, use the same pinned adapter directly.
Set `XI_CONTROL_PORT` to the verified owned endpoint before running this example; it deliberately has no default:

```python
import os
import runpy
owned_port = int(os.environ["XI_CONTROL_PORT"])
m = runpy.run_path("reference/xi-on-anything/tools/xi_mcp.py")
m["GAME"].port = owned_port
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
The pinned port unloads addons before parsing `/shutdown`; a rejected command can leave the game running without control.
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

On this macOS host, restricted launches have aborted during SDL application registration.
Run the reference with host WindowServer access. Do not retry the same abort in a restricted process.
Python Unicorn probes have also faulted in `init_cache_info` under the restricted context.
Run these probes with host execution permission; a host-permission initialization passed on 2026-11-25.
In Codex, request `require_escalated`. In Claude Code or pi, use the harness host-execution approval.
No launcher can detect the restricted context before launch without causing the abort, so host permission is the contract.
`scripts/run-reference.py` prints this rule on macOS; it does not preflight.
These are launch precautions. They do not prove every application abort has the same cause.

A reference that logs `[recomp] quit` without a driver command usually got a person's close click or Cmd+Q.
The host exits on both. Find the source in the macOS unified log for that minute:
`/usr/bin/log show --start '<t-1m>' --end '<t+1m>' | grep -E 'windowShouldClose|trackMouse|QUITTING|SETFRONT|screensharingd'`.
`trackMouse` then `windowShouldClose` marks a title-bar close click. `screensharingd` marks a remote desktop session.
Remote desktop operators must not close trial windows. Builds with `scripts/reference-patches/quit-source-log.patch` name the cause in the quit line.

`FFXI-3201` reports that the character is already logged in. An active session or stale reservation can cause it.
Stop login attempts on this error. Preserve the other session and record the inspected dialog in Beads.
Continue with a separate account, or wait for a coordinated normal logout and reservation expiry before retrying.
The launchers wait up to 150 s for a stale session row before login, then exit 75. Exit 2 means a client on this host still holds the account.

A macOS menu can block the SDL game loop. A stack sample identified `NSMenuTrackingSession` during a reported freeze.
Windowed restart and internal control recovered that session; the underlying menu behavior was not fixed.
If control stops answering, inspect logs and process health before issuing more input.
App bundles redirect logs to `~/Library/Application Support/FFXIRecompile/FFXI/host64.log` without a terminal.
Sanitize credentials, session values, and tokens before saving shareable logs.
Record reference revision, local patch hashes, game hashes, settings, server image, and scenario in Beads.
Keep unverified compatibility and acceptance criteria open.
