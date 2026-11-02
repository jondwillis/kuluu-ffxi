# Existing application baseline

The existing Kuluu application replaces the minimal native prototype.
The original checkout at `/Users/jon/src/ffxi` remains unchanged.

## Source and scope

The source baseline is `277aaa1e509d49fc517db96c194d389cc0d0f4f4` from `https://github.com/jondwillis/kuluu-ffxi`.
The import captures working-tree files. It does not assert that the original checkout was clean.
The [manifest](baseline-import-manifest.json) records individual source hashes and the 16-crate dependency closure.

The application retains its Feathers launcher, Bevy layouts, rendering, asset readers, networking, and session code.
Required build inputs come from LandSandBoat revision `73e015192696e3208d0e3af46215db8fc79fb49c`.
Only required server inputs are retained. This is not another server checkout.
Zone settings support build scripts; NPC tables support retained fixture tests.
Unused monster and region tables are excluded.
Three existing library patches remain: `cab`, `recastnavigation-rs`, and `bevy_framepace`.
The AltanaListener track-name catalog retains its existing attribution and licensing qualification in [LEGAL.md](../LEGAL.md).
The font license and library licenses remain beside their sources.
No retail game assets, credentials, generated game code, historical backlog, or agent harness are imported.

## Initial simplification

The workspace builds only `kuluu` by default.
It uses stable Cargo without nightly compiler backends, feature-unification overrides, or machine-specific linker configuration.
Development builds optimize application code at level 1 and dependencies at level 3.
Use `cargo build --release` for release optimization. Unoptimized builds are not the default runtime workflow.
The release destination remains `jondwillis/kuluu-ffxi`.
Native packaging scripts, MSI metadata, cargo-dist settings, and the upstream update checker are retained.
The original removal assumed a different release destination; that assumption was incorrect.
CI and WASM release workflows migrated separately in commit `862aa3a`.
Selected [build safeguards](build-safeguards.md) restore blocking-call policy, mandatory contracts, and per-install conformance.
Imported application tests, including updater tests, remain available.
Login actions use Bevy's `AccessibleLabel`, following the pinned Feathers example.
This replaces missing accessible names without adding a custom labeling system.
Bevy 0.20 text editing lacks password masking; the existing masked text field remains for now.

The prototype source is archived under ignored `artifacts/baseline/prototype-src`.
Its verified certificate pinning is reused by the local launcher.
Its Unicode caret fix, masked-field clipboard restriction, and widget tests are retained.
Its private credential-file interface prefills the existing login form without exposing passwords in process arguments.
The local script supplies trial ports, selects the reference retail install, and mutes audio by default.
Use `--game` to select another local install.
The application still supports its existing direct launch and saved profiles.
Certificate pinning applies to the initial local connection; switching profiles uses the inherited authentication policy.

The stable local application identity remains:

- Bundle identifier: `org.kuluu.local-client`
- Bundle: `artifacts/network/Kuluu Local.app`
- Executable: `Contents/MacOS/kuluu-client`

## Verification boundaries

The earlier prototype demonstrated local authentication, roster retrieval, and character selection.
Those results do not establish correctness of this imported application.
The pinned executable reference remains unchanged.
Rendering, gameplay fidelity, retail support, and cross-platform behavior require separate evidence.

## Verified local run

On 2026-10-26, the optimized stable development build opened under the existing app identity.
The local session reached zone 100 with Cleanup and live server packet updates.
The rendered capture showed 48 FPS. This single sample is not a performance benchmark.
The app remained open with `--mute`.

Focused checks passed: 90 launcher tests, three widget tests, one certificate-pin test, formatting, and launcher configuration checks.
CUA attachment and combined screenshot calls intermittently timed out. A screenshot-only capture succeeded.
Sampling showed active rendering rather than a frozen main thread. The capture issue remains unexplained.
Evidence is local and ignored under `artifacts/baseline/`, including `verification.json` and `in-zone.png`.

## Navigation and example cleanup

The import manifest remains the historical source snapshot, not a current file inventory.
The original source identities and licenses remain applicable to moved code.
`ffxi-zone` now owns the unchanged zone tables, transition generator, and their tests from `kuluu-nav`.
It requires no pathfinding, image decoding, or HTTP libraries at runtime.
`kuluu-nav` owns the navigation interface and a default-enabled `grid` feature.
`ffxi-nav-recast` owns Detour loading and queries. Its default-enabled `asset-loading` feature adds cache and HTTP acquisition.
Both navigation libraries support builds without their default features.
The application retains existing navigation defaults; this refactor does not establish original-client behavioral parity.

`WorldPlugins` composes movement, entity grounding, navmesh acquisition, and debug rendering.
Grounding retains its existing ordering after entity updates and before the chase camera.
Navmesh state resets on leaving gameplay. Debug drawing runs after zone mesh replacement.
Disabling the overlay plugin does not remove grounding, movement, or navmesh consumers.
The session reactor still owns its planner and PNG fallback separately from the application's query mesh.
Mesh acquisition remains synchronous, as in the imported baseline; this cleanup does not resolve possible download stalls.

The 108 examples in `ffxi-actor`, `ffxi-audio`, `ffxi-dat`, `ffxi-event`, `kuluu-render`, and `kuluu-session` were removed.
No retained packaging script or CI input referenced those programs, and they contained no Rust test functions.
Library tests remain. The native `zz-field-walk` and `dev-diagnostics-capture` examples remain for movement replay and rendered diagnostics.
Recover other research programs from the recorded source baseline when a concrete investigation requires them.

[Rerecast](https://github.com/janhohenheim/rerecast) is a candidate for future mesh generation.
Its inspected Bevy integration targets Bevy 0.19; this workspace uses Bevy 0.20.
Generation does not replace the existing Detour file reader and path queries by itself.
Adoption requires compatible integration, collision-source selection, and path-query validation before replacing the current backend.
