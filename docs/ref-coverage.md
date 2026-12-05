# Reference function coverage

Bead `kuluu-next-f6s0.69`. Tool: `scripts/ref_coverage.py`. Tests: `scripts/test_ref_coverage.py`.

## Method

- The coverage build is a clone of the reference tree in `build/coverage/tree`. The submodule stays unchanged.
- `XI_CFLAGS` carries `-fsanitize-coverage=func,trace-pc-guard`, an allowlist, and a force-included Kuluu header.
- The allowlist limits guards to `generated/ffxi`. It needs `fun:*` next to `src:`, or nothing is enabled.
- The header defines weak guard callbacks. A first hit clears the guard and names the function with `dladdr`.
- Runtime and host functions are dropped at record time. Only `ffxi_<addr>` names are kept.
- The dump goes to `$XI_COV_OUT` at exit and on `SIGUSR1`. The `SIGUSR1` handler is not async-signal-safe.
- `$XI_COV_BUILD` stamps the build identity into the dump header.

## Commands

```
python3 scripts/ref_coverage.py prepare
python3 scripts/ref_coverage.py recipe --game <FINAL FANTASY XI folder> [--run]
python3 scripts/ref_coverage.py merge dumps/*.txt --out build/coverage/<build-id>/hits.json
python3 scripts/ref_coverage.py report build/coverage/<build-id>/hits.json \
    [--linked census-functions.json] --out docs/reference-coverage-<date>.json
```

Keep dumps and `hits.json` out of Git. Commit only the summarized report.
`merge` refuses dumps from different builds unless `--allow-mixed` is given.
Without symbol names, `merge --symbols <nm -n output>` resolves `@0x` lines.

## Report

- Unexecuted set is every generated function minus the hit set.
- Clusters are connected components of direct-call edges among unexecuted functions.
- A cluster with a caller in the hit set is live. It ranks above dead candidates, then by reach from hit functions, then by size.
- A cluster with no inbound edge at all is a dead-code candidate.
- Calls through the dispatch table are not edges. A dead candidate may be reached indirectly.
- `--linked` marks census-linked functions, one name or address per line or as a JSON list.

## Verified

- Unit tests cover the census parse, clustering, ranking, and a compiled program using the real header.
- `census` lists the generated functions present in this checkout.

## Remaining

- Run the recipe against a full generated tree and game folder. The checked-out tree may hold only part of the translation.
- Confirm `dladdr` names the functions in the host64 PIE on macOS. On Linux, link with `-rdynamic` or use `--symbols`.
- Check that the control-port shutdown path reaches `exit` and so runs the dump.
- Produce the census-linked function list from the census surfaces.
- Hook the verify launch profile to opt into the coverage binary and write per-trial dumps.
- Record the fixed replay corpus run, the first accumulated report, and hand triage.
- Later: basic-block coverage for subsystems that look complete.
