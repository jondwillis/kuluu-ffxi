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

MacBook build: `/Users/jon/src/xi-ref-vpad`, a clone of the pin with only this patch applied (no quit-source-log patch), with `build/` and `generated/` from `build/reference-november` (build 2026-11-02) and `build/venv` from the submodule. The submodule's own `generated/` is build 2026-09-03 and fails the launcher's DLL check.
Build: `build/venv/bin/python tools/build_posix.py app --game /Users/jon/src/kuluu/build/game-installs/30261102_0`, inside a build slot.
Executable `build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI` sha256 `75b23616045e212a0f69481bfa7ff10518b2cf1dc4aa11d730502f42a2d177bb`. Its `runtime.json` stamps build 2026-11-02, and `check_game_build` passes for game install `30261102_0`. It holds the marker `XI virtual gamepad`.
Launch line: `python3 scripts/run-reference.py --reference-root /Users/jon/src/xi-ref-vpad --virtual-gamepad --controller-trial-seed`.
Live check (stick input moves the character) is pending (Bead `kuluu-next-lg9.18.7`).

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

Mac mini build: `/Volumes/Kuluu/src/xi-ref-userdir` at `5c2bf16`, built for macOS 15 with `generated/` and `build/venv` from the mini submodule (build 2026-11-02, the same stamp as `build/reference-november`, which the mini lacks). Its `runtime.json` stamps build 2026-11-02.
Executable `build/Final Fantasy XI.app/Contents/MacOS/Final Fantasy XI` sha256 `0ef1d23f030d4cdaad26ca743da9c1720e8daa27f6eaf8d5fe17cc4da9a49efa`. It holds the marker `[recomp] ffxiuser -> `.
Launch line: `python3 scripts/run-reference.py --reference-root /Volumes/Kuluu/src/xi-ref-userdir --ffxiuser-dir <folder>`.
The launch check (log shows `[recomp] ffxiuser -> <folder>`) is pending (Bead `kuluu-next-vufv`).

## Idle activity and chat mask

`idle-activity-dic-mask.patch` (sha256 `ccd9e868...dd849604`, see Bead `kuluu-next-udw2`) changes only `runtime/portable/gamecore_files.c`.
It was written at the pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, as commit `74bae67` on branch `kuluu/idle-activity-dic-mask-20261203`.
The source clone is `/Volumes/Kuluu/src/xi-ref-idlemask`. The MacBook build is in `/Users/jon/src/xi-ref-idlemask`, with `build/` and `generated/` from `build/reference-november`.
It replaces two stubs of the host's own gamecore. Generated game code is unchanged.

- Slot 1148 sets an activity flag. The next pump restarts the Auto-Disconnect period and clears the warning, as the original core does.
  The game calls the slot for key events (press and release), pad events and mouse button presses. Motion and wheel do not call it.
- Slot 362 decrypts a `vulgar2.dic` image in place (key 1), stores the caller's 8 option bytes, and returns the buffer as the handle. A failed checksum returns 0.
- Slot 363 masks the vulgar words of a string in place with the mask byte and returns 1 if it changed anything. Separators (such as `.` or space) inside a word are skipped and kept. Allowed words cover their span.
  Only mask mode 0 is implemented. The game always opens the dictionary in that mode.
- The matcher reads the dictionary tables at run time. The dictionary stays outside Git.
- One deliberate difference: when a word tail meets the end of the string, the original walks on through the NUL and the following bytes. The patch fails the match there.

Check: 5,033 strings and 423 double-byte cases, built from the dictionary's own words with case, separator, prefix, suffix and length variations, gave the same result and bytes as the original `polcore.dll` 1.18.00n slots 362/363, run in an x86 emulator.
Apply it in an isolated clone of the pin. Copy `build/` and `generated/` from the submodule, then run `build/venv/bin/python tools/build_posix.py app --game <install>`.
Launch with `scripts/run-reference.py --reference-root <clone>`. The launcher has no marker for this patch yet.
The dictionary must be in the viewer folder the host mounts (`data\dic\vulgar2.dic`) and Config > Global must show Chat Language Filter ON.

## Chat line log windows

`chat-line-windows.patch` (sha256 `7c0c9737...2f976e16`, see Bead `kuluu-next-7aba`) tells addons and the control port which log windows each chat line goes to.
It is commit `813fd32` on branch `kuluu/chat-line-windows-20261203`, on top of `34d136d` (the gamepad and quit-source-log patches).
It does not apply at the plain pin. Apply `virtual-gamepad.patch`, `quit-source-log.patch`, then this patch.
The source and Mac mini build are in `/Volumes/Kuluu/src/xi-ref-chatwin`.

