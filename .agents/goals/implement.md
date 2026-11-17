Load the bead-cycle skill in implement mode and follow it, together with AGENTS.md.
Work through ready Beads in priority order toward the 0.9:1 fidelity target. Close each one with a verified, maintainable implementation.
You may restructure code this work touches when the result is more faithful, clearer, faster, or more elegant. Preserve other sessions' work.
For layout and rendering ideas, look at https://bevy.org/examples/.
Aim for embarrassingly parallel work (via subagents with models chosen based on expected complexity), and keep related Beads together under epics.
Another session may run survey mode at the same time, and our own subagents may be running as well. Coordinate through leases and Beads as bead-cycle describes.
After any context compaction, reload bead-cycle and the skills the current Bead touches.
Each turn, report: Beads closed with their commits, Beads blocked with cause, and the re-trial queue size from `python3 scripts/parity_scorecard.py --check-beads`.
@turns Also report turns used.
Before declaring the goal done, triage every queued parity row by family using the bead-cycle re-trial pass.
Run the comparisons that can proceed. Record any blocker and what is needed to resume in the owning or follow-up Bead.
The goal is done after that triage and when `bd ready` shows no Bead that implement mode can advance.
@turns Stop after {turns} turns even if work remains.
