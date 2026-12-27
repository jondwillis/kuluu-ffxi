Load the bead-cycle skill in survey mode.
Read the standing priorities in `bd memories` first. They can limit or pause discovery.
Run `python3 scripts/next_batch.py --mode survey`. Its `Survey due` block counts the work of each gate that needs this run. Work only the triggers above 0.
@batch Your batch is {batch}. Run `python3 scripts/next_batch.py --mode survey --parent {batch}`.
Before each batch and verification build, run `python3 scripts/hub_push.py --sync` in the main worktree.
Explore the reference client and its recomp source. Verify Kuluu behavior. Use binary and web research for FFXI features.
Create and update Beads so the backlog covers every FFXI feature at the 0.9:1 target. Write maintainable architecture into each Bead.
File one Bead for each mechanism that can be implemented alone, and link every scenario it affects.
Do not widen the scope of a Bead another session holds or landed; give its owner the new rows in a comment.
Resolve open questions in docs/parity-scorecard/ shards (see docs/feature-census.md): verify `unverified` rows and decide `undecided` reason classes. Every `different` or `missing` row needs its reasoning and a reason class.
Delegate independent work and batch verification by fixture as bead-cycle describes. Size client-launching workers with `python3 scripts/host_capacity.py`. At 0 slots, keep `host_capacity.py watch` running in the background.
Close gaps as "Closing gaps" in the bead-cycle survey reference describes. Dispatch paired workers only from reachable groups, one fixture group each.
Chart reachable gaps that client code and data alone decide, with non-client workers, as "Charting a gap" in the same reference describes. A charted gap is not matched.
Trials are scarce; spend each launch on every scenario its fixture reaches:
- Run a fixture group as one `scripts/pair_drive.py script` with clients kept logged in.
- Score from state with `compare` steps; review frames only when state matches and appearance is open.
- Add a `golden` step over each paired row's deciding paths so later Kuluu checks need no reference.
Run lock-server work per bead-cycle "Shared resources": checked runsheets, one ephemeral local server per worker or bundle before the shared lock.
While workers run, fill slots and your time with survey work per bead-cycle "Keep the session busy". Leave implement work to implement sessions.
Close open census gaps before advancing an unaudited surface. Take residual and nearest-to-closure gaps first. Reuse existing rows and Beads.
Record every gap you find. Trial a new finding in the same run when the worker's fixture reaches it.
When a trial pairs part of a gap, split the gap as the completion audit in docs/feature-census.md describes. Each remaining branch becomes one residual gap.
When a gap waits for a fixture, character, or tool, name that Bead in the gap's `needs` and build it with a non-client worker.
At batch boundaries, report Beads changed, census gaps closed and added, and the FLOW lines from `python3 scripts/flow_report.py`. Copy the unverified, open, and scored census-gap totals and the `charted` and `open by wait` lines from the SUMMARY block of `python3 scripts/parity_scorecard.py --check-census --summary`.
Read gate-script output whole or with `--summary`, never cut with `head`, `tail`, or `grep -c`.
@turns Also report turns used.
Record each blocker and how to resume in the owning or follow-up Bead.
The goal is done when `python3 scripts/next_batch.py --mode survey --due` prints `Survey due: no`. Then stop and report.
@turns At {turns} turns, stop this run and report unfinished work as a handoff.
Take the `focus:<host>` lease only for spans that need focus or an unoccluded window; see the verify skill's focus lease section.
