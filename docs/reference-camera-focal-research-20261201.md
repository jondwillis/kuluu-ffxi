# Reference camera focal and view zoom persistence

Static research, 2026-12-01, survey-e1c4. No live trial.
Source: pinned reference `reference/xi-on-anything` at 4cb22de, generated recomp of `FFXiMain.dll` (`generated/all/funcs_*.c`), and `generated/FFXiMain.unpacked.dll` for constants.
Addresses are guest virtual addresses in that build. The Kuluu implementation must use this description, not the recomp text.

## Projection

- The camera object pointer is the global `0x10457aac`.
- `0x10015490` builds the projection into camera `+0x154` with a D3DX perspective call (`0x102d99f6`):
  - vertical FOV = `2 * atan(192.0 / cam[+0x2F4])`. The constant 192.0 is the double at `0x1032ad40`.
  - aspect = `1.0 / (cam[+0x2F0] * cam[+0x2E8])`. The constant 1.0 is the float at `0x1032a61c`.
  - near = `cam[+0x2DC]`, far = `cam[+0x2E0]`.
- `0x100153a0` sets `cam[+0x2F0]` from the configured resolution. The recomp host's aspect fix (`host/host64.c` `fix_aspect`) rewrites it each frame. It changes the aspect only, not the vertical FOV.
- `0x100153d0` initialises the camera: `cam[+0x2F4]` and `cam[+0x2F8]` = 350.0 (`0x43af0000`), near 0.1, far 65535.0.

At focal 350 the vertical FOV is `2 * atan(192 / 350)` = 57.50°. Kuluu uses the same value (`kuluu-render/src/graphics/settings.rs` `RETAIL_DEFAULT_FOCAL_LENGTH` and `DEFAULT_FOV_DEG`).

## Third-person focal and its persistence

- `cam[+0x2F8]` holds the third-person focal. `0x10015590` copies it to `cam[+0x2F4]` before it rebuilds the projection.
- The zoom handler around `0x1001f928` clamps the new focal to 242.0..900.0 (`0x43720000` is 242.0). It stores it with `0x10015290` (writes `cam[+0x2F8]`). It then converts it to an integer (`0x1031326c`) and writes config slot `0x49` with the config setter `0x10194e00`.
- The camera reset paths `0x10084280` and `0x100a5fa1` read the focal back. If the byte `0x10489130` is set, they use 280.0 (`0x438c0000`, the first-person focal). Otherwise they read config slot `0x49` with the getter `0x10194e20` and use that integer as the focal.
- Config registration `0x10195975`: slot `0x49`, value 350, type 4, minimum 242 (`0xf2`), maximum 900 (`0x386`), default 350.

Rule: the reference keeps the last third-person zoom in config slot `0x49`. A camera reset, such as zone-in, restores that zoom. A fresh config starts at 350 (57.50°).

## Consequences

- The narrower reference frame in `docs/server-clock-world-paired-observations-20261201.json` `fov_difference` (about 47-48°) matches focal ≈ 436. That is inside the 242..900 range, so it is consistent with a saved zoom, not a different default. The reference focal at capture time was not read back.
- `kuluu-next-f7rd` saw zone-in focal 542 and 350 in different trials. This also fits a saved zoom.
- Kuluu always starts at focal 350 (`ViewFov` is runtime-only). It does not restore a saved zoom.

## Open questions

- Where the config store persists slot `0x49` (local client file or server) and when it is written. A live trial must check zoom, logout, and a fresh launch.
- What sets the byte `0x10489130`. The 280.0 value matches first person, but this note does not prove it.
- Paired FOV comparisons must read the reference projection (`d3d8_get_transform(3)` or `cam[+0x2F4]`) and match Kuluu's focal before they compare framing.

## Live result (2026-12-01, survey-e1c4-we)

Evidence: `docs/camera-focal-paired-observations-20261201.json`. Reference pin 4cb22de, baseline profile, game 30261102_0.

- A fresh character reads focal 350 at Selbina (57.50 deg). Page keys step the focal by 36. Other readbacks: 554, 434, 530.
- Projection at 1280x720: m11 1.0815, m22 1.8229, effective aspect about 1.686. Kuluu uses 1.778 at the same size. The vertical FOV is the same.
- Persistence: slot `0x49` lives in `USER/<hex charid>/cnf.dat` in the game install, at offset `0xF4`. The client writes it on zone change and on shutdown. A zone change resets the camera to the saved focal. A restart reloads it.
- The earlier narrow reference frame was a saved zoom, not a different default.
- Paired frames at focal 350 (same eye and bearing): horizon, character size and landmarks coincide. Kuluu is about 2 percent wider from the aspect difference.
- Sun anchor direction: reference elevation 26.2 deg, Kuluu 26.8 deg, both due west. The 0.6 deg gap fits the capture skew. The disc is off-screen in both.
- Open: the reference shows a sun glow at the frame top when the disc is off-screen. Kuluu does not.
