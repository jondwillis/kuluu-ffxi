# Kuluu agent socket and key-drive reference

Use this page to drive a running Kuluu client from a script.
Two listeners exist. Each serves one peer at a time.
Key-drive answers every request line; a second connection that waits 3 s is refused as busy.
Source of truth: `AgentCommand` in `kuluu-session/src/state.rs` and `kuluu/src/view_native/key_drive.rs`.
Check the source when a field is missing here. The enum grows often.

## Connect

`scripts/run-client.py` passes its environment to the client. It opens no socket by itself.
Set the variables before the launch.

| Listener | Enable | Wire |
| --- | --- | --- |
| Agent socket | `FFXI_AGENT_LISTEN=/tmp/kuluu-<name>.sock` or `--agent-listen PATH` | Unix socket. JSON lines in, JSON lines out. |
| Key-drive | `FFXI_KEY_DRIVE=<port>` (bare number or `host:port`; a bad value falls back to 9538) | TCP on loopback. JSON lines. |

Rules:

- Use a unique path and port for each client. Never connect to a socket you do not own.
- `FFXI_AGENT_LISTEN=auto` picks `$TMPDIR/ffxi-agent-<pid>.sock` and writes `ffxi-agent.pid`. Prefer an explicit path.
- The socket is bound once for the window. At the launcher it answers `no active session`. Reconnect after login.
- Hold one persistent connection. Events and readbacks return on the connection that asked.
- A line is one JSON object. Blank lines and lines that start with `#` are ignored.
- A bad line returns `{"type":"error","message":"invalid command JSON: ... (input: ...)"}`. Read it. It names the missing field.

Example from a shell:

```sh
FFXI_AGENT_LISTEN=/tmp/kuluu-a.sock FFXI_KEY_DRIVE=9601 \
  python3 scripts/run-client.py --credentials /abs/login.json --character Example
```

```python
import socket, json
s = socket.socket(socket.AF_UNIX); s.connect('/tmp/kuluu-a.sock')
f = s.makefile('rw')
f.write(json.dumps({"cmd": "snapshot"}) + "\n"); f.flush()
print(f.readline())   # one JSON event per line
```

## Command shape

Every agent command is `{"cmd":"<snake_case_name>", ...fields}`.
Enums nest as objects. Example: `"kind":{"kind":"talk"}`.
A missing required field is an error. Optional fields say `default` below.
The agent socket also emits events as `{"type":"<snake_case>",...}`. Types match `AgentEvent`.

## Agent commands (common set)

Ids are the 32-bit entity id. Index is the 16-bit target index (`act_index`).

