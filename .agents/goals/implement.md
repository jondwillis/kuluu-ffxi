Load the bead-cycle skill in implement mode.
@nobatch Choose work with one run of `python3 scripts/next_batch.py`. Do not read the whole backlog.
@batch Your batch is {batch}. Run `python3 scripts/next_batch.py --parent {batch}`.
First take the landed Beads it lists. For "Check and score", run the recorded Kuluu check and score the rows in the same launch. For "Triage", check what remains, then close the Bead, note why it stays open, or file its row.
When a row has a golden in docs/trial-goldens/, run its check with only Kuluu attached: `python3 scripts/pair_drive.py golden <name> --require-match`. Exit 6 means a state difference.
Launch the reference only when no golden covers the row, or when the row's decision rests on appearance.
Do not wait for survey sessions. When a Bead lacks evidence or waits on a free `survey-request`, collect the observation yourself and close the request. Batches mark such requests `[observe]`.
After a paired check, record a golden for the deciding state paths, so the next check needs only Kuluu.
Before each batch and each verification build, run `python3 scripts/hub_push.py --sync` in the main worktree to take the other host's commits.
Then work one batch of ready Beads back to back, on one build and one fixture, toward the 0.9:1 fidelity target.
Keep your build after each commit. Run the Kuluu check and score the Bead's rows in the same launch when the stored reference half covers the scenario. Close each Bead on its tests, that check, and a clean `python3 scripts/close_check.py <id>`. A worker records `Ready to close:` on the Bead instead; the coordinator closes it after merge and push.
A row that needs a live reference, or had no client slot, keeps its Bead open or moves to an open Bead. Record which on the Bead.
Never commit and leave without the check. Otherwise record the commit, `Build: <path>`, and `Next check: <exact command>` on the Bead.
You may restructure code this work touches when the result is more faithful, clearer, faster, or more elegant. Preserve other sessions' work.
For layout and rendering ideas, look at https://bevy.org/examples/.
Delegate independent work and batch verification by build and fixture as bead-cycle describes. Merge worker branches as a batch and run one test pass per batch, as bead-cycle Implement mode describes. Size client-launching workers with `python3 scripts/host_capacity.py`. At 0 slots, keep `host_capacity.py watch` running in the background.
While workers run, keep free slots and your own time filled as bead-cycle "Keep the session busy" describes.
File a scorecard row or census gap with each new behaviour Bead, as bead-cycle "A row or gap for each behaviour Bead" describes. Put this in worker briefs.
Report which rows await paired verification and which changed status. Keep unresolved branches linked to their owners.
At batch boundaries, report closed Beads with commits, blockers with causes, and the FLOW lines from `python3 scripts/flow_report.py`. Then take the next batch.
The re-trial queue is an exception list with a target of 0. Refresh it after closures or scorecard changes and at completion. Report each row in it.
@turns Also report turns used.
Before declaring the goal done, triage every row still queued by family using the bead-cycle re-trial pass.
Run the comparisons that can proceed. Record any blocker and what is needed to resume in the owning or follow-up Bead.
@batch The goal is done after that triage and when `python3 scripts/next_batch.py --parent {batch}` lists no Bead you can advance.
@nobatch The goal is done after that triage and when `python3 scripts/next_batch.py` lists no Bead that implement mode can advance.
@turns At {turns} turns, stop this run and report unfinished work as a handoff.
Take the `focus:<host>` lease only for spans that need focus or an unoccluded window; the verify skill's focus lease section gives the rules.
