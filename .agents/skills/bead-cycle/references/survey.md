# Survey mode

Read this file before you work in survey mode. [The bead-cycle skill](../SKILL.md) holds the rules that both modes share.
A survey run is a triggered run: work only the triggers that `python3 scripts/next_batch.py --mode survey` prints above 0.
The run is done when that block prints `Survey due: no`.

- Observe the reference client and Kuluu in matched scenarios. Explore playfully; unexpected features count toward the census.
- Record each discovered feature as a census gap. Trial it in the same run when your fixture reaches it.
  Run `python3 scripts/census_gaps_store.py set "<family>: <scenario>" observation_YYYY_MM_DD=text`. It routes dated notes to history. After a hand edit of a shard, run `python3 scripts/census_gaps_store.py compact`. See `docs/feature-census.md`.
  See [the census](../../../../docs/feature-census.md#completion-audit).
- Use the reference source, binary research, and web research for FFXI features. Record provenance for each claim.
- Re-verify rows that are unverified or contentious. Prefer a decided state over a carried-over doubt.
- For each difference, record the reason class: `needs-fix`, `intentional`, or `undecided`, with the reasoning.
- Give an `intentional` row an intent: `remaster-presentation`, `port-addition`, or `reference-defect`. State what makes it deliberate.
- Score a presentation difference inside the 0.9:1 tolerance as matched. State the question for the user on an `undecided` row.
- Write the architecture into `design`: plugin boundary, semantic contracts, ordering, profile, and layout units.
- Group findings under epics so the implementer can work related Beads back to back.
- Audit discovery surfaces and reconcile known gaps before declaring Survey complete. Follow [the census completion audit](../../../../docs/feature-census.md#completion-audit).
- Close open gaps before you start a discovery audit. Start an audit only when no gap or resource work is reachable.

## Closing gaps

A gap closes on a paired observation of both clients. Static research records the reference rule and plans the trial; it does not close a gap.
`python3 scripts/next_batch.py --mode survey` lists what gaps wait for, then the reachable open gaps by fixture group, residual gaps first.
A gap is reachable when no open Bead in its `needs` blocks it and no other session holds its owning Bead.

- Dispatch paired workers only from reachable groups. A worker sent to a blocked gap spends its budget rediscovering the block.
- Give a paired worker one fixture group on a fixture that has worked before. Setup failures cascade, and a fresh fixture is cheaper than a debugged one.
  The worker stops and reports at the first fixture or setup failure. A non-client worker repairs the fixture, and the group goes back in the queue.
- When a trial pairs part of a gap, score the paired part and keep the rest in the parent state.
  Add a residual gap only when the branch is reachable now, or names a blocker that no gap in its chain records.
  Do not chain residuals deeper than 2. Never drop an unpaired branch: it stays in the parent `state` until it is paired.
- Name the real blocker in `needs`: a member Bead, a harness or fixture Bead, or a defect Bead. A lock bundle is never a blocker.
  Put the bundle in `bundle`; it names the fixture and never blocks. When a leg ran and the blocker is unclear, write `needs: unknown-blocker:<bundle>`.
  `unknown-blocker` gaps are diagnosed first. Do not send the bundle again for them.
  A non-client worker diagnoses them: read the bundle Bead comments, file the missing harness, fixture, or defect Bead,
  then set `needs` to that id and record `blocker_note`.
- A gap with `bundle` and no `needs` is reachable. Start a local server for it, or join an open, unmet bundle hold.
  Re-apply blocker rewrites with `scripts/census_blockers.py`; see `docs/feature-census.md`.
- Close a bundle when its acceptance holds. Record `acceptance_met` in `docs/feature-census-bundles.json`.
- When gaps wait for a Kuluu defect, make the defect Bead meet the handoff contract and raise its priority. Survey cannot close those gaps itself.
- Edit shared JSON registers by scenario text, not by position, and stage only your own hunks. Concurrent splits and closures shift positions.
- Pace GM commands. A burst can be dropped or applied twice; [Pacing and limits](environment.md#pacing-and-limits) gives the interval.
- [The census completion audit](../../../../docs/feature-census.md#completion-audit) defines the split, `needs`, `alias_sample`, and the `retail-only` state.

Take totals from the `SUMMARY` block of `python3 scripts/parity_scorecard.py --check-census --summary`. Do not count truncated output.
Its `open by wait` line splits open gaps into reachable, lock bundle, survey resource, implementation, unknown blocker, and other.
The `census` line gives scored and split counts since a date or revision (`--since`). Report both with the open count.
An implement session starts from `next_batch.py --mode implement`: it ranks the Beads that block the most gaps.
