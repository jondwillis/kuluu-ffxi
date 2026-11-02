# Rust target cache maintenance

Use the workspace Cargo wrapper for local compilation:

```sh
python3 scripts/cargo.py build --locked
python3 scripts/cargo.py test -p kuluu-render --locked
python3 scripts/cargo.py clippy --workspace --all-targets --locked --no-default-features --features native-window -- -D warnings -A clippy::disallowed_methods
```

Preserve the Cargo arguments and feature selection required by your task.
The wrapper runs maintenance before and after Cargo. It returns Cargo's exit status.
Help and version requests perform no cleanup.
The contract and installation-conformance scripts also run maintenance around their Cargo sessions.
Direct `cargo` commands remain available, but bypass automatic maintenance.

Inspect the proposed cleanup without deleting files:

```sh
python3 scripts/target_hygiene.py
```

Apply it manually:

```sh
python3 scripts/target_hygiene.py --apply
```

## Cleanup policy

The default aggregate incremental-cache budget is 16 GiB.
Maintenance also reclaims incremental caches when available space falls below 32 GiB.
It considers host, cross-target, and nested cache profiles named `debug` below Cargo's resolved target and build directories.
This includes the existing `target/idx-check/debug` and `target/idx-test/debug` caches.
Larger eligible incremental caches are removed first, as complete directories.
The next changed compilation may take longer; existing compiled outputs remain reusable.

Maintenance preserves `deps/`, `.fingerprint/`, build-script outputs, final executables, and release caches.
It never uses file age to evict dependencies. Age indicates compilation time, not current usefulness.
It skips busy profiles without waiting and retries on the next maintenance pass.
A cache can exceed the budget during an active build. This is an opportunistic budget, not a filesystem quota.
If protected artifacts dominate disk usage, maintenance reports low free space without deleting them.

Example pruning is optional:

```sh
python3 scripts/target_hygiene.py --apply --examples-days 3
```

This deletes old example artifacts under idle debug profiles. Routine maintenance leaves examples intact.
Both thresholds are configurable through `--incremental-cap-gib` and `--min-free-gib`.
Set `KULUU_INCREMENTAL_CAP_GIB` and `KULUU_MIN_FREE_GIB` to change the automatic wrapper's thresholds.
These settings change maintenance policy without changing compiler flags or artifact identities.

## Safety and scope

The tool resolves Cargo directories using offline, locked metadata, without compiling workspace code.
The wrapper also recognizes `--target-dir`, `--manifest-path`, and `--config` overrides.
External workspaces, external cache directories, and symlinked cache paths are refused.
The tool therefore cannot clean the original repository at `/Users/jon/src/ffxi`.
An unsupported metadata configuration makes automatic maintenance skip; Cargo still receives its original arguments.

Deletion requires nonblocking exclusive locks on every existing Cargo profile lock:
`.cargo-build-lock`, `.cargo-lock`, and `.cargo-artifact-lock`.
A separate maintenance lock prevents duplicate cleanup passes using the same root.
Lock files remain in place. Recursive deletion uses Python's symlink-resistant implementation.
Cleanup supports recognized local POSIX filesystems; network and unrecognized filesystem sources are refused.
Other platforms can run Cargo directly while cleanup support remains unavailable.

The safety suite includes a real, dependency-free Cargo build held inside a build-script fixture.
It verifies that cleanup skips the active build.
After cleanup, another build must reuse the existing library without recompilation.

```sh
python3 -m unittest discover -s scripts -p test_target_hygiene.py
```

## Strategy and source references

This adapts the later `run_sweep` strategy from the original repository's `scripts/checks.sh`.
The [strategy manifest](target-hygiene-sources.json) records source hashes and commit identities.
The implementation uses Python and stable Cargo; no nightly flags, compiler-profile changes, Git hooks, or Stop hooks are installed.
It adds an aggregate budget, free-space pressure handling, metadata-based directory discovery, and explicit symlink checks.
It also recognizes the legacy and newer Cargo lock files and keeps example pruning optional.

Cargo documents the [build-cache layout](https://doc.rust-lang.org/cargo/reference/build-cache.html) as partly internal and subject to change.
Cargo's [layout implementation](https://doc.rust-lang.org/stable/nightly-rustc/src/cargo/compiler/layout.rs.html) defines the profile locks.
The integration test checks the installed Cargo version rather than relying only on those documents.
Cargo's [automatic cache collection](https://doc.rust-lang.org/cargo/reference/config.html#cache) covers its global download cache, not these compiled artifacts.

The initial investigation measured approximately 307 GiB in `target/`, including 89 GiB of incremental data.
An emergency, locked incremental cleanup restored approximately 76 GiB of available volume space.
That observation does not establish an exact physical saving: APFS sharing and concurrent filesystem activity affect free-space measurements.
