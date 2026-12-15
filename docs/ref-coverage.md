# Reference function coverage

Bead `kuluu-next-f6s0.69`. Tool: `scripts/ref_coverage.py`. Tests: `scripts/test_ref_coverage.py`.

## Method

- The coverage build is a clone of the baseline reference root (`reference/baseline.json`) in `build/coverage/tree`.
  The source tree and the submodule stay unchanged. A worktree run uses the main checkout's `build/coverage`.
- `generated/all` holds `FFXiMain.dll` as `f_<addr>`. `generated/ffxi` holds `FFXi.dll` as `ffxi_<addr>`.
  Split and patched variants carry a suffix, such as `_body`, `_sel`, or `_p_<addon>`.
- `XI_CFLAGS` carries `-fsanitize-coverage=func,trace-pc-guard`, an allowlist, and a force-included Kuluu header.
- The allowlist limits guards to `generated/all` and `generated/ffxi`. It needs `fun:*` next to `src:`, or nothing is enabled.
- The header includes no system header. A force-included `unistd.h` broke `runtime/portable/vfs.c`, which has its own static `dup`.
  Libc calls go through asm-labelled names with an `xi_cov_` prefix; the host already defines `xi_raise`.
- The header defines weak guard callbacks. A first hit clears the guard and names the function with `dladdr`.
- Runtime and host functions are dropped at record time. Only `f_<addr>` and `ffxi_<addr>` names are kept.
- The dump goes to `$XI_COV_OUT` at exit, on `SIGUSR1`, and on `SIGTERM` or `SIGINT`. These handlers are not async-signal-safe.
- A constructor installs the handlers before `main`, so SDL leaves `SIGTERM` and `SIGINT` alone. SDL's handlers end in `_Exit`, which skips the dump.
  The window close button and Cmd+Q also reach `_Exit` and write no dump.
- `$XI_COV_BUILD` stamps the build identity into the dump header.

## Commands

```
python3 scripts/ref_coverage.py prepare
python3 scripts/ref_coverage.py recipe --game build/game-installs/30261102_0 \
    --python <python with capstone and pefile> [--ref <tree>] [--run]
python3 scripts/ref_coverage.py merge dumps/*.txt --out build/coverage/<build-id>/hits.json
python3 scripts/ref_coverage.py report build/coverage/<build-id>/hits.json \
    [--linked census-functions.json] [--clusters N] --out docs/reference-coverage-<date>.json
```

`recipe --run` builds the `app` target on macOS (`host64` elsewhere) at nice 10. A full build took about 6 min on the MacBook.
Launch the build with the opt-in `--coverage` (or `XI_COVERAGE=1`) on `scripts/run-reference.py`:

```
XI_CONTROL_PORT=<leased> python3 scripts/run-reference.py --coverage --credentials <leased> --character <name>
python3 scripts/stop_client.py --reference-port <leased>
```

- It runs `build/coverage/tree` of the main checkout, also from a worktree, and prints `coverage dump: <path>`.
- It sets `XI_COV_BUILD` to `cov-<pin>-<game>` from `reference/baseline.json`.
- It sets `XI_COV_OUT` to `build/coverage/<build-id>/<actor>-<UTC time>-<pid>.txt`, one file for each launch.
- It refuses to start when the tree or the `<build-id>` folder is missing, or when `--reference-root` or `XI_REFERENCE_ROOT` is also set.
  The existing game-hash check refuses a `--game` that does not match the tree.
- Without the opt-in, nothing changes.

Keep dumps and `hits.json` out of Git. Commit only the summarized report.
`merge` refuses dumps from different builds unless `--allow-mixed` is given.
Without symbol names, `merge --symbols <nm -n output>` resolves `@0x` lines.

## Replay corpus

`scripts/ref_coverage_corpus.py` emits the fixed corpus as `pair_drive.py script` steps. `--digest` prints the sha1 of the steps, to compare corpus versions.
Triage and numbers: [reference-coverage-triage-2026-12-15.md](reference-coverage-triage-2026-12-15.md).

