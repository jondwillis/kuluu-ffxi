#!/usr/bin/env python3
"""Restore the work checkpoint after context compaction.

Claude Code and Codex both run this from a SessionStart hook with the `compact`
source. Both accept the same `hookSpecificOutput.additionalContext` response.
Skill bodies loaded before compaction may survive only as summaries.
"""

import json

TEXT = (
    "Context was just compacted. Recover the current mode, Bead, evidence locator, "
    "next check, and owned leases before resuming. "
    "Your claimed Beads hold the last recorded commit and next check: "
    "`bd list --status in_progress --assignee \"$BEADS_ACTOR\"`, then `bd show <id>`. "
    "Consult only the skill sections needed for the next action that are missing from context. "
    "Run `bd prime` if Beads context is missing."
)

print(json.dumps({"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": TEXT}}))
