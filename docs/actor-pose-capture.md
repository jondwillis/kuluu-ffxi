# Offline actor pose capture

The ignored `actor_pose_capture` integration test renders installed models without an account or game-client window.
It reuses production mesh preparation, actor pose advancement, skin-buffer publication, and `FfxiMaterialPlugin`.

Run from the repository root on a host with Metal access:

```sh
FFXI_DAT_PATH=/absolute/path/to/FINAL_FANTASY_XI \
KULUU_ACTOR_CAPTURE_DIR=/absolute/path/to/captures \
python3 scripts/cargo.py test -p kuluu-render --test actor_pose_capture -- --ignored --nocapture
```

Set `KULUU_ACTOR_CAPTURE_MODEL` to capture another installed NPC model.
File `1556` renders a bat in the October install and serves as a flying-model control.
The default file ID is `1572`.
The explicit output directory receives four idle frames and four battle frames as RGB PPM files.

The fixture uses a 512 × 512 offscreen target, unit model scale, and fixed camera placement.
Textures use bilinear filtering without mipmaps or anisotropy.
Tonemapping, dithering, and multisampling are disabled.
Lighting comes from the production skin registry's default lighting state; the scene contains no zone geometry.

Each state receives twelve setup skeleton frames, followed by half-frame pose steps.
The pose stays fixed while rendering and readback settle.
The test requires stable, nonempty images and changing sampled frames in each state.
The application and its GPU resources are dropped when the test exits.

Convert a frame for inspection:

```sh
ffmpeg -i /absolute/path/to/captures/idle-0.ppm /absolute/path/to/captures/idle-0.png
```

Record source hashes, local overlays, the selected DAT install, settings, and inspected frames with comparison evidence.
Use identical fixture sources and settings for source before/after comparisons.
These captures verify controlled pose rendering; they do not measure live cadence or establish reference-client fidelity.
