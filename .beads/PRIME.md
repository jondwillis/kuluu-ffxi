# Beads in Kuluu

Beads (`bd`) tracks all durable work in this repository. Load the bead-cycle skill for the work loop and the beads skill for writing tasks.
AGENTS.md sets commit and push authority. It replaces the generic Beads default, so follow AGENTS.md when they differ.

## Resume

- Your claimed Beads hold the last commit and the next check: `bd list --status in_progress --assignee "$BEADS_ACTOR"`, then `bd show <id>`.
- Pick new work with `python3 scripts/next_batch.py --mode survey` or `--mode implement`. Reading the whole backlog wastes context.

## Write to Beads

- Record evidence, passed checks, and the exact next check on the owning Bead with `bd update <id> --notes`. Any harness can then resume the work.
- Do not use `bd edit`. It opens an editor and blocks the agent.
- Close a Bead with `bd close <id> --reason "..."` only when its acceptance holds.

## Memories

Every session start loads the memories, so each memory costs every later session some context. Keep them few and general.

- Write a memory only for a lesson that applies beyond one Bead, such as a tool quirk, a host behavior, or a lasting user decision.
- Record fixture changes and their reverts on the owning Bead. Also update the registry entry's `fixture` note when a change stays in place.
- Update a related memory in place with `bd remember --key <key>` instead of adding a near duplicate.
- Before work in an unfamiliar area, search older memories with `bd memories <keyword>`.
