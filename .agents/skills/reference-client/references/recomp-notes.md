# Reference recomp notes

Read this file when you pick a reference build or tree, read guest addresses, sample motion, or start a character-creation trial.
A wrong build identity gives silent garbage, so check it first.

## Contents

- [Which generated tree to read](#which-generated-tree-to-read)
- [Isolated reference variants on the Mac mini](#isolated-reference-variants-on-the-mac-mini)
- [Observation techniques](#observation-techniques)
- [Character creation](#character-creation)
- [Addon packet handlers](#addon-packet-handlers)

## Which generated tree to read

- For game `30261102_0` (pin `4cb22de`), read recomp C and take guest addresses from `build/reference-november/generated` (2026-11-02, DLL sha256 `9ffe724c...`).
- On the MacBook, `reference/xi-on-anything/generated` is the 2026-09-03 image. Its addresses do not match the baseline.
  On the mini, `build/reference-november` is absent and `reference/xi-on-anything/generated` is the November image (2026-12-12).
  `reference_readback.py` and `run-reference.py` pick the baseline tree when it exists and fall back to the submodule.
  `scripts/reference_function.py` picks the tree by the game build in `reference/baseline.json` and refuses any other.
  September addresses read garbage in live observers (`zdd.29.35` lost a day to this; `survey-ep1` hit it again).

## Isolated reference variants on the Mac mini

Both variants are clones of the pin with a small patch. They are separate roots, so the baseline reference stays unchanged.
Pass the root with `--reference-root`. Build with `build/venv/bin/python`, because system `python3` lacks capstone.

- **Aspect off:** `/Volumes/Kuluu/src/xi-ref-aspect` is pin `4cb22de` plus `artifacts/reference-aspect-off/reference-aspect-off.patch` (sha256 `d636d862...2761ceef`; `host/host64.c` only).
  `FFXI_ASPECT=off` (or `--aspect off`) stops the host's per-frame `fix_aspect`, so Config > Misc. 2 Background Aspect Ratio shows. The default is unchanged.
  App sha256 `d8eb7d98...a5d72816`, game `30261102_0`. Launch: `FFXI_ASPECT=off python3 scripts/run-reference.py --reference-root /Volumes/Kuluu/src/xi-ref-aspect --accept-agreement`.
  Confirm the `client.log` line `aspect ratio: off; the scene keeps the game's shape`.
  It was built but never launched. Use it only for `kuluu-next-vxne.6.1`.
- **Silent instrumented audio:** `/Volumes/Kuluu/src/xi-ref-audio` is pin `4cb22de` plus two patches from `scripts/reference-patches/`, applied in order:
  - `silent-sound-diagnostics.patch` (sha256 `2d842690...e82a73ae`);
  - `silent-sound-volume-log.patch` (sha256 `8a543464...0e96c7`), which logs `volume buf=N playing=P vol=<hundredths dB>`.

  App sha256 `30aaa625...a52cdfe`, game `30261102_0`.
  - On the MacBook the same build is `build/reference-sound-log` in the main checkout, built 2026-12-27.
  - Rebuild: clone the submodule, check out `4cb22de`, `git apply` both patches, and rsync `build/` and `generated/` from the `reference_root` that `reference/baseline.json` names.
    Then run `<main checkout>/reference/xi-on-anything/build/venv/bin/python tools/build_posix.py app --game <main checkout>/build/game-installs/30261102_0`; the copied `build/` has no Python environment. The first build takes about 10 min; later builds are incremental.
  - Launch: `FFXI_SOUND_LOG=1 XI_CONTROL_PORT=<leased> python3 scripts/run-reference.py --reference-root /Volumes/Kuluu/src/xi-ref-audio --silent-audio --credentials <ref login> --character <name>`.
    Wait for `[run-reference] verified silent audio sink startup`.
  - Log format: `[sound] t=<epoch ms> open <file> handle=`, plus play and stop with an FNV hash, and volume.
    Music streams reopen `music###.bgw` about every 280 ms. SE buffers are 196608-byte rings, so hashes do not identify sounds. Use file opens.
  - Sound call chain (game 30261102_0): a positional effect starts in `0x10036FA0` or the emitter `0x10037020`, and `0x10036C70` computes its volume. The footstep handler is `0x100D4BC0`. Scheduler command `0x78` is a sound stage of KO routines, not the walking step.
  - Collapse the log with `artifacts/survey-c8a2/wn/drv/snd.py LOG [SINCE_MS]`.
  - Kuluu silent pairing: use a private `HOME` with `Library/Application Support/kuluu/audio.json` `{master:0.0}` and `graphics.json`.
    Run `run-client.py --sound --graphics-profile saved` with `RUST_LOG=info,audio=info`. `sfx requested` still logs (`volume=0.0`).
    Kuluu baseline movement is `numpad8`, not W.

- **Sound file opens without the instrumented build:** the baseline app logs each overlaid file open as `[dats] <guest path> -> <host path>` when `FFXI_DATS_TRACE=1`.
  Pass one more `--dats <dir>` whose `sound`, `sound2`, ... entries link to the game's sound folders. `run-reference.py` has no flag for it, so wrap it and append to the `os.execv` command.
  Timestamp stderr lines as they arrive. Music and SE files open only with a real audio device, so launch with `--sound` (audible).
  `artifacts/implement-3417-w9/party/runref.py` and `stamp.py` do this (`kuluu-next-f6s0.19.22`).

## Observation techniques

- For motion or contact evidence, sample once per frame with a Lua observer on the control port.
  Use `xi.events.on('frame')` and `xi.game.entity(1024,'Movement.LocalPosition.X'|'.Y'|'.Z')` plus `'Heading'`. Example: `artifacts/0cy9-ref/obs.lua` and `run.py`.
  Polling `state` at 10 Hz aliases. It hid a per-frame 0.17 in/out cycle at walls (`kuluu-next-0cy.9`).

## Character creation

- Reference character creation needs PlayOnline Viewer dictionaries. The host mounts `<game>/../PlayOnlineViewer`.
  Without `data/dic/vulgar2.dic` and `entryz.dic`, the local name filter fails and every name shows `FFXI-3322` before any lobby packet.
- Copy both files from `~/Library/Application Support/kuluu/installs/retail/SquareEnix/PlayOnlineViewer/data/dic` into `<trial>/PlayOnlineViewer/data/dic`.
  `artifacts/parity-survey-61fc/w17/ref.py --viewer-dic` does this. `scripts/prepare-reference-viewer.py` prepares the viewer namespace.
- The name check reads only `entryz.dic`; `vulgar2.dic` feeds the chat filter. The 3322 box then shows at the Gold World Pass Enter.
- On the mini, `build/game-installs` has no viewer sibling. Pass `--game` to a private namespace, such as `artifacts/survey-67d9-w35/pg/30261102_0`.
  [lobby provider notes](../../../../docs/lobby-provider.md#ffxi-3322-at-the-pass-stage-with-no-0x22-kuluu-next-f6s03215) give the trace.
- The trial server's `CLIENT_VER` warning is harmless (`VER_LOCK 2`).

## Addon packet handlers

Observed on `build/reference-october` (pin `feca21f`, 2026-11-10). Recheck on the November build before you rely on it.

- An addon `xi.events.on('packet_in')` handler that returns `true` does NOT stop the client from processing incoming `0x034`, `0x052`, or `0x05C`.
  The handler runs and counts, but the event still opens. Do not use it to hold client states.
- LSB sends the `0x052` event release for every `0x05B` update from C++. It does not depend on the Lua `onEventUpdate` reply.
- Native chat commands are limited to 120 bytes. Split long `!exec` restore lines and verify them before shutdown.

## Call a translated function as an oracle

`scripts/recomp_oracle.py` compiles one translated function of the baseline tree, with its direct callees, and calls it.
Use it for a pure computation: a formula, a calendar value, a label rule. It answers more inputs than a live trial.

- `recomp_oracle.py 10103c60 --args 3600` prints the registers. `--reg`, `--memory`, `--read`, `--out` set up and record a call.
- It stops on an indirect call or import, unmapped memory, a write to the image, or an endless loop.
- `--stub address=return:popped:recorded` replaces a callee that is not pure, and logs its stack arguments.
  A draw callback becomes testable when stubs stand for its lookups and its print call. Each table lists its stubs.
- It cannot run a function that needs zero-filled globals, constructed objects or vtables you do not supply with `--memory`.
- `scripts/recomp_oracle_compare.py` holds the comparisons with Kuluu. Add a case there, with Kuluu's side restated from its source.
- A table is evidence for that pin and game build. It holds inputs and outputs only, and it moves no scorecard row.
- The generated C stays under `build/recomp-oracle/`. Never commit or quote it.
