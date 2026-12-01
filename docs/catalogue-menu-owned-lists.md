# Catalogue menu lists

Ordinary Magic and Abilities categories use the shared `MenuList` presenter.
Their registered root projections supply labels, permissions, selection identities, and retained focus.
Shared menu navigation owns input. Retained category rows cannot activate while a content page owns focus.
Source loss, route exit, and disconnect remove the complete surface, including pointer anchors and hit targets.

Categories, sort controls, and sort confirmation use owned typography and flex rows with shared spacing tokens.
The category selection remains emphasized while Traits owns the pointer.
Spell and ability content keep their existing icons, counters, source qualification, and presentation gates.
These lists retain the modern outlined-label treatment selected for Commands.

The catalogue surface uses one grid cell for independently anchored panes.
Categories and options retain their shared flex column at the upper right.
Content follows completed chat geometry; counters follow completed self-panel geometry.
Pane sizes and fixed insets use the shared HUD scale.
Only prepared art and pointer layers retain absolute placement.

Every pane remains below the same surface and readiness request.
This preserves atomic visibility, image readiness, pointer identity, and source-loss cleanup.
Moving a pane into another HUD region would sever that ownership contract.
The grid changes layout without transferring input, command, or presentation ownership.

## Recorded reference

Static reference captures use commit `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, executable SHA-256
`34e15b0104e885b7a808c309722ab278ffaebbda85f20050075d99fd5ff09f36`, and game `30261102_0`.
The original game DLL hash is `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
The baseline settings were verified effective, with empty addon and override directories, at 1280 by 720.

Magic shows the heading `Magic Spells`, then White Magic, Black Magic, Songs, Ninjutsu, Summoning, Blue Magic, Geomancy, and Trust.
Abilities shows Job Traits, Job Abil., Weapon Skl., Ranged Atk., Mount, and Pet Command beneath its heading.
The selected category stays orange when Traits opens; only the content list retains a pointer.
Magic Options groups the Sort hint above Auto and Manual.

These observations qualify order, grouping, headings, retained focus, and rough placement.
They do not establish timing, unavailable-row policy, pointer activation, or packet order.
The implementation Bead retains capture paths and verification results.

## November resource admission

The November install appends text and catalogue art records to the accepted October resources.
The catalogue adapters previously rejected those resources because they accepted only October file hashes.
This disabled ordinary Magic and Abilities despite available learned-spell publications.

A direct data comparison found all 1099 shared help entries and all 201 shared header entries unchanged.
This includes all fourteen category hints, three catalogue headers, and seventeen world-command help roles at their existing ordinals.
November adds thirteen help entries and one header entry.

Resource 39542 retains every existing texture chunk and every existing shape frame's complete component bytes.
Its `windowps`, `keytops3`, and `framesus` groups append fourteen, fifteen, and eight frames, respectively.
The existing `comwin`, `fontshp`, and `anc_s` groups remain byte-identical.
The changed existing `statcom2` definition and new `fe_main`, `fe_equip`, and `fe_inven` definitions do not supply these catalogue compositions.
Other consumed source resources retain their accepted hashes.

Data equality establishes compatibility for these resources. It does not establish new behavioral parity.

| Resource | November SHA-256 |
| --- | --- |
| 55651 | `29de04d74f67ec7c6c2f041fc9e25925ce8f7f0497fed0abc59bfd51f87ad38b` |
| 55652 | `ebd5bea49e55e89c74b19309c60f2835fad0f6fc089846838cc8fb9a57cc8217` |
| 39542 | `e488c2ca6eb41547534faa56ac92ade7b3f7083e68d36aeda383debf7994bb57` |

## Content admission (kuluu-next-t3c3)

On 2026-11-30 the HorizonXI install failed the same way, so the user replaced whole-file hash admission with content checks.
The catalogue text, command text, spell catalogue, command icon metadata, and catalogue art adapters no longer compare file hashes.

Each adapter now checks the content that it consumes:

- Catalogue help and headers (55651, 55652) must parse. Each lookup needs its own ordinal.
- Command names and help (55701, 55733) and spell names and help (55702, 55734) need their fixed row stride, row count, and file extent.
- Spell metadata (81) needs 1023 records with contiguous IDs. Command icon metadata (81) needs 2816 records with matching ordinals.
- Catalogue art sources and body skins must be present. Each frame, texture, and component count check still applies.
- The ordinary font payload keeps its pixel check, because the recorded glyph advances depend on those pixels.

The HorizonXI install has these differences from November retail:

| Resource | HorizonXI | November retail |
| --- | --- | --- |
| 55651 | 1093 entries | 1099 entries |
| 55652 | 200 entries | 201 entries |
| 55733, 55734 | changed help text, same shape | |
| 81 | changed spell values, same 1023 IDs | |
| 39542 | changed bytes; catalogue frames present | |

The consumed literals at all fourteen category hints, three headers, and seventeen world-command help roles are identical to retail.
The mission metadata tables (55715 to 55742, kuluu-next-5o0m) follow the same rule.
Each needs a fixed-entry d_msg header and valid column descriptors in every row; the progress ID and title are read.
HorizonXI 55721 (Aht Urhgan missions) differs from retail only in row 32's unread description column ("Duzaf the Blackheart").
All 15 tables decode to the same progress IDs and titles as retail.

HorizonXI spell values, such as MP costs, are server-era data. Kuluu shows the values of the selected install.
Canonical tests that assert retail spell values remain retail-only.

## Overlay art fallback (kuluu-next-t3c3)

Kuluu applies an install's XI-Pivot overlays, as listed in its `config/pivot/pivot.ini`.
The HorizonXI install enables `horizonmusic`, `horizonoverrides`, and `xiview`.
XI-View replaces 39542, which holds the catalogue frames and ordinary font, and 39551, which holds the magic icons.
Its font fails the ordinary font pixel check, so no help-line glyphs qualify.

On 2026-11-30 the user chose to keep overlays and fall back to Kuluu-owned drawing.
DAT art no longer gates Magic or Abilities publication:

- The category root uses the art surface when its title, hints, and body art qualify.
- Each category page uses the art surface when its own art qualifies.
- Any other page publishes on the generic surface. The shared menu list draws it with owned text and chrome.
- Generic pages have no art model. Sorting needs the art surface, so their sort pages are not published.
- Browsing, help, and activation work on both surfaces.

The canonical tests open DATs without overlays, so they do not cover overlay art.

Rendered verification remains necessary for implementation closure; scorecard matching requires the separate re-trial pass.
