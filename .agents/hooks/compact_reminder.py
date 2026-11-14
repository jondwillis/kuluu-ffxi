#!/usr/bin/env python3
"""After context compaction, remind the agent to reload skills from disk.

Claude Code and Codex both run this from a SessionStart hook with the `compact`
source. Both accept the same `hookSpecificOutput.additionalContext` response.
Skill bodies loaded before compaction may survive only as summaries.
"""

import json

TEXT = (
    "Context was just compacted. Before you continue, reload from disk the skills for the current work: "
    "bead-cycle (with your mode, survey or implement) and the skills the current Bead touches "
    "(reference-client, verify, client-plugins, beads). Run `bd prime` if Beads context is missing. "
    "Check your leases with `python3 scripts/lease.py list`."
)

print(json.dumps({"hookSpecificOutput": {"hookEventName": "SessionStart", "additionalContext": TEXT}}))
