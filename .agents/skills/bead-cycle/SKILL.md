---
name: bead-cycle
description: Run the Kuluu fidelity loop on Beads in `survey` or `implement` mode and coordinate concurrent agent sessions. Use it whenever a session picks, claims, trials, implements, or closes Beads, dispatches workers, or leases shared trial resources, even when the request names only one of those steps.
---

# Bead cycle

Two roles share one backlog. Each session runs one mode:

- `survey`: observe both clients, research FFXI features, and write implementation-ready Beads. Do not edit client source.
- `implement`: take ready Beads, implement them, verify them against the recorded reference observation, commit, and close them.

The [handoff contract](#handoff-contract) connects the two modes. Survey writes to it; implement checks against it.
The fidelity target and the way-forward rules are in `AGENTS.md`. Apply them in both modes.

This file gives the rules and why they exist. [This deployment](references/environment.md) gives the servers, hosts, limits, and harness settings.
Read its matching section before you lease, launch, or dispatch. Update that file, not these rules, when the environment changes.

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

Other agents may run at the same time, in any harness, on any host. Coordinate through files and Beads, which every harness can use.

### Identity

Each session and each worker has its own actor in `BEADS_ACTOR`. Beads and leases record it as the owner.
A worker inherits its coordinator's environment. Without its own actor, its claims and leases belong to the coordinator and nobody releases them cleanly.
So prefix every lease, lock, and claim command in a worker with the worker's actor. Some harnesses do not keep shell variables between commands.
Hold a session lease while you run. Other sessions then see your claims as live, not abandoned. [Identity](references/environment.md#identity) gives the commands.

### Session start

Stale code and stale claims waste a batch. Check both before you take work.
Run `python3 scripts/hub_push.py --status` for the distance from the hub branch. Some harnesses run it at session start.
Run `python3 scripts/backlog_hygiene.py` for stale claims, blocked Beads whose dependencies closed, and merged worktrees.
Add `--apply` to reset the stale claims and remove the worktrees.
On resume, also reap dead workers' claims and list stranded worktrees: `python3 scripts/claim_reap.py claims` and `worktrees`. [Pacing and limits](references/environment.md#pacing-and-limits) gives the options. Review the blocked Beads yourself: reopen or close them.

### Code from other hosts

Commits reach other hosts only through the hub branch. Beads and shared leases are live; commits are not.
Run `python3 scripts/hub_push.py --sync` in the main worktree before each batch and each verification build, so you verify current code.
It merges only when the merge cannot conflict or touch uncommitted files. Otherwise it stops and names the files.
Run `bd epic close-eligible` when epics may have finished.

### Leases

Take a lease before you use a shared resource, and release it when done. Leases are advisory, so they work only when every session takes them.
When the lease store is unreachable, report the outage. Tracking the resource another way splits the truth between sessions.
Release another owner's lease only when its process is gone. Record that release in Beads.
Trial characters and accounts are cheap. When a pool is empty, provision more instead of waiting; that is pre-authorized.
[Leases](references/environment.md#leases) gives the commands, pools, exit codes, and provisioning script.

### Shared resources

Classify each trial before you start it, by what it changes:

- Shared-server work touches only your leased characters: UI, menus, inventory, chat inside a leased pair, and GM commands on those characters.
- Lock-server work changes the world for every player or needs an empty world. Examples are server time and weather, shared-zone spawns, and map restarts.
  Lua overlays, synthetic packets, timing and packet-order trials, and database edits beyond your fixture are lock-server work too.

Never run lock-server work on the shared server. It changes the state that other sessions' trials depend on.
Run it on an isolated server: an ephemeral local server, or the shared lock server.

- Start a local server first. Each worker or bundle takes its own slot, so sessions do not wait for each other.
- Use the shared lock server only when no host with a free paired slot can start a local server.
- Do not queue for `server:lock` while a local server can start.
- Host memory and disk decide how many local servers run. The acquire guards refuse when a host is full.
- Group trials that share one starting state into a lock bundle. A bundle is finite: its members are fixed.
  It closes when its acceptance holds. A new leg needs a new Bead, not another send of the bundle.
- Prepare each bundle as a checked runsheet with non-client workers before you acquire. Then run every ready member in one hold.
- Release each server when its bundle ends. Record the server, its slot, and the host with the evidence.

Kuluu clients, reference clients, and builds share each host's cores and memory. An overloaded host slows every client and spoils timing evidence.
Launch clients through the gated runners. They wait for room and exit 75 when none appears; treat 75 as a queue, not a failure.
Publish each `artifacts/<name>` that a Bead or runsheet cites when your run ends: `python3 scripts/artifact_store.py publish NAME`. Other hosts fetch it from the shared index ([storage hygiene](../../../docs/storage-hygiene.md#shared-index-and-publishing)). Never publish `artifacts/network`.
Shut down each client when its checks finish. Record the host with every measurement, because hosts differ.
Stage fixture changes only on leased accounts. Save the original state first, and verify restoration before you release the account.
In a shared working tree, stage only your own files and never run repository-wide formatters. Other sessions' edits live there.
[Servers](references/environment.md#servers) and [Clients, builds, and disk](references/environment.md#clients-builds-and-disk) give the commands.

### Messages between roles

Use Beads as the message channel:

- Implement asks survey only to audit a new discovery surface: `bd create ... --labels survey-request`. Implement observes single cases itself. Either mode may claim and close a free `survey-request`.
- Survey hands work to implement: make it meet the handoff contract and leave it unblocked.
- Questions about a specific Bead: `bd comment <id> "..."`.

Harness messaging tools can supplement this. They are not visible to other harnesses, so they do not replace Beads.

## Survey mode

- Observe the reference client and Kuluu in matched scenarios. Explore playfully; unexpected features count toward the census.
- Record each discovered feature as a census gap. Trial it in the same run when your fixture reaches it.
  Run `python3 scripts/census_gaps_store.py set "<family>: <scenario>" observation_YYYY_MM_DD=text`. It routes dated notes to history. After a hand edit of a shard, run `python3 scripts/census_gaps_store.py compact`. See `docs/feature-census.md`.
  See [the census](../../../docs/feature-census.md#completion-audit).
- Use the reference source, binary research, and web research for FFXI features. Record provenance for each claim.
- Re-verify rows that are unverified or contentious. Prefer a decided state over a carried-over doubt.
- For each difference, record the reason class: `needs-fix`, `intentional`, or `undecided`, with the reasoning.
- Give an `intentional` row an intent: `remaster-presentation`, `port-addition`, or `reference-defect`. State what makes it deliberate.
- Score a presentation difference inside the 0.9:1 tolerance as matched. State the question for the user on an `undecided` row.
- Write the architecture into `design`: plugin boundary, semantic contracts, ordering, profile, and layout units.
- Group findings under epics so the implementer can work related Beads back to back.
- Audit discovery surfaces and reconcile known gaps before declaring Survey complete. Follow [the census completion audit](../../../docs/feature-census.md#completion-audit).
- Close open gaps before you start a discovery audit. Start an audit only when no gap or resource work is reachable.

### Closing gaps

A gap closes on a paired observation of both clients. Static research records the reference rule and plans the trial; it does not close a gap.
`python3 scripts/next_batch.py --mode survey` lists what gaps wait for, then the reachable open gaps by fixture group, residual gaps first.
A gap is reachable when no open Bead in its `needs` blocks it and no other session holds its owning Bead.

- Dispatch paired workers only from reachable groups. A worker sent to a blocked gap spends its budget rediscovering the block.
- Give a paired worker one fixture group on a fixture that has worked before. Setup failures cascade, and a fresh fixture is cheaper than a debugged one.
  The worker stops and reports at the first fixture or setup failure. A non-client worker repairs the fixture, and the group goes back in the queue.
- When a trial pairs part of a gap, score the paired part and keep the rest in the parent state.
  Add a residual gap only when the branch is reachable now, or names a blocker that no gap in its chain records.
  Do not chain residuals deeper than 2. Never drop an unpaired branch: it stays in the parent `state` until it is paired.
- Name the real blocker in `needs`: a member Bead, a harness or fixture Bead, or a defect Bead. A lock bundle is never a blocker.
  Put the bundle in `bundle`; it names the fixture and never blocks. When a leg ran and the blocker is unclear, write `needs: unknown-blocker:<bundle>`.
  `unknown-blocker` gaps are diagnosed first. Do not send the bundle again for them.
  A non-client worker diagnoses them: read the bundle Bead comments, file the missing harness, fixture, or defect Bead,
  then set `needs` to that id and record `blocker_note`.
- A gap with `bundle` and no `needs` is reachable. Start a local server for it, or join an open, unmet bundle hold.
  Re-apply blocker rewrites with `scripts/census_blockers.py`; see `docs/feature-census.md`.
- Close a bundle when its acceptance holds. Record `acceptance_met` in `docs/feature-census-bundles.json`.
- When gaps wait for a Kuluu defect, make the defect Bead meet the handoff contract and raise its priority. Survey cannot close those gaps itself.
- Edit shared JSON registers by scenario text, not by position, and stage only your own hunks. Concurrent splits and closures shift positions.
- Pace GM commands. A burst can be dropped or applied twice; [Pacing and limits](references/environment.md#pacing-and-limits) gives the interval.
- [The census completion audit](../../../docs/feature-census.md#completion-audit) defines the split, `needs`, `alias_sample`, and the `retail-only` state.

Take totals from the `SUMMARY` block of `python3 scripts/parity_scorecard.py --check-census --summary`. Do not count truncated output.
Its `open by wait` line splits open gaps into reachable, lock bundle, survey resource, implementation, unknown blocker, and other.
The `census` line gives scored and split counts since a date or revision (`--since`). Report both with the open count.
An implement session starts from `next_batch.py --mode implement`: it ranks the Beads that block the most gaps.

## Implement mode

1. Confirm the Bead meets the handoff contract. If it does not, collect the missing observation yourself, usually with a `reference-researcher` worker.
   Implement never waits for a survey session. Keep other ready Beads moving while the observation runs.
   This includes lock-server cases: start an ephemeral local server as [Shared resources](#shared-resources) describes.
   Create a `survey-request` only for a new discovery surface. Never make it block a Bead you can observe yourself.
   `next_batch.py` lists Beads whose only blockers are free `survey-request` Beads. Claim the request, do the observation, close it, then implement.
2. Before editing, consult the relevant sections of [client-plugins](../client-plugins/SKILL.md) and [verify](../verify/SKILL.md).
   Implement through Bevy plugins.
3. Restructure code the change touches when it improves clarity, performance, or fidelity. Preserve other sessions' work.
4. Verify with [verify](../verify/SKILL.md): targeted tests, and Kuluu rendered output against the Bead's recorded reference observation.
5. Review your own comments against `docs/comment-policy.md`. Commit locally with only your files.
   Then run `python3 scripts/hub_push.py` from the `main` worktree, so other hosts receive the commit.
6. Close the Bead with the evidence scope. Leave its scorecard rows as they are; the [re-trial pass](#re-trial-pass) scores them.

Do not launch the reference to close a Bead when its recorded observation covers the scenario.
Launch it when the observation is missing, stale against the pin, or too thin to implement from.

## Re-trial pass

Closing a Bead does not change a scorecard row. A row moves to matched only after a paired comparison.
Run `python3 scripts/parity_scorecard.py --check-beads` for counts by family after Bead closures or scorecard changes, and at completion.
The scorecard lives in `docs/parity-scorecard/<family>.json`. Add a row to its family's shard and edit rows by `scenario` text. Scripts use `scripts/scorecard_store.py`.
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
Point paired workers at `scripts/pair_drive.py`. Forbid driver files in the repository root; scratch goes to `build/<actor>/`.
Concurrent code edits need separate files or a private worktree.
Wait for running subagents to report before you close a Bead.

Size client-launching workers from the host, not from the backlog. Extra workers only queue behind the capacity gate:

- Run `python3 scripts/host_capacity.py` before you dispatch them. Start at most the paired-worker slots it reports.
- A paired worker holds one Kuluu and one reference client. Workers that only read, research, or edit files do not count.
- When it reports 0 slots, dispatch non-client work. Wait only when no non-client work remains.
- At 0 slots with queued paired work, start `python3 scripts/host_capacity.py watch --slots 1 --timeout 3600` in the background.
  It exits 0 the moment a slot frees, so you act on the drop instead of on your next manual check.
  Claude Code: run it with Bash `run_in_background`, or use Monitor with `watch --stream` for a line per slot change.
  Codex and pi: run it in a background shell, or call it blocking when no other work remains.
- Tell each worker to shut down its clients between scenario groups, and to treat exit 75 as a queue, not a failure.
- Reserve before you dispatch a paired worker: `python3 scripts/host_capacity.py reserve --actor <actor> --pair`.
  Exit 75 means no slot is free now. Dispatch non-client work instead.
- Put the actor in the brief. The worker prefixes every launch, `check`, and `release` command with `BEADS_ACTOR=<actor>`. The worker releases the reservation at hand-back. See [Host reservations](references/environment.md#host-reservations).
- A worker never stages a local server before its reservation or a successful `host_capacity.py check`.

### Keep the session busy

Trials spend most of their time waiting for clients, samples, builds, and leases. Fill that time with other reachable work.
Run this check before you end a turn, start a wait, or answer a goal check-in:

1. Run `python3 scripts/host_capacity.py` and `python3 scripts/next_batch.py` for your mode.
2. Fill each free paired-worker slot with a reachable group whose fixture and family leases are free.
3. Keep a few non-client workers running; [Pacing and limits](references/environment.md#pacing-and-limits) gives the default. Give them work in this order:
   - In survey mode, resources that open gaps wait for: fixtures, characters, harness tools, trial drivers, and lock runsheets.
   - Recomp or binary research for a trial that is queued, Bead writing, and backlog restructuring.
   - Census audits, when nothing above is reachable.
4. Do your own non-client work: integrate reports, decide reason classes, and restructure Beads.
5. End the turn only when every slot is full or no reachable work remains.
   State the reason in the report, for example "Idle: 0 paired slots; batch has no non-client work."
   Base any "nothing reachable" or "idle" claim on a `next_batch.py` run from the same turn, and quote its reachable line.
   Other sessions close Beads and claims while you wait, so an earlier run goes stale.
   Before you idle at 0 slots with paired work queued, keep a `host_capacity.py watch` running. A freed slot then notifies you.

A held lease, family, or server is not a reason to stop. Take another group or Bead.
Queue for a held resource only when no other reachable work exists.
A goal check-in asks for this check, not only for a status report.

Workers apply the same rule inside their scope:

- During a long sample, build, or lease wait, prepare the next scenario, write evidence, or read recomp source.
- Wait with `scripts/wait_for.py`, which has a deadline and fails when the producer dies. Do not write until-loops or stack waiters on one condition.
- Use the harness's completion notifications. Check intermediate output only when a decision depends on it.

### Worker capability

Choose each worker's capability from the expected difficulty of its task, not from the parent's model:

- `light`: read-only sweeps across many files or logs, and mechanical edits with an exact recipe. Low reasoning effort.
- `standard`: scoped implementation, re-trials, or verification from a written specification. Medium effort. This is the default.
- `deep`: binary or recomp research, multi-crate design, or a fidelity question with conflicting evidence. High effort.
- `frontier`: the most capable model, used rarely. Use it only after a `deep` worker failed on the same question, or on user request. High effort.

Start the task description with the bucket, for example `[standard] implement fk50.61`.
Move a stuck worker up one bucket rather than starting high.
Each harness maps buckets to its own models. Keep model names out of Beads and harness-agnostic text.
[Harnesses](references/environment.md#harnesses) gives each harness's mapping and the hooks that enforce these rules.

Keep standing setup, capture defaults, and cleanup in the shared skills. Use commit attribution supplied by the harness.

The optional `reference-researcher` agent observes the reference or researches the binary, then writes the observable specification into the Bead.
Use it to keep long traces and dumps out of the main context. It does not implement.

## Unattended runs

`scripts/goal` starts a native goal in Claude Code or Codex and supplies the initial task in Pi.
Report progress by batch. On explicit user invocation, use [wrap-goal](../wrap-goal/SKILL.md) to end the run early.
