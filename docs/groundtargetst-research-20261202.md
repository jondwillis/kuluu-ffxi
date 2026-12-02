# Reference /groundtargetst and ground-target cursor movement

Static research, 2026-12-02, survey-e1c4-ys. No client launch, no live trial.
Census gap: "/groundtargetst: movement increment and its effect on an active ground target". Owner Bead `kuluu-next-f6s0.37`, child `kuluu-next-f6s0.37.5`.
Source: pinned reference `reference/xi-on-anything` at 4cb22de, game build 30261102_0, generated recomp of `FFXiMain.dll` (`generated/all/funcs_*.c`), and `generated/FFXiMain.unpacked.dll` for constants and tables.
Addresses are guest virtual addresses in that build. The Kuluu implementation must use this description, not the recomp text.
Earlier evidence reused: `docs/option-command-observations.json` (echo lines, mode 121), `docs/parity-scorecard.json` row "targeting: /groundtargetst ground cursor for /ma \"Geo-Regen\" <st>" (survey-e1c4-xk, pair sv3), `docs/survey-485f-w7-targeting-paired-observations-20261201.json`, and `docs/reference-camera-focal-research-20261201.md` (cnf.dat layout).

## Command

- The command table in the unpacked DLL holds 24-byte records: a 20-byte name, a 16-bit command id, and 16-bit flags.
- `/groundtargetst` and the alias `/gtst` both have id `0x89` and flags `0x0141`. The neighbours are `/statustimer` (`0x88`) and `/targetcharaeffect` (`0x8a`).
- The dispatch table at `0x10358440` maps id `0x89` to the handler `0x1007ec90`.
- With an argument, the handler:
  - converts the first argument token with the CRT `atoi` (`0x10313eb2`). It skips leading whitespace, takes an optional sign, and reads decimal digits until the first non-digit. The result wraps at 32 bits.
  - clamps the result to 1..100.
  - writes config slot `0xc4` with the config setter `0x10194e00`.
  - prints string table 9 entry `0x13e` (318), "Subtarget movement increment has been set to %d.", with the clamped value.
- The echo prints even when the value does not change. The setter result is not checked.
- Without an argument, the handler reads slot `0xc4` with the getter `0x10194e20` and prints entry `0x13f` (319), "Current subtarget movement increment: %d."
- There is no error line. Any word produces a set line. Consequences of `atoi`:
  - `zzz` → 0 → 1. `0` → 1. `999` → 100 (all observed earlier).
  - `5abc` → 5. `+7` → 7. `-5` → 1. `4294967306` → 10 (wrap). These are derived, not observed.
- Both lines print in chat mode 121 (observed).

## Setting and persistence

- Config registration at `0x101966a7`: slot `0xc4`, value 10, type 4, minimum 1, maximum 100, fallback 10, flags 0.
- The config loader (`0x10196f70`) validates each loaded value (`0x10197610`). An out-of-range value is replaced by the fallback, 10. It is not clamped to the nearest bound.
- The saver (`0x10196ed0`) writes `USER/<hex charid>/cnf.dat` as a version dword (5), then the value of each type-4 slot in slot order. Slots without a registration keep the constructor default type 4. The file is 744 bytes.
- That layout puts slot `0x49` at `0xF4`, as observed in the camera focal trial. The same count puts slot `0xc4` at cnf.dat offset `0x2BC`. This offset is derived, not observed.
- The client writes cnf.dat on zone change and on shutdown, as observed for slot `0x49`. The setting is per character and local. It is not sent to the server.
- No Config menu page exposes the increment. `docs/config-page-observations.md` lists no such field. The search for other readers of slot `0xc4` found only the movement consumer. Other `0xc4` immediates are message ids or allocation sizes.

## Ground point state

- The sub-target object is the global `0x10579924`. Its ground point is at `+0x10/+0x14/+0x18` (x, y, z). A byte at `+0x22` marks the point as initialised.
- Ground mode is the byte `+0x58`. The earlier triage (survey-e1c4-xg) ties it to spell-record bit `0x20`, set on spells 798-827. The sub-target close path clears it (`0x10159bad`).
- The point is cleared, with flags `+0x20..+0x22`, by `0x1015ad10`. The sub-target close path calls it.
- Selecting another sub-target entity (`0x1015ac30`) clears the initialised flag. Another sub-target reset path (`0x1015a3c3`) also clears it.
- The point is not seeded when the cursor opens. On the first movement while it is uninitialised, the point is seeded from the current sub-target entity's position.

## Movement rule

