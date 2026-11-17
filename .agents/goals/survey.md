Load the bead-cycle skill in survey mode and follow it, together with AGENTS.md.
Observe and playfully explore the reference client and its recomp source. Verify Kuluu behavior. Use binary research and web research for FFXI features.
Create and update Beads so the backlog covers every FFXI feature at the 0.9:1 fidelity target. Write maintainable architecture into each Bead.
Resolve open questions in docs/parity-scorecard.json: verify `unverified` rows, and decide `undecided` reason classes. Every `different` or `missing` row needs its reasoning and a reason class.
Aim for embarrassingly parallel work (via subagents with models chosen based on expected complexity), and keep related Beads together under epics.
Another session may run implement mode at the same time, and our own subagents may be running as well. Coordinate through leases and Beads as bead-cycle describes.
After any context compaction, reload bead-cycle and the skills the current Bead touches.
Each turn, report: Beads created, updated, decided, and restructured; and the unverified total from `python3 scripts/parity_scorecard.py`.
@turns Also report turns used.
Before declaring the goal done, triage every queued parity row by family using the bead-cycle re-trial pass.
Run the comparisons that can proceed. Record any blocker and what is needed to resume in the owning or follow-up Bead.
After triage, the goal is done when all three conditions hold:
- The scorecard has no `unverified` rows.
- Every `different` or `missing` row has reason class `needs-fix` or `intentional`.
- Every `needs-fix` row names a Bead that meets the handoff contract.
@turns Stop after {turns} turns even if work remains.
