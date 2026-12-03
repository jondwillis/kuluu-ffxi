---
name: bead-cycle
description: Run the Kuluu fidelity loop on Beads in `survey` or `implement` mode and coordinate concurrent agent sessions.
---

# Bead cycle

Two roles share one backlog. Each session runs one mode:

- `survey`: observe both clients, research FFXI features, and write implementation-ready Beads. Do not edit client source.
- `implement`: take ready Beads, implement them, verify them against the recorded reference observation, commit, and close them.

The [handoff contract](#handoff-contract) connects the two modes. Survey writes to it; implement checks against it.
The fidelity target and the way-forward rules are in `AGENTS.md`. Apply them in both modes.

## Every Bead

1. Use the project instructions already in context. Read `AGENTS.md` if the harness did not supply it.
2. Pick work from `bd ready`, highest priority first. Respect standing priorities in `bd memories`.
3. Search for related Beads before you create or claim one (`bd search`, `bd find-duplicates`, `bd children`).
4. Restructure what you find, as the [Beads skill](../beads/SKILL.md#keep-the-backlog-coherent) describes.
5. Claim the Bead with `bd update <id> --claim`. Work related Beads in parallel or back to back to keep context.
6. Apply the [reference evidence gate](../reference-client/SKILL.md#before-changing-client-behavior). Read the skill sections needed for the next step.
7. Finish the Bead before you open follow-ups. Record a new finding as a lower-priority Bead and continue.

When evidence is missing, collect it. That is usually the next step, not a blocker.
Mark a Bead blocked only for a temporary infrastructure failure or a contradiction that needs a human preference.
State the cause and the decision needed. Then continue with the next ready Bead.

## Coordinate with other sessions

Other agents may run at the same time, in any harness. Coordinate through files and Beads, which every harness can use.

### Identity

Set `BEADS_ACTOR` to `<role>-<short-id>`, for example `implement-7f3a`. Beads and leases use it as the owner.
`scripts/goal` sets it and holds a `session:$BEADS_ACTOR` lease while the harness runs.
Give each worker a distinct actor. Set it in the worker environment or prefix each `bd` and lease command with it.
A worker inherits the coordinator's environment. Prefix every lease, lock, and claim command with the worker's own actor.
Claude Code: a PreToolUse hook (`.agents/hooks/worker_actor.py`) denies a subagent's unprefixed lease or claim. In Codex and pi, check worker commands yourself.
In a session started another way, take `python3 scripts/lease.py acquire active:$BEADS_ACTOR --ttl 8h` and renew it.
Without one of these leases, your claims look abandoned once they are 36 hours old.

### Session start

Run `python3 scripts/hub_push.py --status`. It reports how far `main` is behind or ahead of the hub branch.
Session-start hooks run it in Claude Code and Codex. In pi, run it yourself.
Run `python3 scripts/backlog_hygiene.py`. It reports stale claims, blocked Beads whose dependencies are closed, and merged clean worktrees.
Add `--apply` to reset the stale claims, remove the worktrees, and prune missing ones. Review the blocked Beads yourself: reopen or close them.

### Code from the other host

Code moves between hosts only through the hub branch. Beads and shared leases are live; commits are not.
Run `python3 scripts/hub_push.py --sync` in the main worktree before each batch and each verification build.
It merges only when the merge cannot conflict or touch uncommitted files. Otherwise it stops and names the files.
`scripts/goal` runs it once at launch.
Run `bd epic close-eligible` when epics may have finished.

### Leases

`scripts/lease.py` grants advisory leases on shared resources. Take a lease before you use a resource. Release it when done.
Build directory and port leases belong to one host. Every other lease is shared by both hosts through the Beads Dolt server.
`lease.py` exits 4 when that shared store is unreachable. Report the outage; do not track the resource another way.

```sh
python3 scripts/lease.py acquire --pool pair --note kuluu-next-abcd   # one reference and one Kuluu account
python3 scripts/lease.py acquire --pool kuluu --note kuluu-next-abcd  # one Kuluu account
python3 scripts/lease.py acquire reference-port:54300 --ttl 30m
python3 scripts/lease.py acquire server:lock --wait --wait-timeout 30m --note "!addtime for dusk lighting"
python3 scripts/lease.py queue
python3 scripts/lease.py list
python3 scripts/lease.py release reference-port:54300
```

Account leases print the character names and the private credential path from `docs/trial-characters.json`.
Exit status 3 means every candidate is held; the holders are printed.
Do not release another owner's lease unless its process is gone. Then use `--force` and record it in Beads.

Trial characters are not precious. Trial server accounts are cheap to add.
If the pool is empty, provision another account and character, add it to the registry, and record the procedure in Beads.
Record fixture changes in Beads memories. The registry holds identities only.

### Shared resources

- Trial accounts: one active client per account per server. Different characters on one account do not isolate sessions.
  - Trial characters are cheap. When `lease.py acquire --pool pair` exits 3, run `python3 scripts/provision_trial_pair.py --pairs 2`.
    This is pre-authorized. Do not wait for a free pair. Use `--dry-run` first if unsure.
  - The script clones a level 99 character into new accounts on `xi-trial`. It writes private credential files and adds the registry entries.
    It never changes an existing account. Commit the `docs/trial-characters.json` change.
  - `--race N`, `--place zone:x,y,z,rot`, and `--template charid` give fixture variety. Each registry entry has a `fixture` note.
- Reference control port: no owner check. Lease `reference-port:<port>` before you launch or drive a reference.
  Acquiring it also tests the real port. It fails while a previous reference still holds the port, which takes about 60 s after exit.
  Wait and retry, or try another port. To end a stale reference you own, run `lease.py clear reference-port:<port>`.
  Without `--yes` it only shows the process. It ends only reference executables, and never one under another owner's live lease.
  Record each clear in Beads; a forced exit can leave the account logged in on the server until timeout.
- Server choice: classify each trial before you start it.
  - Shared-server work uses `xi-trial`: UI, menus, inventory, chat inside a leased pair, and GM commands that touch only leased characters.
  - Lock-server work uses `xi-survey`: `!addtime`, `!setweather`, spawns in shared zones, map restarts, Lua overlays, synthetic packets,
    timing and packet-order trials, DB edits beyond your own fixture, and scenarios that need no other players.
  - Never run these on `xi-trial`. The `server-clock` lease is retired and `lease.py` refuses it.
  - Take lock-server work through `python3 scripts/synthetic_provider.py lock acquire`. It leases `server:lock`, waits in a FIFO queue, and starts the server.
    Run `lock release` when done. It resets the database from the baseline. `lock status` shows the holder and queue.
  - Beads with label `lock-bundle` group trials that share one acquisition. Run the bundle and its ready members in one hold.
  - Members are bundle children, or Beads linked with `bd dep add <bundle> <member> -t tracks`. A `tracks` link keeps the member's parent and does not block.
  - A worker whose scenario needs server time attaches it to a matching bundle instead of waiting for the lock.
    `scripts/next_batch.py` lists them.
  - A host that does not run the shared servers can start a local copy: `python3 scripts/synthetic_provider.py local lock acquire`.
    Use it only when `server:lock` is held or queued and this host has a free paired slot. Hold it for one bundle.
    `local lock release` removes it. [The synthetic provider](../../../docs/synthetic-provider.md#local-server) gives the ports and limits.
- Build directories: reuse a suitable target with its `build:<path>` lease. Allocate an auxiliary target when concurrent runs need isolation.
  Never rebuild a target directory while a client runs from it. Launch with `scripts/run-client.py --executable`.
  `scripts/cargo.py` queues compilations in per-host slots: two by default, `KULUU_BUILD_SLOTS` elsewhere. A `build slots:` line means the build is waiting.
- Disk space: use the [shared storage policy](../../../docs/target-hygiene.md) to assess Sidecar offload or unused worktree retirement.
  Preserve active sessions and evidence, and record recovery and the next verification check in Beads.
- Trial fixtures: stage changes on the leased account. Save the original state before mutations and verify restoration before releasing it.
  Use `scripts/fixture_restore_sql.py` when restoring an existing character from a complete row dump.
- Host CPU: Kuluu clients, reference clients, and Cargo builds share each host's cores. The two hosts differ; record the host with measurements. Lower the Kuluu frame cap for checks that do not depend on timing.
  `scripts/run-client.py` and `scripts/run-reference.py` wait for room before they start a client. They exit 75 if none appears in time.
  `python3 scripts/host_capacity.py` shows clients, load, available memory, and free paired-worker slots. The [verify skill](../verify/SKILL.md#host-capacity) describes the limits.
  `scripts/cargo.py` lowers each build's job count while clients run.
  The verify skill gives the settings. Shut down each client when its checks finish. Avoid concurrent builds during CPU or timing measurements.
- Shared working tree: stage only your own files. Never run `cargo fmt` there. Format your files with `rustfmt --edition 2021`.

### Messages between roles

Use Beads as the message channel:

- Implement asks survey to observe something: `bd create ... --labels survey-request`, then link it to the blocked work.
- Survey hands work to implement: make it meet the handoff contract and leave it unblocked.
- Questions about a specific Bead: `bd comment <id> "..."`.

Harness messaging tools can supplement this. They are not visible to other harnesses, so they do not replace Beads.

## Survey mode

- Observe the reference client and Kuluu in matched scenarios. Explore playfully; unexpected features count toward the census.
- Record each discovered feature as a census gap. Trial it in the same run when your fixture reaches it.
- Use the reference source, binary research, and web research for FFXI features. Record provenance for each claim.
- Re-verify rows that are unverified or contentious. Prefer a decided state over a carried-over doubt.
- For each difference, record the reason class: `needs-fix`, `intentional`, or `undecided`, with the reasoning.
- Give an `intentional` row an intent: `remaster-presentation`, `port-addition`, or `reference-defect`. State what makes it deliberate.
- Score a presentation difference inside the 0.9:1 tolerance as matched. State the question for the user on an `undecided` row.
- Write the architecture into `design`: plugin boundary, semantic contracts, ordering, profile, and layout units.
- Group findings under epics so the implementer can work related Beads back to back.
- Audit discovery surfaces and reconcile known gaps before declaring Survey complete. Follow [the census completion audit](../../../docs/feature-census.md#completion-audit).
- Close open gaps before you start a discovery audit. Start an audit only when no gap or resource work is reachable.
- `python3 scripts/next_batch.py --mode survey` lists the resources that gaps wait for, then reachable open gaps by fixture group.
  A reachable gap waits for no open Bead, and no other session holds its owning Bead. Residual gaps come first.
  Dispatch paired workers only from reachable groups. Build `needs` resources with non-client workers; run `[lock]` resources in one hold.
- A gap closes on a paired observation of both clients. Static research records the reference rule and plans the trial; it does not close a gap.
- Give a paired worker one fixture group on a proven fixture and the task to close its gaps.
  The worker stops and reports at the first fixture or setup failure. A non-client worker repairs the fixture.
- Workers edit shared JSON registers by scenario text, not by index. They stage only their own hunks.
- Send each GM command once, at least 2 s apart. The server drops or repeats floods.
- When a trial pairs part of a gap, split it. Score the paired part and give each remaining branch its own residual gap.
- When a gap waits for a fixture, character, harness tool, or Kuluu feature, name that Bead in the gap's `needs`.
- [The census completion audit](../../../docs/feature-census.md#completion-audit) defines the split, `needs`, `alias_sample`, and the `retail-only` state.
- Take totals from the `SUMMARY` block of `python3 scripts/parity_scorecard.py --check-census --summary`. Do not count truncated output.
  Its `open by wait` line splits open gaps into reachable, lock hold, and other Bead. Progress shows as gaps that move to scored.

## Implement mode

1. Confirm the Bead meets the handoff contract. If it does not, fill the gap yourself when evidence allows. Otherwise create a `survey-request`.
2. Before editing, consult the relevant sections of [client-plugins](../client-plugins/SKILL.md) and [verify](../verify/SKILL.md).
   Implement through Bevy plugins.
3. Restructure code the change touches when it improves clarity, performance, or fidelity. Preserve other sessions' work.
4. Verify with [verify](../verify/SKILL.md): targeted tests, and Kuluu rendered output against the Bead's recorded reference observation.
5. Review your own comments against `docs/comment-policy.md`. Commit locally with only your files.
   Then run `python3 scripts/hub_push.py` from the `main` worktree, so the other machine receives the commit.
6. Close the Bead with the evidence scope. Leave its scorecard rows as they are; the [re-trial pass](#re-trial-pass) scores them.

Do not launch the reference to close a Bead when its recorded observation covers the scenario.
Launch it when the observation is missing, stale against the pin, or too thin to implement from.

## Re-trial pass

Closing a Bead does not change a scorecard row. A row moves to matched only after a paired comparison.
Run `python3 scripts/parity_scorecard.py --check-beads` for counts by family after Bead closures or scorecard changes, and at completion.
Lease `retrial:<family>` with `scripts/lease.py`. Refresh the family's scenarios before starting work.
Use one build, fixture, and launch for compatible scenarios. Do independent work when another worker owns the family.

1. Reuse paired captures only if they cover the landed behavior, reference pin, game, settings, and scenario.
2. Capture missing Kuluu scenarios on the baseline profile. Compare each with the applicable reference observation.
3. Run a live reference trial for uncovered scenarios, timing, motion, audio, and packet order.
4. Score the row. For a row that still differs, record what differs and reopen its Bead or create a follow-up Bead.

Either mode can run this pass. Batch queued rows by family and release the family lease when done.

## Handoff contract

A Bead is ready to implement when it records:

- For each case, name the observation's path and section, exact frame or trace slice, and evidence identity.
- Record settings, starting fixture, ordered inputs, and expected output. Identify which cases still require a fresh trial.
- Reason class and intended enhancements, if any.
- Architecture in `design`: current owner, target plugin, contracts, system ordering, cleanup, and profile selection.
- Acceptance checks for closure, and the paired scenario that the re-trial pass will use to score the row.
- Parent epic and dependencies.

## Subagents

Delegate independent research and edits when the result is worth a worker's cost.
Each worker rebuilds context and reports back. Brief it once, and do not redo its findings.
Group work that shares a build, account, fixture, or integration boundary.
Give workers Bead IDs, evidence locators, acceptance checks, worktree and file boundaries, actor, and known resource exclusions.
Assign integration and closure explicitly. The worker reports commits, checks, evidence, remaining gaps, and released leases once.
Concurrent code edits need separate files or a private worktree.
Wait for running subagents to report before you close a Bead.

Size the number of client-launching workers from the host, not from the backlog:

- Run `python3 scripts/host_capacity.py` before you dispatch them. Start at most the paired-worker slots it reports.
- A paired worker holds one Kuluu and one reference client. Workers that only read, research, or edit files do not count.
- When it reports 0 slots, dispatch non-client work. Wait only when no non-client work remains.
- Claude Code: at 0 slots the capacity hook denies a worker whose prompt launches clients. Add `queue-ok` to the description to queue anyway.
- Tell each worker to shut down its clients between scenario groups, and to treat exit 75 as a queue, not a failure.
- Claude Code: a PreToolUse hook on Agent adds the capacity line before each spawn. In Codex and pi, run the script yourself.

### Keep the session busy

Trials spend most of their time waiting for clients, samples, builds, and leases. Fill that time with other reachable work.
Run this check before you end a turn, start a wait, or answer a goal check-in:

1. Run `python3 scripts/host_capacity.py` and `python3 scripts/next_batch.py` for your mode.
2. Fill each free paired-worker slot with a reachable group whose fixture and family leases are free.
3. Keep up to two non-client workers running, unless the user sets another limit. Give them work in this order:
   - In survey mode, resources that open gaps wait for: fixtures, characters, harness tools, and trial drivers.
   - Recomp or binary research for a trial that is queued, Bead writing, and backlog restructuring.
   - Census audits, when nothing above is reachable.
4. Do your own non-client work: integrate reports, decide reason classes, and restructure Beads.
5. End the turn only when every slot is full or no reachable work remains.
   State the reason in the report, for example "Idle: 0 paired slots; batch has no non-client work."

A held lease, family, or server is not a reason to stop. Take another group or Bead.
Queue for a held resource only when no other reachable work exists.
A goal check-in asks for this check, not only for a status report.

Workers apply the same rule inside their scope:

- During a long sample, build, or lease wait, prepare the next scenario, write evidence, or read recomp source.
- Wait with `scripts/wait_for.py --timeout SECONDS --pid PID CONDITION`. It has a deadline and fails when the producer dies. Never write until-loops or run several waiters on one condition.
- Use the harness's completion notifications. Check intermediate output only when a decision depends on it.

Choose each worker's capability from the expected difficulty of its task, not from the parent's model:

- `light`: read-only sweeps across many files or logs, and mechanical edits with an exact recipe. Low reasoning effort.
- `standard`: scoped implementation, re-trials, or verification from a written specification. Medium effort. This is the default.
- `deep`: binary or recomp research, multi-crate design, or a fidelity question with conflicting evidence. High effort.
- `frontier`: the most capable model, used rarely. Use it only after a `deep` worker failed on the same question, or on user request. High effort.

Start the task description with the bucket, for example `[standard] implement fk50.61`.
Move a stuck worker up one bucket rather than starting high.
Each harness maps buckets to its own models. Keep model names out of Beads and harness-agnostic text.

Keep standing setup, capture defaults, and cleanup in the shared skills. Use commit attribution supplied by the harness.

The optional `reference-researcher` agent observes the reference or researches the binary, then writes the observable specification into the Bead.
Use it to keep long traces and dumps out of the main context. It does not implement.

Harness specifics:

- Claude Code: tag the Agent description and pass `model` and `effort`: `light` haiku/low, `standard` sonnet/medium, `deep` opus/high, `frontier` fable/high. A PreToolUse hook (`.agents/hooks/subagent_bucket.py`) denies a mismatched spawn. Ordinary workers inherit loaded project instructions.
- Codex: ask for the named agent, for example "spawn reference-researcher" (`.codex/agents/`). Give each worker the model and reasoning effort that match its bucket, where the session allows it.
- pi: has no built-in subagents. Work sequentially, or install a subagent extension such as `pi-subagents` and record that choice. Give each worker the model that matches its bucket, where the extension allows it.

## Unattended runs

`scripts/goal` starts a native goal in Claude Code or Codex and supplies the initial task in Pi.
Report progress by batch. On explicit user invocation, use [wrap-goal](../wrap-goal/SKILL.md) to end the run early.
