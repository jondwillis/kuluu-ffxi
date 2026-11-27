# Monster animation resource inventory

This inventory partitions pinned appearance resources before selecting paired animation trials.
Resource equality does not establish semantic family membership or reference fidelity.
The owning task is `kuluu-next-w7r7`.

## Identity and method

The game is `30261102_0`, selected by `reference/baseline.json`.
Its `FFXiMain.dll` SHA-256 is `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
The reference source pin is `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`.

The ordinary appearance candidate domain is indices `0..4095`.
The file mapping reuses the controlled original observations in [appearance source observations](actor-appearance-source-observations.json).
The selected file-dispatch instruction span has SHA-256 `22678588b06f4aeebd3bffbc21cc86522e542c711a5b1f03f3462c30137c1d0d`.
That span is identical in the current reference-generated image and the selected November image.
Their image hashes are respectively `5c6c462ba3d316c0980687fc4264f58afcd344b3cadf2e4bef3949286c5d5dde` and `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`.
This check transfers the file-helper observation, not live actor admission or appearance provenance.

The scanner resolves file IDs through all nine pinned volume and file tables.
It records each table hash and reads installed data without overlays.
It groups complete local skeleton resources by their ordered content hashes.
Within each skeleton group, separate motion-resource fingerprints remain distinct variants.
Parent-topology equality is recorded but never merges groups.
Geometry and texture variations can share these animation resources.

The scanner also groups the original four-byte skeleton resource symbols.
These authored symbols provide another relation between variants; equal symbols alone do not establish equal semantic families.
The public report retains their exact hexadecimal bytes, readable forms, model indices, and separate skeleton and motion variant counts.

Fixture candidates come from `xi-trial-map-1`, image `3177d4f6aeff`, on Docker context `orbstack`.
Its zone YAML files provide actor IDs, template names, species labels, spawn conditions, regions, and skill-list IDs.
These are server fixture leads, not correctness authorities or proof of client receipt.
Only standard-look templates are joined automatically.
Missing candidates remain unknown; they are not classified as unreachable.

The scanner is [monster-family-inventory.py](../scripts/monster-family-inventory.py).
The [machine-readable inventory](monster-animation-resource-inventory-20261127.json) contains hashes, groups, candidates, and unresolved resources.
The private receipt additionally retains per-file motion fingerprints and the source-file hash list.
No game assets or raw instruction dumps are stored in this document.

```sh
reference/xi-on-anything/build/venv/bin/python scripts/monster-family-inventory.py \
  --game build/game-installs/30261102_0 \
  --fixture-zones artifacts/monster-families-cdx27/zones \
  --output artifacts/monster-families-cdx27/inventory-v3.json \
  --public-output docs/monster-animation-resource-inventory-20261127.json
```

## Observed resource coverage

The domain contains 4,096 candidate indices: 3,410 resolve to files, and 686 have no volume-table claim.
Of the present files, 2,785 contain local skeletons, motions, and skinned meshes.
They partition into 770 exact skeleton-resource groups and 1,458 skeleton-and-motion variants.
The groups contain 459 distinct parent-topology fingerprints.
These counts include non-monster appearances and cannot serve as the final monster-family denominator.

The self-contained resources contain 406 ordered skeleton-symbol buckets.
This smaller relation preserves the 770 exact skeleton groups and 1,458 binding variants.
It does not merge them into 406 verified monster families.

Fresh received appearances connect Forest Funguar model `376` with symbol `mico`, and Tunnel Worm model `424` with symbol `mimi`.
The `mico` bucket contains models `376`, `377`, `2249`, and `3637`, with two skeleton and two motion variants.
The `mimi` bucket contains thirteen appearances, with three skeleton and five motion variants.
Their English family labels are established for the received representatives; other bucket members retain candidate status.
For example, resource equality does not prove that an unused appearance slot initializes as a visible worm.
This distinction also prevents treating motion variants as new semantic families automatically.

Additional received representatives connect Blade Bat `256` with `bat `, and the three-body Battue Bats `260` with `bat2`.
The first bucket contains five appearances, two skeleton variants, and three motion variants.
The second contains three appearances, two skeleton variants, and two motion variants.
Bandersnatch `364` connects the hound representative with `hell`; Skeleton Warrior `572` connects its shield-and-club appearance with `skel`.
These observations name representatives without qualifying every member or binding of their authored-symbol buckets.

The remaining 625 present files require separate classification.
Among them, 100 contain skinned meshes without a local skeleton.
Another 64 contain motions without local skeletons or skinned meshes.
Four contain skeletons and motions without skinned meshes.
Three contain skeletons and skinned meshes without motions.
The other 454 contain none of these three resource types.

Candidate model `1386`, `ROM/187/12.DAT`, is an ASCII authoring resource manifest.
It is not a truncated binary chunk stream or evidence of a rendering defect.
The scanner classifies its format before attempting binary chunk walking.

Model `1977` illustrates why absent local skeletons cannot be discarded.
Its file contains three skinned meshes and no skeleton or motions.
The [received automaton observations](automaton-received-appearance-observations.json) establish initialized appearance, model `1977`, and base selection `1976`.
The [resource composition observations](automaton-resource-composition-observations.json) establish the separate skeleton and motion source.
Those paths require composition-aware inventory rather than another self-contained group.

## Trial interpretation

Every generated group begins as `not-yet-qualified`.
Existing paired results do not automatically transfer to every appearance sharing a skeleton.
Texture, geometry, motion bindings, initialization, and action selection can still differ.

The scorecard records sampled hare, beetle, orc, chocobo, crab, sheep, wasp, and Goblin Thug scenarios.
Those observations retain their original build, settings, fixture, and action coverage.
Their evidence cannot establish unrecorded motion variants or the complete family census.

Useful nearby unsampled fixture leads include Tunnel Worm, Forest Funguar, bats, hounds, and skeletons in West Ronfaure.
The generated records distinguish ordinary spawns from evening, night, fog, and scripted candidates.
Region identifiers are retained when the server chooses positions from regions rather than fixed coordinates.

Before a paired trial, identify the received model and binding, then verify effective baseline settings and fresh rendered output.
Record idle, locomotion, melee, and a reachable signature action with matched fixture and camera conditions.
Motion and timing require a live reference comparison.
An actor listing, source fingerprint, passing parser, or old still frame does not establish those outcomes.

The [first live family batch](monster-animation-family-trials-20261127.json) records fresh funguar and worm witnesses.
It includes a paired Frogkick sequence, a missing ready-effect finding, sampling limits, excluded diagnostics, and verified character restoration.
It does not complete either family or the census.

The [second live family batch](monster-animation-family-trials-batch2-20261127.json) retains six representative cases, received looks, actor movement traces, and paired signature actions.
It records a synchronized worm ready-effect difference, excluded camera diagnostics, unresolved pose timing, and exact character restoration.
Its scoped results do not establish the complete semantic family denominator or blanket variant equivalence.