- One movement call takes a direction vector in the camera frame: x right, z forward.
- It reads the frame delta in 1/60 s ticks. The value is at least 1.0 (`0x10014cf0`) and is truncated to an integer.
- Scale `s = increment * ticks * 0.01`. The increment is read from slot `0xc4` on every call.
- It scales x and z by `s`. It then rotates the vector about the vertical axis by the camera yaw. The yaw is the angle of the camera eye-to-look-at vector in the horizontal plane (`0x1015b0e0`).
- It adds the result to the ground point. It then sets the point's height to the terrain height at the new x, z when the terrain query (`0x10178d40`) succeeds.
- There is no maximum range. Neither the movement code nor the packet build checks distance from the player or the target.
- The increment unit is 0.01 yalm per tick. At increment 10 and 30 FPS (2 ticks per frame), one step moves 0.2 yalm. At increment 100 it moves 2.0 yalms. At increment 1 it moves 0.02 yalm.
- The recomp host lists the site `0x1015b041` among its frame-integer sites. In uncapped mode, the host passes whole sixtieths and carries the remainder. This is host behaviour, not original behaviour.

## Changing the increment while the cursor is active

- The movement code reads slot `0xc4` on every step. A `/groundtargetst` change while the cursor is open takes effect on the next step.
- The change does not move, reset or re-seed the point. Steps already taken keep their displacement.

## Keyboard

- The sub-target key table at `0x10372f28` holds entries {group, action id, trigger mode, command}. The first active match wins.
- Ground movement commands:

  | Command | Action | Default key | Direction |
  |---|---|---|---|
  | 24 | `0xb0` | Up arrow | forward (z +1) |
  | 25 | `0xb1` | Down arrow | back (z -1) |
  | 26 | `0xb3` | Left arrow | left (x -1) |
  | 27 | `0xb2` | Right arrow | right (x +1) |

- These moves apply only in ground mode (`+0x58` set).
- The default bindings (table `0x1036e6e8`) carry a modifier flag. The key is active only while Ctrl or Alt is held, and a keyboard-config byte (`0x1036df94`, default 1) is set.
- So the default ground move is Ctrl+arrow or Alt+arrow. A plain arrow moves the ordinary sub-target selection instead. This explains the unresolved move binding and the identical cursor at increments 1 and 100 in the survey-e1c4-xk trial.
- Bindings are user-rebindable. A custom binding is stored with a separate flag.
- The trigger mode for the moves is the typematic trigger:
  - It fires once on the initial press.
  - While the key is held, a counter grows by the frame ticks. When it passes 16 ticks, the trigger fires again, and the counter restarts at 14 (threshold minus 2).
  - The first repeat comes after more than 16 ticks (about 0.27 s). Later repeats come every 2 to 3 ticks: every 2 frames at 30 FPS, every 3 frames at 60 FPS.
- Estimate for one second held at 30 FPS: about 12 steps, about `0.24 * increment` yalms. That is 2.4 yalms at 10, 24 at 100, 0.24 at 1.
- Other sub-target commands in the same table, inferred from their keys:
  - Command 1 (Ctrl/Alt+Y, Enter, keypad Enter): confirm.
  - Command 17 (Ctrl/Alt+N, Escape): cancel.
  - Commands 15 and 16 (Tab, keypad 0, and their shifted forms): cycle sub-targets.
  - F1-F7, F11 and F12: party and alliance targets.

## Gamepad

- Digital: the same move actions trigger on the d-pad while a gamepad modifier button is held (button bit `0x200` or `0x2000`). The physical button names are not resolved.
- Analog: `0x1015b170` reads the stick axes in group `0x3f` (ids 4-7) every frame.
  - If axis 4 or 5 is non-zero, it uses (axis4, -axis5). Otherwise it uses (axis6, -axis7).
  - The displacement is proportional to stick deflection. It is not normalised and has no typematic gate.
  - Axes 4 and 5 are ignored while a global input flag (`0x104e0f48 + 0x4194`) is set.

## Mouse

- No mouse path reaches the movement code. Its only callers are the keyboard and gamepad paths above.

## Use of the point

- `0x1015b250` returns the point only when it is initialised.
- The marker model is placed at the point (`0x100ca730`). The point is projected to screen for the cursor (`0x1015b310`).
- On spell confirm, the `/ma` path computes the offset from the target entity to the point. The offset is zero when the point is uninitialised.
- The c2s action packet `0x01A` (size `0x1c`) then carries:
  - `+0x04` target id (u32), `+0x08` target index (u16), `+0x0a` category 3 (magic, u16), `+0x0c` spell id (u32),
  - `+0x10/+0x14/+0x18` offset x, y, z (f32).
- Confirm without moving sends a zero offset. The effect centres on the target.

## Open questions

- cnf.dat offset `0x2BC` for slot `0xc4` is derived. A live check must change the value, zone or quit, and read the file.
- The effective binding on the trial host. The keymap may be customised, and the recomp host may intercept Alt on macOS.
- The physical gamepad buttons for the digital modifier, and the stick that drives axes 4-7.
- The source of the 16-tick repeat threshold beyond its default, and whether any setting changes it.
- Whether the uncapped-FPS host sites produce zero-tick frames that skip a step. That would be a host artifact.
- Marker and cursor visuals at the point, such as model, colour and pulse.
- Whether the server rejects a far offset. The client sends any offset.
- What the flag `0x1047e648` selects in the `/ma` path before the packet build.
- The exact confirm and cancel bindings were inferred from key names, not traced to their handlers.

