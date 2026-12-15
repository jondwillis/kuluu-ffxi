---
name: beads
description: Use when working in a repository that uses bd or Beads for durable project task tracking, issue dependencies, blocker management, multi-session handoff, or shared work memory. Trigger when the user asks to find ready work, claim or close tasks, create follow-up work, inspect blockers, recover project context, or choose between local planning and persistent project tracking.
---

# Beads

Use Beads as the shared project task system. Local plans, scratch files, and personal memories are useful, but they are not the durable source of truth for project work.

## First Step

When Beads context is missing or stale, run:

```bash
bd prime
```

If that prints nothing, check whether the repository has an active Beads workspace:

```bash
bd where
```

## Preferred Route

Use the `bd` CLI when shell access is available. It is the most compact and direct Beads interface.

## Core CLI Workflow

1. Find work:

```bash
bd ready
bd list --status=open
bd list --status=in_progress
```

2. Inspect before editing:

```bash
bd show <id>
```

3. Claim work atomically:

```bash
bd update <id> --claim
```

4. Create durable follow-up work when implementation reveals new tasks:

```bash
bd create "Short title" --description="Why this exists and what needs to be done" --type=task --priority=2
```

5. Close completed work:

```bash
bd close <id> --reason="Completed"
```

## Reference evidence overrides incomplete task wording

Classify Kuluu defects using [the reference evidence gate](../reference-client/SKILL.md#before-changing-client-behavior).
For Kuluu-only corrections, record reproduction evidence, independent expectations, architecture, and Kuluu acceptance checks before implementation.
Do not create blocking reference prerequisites for these corrections.
Reference execution and disassembly can inform diagnosis without blocking implementation or verified Kuluu-bug closure.
Track unresolved reference comparisons separately and preserve their evidence limitations.
Apply the remaining reference workflow to reference-derived behavior, fidelity acceptance, and extractions that require that baseline.
Do this even when an existing task lacks reference criteria or says to compare after implementation.
Check existing observations for applicability before creating duplicate research tasks.
Add missing observable specifications, evidence links, and comparison acceptance to the affected work.
When observations are missing, create or reuse scoped observation tasks and add blocking dependencies before implementation starts.
A claim, priority, or ready status does not satisfy the evidence prerequisite.
Implement from the recorded observable specification, not by transcribing recomp output or disassembly. See the source rules in `AGENTS.md`.
Record host-only boundaries explicitly instead of inventing reference equivalents.

Before scoring a scorecard row as matched, apply [paired verification](../verify/SKILL.md#compare-against-the-observed-specification).
Closing an implementation Bead needs its tests and a Kuluu check against the recorded reference observation, not a new reference trial.
Close proven Kuluu corrections using their Kuluu acceptance checks, without claiming unverified reference fidelity.
Keep unmet behavior acceptance open, with the specific blocker and evidence scope.
Do not close behavior work solely because its refactor, unit tests, or composition checks pass.
Harness, documentation, and build-only tasks use direct checks when they change no observable game behavior.

## Record probe scope

For client observations, use [direct state probes](../verify/SKILL.md#choose-the-state-probe) instead of server getters or GM commands.
Record whether evidence describes client publication, rendered output, server configuration, or a fixture mutation.
Keep registered-server and loaded-client actor counts separate. Missing probe coverage is an evidence gap, not proof of absence.

## Architectural direction for client work

Apply this section when creating, triaging, or claiming client behavior work, including bugs and audit findings.
Read [client-plugins](../client-plugins/SKILL.md) for boundary and composition decisions.
Use `bd create --design` or `bd update --design` to record actionable direction:

- Current owner and relevant source locations.
- Target plugin or existing plugin reuse; explain when no boundary change is needed.
- Typed semantic inputs, outputs, and exclusive state or command owners.
- Ordered system sets, state freshness, and relevant lifecycle cleanup.
- Baseline, enhancement, or replacement selection and intentional differences.
- Migration scope, linked extraction subtasks, and composition acceptance checks.

Keep protocol state machines independent of Bevy when that preserves their existing boundary.
Name the plugin that owns their client integration; avoid moving transport internals into ECS without a concrete need.
Proposed plugin and contract names are design targets until implemented.
Mark uncertain architecture as provisional, with the decision needed before implementation.

When central bootstrap or shared dispatch owns the behavior, create scoped extraction subtasks instead of writing only "use plugins."
Each subtask names the code to move, previous registration to remove, ownership transfer, and verification criteria.
Use `--parent <id>` for hierarchy and real dependencies for required ordering.
Link shared extraction work from each affected issue; avoid duplicate refactors for the same owner.
Preserve another agent's design and corrective work. Add linked follow-ups when extraction requires a separate change.
Keep architectural acceptance open until verified, even when the immediate defect is fixed.

A small correction inside an established plugin can record existing ownership without adding a refactoring task.
Non-client work needs only architecture relevant to its scope.

## Keep the backlog coherent

Prefer updating existing Beads over creating new ones.

- Before creating a Bead, search for related work: `bd search <terms>`, `bd find-duplicates`, `bd list --label <area>`.
- Add a new finding to the existing Bead that covers it. Create a Bead only for a distinct finding.
- Give discovered follow-ups a lower priority than the work in progress, unless they block it.
- When several Beads share a feature or owner, group them: create or reuse an epic, then `bd update <id> --parent <epic>`.
- Split a Bead that mixes independent outcomes into subtasks under it. Merge true duplicates with `bd duplicate`.
- Mark replaced Beads with `bd supersede <old> --with <new>`. Add real ordering with `bd dep add`; hierarchy alone does not block.
- Keep the hierarchy shallow: epic, task, subtask.
- Give each Bead one goal that a named check decides, such as a test, a paired trial, or a golden.
  Loops close work only on a measurable result. A vague goal makes the next session guess. See the north star in `AGENTS.md`.

## What Belongs In Beads

Use Beads for:

- shared project tasks
- blockers and dependencies
- discovered follow-up work
- work that must survive thread reset, compaction, or handoff
- status that another person or agent should be able to resume

Use agent-local planning tools only for the current turn's execution checklist. Do not treat them as shared project state.

## Rules

- Do not create markdown TODO files as the source of truth when Beads is available.
- Do not use `bd edit`; it opens an interactive editor. Use `bd update` flags instead.
- Prefer `--json` when parsing `bd` output programmatically.
- Read issue history with `bd history <id> --events`. The shared Dolt database holds it for every host.
- Keep `audit.enabled` off. `.beads/interactions.jsonl` is not tracked in Git.
- If hooks are installed, `bd prime` may already be injected. Run it manually when context is missing.
- Do not auto-close or mutate tasks unless the work is actually complete.
