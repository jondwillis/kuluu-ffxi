#!/usr/bin/env python3
"""Check that the Claude Code and Codex definitions of the kuluu-worker agent stay in step."""

import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TWIN_LINES = (
    'The same role exists for Codex in `.codex/agents/kuluu-worker.toml`.',
    'The same role exists for Claude Code in `.claude/agents/kuluu-worker.md`.',
)


class AgentTwinTest(unittest.TestCase):
    def test_worker_bodies_match(self):
        _, front, body = (ROOT / '.claude/agents/kuluu-worker.md').read_text().split('---\n', 2)
        codex = tomllib.loads((ROOT / '.codex/agents/kuluu-worker.toml').read_text())
        description = next(line for line in front.splitlines() if line.startswith('description:'))
        self.assertEqual(codex['name'], 'kuluu-worker')
        self.assertEqual(codex['description'], description.split(':', 1)[1].strip())
        self.assertEqual(body.strip().replace(*TWIN_LINES), codex['developer_instructions'].strip())

    def test_worker_leaves_model_and_effort_to_the_dispatch(self):
        _, front, _ = (ROOT / '.claude/agents/kuluu-worker.md').read_text().split('---\n', 2)
        keys = {line.split(':', 1)[0] for line in front.splitlines() if ':' in line}
        self.assertFalse(keys & {'model', 'effort'}, 'the bucket hook requires the dispatch to set both')


if __name__ == '__main__':
    unittest.main()
