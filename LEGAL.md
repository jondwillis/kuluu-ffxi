# Legal notice and attribution

Kuluu develops a modern FINAL FANTASY XI client using a pinned executable reference.
This notice records project licensing, retained inputs, historical attribution, and unresolved provenance.
It does not certify legal compliance, distribution rights, or a clean-room process.

## 1. Affiliation and marks

Kuluu has no affiliation with, sponsorship by, or endorsement from Square Enix.
FINAL FANTASY XI, PlayOnline, and related names identify the game and services under study.
Their use does not transfer ownership of those marks or associated material.

## 2. Local game files and embedded inputs

The native renderer reads game DAT files from a local installation supplied by the user.
The launcher's default installation directory is outside this repository; an explicit game path can select another location.
See the [README](README.md) for installation instructions.
Use an installation you are authorized to use.

Compiled artifacts also embed vendored tables and catalog strings described below.
Some inputs are copied unchanged; others become generated Rust constants or binary tables.
An input's presence in a community repository does not establish its authorship or distribution rights.
This review does not establish that all repository history or release artifacts exclude game-derived material.

## 3. Project license

The workspace declares **GPL-3.0-or-later** for Kuluu's code.
See [LICENSE](LICENSE) for the GNU General Public License text and warranty terms.
Build inputs, dependencies, fonts, and retained reference code have separate licenses and notices.
The workspace declaration does not establish rights to distribute every input or derived artifact.

## 4. Current build and runtime inputs

The [build-input inventory](docs/build-input-provenance.json) records source hashes, reviewed input selectors, notices, and verification limits.
It covers all six current workspace build scripts.
It is a snapshot, not a complete dependency-license or rights audit.

| Generator | Retained inputs and generated products |
| --- | --- |
| [ffxi-proto](ffxi-proto/build.rs) | LandSandBoat packet definitions, enums, settings, zone IDs, cryptographic tables, compression tables, and auto-translate strings. |
| [ffxi-vocab](ffxi-vocab/build.rs) | LandSandBoat message, item, job, spell, ability, skill, status, transport, zone, and emote metadata. |
| [ffxi-zone](ffxi-zone/build.rs) | LandSandBoat zone identifiers and zone metadata for zone-line indexes. |
| [ffxi-dat](ffxi-dat/build.rs) | LandSandBoat `zone_settings.sql` and a source-coded formula for zone-to-DAT identifiers. |
| [ffxi-audio](ffxi-audio/build.rs) | AltanaListener track IDs, track names, and composer names; see section 6. |
| [kuluu](kuluu/build.rs) | Local Windows branding resources and target-triple metadata. Branding rights were not audited here. |

The LandSandBoat snapshot retains its [GPL notice](vendor/server/LICENSE).
All 634 selected server input files match hashes in the [baseline import record](docs/baseline-import-manifest.json).
That record reports server revision `73e015192696e3208d0e3af46215db8fc79fb49c`.
This comparison verifies local custody against that record, not upstream authorship or rights for every input.

`ffxi-proto` copies `compress.dat` and `decompress.dat` unchanged into its build output and embeds those bytes.
It also extracts a Blowfish table and emits auto-translate strings.
Its generator describes the dictionary source as a dump of retail `ROM/168/25.DAT`.
That description remains an upstream-source assertion; this review did not independently establish its lineage or redistribution permission.
Bead `kuluu-next-9kpq` tracks unresolved embedded-input provenance and rights.

`ROMFileMappings.xml` is not read by any current workspace build script.
POLUtils remains a historical format/source attribution in section 5.

At runtime, [ffxi-nav-recast](ffxi-nav-recast/src/fetch.rs) can fetch navigation meshes from [LandSandBoat/xiNavmeshes][xinav].
The fetch URL selects mutable `master`, rather than an immutable revision.
The upstream repository identifies its license as GPL-2.0.
That repository label does not independently establish rights for each downloaded or derived file.

## 5. Libraries, fonts, and reference boundaries

The root manifest patches three Rust packages to local copies:

| Component | Declared license and retained notice |
| --- | --- |
| `cab` 0.6.0 | MIT; [LICENSE](vendor/cab/LICENSE). |
| `bevy_framepace` 0.22.0 | MIT OR Apache-2.0; [MIT](vendor/bevy_framepace/LICENSE-MIT) and [Apache](vendor/bevy_framepace/LICENSE-APACHE). |
| `recastnavigation-rs` 0.1.0 | MPL-2.0; [LICENSE.txt](vendor/recastnavigation-rs/LICENSE.txt). |
| Bundled Recast/Detour C++ | Separate [upstream notice](vendor/recastnavigation-rs/recastnavigation/License.txt). |
| DejaVu Sans Mono, Oblique, and Condensed Bold Oblique | Embedded fonts; retain the complete [font notice](kuluu-render/assets/fonts/DejaVu-LICENSE.txt). |
| Kuluu Japanese Sans, a subset of Noto Sans JP 2.004 | Embedded font, SIL OFL 1.1; retain the [license](kuluu-render/assets/fonts/NotoSansJP-LICENSE.txt) and the copyright in [SOURCES.md](kuluu-render/assets/fonts/SOURCES.md). |

