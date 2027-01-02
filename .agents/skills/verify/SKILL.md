---
name: verify
description: Verify this workspace's Kuluu client against the shared trial server, including direct named character launches and reference comparisons.
---

# Verify Kuluu

Use Beads for acceptance cases, session ownership, evidence, and unresolved checks.
Keep the legacy checkout unchanged. Do not import its harness or account defaults.
Read [trial driving notes](references/trial-driving.md) before you drive a client with key-drive or time effects in a trial.
Do not wait over about 5 real minutes for game time or a timetable.
Use a recipe in [time-gated content](references/time-gated.md) or ask the coordinator for a local server.

## Choose the state probe

For client-state questions, use existing read-only client probes before server commands or new instrumentation.
Match each question to the state owner and the probe's actual field coverage.
Reference MCP tools query the reference client; they do not expose a running Kuluu client's state.
Use the Kuluu channels below for Kuluu observations and [reference controls](../reference-client/SKILL.md#observe-and-drive) for reference observations.
Choose read-only getters for inspection. Client Lua, socket commands, and server Lua can all mutate state.

| Kuluu channel | Use and limits |
| --- | --- |
| `FFXI_KEY_DRIVE` TCP socket | JSON-line `{"query":"world_input"}` `{"query":"chat_sources"}`, and `{"query":"zone_lod","placement":"<name>"}` (drawn LOD level and eye distance per zone placement; placement names are space padded to 16 bytes, so omit `placement` and filter the reply by stripped name; checked live 2026-12-05 on `_ron_w10_m`) provide focused published state. These responses are not full scene snapshots. |
| `FFXI_KEY_DRIVE` scene queries | Read-only, answered on the same queue as `world_input`. `{"query":"entities"}` returns `{status, entities:[{id,name,model,pos:{x,y,z},anim}]}` from the snapshot entity table: `model` is the model id for a standard look and `{race,look:[head,body,hands,legs,feet,main,sub,ranged]}` for an equipped look (null for a door or transport), and `anim` is `Entity.animation`. `{"query":"chat_log","since":N,"limit":N}` returns `{status,last,lines:[{seq,mode,text}]}`: lines with `seq >= since`, newest `limit` (default 50), oldest first. `mode` is the retail chat-log mode (game messages carry theirs, so 20 and 21 pin; say 9, shout 10, yell 11, tell 12, party 13, linkshell 14, linkshell 2 214, emote 7, assist J 220, assist E 222, echo 206), and null for a channel with no recorded mode. `{"query":"config"}` returns `{status,options:{name:value}}` for every Config page key, with unset keys at their page default. `pair_drive.py state --side kuluu --scene` prints all three. |
| `FFXI_AGENT_LISTEN` Unix socket | Session events and commands. Its event snapshot/replay is not a full `SceneSnapshot`; inspect the current protocol before relying on fields. |
| Existing `relay` feature | Full published scene snapshots, including entities, decoded looks, and source availability. Use the owned loopback WebSocket endpoint with `?format=json`. |

The TCP key-drive and Unix agent listeners each serve one peer at a time.
Send each listener's commands and readbacks/events through the same connection.
A second connection cannot bypass an existing persistent collector.
See [the agent socket reference](../../../docs/kuluu-agent-socket.md) for the launch variables, every agent command with an example, and recipes.
The recipes cover talking to an NPC by id and index, GM chat, menu choices, and frame capture.
The chat command needs `kind`: `{"cmd":"chat","kind":0,"text":"!pos 0 0 0 230"}`.

For per-generator particle counts, send `{"cmd":"particle_census","id":"wata"}` on the agent socket.
The window host replies with one `particle_census` line: instances, live elements, and the first element position per generator id.
Run `python3 scripts/reference_particle_census.py --port PORT --id wata` for the same counts in the reference.
Add `--scroll` for each element's scroll offset `uv` and the camera view matrix.
Add `--volume` for the base and placed volume (0 to 127) of a zone sound generator's elements.
Add `--routines` to list the effect routines and option 0x92 when a hit-phase generator shows no instances.
Both are read-only. Compare `live_particles` per id, and expect the reference to count each duplicated DAT copy.
Checked live in both clients 2026-12-05 (survey-67d9-p4). For per-age pairing send `{"query":"particle_census","id":"wta4","elements":true}` on key-drive and run the reference script with `--elements`.
For routine overlay colour, alpha, U and V offset and frames left per actor, send `{"query":"body_overlay"}` on key-drive.
For routine start and end times, send `{"query":"routine_census","id":"d1s1"}` on key-drive.
It pairs with `python3 scripts/reference_scheduler_names.py --port PORT`; see the agent socket reference.
`!pos` takes `x y z zone` only; a fifth argument is read as a player name.

For per-actor motion playback (clip, frame, completed loops, loop limit, clip mode), use `scripts/motion_trace.py`.
- Kuluu: `motion_trace.py kuluu --socket PATH start --ids SID`, run the trial, then `read --out k.json` and `stop`.
- Reference: `motion_trace.py reference --port P install --ids SID` (0 is the player), then `read --out r.json` and `remove`.
- Both files share one shape. `t_mono` matches `burst_capture.py` stamps. `transitions` lists start, loop, finish and end per layer.
- Both are read-only. The reference offsets come from static reading only; the first paired run checks them (kuluu-next-4kep).

For event timing in the reference, use `scripts/reference_event_trace.py --port P install|read|remove`.
- It records the event VM script offset (`pc`), thread, opcode and script bytes of each event actor, per frame, with `t_mono`.
- Kuluu: `reference_event_trace.py --socket PATH start`, run the event, then `read --out k.json` and `stop`.
  `compare --kuluu k.json --reference r.json` pairs both by `pc` and prints the time difference for each opcode.
- Read the event context, work speed or value table with `--field NAME=BASE.OFFSET:TYPE` (`record`, `actor` or `task`), not a scratch hook.
- Read script data with `hexN`, which is in memory order; a `u32` printed as hex reads byte-swapped.
- Read-only; `--event-tasks` of `reference_actor_flags_trace.py` adds the model state that opcode 0x80 waits on.
- Checked live 2026-12-26 on zone 102 event 225: `pc` matched the `task.0x256:hex2` bytes on 16672 of 16672 rows, with 0 listener errors.

For wall contact (no bounce, no facing flip), run `python3 scripts/wall_contact_check.py run --slot N --credentials FILE --character NAME --executable PATH` on a local slot (`list` shows the cases; `analyze LOG --kind headon|oblique` rescores a client log).
- Four Kuluu-only cases: Port San d'Oria head-on and rot 215 oblique, Bastok Mines head-on and oblique. Limits come from the reference traces; the script header lists them.

For event opcode 0xAE sub effects, run `reference_readback.py --port P --event-ae [--index N]`.
- It reads name colour (subs 1-2), motion tag (3-4), leader `link_index` (5-6) and `field_20c` (7-8) per slot.
- pair_drive paths: `event_actors[index=N].name_colour|field_20c|link_index`. Kuluu answers them from the key-drive `{"query":"event_actors"}` query.
- Live paired check of name colour, motion tag and link: docs/event-ae-sub-effects-paired-implement-b978-w17-20261222.json.
- Subs 7 and 8 write and clear `field_20c` in one VM tick. No read-only hook sees it (kuluu-next-f6s0.67.24).

For the drawn yaw of one Kuluu actor, launch with `KULUU_TRACE_YAW=<server id>`. Each change logs `yaw_trace: actor yaw id=.. yaw=..` at info level (radians; Kuluu yaw is minus the heading angle, so heading units are `-yaw * 4096 / 2pi`).
The reference twin is the `rotation` and `operand` fields of `reference_readback.py --event-d8 --index N` (a heading of 4096 per turn). Checked live 2026-12-11 on zone 53 event 300 (kuluu-next-f6s0.67.49).

For event opcode 0xD8, run `reference_readback.py --port P --event-d8 [--index N]`.
- It reads `model_id`, the model `rotation` floats and `operand` (4096 per turn) per slot, and `prompt`.
- Answer its number prompt with SDL text: `reference_text.py --port P text 1024`, then `keys enter`. `pair_drive chat N` sends `/say N` and the prompt reads 0.

For controller output, send `{"query":"rumble"}` on the persistent key-drive connection.
Each event contains monotonic `time_ms`, `gamepad`, `kind`, `strong`, `weak`, and `duration_ms`.
The buffer retains the last 256 Bevy motor requests. Disconnecting or resetting clears it.
Send `{"query":"rumble","clear":true}` to read and clear the current buffer.
The `world_input` response includes the current `rumble_count` and `player.status` (the genuine self status byte: 0 idle, 33 resting, null until received).

Read Kuluu lock-on from `{"query":"world_input"}` as `lock_on.locked` (bool) and `lock_on.target_id` (entity id, null when free). Do not count red "Locked" label pixels.
Lock-on needs a target first (`target.id`). Only the Standard keybind preset binds `h` to `ToggleLockOn`. Compact 1 and Compact 2 (first-run default) bind `h` to Heal, so `h` there toggles resting. With a compact preset, lock with the virtual pad `LeftThumb` button (HealLock).
With no target and no lock, the lock key toggles resting instead of locking. Tap it, wait a frame, then query `world_input`, and require `lock_on.locked` true before any locked-on stick check.

### Slash lines through key-drive

Verified live 2026-12-03 (kuluu-next-vtd2, xi-trial, chars 9 and 10).
`python3 scripts/slash_line.py kuluu --key-drive PORT '<line>'` runs one slash line. It does these steps and stops if the chat line did not open.

1. Send `{"text":"/item \"Flarelet\" <me>"}`. A text that starts with `/` opens the chat line by itself.
2. Wait 0.06 s per character, at least 0.5 s. Query `world_input`; `input_mode` must be `chat`.
3. Send `{"key":"Enter"}`. `input_mode` returns to `world`.

Do not send Enter first: it opens the command menu (`input_mode` `menu`), and the text then moves the camera. Press Escape to close that menu.
With a target selected, Enter first runs a check on it; clear the target before a trial.
To take one actor as the target, do not Tab to it: run `python3 scripts/pair_drive.py target ID` (server id; `--index` for a zone index).
Kuluu also takes `{"cmd":"select_target","target_id":N}` on the agent socket; see [Select a target](../../../docs/kuluu-agent-socket.md#select-a-target).
Results read from the agent socket (`chat_line`, `action_started`, `inventory_updated`, `equip_updated`) and from `char_inventory` and `char_equip`:

| Line | Kuluu result |
| --- | --- |
| `/item "Flarelet" <me>` | `X uses a flarelet.`; the quantity drops by 1 within about 3 s. |
| `/ja "Warcry" <me>` | `X uses Warcry.`, `X's attacks are enhanced.`, `action_started` kind 6. |
| `/equip body "Hume Tunic"` | `equip_updated` slot 5; `char_equip` row. Kuluu prints no `Equipment changed.` line. |

A character with stale job rows prints `Unable to use job ability.`. Send `!changejob WAR 99` through the agent `chat` command first (a GM line cannot be typed this way).
Equip route: `pair_drive.py slash '/equip main "Excalibur"'` per side, or `key slash`, `text`, `key enter`. Both show `equip_updated`. The GM Lua route is `!exec player:equipItem(<itemId>,0,0)` (verified in the w38 and mog-house trials): a bare `equipItem` with an item that is not in the inventory, or on an equipped slot, does nothing, so `!additem` first.
Engage needs facing, and `!pos` ignores heading. `pair_drive.py face X Y Z TX TZ` re-places both leased characters at X Y Z (the coordinates they stand on) turned toward TX TZ with `!exec player:setPos(x,y,z,rot)`. Run it after `!pos`, then `slash /attack <t>`. It is untested live. If the client heading overwrites it (a GM `lookAt` is), turn by key with `numpad4` and `numpad6`. A `slash` that reports `input_mode None` means the client stalled on the `world_input` query; `pair_drive` now reads again six times before it fails.
`stop_client.py` and `host_capacity.py` accept a copied binary named `kuluu` or `kuluu-<suffix>` that was launched with `play`.
A 2026-11-28 trial reported a command error for `/item "Scroll of Cure IV" <me>` in Kuluu; `kuluu-next-1yjl.47` tracks it. The agent `use_item` and `equip` commands exist as a fallback and were not exercised here.

### Typed key-drive input

Use one persistent TCP connection for each chord or virtual gamepad session.
The listener accepts one JSON object per line. Send input only to the owned process and port.

```json
{"key":"a","modifiers":["ctrl"]}
{"key":"c","modifiers":["alt"],"down":true}
{"key":"c","modifiers":["alt"],"up":true}
{"gamepad":{"connection":"connect"}}
{"gamepad":{"button":"south","value":1}}
{"gamepad":{"button":"south","value":0}}
{"gamepad":{"axis":"left_y","value":-0.65}}
{"gamepad":{"axis":"left_y","value":0}}
{"gamepad":{"connection":"disconnect"}}
{"reset":true}
```

A chord without `down` or `up` taps its key and modifiers across input updates.
Modifiers accept `ctrl`, `alt`, `shift`, and `super`, or their `_left` and `_right` variants.
Duplicate modifiers and invalid names are rejected. Hold and release chords on the same connection.
In a `pair_drive.py script`, `hold` and `release` steps keep a modifier down across the steps between them.
The virtual pad must connect before its button or axis requests.
A camera request `{"camera":{"pitch":0.2,"yaw":1.5}}` sets the chase rig angles in radians. Either field may be alone.
Kuluu clamps pitch to the chase range. Read the result back as `camera.chase_pitch` and `camera.chase_yaw` in `world_input`.
Holding the Up or Down arrow key through key-drive remains the fallback.
Buttons use finite values from zero through one. Axes use finite values from minus one through one.
Stick wire coordinates follow SDL: negative X is left and negative Y is up.
Kuluu converts stick Y to Bevy's opposite sign. Keep input active across complete frames.

The adapter owns only its synthetic gamepad. It does not make that pad the primary hardware device.
Use an isolated trial without a competing pad when testing game input.
EOF discards pending scoped chord and pad requests, releases their holds, and removes the synthetic pad.
Legacy single-key requests retain their existing separate-connection hold behavior across EOF.
Explicit reset releases synthetic keys and disconnects the virtual pad. Exit also cleans up synthetic state.
Keyboard inputs share Bevy's keyboard resource, so overlapping physical and synthetic holds are not isolated.
See `kuluu/src/view_native/key_drive/input_injection.rs` for the accepted button and axis names.
The host adapter supplies input; its successful delivery does not establish reference mapping or parity.

`world_input` preserves raw snapshot fields, including launcher backdrop values.
Its `session` object reports app phase and the last published session stage.
Use `session.status == "in_zone"` before treating its derived pose, identity, and zone as an identified in-zone publication.
This does not prove current transport liveness, model readiness, or visibility.
Check field availability on the running executable; snapshot protocol version alone does not identify this query extension.

Relay `?format=json` selects outbound frames only. Inbound commands require binary Postcard `ClientFrame` messages; JSON text commands are ignored.
Use existing command adapters rather than inferring inbound encoding from snapshot output.

For NPC eligibility, inspect decoded entity kind, look kind/race, position-update receipt, speed, and status in the current full snapshot.
For mount queries, follow `SceneSnapshot::mount_of`: use `self_mount` for `self_char_id`, and `Entity.mount` for other actors.
The local player's `Entity.mount == null` does not establish that the player is unmounted.
Registered server actors, received entities, initialized models, and visible meshes are different sets.
An eligible snapshot entity does not prove processing; inspect existing consumption diagnostics and rendered output.
A missing client actor proves nothing about an unloaded zone or the entire server registry.
Inspect screenshots separately to establish rendered visibility.

Full snapshots require the `relay` build feature and Kuluu `--relay-listen` option.
Check existing executable capabilities before rebuilding; select `--features native-window,relay` once when full snapshots are needed.
Inspect launcher forwarding support before adding Kuluu options; preserve its profiles, credentials, certificate, and game installation.
Use the existing adapter implementation in `kuluu/src/view_native/key_drive.rs` and `kuluu-session/src/relay.rs` to resolve protocol questions.

Bind every probe to the owned process, account, zone, and endpoint. Retain capture time and available source epochs/revisions.
Preserve unknown or unavailable fields; do not replace them with zero or infer unsupported getter coverage.
If a field is absent, check existing channels before proposing a scoped diagnostic extension.

Inbound packet payload bytes, for example the 0x00D flag bytes:
- Reference: `scripts/reference_packet_tap.py --port <port> install --ids 0x00D --payload`, then `read --out <file>`. Each record has `hex`. `--payload` needs `--ids` and keeps 512 records.
- Kuluu: the `map_packet` TRACE target logs inbound subpackets as hex (`docs/npc-packet-trace.md`). By default it covers 0x037 and one selected NPC 0x00E. Set `KULUU_TRACE_IN_IDS=0x00D` (comma list of hex ids; login and chat ids are refused) to add selected inbound ids. Set `KULUU_TRACE_OUT_IDS=0x0DD` to add selected outbound ids; the reference route is `install --direction c2s --ids --payload`.

Outbound (c2s) packet bytes, for example 0x0C5, 0x10D, 0x01A, or /check 0x0DD (kuluu-next-8nus):
- Reference: `scripts/reference_packet_tap.py --port <port> install --direction c2s --ids 0x0C5 --payload`, then do the trial action, then `read --out <file>`, then `remove`. It listens to the addon host `packet_out` event, the plain buffer the game sends before encryption. Records carry `dir`, `id`, `size`, `frame`, `t_mono`, and `hex`. The tap holds one direction; install again to switch. Live check pending: the first paired worker captures /check 0x0DD on both clients.
- Kuluu: the `map_packet` TRACE target logs outbound subpackets as hex, but only 0x015 and 0x01A. Other outbound ids have no Kuluu trace yet, so a paired capture of them needs a selector like `KULUU_TRACE_IN_IDS` for outbound ids first.

Use server inspection for server-owned facts, such as unloaded-zone configuration, navigation services, or fixture lifecycle.
GM `!exec` executes server Lua; it does not inspect the client's decoded or rendered state.
Prefer existing server APIs for server facts; reserve GM commands for a necessary, explicitly scoped server operation.
Treat SQL appearance bytes and server race getters as fixture leads until client receipt and interpretation are observed.
Fixture mutations require ownership, before/after capture, cleanup, and checked stage completion before dependent actions.

## Verify Kuluu bug corrections

For Kuluu-only bugs, reproduce the failure and define expected behavior independently of binary research.
Run targeted Kuluu checks and inspect rendered before/after output for visible changes.
Check affected dependencies and regressions, including lifecycle and composition contracts when relevant.
Reference execution and disassembly can help diagnosis but must not block implementation or verified Kuluu-bug closure.
Record unresolved reference comparisons separately. Kuluu success does not establish reference fidelity.

## Compare against the observed specification

A stored record with no golden: run `pair_drive.py golden NAME --from-record SPEC`. It needs no reference.
See [golden steps](references/trial-driving.md#golden-steps-and-scene-state).

Apply these checks to reference-derived behavior and reference-fidelity acceptance, including extractions that require that baseline.
Apply them even when the implementation Bead omits comparison or asks only for tests.
Before implementation, follow [the reference evidence gate](../reference-client/SKILL.md#before-changing-client-behavior).
Carry that specification and its tolerances into verification; do not redefine expected behavior to fit the implementation.
Confirm the reference used the baseline profile and recorded effective enhancement, font, texture, addon, and overlay settings.
The port's Config > Advanced additions and replacement fonts are not automatically faithful retail behavior.
Revalidate appearance/timing evidence with unknown or enhanced settings before making the Kuluu baseline match it.

Two events use these checks. Closing an implementation Bead needs the Kuluu half only.
Scoring a scorecard row as matched needs both halves; the implementer scores it in the same launch ([implement step 6](../bead-cycle/SKILL.md#implement-mode)).
Reuse a stored reference half when its reference pin, game, settings, and scenario still apply. The reference does not change under one pin.
Capture a new reference half when stored evidence does not apply, and for timing, motion, audio, and packet order.
Find stored frames of a UI surface with `python3 scripts/reference_frames.py find <surface or word>`. Record each new frame with its `add` verb.

Replay the affected scenarios in Kuluu, and in the reference when a new half is needed, with matched prerequisites, inputs, and settings.
Use `scripts/pair_drive.py` to drive and capture both clients. Do not write per-worker drivers; see [trial driving](references/trial-driving.md#shared-paired-driver).
Coordinate account ownership before either login; sequential trials can reuse one released account.
Record both build identities and compare resulting state, visible output, timing, and packets where relevant.
For visible changes, inspect matched frames or crops at controlled viewport, DPI, UI scale, font, and skin settings.
To compare text size, row pitch, or stroke weight, use `scripts/ink_metrics.py FRAME --crop x0,y0,x1,y1 --ref REF --ref-crop ...` (`--list` takes named crops). Do not write a measuring script.
For interactive behavior, compare action order, cancellation, failures, and relevant zone/disconnect cleanup.
For structural extraction, compare Kuluu before/after behavior as well as the reference baseline.
For enhancements, verify intended differences separately and rerun affected baseline scenarios without those enhancements.

Record each scenario as matched, intentionally different, failed, or unverified, with supporting artifact paths.
Image similarity cannot excuse overlapping text, clipped values, unreadable output, or incorrect interaction.
Use the feature's predefined tolerance; do not claim numerical fidelity without a defined and measured method.
Headless tests and composition checks supplement paired observations; they do not replace them.

If a required comparison is blocked, record its cause and leave the scorecard row unmatched.
Close the implementation Bead when its tests pass and Kuluu agrees with the recorded reference observation.
If the rows are not scored, state in the close reason that they await the re-trial pass. Do not report them as matched.
Host-only capabilities use their specified contracts and unaffected-baseline checks instead of inventing a reference equivalent.
Report the evidence scope and remaining gaps explicitly; do not turn a partial match into a whole-client parity claim.

## Session ownership

Inspect active Beads work, running clients, and the trial containers (`docker --context xi-trial ps`) before login.
The trial server runs on the Mac mini; both hosts reach it through a loopback relay. See [Kuluu hosts](../../../docs/hosts.md).
Reserve one account per active client on each server, including reference clients.
Different characters on one account do not isolate sessions.
Use a separate provisioned test account when another session owns the default account.
Trial accounts are disposable local LSB test accounts that the user owns. Logging in, GM commands, and character edits on them are authorized.
Launching a client with a leased account's private credentials file is the normal verification path, not credential misuse.
Store credentials in an ignored private JSON file with `user` and `password`; use mode `0600`.
Never print passwords or pass them through command arguments.
Stop on an already-logged-in error. Preserve other clients and shared containers.

Run trials on `xi-trial` unless they are on the isolation list in the bead-cycle skill, section Shared resources.
Trials that change server time (`!addtime`) or weather, or that need no other players, run on an isolated server. Never run them on `xi-trial`.
Trials that change one zone for other players run on `xi-trial` under a `zone:<id>` lease.
Start an ephemeral local server with `python3 scripts/synthetic_provider.py local any lock acquire --why <cause>`, and free it with `local N lock release`.
Use the shared lock server (`xi-survey`, ports 59xxx, `lock acquire`) only when no host can start a local server.
To spawn a killable mob with a chosen model in a zone without spawn rows, run `python3 scripts/synthetic_provider.py local N synmob --zone Z --model M`. Then run `!zone Z` and `!synmob` in the client. See [the synmob section](../../../docs/synthetic-provider.md#dynamic-mob-with-a-chosen-model-synmob-dynamic-mob-kuluu-next-w7r7.17).
The bead-cycle skill, section Shared resources, gives the classification. See [the synthetic provider](../../../docs/synthetic-provider.md).
Wait for logs, ports, and processes with `scripts/wait_for.py --timeout SECONDS --pid PID`. Do not write until-loops or sleep loops.

## Launch a named character

```sh
python3 scripts/run-client.py --credentials /absolute/path/private-login.json --character Example
```

The environment route also works:

```sh
KULUU_CREDENTIALS_FILE=/absolute/path/private-login.json KULUU_CHARACTER=Example python3 scripts/run-client.py
```

The Kuluu executable accepts `play --character Example` with the same environment variables.

`scripts/run-client.py` launches with `play --unfocused`, so the window opens without keyboard focus.
Pass `--focus` (or `KULUU_LAUNCH_FOCUS=1`) only when a person will operate the window.
`--focus` keeps the launcher as the parent. It holds the focus lease and shows the hands-off cue until the client window is in front.
See [Focus lease and hands-off cue](#focus-lease-and-hands-off-cue).
Explicit character arguments override `KULUU_CHARACTER`.
Legacy positional `play USER PASSWORD CHARACTER` remains supported; avoid it for private credentials.
An explicit username must match the private file before its password can fill an omitted password.
Complete credentials and a character name enable automatic authentication and exact character selection.
Without complete credentials, the launcher remains interactive.
Missing names remain on character selection; no default character enters the world.
Kuluu skips the agreement by default. Pass `--show-agreement` (`KULUU_SHOW_AGREEMENT=1`) to show it as the reference does.
Use [reference-client](../reference-client/SKILL.md) for reference agreement options and character automation.

The wrapper mutes audio and uses the local certificate.
It loads the reference baseline game from `reference/baseline.json`, so paired trials read the same game data.
Before 2026-11-15 the default was the home-directory install (game 30260904_1). Check `FFXI_DAT_PATH` in older Kuluu evidence.
Use `--sound`, `--game`, or `--executable` when the case requires another setting.
`run-client.py` defaults to `--menu-profile baseline`. Never run a paired trial with `enhanced`; it adds Kuluu enhancements.
For example, it adds a white glow pulse to the target for 2.1 s after each target change. The first melee hit then looks like a white silhouette (kuluu-next-w7r7.32).
The launcher logs `[run-client] menu profile: <name>`. Check it in older Kuluu evidence.
Use `--chat-keep-visible` when a capture must show the chat log box. It seeds the isolated profile with Config > Windows Window 1 Reactive OFF and Minimum lines 4, for `--character` (charid from `docs/trial-characters.json`, or `--chat-char-id`). By default the box hides about 5 s per line after the last accepted line, so a late capture shows no box. A local Say gets no server echo; send a GM line such as `!pos` to make a log line. The saved profile needs the same two fields set by hand in Config > Windows. Kuluu live 2026-12-05 (kuluu-next-im9v): no box after idle, box after `!pos`, box still drawn after 100 s idle with the option.
Use `--ui-scale 1.5` to check layout at another UI Scale. It sets the isolated profile only; Kuluu reads it at launch.
`FFXI_WINDOW_SIZE=WxH` sets the window size in logical pixels; `run-client.py` seeds `1280x720` for a verification profile.
Screenshots and captures are in physical pixels: logical size times the display scale.
A Retina display at scale 2 gives a 2560x1440 capture for `1280x720`, so this is not an ignored setting.
Under gamescope the scale is 1.
Each launch has a private USER folder, so a trial never writes macro or equipment set files into the shared install.
The launcher sets `FFXI_DAT_PATH` to a game view in the launch directory: links to the install, plus that folder.
The folder starts as a copy of the install USER folder. The `[run-client] USER folder:` line prints its path.
To keep it across a restart, pass `--user-dir build/<actor>/<name>`; a new folder gets the copy, an existing one keeps its files.
Compare and seed files there, not in the install. Never pass `--install-user` in a trial.
Inspect `docs/network-import.md` for certificate setup and stable Kuluu application identity.
Do not replace a running application's executable.

### Frame cap and CPU

Both launchers default to 15 FPS: `run-client.py` caps `minimal-ui` at 15, and `run-reference.py` uses `--fps-divisor 4`.
Measured 2026-12-15 on a loaded host: Kuluu 38% of a core at 15 FPS against 89% at 30; the reference 14 to 21% against 41%.
Use the default for static UI, menu, text, and state checks. The reference keeps real-time game speed at any divisor.
Pass `--timing` to both launchers for timing, motion, animation, particle, audio, and packet-order trials. It selects 30 FPS, the baseline rate.
Set `RUST_LOG=info,combat=debug,kuluu_render::battle_log=debug` on `run-client.py` to log `COMBAT_ARM` and the battle-log hold and release lines with their frame numbers.
Set `RUST_LOG=info,kuluu_walker::contact=trace` for the wall contact trace of the player walker.
It logs each solver pass (`march`, `correct`: wall flag, face normal, push length) and each 30 Hz terrain frame, in Bevy coordinates (x, -z, -y of the game).
For a performance or frame-rate row, go above it: `run-client.py --fps-cap 60` (up to 120) and `run-reference.py --fps-divisor 1` (60 FPS).
Divisor 1 is the reference's documented 60 FPS setting; it is not yet checked live through this launcher.
`burst_capture.py`, `capture_keydrive.py --burst`, `cast_capture.py`, and `motion_trace.py` refuse a client launched below the rate they need.
They read the rate the launcher recorded (`scripts/client_pacing.py show <port or socket>`). Relaunch the client; do not lower the capture rate to pass.
At 15 FPS a dialog can take 2 to 4 s to open, so wait on state (`input_mode`), not on a fixed sleep.
An unfocused window updates at most 60 times a second, whatever its cap.
For frame-rate trials above 60 FPS, set `KULUU_UNFOCUSED_CONTINUOUS=1`. The window then keeps its cap without keyboard focus.
With `--graphics-profile saved` and no `KULUU_UNFOCUSED_CONTINUOUS=1`, window capture can show a stale zone-entry frame that is not blank. Set `KULUU_UNFOCUSED_CONTINUOUS=1` for saved-profile captures (survey-fx4).
`KULUU_COMPUTE_THREADS=<n>` sets the compute pool size. The default is at most 2; change it only for performance comparisons.
Main schedules run on Bevy's single-threaded executor. `KULUU_SCHEDULE_EXECUTOR=multi` restores the multi-threaded one for comparisons.
`KULUU_ACTOR_LIMIT=on` adds the optional actor limit of 50; a number sets another count. Neither profile has a limit without it.
`KULUU_TITLE_SCENE=<name|zone>` plays that title scene, for example `mov1` or `130`, in place of the random choice. A zone with several scenes plays each in turn. Launch without credentials to stay on the title screen; the log names the chosen scene.
To find per-frame change sources, build with `--features native-window,change-trace`.
It logs, under target `perf`, the source lines that change image, mesh, and UI layout data, and UI node counts.
Measure CPU and energy on a `--release` build, and on the reference's optimized build. The dev profile adds about 20% CPU.
Compare variants in alternating runs of one binary. Baseline CPU on one scene can drift by 10 points over a session.

### Reference coverage opt-in

Add `--coverage` to `run-reference.py` to run the coverage build and write a per-trial dump under `build/coverage/<build-id>/`.
Stop the client with `stop_client.py --reference-port`; see [reference coverage](../../../docs/ref-coverage.md).

### Host capacity

`scripts/run-client.py` and `scripts/run-reference.py` call `scripts/host_capacity.py` before they start a client.
The gate reads the host's idle cores and free memory. It has no fixed client count.
A launch waits while either of these holds:

- Fewer than `KULUU_IDLE_RESERVE` cores (default 0) would stay idle after this client and recent launches.
  A Kuluu client counts as 0.8 cores and a reference client as 0.3 (measured 2026-12-15 at 15 and 30 FPS). Recent launches fade out over about a minute.
  Idle cores come from the kernel's CPU tick counters, not the load average.
  On the MacBook the load reads 20 or more while 6–7 of 10 cores are idle.
  The gate takes the lowest idle share of two 2-second samples and of the last minute.
  It keeps counter snapshots in `cpu-ticks.history` beside the launch records. Recent snapshots replace fresh samples.
  Without counters it falls back to the 1-minute load and `KULUU_LOAD_LIMIT` per CPU (default 1.0).
- Available memory after the launch would fall below `KULUU_MEMORY_RESERVE_MB`, which defaults to 1536.

A waiting launch prints a `host capacity:` line each minute. After `KULUU_CAPACITY_WAIT` seconds (default 900) it exits 75.
To wait for room without starting a launch, run `python3 scripts/host_capacity.py watch --slots 1` in the background. It exits 0 when a paired slot frees.
An actor (`BEADS_ACTOR`) that runs one client may start one client of the other kind without idle room, to finish its pair.
A second client of the same kind gets no exemption. Shut down the old Kuluu client before you relaunch it.
Each admission prints the rule that admitted it and appends it to `admissions.jsonl` beside the launch records.
`scripts/cargo.py` compilations run at nice 10 (`KULUU_BUILD_NICE`; `0` restores normal priority and the one-core room rule).
Clients preempt niced builds, so the gate counts niced CPU as free room. Niced builds wait only for another actor's quiet hold.
Hold the host quiet for a timing capture: `python3 scripts/host_capacity.py quiet --actor A --ttl 20m`, then `quiet --actor A --end`.
After `KULUU_CAPACITY_WAIT` a waiting build runs with one job. A build that waits for a quiet hold waits until the hold ends. Test binaries get `RUST_TEST_THREADS` equal to the job count.
Set `KULUU_CAPACITY=off` only for a measured reason, and record it in the Bead.
Tune the idle reserve per host in its environment. Record the host and the settings with CPU or timing measurements.
A quiet hold stops new builds only. Running builds and other sessions continue, so check frame pacing in a timing trial before you trust it.

## Shut down owned clients

Shut down each client you launched when its required checks finish, including failed or interrupted checks.
Plan cleanup before launch and run it before reporting completion or switching to unrelated work.
Release held input before shutdown.
Use the in-game `/shutdown` command or the supported normal shutdown action.
For lobby sessions, use the normal application exit.
A logout to the lobby or a closed control connection does not establish process exit.
Verify that the exact owned process exits; wait for normal shutdown to finish.
`scripts/stop_client.py` finds the PID for a port with `lsof`. When `lsof` gives no answer, it uses the PID the launcher recorded.
It trusts that record only for a live Kuluu or reference client with the same start time; otherwise it exits 3.
If normal shutdown fails, inspect diagnostics before terminating only the owned process.
Record any forced exit and possible stale server reservation in Beads.
Never terminate another session's client or restart shared containers for cleanup.
If the reference ignores `/shutdown`, run `python3 scripts/reference_stop.py stop --pid <PID> --port <control port>`.
It sends `/shutdown`, waits 90 s, then sends SIGTERM to that PID only.
After a forced exit, confirm no `accounts_sessions` row remains for the account.
The map server keeps a killed client's session for about 65 s; its timeout then deletes the row.
Never delete the row to log in sooner. The map server ignores the new login, and the client hangs before zone-in.
`run-client.py` and `run-reference.py` wait for that timeout before login (`scripts/stale_session.py`).
Then run the UPDATE from `python3 scripts/reference_stop.py reset-sql --char-id <id>` for the leased character, and record both in Beads.
The pin unloads addons before it parses `/shutdown`; `scripts/reference-patches/addon-shutdown-lifecycle.patch` removes that.
Leave a client running only for a concrete remaining check or an explicit user request.
Record its owner, process identity, purpose, and shutdown responsibility in Beads before handing it off.
An idle client still costs CPU at its frame cap. Shut it down between checks; do not leave it parked.
Report unresolved cleanup once, with its cause. Release the account reservation only after confirmed logout or shutdown.

## Observe and record

Define the expected character, zone, input, and visible outcome before launch.
Build when needed with `python3 scripts/cargo.py build -p kuluu --features native-window`.
Keep one input driver per client.
Use available Kuluu control diagnostics for session readiness and bounded actions.
Inspect a fresh screenshot for visible behavior; authentication alone does not establish zone entry.
A locked screen or an occluded window can give blank captures. Launch with `KULUU_WINDOW_HIDDEN=1` and use the key-drive `{"screenshot":"frame.png"}` capture.
Check that each PNG is not blank before you report a rendering defect.

### Executable and application identity

Reuse existing executables, app bundles, and application identities during verification, including CUA.
Do not rename binaries or copy them only so that CUA can find or target an application.
Build or copy binaries only for a concrete source, build, packaging, or verification need. Record the reason in Beads.
Resolve CUA discovery failures through application identifiers, process ownership, and window inspection before you change artifacts.

### Focus lease and hands-off cue

A span that takes the keyboard, the mouse, or window focus takes the lease `focus:<host>`. Two such spans on one host never overlap.
The menu bar shows "HANDS OFF" during the span. The cue draws nothing over a client window, so it never changes a captured frame.
The user must not touch the keyboard, the mouse, or the windows during the span.

When a person used the machine in the last 60 s, the span starts with a warning:

1. A notification names what the trial needs, and the menu bar counts down 10 s.
2. If the person still types or moves the mouse, the span waits up to 20 s more for a 2 s pause.
3. A second notification says when the machine is free.

With no recent input there is no notification and no delay. Input that the last span posted does not count as a person.

- Spans with the cue: `pointer_window.py` (any command that raises the window or moves the mouse; `check --no-raise` and `--dry-run --no-raise` do not),
  and `run-client.py --focus` and `run-reference.py --focus` until the client window is in front.
- Lease without a cue: `capture_keydrive.py --burst`. A burst takes no input, and Kuluu records a covered window through its offscreen route.
  A client built before c9975ab79 gives blank frames when its window is covered.
- No lease: key-drive input and `screenshot` requests, GPU-target reads, and `game_screenshot` or `game_keys` calls to the reference.
  Except `{"cursor":[x,y]}`: it takes the mouse, so hold `focus:<host>` with `--needs 'the mouse'`.
- Do not show the cue for a span that takes no input or focus. Use `hold(cue=False)` when it needs only the lease.
- Wrap a capture script: `python3 scripts/focus_cue.py hold --note <bead> -- COMMAND...`. It takes the lease silently.
  Add `--needs 'the mouse'` only when the command takes input or focus; that shows the cue.
  A nested hold takes no second lease. An input span inside a silent hold still shows the cue.
- A busy lease makes the next needer wait (poll every 5 s, default limit 30 min, exit 75). Each hold ends at exit, on an exception, or on SIGINT, SIGTERM, or SIGHUP.
- The lease store can be unreachable. The span then runs without the lease. `KULUU_FOCUS_LEASE=off` skips lease and cue.
- Kuluu appends ` [<text>]` to its window title when `KULUU_TRIAL_TITLE_TAG=<text>` is set. No launcher sets it.
- `pointer_window.py check` and `capture` test a grid over the whole content area, not only its centre. Check again just before a capture that must not lose frames; a window can cover the client during the span.

### Real pointer and cursor capture for an owned window

Use `scripts/pointer_window.py` (macOS, pyobjc, Accessibility trust for the terminal) when a trial needs the real OS pointer.
It raises the owned PID, checks the window list, and posts events only when that window is topmost at every target point.
It exits 2 and posts nothing when another owner's window covers the point.
Coordinates are content pixels. Pass `--inset-top` for a title bar. `--dry-run` reports topmost and occluders without events.

```
python3 scripts/pointer_window.py check --pid P [--point x,y]
python3 scripts/pointer_window.py move --pid P --to x,y [--steps N]
python3 scripts/pointer_window.py edge --pid P --edge left|right|top|bottom --hold SECONDS
python3 scripts/pointer_window.py drag --pid P --from x,y --to x,y [--out file.png]   # right-button drag; prints the OS pointer path
python3 scripts/pointer_window.py capture --pid P --out file.png   # OS cursor composited
```

Set Keyboard Size to Full on both clients first. Compact 2 suppresses screen-edge panning.
On the game windows (2026-12-03, survey-5ef9-w56), `raise_pid` needed the System Events raise; `NSRunningApplication` activation alone left a Kuluu window behind another client. With Keyboard Size Full the reference main menu key is `numpad-`, and arrow keys move the camera.
The reference pans under real OS pointer events at the window edge. Kuluu with Inverted third-person axes does not (kuluu-next-vxne.21.1).

### Paired window recording for motion trials

Footage for the sizzle reel uses the same tools at full size on a quiet host. [docs/reel.md](../../../docs/reel.md) gives the quality bar; file each capture with `scripts/reel.py take`.
Compare colour between two images of one kind: two in-client screenshots, or two sRGB window captures (`capture_windows.py`).
Both windows are colour managed from the `kuluu-next-2jj0.38` fix. A window capture of an older Kuluu build on a P3 screen reads shifted
([audit](../../../docs/colour-capture-space-audit-implement-ae58-w38-20270102.md)). Window capture still needs an uncovered window.

Use `scripts/capture_windows.py` for rotation, swing, and timing trials. Single screenshots give about 5 fps.
The script uses ScreenCaptureKit. It does not change focus. It records occluded windows.
List windows with `python3 scripts/capture_windows.py --list`.
Record both clients together:
`python3 scripts/capture_windows.py --out DIR ref="Final Fantasy XI" kul=kuluu --seconds 10 --scale 0.5`
A target is a window id, `pid:N`, or an owner name. Prefix `label=` to name the frame directory.
Defaults are 30 fps and JPEG quality 0.6. Output is `DIR/<label>/fNNNNNN.jpg`, `timestamps.json`, and `DIR/capture.json`.
Each frame has `t_mono` (host uptime seconds, one clock for all windows) and `t_wall`.
The summary shows achieved fps and the largest gap per window. Read it before you trust frame timing.
`--audio` also records the host output mix to `DIR/audio/audio.wav` with buffer times on the same clock as frame `t_mono`; with no target it records audio only. `scripts/record_audio.py` records audio alone and summarizes either recording.
SCK sends no frames while a window is static, so a still scene gives fewer frames.
Kuluu windows record the same way as the reference: a 2026-12-02 trial of a debug client (plain and `KULUU_WINDOW_HIDDEN=1`, in zone) gave 35.8 fps with a 31 to 43 ms largest gap and real frames.
Solid white frames did not reproduce (survey-cap1, kuluu-next-qjb7, 2026-12-03). A saved-profile debug client with `KULUU_UNFOCUSED_CONTINUOUS=1` gave 33 fps with real frames, at the launcher and in zone, on a host at load 19. The survey-fx5 white frames were not caused by the profile or the flags. Likely causes are a locked screen or sleeping display, an ambiguous owner name, or a client that is not rendering yet. The script now warns on stderr when `ioreg` shows a locked screen.
Several Kuluu sessions run on one host, so target one client by `pid:N` or the window id from `--list`, not `kuluu`. An owner name that matches many windows prints a warning and takes the largest.
After each capture the script samples the frames and prints `WARNING ... blank` when they are flat or white. Its `capture.json` has a `blank_check` entry per window. Do not use blank frames as timing evidence.
If the check fires, confirm the client is in zone and the screen is unlocked, then retry.
A key-drive, agent-socket, or `/screenshot` capture is encoded and written off the main thread, one file at a time in request order. The path appears only when the file is complete, so wait for the file; the key-drive `ack` means only that the request was accepted. A failed write logs `Cannot save screenshot` and creates no file. When 8 frames wait behind the writer, the client stalls until one is written and drops none. A clean exit finishes the queued writes. Key-drive, agent-socket, and harness captures add no chat line. The screenshot key and `/screenshot` keep their messages.

Fallback when window capture stays blank: `python3 scripts/capture_keydrive.py --port <FFXI_KEY_DRIVE port> --out DIR --fps 30 --seconds 10`. It sends key-drive `{"screenshot":...}` on a fixed grid and writes `fNNNNNN.png` and `timestamps.json`. `t_mono` is the request time on the same uptime clock as the SCK helper; `t_file_mono` is when the file appeared, so the frame was rendered between the two. It reads the GPU render target, so it ignores occlusion and locks. Its rate is bounded by the client: 12 to 15 fps on a host at load 19, with missing frames counted in `summary`. Do not use it for 33 ms effect offsets unless `summary.max_gap_s` and `latency_s` are small enough for the claim.

Burst mode for 30 fps trials: add `--burst`. It sends one key-drive `{"capture_burst":{"dir":"/abs/dir","fps":30,"count":300}}` request (fps at most 240, count 1 to 3600, one burst at a time). The client reads a frame back every frame, encodes PNGs on its own writer threads, and writes `DIR/timestamps.json` itself: `summary.achieved_fps`, `summary.max_gap_s`, `complete`, and per frame `frame`, `client_elapsed_s`, `request_s`, `readback_s`, `written_s`. A stage that caps the rate shows as a growing gap between those three stamps. A visible window is read directly. For an occluded or locked window the burst uses the offscreen route of the per-request `screenshot` (cameras render to an image target until the burst ends), and each such frame has `"offscreen": true` in `timestamps.json`. That burst route is unchecked live (`kuluu-next-2jj0.22`): check that frames are not black and differ, and do not take `screenshot` requests during a burst. A burst ends on `count`, or after 10 s with missing readbacks, or on client exit, and writes only under `dir`. Live 2026-12-04 (kuluu-next-3dac): at the default 30 fps cap the client renders 29 frames a second, so a burst reached 28.9 fps; launch with `run-client.py --fps-cap 60` and the burst gave 30.0 fps, max gap 40 ms, 300 of 300 frames. Never use ScreenCaptureKit window capture for Kuluu; it returns stale frames. After each burst the script prints `verdict=PASS` or `verdict=FAIL <reasons>`. It exits 3 when the frames show no picture and 2 for another failed limit. It checks written equals requested, mean fps at least 29.5 (`--min-fps`; 30.0 is unattainable because the rate is `(n-1)/span`), the gap limits in [trial-driving.md](references/trial-driving.md#capture-and-hover-ui) (`--max-gap-ms`, `--long-gap-ms`, `--max-long-share`), and that frames 0, middle and last are not all-zero and not all one flat colour (`--check-all` reads every frame; no numpy needed). A `blank frames` or `flat frames` verdict means an occluded window: raise it and rerun before trusting the gap. The verdict line also names near-black frames (mean luminance under 10) with their count and first and last times. It does not fail for them, because a screen fade records the same pixels: compare a screenshot of that moment.

Match camera distance for effects trials: `python3 scripts/camera_view.py kuluu --port <FFXI_KEY_DRIVE> --pitch P --look-rot R --distance D` sets the chase standoff (clamped to 3..6 yalms) and checks `chase_distance` in `world_input`. `camera_view.py kuluu --port <FFXI_KEY_DRIVE> --distance D` alone leaves pitch and yaw untouched (use it while kuluu-next-wceb overwrites absolute pitch). The reference eye standoff is read-only (the wheel changes focal length): `camera_view.py reference ... --distance D --motionlog F` only checks the motion-log standoff (4.0 at zone-in) and fails if it differs, so set Kuluu to the reference value. Record both readbacks and one still pair; avatar height should differ by under 10 percent of frame height.
Before you report that a client does not draw an object, point both cameras at it with equal pitch and yaw. Record `chase_pitch` and `chase_yaw`.
At zone-in Kuluu looks about 20 degrees down; an object above the horizon can be outside the frame (kuluu-next-yxn4.11.9).
Match the camera focal before every paired run: `python3 scripts/pair_drive.py preflight --match-focal` with both clients in the zone. It reads the reference focal and sets Kuluu to it. The reference saves a zoom for each character (Surveyref holds 242), and a Kuluu launch starts at 350. Do not copy a focal from an earlier trial. A mismatch scales the whole frame by the focal ratio (350/242 = 1.45, kuluu-next-fk50.31.6; 422/350 = 1.21). Before you compare with a stored reference frame, set Kuluu to the focal of that frame with key-drive `{"camera":{"focal":F}}`, and record `view_focal` from `world_input`.
`capture_windows.py` exits 6 when ScreenCaptureKit delivered only suspended frames (SCFrameStatus 3). It names the Dock and WindowManager windows. Queue and rerun; do not score timing from a slower grabber. It was seen with every window shown as a thumbnail (kuluu-next-fzl9c), so check for Mission Control, Stage Manager or Show Desktop.

`capture_windows.py` exits 4 by default for blank frames, an off-screen window, zero frames or a missing timestamps file, and names the cause on stderr. Treat exit 4 as no evidence. Identical frames only warn, because a static scene is legitimate. `--allow-blank` restores warn-only; `--allow-blank-for LABEL` does so for one target; `--fail-on-blank` is a no-op. `burst_capture.py`, `cast_capture.py` and `title_idle_capture.py` surface exit 4 and stop. With `--kuluu-keydrive`, `burst_capture.py` only warns for a blank Kuluu window, because the key-drive leg records Kuluu.

`capture_windows.py` takes a host-wide lock (`~/.cache/kuluu-capture/helper.lock`), so a second helper waits (`--lock-timeout`, default 60 s) instead of stalling the first. The kernel drops the lock when its holder exits.
### Dense strips, white silhouettes and freshness

`scripts/frame_scan.py` (needs numpy and Pillow; Mac mini: `/opt/homebrew/Caskroom/miniconda/base/bin/python3`) replaces the ad hoc `whitescan.sh` and `dsheet.sh` helpers. Capture the hit phase at 30 fps (`capture_keydrive.py --burst`, with `run-client.py --fps-cap 60` and a visible window), then:

- `frame_scan.py scan DIR [DIR...] --crop x0,y0,x1,y1`: per directory, `white_frames`, `white_runs` (first, last, duration from `timestamps.json`), `duplicate_frames`, `blank_frames`, `effective_fps` and `stale`. Exit code 1 when a directory is stale or has blank frames; treat that as no evidence. Use `--json` for records.
- A white silhouette is a flat near-white region that fills whole blocks (`--white`, `--block`, `--solid`, `--min-blocks`). Thin text, damage numbers and anything white in the median frame do not flag. A white-bodied monster is white in the reference too, so scan the reference and Kuluu directories of the same phase and compare run counts; a silhouette row needs Kuluu white frames that the reference lacks.
- `frame_scan.py sheet DIR --out sheet.png --crop ... --every 1 --start N --limit 40`: labelled tiles (frame index in the corner) so you can read every frame of a run instead of every third.

Checked offline 2026-12-06 (kuluu-next-3dac) on `build/survey-67d9-p145`: v2562 Kuluu 24 white frames in runs of 8 against 1 in the reference, confirmed on the sheet; v2611 white in both (white body). Live use on a fresh 30 fps capture is still pending.

### Burst capture around a synthetic injection

For transient effects (an injected s2c 0x00D/0x00E that the server overwrites within about 1 s, turn clips) use `scripts/burst_capture.py`. It arms one `capture_windows.py` helper on both windows, waits for a first frame in each, then sends the GM line to the reference (`chat_send`) and to Kuluu (agent `chat`), and stamps each send with `time.monotonic()`.
`python3 scripts/burst_capture.py --out DIR --seconds 6 --lead 1 --ref ref=pid:N --ref-port P --kuluu kul=pid:M --agent-socket PATH --line '!inject synthetic/x.bin'`
`DIR/burst.json` holds the send stamps and, per window, the frames from 0.5 s before to `--window` (3 s) after the send, each with `offset_s`. It also gives frames after, fps after, and the largest gap. Read those before you compare frames.
To keep injected state alive, add `--resend-every 0.5 --resend-count 6`. This repeats the line on both sides.
When each observer injects its own remote ids, add `--kuluu-line` for the Kuluu side.
First live run 2026-12-04 (survey-a0a0-w6): 33 to 36 fps after the send on both windows, largest gap 30 to 36 ms, on a host at load 11.
After an in-session zone change the Kuluu window frames can freeze while fps stays high. Each window in `burst.json` has `freshness` (hashed frames, `changes`, `nominal_fps`, `effective_fps`, `stale`). `stale` is true when at least 4 frames arrive at 5 fps or more and either no frame differs or `effective_fps` is under 25% of `nominal_fps`; the script prints `WARNING` for a stale window. Treat a stale window as no evidence, not as a static scene, unless the key-drive leg is also static.
Add `--kuluu-keydrive PORT` (the client `FFXI_KEY_DRIVE` port) to record a second Kuluu leg named `keydrive` through `capture_keydrive.py` on the same clock (10 to 16 fps, 0.1 to 0.3 s latency). Its frames are in `DIR/keydrive`.
Use ports and sockets you own. The helper lock allows one capture at a time. The helper is stopped on error.

Quartz and pyobjc are not needed. When `import Quartz` fails, `--list` and window lookup use the Swift helper (`capture_windows_sck --list`, CoreGraphics). It compiles on first use into `~/.cache/kuluu-capture`. The Mac mini has no pyobjc.
Screen Recording permission is a user grant. If the helper reports TCC `-3801`, the script exits with that cause. Grant the app that runs the script (Terminal, iTerm, or the agent host) in System Settings > Privacy & Security > Screen Recording, then restart it. A session over SSH, including one inside `screen`, needs the grant on `/usr/libexec/sshd-keygen-wrapper`, not Terminal. The mini has that grant since 2026-12-02 (kuluu-next-zq0p). Four windows then captured at 25-28 fps at load 10. Do not change TCC without the user.

### Paired motion comparison from dense frames

`scripts/motion_pair.py` (kuluu-next-jabk) judges motion across frames, such as UV scroll, orbit, and position tracks. It needs numpy and Pillow. Use `/opt/homebrew/Caskroom/miniconda/base/bin/python3` on the mini.
`python3 scripts/motion_pair.py --ref DIR_OR_GLOB --kuluu DIR_OR_GLOB --out OUT [--ref-crop x0,y0,x1,y1] [--kuluu-crop ...] [--ref-dt 0.2 --kuluu-dt 0.15]`
Frame 0 of each sequence must show the scene before the effect. The tool finds effect start in each sequence, pairs frames by time from that start, and writes:
- `sheet.png`: one row per step, reference, Kuluu, and the amplified difference.
- `trace.png` and `summary.json`: the brightest-blob path of each client, path length, mean step, and mean gap.
Sequences from `capture_windows.py` carry `timestamps.json`, so frame times are read from it. In-app screenshot sequences need `--ref-dt` and `--kuluu-dt`. Use crops to match player size, since the Kuluu camera is fixed. Score from `sheet.png`; the blob numbers support but do not replace it.
Use one script run for all windows. Concurrent helper processes can hang; the script serializes them with a lock.
Stop with SIGINT or SIGTERM. Frames take about 30 MB for two windows at 10 s and scale 0.5. Delete scratch captures.
The first run compiles the Swift helper to `~/.cache/kuluu-capture`.
Record source identity, build hashes, game hashes, settings, server image, scenario, and inspected artifacts in Beads.
Separate successful checks, intended differences, and unresolved failures.
Keep incomplete acceptance criteria open. Report the specific blocked case and diagnostic once.
Log out normally before releasing the account reservation.
