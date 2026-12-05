# Canonical feature IDs

Bead `kuluu-next-f6s0.71`. Status: scheme and report landed. Registers are not yet migrated.

## Problem

Census surfaces count different units: menu rows, command spellings, message positions, gaps and scorecard rows.
The gap register holds 939 gaps and the scorecard holds 3620 rows. Neither is a feature denominator.
Gaps link to rows only through `scorecard_rows`, and several alias gaps share one row.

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
Explicit IDs use `<family>.<slug>` or the derived shape. They are the only ID that survives renaming a scenario.

## Stability rules

1. Derived IDs are a report, not storage. Renaming a scenario or adding an alias can change the anchor and the hash.
2. Anything that cites a feature durably (Beads, docs, scorecard notes) must first pin it with an explicit `feature_id`.
3. After pinning, the ID never changes. A split gives the new part a new ID. A merge keeps the older ID and retires the other as an alias list.
4. IDs are never reused.

## Report

`python3 scripts/census_feature_ids.py` prints per-family feature counts by coverage:
`matched` (some linked row matched), `different` (a row differs or is missing), `other`, and `unscored` (a gap with no row).
`--json` gives the same data. `--check` fails on a malformed explicit ID or a collision.
Read-only. It is the per-feature coverage the Bead asks `check-census` to report.

Baseline on 2026-12-04: 2542 features, 1572 matched, 890 different, 14 other, 66 unscored.
1752 features are rows with no gap. These are scorecard rows that no census gap links, so the census does not count them yet.
Features are a lower bound on the denominator: unsurveyed features do not appear in either register.

## Migration plan

1. Wire the report into `parity_scorecard.py --check-census` as a summary block (one import, no new errors).
2. Pin explicit `feature_id` on every gap, written through `census_gaps_store.py set`, using the derived ID as the value.
   Do this per family, one commit per family, never as a bulk rewrite.
3. Pin `feature_id` on scorecard rows that join a gap. Rows without a gap get one only when a gap is created for them.
4. Audit candidates in `docs/feature-census-discovery-audit.json` (1157 candidates) gain `feature_id` through their linked gap or row.
   Candidates with no link become new gaps. That is the step that gives every candidate an ID.
5. Make `--check-census` fail on a gap or audit candidate without a feature ID, once step 2 and 4 finish.
6. Review the 1752 gap-less features. Link them to a gap or mark them as a deliberate row-only feature.

## Remaining

Steps 1 to 6 are open. The acceptance (every candidate and gap carries an ID) is not yet met.
Surface candidates (menu rows, commands, messages) are not yet mapped: their registers have no link to gaps or rows beyond family names.
