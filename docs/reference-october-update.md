# October 2026 reference baseline

`reference/baseline.json` selects the official `30261006_0` game build and records its DLL hashes.
The reference source remains pinned at `feca21f0ad3393a44d6b87f328949f805cecd60e`.
That commit already contains matching metadata for build `2026-10-05`.
No submodule revision change or new address discovery was required.

The complete install is `build/game-installs/30261006_0`.
It was cloned from the September retail install, then patched through the official PlayOnline server.
The patch changed 459 files and transferred approximately 18 MB.
A second verification checked all 49,413 manifest entries and fetched zero files.
The original September install remains available for historical comparisons.

## Launch and build

The default launcher selects the October game install and `build/reference-october` reference worktree:

```sh
python3 scripts/run-reference.py --accept-agreement
```

The isolated worktree preserves a September reference application used by another session.
Its source commit and application identity match the pinned reference.
Its separate build is required for the October translation; it is not a renamed application.
Runtime settings, registry files, and caches now follow the selected reference worktree.
Credentials retain their existing private paths.

To rebuild this worktree, use the reference's existing Python environment:

```sh
reference/xi-on-anything/build/venv/bin/python build/reference-october/tools/build_posix.py prepare --game "$PWD/build/game-installs/30261006_0"
reference/xi-on-anything/build/venv/bin/python build/reference-october/tools/build_posix.py boot64 --game "$PWD/build/game-installs/30261006_0"
reference/xi-on-anything/build/venv/bin/python build/reference-october/tools/build_posix.py app --game "$PWD/build/game-installs/30261006_0"
```

The launcher checks both game DLL hashes against the compiled application's build metadata.
Select matching `--game` and `--reference-root` overrides for September or instrumented comparisons.
Native verification retains its existing game default; pass the October path explicitly for matched comparisons.

## Focused compatibility assessment

Comparing September and October entries in `meta/builds.json` found:

- 46 of 47 named addresses remain unchanged; `cexi_malloc` moved.
- Hooks, modern-menu addresses, patches, camera sites, look sites, and network-clock metadata remain unchanged.
- CRT addresses, `frame_yield`, and some frame interrupt/wait sites changed.
- Existing October metadata supplies the changed addresses.

The character-list signature moved and still resolves uniquely to its expected global.
The active-menu signature remains unchanged and resolves uniquely.
The existing game-data adapter passed 130 checks against the October image.
No adapter edits were needed.

Keep historical hashes and observations scoped to their original builds.
Keep guest addresses and binary layouts in ignored reference adapters and local evidence.
Recheck evidence when its code, assets, adapters, or scenario dependencies changed.
An unchanged address alone does not establish unchanged behavior.
Changed bytes or relocated functions do not establish a gameplay difference.
This migration does not require reopening unrelated acceptance work.

## Verification scope

The boot test reported `BOOT64 OK`.
The October application completed agreement acceptance, named-character selection, and zone entry with Shadecheck in Selbina.
Fresh 1280×720 captures showed the scene and main menu; control reported `menuwind` after opening it.
The smoke used isolated baseline settings, disabled replacement textures and addons, and requested 30 FPS pacing.
This was a migration smoke test, not paired native fidelity acceptance or complete Advanced-settings verification.

Local artifacts are ignored:

- `build/october-install-verification.log`: complete manifest verification.
- `build/october-changed-files.json`: changed file signatures; no files were removed from the manifest.
- `build/october-code-comparison.json`: limited function-byte comparison and adapter signature identities.
- `build/october-game-adapter-test.log`: 130 adapter checks, zero failures.
- `build/reference-october-boot.log` and `build/reference-october-app.log`: build results.
- `build/reference-october-state.json` and `build/reference-october-menu-state.json`: live smoke states.
- `build/reference-october-smoke.png` and `build/reference-october-menu.png`: inspected frames.

Generated game code, game assets, and unpacked images remain outside Git.
