---
name: wrap-goal
description: Wrap up an active Kuluu goal when the user wants to pause, end, or hand it off.
disable-model-invocation: true
---

# Wrap up a Kuluu goal

Use only on explicit user invocation. Accept `pause` or `end`, and an optional receiving agent or harness.
Default to a resumable pause. An explicit request to stop immediately limits work to safe cleanup and a handoff.

## Finish the current batch

1. Stop dispatching work and taking new claims. Inventory this run's Beads, workers, background jobs, worktrees, fixtures, and leases.
2. Ask owned workers to stop at the next safe checkpoint. Request their branch or commit, uncommitted paths, checks, remaining work, and cleanup status.
3. Wait for their handback. If a worker cannot finish promptly, preserve its checkout and stop only its owned tasks.
   Recheck the task list for child jobs and idle waiters. Leave other sessions' processes and worktrees alone.
4. Review and locally commit complete, independently verified changes that belong to this run. Stage only owned changes.
   Integrate worker commits when their checks apply and integration is safe. Record unlanded commits and their branch or worktree separately.
   Preserve incomplete work on a named local branch or in its existing worktree. Record the base SHA and any uncommitted paths.
5. Close owned clients and restore fixtures before releasing named leases. Verify restoration and recheck owned processes and leases.
   Keep a lease on any fixture that still needs cleanup. Record the recovery step and owner.
   The launcher releases its own session lease when the harness exits.
6. Update each owning Bead with evidence, completed checks, unfinished acceptance, and the exact next check.
   Reuse an existing Bead for remaining scope. File linked follow-ups for distinct work and add real blocking dependencies where needed.
   Close only Beads whose acceptance is satisfied. Reopen and unassign unfinished claims owned by this run unless ownership was accepted.
   Preserve genuinely blocked status and name the unblocker. Use Beads for cross-harness handoff and identify the receiver when known.
   Put the run summary in the notes of the batch parent or the Bead to resume first, not in a memory.
   Memories load into every session, so a handoff there costs every later run context.

## Set the run state

Check the original goal criteria using existing evidence and inexpensive checks. Mark the objective achieved only when those criteria hold.
For an early exit, report the remaining criteria and pause or end the run as requested.
Use native goal controls where available. Verify the state before reporting it.

- **Codex** — invoke with `$wrap-goal`. Use the native goal tool when available. The CLI has `/goal pause` and `/goal clear`.
- **Claude Code** — for an early exit, run `/goal clear` first, then `/wrap-goal` in the same conversation.
  If invoked while the goal is active, finish the handoff and tell the user to clear it in the client.
  Resume a cleared goal from the Beads checkpoint and the original mode prompt.
- **Pi** — invoke with `/skill:wrap-goal`. Return to the prompt after the handoff. The launcher uses a single task prompt.

Report the run state, landed and preserved work, Bead IDs and next checks, and any remaining owned resources.