- `meta/builds.json` gains the 2026-11-02 address of the game's log routing test. `generated/build.h` names it `FFXI_CHAT_ROUTE`.
- The chat-add wrapper asks each log handler's routing test about the line before `text_in` runs. Nested lines keep their own result.
- Lua `xi.chat.line_windows()` returns a list of window numbers (`{1}`, `{2}`, `{1,2}` or `{}`) and `split`, or nil outside `text_in`.
- `split` is true while the second log window shows. Log 2 accepts chat modes while hidden, so a `{1,2}` line with `split` false shows only in window 1.
- Control `chat_log` lines gain `windows` and `split` where the build's routing is known.
- It does not cover the window-open check, or the lines that chat add drops for its own flag mask. Those lines can still list a window.

Copy `build/` and `generated/` from the submodule, then run `build/venv/bin/python tools/build_posix.py app --game <install>`.
Launch with `scripts/run-reference.py --reference-root <clone>`. The launcher has no marker for this patch.
Smoke test on xi-trial: with Config > Chat Filters rows 14 to 17 OFF, battle modes 20, 21, 28 and 29 read `[1]` with `split` false.
Say and linkshell lines read `[1,2]` with `split` false. Turning the rows ON in the same fight removed those four modes after the Chat Filters screen closed.

## Fog and light draw log

`fog-light-drawlog.patch` (sha256 `675252c7...5faeb2fd`, see `fog-light-drawlog.json` and Bead `kuluu-next-fk50.108`) changes only `cap_draw` in `runtime/portable/d3d8.c`.
It applies at the plain pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`. Its first form is commit `c99668e` on branch `kuluu/fog-light-drawlog-20261203`.
The `lightpos` line was added later. The `xi-ref-fog` build does not print it until you apply this patch again and rebuild.
The source clone and Mac mini build are in `/Volumes/Kuluu/src/xi-ref-fog`.

Each draw in an `FFXI_DRAWLOG` capture gains three lines:

- `fogrs en .. table .. vertex .. range .. start .. end .. density .. color .. lighting .. ambient ..`: render states 28, 35, 140, 48, 36, 37, 38, 34, 137 and 139 as the game set them.
- `lightpos <n>` and one `[<index> pos <x y z> range <f> atten <a0 a1 a2>]` per enabled light. It stands before `lights`.
- `lights <n>` and one `[<index> type <t> diffuse <r g b> dir <x y z>]` per enabled light. Type 1 is point, 2 spot, 3 directional. The direction is in world space.
- `scripts/pair_draw_lights.py` pairs these lines with the Kuluu `draw_lights` reply.

Copy `build/` and `generated/` from the submodule, then run `build/venv/bin/python tools/build_posix.py app --game <install>`.
Launch with `FFXI_DRAWLOG=<private absolute path> scripts/run-reference.py --reference-root <clone> --reference-profile baseline`.
Create `<path>.go` to capture one frame. The launcher has no marker for this patch.
The scene-light record behind the directional scene light is described in `docs/scene-light-record-20261203.json`.

## Material draw log

`drawlog-material.patch` (sha256 `ba992ba6...2210419d`, see `drawlog-material.json` and Bead `kuluu-next-dwfc.8.3`) changes only `cap_draw` in `runtime/portable/d3d8.c`.
It applies on top of `fog-light-drawlog.patch`. It is commit `ec89020` on branch `kuluu/drawlog-material-20261216` in `/Volumes/Kuluu/src/xi-ref-fog`.

Each draw gains a `mat` line: the material diffuse, ambient and emissive, and render states 141, 145, 147 and 148.
Draws with vertex shader handle 0x152 and a 36-byte stride also gain a `vcolor` line with the byte range of the vertex diffuse colour.

## TEXTUREFACTOR and matrix draw log

`drawlog-tf-matrix.patch` (sha256 `952e85e0...1d5a7d12d`, Beads `kuluu-next-fk50.109` and `kuluu-next-y6mp`) changes only `cap_draw` in `runtime/portable/d3d8.c`.
It applies on top of `drawlog-material.patch`. It is commit `1a0bd9a` on branch `kuluu/drawlog-tf-tss1-20261219` in `/Volumes/Kuluu/src/xi-ref-fog`.

- Each draw line gains `tf <TFACTOR> zbias <rs47> tss1 <op>(<arg1>,<arg2>) a<op>(<arg1>,<arg2>) cull <rs22>`, as `drawlog-frames.patch` gives.
- A non-`rhw` draw also gains `wm` and `vm`: the 16 world and view matrix floats, row by row.
- For the weather sky pass the view matrix is identity. `wm` then holds the camera rotation, so it changes with camera pitch and yaw.

Relink after a host change with `python3 scripts/reference_host_relink.py <clone>`. It skips the translator, which the clone's venv cannot run on the SMB volume.

## Model draws

`model-draws.patch` (sha256 `b4c1483e...2a664b`, see `model-draws.json` and Bead `kuluu-next-vxne.15`) records which actor models the reference calls in each frame.
It applies at the plain pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` and on top of `fog-light-drawlog.patch`. It is commit `4b0789e` on branch `model-draws`.
The source clone is in `/Volumes/Kuluu/src/xi-ref-modeldraw`. It builds and runs live (smoke check 2026-12-05, `kuluu-next-x1vs`).

