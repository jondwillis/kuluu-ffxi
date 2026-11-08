# Reference diagnostic patches

These patches target reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Apply them explicitly in an isolated checkout. They do not advance the pinned reference.

## Selected-draw target capture

`standalone-drawlog-target.patch` repairs requested readback of standalone backbuffers and texture-backed mip surfaces.
It preserves the existing width/height header and raw BGRA payload for formats A8R8G8B8 and X8R8G8B8.
X8 alpha remains unspecified. Other formats remain unsupported.

Apply the patch with `git apply /absolute/path/to/standalone-drawlog-target.patch`.
Follow the reference's `docs/building.md` to build `host64` and run `python3 tools/build_posix.py gfxtest`.
Use the repository's existing reference Python environment when building translated game modules.

Set `FFXI_DRAWLOG` to a private absolute output path.
Write selected draw ordinals to `<path>.at`, then create `<path>.go`.
The trace identifies the captured frame and draw sequence. Requested targets become `<path>.<ordinal>.bin`.
Readback can stall rendering. These captures establish draw composition and pixels, without establishing normal timing.

The regression covers selected-draw pixels, standalone backbuffers, texture mip dimensions, and request gating.
Verification identities and live evidence are recorded in `docs/reference-drawlog-target-verification.json`.