Local patches can differ from their original package sources.
The inventory hashes their manifests and retained notices without certifying every modification's origin.
Other Rust dependencies require their own license review; `Cargo.lock` records versions, not a complete license inventory.
Optional SDK and runtime-library artifacts, including DLSS components, require release-specific review.

The canonical executable reference is pinned at `reference/xi-on-anything`.
Its [MIT license](reference/xi-on-anything/LICENSE) covers its own code, within the scope described by its [README](reference/xi-on-anything/README.md).
That README distinguishes its source from game-derived generated code and build outputs produced from a user's installation.
The MIT notice does not license FINAL FANTASY XI or those game-derived outputs.
The inventory records the reference pin and retained notice hashes.
Its policy against committing game material is not a completed audit of repository history.

Historical attributions remain while their covered implementation and provenance are reviewed:

| Project | Recorded role | Recorded license or verification limit |
| --- | --- | --- |
| [XIM][xim] | Actor, effects, and feature implementation provenance. | Historical GPL-3.0 attribution; covered source remains under review. |
| [phoenixffxi/Phoenix][phx] | Server-protocol research. | Historical GPL-3.0 attribution; covered source remains under review. |
| [Windower/POLUtils][pol] | DAT format and source citations. | Current upstream [Apache-2.0 notice][pol-license]; covered implementation lineage remains under review. |
| [voliathon/AltanaViewer][av] | DAT and format research. | No license evidence verified in this review. |
| teschnei/lotus-ffxi | DAT, skeleton, motion, and audio research. | No license evidence verified in this review. |

These historical records do not establish independent implementation, fidelity, or redistribution rights.
Community implementations and reconstructed sources are not correctness authorities.
The former `research/` tree is absent; its legacy citations remain historical evidence.
The [citation audit](docs/reference-citation-audit.json) and Bead `kuluu-next-dwfc` track affected source cohorts.

## 6. AltanaListener catalog and release followups

`ffxi-audio` embeds strings from `vendor/AltanaListener/AltanaListener/track_names.json`.
The local snapshot contains no license notice; this does not establish the contents of every upstream revision.
The reported upstream tag is `v1.0.4`, with commit `055fc2a26d4f0f8ef8bbb9b5f341f3bc232950c6`.
This review did not verify that upstream object.

The current LF file has SHA-256:

```text
257deeb30f3a28ab397a623a810099f9e120076621fec186db9ab5f3d294c580
```

Converting its line endings to CRLF reproduces the previously recorded SHA-256:

```text
072e090debe265242d906544ced0c00e853f485da73be48e1722cca47c173639
```

That explains the digest difference without establishing the upstream revision or permission to distribute the catalog.
Earlier archive-date, private-repository, and copyright-free-content assurances were not substantiated by this review.
Bead `kuluu-next-9kpq` records the unresolved rights and provenance questions.

The Linux and macOS packaging scripts currently stage no license or attribution files.
Bead `kuluu-next-8d5l` tracks release-artifact notice coverage across supported targets and features.
This finding is not a determination of legal compliance or release clearance.

## 7. Behavior provenance and service compatibility

Behavioral observation, source reuse, retained execution, and distribution require separate records.
Use the [feature-provenance guide](docs/feature-provenance.md) to distinguish original-game behavior, reference-port additions, addons, native features, server setup, and unknown origin.
A working command or baseline screenshot alone does not establish original-game provenance.

Custom LandSandBoat servers and the retail service are project goals, not verified general capabilities.
Recorded local trials establish only their identified server, build, account, settings, and scenario.
Native-client and retained-reference execution paths have different dependencies and boundaries.
This notice makes no blanket assurance that those paths avoid patching or translating game programs.
Check authorization and applicable server rules before connecting.

## 8. Contact

Report attribution, provenance, or rights concerns through the
[issue tracker](https://github.com/jondwillis/kuluu-ffxi/issues) or
[Discord](https://discord.gg/5c8NK46SuD).
Include the affected file, artifact, or claim so maintainers can investigate.

[xinav]: https://github.com/LandSandBoat/xiNavmeshes
[pol]: https://github.com/Windower/POLUtils
[pol-license]: https://raw.githubusercontent.com/Windower/POLUtils/master/LICENSE.txt
[av]: https://github.com/voliathon/AltanaViewer
[phx]: https://github.com/phoenixffxi/Phoenix
[xim]: https://xim.pages.dev/
