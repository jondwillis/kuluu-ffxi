# Legal notice & attribution

Kuluu is a **fan-made, non-commercial game-preservation project**. This file
documents what Kuluu is (and is not), how it avoids redistributing copyrighted
material, the licenses it operates under, and credit to the upstream projects it
builds on. It is informational, not legal advice.

## 1. No affiliation; trademarks

FINAL FANTASY, FINAL FANTASY XI, FFXI, Vana'diel, PlayOnline, and all related
characters, music, art, names, and marks are trademarks and copyrights of
**Square Enix Holdings Co., Ltd.** Kuluu is an independent project with **no
affiliation with, sponsorship by, or endorsement from Square Enix**. Those
marks are used only nominatively, to describe what Kuluu is compatible with.

If you enjoy FINAL FANTASY XI, please support the official service.

## 2. No game assets are redistributed

Kuluu ships **zero** Square Enix game content. It contains no model, texture,
audio, animation, map, or other asset extracted from the FINAL FANTASY XI
client, and none has ever entered this repository's git history.

To run the renderer you must supply your own **legitimately obtained** retail
install (HorizonXI, a PlayOnline install, etc.). Kuluu reads those DAT files
from your local disk at runtime; it never bundles, hosts, uploads, or
redistributes them. They live in your user data directory (`kuluu/installs/`),
outside the repository. See the README's "Getting the game files" section.

### Build-time derived constants are not game content

Some crates translate small, factual tables out of **open-source community
projects** (not out of SE asset files) at build time, baking the *values* into
the compiled binary as Rust constants. No copyrighted asset bytes are produced
or embedded by this process — only derived data (enum IDs, message/string
tables, format mappings) that already lives in those open-source repos under
their own licenses. The full map:

| Crate | Reads (build time) | Upstream | Upstream license |
| --- | --- | --- | --- |
| `ffxi-proto` | `blowfish.cpp`, `compress.dat`, `decompress.dat`, `msg_basic.h`, `msg.lua`, `effect.lua`, `job_name.lua`, `spell_list.sql`, `abilities.sql`, `item_basic.sql`, `item_equipment.sql` | [LandSandBoat/server][lsb] | GPL-3.0 |
| `ffxi-dat` | `zone_settings.sql` | [LandSandBoat/server][lsb] | GPL-3.0 |
| `ffxi-dat` | `ROMFileMappings.xml` | [Windower/POLUtils][pol] | Apache-2.0 |
| `kuluu-nav` | `zonelines.sql` | [LandSandBoat/server][lsb] | GPL-3.0 |
| `ffxi-audio` | `track_names.json` (vendored snapshot — see §6) | [voliathon/AltanaListener][al] | (no declared license — see §6) |

`ffxi-nav-recast` additionally fetches navmesh data from
[LandSandBoat/xiNavmeshes][xinav] (GPL-2.0) **on demand at runtime**; that data
is not committed to this repository.

## 3. License

Kuluu is licensed under the **GNU General Public License, version 3 or later
(GPL-3.0-or-later)** — see [LICENSE](LICENSE).

Build inputs, dependencies, and historical sources retain their respective licenses and notices.
The project license does not establish rights to distribute every input or derived artifact.
Behavioral observation alone does not establish a source import or its licensing consequences.

This program is distributed in the hope that it will be useful, but **WITHOUT
ANY WARRANTY**; without even the implied warranty of MERCHANTABILITY or FITNESS
FOR A PARTICULAR PURPOSE. See the GNU General Public License for more details.

## 4. Third-party components & attribution

Beyond the build-time tables above, Kuluu links or vendors:

| Component | Upstream | License | Use |
| --- | --- | --- | --- |
| recastnavigation-rs (vendored, patched) | `vendor/recastnavigation-rs` | MPL-2.0 | Navmesh build/query (Recast/Detour) |
| Bevy, wgpu, and the wider Rust crate graph | crates.io | MIT / Apache-2.0 | Engine, rendering, async, parsing — see `Cargo.lock` |

The recastnavigation-rs fork carries a one-line patch (documented in the root
`Cargo.toml`); its `LICENSE.txt` is retained under `vendor/recastnavigation-rs/`.

