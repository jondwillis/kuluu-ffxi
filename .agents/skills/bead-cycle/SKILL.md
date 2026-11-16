---
name: bead-cycle
description: Run the Kuluu fidelity loop on Beads in `survey` or `implement` mode, including coordination with concurrent agent sessions. Use at the start of each Bead, after compaction, and when a goal prompt names this skill.
---

# Bead cycle

Two roles share one backlog. Each session runs one mode:

- `survey`: observe both clients, research FFXI features, and write implementation-ready Beads. Do not edit client source.
- `implement`: take ready Beads, implement them, verify them against the recorded reference observation, commit, and close them.

The [handoff contract](#handoff-contract) connects the two modes. Survey writes to it; implement checks against it.
The fidelity target and the way-forward rules are in `AGENTS.md`. Apply them in both modes.

## Every Bead

1. Reload the skills this Bead touches from disk: reference-client, verify, client-plugins, beads.
2. Pick work from `bd ready`, highest priority first. Respect standing priorities in `bd memories`.
3. Search for related Beads before you create or claim one (`bd search`, `bd find-duplicates`, `bd children`).
4. Restructure what you find, as the [Beads skill](../beads/SKILL.md#keep-the-backlog-coherent) describes.
5. Claim the Bead with `bd update <id> --claim`. Work related Beads in parallel or back to back to keep context.
6. Apply the [reference evidence gate](../reference-client/SKILL.md#before-changing-client-behavior).
7. Finish the Bead before you open follow-ups. Record a new finding as a lower-priority Bead and continue.

When evidence is missing, collect it. That is usually the next step, not a blocker.
Mark a Bead blocked only for a temporary infrastructure failure or a contradiction that needs a human preference.
State the cause and the decision needed. Then continue with the next ready Bead.

## Coordinate with other sessions

Other agents may run at the same time, in any harness. Coordinate through files and Beads, which every harness can use.

### Identity

Set `BEADS_ACTOR` to `<role>-<short-id>`, for example `implement-7f3a`. Beads and leases use it as the owner.
`scripts/goal` sets it and holds a `session:$BEADS_ACTOR` lease while the harness runs.
In a session started another way, take `python3 scripts/lease.py acquire active:$BEADS_ACTOR --ttl 8h` and renew it.
Without one of these leases, your claims look abandoned once they are 36 hours old.

### Session start

Run `python3 scripts/backlog_hygiene.py`. It reports stale claims, blocked Beads whose dependencies are closed, and merged clean worktrees.
Add `--apply` to reset the stale claims to open and remove the worktrees. Review the blocked Beads yourself: reopen or close them.
Run `bd epic close-eligible` when epics may have finished.

### Leases

`scripts/lease.py` grants advisory leases on shared resources. Take a lease before you use a resource. Release it when done.

```sh
python3 scripts/lease.py acquire --pool pair --note kuluu-next-abcd   # one reference and one Kuluu account
python3 scripts/lease.py acquire --pool kuluu --note kuluu-next-abcd  # one Kuluu account
python3 scripts/lease.py acquire reference-port:54300 --ttl 30m
python3 scripts/lease.py acquire server-clock --ttl 20m --note "!addtime for dusk lighting"
python3 scripts/lease.py list
python3 scripts/lease.py release --all
```

Account leases print the character names and the private credential path from `docs/trial-characters.json`.
Exit status 3 means every candidate is held; the holders are printed.
Do not release another owner's lease unless its process is gone. Then use `--force` and record it in Beads.

Trial characters are not precious. Local LSB accounts are cheap to add.
If the pool is empty, provision another account and character, add it to the registry, and record the procedure in Beads.
Record fixture changes in Beads memories. The registry holds identities only.

### Shared resources

- Trial accounts: one active client per account per server. Different characters on one account do not isolate sessions.
- Reference control port: no owner check. Lease `reference-port:<port>` before you launch or drive a reference.
  Acquiring it also tests the real port. It fails while a previous reference still holds the port, which takes about 60 s after exit.
  Wait and retry, or try another port. To end a stale reference you own, run `lease.py clear reference-port:<port>`.
  Without `--yes` it only shows the process. It ends only reference executables, and never one under another owner's live lease.
  Record each clear in Beads; a forced exit can leave the account logged in on the server until timeout.
- Trial server clock: `!addtime` shifts time for every session. Lease `server-clock`, restore `!addtime 0`, and note it in Beads.
- Build directories: build into `target/idx-$BEADS_ACTOR`, from a private worktree when the shared tree is unstable.
  Never rebuild a target directory while a client runs from it. Launch with `scripts/run-client.py --executable`.
  `scripts/cargo.py` queues compilations in two machine-wide slots. A `build slots:` line means the build waits; do not restart it.
- Shared working tree: stage only your own files. Never run `cargo fmt` there. Format your files with `rustfmt --edition 2021`.

### Messages between roles

Use Beads as the message channel:

- Implement asks survey to observe something: `bd create ... --labels survey-request`, then link it to the blocked work.
- Survey hands work to implement: make it meet the handoff contract and leave it unblocked.
- Questions about a specific Bead: `bd comment <id> "..."`.

Harness messaging tools can supplement this. They are not visible to other harnesses, so they do not replace Beads.

## Survey mode

- Observe the reference client and Kuluu in matched scenarios. Explore playfully; unexpected features count toward the census.
- Use the reference source, binary research, and web research for FFXI features. Record provenance for each claim.
- Re-verify rows that are unverified or contentious. Prefer a decided state over a carried-over doubt.
- For each difference, record the reason class: `needs-fix`, `intentional`, or `undecided`, with the reasoning.
- Give an `intentional` row an intent: `remaster-presentation`, `port-addition`, or `reference-defect`. State what makes it deliberate.
- Score a presentation difference inside the 0.9:1 tolerance as matched. State the question for the user on an `undecided` row.
- Write the architecture into `design`: plugin boundary, semantic contracts, ordering, profile, and layout units.
- Group findings under epics so the implementer can work related Beads back to back.

## Implement mode

1. Confirm the Bead meets the handoff contract. If it does not, fill the gap yourself when evidence allows. Otherwise create a `survey-request`.
2. Implement through Bevy Plugins, as [client-plugins](../client-plugins/SKILL.md) describes.
3. Restructure code the change touches when it improves clarity, performance, or fidelity. Preserve other sessions' work.
4. Verify with [verify](../verify/SKILL.md): targeted tests, and Kuluu rendered output against the Bead's recorded reference observation.
5. Review your own comments against `docs/comment-policy.md`. Commit locally with only your files.
6. Close the Bead with the evidence scope. Leave its scorecard rows as they are; the [re-trial pass](#re-trial-pass) scores them.

Do not launch the reference to close a Bead when its recorded observation covers the scenario.
Launch it when the observation is missing, stale against the pin, or too thin to implement from.

## Re-trial pass

Closing a Bead does not change a scorecard row. A row moves to matched only after a paired comparison.
Run `python3 scripts/parity_scorecard.py --check-beads`. It prints the rows whose owning Bead is closed, grouped by family.
Take one family at a time. One fixture and one Kuluu launch can cover every queued row in that family.

1. Capture each queued scenario in Kuluu on the baseline profile.
2. Compare it with the row's stored reference evidence. Check that the reference pin, game, settings, and scenario still apply.
3. Launch the reference only when the stored evidence does not apply, or the row depends on timing, motion, audio, or packet order.
4. Score the row. For a row that still differs, record what differs and reopen its Bead or create a follow-up Bead.

Either mode can run this pass. Run it when a family has several queued rows, or once a day.

## Handoff contract

A Bead is ready to implement when it records:

- Observed reference baseline, with evidence identity, settings, and scenario.
- Reason class and intended enhancements, if any.
- Architecture in `design`: current owner, target plugin, contracts, system ordering, cleanup, and profile selection.
- Acceptance checks for closure, and the paired scenario that the re-trial pass will use to score the row.
- Parent epic and dependencies.

## Subagents

Delegate independent work: parallel observations, separate Beads, verification runs, and wide searches.
Give each subagent its Bead id, acceptance checks, file boundaries, and its own leases.
Concurrent code edits need separate files or a private worktree.
Wait for running subagents to report before you close a Bead.

The optional `reference-researcher` agent observes the reference or researches the binary, then writes the observable specification into the Bead.
Use it to keep long traces and dumps out of the main context. It does not implement.

Harness specifics:

- Claude Code: use the Agent tool. Name `reference-researcher` as the subagent type (`.claude/agents/`). Set a model per task: haiku for lookups, sonnet for scoped work, opus for design or fidelity judgment.
- Codex: ask for the named agent, for example "spawn reference-researcher" (`.codex/agents/`). Codex spawns subagents only when asked.
- pi: has no built-in subagents. Work sequentially, or install a subagent extension such as `pi-subagents` and record that choice.

## Unattended runs

`scripts/goal` starts a long-running session for a mode in Claude Code, Codex, or pi. Goal texts live in `.agents/goals/`.
In a long run, keep working through ready Beads. Put status notes alongside your next action instead of stopping to report.
Stop only when no ready Bead can advance without a human, or before a risky, outward-facing, or irreversible action.
