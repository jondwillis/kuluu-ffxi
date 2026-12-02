# Controller vibration: static reference research

## Provenance

- Bead: `kuluu-next-6fme`. Census gap: "Controller vibration during effects and its on/off setting".
- Actor: `survey-e1c4-yh`. Date: 2026-12-02. Host: Mac mini. Method: static reading only; no client launch.
- Reference: `reference/xi-on-anything` at `4cb22de`, no local changes. Game build `30261102_0`.
- Binary read: `generated/FFXiMain.unpacked.dll` (constants and tables). Recomp read: `generated/all/funcs_*.c`.
- Host files read: `runtime/portable/dinput.c`, `runtime/portable/input.c`, `host/modern.c`, `ffxi.reg`, `third_party/sdl3/manifest.json`.
- Kuluu files read: `kuluu-render/src/rumble.rs`, `kuluu-render/src/particle_sim.rs`, `kuluu-render/src/graphics/settings.rs`, `kuluu-render/src/lib.rs`, `kuluu-render/src/effect_filter.rs`, `ffxi-dat/src/particle_gen.rs`.
- Addresses are provenance only. The text below describes behavior in our own words. No recomp code is copied.
- This record confirms the static parts of the survey-e1c4-ww comment on the Bead, with two corrections (see "Corrections").

Guest functions and data:

| Address | Role |
| --- | --- |
| `0x10005490` | Parses registry `padmode000` into six flag bytes |
| `0x10005821` | Marks the selected pad acquired (`+0xc99`) |
| `0x100083eb` | Copies the XInput-mode flag into the pad object (`+0xc9a`) |
| `0x10008e10` | Loads `xinputdll.dll` and resolves its procedures, only in XInput mode |
| `0x10007ae0` | Per-frame vibration output: picks the XInput or DirectInput path |
| `0x10007cd0` | XInput output path: level, hold, motor speeds |
| `0x10007b10` | DirectInput output path (no-op on the reference host) |
| `0x10008ed0` | Calls `XInputSetState_` through the resolved pointer `0x10457704` |
| `0x1004a980` | Effect element interpreter; opcode 0x5F case at `0x1004c0d9` |
| `0x100adf70` | Screen shaking filter test (option `0x92` bit 17) |
| `0x10129090` | Chat-line processing; starts the call pulse at `0x1012915c` |
| `0x10128e20` | Finds a call tag in a chat line (table at `0x1036fbd8`) |
| `0x10128f40` | `<ncallN>` proximity check |
| `0x100380f0` | Starts the call-sound pulse (singleton at `0x10464ae8`) |
| `0x100381d0` | Per-frame call-sound pulse update |
| `0x102542f0` | Sequence-track update that also feeds vibration (trigger unidentified) |
| `0x10014cf0` | Frame delta in game ticks, at least 1.0 |
| `0x10456dd0` | Pointer to the pad object; accumulators at `+0xdb0`, `+0xdb4`, `+0xdb8`, `+0xdbc` |
| `0x10456de0` | Last sent motor value divided by 4 (persists between sends) |

## 1. Call path from the game to the pad

1. The game reads registry value `padmode000` at start (`0x10005490`). It splits on space or comma. A field is on only when it reads `1`.
2. Field mapping: field 1 gamepad enabled (`0x10456de4`), field 2 force feedback (`0x10456de9`), field 6 XInput mode (`0x10456de8`). Fields 3-5 are other pad flags.
3. With field 6 on, `0x10008e10` loads `xinputdll.dll` and stores `XInputGetState_`, `XInputSetState_` and `XInputEnable_` pointers.
4. Each frame, `0x10007ae0` runs the XInput path (`0x10007cd0`) when the pad object is in XInput mode and its pad is acquired.
5. Without XInput mode it runs the DirectInput path (`0x10007b10`). That path drives one DirectInput force-feedback effect.
6. The XInput path calls `0x10008ed0`. It calls `XInputSetState_(user, &vibration)` with equal left and right motor speeds.
7. Reference host: `dinput.c` `XI_SetState` shims `XInputSetState_`. It calls `input_rumble(user, left, right)` when a pad is present.
8. `input.c` `input_rumble` calls SDL3 `SDL_RumbleGamepad(pad, low, high, duration)`. Duration is unlimited for a nonzero speed and 0 for a stop.
9. DirectInput effects are accepted and do nothing on the host (`dinput.c`, "force feedback" block). Only the XInput path reaches a pad.

