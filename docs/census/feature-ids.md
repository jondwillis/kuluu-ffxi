# Canonical feature IDs

Bead `kuluu-next-f6s0.71`. Status: scheme, mapping, pinned IDs and the check-census report landed.

## Problem

Census surfaces count different units: menu rows, command spellings, message positions, gaps and scorecard rows.
The gap register holds 1577 gaps and the scorecard holds 8911 rows. Neither is a feature denominator.
Gaps link to rows only through `scorecard_rows`, and several alias gaps share one row.
The discovery audit adds 1855 candidates across twelve surfaces that map onto gaps and rows.

## Scheme

A feature is the smallest player-visible behavior that one paired trial can judge.
Its ID is `<family>.<slug>-<hash6>`, for example `world-render.particle-distance-fade-op-0x2e-kill-flag-0e879f`.

- `family` is the existing register family. It never changes for a feature once assigned.
- `slug` is the first 40 characters of the anchor scenario, lowercased, with non-alphanumerics folded to `-`.
- `hash6` is the first six hex digits of SHA-1 over `<kind>|<family>: <scenario>` of the anchor. It breaks slug ties.
- The anchor is the alphabetically first gap key in the feature. A feature with no gap anchors on its first row.

A feature is a connected component of gaps and rows. A gap joins each row in its `scorecard_rows`.
A scored gap with no list joins the row of its own key. Alias gaps that link the same row share a feature.

An explicit `feature_id` field on a gap or row overrides derivation. Every member carrying the same value merges.
Explicit IDs use `<family>.<slug>` (up to 160 characters after the family) or the derived shape.
They are the only ID that survives renaming a scenario.

### Audit candidates

Each audit candidate in `docs/feature-census-discovery-audit.json` maps to the feature IDs of its linked rows and gaps.
It stores them in a sorted, non-empty `feature_ids` list. A candidate can cover several features.
Every `scorecard_row` and `census_gap` link must resolve to a register entry; a stale link is a check error.
The twelve audit surfaces cover the surface registers (`docs/feature-census-roots.json`, commands, menu data,
system and battle messages, action data, layout names, native composition, packet handlers, event VM opcodes,
settings and bindings, interaction pairs), so each surface register entry maps through its candidate.

A candidate with no resolved link is its own candidate-only feature.
Its anchor is `<family>: <candidate id>`, where `family` is the candidate id prefix, and its `kind` is `candidate`.
Its coverage class is its disposition: `excluded`, `shared-mechanism` or `unresolved`.
These candidates are not player-visible trial features, so they do not become new gaps.

## Stability rules

1. Derived IDs are a report, not storage. Renaming a scenario or adding an alias can change the anchor and the hash.
2. Anything that cites a feature durably (Beads, docs, scorecard notes) must first pin it with an explicit `feature_id`.
3. After pinning, the ID never changes. A split gives the new part a new ID. A merge keeps the older ID and lists
   the retired IDs in `feature_id_aliases` on the kept gap. An alias is never a live feature ID.
4. IDs are never reused.

## Report

`python3 scripts/census_feature_ids.py` prints per-family feature counts by coverage:
`matched` (some linked row matched), `different` (a row differs or is missing), `other`, and `unscored` (a gap with no row),
plus `excluded`, `shared-mechanism` and `unresolved` for candidate-only features.
It also prints the pinned counts for gaps and audit candidates. `--json` gives the same data.
`--check` fails on a malformed or misplaced explicit ID, a collision, an unresolved audit link, an invalid alias,
or a gap or audit candidate without its pinned feature ID. `--pin` writes the derived IDs to both registers.
`census_gaps_store.py add` pins a new gap's `feature_id` automatically.

`python3 scripts/parity_scorecard.py --check-census` reports the same coverage in its SUMMARY block:
the feature counts by class, candidate-only features, rows without a gap, and pinned gap and candidate counts.
It adds the feature-ID errors to its own errors and fails while any remain.

Baseline on 2026-12-28: 5910 features, 5296 matched, 110 different, 16 other, 119 unscored,
301 excluded, 65 shared-mechanism, 3 unresolved. 369 features are candidate-only.
4162 features are rows with no gap. These are scorecard rows that no census gap links, so the census does not count them yet.
Features are a lower bound on the denominator: unsurveyed features do not appear in either register.

## Migration plan

1. Done. `parity_scorecard.py --check-census` reports the feature summary block.
2. Done. Every gap carries an explicit `feature_id`. New gaps get one through `census_gaps_store.py add`.
   Merged pins keep the older ID and record the retired IDs in `feature_id_aliases`.
3. Open for rows. Rows that join a gap inherit the gap's pinned ID through the component.
   Pin a row explicitly when something cites its ID durably. Rows without a gap get an ID only when a gap is created.
4. Done. Every audit candidate carries `feature_ids`. Stale links were repointed to the renamed rows and split gaps.
   Candidates with no link are candidate-only features, not new gaps.
5. Done. `--check-census` fails on a gap or audit candidate without a feature ID.
6. Open. Review the 4162 gap-less features. Link them to a gap or mark them as deliberate row-only features.

## Remaining

Step 3 bulk row pins and step 6 are open. The acceptance (every candidate and gap carries an ID) is met.
