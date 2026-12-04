#!/usr/bin/env python3
"""Entry point kept for LaunchAgents installed before the rename to storage_hygiene.py."""
from pathlib import Path
import runpy

runpy.run_path(str(Path(__file__).with_name('storage_hygiene.py')), run_name='__main__')