## 2. Output rule (per frame, XInput path)

1. Nothing happens unless `padmode000` field 2 is on.
2. Level: if any producer wrote this frame, take the positive effect accumulator (`+0xdb4`). Add the positive pulse accumulator (`+0xdb0`) divided by 10.
3. All accumulators reset to 0 every frame, whether or not a value is sent.
4. Double the level. A doubled level below 10 becomes 0. Clamp the doubled level to 256.
5. Hold: while the hold counter (`+0xdb8`) is above 0, subtract the frame delta (whole ticks, at least 1). If it stays above 0, send nothing; discard the level.
6. When the hold reaches 0 or below: set the hold to 5 ticks. Motor = `trunc(level * 10000 / 256) * 4`, capped at 65535.
7. The same motor value goes to both motors. Peak: level 256 gives 40000 of 65535 (about 61%).
8. The game sends on every hold expiry, including 0. The pad therefore gets a new value about every 5 ticks.
9. Cadence: at 60 FPS one send per 5 frames (83 ms). At 30 FPS one send per 3 frames (100 ms).
10. Only the sending frame's level counts. Vibration from other frames inside the hold window is lost.
11. A source that stops leaves the motor at its last value until the next send, at most one hold window.

## 3. Producers (which events vibrate)

### A. Effect opcode 0x5F (particle generator element)

- Location: effect element interpreter `0x1004a980`, jump table `0x1004e03c`, index 0x5E, so opcode byte 0x5F. Handler `0x1004c0d9`.
- Opcode word layout used here: low byte opcode; bits 8-12 mode; bits 13-18 keyframe channel index.
- Operands: `near` (+4), `far` (+8), `shake factor` (+0xc).
- Gate: skipped when Config > Effects "Screen shaking" is filtered (option `0x92` bit 17), unless a filter-exempt state is active (`0x10087070`).
- A pre-check skips the element when a cached generator distance (`+0x12c`, absolute value) exceeds `far`.
- Distance `d`: from the generator origin to the camera position. The origin adds the owner position when element flag 4 is set.
- Attenuation: 1.0 when `d < near`. Skip when `d > far`. Otherwise `1 - (d - near) / (far - near)`; skip when that is 0.
- Amount: `curve(channel, time) * channel gain * attenuation * 255`, truncated to an integer, negative clamped to 0.
- The amount adds to the effect accumulator every frame the element runs. Several live generators sum.
- Same opcode, mode 0x400 with a nonzero shake factor: camera shake of `amount * shake factor` also runs. Rumble runs in every mode.
- Effective envelope: rumble lasts while the element is alive and follows the keyframe curve. It saturates when `curve * gain * attenuation >= 0.502`.
- Which spells, weapon skills or scenes carry opcode 0x5F is not established statically. Comet and Quake shake the camera; they are candidates.

### B. Call tags in chat (`<call>`, `<ncall>`, `<scall>`)

- Chat processing (`0x10129090`) finds a call tag (`0x10128e20`) in chat lines of types 5 and 13, and plays the call sound.
- Tag table (`0x1036fbd8`, 20-byte entries): `<call>` and `<call0>`-`<call21>`, `<ncall>`/`<ncallN>`, `<scall>`/`<scallN>`. `<call>` equals `<call0>`.
- `<callN>`: vibrates. `<scallN>`: never vibrates (flag `0x400000`). `<ncallN>`: vibrates only when the check at `0x10128f40` passes (flag `0x800000`).
- `<ncallN>` check: the sender is the local player, or the sender's entity is within 4 yalms (integer x/z distance squared below 16).
- Chat type 12 plays a fixed call sound with the no-vibration flag, when option `0x47` is on.
- The pulse object is a singleton. A new call while one plays is ignored.
- Timer: starts at 120 ticks (2 s) and counts down by the frame delta.
- While the truncated remaining ticks have bit 5 set, the pulse adds 60 to the effect accumulator each frame.
- Pattern: on for ticks 119-96, off 95-64, on 63-32, off 31-0. If the sound still plays after 0, the pattern continues (on for -1 to -32).
- Motor while on: level 120, motor 18748 (about 29%).
- The pulse also stops at once when global `0x10352710` is 0. That global defaults to 1 and is set from a configuration message (`0x100b7add`); its meaning is unconfirmed.

