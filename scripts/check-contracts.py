#!/usr/bin/env python3
"""Require named regression contracts, including ignored tests, before CI tests.

Every run compiles the unit tests of the listed crates. It takes no arguments.
"""

import argparse
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
FEATURES = ["--no-default-features", "--features", "native-window"]
CONTRACTS = [
    (["kuluu-session"], [], [
        "session::event_transport::contracts::event_state_contract",
        "session::event_transport::contracts::ferry_and_bootstrap_contracts_hold",
    ]),
    (["kuluu-render-gfx", "kuluu-render-world", "kuluu"], FEATURES, [
        "transport::tests::transport_state_contract",
        "elevators::tests::elevator_state_contract",
        "view_native::input::tests::scripted_walk_render_contract",
        "view_native::walker::obstacles::tests::transport_dock_collision_contract",
        "view_native::grounding::tests::remote_passenger_keeps_reported_height_under_unloaded_interior_shell",
        "zone_point_lights::tests::active_interior_lights_join_main_and_leave_on_deactivation_or_disconnect",
    ]),
    (["ffxi-dat"], [], [
        "mmb::tests::legacy_mmb_static_canopy_preserves_strip_connectivity_and_winding",
        "vehicle::tests::nonuniform_spline_matches_retail_weighted_basis_and_endpoint_extension",
    ]),
]


def main():
    # Reject every argument, so `--help` or a typed flag cannot start the compile.
    argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter,
    ).parse_args()
    # Validate every group before executing contracts. Exact names prevent a
    # renamed or removed test from silently turning a Cargo filter into success.
    groups = []
    for packages, features, contracts in CONTRACTS:
        print("Discover mandatory contracts: " + ", ".join(packages), flush=True)
        command = [sys.executable, str(ROOT / "scripts/cargo.py"), "test", "--lib", "--locked"]
        for package in packages:
            command.extend(["-p", package])
        command.extend(features)
        listing = subprocess.run(
            command + ["--", "--list"], cwd=ROOT,
            check=True, stdout=subprocess.PIPE, encoding="utf-8",
        )
        found = set(listing.stdout.splitlines())
        missing = [name for name in contracts if f"{name}: test" not in found]
        if missing:
            raise SystemExit("Missing mandatory contracts:\n" + "\n".join(missing))
        groups.append((command, contracts))
    for command, contracts in groups:
        for name in contracts:
            print(f"Contract: {name}", flush=True)
            subprocess.run(
                command + [name, "--", "--exact", "--include-ignored"],
                cwd=ROOT, check=True,
            )


if __name__ == "__main__":
    main()
