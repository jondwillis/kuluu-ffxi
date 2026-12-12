Continue through ready work. Report at batch boundaries, ownership changes, and blockers that require attention.
Idle capacity is the main cost of a run. Before you end a turn or wait, fill free capacity as bead-cycle "Keep the session busy" describes.
A status report does not end the work. End a turn only when capacity is full or no reachable work remains, and state which.
Wait on workers and resources through the harness's completion notifications. Do not poll them.
Do not ask the user questions; nobody answers an unattended run. Record the question on the Bead and continue with other work.
When a wait, tool, rule, or redo costs you time for a reason outside the Bead, record it once and continue:
`python3 scripts/friction.py add "<cause>" --kind <kind> --cost "<minutes or retries>"`.
On a user request to stop, stop dispatching work immediately. A user can invoke the wrap-goal skill for an orderly early exit.
After each commit or handoff, record the commit, passed checks, and exact next check on the Bead. Resume from that record.
Keep incomplete work resumable when the run ends. Report goal completion only when the stated checks pass.
Follow the repository's permission rules for shared and external actions.