### C. Sequence track (`0x102542f0`)

- A self-contained sequence player (called from `0x10251564`) reads timed events. Event type 0 plays a sound; types 1 and 2 set two levels.
- Each frame while the sequence plays, a positive level 1 adds to the effect accumulator. Level 2 above 127 adds 1.
- The subsystem that owns this player is not identified (low confidence). It may be a cutscene or scripted sequence.

## 4. On/off setting

- The only gate in this build is `padmode000` field 2 ("Enable Force Feedback" in FFXiPadConfig.exe). No game code writes `0x10456de9` except the parser.
- Values: `1` on; anything else off. A strength setting does not exist; the motor scale is fixed.
- Reference baseline default: `ffxi.reg` sets `padmode000="1,1,0,0,0,1"`: gamepad on, vibration on, XInput on.
- In-game menus: the game has no Config row for vibration. Retail Config > Gamepad launches FFXiPadConfig.exe (`host/modern.c` comment on `0x101bcb60`).
- The reference host replaces that with its own Config > Gamepad page, a port addition. That page has no vibration row.
- On the reference host the toggle is therefore the registry overlay only. Whether message `0x800b` re-reads field 2 without restart is unverified.
- The DAT help strings "Turn on/off the controller vibration function" and "Adjust the strength of the vibration function" have no consumer found in this build.
- Coupling: Config > Effects "Screen shaking" filtered (option `0x92` bit 17) suppresses effect vibration (producer A). It does not suppress call pulses.

## 5. Does the reference host forward vibration on macOS?

- Yes, by source. `XI_SetState` forwards to `SDL_RumbleGamepad`. The host links SDL 3.4.16 with GameController, IOKit, ForceFeedback and CoreHaptics.
- SDL3 drives rumble on macOS for supported Xbox and PlayStation pads. Live forwarding on this Mac is not yet observed.
- Requirements for a live trial: a connected pad, `padmode000` fields 1, 2 and 6 set to `1`, and the pad selected in XInput mode.
- Without a pad the XInput path does not run. The pad is not acquired, and the shim also refuses the call.

Instrumentation that shows the requests:

1. Without a host change: a control-port `lua` request or addon reads guest `0x10456de0` each frame with `xi.memory.read_uint32`.
   That value is the last sent motor speed divided by 4. It changes only at sends, so per-frame polling gives the exact envelope.
2. With a small local host change: log `(index, low, high)` in `input_rumble` on value change only. The game calls it about 10-12 times per second.
   Record that change as a local reference modification with the evidence.
3. Both routes still need a connected pad. A physical pad also lets a person confirm the felt result.

## Corrections to earlier notes on the Bead

- No code writes the `+0xdb0` pulse accumulator in this build; only resets do. The divide-by-10 term is dead.
- The call pulse adds 60 to the effect accumulator (`+0xdb4`) directly. Its motor value (18748) matches the earlier estimate.
- The Screen shaking row is on Config > Effects (option `0x92` bit 17), not Config > Filters.

## Open questions

1. Which actions and scenes carry opcode 0x5F, and with which keyframe channel and gain? Needs a DAT scan or a live log.
2. What is the cached generator distance at `+0x12c` used in the pre-check?
3. What enables the filter-exempt state at `0x10087070`?
4. What is global `0x10352710`, which stops call pulses when 0?
5. Which subsystem drives the sequence player at `0x102542f0`?
6. Does the reference run at 30 or 60 FPS in the baseline profile? It changes the send cadence (100 ms or 83 ms).
7. Does message `0x800b` re-read `padmode000` field 2 without a restart?
8. Does SDL3 on this Mac rumble the trial pad? Observe it live.

