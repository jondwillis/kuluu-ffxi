# Native diagnostic text events

Verified on 2026-11-05 for `kuluu-next-3z1y`.
This is a native host diagnostic correction, without an asserted game, reference-port, or addon counterpart.

## Contract and correction

Typed `FFXI_KEY_DRIVE` requests deliver one character per update.
The pressed `KeyboardInput` carries both its logical glyph and `text` payload.
The following release preserves the physical and logical key, with no text payload.
Requests behind typed text retain their existing queue order.
Existing plugins, consumers, and schedules remain unchanged.

The previous adapter placed text only on release.
Bevy 0.20 `TextInput` inserts text only from pressed events.
Its `on_focused_keyboard_input` observer checks `state.is_pressed()` when queuing edits.
The native Winit converter preserves text on the corresponding keyboard event.
These local dependency contracts establish the expectation independently of reference behavior.

The failed same-process character-isolation trial is retained under:
`artifacts/input-acceptance-20261105/keyitems/isolation-native/`.
Frame `07-readability-char-list.png` actually shows Login with an empty username.
That filename records the intended step, rather than a successful character-list result.
No second-account login occurred. The trial's PID 37017 exited normally with code zero.
Both characters' opaque key-item data, GM level, and position were restored exactly; inventory snapshots match.

## Verification

The regression uses installed `TextInputPlugin`, `TextFieldPlugin`, and `InputDispatchPlugin` with the actual key-drive queue.
It checks plain and masked values after every update, including the final release.
The sample includes lowercase, uppercase, a symbol, Latin Unicode, and CJK.
Before correction, the first plain-field update remained empty instead of inserting `a`.
After correction, both fields receive each character exactly once.

All 913 native library tests passed. Strict native Clippy and the native build passed.
Checks used `scripts/cargo.py`, the retained private checkout, and existing `target/idx-check` cache.
Authored comments were reviewed for the event contract and consumer behavior.

The corrected executable SHA-256 is:
`2cf295d424043564b0ede90b32aa5b00f44a27a04803fe27041af7b968f992b0`.
Its source and dependency hashes reside in `artifacts/key-drive-text-20261105/source-manifest.json`.

The live trial used no credentials or account login and submitted no authentication request.
It used baseline menus, muted audio, retail DATs, and isolated settings with a nonsecret seed username.
The logical window measured 1280 × 720; captured output measured 2560 × 1440.
The existing executable identity was preserved, without binary copies or renaming.

Two frames were visually inspected under `artifacts/key-drive-text-20261105/live/`:

- `02-typed-username.png` shows exactly `Probe#é` in the plain username field.
- `03-typed-masked.png` shows four stars for the nonsecret sample `aB#é`.

The client exited normally with code zero. Exact PID 53324 was absent afterward; port 9548 had no listener.
`live/validation.json` records image hashes and the observed result.

Task `kuluu-next-7m8.33` retains rendered character-isolation acceptance and remaining lifecycle comparisons.
These checks do not establish that separate acceptance or reference fidelity.
