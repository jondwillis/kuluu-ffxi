#!/usr/bin/env python3
"""Create and verify the Windows release ZIP with its notice bundle."""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent


def package(binary: Path, archive: Path) -> None:
    binary = binary.resolve()
    archive = archive.resolve()
    if not binary.is_file():
        raise FileNotFoundError(binary)
    archive.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="kuluu-notices-") as temporary:
        notice_dir = Path(temporary) / "THIRD_PARTY_NOTICES"
        subprocess.run(
            [sys.executable, str(ROOT / "scripts/package-notices.py"), str(notice_dir), "native-window"],
            check=True,
        )
        with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as output:
            output.write(binary, "kuluu.exe")
            for source in sorted(notice_dir.rglob("*")):
                if source.is_file():
                    relative = source.relative_to(notice_dir).as_posix()
                    output.write(source, f"THIRD_PARTY_NOTICES/{relative}")
    subprocess.run(
        [
            sys.executable,
            str(ROOT / "scripts/check-package-notices.py"),
            str(archive),
            "--profile",
            "native-window",
        ],
        check=True,
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    try:
        package(args.binary, args.archive)
    except (OSError, subprocess.CalledProcessError, zipfile.BadZipFile) as error:
        print(f"Windows package: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