```
python3 scripts/synthetic_provider.py local any lock acquire     # slot N
python3 scripts/synthetic_provider.py local N creds jw-ref-login.json $PWD/build/<actor>/ref-creds.json
XI_CONTROL_PORT=<leased> python3 scripts/run-reference.py --coverage --accept-agreement \
    --credentials $PWD/build/<actor>/ref-creds.json --character <name> --server-ports <ports of slot N>
python3 scripts/ref_coverage_corpus.py > build/<actor>/corpus.jsonl
python3 scripts/pair_drive.py --side ref --ref-port <leased> script build/<actor>/corpus.jsonl
python3 scripts/stop_client.py --reference-port <leased>
```

- Start from a fresh login with the main menu closed. The menu cursor is shared by both pages and starts on row 0.
- The corpus covers the main menu pages, chat and slash commands, a held-mob fight, a Norg NPC talk, three zone changes and `/logout`.
  It leaves out Shut Down and Log Out menu rows.
- The run takes about 9 minutes. The `/ma Cure` and Zurim steps answer with error lines in the baseline; they stay as error paths.
- The character needs `gmlevel` 5 for `!pos`, `!spawnmob`, `!mobhere` and `!despawnmob`.

## Report

- Unexecuted set is every generated function minus the hit set.
- Edges are direct calls plus ref edges. `--no-refs` keeps direct calls only.
- A ref edge comes from a constant `0x<addr>u + RD` in a function's generated C:
  - A constant equal to a function entry (`meta/<dll>.<build>.meta.json`) is a callback edge.
  - A constant at a pointer slot starts a table. Every slot up to the first non-slot is an edge, so a constructor that stores a vtable reaches its methods.
  - Pointer slots are the relocated dwords of `generated/<dll>.unpacked.dll` whose value is a function entry.
- A live subtree is the unexecuted functions under their nearest hit caller, found by BFS from the hit set. A tie goes to the lowest address.
  Live subtrees rank by size. `entries` are the root's direct unexecuted callees.
- An uncalled subtree hangs from a function with no inbound edge. It runs only through an untracked dispatch, or not at all.
- `unreached_cycles` lists functions on cycles that neither the hit set nor an uncalled root reaches.
- `--linked` marks census-linked functions, one name or address per line or as a JSON list.
- Untracked dispatch: a table reached only through another table or a computed address, and handlers that the host registers.
  The unpacked images' relocation directories cover data sections only, so code relocations do not help. Code constants cover them instead.

## Verified

- Unit tests cover the census parse of both modules, the nearest-caller split, ref edges from a small PE image, and compiled programs using the real header.
  They also check the `SIGTERM` dump and that a source's own static `dup` still compiles with the header.
- 2026-12-15, MacBook: `recipe --run` built `build/coverage/tree` from `build/reference-november` (pin `4cb22de`, game `30261102_0`).
  The binary has 22532 generated functions: 22133 `f_` and 399 `ffxi_`.
- `dladdr` names the functions in the macOS host64 PIE, through its `-export_dynamic` link. The first dump has 5094 names and no `@0x` lines.
- `stop_client.py --reference-port` sent `/shutdown` in West Ronfaure. The client exited by itself (`exit code -14`) and wrote the dump.
- One login run (title, lobby, character select, zone-in to West Ronfaure) hit 5094 of 22532 functions.
  [reference-coverage-2026-12-15.json](reference-coverage-2026-12-15.json) holds the totals and the first 25 subtrees of each kind.
- That run has 44701 call edges and 43065 ref edges. 12264 unexecuted functions sit in 1116 live subtrees; the largest has 704.
  5170 sit in 3332 uncalled subtrees, 2778 of them single functions. 4 lie on unreached cycles.
  Without ref edges, only 4472 are live and 12963 are uncalled.

## Remaining

- Uncalled subtrees still hold 5170 functions. Tables reached through other tables, and host-registered handlers, would need more edges.
- On Linux, link with `-rdynamic` or use `--symbols`. Only macOS is checked.
- Produce the census-linked function list from the census surfaces.
- Add jobs, shops, events, synthesis and Mog House visits to the corpus, then rerun it.
- Later: basic-block coverage for subsystems that look complete.
