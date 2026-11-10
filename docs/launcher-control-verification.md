# Native launcher capture and close

Verified on 2026-11-05 for `kuluu-next-y82t`.

## Origin and scope

These are native Kuluu host diagnostics. They have no asserted original-game, reference-port, or addon counterpart.
Their verification establishes native capture and normal closure, without establishing reference fidelity.

The existing optional `FFXI_KEY_DRIVE` adapter accepts two additional JSON-line requests:

```json
{"screenshot":"/absolute/path/frame.png"}
{"close":true}
```

Capture is asynchronous. Wait for its output before requesting closure.
Invalid capture paths and malformed close requests are rejected.
Existing keyboard, text, and pointer requests remain available.

## Ownership

`key_drive_system` produces typed requests in its existing `First` injection stage.
`CaptureFacilitiesPlugin` consumes `ScreenshotRequest` across application phases.
Bevy's `WindowPlugin` owns primary-window closure and application exit.
Missing capture or close message providers preserve ordinary keyboard delivery.
No listener, gameplay command owner, or schedule registration was added.

Offscreen capture temporarily marks the selected implicit UI camera as `IsDefaultUiCamera`.
This preserves UI selection when the camera targets an image instead of the primary window.
Restoration removes only the marker owned by capture. Existing explicit markers remain intact.
Consecutive requests retain that ownership until final restoration. Camera removal safely releases it.

At this checkpoint, key-drive registration remained in `launcher_ui::register`.
The later plugin implementation is recorded in [key-drive-plugin-verification.json](key-drive-plugin-verification.json).
Task `kuluu-next-7m8.35` retains its broader rendered acceptance.

## Checks

Checks used the retained `/tmp/kuluu-f5dh` checkout and existing `target/idx-check` cache.
All Cargo commands used `scripts/cargo.py` with `CARGO_INCREMENTAL=0`.
No build ran while its executable was active.

| Check | Result |
| --- | --- |
| Key-drive tests | 17 passed |
| Capture tests | 5 passed |
| Complete native library suite | 912 passed |
| Native Clippy | Passed with `-D warnings` |
| Native build | Passed |

Reviewed authored source comments for protocol provenance, asynchronous completion, optional outputs, and temporary camera ownership.

## Live verification

Evidence resides under `artifacts/launcher-controls-20261105/`, outside Git.
The immutable `source-manifest.json` identifies the initial adapter build.
That trial captured only the backdrop: launcher UI was missing.
Its normal-close request succeeded; PID 4520 exited with code zero.
Both failed images remain unchanged under `live/`.

The corrected build preserves implicit UI camera selection during offscreen capture.
Its identity and dependency hashes are recorded separately in `source-manifest-final.json`.

| Identity | SHA-256 |
| --- | --- |
| Corrected native executable | `3c8026ed17d49d47c5feecafada6d19ee3d562987abf7540f80506a02172d220` |
| Corrected launcher image | `c00399a4edb4d3e00f7db960139a162155210ef87f48dad5acf3dd2ab84afd08` |

`live-corrected/01-launcher.png` was visually inspected.
It shows readable Servers, Settings, and Add server controls over the backdrop.
The logical window measured 1280 × 720; the capture measured 2560 × 1440 with host scaling.
The window was hidden. Capture used the application's existing executable identity.

The launcher used baseline menus, muted audio, retail DATs, and a fresh isolated settings directory.
The private HOME prevented loading remembered accounts or modifying existing launcher settings.
No credentials or character arguments were supplied. No account login or server mutation was requested.
No executable or game asset was copied.

The typed close request exited PID 28156 with code zero.
Process inspection confirmed its absence; port 9548 had no remaining listener.
`live-corrected/provenance.json` records the requests, settings, hashes, and process outcome.

## Limits

This replay verifies the no-login launcher, rather than a rendered character switch after logout.
Task `kuluu-next-7m8.33` retains that acceptance and its remaining lifecycle checks.
Headless tests cover normal closure in launcher and game phases.
They do not establish all rendered gameplay capture scenarios or reference fidelity.
