# Bead cycle: this deployment

The skill states the rules and their reasons. This file states how the current Kuluu deployment carries them out.
When servers, hosts, limits, or harnesses change, update this file and leave the skill's rules alone.
[Kuluu hosts](../../../../docs/hosts.md) describes the machines and shared services.

## Contents

- [Identity](#identity)
- [Leases](#leases)
- [Servers](#servers)
- [Clients, builds, and disk](#clients-builds-and-disk)
- [Pacing and limits](#pacing-and-limits)
- [Harnesses](#harnesses)

## Identity

- Actor form: `<role>-<short-id>`, for example `implement-7f3a`. Workers append a suffix, for example `survey-f8a8-w7`.
- `scripts/goal` sets `BEADS_ACTOR` and holds a `session:$BEADS_ACTOR` lease while the harness runs.
- In a session started another way, take `python3 scripts/lease.py acquire active:$BEADS_ACTOR --ttl 8h` and renew it.
- Without either lease, claims look abandoned after 36 hours, and `backlog_hygiene.py --apply` resets them.
- Worker command form: `BEADS_ACTOR=survey-f8a8-w7 python3 scripts/lease.py acquire --pool pair --note <bead>`.
- A `bd` claim lease lasts 5 minutes. After that, `bd update --assignee` lets another actor take a Bead whose worker still runs.
  While workers run, the coordinator keeps `python3 scripts/claim_heartbeat.py --owner-prefix <coordinator>-w --for 3h` in the background.
- Before you reassign an `in_progress` Bead, check `lease.py list` for a live lease of its worker or its session. An expired claim alone does not prove a dead worker.

## Leases

```sh
python3 scripts/lease.py acquire --pool pair --note kuluu-next-abcd   # one reference and one Kuluu account
python3 scripts/lease.py acquire --pool kuluu --note kuluu-next-abcd  # one Kuluu account
python3 scripts/lease.py acquire reference-port:54300 --ttl 30m
python3 scripts/lease.py acquire zone:230 --ttl 30m --note kuluu-next-abcd  # zone work on the shared server; on exit 3 go local, never wait
python3 scripts/lease.py acquire server:lock --wait --wait-timeout 30m --note "!addtime for dusk lighting"
python3 scripts/lease.py queue
python3 scripts/lease.py list
python3 scripts/lease.py release reference-port:54300
python3 scripts/lease.py release --all                                # the owner's leases, but keeps local-server* and session:*
python3 scripts/lease.py release local-server:<N>                     # a local server lease: release it by name, or add --include-shared to --all
python3 scripts/lease.py beat                                         # refresh the heartbeat; no expiry change
python3 scripts/lease.py reap --owner-prefix survey-f8a8-w --dry-run  # plan the release of dead workers
```

- A `build:` lease covers one folder: `build:idx-X` equals the absolute path of `target/idx-X` in the main checkout.
- Build directory and port leases belong to one host. Every other lease is shared through the Beads Dolt server.
- Exit 3: every candidate is held; the holders are printed. Exit 4: the shared store is unreachable.
- Account leases print character names and the private credential path from `docs/trial-characters.json`.
  The registry holds identities only. Each entry's `fixture` note describes its character state.
- Release a dead owner's lease with `--force`, and record it in Beads.
- Every acquire and renew records a heartbeat `beat`. Workers take `--ttl 30m` and renew at each sample or step.
  Pass the TTL again on renew: `python3 scripts/lease.py renew <resource> --ttl 30m`. A bare renew resets it to 2 h.
  A dead worker's lease then ends in 30 min, not 2 h.
- A worker in a long wait runs `lease.py beat` at least every 15 min. A silent worker looks dead to `reap`.
- `lease.py reap` handles dead owners; [Pacing and limits](#pacing-and-limits) gives the procedure.
- Empty pair pool: run `python3 scripts/provision_trial_pair.py --pairs 2` (pre-authorized; `--dry-run` previews).
  It clones a level 99 character into new accounts, writes private credential files, and adds registry entries.
  It never changes an existing account. `--race N`, `--place zone:x,y,z,rot`, and `--template charid` vary the fixture.
  Commit the `docs/trial-characters.json` change. Record fixture changes on the owning Bead, and in the entry's `fixture` note when they stay.
- Focus lease: `focus:<host>` guards spans that take the keyboard, the mouse, or window focus. The scripts take it for you:
  `run-client.py --focus`, `run-reference.py --focus`, `capture_keydrive.py --burst`, and `pointer_window.py`.
  Wrap other commands with `python3 scripts/focus_cue.py hold --note <bead> -- COMMAND`. Take it only for the span, never for a whole session.
  The menu bar shows "HANDS OFF" during a span that takes input. A 10 s warning comes first when a person used the machine in the last minute. See the [verify skill](../../verify/SKILL.md#focus-lease-and-hands-off-cue).
- `hub_push.py` takes `hub:push` after it loses its first push race, and holds it until it ends.
  Other pushes wait up to 75 minutes while it is held. `KULUU_PUSH_TURN=off` skips the turn.
- Trial accounts allow one active client per account per server. Characters on one account do not isolate sessions.
- Restore a character from a complete row dump with `scripts/fixture_restore_sql.py`.

## Servers

- Shared server: `xi-trial`. Lock server: `xi-survey`. Both run on the host that serves shared services.
- The `server-clock` lease is retired; `lease.py` refuses it.
- Lock holds: `python3 scripts/synthetic_provider.py lock acquire` leases `server:lock`, queues FIFO, and starts the server.
  `lock release` resets the database from the baseline. `lock status` shows the holder and queue.
  Send world-state commands such as `!addtime` and `!setweather` only to a local server or the lock server.
- GM command gotchas and server staging recipes: [trial server and GM notes](../../../../docs/trial-server-gm-notes.md).
- Lock bundles are Beads with label `lock-bundle`. Members are bundle children or Beads linked with `bd dep add <bundle> <member> -t tracks`.
  A `tracks` link keeps the member's parent and does not block. `scripts/next_batch.py` lists bundles and tags them `[lock]`.
  A bundle is finite. Its member list is fixed, and `docs/feature-census-bundles.json` records when its acceptance holds.
- Local servers: `python3 scripts/synthetic_provider.py local any lock acquire --why <cause>` starts an ephemeral lock-server copy in the first free slot.
  `--why` is required: `time`, `weather`, `transport`, `restart`, `overlay`, `inject`, `db`, `empty-zone`, `zone-busy`, `fishing`, or `other`.
  A slot with no logged-in client for 20 minutes is released by any later acquire or reap, whoever holds it.
  To apply a fixture's registry `sql_staging` and restart map, run `local N stage-fixture <fixture-id>` after acquire (add `--dry-run` to print).
  It prints the slot N and the client ports. Run later commands as `local N ...`, and end with `local N lock release`.
  A host runs up to 8 slots, the Mac mini included.
  A local stack is lazy by default: its map server loads each zone at the first entry.
  It idles at 1% of a VM core and 0.2 GiB, and at 4% with 3 zones loaded (checked with both clients 2026-12-15).
  In lazy mode ships and transports do not run, a loaded zone never unloads, and `GetNPCByID` or `GetMobByID` in an unvisited zone returns nil.
  `--full` starts every zone, as the shared server does: 0.85 VM cores idle and about 3 GiB. `--why weather`, `--why transport`, and `--why fishing` select it.
  Weather, instances, battlefields, and zoneline walks are not checked in lazy mode. Pass `--full` for instance and battlefield work.
  When a lazy stack lacks something the trial needs, acquire again with `--full` and run `friction.py add --kind lazy-server`.
  The flow report counts lazy and full holds. Those counts and the `lazy-server` notes decide if the shared server can go lazy.
  `--zones 230,231` loads only those zones at start: 3 zones idle at 3% of a core and 0.2 GiB, 30 zones at 24% and 0.5 GiB.
  A visit to a zone outside the `--zones` list drops the client to the launcher, so name every zone the trial visits.
  The memory, disk, and CPU guards refuse when a host is full.
  `--from <snapshot>` or `--from trial` picks the starting state. `local N snapshot save <name>` saves a prepared state for later holds.
  [The synthetic provider](../../../../docs/synthetic-provider.md#local-server) gives ports, sources, and limits.
  Local slot accounts differ from leased accounts. Get their credentials with `local N creds SOURCE OUT`: SOURCE is a trial credential file under the reference credential root, OUT an absolute path.
  Launch Kuluu with `FFXI_AGENT_LISTEN` set. Without it, `pair_drive` GM lines fail on the Kuluu side.
  After an unclean client exit, wait about 90 s before the next login. An earlier login fails with "select refused 201".
  After `!addtime`, a running client re-reads the clock only at zone-in. Hop zones before capturing.
  A second client attached to the Kuluu agent socket silently blocks `pair_drive` GM lines. Attach only one.
- Reference control port: `run-reference.py` leases `reference-port:<port>` and refuses a held or busy port.
  Control commands do not check the owner. Set `XI_CONTROL_CHARACTER`, so `pair_drive.py` and `slash_line.py` check the character.
  Leasing `reference-port:<port>` by hand also tests the real port.
  A port stays busy for about 60 s after its reference exits. Wait, or take another port.
  `lease.py clear reference-port:<port>` shows a stale reference you own; `--yes` ends it. It never ends one under another owner's live lease.
  A forced exit can leave the account logged in until the server times it out. Record each clear in Beads.
- A hung network share hangs `lsof`. The harness gives each call a deadline through `scripts/lsof_deadline.py`; never run bare `lsof`.
  Without an answer, `stop_client.py`, `lease.py`, the world-state guard, and `reference_readback.py` use the launch record of the port.
  With no usable record, they refuse or report unknown. `claim_reap.py` and `backlog_hygiene.py` then remove no worktree.
  `artifact_store.py` reports a share that does not answer as unavailable and refuses the offload. Do not run `find` over `artifacts/` then.

## Clients, builds, and disk

- `python3 scripts/host_capacity.py` shows clients, load, memory, and free paired-worker slots. The [verify skill](../../verify/SKILL.md#host-capacity) gives the limits.
- `python3 scripts/host_capacity.py watch [--slots N] [--timeout S] [--stream]` waits for free paired slots. It exits 0 when they free and 75 at the timeout.
  Add `--actor A --pair` to reserve the slot for A in the same step. A separate reserve can fail when idle cores fall in between.
- `scripts/run-client.py` and `scripts/run-reference.py` wait for room, by default up to 15 min, then exit 75.
  Before that, they wait up to 150 s (`KULUU_SESSION_WAIT`) for the server to time out a stale session on the account.
  They exit 2 when a client on this host still runs on the account. `scripts/stale_session.py --credentials FILE` reports the state.
- Reserve a paired slot for a worker before you dispatch it. See [Host reservations](#host-reservations).
- `scripts/cargo.py` queues compilations in per-host slots: two by default, `KULUU_BUILD_SLOTS` elsewhere. A `build slots:` line means it waits. `check` and Clippy use two light slots of their own (`KULUU_CHECK_SLOTS`).
  Builds run at nice 10 and use every core. Clients preempt them, so builds do not wait for clients.
  Before a timing, motion, audio, or frame-pacing capture, run `python3 scripts/host_capacity.py quiet --actor A --ttl 20m`.
  New builds of other actors then wait. Run `quiet --actor A --end` after the capture; `release` also ends it.
  `python3 scripts/build_slots.py` prints the wait and compile time per actor. `build-times.jsonl` separates `load_wait_s` from `slot_wait_s` and names the `target`.
  `flow_report.py --summary` prints the totals for the day.
- Build first, then reserve the trial slot. A reservation that waits on a build holds client room idle.
  Build one executable per commit, and share it between workers with `scripts/run-client.py --executable` under its `build:` lease.
- Keep Cargo target directories on local disk. A build with its target on the `/Volumes/Kuluu` share took 34 minutes.
- A client that needs focus waits on the `focus:<host>` lease; plan non-focus work for the wait.
- Reuse a target with its `build:<path>` lease. Never rebuild a target while a client runs from it; launch with `scripts/run-client.py --executable`.
- Allocate an auxiliary target when concurrent runs need isolation.
- Lower the Kuluu frame cap for checks that do not depend on timing.
- Format your own Rust files with `rustfmt --edition 2021`. `cargo fmt` rewrites other sessions' files.
- Disk: the [shared storage policy](../../../../docs/storage-hygiene.md) covers artifact tiers and worktree retirement.
  The hourly hygiene job tiers idle artifacts when free space falls below the reserve. Mount Kuluu so it can.
  Run `python3 scripts/storage_hygiene.py --apply` to act at once.
  Preserve active sessions and evidence. Record the recovery and the next verification check in Beads.
- Evidence: check the exit status of `artifact_store.py evidence-dir` before you use its output.
  Never chain a delete of raw captures after their copy in one command.

### Host reservations

A reservation holds client slots for one worker actor, so its later launches do not queue. It is host-local.

- Worker: reserve when the Kuluu build is ready, not before. A reservation held through a build blocks other trials.
  Run `BEADS_ACTOR=<actor> python3 scripts/host_capacity.py reserve --actor <actor> --pair --ttl 90m`. Use `--kind kuluu` or `--kind reference` for one client.
  Exit 75 means no slot is free now. Wait with `host_capacity.py watch --slots 1 --timeout 170`, then reserve again.
- Coordinator: dispatch a paired worker when `host_capacity.py` reports a free slot. Put `<actor>` in the brief as its `BEADS_ACTOR`.
  Reserve for the worker at dispatch only when its build is already done.
- A reservation counts as busy cores and memory for every other actor, for `check`, and for the free-slot count.
- The reserving actor's launches of the reserved kinds pass at once, with the `reserved` rule in `admissions.jsonl`.
  A running client replaces its reserved kind, so nothing counts twice.
- The reservation stays when the worker's clients exit, so it can relaunch between scenario groups.
  It ends at `release` or when its TTL ends. A repeat `reserve` renews the TTL.
  The coordinator sets `--ttl` above the expected worker run time.
  Before a relaunch, the worker runs `BEADS_ACTOR=<actor> python3 scripts/host_capacity.py reserve --actor <actor> --pair` when the TTL may have passed.
- Worker: prefix every launch, `check`, and `release` command with `BEADS_ACTOR=<actor>`. Admission matches the reservation to that variable.
  Confirm the reservation with `host_capacity.py reservations`.
- Worker: run `python3 scripts/host_capacity.py release --actor <actor>` at hand-back. Release does not stop clients.
  Never stage a local server before your reservation exists or `host_capacity.py check` passes.
- `host_capacity.py reservations [--json]` lists them. `host_capacity.py hook` lets a worker that names a reserved actor through at 0 slots.

## Pacing and limits

- GM commands: send each once, at least 2 s apart. Bursts are dropped or applied twice.
- Waiting: one `scripts/wait_for.py [--pid PID] CONDITION` call per wait, with its default timeout and no heartbeat.
  If the call times out (exit 3), repeat the same call. `--sleep N` is a plain pause.
  Claude Code moves a worker's command to the background after 180 s, whatever its Bash timeout. The 170 s default stays under that.
  Never use short polls or `sleep` loops. Each poll is a turn that reads the whole context again.
  `cargo.py` repeats its `build slots:` line while it queues, so no-output watchdogs stay quiet.
- Size a worker brief to end below about 150K tokens of context: one Bead or one scenario group.
  Each turn reads the whole context again, so a long worker pays more for each step. Hand a longer task back with a `Next check:`.
  The harness and the user choose the compaction limit. `flow_report.py --summary` counts workers above 200K.
- Keep workers running up to twice the host's Cargo build slots: 4 on the MacBook, 2 on the mini. Paired workers count too.
  Every worker builds, so more workers only queue for the slots. On 2026-12-12 the mini queued 4 paired workers and ran no trial.
  One session then fills its host. A second session on the host adds a coordinator, not compute.
  The user can set another limit. `flow_report.py --summary` prints the mean workers at once.
- Up to three more workers per host can run above that limit when their work needs no compilation (one from 2026-12-19, three from 2026-12-23).
  A no-build worker that launches a client still needs a `host_capacity.py` reservation, so client room limits the paired ones.
  Fill these lanes first when the build queue is long: `cargo.py` prints the queue forecast.
  Put `no-build` after the bucket tag in its description: `[standard] no-build: repair handoff fields on <id>`.
  Give it research, a reference observation, a census gap, Bead repair, or a stored-evidence check. Give it no Rust change.
  Tell it in the brief to run no `cargo.py` build, check, test, or Clippy command, and no script that compiles.
  `ci_gate.py`, `hub_push.py`, `check-contracts.py`, `check-blocking-policy.py`, and `check-installs.py` compile.
  If it finds that the work needs a build, it records that on the Bead and hands back.
  `flow_report.py --summary` prints a `no-build` cell (workers, cost, landed, closed) beside the bucket cells.
  The flag `no-build-compiled` names each such worker that the build log shows compiling. Then count it against the limit.
- After an API usage-limit outage, a crash, or any worker death, reap before you redispatch:
  `python3 scripts/lease.py reap --owner-prefix <coordinator>-w --dry-run`, then run it without `--dry-run`.
  It needs `--owner` or `--owner-prefix`, so it never reaps a live coordinator.
  A lease is dead when its TTL has passed, or when its TTL is 30 min or less and its heartbeat is older than `--grace` (default 20 min).
  A queue waiter is alive while its queue heartbeat is current. `--grace 0s` skips the wait.
  Use `--grace 0s` only for an owner that you know has stopped.
- The reaper acts in this order:
  1. It lists the owner's clients by PID, taken from the admission records, with the `/shutdown` route.
     `--terminate-clients` sends SIGTERM to those PIDs only. It never sends SIGKILL and never matches by name.
  2. It stops the owner's local servers and the lock server through `synthetic_provider.py ... lock release`.
  3. It releases the remaining leases. An `account:` or `reference-port:` lease stays while a client of the owner runs.
  Exit 3 means something remains: a client, a failed server stop, or a lease recorded on another host. Run it there.
- After the lease reap, reap the claims. Run the dry run first, then add `--apply`:
  `python3 scripts/claim_reap.py claims --owner-prefix <coordinator>-w`.
- `claim_reap.py tidy` prunes merged worktrees each hour, from the storage LaunchAgent and from `scripts/goal`. Do not ask the user for it.
  The prune moves a worktree's ignored files, such as scratch frames and logs, to `build/worktree-archive/<branch>` first.
  It also removes worktrees whose commits main holds as equal patches, and clean unmerged ones idle for 7 days. Their branches stay.
  It keeps dirty, locked, busy, leased, and recently used worktrees. A merged one with its own commits goes after 1 h idle, a new one after 2 h. `python3 scripts/claim_reap.py worktrees` reports them.
  - `claims` returns an `in_progress` Bead to open when its worker actor (`*-w<digits>`) has no live lease, client, or process.
    It also needs no Bead update within `--grace` (default 2 h). It never touches a human, a session actor, or an unassigned claim.
  - Liveness covers this host only. On a multi-host hub, dry-run on each host or raise `--grace` before `--apply`.
  - `worktrees --prune-merged` moves ignored files to `build/worktree-archive/<branch>`, then removes the worktree.
    It skips links, so evidence behind the `artifacts/<actor>` link stays in the main checkout.
    `python3 scripts/artifact_store.py locate PATH` finds a file that a removed worktree held.
  - The note records the old assignee, the reason, and the last `Next check:` text. Read it before you redispatch.
  - Pass `--bd-dir <main checkout>` from a linked worktree that cannot reach the Beads database.
  - `worktrees` lists trees with commits that main lacks, with an owner hint, last commit date, and clean state. It removes nothing without `--prune-merged`.
    It never forces a removal and never deletes a branch. Merge or discard the unmerged trees by hand.
- Claude Code: `.agents/hooks/reap_on_limit.py` runs the reaper on `StopFailure` (`billing_error`, or `rate_limit` with a
  usage-limit text) and on `SubagentStop` when the worker transcript ends in a limit message.
  Whether `StopFailure` fires for a subagent turn is unconfirmed; `SubagentStop` covers it.
  `.agents/hooks/worker_stop_reap.py` also runs on `SubagentStop`, at the end of every worker turn.
  After the worker's final report it reaps that actor with `--grace 0s --terminate-clients`. Before it, the normal grace keeps a live worker's leases.
  `worker_actor.py` records `agent_id -> actor` in `build/flow/worker-actors.json`; an agent without an entry, and a coordinator, are never reaped.
  It logs to `build/flow/worker-reap.jsonl`. `SubagentStop` does not fire on TaskStop (checked 2026-12-12); the lease loop below covers that case.
- All harnesses: the lease loop of `scripts/goal` runs `lease.py reap --owner-prefix "$BEADS_ACTOR-w" --terminate-clients` every 15 min at the normal grace.
  Codex and pi rely on this loop, or run the reaper by hand on resume, as above.

## Harnesses

Bucket mapping and enforcement:

- Claude Code: tag the Agent description and pass `model` and `effort`. `scripts/harness_buckets.py` holds the bucket table, Claude Code's model alias for each bucket, and the effort rules.
  The hook also accepts `standard` at low or high and `deep` at low or medium; SKILL.md, Worker capability, says when.
  PreToolUse hooks enforce these rules, and a SubagentStop hook reaps stopped workers:
  - `.agents/hooks/subagent_bucket.py` denies a spawn whose bucket, model, and effort disagree, and a `kuluu-worker` spawn with `isolation: worktree`.
  - `scripts/host_capacity.py hook` adds the capacity line, and at 0 slots denies a worker whose prompt launches clients. The message points at `watch`. `queue-ok` in the description overrides.
  - `.agents/hooks/worker_actor.py` denies a subagent's lease, lock, or claim command that names no actor of its own.
    It also denies a worker's Git change or file edit in the main checkout.
  - `.agents/hooks/worker_stop_reap.py` (SubagentStop) reaps the stopped worker's leases, server, and clients; see Pacing and limits.
  - `scripts/memory_check.py hook` denies a `bd remember` that reads as a per-run log or exceeds the memory budget.
  Session-start hooks run `hub_push.py --status` and `memory_check.py --startup`. Ordinary workers inherit loaded project instructions.
  Dispatch Bead workers with `subagent_type` `kuluu-worker` (`.claude/agents/`). The call still sets the bucket `model` and `effort`.
- Codex and pi have no SubagentStop event. The `scripts/goal` lease loop reaps dead workers of its session instead.
- Codex: ask for the named agent, for example "spawn kuluu-worker" or "spawn reference-researcher" (`.codex/agents/`). Give each worker the model and effort of its bucket.
  Session-start hooks run `hub_push.py --status` and `memory_check.py --startup`. Run `host_capacity.py` before dispatch, and `host_capacity.py watch` in a background shell at 0 slots.
  Check worker commands for an actor, and check a new memory against `.beads/PRIME.md` yourself.
- pi: no built-in subagents. Work sequentially, or install a subagent extension such as `pi-subagents` and record that choice.
  A pi worker reads the body of `.claude/agents/kuluu-worker.md` once, as its standing rules.
  Run `hub_push.py --status`, `memory_check.py`, and `host_capacity.py` (or `host_capacity.py watch` at 0 slots) yourself, and check worker commands for an actor.

Provider profiles:

- `scripts/harness_buckets.py` resolves a bucket route for a provider profile. `native` (the default) pins nothing, so Claude Code aliases resolve through the user's settings. `nexus` sets the main model to Nexus Auto and pins every Claude Code tier alias to `auto`.
  `hybrid` keeps the main model on native Claude Opus and pins every tier alias, so every worker, to `auto`.
- `scripts/goal -p NAME` or `--profile NAME` selects a profile for one run. Repeat `-r BUCKET=TARGET` or `--route BUCKET=TARGET` to override one tier, one flag per route; the target is `native`, `auto`, or a model id.
  `-m MODEL` or `--main MODEL` overrides the main model. A main alias whose slot is pinned resolves to its native Claude model id.
  Claude Code gets the pins as process environment variables and `--model`. Codex and pi get a routing line in the appended instructions.
  The profile is exported as `KULUU_GOAL_PROFILE` and recorded in the session lease note.
- User profiles live in `~/.config/kuluu/harness-profiles.json` (or `$KULUU_PROFILE_FILE`): `{"profiles": {"name": {"main": "auto[1m]", "routes": {"frontier": "native"}}}}`.
