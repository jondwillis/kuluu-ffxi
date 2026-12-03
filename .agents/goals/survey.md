Load the bead-cycle skill in survey mode.
Read the standing priorities in `bd memories` first. They can limit or pause discovery.
Serve implementers before new surfaces: `python3 scripts/next_batch.py --mode survey` lists their open requests, then the resources that gaps wait for, then open census gaps by fixture group.
@batch Your batch is {batch}. Run `python3 scripts/next_batch.py --mode survey --parent {batch}`.
Before each batch and each verification build, run `python3 scripts/hub_push.py --sync` in the main worktree to take the other host's commits.
Observe and playfully explore the reference client and its recomp source. Verify Kuluu behavior. Use binary research and web research for FFXI features.
Create and update Beads so the backlog covers every FFXI feature at the 0.9:1 fidelity target. Write maintainable architecture into each Bead.
File one Bead for each mechanism that can be implemented alone, and link every scenario it affects.
Do not widen the closure scope of a Bead that another session holds or has landed. Give its owner the new rows in a comment.
Resolve open questions in docs/parity-scorecard.json: verify `unverified` rows, and decide `undecided` reason classes. Every `different` or `missing` row needs its reasoning and a reason class.
Delegate independent work and batch verification by fixture as bead-cycle describes. Size client-launching workers with `python3 scripts/host_capacity.py`.
Dispatch paired workers only from the reachable gap groups that `next_batch.py` lists. Do not dispatch a waiting or scored gap.
Give each paired worker one fixture group on a proven fixture. It stops and reports at the first fixture or setup failure.
Repair a failed fixture with a non-client worker. Then queue its group again.
Prepare each lock hold as a checked runsheet with non-client workers. Then run the whole runsheet in one hold.
While `server:lock` is held or queued, run another bundle with `synthetic_provider.py local lock` on the host without shared servers.
Name a lock bundle in `needs` only when the trial cannot run on `xi-trial`.
When gaps wait for a Kuluu defect, give the defect Bead the handoff contract and raise its priority for implement sessions.
While workers run, keep free slots and your own time filled as bead-cycle "Keep the session busy" describes.
Close open census gaps before you advance an unaudited discovery surface. Take residual gaps and gaps nearest to closure first. Reuse existing scenario rows and Beads.
Record every gap you discover. Trial a new finding in the same run when the worker's fixture reaches it.
When a trial pairs part of a gap, split the gap as the completion audit in docs/feature-census.md describes. Each remaining branch becomes one residual gap.
When a gap waits for a fixture, character, or harness tool, name that Bead in the gap's `needs`. Build it with a non-client worker.
At batch boundaries, report Beads created, updated, decided, or restructured, and census gaps closed and added. Copy the unverified, open, and scored census-gap totals and the `open by wait` line from the SUMMARY block of `python3 scripts/parity_scorecard.py --check-census --summary`.
Read gate-script output whole or with `--summary`. Do not cut it with `head`, `tail`, or `grep -c`.
@turns Also report turns used.
Before declaring the goal done, triage every queued parity row by family using the bead-cycle re-trial pass.
Run the comparisons that can proceed. Record any blocker and what is needed to resume in the owning or follow-up Bead.
After triage, the goal is done when all conditions hold:
- The discovery audit in docs/feature-census.md is complete and `python3 scripts/parity_scorecard.py --check-census` passes.
- The scorecard has no `unverified` rows.
- Every `different` or `missing` row has reason class `needs-fix` or `intentional`.
- Every `needs-fix` row names a Bead that meets the handoff contract.
@turns At {turns} turns, stop this run and report unfinished work as a handoff.