| Command | Required fields | Example |
| --- | --- | --- |
| `snapshot` | none | `{"cmd":"snapshot"}` |
| `entities` | none; `id`, `name`, `kind`, `max_distance` optional | `{"cmd":"entities","name":"moogle"}` |
| `chat` | `kind` (u8), `text` | `{"cmd":"chat","kind":0,"text":"!pos 0 0 0 230"}` |
| `tell` | `to`, `text` | `{"cmd":"tell","to":"Name","text":"hi"}` |
| `action` | `target_id`, `target_index`, `kind` | `{"cmd":"action","target_id":42,"target_index":7,"kind":{"kind":"talk"}}` |
| `set_cursor_target` | `zone_id`, `target_index` | `{"cmd":"set_cursor_target","zone_id":230,"target_index":7}` |
| `select_target` | `target_id` or `target_index` | `{"cmd":"select_target","target_id":17719297}`. Makes that actor the target. See [Select a target](#select-a-target). |
| `check_target` | `target_id`, `target_index`, `kind` (`check`, `check_name`, `check_param`) | `{"cmd":"check_target","target_id":42,"target_index":7,"kind":"check"}` |
| `move` | `x`,`y`,`z`,`heading` | `{"cmd":"move","x":1.0,"y":0.0,"z":2.0,"heading":0}` |
| `path_to` | `x`,`y`,`z`,`force` | `{"cmd":"path_to","x":1.0,"y":0.0,"z":2.0,"force":false}` |
| `stop_move`, `cancel` | none | `{"cmd":"stop_move"}` |
| `follow` | `target_id`, `distance` | `{"cmd":"follow","target_id":42,"distance":3.0}` |
| `engage` | `target_id` | `{"cmd":"engage","target_id":42}` |
| `end_event` | none | `{"cmd":"end_event"}` |
| `end_event_back` | none | `{"cmd":"end_event_back"}` |
| `end_event_choice` | `event_id`,`act_index`,`event_num`,`choice` | `{"cmd":"end_event_choice","event_id":1,"act_index":7,"event_num":1,"choice":2}` |
| `gm_tell_answer` | `sender`, `title`, `outcome` (`{"Picked":label}`, `"Canceled"` or `"SlotsFull"`) | `{"cmd":"gm_tell_answer","sender":"_CUSTOM_MENU","title":"GM","outcome":{"Picked":"Yes"}}` |
| `custom_menu_respond` | `title`, `option` (null cancels) | `{"cmd":"custom_menu_respond","title":"GM","option":"Yes"}`. Earlier form of `gm_tell_answer` with the sender `_CUSTOM_MENU`; still accepted. |
| `text_input` | `text` | `{"cmd":"text_input","text":"Name"}` |
| `use_item` | `container`,`slot`,`item_no`,`target_id`,`target_index` | see source |
| `equip` | `container`,`container_index`,`equip_slot` | see source |
| `party_invite`, `party_kick`, `party_leader` | `name` | `{"cmd":"party_invite","name":"Name"}` |
| `party_respond` | `accept` | `{"cmd":"party_respond","accept":true}` |
| `trade_request` | `target_id`,`target_index` | see source |
| `npc_trade` | `target_id`,`target_index`,`offer` (list of `[slot,count]`) | see source |
| `emote` | `emote_id`,`mode`,`param`,`target_id`,`target_index` (last two may be null) | see source |
| `screenshot` | `path` (default null) | `{"cmd":"screenshot","path":"/tmp/f.png"}` |
| `particle_census` | `id` (default null) | `{"cmd":"particle_census","id":"wata"}` |
| `motion_trace` | `op` (`start`, `read`, `stop`, `clock`); `ids`, `capacity`, `keep` optional | `{"cmd":"motion_trace","op":"start","ids":[17203367]}` |
| `event_trace` | `op` (`start`, `read`, `stop`, `clock`); `capacity`, `keep` optional | `{"cmd":"event_trace","op":"start"}` |
| `disconnect` | none | `{"cmd":"disconnect"}` |

Other commands exist for shops, auction house, bazaar, linkshell, fishing, delivery box, mog house, config flags and search.
Read `AgentCommand` for them. Each variant has a doc comment.
`action` kinds: `talk`, `attack`, `attack_off`, `help`, `assist`, `fish`, `change_target`, `shoot`, `cast_magic`, `weaponskill`, `job_ability`, `homepoint_menu`, `raise_menu`. Check `ActionKind` for fields.
The test `action_kind_talk_decodes` in `kuluu-session/src/state/tests.rs` pins the talk shape.

Chat `kind` values (`ffxi_proto::map::chat_kind`): say 0, shout 1, tell 3, party 4, linkshell 5, yell 26, unity 33.
A GM command is plain say text with kind 0.
`debug_drive`, `debug_heights` and `screenshot` need the window host. A headless session ignores them.

### Select a target

`select_target` makes one loaded actor of any kind the client's target, a player included.
The Target window opens as it does for a Tab or click selection.
Give exactly one of `target_id` (server id) and `target_index` (zone index).
`set_cursor_target` is different: it only tells the session where the character faces, and opens no window.

```json
{"type":"target_selected","id":17719297,"act_index":1}
```

Key-drive takes the same request as `{"target":{"id":17719297}}` or `{"target":{"index":1}}`.
Its reply is `{"query":"target","status":"ok","id":17719297,"act_index":1}`, or `{"ack":false,"error":...}`.
`scripts/pair_drive.py target ID` sends it.

A refusal leaves the target as it is. The socket answers it with an `error` event.
The client refuses, in this order:

- no loaded actor has the id or index;
- an event holds the player;
- a sub-target cursor, a menu or a text window has input;
- the cursor does not take the actor: it is untargetable or hidden, dead and not a player, or `/ignorepet` and the like pass over it;
- an engage or a lock-on pins the target.

The current target answers `ok` while pinned. The character's own id is allowed, as F1 allows it.
A headless session has no window host and answers with an error.

### Entities

`entities` lists the entities the session holds, nearest first. It reads only and sends nothing to the server.
It answers at once with one line:

```json
{"type":"entity_list","zone_id":230,"entities":[
 {"id":17719297,"act_index":1,"name":"Moogle","kind":"npc","model":2468,"costume":null,
  "pos":{"x":1.0,"y":2.0,"z":0.0},"server_anim":0,"mount":null,"hp_pct":100,"heading":64,"claim_id":0,"status":0}]}
```

- `pos` uses the wire frame: `x` and `y` are the ground plane. `server_anim` is the server animation byte.
- `mount` is null without a ridden mount. A mount other than a chocobo reads `{"Other":{"mount_id":N}}`, with the packet's mount index.
- A key-drive `entities` entry has the same fields and three motion tags from the renderer: `anim`, `anim_set` and `drawn_motion`.
- `name` matches a part of the name, in any case. `kind` is `pc`, `npc`, `mob`, `pet` or `other`. `id` matches the entity id.
- `max_distance` is in yalms on the ground plane from the own character.
- No match gives an empty list. Before the own position is known, the order is unsorted and `max_distance` keeps none.

### Particle census

`particle_census` reads the live particle generators. It changes nothing.
`id` is a four-character generator id or directory id, for example `wta4` or `wata`.
The window host answers on its next frame with one line:

```json
{"type":"particle_census","seq":1,"frame":5120,"generators":[
 {"id":"wta4","directory":"wata","kind":"zone","instances":1,"emitting":1,"live_particles":8,
  "first_particle_world":[369.8,51.2,296.9],"first_particle_local":[0.0,-0.2,0.1],
  "origin":[369.794,51.375,296.825]}]}
```

- One row groups every live generator with the same `kind`, `directory` and `id`.
- `kind` is `zone` (a static zone DAT chunk), `routine`, `actor`, or `unlabelled`.
- `directory` is set for `zone` rows only.
- `instances` counts live generators. `emitting` omits stopped and camera-culled ones.
- `live_particles` counts live elements over all instances.
- Positions use the FFXI frame, so they compare with `!pos`. `first_particle_local` is relative to `origin`.
- Kuluu loads one copy of a zone generator that the DAT holds twice. The reference runs both.
- With `"elements":true` (key-drive and `effect_draws` queries) each element reports `distance_alpha`, `drawn`, `fade_near`, `fade_far` and `fade_radius`. They come from the fade the mesh rebuild applies with the last drawn camera.
- `distance_alpha` is the sec3 0x2E alpha multiplier, 1.0 for a generator with no 0x2E. `drawn` is false when it is 0. Both are `null` until the first draw frame.
- `fade_radius` is the linked resource half extent after the element's scale, in FFXI units. The fade distance is camera distance plus this radius.
- Without the window host, or with no answer in 3 s, the reply is an `error` event.
- The reference counterpart is `scripts/reference_particle_census.py`. See the reference-client skill.

### Transport pose

`{"query":"transport_pose"}` lists every transport entity (kind 0x3E) in the render world. It reads only.
The reply is `{"query":"transport_pose","status":"ok","host_s":F,"frame":N,"transports":[{"id","act_index","kind":62,"name","pos":{x,y,z},"yaw","pitch","host_s"}]}`.

- `pos` and `yaw` are the pose the render system applied last frame: the authored path sample, not the wire position. Without a path they fall back to the wire position. `pos` uses the wire frame. `yaw` is in radians.
- `host_s` is the monotonic clock of `motion_trace`. Poll at 10 Hz or faster, one query per sample.
- Without the window host the reply is an `error` event.
- Not yet checked live on a transport zone.

### Point lights

`{"query":"point_lights"}` reads the zone point lights that light the scene. It reads only.
The reply is `{"query":"point_lights","status":"ok","lights":[{"id","directory","color_rgb","theta","range","world","age_frames"}]}`.

- `theta` is the final value: the sampled theta times its multiplier and the camera fade. A dark light has theta 0 and a black colour.
- `color_rgb` holds colour bytes. `world` is in guest axes, as in the reference census.
- `age_frames` is null for a light without a track over its life. A light that waits for a stage is listed dark.
- Pair it with `scripts/reference_light_slots.py`, which reads the same values from the reference.

### Draw lights

`{"query":"draw_lights"}` reads the lights in the uniforms of each drawn actor and zone chunk. It reads only.
Optional `"id":"<entity id>"` keeps one actor. Optional `"placement":"<name>"` keeps the chunks of one placement. With one filter, the other list is empty.
The reply is `{"query":"draw_lights","status":"ok","sources":{"actors","chunks"},"caps":{"actor_point","chunk_point","model_light_count","point_shadows"},"actors":[{"id","position","lights","enabled","candidates"}],"chunks":[{"placement","position","area","meshes","lights","enabled","bound"}]}`.

- `lights` counts `enabled`, the directional and point lights with a non-black colour or a point range. It matches the `lights <n>` line of the reference draw log.
- An `enabled` row is `{"slot","type","diffuse","dir","position","range","attenuation","generator"}`. `type` 1 is point and 3 is directional, as in the draw log. `slot` is Kuluu's uniform slot, not a D3D index.
- `dir` is the direction the light travels. `dir` and `position` use guest axes, as in the draw log and `point_lights`.
- The actor point lamp in the reference mode is a type 3 row with a `generator`. `candidates` lists the lamps the last selection chose from.
- `chunks` reads each material's point uniform and its area's two directionals. The shader still drops a point light for a vertex past its range.
- `placement` is null for a placement with one mesh variant; identify it by `position`.
- `caps` holds the limits in force: `actor_point` is 1, or `model_light_count` with point shadows. `chunk_point` is 4.
- "Drawn" means visible to any view in the last frame.
- Pair it with the reference draw log (`scripts/reference-patches/fog-light-drawlog.patch`). `scripts/pair_draw_lights.py --reference <log> --kuluu <reply.json>` prints both sides per actor and chunk.

### Fog range

`{"query":"fog_range"}` reads the linear fog start and end Kuluu applies. It reads only.
Kuluu has two draw classes, as the weather record carries one range for each.
The reply is `{"query":"fog_range","status":"ok","classes":["landscape","entity"],"landscape":{start,end},"landscape_by_area":[{"area","start","end"}],"entity":{start,end}|null,"entity_source":"recomputed","draw_distance_scale","clipping_world","clipping_actors"}`.

- `landscape` is the zone material uniform: terrain blocks and elements. `landscape_by_area` holds the per-area uniforms, sorted by area. A block with no area uses `landscape`.
- `entity` is the actor range of the zone level (the player's area, else the zone). Each actor uniform is set per actor, so this value is recomputed with the same rule and scale, not read back.
- Values are world units after the draw-distance scale and the Clipping Plane factor (`clipping_world` for landscape, `clipping_actors` for entity). Both factors are `null` when the Clipping Plane resource is absent.
- The camera `DistanceFog` is outside this reading. `status` is `unavailable` before a zone loads.
- Compare with the reference draw-log fog ends per class, for example Northern San d'Oria at night with Clipping Plane 13.

### Screen colour

`{"query":"screen_colour"}` reads the full-screen colours an event drives. It reads only.
The reply is `{"query":"screen_colour","status":"ok","t","fade":{"tint":[r,g,b,a],"running"},"add":{"base":[r,g,b],"flash":[r,g,b],"color":[r,g,b],"running","drawn"},"cues":[...],"cutscene_active"}`.

- `t` is host seconds since startup. Sample it at 5 Hz to build a timeline.
- `fade` is the multiplied screen colour (stage 0x0F). `add` is the added colour (stage 0x72): `base` is the stage colour, `flash` the sec3 0x60 element sum, `color` their clamped sum.
- `drawn` is true while the scene camera holds the add pass; false without the presentation plugin.
- `cues` holds the last 16 entries, oldest first. Each has `t`, `kind`, `tag` and `applied`.
  `scheduler` adds `dat_id` and `duration`; `zone_scheduler` adds `zone_id`; `add_stage` adds `dest` and `duration_secs`; `cleared` adds `reason`.
  A cue is `applied` once a 0x72 stage of the same routine name has driven the colour.
- Compare `add.color` with the reference screen-add register read at the same rate.

### Motion trace

`motion_trace` records each traced actor's motion playback once per frame, after the pose update. It changes nothing.
The decoder answers at once with one `{"type":"motion_trace",...}` line; it does not wait for a frame.

- `start` clears the buffer and records the server ids in `ids`, or every actor. `capacity` defaults to 4096 samples.
- `read` returns the buffered samples and drains them. Add `"keep":true` to leave them.
- `stop` ends recording. Buffered samples stay readable.
- `clock` returns only `host_s`, the host monotonic clock that stamps every sample.

```json
{"type":"motion_trace","op":"read","host_s":812.4,"active":true,"ids":[17203367],"capacity":4096,"dropped":0,
 "samples":[{"host_s":812.38,"frame":48711,"actors":[{"id":17203367,
  "stage":{"clip":"aa1?","loop_limit":1,"unlimited":false},
  "layers":[{"slot":1,"clip":"aa11","frame":12.5,"extent":93.0,"custom_extent":false,
   "loops_completed":0,"loop_limit":1,"finished":false,"blending":true}]}]}]}
```

- `layers` has the newest clip in each occupied coordinator slot. `extent` is the frame where `frame` wraps or completes.
- `stage` is the completion motion that a routine Motion stage started, or null.
- A full buffer drops its oldest sample and counts it in `dropped`.
- `scripts/motion_trace.py kuluu` reads it into the shared trace shape. `scripts/motion_trace.py reference` is the reference counterpart.

### Event trace

`event_trace` records each instruction that an event VM task moves to. It changes nothing and is off until `start`.
`read` returns `transitions` rows with `host_s`, `index`, `id`, `pc`, `thread` (the queue slot) and `op`, and drains them.
`capacity` defaults to 4096 rows. It needs no window host. `scripts/reference_event_trace.py --socket` reads it.

## Key-drive commands

One JSON object per line. Full list: the header of `kuluu/src/view_native/key_drive.rs`.

| Line | Effect |
| --- | --- |
| `{"key":"Enter"}` | Tap a key. Add `"down":true` or `"up":true` to hold or release. |
| `{"key":"a","modifiers":["ctrl"]}` | Tap a chord. |
| `{"text":"abc"}` | Type text, one character per frame. |
| `{"screenshot":"/tmp/f.png"}` | Capture the app window asynchronously. |
| `{"query":"world_input"}` | Reply: local target, mode, pose, session stage. |
| `{"query":"chat_sources"}` | Reply: published chat sources. |
| `{"query":"zone_lod","placement":"_ron_w10_m"}` | Reply: per placement entity `level` (`high`, `medium`, `low`), `drawn`, `eye_distance`, `thresholds` (`near`, `mid`, `far`). `placement` is optional and exact. Read-only; selection is unchanged. |
| `{"query":"particle_census","id":"wata","elements":true}` | Key-drive reply: the `particle_census` rows as `generators`. `first_particle_*` is the newest element (smallest age). `elements` adds every live element newest first: `instance`, `index`, `age_frames`, `remaining_frames`, `world`, `local`. `id` and `elements` are optional. Read-only. |
| `{"query":"body_overlay"}` | Key-drive reply: `now_secs` and `actors`, one row per actor that has taken a routine overlay stage, by `owner_id` (server id). Each row has `texture` (name, or null when detached), `colour` (red, green, blue bytes), `alpha`, `u`, `v`, `frames_left`, `colour_frames_left`, `u_frames_left` and `v_frames_left`. Frames are routine frames, 60 a second. Read-only. |
| `{"query":"routine_census","id":"d1s1"}` | Key-drive reply: `now_secs` and `routines`, oldest start first. Each row has `name`, `parent`, `instance`, `owner` (entity bits), `owner_id` (server id), `start_secs`, `end_secs` and `live`. Times are app-clock seconds of the update that first saw the state. A called routine has `parent` and shares its caller's `instance`. A routine of no authored length has `end_secs` equal to `start_secs`, while the reference lists such a task briefly. A spell or item task graph lists only its own entry. `id` (routine name) is optional. Ended rows are kept, up to 4096. Read-only. |
| `{"query":"distortion_draws"}` | Key-drive reply: the last frame that drew haze fields. Per field `drawn`, `alpha_byte`, `haze_offset`, `displacement_px` and `displacement_ndc` (center vertex, drawn minus sampled), `footprint_px`, `capture_texels`. `draw_seq` counts drawing frames; a stale value means no field is live. Read-only. |
| `{"query":"event_state"}` | Key-drive reply: event wind, weather and actor flags. `sound.groups.zone` (also `effects`, `system`) has `gain`, the event 0x69/0x6A gain (1 outside an event), and `ramp` (`from`, `to`, `remaining_seconds`), null when steady. `sound.ambient_bed` has `se_id` and `volume` (effects setting times zone gain, without the bed's cross-fade). It is null with no bed, for example in a muted run. To compare a 0x6A ramp, poll at 10 Hz during the event. Read-only. |
| `{"query":"moon_screen"}` | Key-drive reply: `hour`, `moon_altitude` (radians), `elevation_deg`, `moon_direction` (unit vector, Bevy axes), `target_size_px`, `focal_px` (vertical), `screen_px` (physical pixels, y down; null behind the eye), `in_front`, `on_screen`, `disc_shown` (the hand-authored disc) and `dat_moon_active` (the zone's own celestial set). Occlusion is not tested. `status` is `resources_unavailable` without a zone camera and sky. Compare with `reference_readback.py --port PORT -- moon`. Read-only. |
| `{"query":"menu_stack"}` | Key-drive reply: `levels` (bottom to top) and `top`. Per level `depth`, `kind`, `title`, `cursor` (row index), `label` (the row under the cursor) and `length`. `status` is `no_menu` and `levels` is empty when no menu owns input; `input_mode` names the mode. A dynamic list (Magic, Items) reports `label` only for the top level, because lower levels share the live row model. Read-only. |
| `{"query":"recasts"}` | Key-drive reply: `spells` and `abilities`, each with `status` and `entries` of `{id, remaining_seconds}`. Spell `id` is the spell id and `remaining_seconds` is the counter the session sampled at its last publication (not counted down here). Ability `id` is the recast group id and `remaining_seconds` is the stored expiry minus the local Unix clock `now_unix`. Zero timers are omitted. `abilities.status` is `not_received` before the first complete ABIL_RECAST packet. `spells.status` is `unavailable` with no spell projection, or `source_unqualified`. Top `status` is `scene_unavailable` with no published scene. Read-only. |
| `{"menu_cursor_reset":true}` | Key-drive command, no reply. Puts the top menu level's cursor on row 0, and for the Equipment item list its remembered row and scroll. Lower levels keep their rows. Does nothing outside a menu. Read it back with `menu_stack`. Harness only. |
| `{"query":"knobs"}` | Reply: what this build can drive. |
| `{"cursor":[x,y]}` | Key-drive command, no reply. Sets the pointer position in logical window pixels, from finite numbers. It sends a synthetic `CursorMoved` event and sets the window's cursor position, which `bevy_winit` passes on to the host's OS pointer. A script that sends it holds `focus:<host>` with the hands-off cue (`scripts/focus_cue.py hold --needs 'the mouse'`). |
| `{"button":"left","down":true}` | Key-drive command, no reply. Presses one mouse button, `left`, `right` or `middle`. Send `down:true` or `up:true`, not both. Other shapes are ignored. |
| `{"wheel":[dx,dy]}` | Key-drive command, no reply. Scrolls `[dx, dy]` lines at the current pointer. Each value is finite, within +-20. Sends a `MouseWheel` event in line units. |
| `{"camera":{"pitch":0.0,"yaw":-1.57}}` | Set the chase camera in radians. `world_input` reads it back. `scripts/camera_view.py` maps reference values. |
| `{"camera_pose":{"yaw":1.5,"pitch":0.9,"distance":25}}` | Diagnostics only. Orbit the camera about the player's anchor past the rig's pitch and distance limits (radial yalms, pitch short of vertical, distance 0.1..200). Omitted fields keep their value. Collision does not apply. `{"camera_pose":{"clear":true}}` returns control. `world_input` `camera.pose_override` reads it back, null when clear. |
| `{"reset":true}` | Release all synthetic input. |

Key-drive input needs no OS focus.

## Find an entity id and index

Send `{"cmd":"entities","name":"<part of the name>"}` on the agent socket. Read `id` and `act_index` from the reply.
On key-drive, `{"query":"entities"}` lists every entity of the published scene.

## Recipes

Talk to an NPC:

```json
{"cmd":"action","target_id":17719297,"target_index":1,"kind":{"kind":"talk"}}
```

Then watch for `event_start` and `event_dialog`. The dialog holds `choices`.

Send a GM command (needs a GM account on the trial server):

```json
{"cmd":"chat","kind":0,"text":"!pos 0 0 0 230"}
{"cmd":"chat","kind":0,"text":"!exec player:setCharVar('x',1)"}
```

`!exec` runs server Lua. Own the account and clean up afterwards.
Do not type GM commands in the window. Enter can open /tell instead.

Typed chat through key-drive (survey-vt1, 2026-12-02): send `{"key":"Enter"}`, then `{"text":"..."}`, wait about 0.15 s per character, then `{"key":"Enter"}`.
The reference control port takes the same line in one command: `t_chat_send` with `{"line":"..."}`.

Select a menu option:

1. Read the `event_dialog` event. Take `event_id`, `act_index`, `event_num`, `choices`.
2. Send `end_event_choice` with `choice` set to the zero-based index in `choices`.
   The index is zero-based: on the Moozo-Koozo fee menu (8 rows) choice 7 picked the eighth row 'Let the bard decide your title.' (survey-ev2, 2026-12-02, local server).
   Send it after the dialog with `choices` arrives. For a confirm query inside a multi-step event (Affi `Pay silt?`), the answer did not reach the event like a menu key did; use key-drive Up/Down and Enter there.
   Selector local variables set by `!exec` are per session and reset on every zone change, including `!pos` that rezones. Page-only dialogs (`choices` empty) advance with the key-drive `{"key":"Enter"}`; `end_event` skips the remaining pages.
3. A server customMenu prompt arrives as the `gm_tell_prompt` event, not as a dialog. Answer it with `gm_tell_answer`: copy its `sender` and `title`, and put the label in `outcome`.
4. If it has `text_entry: true`, use `text_input`.
5. To leave: `end_event_back` for one level, `end_event` to end.

Capture a frame:

```json
{"screenshot":"/tmp/kuluu-frame.png"}
```

Send it on the key-drive connection. Wait for the file. Then inspect it.
Use Minimum graphics at 30 FPS for UI checks. See the verify skill.

Trace pointer hover:

Launch with `RUST_LOG=info,hover_trace=debug`. Each frame where the pointer state changes logs one `hover_trace` line.
The line holds the hovered entity, cursor style, window icon, and each mouse pick hit with its depth.
It also gives the Kuluu components on each hit and its ancestors.
A line pattern that repeats every few frames means a node takes the hover from the node below it.
The window must be focused: the game pointer sprite shows only then.

## Known limits

- Tab target cycling picks the nearest entity, often another player. Use `action` with an id.
- Agent `screenshot`, `particle_census`, `motion_trace` and `debug_*` commands need the window host. Prefer key-drive for capture.
- Commands sent while the agent is paused are dropped without a reply.
