# Render crates

`kuluu-render` is split into seven layer crates and a thin top crate. An edit recompiles its layer and the layers above it.
Edit and test the layer crate, not `kuluu-render`.

## Crates

Line counts come from `python3 scripts/render_layers.py` and change with each commit.
"May depend on" is the `may_use` table in `scripts/render-layers.json`. A dependency outside that table is an error.

| Crate | Holds | Lines | May depend on |
|---|---|---|---|
| `kuluu-render-core` | Contracts: components, snapshot adapters, entity table, shared settings and config values, Vana'diel time, test fixtures | 11K | none |
| `kuluu-render-gfx` | DAT to GPU assets (`dat_mzb`, `dat_mmb`, `dat_d3m`), materials, render passes | 28K | core |
| `kuluu-render-ui` | UI kit: element atlas, fonts, style tokens, menu navigation, catalogue art, byte-space UI | 27K | core |
| `kuluu-render-actors` | Actor rendering, looks, skeletons, motion, stance | 48K | core, gfx |
| `kuluu-render-effects` | Particle simulator, routine scheduler, audio, weapon and weather particles | 49K | core, gfx, actors |
| `kuluu-render-world` | Zone features, doors, weather, sky, camera, cutscene, picking, nameplates | 31K | core, gfx, actors, effects, ui |
| `kuluu-render-windows` | The `hud` module and the game's windows and panels | 131K | core, ui |
| `kuluu-render` | `lib.rs` plugin groups, composition tests, re-exports of every old module path | under 3K | all of the above |

`kuluu-render-windows` and the world-side crates (gfx, actors, effects, world) never depend on each other.
They meet through contracts in `core` and system ordering in `kuluu-render`.
This keeps a HUD edit from rebuilding the world, and a world edit from rebuilding the HUD.

`forbidden_closure` in `scripts/render-layers.json` also bars `ffxi-event` from the normal dependency closure of `kuluu-render-windows`.
`render_layers.py` fails on it. Share such a type through `ffxi-vocab`, as `CastingTimeReadout` is. Add later pairs to that list.

## Fix a wrong-way reference

`python3 scripts/render_layers.py --zero` exits 1 when a module uses a module in a layer that its own layer may not use.
Use the first pattern that fits. Each one keeps consumers dependent on contracts.

1. Reassign the module. Change its layer in `scripts/render-layers.json` and move the file with the map.
2. Sink the type. Move a data type, constant, or `SystemSet` to the lowest crate that both sides see.
3. Invert the call. An upward function call becomes a Bevy message or observer that the upper crate handles.
4. Order in the top crate. A cross-layer `.after(system)` becomes a named `SystemSet` in `core`, configured in `kuluu-render/src/lib.rs`.

Do not add a trait or a generic only to break an edge when pattern 2 works. Do not change behavior in an inversion.

## Add a module

1. Pick the lowest layer whose dependencies cover what the module uses.
2. Add the file to that layer crate's `src/` and declare it in that crate's `lib.rs`.
3. Add `"<module>": "<layer>"` to `modules` in `scripts/render-layers.json`.
   A module with no entry fails `render_layers.py` and `check-source-shape.py`.
4. Add `pub use kuluu_render_<layer>::<module>;` to `kuluu-render/src/lib.rs`, so the old path resolves.
5. Run `python3 scripts/render_layers.py --zero`. It also checks the `Cargo.toml` edges of each layer crate.

A module that composes plugins from several layers, such as a composition test, has layer `top` and stays in `kuluu-render`.
To add a new layer crate, add it to `layers` with its `may_use` list, then add its `sources` entry.

## Shared test fixtures

A crate that exports fixtures for other crates' tests has a `test-support` feature.
Fixture modules use `#[cfg(any(test, feature = "test-support"))]`, as `kuluu_render_core::test_support` does.
Each layer crate lists the `test-support` feature of each crate below it. Its `dev-dependencies` enable that feature.
`kuluu-render` forwards `test-support` to every layer crate.
Do not enable `test-support` in a normal dependency: fixtures stay out of release builds.

## Old paths to new paths

`kuluu_render::<module>` still resolves for every module. Code outside the render family needs no change.
Only a file path moves: a module `kuluu-render/src/<module>.rs` is now `kuluu-render-<layer>/src/<module>.rs`.
Find the layer in `scripts/render-layers.json` under `modules`. A directory module moves as a whole.

| Old path | New path |
|---|---|
| `kuluu-render/src/hud/chat_panel.rs` | `kuluu-render-windows/src/hud/chat_panel.rs` |
| `kuluu-render/src/dat_mmb.rs` | `kuluu-render-gfx/src/dat_mmb.rs` |
| `kuluu-render/src/ffxi_actor_render.rs` | `kuluu-render-actors/src/ffxi_actor_render.rs` |
| `kuluu-render/src/camera.rs` | `kuluu-render-world/src/camera.rs` |
| `kuluu-render/src/components.rs` | `kuluu-render-core/src/components.rs` |

Dated research notes keep their old paths. Read them with this map.

## Test and build

- Per edit, run `python3 scripts/cargo.py test -p kuluu-render-<layer> --lib <filter>` for the layer you edited.
- Run `python3 scripts/cargo.py check -p kuluu-render-<layer>` while you edit.
- `python3 scripts/changed_crates.py` names the changed layer crates, the layers that use them, and `kuluu-render`.
- `python3 scripts/ci_gate.py --stage render-layers` runs the layer check that CI runs.

## Measuring cascades

`python3 scripts/build_cascades.py` reports which lowest workspace crate starts each compile cascade.
It reads the compiler-cache event log and groups compiles (`miss` and `passthrough`) by cache session.
The lowest crate of a session is the compiled crate whose workspace dependents hold the most compile hours, not the crate of least depth.
It prints, per lowest crate: sessions, multi-root sessions, workspace compile hours, other hours, and the hours in `kuluu` and `kuluu-render-windows`.
A multi-root session is a cold build or separate edits, not one cascade. Other hours are compiles outside the lowest crate's dependents.
Options: `--since`, `--until` (default the last 24 hours), `--json`, and `--worktrees-only`.
One session can span several Cargo runs, so treat the attribution as an upper bound.
