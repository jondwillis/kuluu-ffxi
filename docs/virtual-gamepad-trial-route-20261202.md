# Virtual gamepad trial route and stick camera rules (2026-12-02)

## Provenance

- Actor: `survey-e1c4-zc`. Host: Mac mini. Date: 2026-12-02.
- Reference pin: `xi-on-anything` `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game build `30261102_0`.
- Kuluu source: `main` at `b83ab401`.
- Method: static reading only. No client was launched. No trial account was used.
- Recomp addresses are build-specific provenance. Do not move them into Kuluu code.
- Scope: census gap 467 (`kuluu-next-lg9.5`), census gap 514 (`kuluu-next-6fme`, `6fme.1`), and the gamepad scenario of `docs/groundtargetst-research-20261202.md`.
- Blocker: the trial Mac mini has no physical gamepad.

Provenance tags used below:

- `[R:path:line]` is reference host source at the pin.
- `[G:0xADDR]` is generated recomp code or DLL data at the pin. Static reading only.
- `[K:path:line]` is Kuluu source at `b83ab401`.
- `[D:doc]` and `[B:id]` are earlier repository evidence and Beads.

## 1. Recommended route

Use a virtual SDL gamepad in the reference and the existing key-drive gamepad seam in Kuluu.
Do not install a macOS virtual HID driver.

### 1a. Reference: env-gated SDL virtual joystick

Facts at the pin:

- Vendored SDL is 3.4.16 and builds the virtual joystick driver: `SDL_JOYSTICK_VIRTUAL 1` [R:third_party/sdl3/gen/include-config-release/build_config/SDL_build_config.h:318].
- The host opens any pad on `SDL_EVENT_GAMEPAD_ADDED` [R:runtime/portable/input.c `input_sdl_event`]. A virtual pad sends this event too.
- `XI_GetState` builds XInput state from SDL through `input_xpad` [R:runtime/portable/dinput.c:826].
- `XI_SetState` forwards motor values to `input_rumble(user, low, high)` [R:runtime/portable/dinput.c ~870].
- `input_rumble` calls `SDL_RumbleGamepad(p, low, high, (low||high)?0xFFFFFFFF:0)` [R:runtime/portable/input.c:424-429]. It is the single rumble chokepoint.
- `XI_Enable` is a no-op that returns 1 [R:runtime/portable/dinput.c]. The game's XInputEnable focus gate has no effect on the host.
- DirectInput force-feedback effects are accepted and do nothing [R:runtime/portable/dinput.c].
- The control port has no gamepad command at the pin. Commands are `state`, `chat_send`, `chat_log`, `chat_input`, `keys`, `key`, `release_keys`, `capture`, `entities`, `target`, `wait`, `lua` [R:host/addons/lua/control.lua].
- `xi.input` offers `bind`, `unbind`, `key_down`, `code`, `inject`. All are keyboard only [R:host/addons/lua_xi.c].
- The harness `xpad` command is buttons only and offline [R:host/addons/harness.c]. `tools/xi_mcp.py` has no gamepad tool.
- `_SDL_AttachVirtualJoystick`, `_SDL_OpenJoystick` and `_SDL_SetJoystickVirtualAxis` are exported from `build/host64` and the app binary (`dyld_info -exports`, 2026-12-02).

Earlier work:

- A patched build `build/reference-vpad-p3ap` existed. Branch `codex/virtual-gamepad-lg9-13`, commits `390ffb9`, `1280348`, and local `1651a8a` (`FFXI_RUMBLELOG`) [D:docs/reference-controller-trial-registry.md].
- With that adapter and `--controller-trial-seed`, the left stick moved the actor (Nat11, 2026-11-15) [D:docs/reference-controller-trial-registry.md].
- With the seed, both right-stick axes turned the camera. Without the seed, nothing moved [D:docs/reference-input-pad-consumption.json].
- The `p3ap` smoke read `right_x` as 0 and saw only zero-value rumble lines [B:kuluu-next-p3ap].
- The three commits are not in this host's submodule object store. No matching branch is on `origin` (read-only `git ls-remote`). No `reference-vpad-p3ap` build directory exists under `/Volumes/Kuluu/src/*`. They may survive on the MacBook. This is not verified.

Root cause of the `right_x = 0` smoke (static):

- `SDL_PrivateJoystickShouldIgnoreEvent` drops increasing axis values when windows exist and none has keyboard focus [R:third_party/sdl3/src/joystick/SDL_joystick.c:2306].
- `scripts/run-reference.py` launches without focus by default (`NO_FOCUS_HINTS`; `--focus` opts in).
- Fix: launch with `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1`. This keeps focus with the operator.

Smallest patch for upstream review (outline, three files, all gated by `FFXI_VPAD=1`):

1. `runtime/portable/input.c`
   - Add `input_vpad_attach()`, `input_vpad_axis(axis, int16)`, `input_vpad_button(btn, down)`, `input_vpad_detach()`.
   - Attach with `SDL_VirtualJoystickDesc{ .type = SDL_JOYSTICK_TYPE_GAMEPAD, .naxes = SDL_GAMEPAD_AXIS_COUNT, .nbuttons = SDL_GAMEPAD_BUTTON_COUNT, .Rumble = vpad_rumble }`. SDL then gives it a standard gamepad mapping.
   - In `input_rumble`, when `FFXI_RUMBLELOG` is set, append `<monotonic ns> <pad index> <low> <high>` to a bounded ring and the log file. Log here, not only in the desc `Rumble` callback.
   - Reason: `SDL_RumbleJoystick` skips unchanged values and resends every `SDL_RUMBLE_RESEND_MS` (2000 ms) [R:SDL_joystick.c:2044]. The callback sees changes and resends, not every game call. `input_rumble` sees every `XI_SetState`.
   - Keep `vpad_rumble` as a second witness. It returns 0 and records the delivered pair.
2. `host/addons/lua_xi.c`
   - Expose typed `xi.input.gamepad_attach`, `gamepad_axis`, `gamepad_button`, `gamepad_state`, `gamepad_detach`, `gamepad_rumble_log(since_ns)`.
   - Validate axis names, button names and int16 ranges in C.
3. `host/addons/lua/control.lua`
   - Add commands `gamepad_attach`, `gamepad_axis`, `gamepad_button`, `gamepad_state`, `gamepad_detach`, `gamepad_rumble`.
   - Detach the device on control-connection EOF, so a crashed driver leaves no held stick.
   - Add matching tools to `tools/xi_mcp.py` only if MCP trials need them.

Threading:

- SDL events are pumped on the main window thread [R:runtime/portable/user32.c `pump()`].
- Control commands run on the addon thread. Set virtual axes under SDL's joystick lock; SDL's setters already take it.
- `input_rumble` runs on the game thread. Use a lock-free ring or a mutex for the log.

Launch recipe for a trial (no code change in Kuluu):

```
FFXI_VPAD=1 FFXI_RUMBLELOG=<evidence dir>/rumble.log SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1 \
python3 scripts/run-reference.py ... --controller-trial-seed [--padmode-force-feedback 1]
```

- `--controller-trial-seed` writes `padsin000` and `padmode000 = 1,1,0,0,0,1` [D:docs/reference-controller-trial-registry.md].
- Record the seed, the env and the patch commit with the evidence.

Zero-patch fallback (lower confidence):

- Use the `lua` control command with LuaJIT `ffi.C` to call the exported SDL symbols. jw's earlier probe did this [B:kuluu-next-lg9.5].
- Risks: a Lua `Rumble` callback would run on the game thread inside the Lua state. Do not register one. Readback is not typed. The skill asks for typed commands [R:.agents/skills/reference-client/SKILL.md:224-257].
- Rumble without a patch: poll guest `0x10456de0`. It holds the last motor value divided by 4 [D:docs/controller-vibration-research-20261202.md].

Alternative: copy commits `390ffb9`, `1280348`, `1651a8a` from the MacBook if they exist there. Then add the background-events env and the `input_rumble` log line.

### 1a'. Rebuilt patch (2026-12-02, `survey-f8a8-w12`, `kuluu-next-feel`)

The section 1a patch now exists and was smoke-tested on the Mac mini.

- Patch: `scripts/reference-patches/virtual-gamepad.patch`, sha256 `03688a50ac4a2a634b1e05bed78e14f0df04514712b0f9ae9e9d743628adbd64`. It applies to the pin.
- Clone: `/Volumes/Kuluu/src/xi-ref-vpad`, branch `kuluu/virtual-gamepad-20261202`, commit `e6a08e3`. The pin is unchanged.
- App executable sha256: `2f2139e713ed0a6a6505b73d5ba7e6249cc852a46d23e1110572fe659413abe2`. It also carries `quit-source-log.patch`.
- Protocol: `docs/control-gamepad.md` in the clone. Test: `tests/control_gamepad_test.lua`.
- Launch: `scripts/run-reference.py --reference-root /Volumes/Kuluu/src/xi-ref-vpad --virtual-gamepad --controller-trial-seed [--rumble-log <file>]`.
- The launcher checks the marker `XI virtual gamepad`. It sets `FFXI_VPAD=1` and `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1`.

Smoke (account `sv3ref1114`, Surveythrr, La Theine Plateau, window unfocused):

- `gamepad_state` before attach failed with `must attach first`. Attach returned SDL id 3.
- Readback showed `left_y` -32768, `right_x` 32767, `right_z` 19999 and `left_trigger` down. The background hint fixes the `p3ap` `right_x = 0` readback.
- `left_y` -32768 for 2.5 s moved the actor from x 480, y 235 to x 487.6, y 236.5.
- `left_trigger` (shoulder) opened menu `mcr2pall`. Escape closed it.
- Out-of-range values and unknown names failed with a message.
- The rumble log recorded zero-value calls about every 100 ms. No nonzero motor value was seen in this scenario.
- Control EOF and `gamepad_detach` both removed the pad. State then failed with `must attach first`.

This is host device evidence. Default mappings and confirm/cancel swapping still need paired gameplay trials.

### 1b. Kuluu: key-drive gamepad seam

- Backend: Bevy 0.20 `default_platform` uses `bevy_gilrs` and `gilrs` (Cargo.lock). Kuluu does not use SDL.
- Seam: `FFXI_KEY_DRIVE` JSON lines `{"gamepad":{"connection":"connect"}}`, `{"gamepad":{"axis":"right_x","value":v}}`, `{"gamepad":{"button":"south","value":1}}`, `{"reset":true}` [K:kuluu/src/view_native/key_drive.rs].
- `input_injection.rs` writes `GamepadConnectionEvent` and `RawGamepadEvent`, the layer `bevy_gilrs` writes. It flips Y to Bevy's up-positive convention. Axis values follow SDL orientation on the wire [K:kuluu/src/view_native/key_drive/input_injection.rs].
- Camera readback: `{"query":"world_input"}` [K:kuluu/src/view_native/key_drive.rs].
- Rumble readback gap: `GamepadRumbleRequest` [K:kuluu-render/src/rumble.rs] goes to gilrs. Gilrs ignores the synthetic pad entity. Add the bounded rumble tap in `kuluu-next-wuti`. Do not edit the seam in this survey.

### 1c. macOS virtual HID device: not recommended

- A virtual HID pad would reach both gilrs and SDL with no client change.
- Routes: Karabiner DriverKit VirtualHIDDevice, or `IOHIDUserDeviceCreate`.
- DriverKit needs a system extension install and user approval in System Settings. That changes the shared trial host.
- `IOHIDUserDevice` needs the `com.apple.developer.hid.virtual.device` entitlement on a signed binary. Unsigned tools are refused on current macOS.
- Neither route is rootless and risk-free. Both add a host-level device that other sessions see. Use 1a and 1b instead.

## 2. Reference stick camera rules (static)

### Pad poll and conversion

- The pad poll is `f_10005a40` (`0x10005a40`-`0x10007830`) [G:0x10005a40].
- Field 5 of `padmode000` (`0x10456de7`) gates a focus call through `0x10008f00`, likely XInputEnable [G:0x10006c95]. The host makes this a no-op.
- `XInputGetState` is reached at `0x10008ea0` [G:0x10008ea0].
- Each thumb axis becomes `v = trunc(raw * 127 / 32768)` [G:0x10006f45-0x10006fbc]. Range is -127..126.
- A 12-entry selector table (`0x104575f8`-`0x10457658`, values -5..5, negative means negated) routes axes to slots [G:0x10006fc8]. It is likely built from `padsin000`.
- Buttons mapped to codes `0x11`-`0x18` force a slot to ±127 and override the stick [G:table 0x10350930].
- Stick-mode word `0x10456dee`: 2 routes the left stick to camera slots, 1 to the third slot pair. Button bits `0x2000000`, `0x4000000` do the same while held [G:0x10005a40].

### Dead zone and deflection

- Each axis with `|v| < 42` becomes 0 [G:0x10007152-0x10007198].
- The dead zone is per axis (axial). There is no renormalization past the threshold.
- Camera bytes are stored as `v + 0x80` at pad object `+0x250` (X, axis 6) and `+0x251` (Y, axis 7) [G:0x10007152].
- Axis reads return `(byte - 0x80) / 128` [G:0x10122100, 0x10122130].
- The axis query returns the larger-magnitude value of the pad source and the key source [G:0x10124e00].
- Effective deflection starts at 42/128 ≈ 0.33. Maximum is 126/128 positive and 127/128 negative.

### Third person (`f_1001ee60`)

- The stick is ignored while the ground-target point is active (`0x1015a070()` and `[0x10579924]+0x22`) [G:0x1001ee60]. The stick then moves the point.
- Option 139 (`0x8b`, X) negates stick X. Option 140 (`0x8c`, Y) negates stick Y [G:0x1001ee60].
- Keys and stick do not sum. Key camera values count only when both stick axes are 0 [G:0x1025f730, 0x1025f7a0]. Under one actor flag (`vt+0x330`) a nonzero key yaw replaces stick X with `-keyyaw`. Option 139 is not applied to that key value in this function.
- Yaw step = `ticks * X * 0.027924445` rad. Ticks come from `0x10014cf0` [G:0x1032b3ec].
- When `vt+0x330` is false, the yaw step is also scaled by `6.0 / max(distance, 0.01)` [G:0x1032b3e8, 0x1032aa18].
- Eye-height step = `ticks * Y * 0.10666667` added to the eye Y [G:0x1032b3e4].
- Both steps are zeroed when `vt+0x330` is set and `[0x10457f2c] > 0` [G:0x1001ee60].
- Any nonzero step sets timer `[0x10457f24] = 10`. Frame ticks decrement it. It is likely an auto-follow hold [G:0x1001ee60].
- Full deflection at 60 ticks/s gives about 96°/s (`0.0279 * 60` rad/s).

### First person (`f_10020ba0`)

- The same ground-target gate applies [G:0x10020ba0].
- Option 141 (`0x8d`) negates X. Option 142 (`0x8e`) negates Y [G:0x10020ba0].
- Stick position sets offset targets: yaw `X * 1.8849001`, pitch `Y * 1.4136750` [G:0x1032b3f4, 0x1032b3f8].
- Each offset eases per frame, with no tick scaling: `off += (target - off) * 0.25` [G:0x1032ace4].
- View yaw = base yaw + offset, wrapped to ±π. The view returns when the stick is released.

### `padmode000` fields

- Seed value `1,1,0,0,0,1` [R:ffxi.reg].
- Field 1: pad enable (`0x10456de4`). Field 2: force feedback (`0x10456de9`). Field 5: background enable (`0x10456de7`). Field 6: XInput (`0x10456de8`) [D:docs/controller-vibration-research-20261202.md; G:0x10006c95].
- Fields 3 and 4 were not resolved here.

## 3. Kuluu comparison (source only)

| Rule | Reference [G] | Kuluu [K] | Assessment |
|---|---|---|---|
| Dead zone | Axial, `|v|<42` of 127 (≈0.33), no renormalization | Radial 0.20, renormalized `((mag-dz)/(1-dz)).min(1)` [kuluu-render/src/keybinds/pad.rs] | Different |
| Quantization | 1/128 steps | Float | Inside tolerance (presentation) |
| Keys with stick | Key value used only when stick is 0, or replaces X | Summed: `key_yaw + pad_cam_signed.x` [kuluu/src/view_native/input.rs:1487] | Different |
| Third-person X/Y options | Options 139/140 negate stick | `CameraAxes.third_person_x/y` signs [input.rs:1455] | Likely same; unobserved |
| First-person X/Y options | Options 141/142 negate stick | `CameraAxes.first_person_x/y` signs [input.rs:1460-1472] | Likely same; unobserved |
| Orbit rate | 0.0279 rad/tick, `6/max(d,0.01)` | `camera_orbit_yaw_rate_rad_per_sec` with the same constants [kuluu-render/src/mouse.rs] | Same law; unobserved |
| Eye-height rate | 0.10666667/tick | `CAMERA_EYE_RISE_YALMS_PER_SEC = 0.10666667*60` [mouse.rs] | Same law; unobserved |
| First-person model | Offset targets 1.8849/1.41368, ease 0.25 per frame | `GLANCE_LIMIT (1.8849, 1.413675)`, ease 0.25 per `STEP = 1/30` [kuluu-render/src/first_person_aim.rs] | Same law; frame rate of the ease unverified |
| Ground-target gate | Stick drives the point, not the camera | No ground-target point consumer of `PadStickIntent` found | Undecided; owned by groundtargetst research |
| Extra Y invert | None | `PadBindings::invert_camera_y` (default false) [gamepad_input.rs:309] | Kuluu addition |
| 10-tick hold | `[0x10457f24] = 10` on any step | Not found | Undecided |
| Rumble readback | `XI_SetState` → `input_rumble` | No tap for synthetic pads [rumble.rs] | Harness gap (`kuluu-next-wuti`) |

Notes:

- First person adds a Kuluu `LOOK_RETAIN = 0.765625` point smoothing after the glance ease [first_person_aim.rs]. Check it against the reference in the same trial.
- Kuluu keeps the stick live under lock-on and in pickers, where camera keys are muted [input.rs]. The reference rule for these states was not resolved.

## 4. Suggested scorecard rows

These rows are proposals. Do not edit `docs/parity-scorecard.json` from this survey.

| Scenario | Status | Reason class | Intent |
|---|---|---|---|
| Right stick dead zone: small deflection (0.25) turns the camera | different | needs-fix | — |
| Right stick dead zone shape: diagonal at 0.30 per axis | different | needs-fix | — |
| Camera keys held with right stick deflected | different | needs-fix | — |
| Third person, Mouse/Cam X Normal vs Inverted, right stick X | unverified | undecided | — |
| Third person, Mouse/Cam Y Normal vs Inverted, right stick Y | unverified | undecided | — |
| First person, X and Y Normal vs Inverted, right stick | unverified | undecided | — |
| Full-deflection orbit rate at chase distance 6 and near distance | unverified | undecided | — |
| First-person glance limit and return on release | unverified | undecided | — |
| Right stick while ground-target point is active | unverified | undecided | — |
| Pad option `invert_camera_y` | different | intentional | port-addition (outside baseline) |
| Camera auto-follow hold after a stick step | unverified | undecided | — |
| Vibration envelope on a hit (census gap 514) | unverified | undecided | — |

"Unverified" means the row stays open until a paired trial. Source agreement does not match a row.

## 5. Open questions

1. Resolved: section 1a' recreates the patch. The MacBook commits are no longer needed.
2. Does the game gate pad input on window focus beyond XInputEnable? Test with `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1` and no focus.
3. How does `padsin000` become the selector table at `0x104575f8`?
4. What are actor flags `vt+0x330` and `vt+0x340`? Candidates: free-run follow and first person.
5. What do the other consumers of axes 6/7 do? `0x1024f340`, `0x1024f450`, `0x1024fd90`, `0x100a6240`, group `0x42` at `0x101d6360`.
6. What sets stick mode `0x10456dee` and the slot-zero flags `0x10456deb`, `0x10456dec`?
7. What is the reference frame rate during trials? The first-person ease is per frame, so the rate changes the response.
8. Does the reference stick turn the camera under lock-on and in pickers?
9. Kuluu applies `CameraAxes` signs to keys and stick. The reference applies option 139 to the stick only in one key path. A paired trial must check the key sign under X Inverted.

## 6. Next tasks

1. Done: section 1a'.
2. Land the Kuluu rumble tap (`kuluu-next-wuti`).
3. Run paired trials for the rows in section 4 with matched seeds, settings and frame rate.
