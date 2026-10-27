# Native client import

Historical prototype evidence. The active application now uses [the existing Kuluu baseline](baseline-import.md).

The native shell reuses Kuluu's labeled text fields, focus styling, keyboard editing, and display-owner wiring.
The original focus-border test remains included.

Source: https://github.com/jondwillis/kuluu-ffxi

Baseline revision: `277aaa1e509d49fc517db96c194d389cc0d0f4f4`.
The import came from the local working tree.
`import-manifest.json` records exact input hashes; the baseline does not assert a clean checkout.
Copyright remains with the Kuluu contributors. The imported code uses GPL-3.0-or-later; see `../LICENSE`.

## Scope and adaptations

Only `kuluu/src/view_native/widgets/{mod,text_field}.rs` supplies reused source.
The old demo and its imports were removed.
A new entry point provides a window, local display-name input, and submission feedback.
The caret display now treats unmasked positions as UTF-8 byte offsets.
Regression tests cover Unicode input, deletion, caret positioning, and submission.
Editing moves by Unicode scalar values; grapheme-cluster editing and IME composition remain unsupported.

This is source reuse, not a new implementation derived from binary observation.
No game binaries, assets, addresses, protocol tables, credentials, or legacy task data were imported.
No other old workspace crates or vendored dependencies are required.
Cargo resolves the selected UI dependencies into a fresh lockfile.
Audio and 3D game rendering are not enabled.

## Ownership

Bevy owns the native window, event loop, input dispatch, frame timing, and application shutdown.
Each text field owns its value and cursor in ECS state.
The shell owns submission feedback. State is discarded when the process exits.
No network session, background worker, or guest runtime is created.
The reference remains a separate executable at its existing pin.

## Run and verify

```sh
cargo run --locked
cargo test --locked
cargo fmt --check
```

Press Tab to focus the display-name field. Type a name and press Enter.
Submission updates the greeting. Close the window to exit.
No game installation or server is required for this slice.
This window does not establish login, rendering fidelity, or gameplay compatibility.
