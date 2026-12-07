Load the bead-cycle skill in survey mode.
Read the standing priorities in `bd memories` first. They can limit or pause discovery.
Serve implementers before new surfaces: `python3 scripts/next_batch.py --mode survey` lists their requests, awaited resources, then open gaps by fixture group.
@batch Your batch is {batch}. Run `python3 scripts/next_batch.py --mode survey --parent {batch}`.
Before each batch and verification build, run `python3 scripts/hub_push.py --sync` in the main worktree.
Explore the reference client and its recomp source. Verify Kuluu behavior. Use binary and web research for FFXI features.
Create and update Beads so the backlog covers every FFXI feature at the 0.9:1 target. Write maintainable architecture into each Bead.
File one Bead for each mechanism that can be implemented alone, and link every scenario it affects.
Do not widen the scope of a Bead another session holds or landed; give its owner the new rows in a comment.
Resolve open questions in docs/parity-scorecard/ shards (see docs/feature-census.md): verify `unverified` rows and decide `undecided` reason classes. Every `different` or `missing` row needs its reasoning and a reason class.
Delegate independent work and batch verification by fixture as bead-cycle describes. Size client-launching workers with `python3 scripts/host_capacity.py`. At 0 slots, keep `host_capacity.py watch` running in the background.
Close gaps as bead-cycle "Closing gaps" describes. Dispatch paired workers only from reachable groups, one fixture group each.
Trials are scarce; spend each launch on every scenario its fixture reaches:
- Run a fixture group as one `scripts/pair_drive.py script` with clients kept logged in.
- Score from state with `compare` steps; review frames only when state matches and appearance is open.
- Add a `golden` step over each paired row's deciding paths so later Kuluu checks need no reference.
- When reachable gaps are fewer than free slots, fill them with re-trials and landed Kuluu checks.
Run lock-server work per bead-cycle "Shared resources": checked runsheets, one ephemeral local server per worker or bundle before the shared lock.
While workers run, keep slots and your time filled per bead-cycle "Keep the session busy".
Close open census gaps before advancing an unaudited surface. Take residual and nearest-to-closure gaps first. Reuse existing rows and Beads.
Record every gap you find. Trial a new finding in the same run when the worker's fixture reaches it.
When a trial pairs part of a gap, split the gap as the completion audit in docs/feature-census.md describes. Each remaining branch becomes one residual gap.
When a gap waits for a fixture, character, or tool, name that Bead in the gap's `needs` and build it with a non-client worker.
At batch boundaries, report the largest phase from `scripts/trial_timing.py report`, Beads changed, and census gaps closed and added. Copy the unverified, open, and scored census-gap totals and the `open by wait` line from the SUMMARY block of `python3 scripts/parity_scorecard.py --check-census --summary`.
Read gate-script output whole or with `--summary`, never cut with `head`, `tail`, or `grep -c`.
@turns Also report turns used.
Before declaring the goal done, triage every queued parity row by family using the bead-cycle re-trial pass.
Run comparisons that can proceed. Record each blocker and how to resume in the owning or follow-up Bead.
After triage, the goal is done when all conditions hold:
- The discovery audit in docs/feature-census.md is complete and `python3 scripts/parity_scorecard.py --check-census` passes.
- The scorecard has no `unverified` rows.
- Every `different` or `missing` row has reason class `needs-fix` or `intentional`.
- Every `needs-fix` row names a Bead that meets the handoff contract.
@turns At {turns} turns, stop this run and report unfinished work as a handoff.
Take the `focus:<host>` lease only for spans that need focus or an unoccluded window; see the verify skill's focus lease section.
