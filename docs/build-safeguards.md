# Selected build safeguards

These checks restore three concrete safeguards without importing the original harness.
They change build verification only. They do not change client behavior or plugin ownership.

Run the blocking-policy probe:

```sh
python3 scripts/check-blocking-policy.py
```

`clippy.toml` defines forbidden blocking methods for modules that deny `clippy::disallowed_methods`.
The probe checks aliases, path joins, dedicated-worker exceptions, and code outside those modules.
CI runs it before workspace Clippy.

Run mandatory regression contracts:

```sh
python3 scripts/check-contracts.py
```

The runner requires ten exact test names before executing them with `--include-ignored`.
It uses the existing native-window feature selection for rendering and client contracts.
The remote-passenger contract now belongs to `view_native::grounding`.
CI runs these contracts before ordinary workspace tests.

Run conformance against each local installation:

```sh
python3 scripts/check-installs.py --require-install
python3 scripts/check-installs.py --root /absolute/path/to/FINAL_FANTASY_XI --require-install
```

The runner discovers registered roots through `ffxi_dat::install::list()` using the restored `dat-installs` example.
It adds explicit roots and `FFXI_DAT_PATH`, resolves symlinks, and removes duplicates.
It rejects invalid roots, clears `FFXI_DAT_OVERLAYS`, and stops when a suite fails.
Each root runs DAT tests, session install conformance, rendering install conformance, and fishing-pose tests.
Without roots, it reports a skip. `--require-install` makes missing assets a failure.
CI has no game assets; installation conformance remains a local check.
These suites retain existing skips for unsupported scenarios.
A successful runner does not prove every asset-dependent assertion ran.

## Source reuse

`clippy.toml`, `scripts/check-blocking-policy.py`, and `ffxi-dat/examples/dat-installs.rs` come from the original Kuluu repository.
The [import manifest](build-safeguards-import.json) records their source commits and input hashes.
The example's documentation now names the new runner. Other imported file contents are unchanged.
Copyright remains with the Kuluu contributors under GPL-3.0-or-later; see the root `LICENSE`.
The contract runner preserves the original required test selection with the updated grounding module path.
The install runner preserves the original suite selection and adds strict explicit-root validation.
No Git hooks, Stop hooks, or nightly configuration are installed by these checks.
The contract and install runners also perform [target cache maintenance](storage-hygiene.md) before and after their Cargo session.
