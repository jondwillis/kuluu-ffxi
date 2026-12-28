---
name: bead-cycle
description: Run the Kuluu fidelity loop on Beads in `survey` or `implement` mode and coordinate concurrent agent sessions. Use it whenever a session picks, claims, trials, implements, or closes Beads, dispatches workers, or leases shared trial resources, even when the request names only one of those steps.
---

# Bead cycle

Two roles share one backlog. Each session runs one mode:

- `survey`: observe both clients, research FFXI features, and write implementation-ready Beads. Do not edit client source.
  It runs only while a census or scorecard gate needs it; see [Survey mode](#survey-mode).
- `implement`: take ready Beads, implement them, verify them against the recorded reference observation, commit, and close them.

The [handoff contract](#handoff-contract) connects the two modes. Survey writes to it; implement checks against it.
The north star, the fidelity target, and the way-forward rules are in `AGENTS.md`. Apply them in both modes.
Each mode is one loop with one measurable goal. Survey ends at `Survey due: no`. Implement moves rows to `matched`.
This skill is part of the harness. When a rule here is wrong or unclear, record friction and fix the rule in the repository.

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
   When the finding is client behaviour, file its [row or gap](#a-row-or-gap-for-each-behaviour-bead) in the same step.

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

Use the shared server unless the trial is on the isolation list below.
One shared map server serves every session. Each local stack costs its host about one core and 3 GiB.

Classify each trial before you start it, by what it changes:

- Shared-server work changes only your leased characters and your own fixture rows.
  It covers UI, menus, inventory, chat inside a leased pair, `!pos`, GM commands on those characters, and most timing captures.
- Zone work changes one zone for every player in it: a spawned mob, an NPC or door state, or a zone-wide `!exec`.
  Run it on the shared server under a zone lease.
- Isolated work needs a private server. The isolation list is fixed:
  server time, weather, a map restart, a Lua overlay, injected packets, and database edits beyond your own characters and fixture rows.
  A trial that needs an empty zone is isolated work too.

Zone lease: `python3 scripts/lease.py acquire zone:<id> --ttl 30m --note <bead>`. Release it when the trial ends.
Never wait for a zone lease. On exit 3, start a local server with `--why zone-busy`. A waiting worker can deadlock; a second stack cannot.
Never run isolated work on the shared server. It changes the state that other sessions' trials depend on.
Run it on an ephemeral local server.

- Each worker or bundle takes its own local slot, so sessions do not wait for each other.
- Give the cause on every local acquire: `--why time`, `weather`, `transport`, `restart`, `overlay`, `inject`, `db`, `empty-zone`, `zone-busy`, `fishing`, or `other`.
  The flow report counts the causes; they show whether shared-first holds.
- The reaper releases a local server that has had no logged-in client for 20 minutes, whoever holds it. Acquire again when you need one.
- A local server loads zones at first entry and runs no ships. `--why weather`, `--why transport`, `--why fishing`, or `--full` starts every zone.
  A lazy server sends fishing chat messages with wrong numbers.
  When a lazy server lacks something the trial needs, run `friction.py add --kind lazy-server` and acquire again with `--full`.
- When another session changes shared state under your trial, run `friction.py add --kind contamination` and repeat the trial.
- Use the shared lock server only when no host with a free paired slot can start a local server.
- Do not queue for `server:lock` while a local server can start.
- Host memory and disk decide how many local servers run. The acquire guards refuse when a host is full.
- Group trials that share one starting state into a lock bundle. A bundle is finite: its members are fixed.
  It closes when its acceptance holds. A new leg needs a new Bead, not another send of the bundle.
  An open bundle keeps its members out of the batches. `next_batch.py` lists each finished bundle that is still open; close it.
- Prepare each bundle as a checked runsheet with non-client workers before you acquire. Then run every ready member in one hold.
- Release each server when its bundle ends. Record the server, its slot, and the host with the evidence.

Kuluu clients, reference clients, and builds share each host's cores and memory. An overloaded host slows every client and spoils timing evidence.
Launch clients through the gated runners. They wait for room and exit 75 when none appears; treat 75 as a queue, not a failure.
Write evidence that a Bead, runsheet, or scorecard row cites to `artifacts/<actor>/`. Scratch stays in `build/<actor>/`.
`artifacts/<actor>` is in the main checkout, so removing a worktree cannot take it. `worker_worktree.py` links a worktree's `artifacts/<actor>` to it.
`python3 scripts/artifact_store.py evidence-dir` prints that directory and makes the link.
Cite `artifacts/<actor>/...`. Never cite a `build/` or `.claude/worktrees/` path; name a Kuluu build by its commit. `scorecard_store.py set` refuses such evidence.
`python3 scripts/artifact_store.py locate PATH` finds where an old cited path went, on this host or in the shared index.
Publish each `artifacts/<name>` that a Bead or runsheet cites when your run ends: `python3 scripts/artifact_store.py publish NAME`. Run it from your worktree. It waits up to 120 s for a busy shared index by default; `--wait SECONDS` goes before `publish`. Other hosts fetch it from the shared index ([storage hygiene](../../../docs/storage-hygiene.md#shared-index-and-publishing)). Never publish `artifacts/network`.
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

A survey run is a triggered run, not a standing session.
`python3 scripts/next_batch.py --mode survey` prints a `Survey due` block: one count for each gate that only a survey run can clear.
Start a survey run only while a count is above 0. `scripts/goal` refuses the start otherwise.
Read [survey mode](references/survey.md) before you work in survey mode. It holds the observation rules and "Closing gaps".
Work only the triggers above 0. The run is done when the block prints `Survey due: no`; do not fill the session with implement work.
Implement mode owns re-trials, landed Kuluu checks, and `survey-request` Beads.

## Implement mode

1. Confirm the Bead meets the handoff contract. If it does not, collect the missing observation yourself, usually with a `reference-researcher` worker.
   Implement never waits for a survey session. Keep other ready Beads moving while the observation runs.
   This includes isolated cases: start an ephemeral local server as [Shared resources](#shared-resources) describes.
   Create a `survey-request` only for a new discovery surface. Never make it block a Bead you can observe yourself.
   `next_batch.py` lists Beads whose only blockers are free `survey-request` Beads. Claim the request, do the observation, close it, then implement.
   Its batches also hold ready `survey-request` Beads, marked `[observe]`. Each one is evidence to collect, not a fix.
2. Before editing, consult the relevant sections of [client-plugins](../client-plugins/SKILL.md) and [verify](../verify/SKILL.md).
   Implement through Bevy plugins.
3. Restructure code the change touches when it improves clarity, performance, or fidelity. Preserve other sessions' work.
4. Verify with [verify](../verify/SKILL.md): targeted tests, and Kuluu rendered output against the Bead's recorded reference observation.
5. Review your own comments against `docs/comment-policy.md`. Commit locally with only your files.
   End the commit message with a `Bead: <id>` trailer for each Bead the commit serves.
   Then run `python3 scripts/hub_push.py` from the `main` worktree, so other hosts receive the commit.
6. Keep your build. When the stored reference half covers the scenario, run the Kuluu check and score the rows in the same launch.
   A worker records `Ready to close:` on the Bead; the coordinator, the session that dispatches workers, closes it after merge and push.
   Before `bd close`, the coordinator runs `python3 scripts/close_check.py <id>...` in the main worktree. It exits 1 when the close would strand an open row.
   Score that row, move it to an open Bead with `scorecard_store.py set "<scenario>" --bead <id>`, or keep the Bead open.
   On a shard conflict at merge, keep both sides' rows: `python3 scripts/scorecard_store.py merge` merges them by scenario.
   `python3 scripts/census_gaps_store.py merge` does the same for the shards in `docs/feature-census-gaps/`.
   For a row or gap that both sides changed, compare the two versions and rerun it with `--take ours` or `--take theirs`.
   A row that needs a live reference, or had no free slot, waits for the [re-trial pass](#re-trial-pass) under an open Bead.
   Without the check, record `Build: <path>` and `Next check: <command>`.
   A landed Bead that stays open after its check gets a note `<actor> <YYYY-MM-DD> landed check ...` with the reason.
   `next_batch.py` then leaves it out of the landed list until a newer commit cites it.

Do not launch the reference to close a Bead when its recorded observation covers the scenario.
Launch it when the observation is missing, stale against the pin, or too thin to implement from.

Merge worker branches as a batch. Each worker already ran its filtered test, so do not test after each merge.
1. Merge every ready worker branch into `main` first.
2. Then run `python3 scripts/ci_gate.py` and one `cargo.py test` pass for the batch, in the background.
   The gate runs the CI format, shape, Clippy, and wasm checks and stamps them, so `hub_push.py` does not repeat them.
   Test only the unit tests of the crates the batch changed. `python3 scripts/changed_crates.py` prints the arguments for `cargo.py test`.
   It prints `-p <crate> ... --lib`. Do not add integration tests: their build took most of a 12-minute pass and held a build slot.
   It prints `--workspace --lib` when the batch changed `kuluu-snapshot`, `ffxi-proto`, a vendored crate, or a manifest.
   Do not run the full `cargo.py test --workspace` during a run. Hub CI runs it on each push.
   Clippy with `--workspace --all-targets` still compiles the tests of every dependent crate.
   When a merged branch touched `SceneSnapshot`, include the snapshot pin and DAT-gated render tests in that pass.
   Run one full `cargo.py test --workspace` at wrap-up only.
3. On a failure, test the merged branches one by one to find the cause. Then run `hub_push.py` once.

Write-ahead is for a host whose build lanes are all busy. Prefer a compiling worker when a lane is free.
A write-ahead worker writes its change and unit tests without a compile, commits with `(uncompiled)` in the subject, and parks.
One build worker merges the parked branches, compiles them as one stage, and keeps one binary for the checks.
Keep each stage small. Start its build at 12 parked branches, or when the oldest branch has waited 90 minutes.
Do not add a branch to a stage after its build starts. Put it in the next stage.
A 45-Bead stage on 2026-12-25 left 30 Beads undecided, and its push ran 78 minutes before it met a conflict.
A change that needs its own check before it joins `main` stays out of the stage. Its author compiles it alone when the lane frees.
Resume that worker for the compile; it keeps its context and its binary. Claude Code: SendMessage. Codex and pi: start a worker on the same branch.

## Re-trial pass

Closing a Bead does not change a scorecard row. A row moves to matched only after a paired comparison.
Most rows need one check: the Kuluu check of the fix scores them against the stored reference half. This pass is for the rest.
The re-trial queue holds open rows whose fix Beads are closed. Its target is 0, because `close_check.py` runs before each close.
Run `python3 scripts/parity_scorecard.py --check-beads` for counts by family after Bead closures or scorecard changes, and at completion.
The scorecard lives in `docs/parity-scorecard/<family>.json`. Add a row to its family's shard and edit rows by `scenario` text. Scripts use `scripts/scorecard_store.py`.
Score one row with `python3 scripts/scorecard_store.py set "<scenario>" --status ... --evidence ...`. It validates the row before it saves.
Lease `retrial:<bead-id>` for the Bead that owns the queued rows, with `scripts/lease.py`. Refresh those rows before starting work.
Do not lease a whole family. Families span hosts and thousands of rows, and row edits by `scenario` text merge through Git.
Use one build, fixture, and launch for compatible scenarios. Take rows of another Bead when a worker holds this one.

1. Reuse paired captures only if they cover the landed behavior, reference pin, game, settings, and scenario.
2. Capture missing Kuluu scenarios on the baseline profile. Compare each with the applicable reference observation.
3. Run a live reference trial for uncovered scenarios, timing, motion, audio, and packet order.
4. Score the row. For a row that still differs, record what differs and reopen its Bead or create a follow-up Bead.

Implement mode runs this pass. Batch queued rows by family and release each Bead lease when done.

## A row or gap for each behaviour Bead

The parity totals count a Bead's work only while it owns an unsettled row or an open census gap.
A behaviour Bead without one hides known work. The session that creates the Bead files it, in either mode. A worker does this too.
Search the scorecard first (`rg -i '<words>' docs/parity-scorecard/`), so one behaviour does not get two rows.

- Both clients were compared and Kuluu differs: add a row.
  `python3 scripts/scorecard_store.py set "<scenario>" --add --family F --status different --reason-class needs-fix --reason "..." --bead ID --evidence PATH --identity KEY`
  `KEY` is an entry of `identities` in `docs/parity-scorecard/_meta.json`, such as `november`, that names the build you compared.
- The reference behaviour is not observed yet: add a gap.
  `python3 scripts/census_gaps_store.py add "<family>: <scenario>" owner_bead=ID basis="<what was seen>"`
- An existing unsettled row covers it: use that row's Bead, and create no new one.
- The Bead needs no row: `bd label add ID no-parity-row`, with the reason or the covering row in its notes.
  This fits tools, fixtures, structure, Kuluu-only enhancements, and behaviour that a matched row already covers.

When a Bead's last open row settles, close the Bead, or file a row or gap for the work that remains.
`python3 scripts/bead_coverage.py --list behaviour` lists the Beads that lack one. A survey run clears that list.

## Handoff contract

A Bead is ready to implement when it records:

- For each case, name the observation's path and section, exact frame or trace slice, and evidence identity.
- Record settings, starting fixture, ordered inputs, and expected output. Identify which cases still require a fresh trial.
  A [chart](references/survey.md#charting-a-gap) can be the observation for the rule it states. Its unknowns are not observed:
  observe one first when it changes what you build.
- Reason class and intended enhancements, if any.
- Architecture in `design`: current owner, target plugin, contracts, system ordering, cleanup, and profile selection.
- Acceptance checks for closure, and the paired scenario that scores the row.
- Parent epic and dependencies.

## Subagents

Delegate independent research and edits when the result is worth a worker's cost.
Each worker rebuilds context and reports back. Brief it once, and do not redo its findings.
Every handoff costs tokens and adherence: the receiver rebuilds context and can miss a rule. Hand off only when the parallel time or saved context is worth it.
Claim each Bead for its worker before dispatch: `BEADS_ACTOR=<worker actor> bd update <id> --claim`. When the claim fails, another owner has the Bead; do not dispatch it. Tell the worker the claim is done.
Send follow-up work on a Bead family to the worker that did the earlier part. Claude Code: resume it with SendMessage; it keeps its context.
Start a fresh worker instead when the Bead notes hold everything it needs and the old worker's context is large.
Group work that shares a build, account, fixture, or integration boundary.
Give workers Bead IDs, evidence locators, acceptance checks, worktree and file boundaries, actor, and known resource exclusions.
Assign integration and closure explicitly. The worker reports commits, checks, evidence, remaining gaps, and released leases once.
Tell each worker to record friction outside its Bead with `scripts/friction.py add`: waits, slow tools, unclear rules, and redone work.
Point paired workers at `scripts/pair_drive.py`. Forbid driver files in the repository root; scratch goes to `build/<actor>/`, evidence to `artifacts/<actor>/`.
Concurrent code edits need separate files or a private worktree.
Claude Code: spawn `kuluu-worker` without `isolation`; a hook denies `isolation: worktree`.
The worker makes its worktree with `python3 scripts/worker_worktree.py --actor <actor>`, on branch `<actor>`. Merge that branch.
When the work builds on unpublished commits, name the branch in the brief: the worker adds `--base <branch>`.
Codex and pi: give the worker a worktree, or tell it to run the same script.
Wait for running subagents to report before you close a Bead.
Keep a worker's worktree until its Beads close. A resumed worker continues there, and its ignored files hold scratch.
After two dispatches of a Bead without a verified fix, stop. Record the cause and the next check on it and take other work.
A later dispatch must ask one measurable question, such as a value to read in both clients. It must not ask for a fix.
`next_batch.py --mode implement` lists a Bead under `Held` after two workers in three days with no commit on `main`.
To dispatch the question, run `bd update <id> --add-label measurable-question`. Remove the label when the worker returns.

Do not dispatch a worker to wait for a build. Start the build yourself in the background and dispatch on its completion notification.
Claude Code: run `scripts/cargo.py` with Bash `run_in_background`, and hold `host_capacity.py watch` the same way. Codex and pi: use a background shell.
Size client-launching workers from the host, not from the backlog. Extra workers only queue behind the capacity gate:

- Run `python3 scripts/host_capacity.py` before you dispatch them. Start at most the paired-worker slots it reports.
- A paired worker holds one Kuluu and one reference client. Workers that only read, research, or edit files do not count.
- When it reports 0 slots, dispatch non-client work. Wait only when no non-client work remains.
- At 0 slots with queued paired work, start `python3 scripts/host_capacity.py watch --slots 1 --timeout 3600` in the background.
  It exits 0 the moment a slot frees, so you act on the drop instead of on your next manual check.
  Claude Code: run it with Bash `run_in_background`, or use Monitor with `watch --stream` for a line per slot change.
  Codex and pi: run it in a background shell, or call it blocking when no other work remains.
- Tell each worker to shut down its clients between scenario groups, and to treat exit 75 as a queue, not a failure.
- The worker reserves its slot when its build is ready: `host_capacity.py reserve --actor <actor> --pair`. A reservation held through a build blocks other trials.
  Count paired workers in the host worker limit. See [Pacing and limits](references/environment.md#pacing-and-limits).
- Put the actor in the brief. The worker prefixes every launch, `check`, and `release` command with `BEADS_ACTOR=<actor>`. The worker releases the reservation at hand-back. See [Host reservations](references/environment.md#host-reservations).
- A worker never stages a local server before its reservation or a successful `host_capacity.py check`.

### Keep the session busy

Trials spend most of their time waiting for clients, samples, builds, and leases. Fill that time with other reachable work.
Run this check before you end a turn, start a wait, or answer a goal check-in:

1. Run `python3 scripts/next_batch.py` for your mode. Its `Capacity` line gives the free paired slots, and its `Scorecard` line gives the totals.
   One run replaces separate `host_capacity.py` and `parity_scorecard.py` calls; repeated gate calls are flagged as polling.
2. Fill each free paired-worker slot with a reachable group whose fixture and re-trial Bead leases are free.
3. Keep a few non-client workers running; [Pacing and limits](references/environment.md#pacing-and-limits) gives the default. Give them work in this order:
   - In survey mode, resources that open gaps wait for: fixtures, characters, harness tools, trial drivers, and lock runsheets.
   - Recomp or binary research for a trial that is queued, Bead writing, and backlog restructuring.
   - In survey mode, [charting](references/survey.md#charting-a-gap) of reachable gaps that client code alone decides.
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
  Example: `python3 scripts/wait_for.py --file-contains build/<actor>/build.log 'Finished' --fail-regex 'error\['`.
- Keep each worker wait call at or under 170 s, then check again. `wait_for.py` defaults to that.
  A longer silent call or `sleep` makes the next turn write the whole context again. Short checks only read it, at about a twentieth of that cost.
- Park a wait that can last over an hour, or whose end is unknown. Record the exact next check on the Bead, release your leases, and report `parked: <condition>`.
  The coordinator watches the condition and resumes you or dispatches a fresh worker when it holds.
- Use the harness's completion notifications. Check intermediate output only when a decision depends on it.

### Worker capability

Choose each worker's capability from the expected difficulty of its task, not from the parent's model:

- `light`: read-only sweeps across many files or logs, and mechanical edits with an exact recipe. Low reasoning effort.
- `standard`: scoped implementation, re-trials, or verification from a written specification. Medium effort. This is the default.
- `deep`: binary or recomp research, multi-crate design, or a fidelity question with conflicting evidence. High effort.
- Each effort above is the default. `standard` also takes low and high effort; `deep` also takes low and medium. State the reason in the brief.
  - Lower effort: the task has an exact recipe or one narrow question. Do not lower the effort of a re-trial.
  - `standard` at high effort: only for a second dispatch of a Bead whose medium worker returned no fix.
- `frontier`: the most capable model, used rarely. Use it only after a `deep` worker failed on the same question, or on user request. High effort.

Start the task description with the bucket, for example `[standard] implement fk50.61`.
For a stuck worker, raise the effort inside its bucket first, then move up one bucket. Do not start high.
Each harness maps buckets to its own models. Keep model names out of Beads and harness-agnostic text.
[Harnesses](references/environment.md#harnesses) gives each harness's mapping and the hooks that enforce these rules.

Keep standing setup, capture defaults, and cleanup in the shared skills. Use commit attribution supplied by the harness.

Dispatch Bead workers as the `kuluu-worker` agent. Its definition holds the standing worker rules: start check, actor, source, waits, trials, and hand-back.
The brief then needs only the per-dispatch facts above. Do not paste or point to a shared rules file; each copy costs every worker its tokens again.

The optional `reference-researcher` agent observes the reference or researches the binary, then writes the observable specification into the Bead.
Use it to keep long traces and dumps out of the main context. It does not implement.

## Unattended runs

`scripts/goal` starts a native goal in Claude Code or Codex and supplies the initial task in Pi.
Before the start it asks `scripts/goal_gate.py`. The rules are in `.agents/goals/trial.json`: session caps per mode, the survey trigger, and the trial end date.
A refused start prints its reasons. Do not work around a refusal; `-f REASON` is for the user.
While a session runs, the launcher refreshes `build/flow/` and the parity dashboard. `python3 scripts/flow_report.py` prints the FLOW lines for a batch report.
Its `--flags` view lists measured waste, such as polling, slot waits, and sessions with no closed Bead. Clear a flag that names your session.
Report progress by batch. On explicit user invocation, use [wrap-goal](../wrap-goal/SKILL.md) to end the run early.