- `meta/builds.json` gains five 2026-11-02 addresses: the two actor model call return sites, the per-frame model counter and limit, and the primitive count offset.
- `host/addons/model_draws.c` sets the existing `model_draw` hook for a requested number of frames, then removes it.
- Each call records its site, actor, model, counter, limit and stored primitive count. It also records the entity map index, server id and name it joins.
- Each frame also records the entity map indexes that have an actor, so actors that the budget skips show as `not_called`.
- Lua `xi.models.info()`, `capture(n)`, `state()` and `frames()` expose the record.

Copy `build/` and `generated/` from the submodule, then run `build/venv/bin/python tools/build_posix.py app --game <install>`.
Launch with `scripts/run-reference.py --reference-root <clone> --reference-profile baseline`. The launcher has no marker for this patch.
Read four frames with `python3 scripts/reference_model_draws.py --port <control port> --reference-root <clone> --frames 4 --option 0x3c --option 0x3e`.
The tool checks the code words at the hook and call sites before it arms the capture. It refuses a build without the patch.
The Kuluu side is the key-drive query `{"query":"model_draws"}`. It lists the actors whose meshes are in the main camera's visible list.

## Consecutive draw-log frames

`drawlog-frames.patch` (sha256 `1f44cbf4...1bc56c36`, see Bead `kuluu-next-w7r7.82`) changes only `cap_present` and `cap_draw` in `runtime/portable/d3d8.c`.
It was applied to a clone of the `reference-november` worktree of the plain pin. It does not change behaviour without `FFXI_DRAWLOG`.

- It removes the one-in-30-frames gate, so a capture starts on the first frame after `<path>.go` appears.
- `FFXI_DRAWLOG_FRAMES=<n>` writes `n` consecutive frames into one file. Each frame starts with a `frame <counter>` line.
- Each draw line gains `tf <TFACTOR> zbias <rs47> tss1 <op>(<arg1>,<arg2>) a<op>(<arg1>,<arg2>) cull <rs22>`.
- A non-`rhw` draw also gains `wsc <x y z>`, the column lengths of the world matrix, so particle scale is readable.
- A draw from a vertex buffer with a diffuse element gains `dif0 <ARGB>`, the first vertex colour.

Rebuild only the host after the change: run `compile_stale` from `tools/build_posix.py` for the host sources, link `host64`, copy it into the app bundle, and sign it ad hoc.
Launch with `FFXI_DRAWLOG=<private absolute path> FFXI_DRAWLOG_FRAMES=40 scripts/run-reference.py --reference-root <clone> --reference-profile baseline`.
Forty frames of a busy field scene take about 45 MB. Keep the captures out of Git.

## Texture stages and vertex colour in the draw log

`drawlog-stages.patch` (sha256 `d8f99896...3889c8d`, see Bead `kuluu-next-w7r7.156`) changes only the draw log in `runtime/portable/d3d8.c`.
It applies to commit `1a0bd9a` of the clone `/Volumes/Kuluu/src/xi-ref-fog`. It is commit `7dc1469` on branch `kuluu/drawlog-stages-20261224` there.

- Each draw gains one `stage<i>` line for every enabled texture stage: operations, arguments, coordinate source, address modes, texture and matrix.
- A fixed-function draw from a vertex buffer with a diffuse element gains the lowest and highest vertex colour.
- The projection line gains its depth terms.

Rebuild only the host, as the section above describes.

## Direct3D 8 single precision

`d3d8-single-precision.patch` (sha256 `370218b3...e0f2083`, see Bead `kuluu-next-zfiw`) changes only `IDirect3D8_CreateDevice` in `runtime/portable/d3d8.c`.
It selects 24-bit x87 precision on the calling thread unless the game passes `D3DCREATE_FPU_PRESERVE`.
It is a candidate fix for the endless Tab walk between two actors on one spot.

It passes `git apply --check` and a C syntax check at pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`. It is not built or run.
Do not use it for baseline evidence. It changes the rounding of all x87 arithmetic on the game's main thread, and stored evidence was taken without it.
Adopt it only after the comparison plan in the Bead passes.
