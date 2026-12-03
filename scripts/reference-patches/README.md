# Reference patches

These patches were written for reference commit `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Both pass `git apply --check` on the current pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`; their regressions were not re-run there.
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

## Addon shutdown lifecycle

`addon-shutdown-lifecycle.patch` keeps addons loaded until an actual host quit or exit.
Command parsing no longer unloads addons before the original parser can accept or reject a command.
The existing quit callback handles guest ExitProcess, host-thread ExitThread, GameStart return, and window quit.
Shared runtime ownership preserves headless linking. Guest locking and the existing idempotent unload guard preserve cleanup ownership.
Fatal and forced termination retain their existing behavior.

Apply the patch with `git apply /absolute/path/to/addon-shutdown-lifecycle.patch`.
Run `python3 tests/addon_shutdown_test.py` before building the isolated `host64` and normal application.
The test compiles actual host entry points with controlled services and checks headless runtime linkage.
It does not execute the original parser or real Lua unload callbacks.

Select the corrected checkout explicitly with `scripts/run-reference.py --reference-root /absolute/path/to/isolated-reference`.
Preserve the default application and pinned checkout.

Verification identities and runtime evidence appear in `docs/reference-addon-shutdown-verification.json`.

## Silent sound log

`silent-sound-diagnostics.patch` (sha256 `2d842690...e82a73ae`; see `silent-sound-diagnostics.json`) adds two opt-in switches.
`FFXI_NULL_AUDIO=1` runs the DirectSound mixer into a null sink, so no output device opens.
`FFXI_SOUND_LOG=1` logs `[sound] t=<epoch ms> open <file>.bgw|.spw handle=...` and buffer `play`/`stop` lines with an FNV-1a hash.
`silent-sound-volume-log.patch` applies on top. It logs each buffer volume change: `[sound] t=<ms> volume buf=<n> playing=<0|1> vol=<hundredths of dB>`.

Apply both patches in order in an isolated clone of the pin, for example `/Volumes/Kuluu/src/xi-ref-audio`.
Copy `build/` and `generated/` from the submodule, then run `build/venv/bin/python tools/build_posix.py app --game <install>`.
Launch with `FFXI_SOUND_LOG=1 scripts/run-reference.py --reference-root <clone> --silent-audio`.
The launcher requires the line `dsound: null audio sink (FFXI_NULL_AUDIO=1)` before it reports the sink as verified.
Music streams reopen the `.bgw` file about every 280 ms; sound-effect buffers are streaming rings, so identify sounds by file opens, not hashes.

## Virtual gamepad

`virtual-gamepad.patch` (sha256 `03688a50...628adbd64`) adds an opt-in control-port gamepad for trials.
It was written at the current pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, as commit `e6a08e3` in `/Volumes/Kuluu/src/xi-ref-vpad`.

- `FFXI_VPAD=1` lets `gamepad_attach` add an SDL virtual gamepad as the game's pad 0.
- Commands: `gamepad_attach`, `gamepad_axis`, `gamepad_button`, `gamepad_state`, `gamepad_rumble`, `gamepad_detach`.
- The attaching connection owns the pad. Other commands answer `must attach first` until then. The pad goes when that connection closes.
- `FFXI_RUMBLELOG=<file>` appends `<SDL_GetTicksNS> <pad> <low> <high>` for each host rumble call. Lines that end in `device` are pairs SDL delivered.
- The patch adds `docs/control-gamepad.md` with names, ranges and an example, and `tests/control_gamepad_test.lua`.

Apply it in an isolated clone of the pin. Copy `build/` and `generated/` from the submodule, then run `build/venv/bin/python tools/build_posix.py app --game <install>`.
Launch with `scripts/run-reference.py --reference-root <clone> --virtual-gamepad [--rumble-log <file>] --controller-trial-seed`.
The launcher requires the executable marker `XI virtual gamepad`. It sets `FFXI_VPAD=1` and `SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS=1`, because the window opens unfocused.
Without `--virtual-gamepad`, the launcher removes inherited `FFXI_VPAD`, `FFXI_RUMBLELOG` and the background hint.

## Quit source log

`quit-source-log.patch` (sha256 `f4c36c51...b83e458c`) is commit `34d136d` on top of the gamepad patch.
The host log line `[recomp] quit` gains its cause: `(the window's close button)` or `(quit request: Cmd+Q, Dock Quit or a signal)`.
It changes no behavior. The build in `/Volumes/Kuluu/src/xi-ref-vpad` includes both patches.

## Term filter folder

`ffxiuser-dir.patch` (sha256 `dfb8e4bf...87818d77`) adds `--ffxiuser-dir <folder>` to `host64`. Without the flag nothing changes.
The game reads its term filter lists from guest `\ffxiuser/prohibited.txt` and `allowed.txt` at the drive root. The flag mounts that folder.
The host logs `[recomp] ffxiuser -> <folder>`. The patch extends `tests/vfs_test.c` (`python3 tools/build_posix.py vfstest`) with the game's path.
It was written at the pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, as commit `5c2bf16` on branch `kuluu/ffxiuser-dir-20261202`.
The source clone is `/Volumes/Kuluu/src/xi-ref-userdir`. The MacBook build is in `/Users/jon/src/xi-ref-userdir`, with `build/` and `generated/` from `build/reference-november`.
To build on the Mac mini, copy `build/` and `generated/` from its submodule into the source clone and run `build/venv/bin/python tools/build_posix.py app --game <install>`.
Launch with `scripts/run-reference.py --reference-root <clone> --ffxiuser-dir <folder>`.
The launcher requires the marker `[recomp] ffxiuser -> ` and records the folder and its list hashes in the profile manifest.
The list format and the paired-trial recipe for census gap 209 are on Bead `kuluu-next-vxne.39`.
