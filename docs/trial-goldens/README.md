# Trial goldens

Each `<name>.json` holds reference-client state values for one paired scenario.
`python3 scripts/pair_drive.py golden <name> --path P ...` writes it when the reference is attached.
With only Kuluu attached, the same command compares Kuluu against the stored values. Exit 6 means a difference.
`python3 scripts/pair_drive.py golden <name> --from-record SPEC` builds it from a stored observation record, with no reference.
Such a golden also holds `source` (the record and its reference identity) and optionally `keys`.
`recorded_at` is then the date of the record. The check does not send `keys`.
Write a spec as `R=K` when the two clients name the value differently, for example `player.position.z=published_self_pose.pos.z`.
A bare path is read on both sides, so Kuluu reports it missing when it has no such path.

- A golden records state, not frames. Appearance decisions still need a paired capture.
- Name a golden after its scorecard row, and cite the golden in the row's evidence.
- Re-record a golden when the reference pin or game build changes. Check `recorded_at` against the pin date.
- A golden match moves a row only for the paths it holds. It is a Kuluu check, not a new reference observation.
