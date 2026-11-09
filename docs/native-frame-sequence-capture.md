# Native frame sequence capture

This optional host diagnostic requests screenshots on consecutive application frames.
It has no executable-reference counterpart.
It does not change camera targets, gameplay state, graphics settings, or shaders.
Bevy screenshot readback remains instrumentation and can affect performance or presentation.

`FrameSequenceCapturePlugin` belongs to `ClientDiagnosticsPlugins`.
It is disabled unless explicitly configured.
It can be omitted independently from `CaptureFacilitiesPlugin` and the other diagnostics.

Use a visible native window and known graphics settings.
The output directory must be absolute and must not exist.
Its parent directory must already exist.

```sh
KULUU_FRAME_CAPTURE_DIR=/tmp/new-native-sequence \
KULUU_FRAME_CAPTURE_FRAMES=180 \
KULUU_FRAME_CAPTURE_WARMUP=360 \
python3 scripts/run-client.py --graphics-profile saved
```

`KULUU_FRAME_CAPTURE_FRAMES` defaults to 180 and accepts 1 through 240.
`KULUU_FRAME_CAPTURE_WARMUP` defaults to 360 and accepts 0 through 1800.
Warmup counts application updates while `AppPhase::InGame` is active.
Capture does not select a graphics preset or frame cap.
Do not combine the sequence with other screenshot requests for the same window.
Bevy accepts one screenshot request per render target per frame.

Each admitted frame produces these files:

- `frame-NNNN.rgba`: packed RGBA8 pixels, with dimensions in the receipt.
- `frame-NNNN.json`: ordinal, admission/receipt frame IDs, monotonic times, dimensions, format, and byte count.

Host workers convert and publish readbacks outside the frame schedule.
A completion receipt becomes visible only after the corresponding raw file is complete.
Ignore `.partial` files.
Publication errors are logged and leave the sequence incomplete.
Eight unfinished admissions stop the sequence instead of skipping frames or growing its queue.
Existing output files are not replaced.

Admission IDs identify application frames, not independent compositor frames.
Receipt IDs can be later because GPU readback is asynchronous.
Require every configured ordinal, consecutive admission IDs, and matching raw byte counts before accepting completeness.
Use wrapping arithmetic when comparing frame IDs.
Hash raw files only after their completion receipts exist.

Capture stops after its frame budget or when the application exits `InGame`.
It does not rearm during that process.
Pending screenshot entities are removed on exit.
Readbacks already handed to host workers can finish later.
Wait for all expected receipts before shutting down a successful trial.
A cancelled or incomplete sequence cannot establish temporal coverage.

Run the focused host checks with the Cargo wrapper:

```sh
python3 scripts/cargo.py test -p kuluu --features native-window --lib frame_capture::tests
python3 scripts/cargo.py test -p kuluu --features native-window --lib view_native::diagnostics_plugins::tests
```

Complete files do not prove that the expected scene rendered.
Inspect output and reject black or mismatched scene prerequisites.

These checks supplement rendered trials.
They do not establish reference fidelity or reproduce a reported visual failure.
