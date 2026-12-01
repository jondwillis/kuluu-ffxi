Load the bead-cycle skill in survey mode.
Read the standing priorities in `bd memories` first. They can limit or pause discovery.
Serve implementers before new surfaces: `python3 scripts/next_batch.py --mode survey` lists their open requests, then open census gaps by fixture group.
@batch Your batch is {batch}. Run `python3 scripts/next_batch.py --mode survey --parent {batch}`.
Before each batch and each verification build, run `python3 scripts/hub_push.py --sync` in the main worktree to take the other host's commits.
Observe and playfully explore the reference client and its recomp source. Verify Kuluu behavior. Use binary research and web research for FFXI features.
Create and update Beads so the backlog covers every FFXI feature at the 0.9:1 fidelity target. Write maintainable architecture into each Bead.
File one Bead for each mechanism that can be implemented alone, and link every scenario it affects.
Do not widen the closure scope of a Bead that another session holds or has landed. Give its owner the new rows in a comment.
Resolve open questions in docs/parity-scorecard.json: verify `unverified` rows, and decide `undecided` reason classes. Every `different` or `missing` row needs its reasoning and a reason class.
Delegate independent work and batch verification by fixture as bead-cycle describes. Size client-launching workers with `python3 scripts/host_capacity.py`.
While workers run, keep free slots and your own time filled as bead-cycle "Keep the session busy" describes.
Select a reachable open census gap from that list, or advance an unaudited discovery surface. Reuse existing scenario rows and Beads.
Report newly discovered gaps separately from gaps covered this batch. Keep partially observed branches open.
At batch boundaries, report Beads created, updated, decided, or restructured. Copy the unverified and open census-gap totals from the SUMMARY block of `python3 scripts/parity_scorecard.py --check-census --summary`.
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