## Kuluu comparison

Kuluu sources: `kuluu/src/view_native/client_options.rs` (`OptionCommand::SubtargetStep`, `answer_subtarget_step`), `kuluu/src/view_native/slash_commands.rs` (registration of `groundtargetst`), `kuluu/src/option_store.rs` (`subtarget_step` in `client-options.json`).

| Item | Reference | Kuluu | Suggested status | Reason class |
|---|---|---|---|---|
| Echo text, bare and set, mode 121 | entries 318/319 | same resources | matched (existing row) | — |
| Range and default | 1..100, 10 | 1..100, 10 | matched | — |
| `/gtst` alias | present, same id | not registered | missing | needs-fix |
| Numeric prefix (`5abc`) | `atoi`: 5 | parse fails → 1 | different | needs-fix (low) |
| Leading plus (`+7`) | 7 | 7 (Rust `u32` parse accepts `+`) | matched | — |
| Overflow (`4294967306`) | 32-bit wrap → 10 | parse fails → 1 | different | needs-fix (low) |
| Negative (`-5`) | 1 | parse fails → 1 | matched | — |
| Persistence location | cnf.dat slot `0xc4`, offset `0x2BC` (derived), written on zone change and shutdown | JSON `client-options.json`, per character | different | undecided (intentional `port-addition` unless cnf.dat interop is required) |
| Out-of-range stored value | replaced by 10 | clamped (900 → 100) | different | needs-fix |
| Ground cursor in ground mode | present | absent | missing | needs-fix (`kuluu-next-f6s0.37.5`) |
| Increment consumption, `inc * ticks * 0.01` per step | present | nothing reads `subtarget_step` | missing | needs-fix (`kuluu-next-f6s0.37.5`) |
| Ctrl/Alt+arrow typematic moves, camera-relative, terrain snap | present | absent | missing | needs-fix (`kuluu-next-f6s0.37.5`) |
| Analog stick moves, proportional | present | absent | missing | needs-fix (`kuluu-next-f6s0.37.5`) |
| Mid-selection increment change | next step uses new value, point kept | no cursor | missing | needs-fix (`kuluu-next-f6s0.37.5`) |
| No range clamp | none | no cursor | missing | needs-fix (`kuluu-next-f6s0.37.5`) |
| `0x01A` offset fields | point minus target position, zero if unmoved | not checked here | undecided | undecided (check Kuluu's `/ma` packet build) |
| Config menu exposure | none found | none | matched | — |

Architecture note for `kuluu-next-f6s0.37.5`: the cursor must read the increment on each step from the client options resource, not cache it when the cursor opens.

## Paired scenarios for a later live trial

Use xi-trial. Lease the trial account, the port and the build directory with `scripts/lease.py` before any edit or launch. Use the launcher baseline profile on the reference. Run both clients at 30 FPS. Record `packet_out` for `0x01A` on both.

Setup: `!changejob GEO 99`, full MP, an open outdoor area with a slope nearby, one party member or a mob as the target.

1. Bare `/groundtargetst` on a fresh character: expect 10. Then `/gtst 5`: expect the set line with 5 (alias).
2. `/groundtargetst 5abc` and `/groundtargetst +7`: expect 5 and 7.
3. `/groundtargetst 1`, `/ma "Geo-Regen" <st>`, one Ctrl+Up tap, confirm. Expect a 0.02-yalm offset in `0x01A`. Repeat at 10 (0.2) and 100 (2.0).
4. At 100, hold Ctrl+Right for about one second. Expect one step, a pause of about 0.27 s, then a step every 2 frames. Expect about 24 yalms in total.
5. Plain Up arrow in ground mode, as a negative control: expect a sub-target change, not a ground move.
6. Alt+Up: expect the same step as Ctrl+Up, unless the host intercepts Alt.
7. With the cursor open, move once at 10. Change the value to 100 through a macro line. Move once again. Expect steps of 0.2 then 2.0, and no reset of the point.
8. Move the point, then Tab to another sub-target, then move once. Expect the point to re-seed at the new target.
9. Confirm without moving: expect a zero offset in `0x01A`.
10. Hold a move until the point is far from the player, for example 50 yalms. Confirm. Record the client offset and the server response.
11. Rotate the camera 90 degrees, then Ctrl+Up. Expect the point to move along the new camera forward.
12. Move the point up a slope. Expect the marker to follow the terrain height.
13. Set 37, zone, then quit. Read `USER/<hex charid>/cnf.dat` at `0x2BC`: expect 37. Relaunch and run a bare `/groundtargetst`: expect 37.
14. If a gamepad is available: d-pad with the modifier button, and a half and a full stick deflection. Expect stick displacement proportional to deflection.
