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

The adapters accept only the measured October and November identities. Unknown hashes remain errors.
Parser validation, explicit appearance selection, shared-source identity, and per-frame readiness checks remain required.
Data equality establishes compatibility for these resources. It does not establish new behavioral parity.

| Resource | November SHA-256 |
| --- | --- |
| 55651 | `29de04d74f67ec7c6c2f041fc9e25925ce8f7f0497fed0abc59bfd51f87ad38b` |
| 55652 | `ebd5bea49e55e89c74b19309c60f2835fad0f6fc089846838cc8fb9a57cc8217` |
| 39542 | `e488c2ca6eb41547534faa56ac92ade7b3f7083e68d36aeda383debf7994bb57` |

Canonical DAT tests run against both installs. Synthetic checks retain unknown-hash rejection and independent resource failure.
Rendered verification remains necessary for implementation closure; scorecard matching requires the separate re-trial pass.
