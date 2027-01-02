# Trial driving notes

Read this file before you drive a Kuluu client through key-drive, or time effects in a paired trial.
These facts come from past trials. Each one costs a wasted run when you do not know it.

## Contents

- [Shared paired driver](#shared-paired-driver)
- [Preflight](#preflight)
- [Shell on the Mac hosts](#shell-on-the-mac-hosts)
- [Key-drive input](#key-drive-input)
- [GM lines and chat](#gm-lines-and-chat)
- [Capture and hover UI](#capture-and-hover-ui)
- [Launch state and persistence](#launch-state-and-persistence)
- [Timing and effects](#timing-and-effects)
- [Audio and timing protocol](#audio-and-timing-protocol)
- [Harness limits](#harness-limits)

## Shared paired driver

Use `scripts/pair_drive.py` for both clients. Do not write a driver file per worker.
It attaches to clients you launched. It never launches, stops, or leases one.
`pair_drive.py --ref-port P --agent SOCK --key-drive K key down enter` taps keys on both sides.
Other verbs: `chat`, `text`, `state`, `wait`, `capture`, `reset`, `norm`, and `script` (JSON-line steps). Run `--help` for the step fields.
It also forwards `trade`, `burst`, `windows`, `keydrive`, and `motion` to the existing tools.
Example `wait` and `script` use:

```
pair_drive.py wait 'input_mode==chat' --timeout 20 --side kuluu
printf '%s\n' '{"do":"key","keys":["down","enter"]}' '{"do":"sleep","s":1}' | pair_drive.py script -
```

### Event key schedules

An event that waits at prompts takes its timing from the key presses. Two different drivers give two different timelines.

- To run an event again, reuse its recorded schedule. Do not press Enter on a fixed interval.
- Before a new event run, write its schedule. Store it as `docs/trial-goldens/event-<id>-<zone>-keys.json`.
- Cite the schedule file in the run's record.

```
pair_drive.py --agent SOCK --key-drive K replay-keys docs/trial-goldens/event-36-ceizak-keys.json --side kuluu
```

The file has `event` (`zone`, `id`), `setup` (script steps), `start` (the chat line) and `keys` (`{t, key}`).
`t` is the time in seconds from the start send to the key send.
A key that goes out more than `--max-late` seconds late ends the replay with exit 1. Then run it again.
Other key-drive queries during the replay can delay a key, because the listener serves one peer.
Check that the event's first actor motion starts at the recorded time. A late event start moves every later prompt.

Event 36 (Ceizak Battlegrounds) has three stored reference halves:

- From 16 to 34 s, compare `17846781` with `artifacts/implement-084c-w306/run1` or `artifacts/implement-084c-w182/event30`.
  Do not use `artifacts/implement-084c-w240/run1` there. The old schedule had a key at 20.476 s that closed a message 1.24 s early in that run.
- The w306 run was not taken on a quiet host: a build ran beside it. Compare its frame counts, not wall time.
  Its trace reads held the client at 131 s and 366 s, so use w182 or w240 for `17846781` from 368 to 376 s.
- Count the first walk from the event's first frame (337 frames in all three halves), because the event start moves by up to 0.4 s.

### Slash sweeps

`pair_drive.py slash '/help' --timeout 8 --settle 1` (script step `{"do":"slash","line":"/help"}`) sends one slash line to each side and returns only the chat lines it caused.

`pair_drive.py menu-seek 'Quests' --page-key left` (script step `{"do":"menu_seek","label":"Quests"}`) seeks a root-menu row label on each side. `menu_goto` wraps inside one page of 12 rows and cannot reach page 2 (Missions, Quests, View House, Bazaar, Macros, Config). `menu_seek` reads the cursor label after every key, so the sides may start on different rows. It scans down one lap, then presses Left to change page. It stops at a deadline or on a repeated row, and the error names the reached label. It never presses Enter and refuses Shut Down and Log Out as targets. Use `kuluu_label` and `reference_label` (CLI `--kuluu-label`, `--reference-label`) when the sides name a row differently; a built-in alias table covers Bazaar, Macros, and Magic.
- It presses Escape until no menu is open (Kuluu `input_mode` world, reference state with no menu), so a stray menu does not block the chat line.
- It marks each side's `chat_log` `seq` first, sends, then polls until the seq grows and stays quiet for `settle` seconds. Reference chat state lags a send by seconds, so do not read `chat` right after `chat`.
- A side whose seq never grows within `timeout` returns `"timeout": true` and no lines. Record that, not an older line.
- Kuluu local command feedback shows only in the chat panel, which no query reads (queue item `kuluu-next-xv2f`). Take a screenshot when a row depends on it.

### Golden steps and scene state

`compare` and `golden` read state paths on both sides. `golden NAME --path P...` with the reference attached writes `docs/trial-goldens/NAME.json`. With only Kuluu attached it checks Kuluu against that file, so a landed check needs no reference.

With the reference attached, `golden NAME` writes over the file. To compare without a write, add `--check` (`"check": true` in a step).
`--check` compares each attached `--side` with the stored golden, for example `golden NAME --side ref --check`.
It never writes the golden, needs no `--path`, and exits 6 on a state difference.

When a stored observation record already holds the reference values, do not write the golden by hand.
Run `golden NAME --from-record SPEC` (or `"from_record"` in a golden step). It needs no reference.
SPEC is a JSON file:

```json
{"record": "docs/<observation>.json", "paths": [{"path": "target.id", "value": 17186878}], "tol": 0, "keys": ["tab"], "note": "start state and fixture"}
```

- `record` is a file in the repository. It must have `date`, and `reference` with `pin` and `game`.
- Each `paths` entry has `value`, and `path` or `ref` and `kuluu`. Take each value from the record.
- `loose`, `tol`, `note`, and `keys` are optional. `tol` applies to all paths.
- The golden holds `source` (record path and reference identity). `recorded_at` is the record date.
- The check does not send `keys`. Send them before the check.
- With Kuluu attached, the same command also compares Kuluu. Add `--require-match` to fail on a difference.
Beyond the base state, three scene sections have one schema on both sides (`scripts/pair_state.py` owns the adapters, and reference field names stay there):

- `entities[i]`: `id`, `name`, `model` (`race`, `look` list), `pos` (`x`,`y`,`z`), `anim`, `anim_set`. Both anim fields are null for a Kuluu entity with no render actor.
  - `model.look` holds bare model ids on both sides.
  - `pos.z` is the drawn actor height in game coordinates, positive down. It is not the server height.
    Kuluu reads it from `model_draws`, so it is null for an entity with no drawn actor.
  - `anim` is the base idle motion tag (`Animations[0]`, for example `idl`). It is not the playing motion.
  - `anim_set` lists the 10 tags: slots 0-4 are the fixed idle, sit, walk, run and chair names. Slots 5-9 are the actor's idle (three times), walk and run.
  - Engage and death do not change the table. For the drawn motion, read `drawn_motion` from the Kuluu key-drive `entities` query, or use `motion_trace.py` on both clients.
  - The key-drive `server_anim` field is the server animation byte. The reference has no such field here.
  - A Type 7 NPC has no PC look block. Its `model.look` holds one value, the model number from the word at `+0x10E` with `0x9000` removed, and `race` is null.
- `chat[i]`: `mode` (the numeric chat-log mode) and `text`, oldest first, last 50 lines.
- `config.OPTION`: a selected option value. The reference side reads options through `scripts/reference_readback.py` (code-signature checked, no addresses in `pair_state.py`) and converts raw values to Kuluu values.
  Keys: `damage_display`, `shadows`, `weapon_effect`, `area_display`, `party_icon_display`, `timer_display`, the `0x99` bits `icon_type`, `furniture_camera_collision`, `target_expressions`, `effects_0`..`effects_17` (option `0x92` bits), and `chat_filter_1`..`chat_filter_55` (0 OFF, 1 ON, 2 Hold).
  Option map: `docs/config-option-ids-static-research-20261204.md`. Rows not yet mapped read as missing.

`player.status` is the reference client's own status copy, but the last received server status on Kuluu.
During an event the reference copy can return to 0; compare `player.status_server=player.status` for the server status on both sides.
A plain `state` call to the reference holds no `status_server`; only `pair_drive.py` adds it.
In a script, `pair_drive._with_status_server(ref.state(), ref.call)` gives it. The value stays 4 until the event ends.

`i` is an index, `-1` for the last item, or `FIELD=VALUE`. Examples: `entities[name=Funguar].anim`, `chat[mode=20].text`, `chat[-1].text`.
A scene section is read only when a path names it. `state --scene` prints all three. `--tol N` (or `"tol"` in a step) lets numbers such as `pos` differ by N; a golden keeps its recorded tolerance.
Example step: `{"do":"golden","name":"funguar-hit-lines","paths":["entities[name=Funguar].name","chat[mode=20].text","chat[mode=21].text"]}`.

Status on 2026-12-05: the reference side uses the control `entities`, `chat_log` and `lua` commands. Its model, animation and config reads are unchecked live (`kuluu-next-0bcz`). A reference build with no runtime stamp reads config as missing.
Kuluu serves the key-drive queries `entities`, `chat_log` and `config` (`kuluu-next-j48h`; see the verify skill table). An older build without them fails a scene path with a drive error, not a silent mismatch.

Read the ports from `XI_CONTROL_PORT`, `FFXI_AGENT_LISTEN`, and `FFXI_KEY_DRIVE`. There is no default port.
Put scratch files under `build/<actor>/`, never in the repository root.

- One key name works on both sides. `ArrowDown`, `Return`, `subtract`, and `NumpadAdd` resolve per side.
  The reference table has no `numpad+`, because chords split on `+`. Use `add`.
  The Kuluu driver drops unknown keys silently. `pair_drive.py norm KEY` shows both spellings.
- Send GM lines to the reference with `chat_send` and the argument `line`. The control port has no `chat` or `text` argument for it.
  `reference_text.py text '!inject x'` drops the line. `!` has no scancode, and the closed chat line needs key events.
- A GM line over 115 bytes fails. The server rejected 129 bytes and took 115 (`survey-a0a0-w98`). `pair_drive.py chat` refuses longer lines on every route, including `--route type`.
  The 124-character failure under GM lines and chat is the same limit. Use the `text` verb for long text in an open field.
- Reference Trade route (`survey-a0a0-w33`, `kuluu-next-f6s0.27.22`):
  target the NPC by control index, tap numpad minus for Commands, and pick row 8 (Trade).
  Press Enter twice, Down to the item, Enter, then Right 4 times to OK with 0.4 s gaps, and Enter.
  The menu cursor remembers its last row. Check a screenshot. `pair_drive.py trade` forwards to `reference_trade.py`.
- Pass `--reference-root build/reference-november` to `run-reference.py` and `motion_trace.py reference` on the MacBook.
  Several workers needed it for the November build.
  The mini lacks that root; see [Kuluu hosts](../../../../docs/hosts.md).
- A capture within 0.3 s of a GM inject shows the previous fixture. `pair_drive.py capture` waits 0.6 s after its last send.
- `capture_windows.py` can give dark Kuluu frames. `pair_drive.py capture` takes Kuluu frames from key-drive screenshots
  and retries a dark, flat, or stale frame. A stale frame equals the previous capture when you expect a change.
  Key-drive frames run at 5 to 12 fps, so they cannot resolve shorter transitions.

## Preflight

Run `pair_drive.py --ref-port P --key-drive K preflight` before the first paired step.
It prints one line per field with the reference and Kuluu values. It exits 6 when a field differs.
Fields: zone, camera focal, Vana'diel hour, weekday, Effects word (reference option 0x92), and the anon flag.
`--time-tol` sets the hour gap in Vana'diel hours (default 0.1). `--focal-tol` sets the focal gap (default 1).
A field that a side cannot report prints `unavailable`. It fails only with `--strict`.
The reference cannot report the weekday or the anon flag. Read those two there by hand: `!time` and the nameplate colour.
Kuluu reports the weekday from `clock_hold`, the anon flag from `entities`, and the Effects word from `config`.
Fix a difference before you judge any Kuluu defect. A focal of 242 against 350 scales effects by 1.45.
The reference restores each character's saved zoom (`USER/<hex charid>/cnf.dat` offset 0xF4 in the shared install).
A `run-client.py` launch starts Kuluu at 350. Add `--match-focal` to set the Kuluu zoom to the reference focal first.
Key-drive `{"camera":{"focal":F}}` sets it directly. Evidence: `docs/zone-in-focal-rule-observations-20261222.json`.

Change server time only with `scripts/vana_step.py`. Do not type `!addtime` yourself.
A large forward jump, or any backward one, drops every logged-in session.

```sh
python3 scripts/vana_step.py --at 17:00 --agent SOCK --key-drive K --ref-port P   # next dusk
python3 scripts/vana_step.py --offset 2400 --ref-port P                           # an offset from vana_time.py
python3 scripts/vana_step.py --status --ref-port P                                # offset in force
```

- It sends forward jumps of at most 40 s, 4 s apart, and refuses a backward move. A Vana'diel day takes about 7 minutes.
- It refuses shared `xi-trial`. Use your own local or lock server, and a sending character with GM level 5.
- The reference applies the offset only at zone-in. Zone both clients afterwards.
- A running Kuluu client can ignore it until a fresh launch. Read the hour with `preflight` afterwards.
- Two local servers keep separate offsets. Compare weekdays, because the weekday changes the sun tint.

## Shell on the Mac hosts

- macOS has no `timeout` binary. Use `scripts/wait_for.py --timeout SECONDS` or a socket timeout in Python.
- zsh stops with `no matches found` on an unquoted glob such as `--include=*.rs`. Quote every glob.
- zsh does not word-split an unquoted variable. Use an array, a function, or `${=var}`. Two workers lost a step to this.
- `numpy` can be missing, and the miniconda path can be absent. Check `python3 -c 'import numpy'` first.
  Only `motion_pair.py` needs it. `pair_drive.py` and the capture scripts use the standard library.

## Key-drive input

- The two clients start at different Keyboard Sizes. A fresh reference `USER` folder starts at Compact 2; `run-client.py` seeds Full.
  Before a mouse or keyboard trial, set both to the size that the row names. `pair_drive.py preflight` prints the reference size.
- The baseline keyboard is the reference Full layout (since `7ab6bc47`). `run-client.py` seeds `keybinds.json` with `{"preset":"Standard"}` in its private minimal-ui settings directory (`--keyboard none` opts out). A `--graphics-profile saved` launch uses the real HOME and gets no seeded file. Walk with `numpad8`, `numpad2`, `numpad4`, `numpad6`, not W/A/S/D.
  A character that does not move on W in a baseline trial is expected, not a regression.
- With the default launchers Kuluu has the Full layout and the reference Compact 2. Only the keypad walk keys work in both: use `numpad8`, not `w`.
  Auto-run is `numpad7` in Kuluu and `r` in the reference. In Kuluu it starts only while a movement key is held; the reference is not checked.
- Reach Config in the Kuluu Commands menu (checked 2026-12-13, impl-cc-w-c). Enter with a target near you runs a check, not the menu: use `numpad -` (`key --hold 0.08 subtract`) to open it.
  `key left` pages to Commands 2/2 (`minus` did not page on 2026-12-20). `menu-goto Config` homes the cursor to page 1 and then fails; run `menu-goto --no-reset Config` after paging. `menu-seek` pages with Left and does not fit this menu.
  Chat Filters list rows have no label text in `menu_stack`, so `menu-goto` cannot find them. Enter opens the page at the last row it held; count with Up and Down, and read the row from a screenshot.
  A row value reaches `config` only after you leave the page with Escape.
- Key names are exact. Use `-` or `NumpadSubtract` for the menu key, `Up`/`Down`/`Left`/`Right` for arrows, and `NumpadAdd` for Select active window (compact preset).
  `Minus`, `ArrowRight`, and `ArrowLeft` are not resolved. The driver drops unknown names without an error.
- Hold a key on ONE key-drive connection: down, sleep, up, then close. The listener releases held keys when a connection closes.
  The `nat.py` template opens a new connection per request, so `{"key":X,"down":true}` holds may not persist.
  A stale held key can keep moving the character. Send `{"reset":true}` before any stationary check.
- `FFXI_AGENT_LISTEN` needs a short socket path. Unix socket names are limited to about 104 bytes, and the scratchpad path is too long.
- The `{"cursor":[x,y]}` input reaches bevy_ui focus with `KULUU_WINDOW_HIDDEN=1`. `RelativeCursorPosition` over the chat log works.
  A wheel over the chat log scrolls 0.12 rows per unit (`kuluu-next-7m8.9.22`).
  The enhanced hover card (`HoveredEntity` from 3D picking) did not appear under the key-drive cursor. Picking over world meshes may need more input (`kuluu-next-erhs`).

## GM lines and chat

- The reference chat log can return one line up to three times. Drop repeats before you count lines or press a key for each line.
- After a plain `!zone`, both characters stand on one point, so each is a target candidate for the other.
- `scripts/vana_time.py now` ignores an `!addtime` offset. Read the hour from the client, for example from the key-drive `sun_screen` query.
- A merit ability such as Saber Dance needs a `char_merit` row and then a zone change.
- Send GM `!` commands to Kuluu with the agent `chat` action. Typed `!` text acts as hotkeys and can toggle `/heal`.
- The survey harness `type` action (`both.py --type`) works only for text that opens the chat line itself, such as `/` commands.
  For `!` text the letters are dropped. The trailing Enter then acts on the world: it acquires a target, opens the action menu, or starts a tell.
- Key-drive can type a `!` line when you open the chat line first. Tap `{"key":"/"}`, tap Backspace to delete the slash,
  send `{"text":"!addeffect 40 10 120"}`, then Enter. The line also echoes in Say.
- The reference control port `chat` action does not trigger every typed command. `/trade` did nothing through it but works as key events.
  Before you score a reference command as "no effect", retype it through key events and confirm `chat_input` in state.
  Key events need a leading space to open the chat line (survey `rtext.py` with `RTEXT_KEYS=1`).
- The `chat` action asserts when the command JSON is too long (a 124-character text failed). Use `type` for long text.
  The `type` action takes about 0.05 s per character.

## Capture and hover UI

- A key-drive `{"screenshot"}` request clears bevy picking's `HoverMap` for one frame. Hover-only UI, such as the entity hover card and tooltips, is hidden in single screenshots.
  Capture hover UI with `KULUU_FRAME_CAPTURE_DIR` frame sequences (warmup and frames env vars; raw RGBA plus JSON).
- The chat log idle-hides one row per 5.1 s. Older lines can be gone before a capture. A missing line is not a lost message.
- A Kuluu window capture can be blank. Use `scripts/capture_keydrive.py`.
- Per-request key-drive screenshots hold the key-drive listener, so key-drive queries fail during them.
- A `capture_burst` takes at most 3600 frames (120 s at 30 FPS). When the client writes slower than the requested rate, the burst runs longer.
  `timestamps.json` then has `summary.held_frames` above 0 and larger gaps. A burst that stalls for 10 s ends with the reason in `abandoned`.
- `capture_keydrive.py --burst` prints PASS only when all of these are true:
  - All requested frames are written, and the sampled frames are not blank.
    Exit 3 means that they are: `blank frames` (all zero) or `flat frames` (one colour, such as white from a covered window).
  - The achieved rate is 29.5 FPS or more.
  - The largest gap is 100 ms or less. This is the limit that `reel.py` uses for video.
  - At most 10% of the gaps are over 1.5 frame periods (at least 50 ms). A clean 30 FPS burst has about 7% over 50 ms.
- A gap is the time between two capture requests in `timestamps.json`.
- PASS does not test for new pictures. `reel.py` also does that before it files a take as video.
- For a 2 to 4 s cast, use `pair_drive.py cast` (`scripts/cast_capture.py`). It records the reference with ScreenCaptureKit and Kuluu with one `capture_burst` request.
  It then sends the reference `chat_send` line and the Kuluu agent `cast_magic` together and writes stamped frame pairs to `cast_capture.json`. Run `--help` for the fields. Live 2026-12-09 (survey-131d-w544): 20 fps Kuluu and 15 to 24 fps reference frames, both fresh. Leave out `--kuluu-pid`: it raises the Kuluu window and takes the user's focus. Only a client built before c9975ab79 needs it. Use `--window 7` for a 2.5 s blue spell. A self cast uses the entity `act_index` (1024 for the first PC), not `id & 0xff`.
- `--focus` launches and `pointer_window.py` raise, move, or grab steps hold the `focus:<host>` lease and show the hands-off cue. `capture_keydrive.py --burst` holds the lease silently.
  A `pair_drive.py` step that calls one of them waits when another pair holds the lease. Do not wrap key-drive `screenshot` or `key` steps; they need no focus.
  See [Focus lease and hands-off cue](../SKILL.md#focus-lease-and-hands-off-cue).

## Launch state and persistence

- PlayOnline sign-in trials: `python3 scripts/pol_fake_service.py serve --help`. It answers Kuluu's PlayOnline requests on loopback, logs them, and writes a launch script that blocks each other network peer.
  Never use a real PlayOnline account in a trial.
- `scripts/run-client.py` with the default `minimal-ui` graphics profile creates a fresh temporary `HOME` and XDG dirs per launch (`prepare_graphics_profile`).
  `client-options.json` and other config stores do not persist between launches.
  A check that reloads options after a process restart needs `--graphics-profile saved` with `HOME` set to your own directory under `build/<actor>/`.
  One process with in-app `/logout` and character switching also serves.
- `--graphics-profile saved` never writes the player's settings. With the account's own `HOME` it copies the settings files into a fresh private home for each launch.
  It leaves out `launcher.json` and the install directories. With any other `HOME` it uses that directory as it is.

## Timing and effects

- Compare stochastic timings (particle tails, effect ends) as distributions, not against one reference interval.
  Measured spread (`kuluu-next-f6s0.38.2.3`): Pie tail sd 0.058 s, Potion sd 0.118 s over 7 trials. A single-trial 0.2 s rule fails between reference trials.
- Working rule, pending user confirmation:
  - Run at least 4 Kuluu trials at 27 fps or more.
  - The Kuluu mean stays within 0.2 s of the reference mean.
  - Each Kuluu trial stays within the reference range widened by 0.2 s.
  - Use one detector for both clients (`artifacts/item-clock-c7a1/ref-spread/tools/reftail.py`).
- A `sendall` receipt and a fixed 2.5 s wait do not show that a local trial effect is active.
  On binary `164f1719` (2026-11-15), `validStatusIconsUpdated` plus authoritative relay projection took 4.37 to 5.86 s.
  Before movement, wait for all of these:
  - a fresh complete-row event boundary;
  - matching owned actor and effect publication;
  - `liveInZone` context;
  - relay status.

  Abort on `onDisconnected`. Serial retry `movement-dd85/nat2` matched all 5 manual locks. Run `nat1` pressed keys before effect receipt and is not acceptance.
- Reference and Kuluu runs a few minutes apart differ by about 25x in Vana'diel time (153 s real is 1 h 04 min).
  Do not compare lighting or shadows across them.

## Audio and timing protocol

### What each audio claim needs

The sound event log records what a client asked its audio system to play. It does not record what a speaker plays.

The reference log writes `open se*.spw` only at the first load of that sound in a session. A later play has a hash only.
Map each hash to the id of the open before its first play. A count of `open` lines misses each repeated sound.

The log is enough for these claims:

- A sound or music file starts, or does not start.
- The order, count and time of starts, against one action or event.
- The volume or pan value that a client sets, where the log prints it.

Recorded audio is needed for these claims:

- Loudness or mix as heard.
- The output shape of a fade or of distance attenuation.
- Pitch, loop seam, cut-off and distortion.

### Recorded audio output

1. Record with `capture_windows.py --audio` (with window targets, or alone for audio only) or `scripts/record_audio.py --out DIR --seconds S`.
2. Both use ScreenCaptureKit and write PCM16 stereo 48 kHz WAV plus per-buffer timestamps. `capture_windows.py` writes `<out>/audio/audio.wav` and `<out>/audio/timestamps.json`; `record_audio.py` writes them in `DIR` and a `recording.json` summary. `record_audio.py --analyze DIR` reprints the level, gap and event summary.
3. Buffer `t_mono` is the presentation time on the same host-uptime clock as frame `t_mono`, so a sample offset maps to a wall time.
4. The recording is the host output mix (all apps), not one client. Attribute each sound with its client's sound event log, or mute the other client to isolate one.
5. The reference output reaches the device about 0.2 to 0.3 s after its log `play` line; Kuluu output follows its `sfx requested` line within about 0.05 s. Record the offset in the trial, not as a client defect.
6. Leave a claim of the second kind above unverified when no recording covers it, and say why.

### Sound event log

1. Launch both clients with `--timing`.
2. Reference: use the instrumented silent root and `FFXI_SOUND_LOG=1`. See [recomp notes](../../reference-client/references/recomp-notes.md).
3. Kuluu: pass `--sound --master-volume 0.001` with `RUST_LOG=info,audio=info`. Every voice then starts, and you hear nothing.
4. Send each client's log to its own file.
5. Run `pair_drive.py` `audio` steps: `calibrate`, health cue, `start`, action, `end`, health cue, `verify`. Its `--help` gives the fields.
6. A missing health cue voids the window. It does not show that the action is silent.
7. Normalize a log with `scripts/audio-event-log.py`.

Do not compare buffer hashes across sessions as sound identities. Name a sound from the file open record.

### Frame timing

1. Launch both clients with `--timing`. Hold the host quiet with `host_capacity.py quiet`.
2. Record with `capture_windows.py`, `burst_capture.py` or `cast_capture.py`. Use `capture_keydrive.py --burst` for Kuluu frames. Add `--audio` to `capture_windows.py` to record the host audio mix beside the frames on the same clock.
3. Read the achieved fps and the largest gap first. Discard a stale or blank capture.
4. Take times from the frame stamps, never from a frame count times a nominal period.
5. State the error of each interval. One frame at each end is 67 ms in total at 30 FPS; at a lower achieved rate use the adjacent frame gaps.
6. To place a sound log record against a frame, compare its `timestamp_ms` with the frame's `t_wall`, which is the receive time.
7. A `pair_drive.py` `key` step result carries `sent_mono` per side on the host uptime clock, the same clock as frame `t_mono`.

| Claim | Start mark | End mark |
| --- | --- | --- |
| Animation length | First frame where the pose changes | First frame back at rest, or the loop's repeat of the start pose |
| Cursor repeat | Hold one direction key. First cursor move | Each later cursor move; report first delay and repeat interval apart |
| Cast bar | First frame with the bar | First frame without it |
| Input latency | `sent_mono` of the key step | First changed frame |

- Before a cursor-repeat run, check that a held key repeats on both clients.
- A held direction key moves the cursor once at the key down, again after an initial repeat delay, then at the repeat interval. Report all three from `sent_mono` and the frame stamps.
- The reference harness cannot resolve a transition shorter than about 0.4 s after a key press. See [Harness limits](#harness-limits).
- For stochastic timings, use the distribution rule in [Timing and effects](#timing-and-effects).

## Harness limits

- The reference harness delivers its first burst frame about 0.4 s after a key press. It cannot resolve shorter transitions.
- Hold a mob with `!synmob hold`, `!synpin <mobId>`, or `pair_drive.py hold-mob`. By hand, apply the pin after the spawn, because the spawn restores the saved mob mods and starts a roam path.
  The pin is `NO_MOVE 1`, `ROAM_DISTANCE 0`, `m:clearPath()`, then `m:setPos(...)`. Add `NO_DESPAWN 1` for a mob placed away from its spawn point. Send the pin again after a respawn.
- Key-drive answers every line: a query with its reading, any other request with `{"ack":true}` or `{"ack":false,"error":...}`. A reader skips acks (`scripts/key_drive_reply.py`).
  One connection is served at a time. A second one that waits 3 s gets `{"ack":false,"error":"busy: ..."}` and is closed.
