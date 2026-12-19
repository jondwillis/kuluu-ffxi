# November 2026 reference baseline

For a later update, follow the general [reference pin update procedure](reference-pin-update.md).

`reference/baseline.json` selects the official `30261102_0` game build (2026-11-02) and records its DLL hashes.
The reference pin is `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.
That commit is upstream `1c14ce7` plus one local commit, "Add bounded named character launch automation".
The local commit was rebased from `feca21f` without conflicts; it changes the same four files.
The reference runtime version is 0.2.40.

## Install

The complete install is `build/game-installs/30261102_0`.
It is an APFS clone of the October install, patched through the official PlayOnline patch server.
The patch fetched 454 files and approximately 19 MB.
Both DLL hashes equal the `2026-11-02` entry in the reference `meta/builds.json`.
The October install and `build/reference-october` remain available for historical comparisons.

## Launch and build

The default launcher selects the November install and the `build/reference-november` worktree:

```sh
python3 scripts/run-reference.py --accept-agreement
```

Select the October pair explicitly to reproduce earlier evidence:

```sh
python3 scripts/run-reference.py --game build/game-installs/30261006_0 --reference-root build/reference-october
```

To rebuild the November worktree, use the reference's existing Python environment:

```sh
reference/xi-on-anything/build/venv/bin/python build/reference-november/tools/build_posix.py prepare --game "$PWD/build/game-installs/30261102_0"
reference/xi-on-anything/build/venv/bin/python build/reference-november/tools/build_posix.py boot64 --game "$PWD/build/game-installs/30261102_0"
reference/xi-on-anything/build/venv/bin/python build/reference-november/tools/build_posix.py app --game "$PWD/build/game-installs/30261102_0"
```

## Verification scope

The boot test reported `BOOT64 OK`.
Both launch-patch Lua tests pass on the new pin.
The November application selected the named character and entered West Ronfaure on the trial server.
Control reported `login_status` 2 and `menuwind` after the menu key; the 1280×720 frames showed the scene and the Commands menu.
The check used the isolated baseline profile, silent audio and 30 FPS pacing.
The agreement screen was not exercised; the account had accepted it earlier.
This was a migration smoke test, not paired native fidelity acceptance.

## Evidence and open work

Observations recorded before this change belong to pin `feca21f` and game `30261006_0`.
Keep them scoped to that build until the affected scenario is observed again.
The game data comparison found 456 changed entries: 14 added files under `ROM/387` and 442 modified files.
`scripts/prepare-reference-viewer.py` still expects the October game version and DLL hashes.
The two patches in `scripts/reference-patches` pass `git apply --check` on the new pin; their regressions were not re-run.
The upstream changes to lobby login bytes, PlayOnline requests, gamepad configuration and the renderer are tracked in Beads.

Local artifacts are ignored:

- `build/november-install-update.log`: patch run.
- `build/november-changed-files.json`: changed file sizes and hashes.
- `build/reference-november-prepare.log`, `build/reference-november-boot.log` and `build/reference-november-app.log`: build results.
