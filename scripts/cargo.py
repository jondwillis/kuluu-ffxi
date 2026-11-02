#!/usr/bin/env python3
"""Run workspace Cargo with opportunistic cache maintenance before and afterward."""

import subprocess
import sys

from target_hygiene import ROOT, managed_session


def main():
    if not sys.argv[1:]:
        raise SystemExit("Usage: python3 scripts/cargo.py <cargo arguments>")
    enabled = not any(arg in ("--help", "-h", "--version", "-V") for arg in sys.argv[1:])
    with managed_session(sys.argv[1:], enabled=enabled):
        return subprocess.call(["cargo", *sys.argv[1:]], cwd=ROOT)


if __name__ == "__main__":
    raise SystemExit(main())