## Kuluu comparison

Kuluu owner: `kuluu-render::rumble::RumblePlugin`, in `ViewerFeaturePlugins` (native only). Sources spawn from particle generators with the sec2 0x82 track and sec3 0x5F near/far pair.

| Aspect | Reference (static) | Kuluu | Suggested status | Reason class |
| --- | --- | --- | --- | --- |
| Effect trigger | Every live opcode 0x5F element | Generators with both sec2 0x82 and sec3 0x5F | different (probably close) | `undecided` until a DAT scan shows any 0x5F without 0x82 |
| Distance law | Full inside near, linear to 0 at far, from generator origin to camera | Same law, from the fixed spawn origin to the camera | matched for static origins; different for owner-attached effects | `needs-fix` (follow the owner when flag 4 is set) |
| Channel gain | Curve times channel gain | Gain ignored | different | `needs-fix` |
| Scale and ceiling | `2 * 255 * x`, clamp 256, peak motor 61% | `min(1.99 * curve, 1) * falloff`, peak 100% | different | `needs-fix` |
| Clamp order | Clamp after attenuation | Clamp before attenuation | different | `needs-fix` |
| Dead zone | Doubled level below 10 (about 3.9% of peak) gives 0 | Intensity below 0.01 skipped | different | `needs-fix` |
| Several sources | Summed, then clamped | Last source per frame wins (Stop then Add per source) | different | `needs-fix` |
| Motor split | Equal motors | Equal motors | matched (static) | - |
| Update cadence | New value every 5 ticks, one frame sampled | Every frame, 100 ms Add | different | `undecided` (felt difference is small; check against 0.9 tolerance) |
| Stop behavior | Holds last value up to one hold window, then 0 | Stop at generator end or 100 ms expiry | within tolerance (static) | - |
| Call tags | `<callN>` and near `<ncallN>` pulse 2 s at 29%; `<scallN>` none | No call-tag vibration | missing | `needs-fix` |
| Sequence track | Producer C feeds vibration | Absent | missing | `undecided` until its trigger is known |
| On/off setting | `padmode000` field 2, registry or pad tool, default on | `GraphicsSettings.vibration`, settings file only, default on | different | `undecided` (pick a Kuluu-owned row that maps to field 2, or document a host preference) |
| Strength setting | None | None | matched | - |
| Screen shaking coupling | Filtered Screen shaking suppresses effect rumble | Not coupled; effect rumble ignores the row | different | `needs-fix` |
| Camera shake (mode 0x400) | Same opcode shakes the camera | Not drawn | out of scope | owned by `kuluu-next-vxne.4` |

Kuluu-side notes:

- Kuluu sends `GamepadRumbleRequest` through bevy_gilrs. A later fix should accumulate all sources into one level per frame, then send one request per pad.
- The scale rule above maps to Kuluu units as `motor_fraction = min(510 * x, 256) / 256 * 40000 / 65535`, with `x = curve * gain * attenuation`.
- The PS2 rescale at spawn (`ps2_float_rescale`, `v * 255 / 128` capped at 1) approximates the doubling. It caps too early and drops the 61% ceiling.
- The design in the Bead stays valid: semantic `RumbleImpulse` messages, output through the gamepad owner, and motor stop on disconnect, focus loss, zone change and exit.

## Live checks still needed

All on pin `4cb22de`, game `30261102_0`, launcher baseline profile, XInput pad attached, `padmode000` fields 1, 2, 6 = 1.

1. Poll `0x10456de0` per frame through the control port (or log `input_rumble`). Near a mob, use a camera-shaking spell (Comet, Quake) or weapon skill.
   Record the send cadence, peak value, duration and distance falloff.
2. Repeat with Config > Effects "Screen shaking" filtered. Expect no vibration.
3. Send `/p <call1>`, `/p <scall1>` and `/p <ncall1>` from a second character near and far. Expect the 2 s pulse train, none, and near-only.
4. Set `padmode000` field 2 to 0 and restart. Expect no vibration.
5. Run the same scenario on Kuluu with the same pad, with vibration on and off.
