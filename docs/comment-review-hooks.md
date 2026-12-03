# Automatic model-led comment review

The [comment policy](comment-policy.md) is active following approval of the earlier research proposal.
The active assistant owns semantic decisions about its comments.
Hooks deliver review context without running a second model or classifying prose.

## Scheduling

`UserPromptSubmit` resets temporary prompt-delivery state for the current session.
`PostToolUse` supplies the full policy after the first supported edit tool in each turn.
Edits to prose and data files, such as Markdown and JSON, hold no source comments and do not trigger it.
The first shell-tool completion also supplies a shorter conditional reminder.
This covers source edits performed through shell commands without parsing those commands for writes.
Read-only commands may receive that reminder; they require no cleanup.

Supported tools include Codex `apply_patch`, shell commands, and Claude Code `Edit`, `Write`, `MultiEdit`, and `NotebookEdit`.
Codex normalizes unified exec commands to the `Bash` hook name.
Structural event matchers select these tool families; no matcher evaluates comment content.
Later edits remain subject to the same policy, even when their duplicate reminder is suppressed.

The model must review its own comments before committing or declaring source changes complete.
It uses the actual edits and surrounding code to establish scope and judge meaning.
Git status alone cannot establish authorship in a shared worktree.
New files and owned hunks inside already-dirty files are both in scope.
The hook does not enumerate dirty files or claim that another session's edits belong to the current model.

## Boundaries

The adapters never block tools, continue a stopped turn, rewrite source, stage files, or force commits.
There are no Stop hooks, comment regexes, banned-word lists, scoring thresholds, or stripping commands.
Prompt-delivery state is not proof that review happened or that comments passed.
Semantic review remains the model's responsibility; this is automated scheduling, not independent certification.

State contains session-key hashes, turn identifiers, and delivery categories under the operating system's temporary directory.
Small state and lock files are reused per session and workspace.
No source text, command input, transcript, credentials, or review verdict is stored there.
Missing state degrades to repeated reminders rather than blocking work.
POSIX file locks serialize parallel deliveries. Platforms without those locks use best-effort deduplication and may repeat a reminder.
Without a reliable turn boundary, reminders are not suppressed across turns.
Policy delivery outside this workspace is skipped.

Existing Claude Beads startup integration is preserved.
Codex's disabled automatic Beads context injection remains disabled; the new hooks never invoke `bd prime`.
Clients without these hook adapters follow the policy through `AGENTS.md`.

## Checks and activation

```sh
python3 -m unittest discover -s scripts -p test_comment_review_hook.py
```

Tests exercise event handling, delivery bounds, deduplication, shared-worktree scope, and the actual adapter commands.
They verify that neither prose content nor task IDs produce automatic quality decisions.
They do not establish that a particular model will make every review decision correctly.

Open or restart the client chat and inspect `/hooks` after configuration changes.
Review any native hook-trust prompt before relying on delivery.
An already-running chat may retain its earlier hook configuration.

The adapters use documented `hookSpecificOutput.additionalContext` responses for
[Codex](https://learn.chatgpt.com/docs/hooks) and
[Claude Code](https://code.claude.com/docs/en/hooks).
The original heuristic scanner is retained only as a [research observation](../artifacts/comment-policy-20261101/harness-check.json).