## 5. Executable reference and historical research provenance

The canonical executable reference is the pinned `reference/xi-on-anything` submodule.
Client behavior is established through identified executable observations or direct research of an identified original binary.
Reference-port modifications and suspected translation defects require separate investigation.

Community implementations and reconstructed sources are not correctness authorities.
The former `research/` tree is absent and excluded from new repository additions.
Legacy citations record implementation history; they do not establish fidelity, independent implementation, or redistribution rights.
The citation audit is indexed in [`docs/reference-citation-audit.json`](docs/reference-citation-audit.json) and tracked by Beads `kuluu-next-dwfc`.

The following historical attributions remain while their covered code and provenance are reviewed.

| Project | Role | License / status |
| --- | --- | --- |
| [XIM][xim] | Historical actor, effects, and feature implementation provenance | GPL-3.0 |
| [phoenixffxi/Phoenix][phx] | Historical server-protocol research | GPL-3.0 |
| [voliathon/AltanaViewer][av] | Historical DAT/format research | No declared license recorded |
| teschnei/lotus-ffxi | Historical DAT, skeleton, and audio format research | No declared license recorded; see §6 |

Source reuse, behavioral observation, retained execution, and distribution require separate provenance records.
This notice does not certify a clean-room process or the absence of copied or derived code.

## 6. Provenance notes on unlicensed upstreams

Two of the sources above declare **no software license**. Under default
copyright that makes them all-rights-reserved, so Kuluu is deliberately
conservative with both:

- **teschnei/lotus-ffxi** — recorded historical format research covers DAT chunks, skeletons, motion IDs, and audio containers/codecs.
  That record alone does not establish independent provenance of the current parsers or audio code.
  Review source reuse separately before making broader provenance or distribution claims.
- **voliathon/AltanaListener** — `ffxi-audio` bakes its `track_names.json` (a
  community-curated mapping of music-track IDs to descriptive track names) into
  a constant at build time. These are short factual/descriptive labels for
  in-game tracks, not creative content or game assets, and the source is
  attributed here and in the generated file. AltanaListener's own README
  likewise disclaims containing any Square Enix copyrighted material. The
  upstream repository was archived on 2026-08-27 and later went private, so
  its one build-time input is now committed under `vendor/AltanaListener/` at
  the frozen pin (v1.0.4, commit `055fc2a26d4f0f8ef8bbb9b5f341f3bc232950c6`,
  file SHA-256 `072e090debe265242d906544ced0c00e853f485da73be48e1722cca47c173639`);
  attribution and the conservative stance above are unchanged.

If you are a rights-holder for either project and would prefer a different
arrangement, please reach out (see §8) and we will adjust or remove the
reference promptly.

## 7. Terms of service are the player's responsibility

Kuluu is an interoperable client. It speaks the FFXI wire protocol as the
retail client does, and it can be pointed at any server that speaks it:
community-run servers (LandSandBoat, Phoenix) or, where a player already holds
an account, the official service, signing in to the PlayOnline account with
the player's own credentials the way the Viewer they own does.

Connecting with a third-party client may breach the terms of service of the
server you connect to. Square Enix's FINAL FANTASY XI User Agreement and
PlayOnline terms prohibit third-party programs, and many community servers
have rules of their own. Kuluu does not bypass, patch, or inject into any
Square Enix program; the only official addresses it carries are the ones the
retail client itself resolves. Read the rules of the
server you intend to use before you log in; any consequence to your account
is yours alone.

## 8. Takedown / contact

This project respects intellectual-property rights and acts in good faith for
preservation and interoperability. If you believe something here infringes your
rights, please open an issue at
<https://github.com/jondwillis/kuluu-ffxi/issues> or reach a maintainer on the
[Discord](https://discord.gg/5c8NK46SuD), and we will respond promptly.

[lsb]: https://github.com/LandSandBoat/server
[xinav]: https://github.com/LandSandBoat/xiNavmeshes
[pol]: https://github.com/Windower/POLUtils
[al]: https://github.com/voliathon/AltanaListener
[av]: https://github.com/voliathon/AltanaViewer
[phx]: https://github.com/phoenixffxi/Phoenix
[xim]: https://xim.pages.dev/
