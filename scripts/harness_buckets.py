#!/usr/bin/env python3
"""Resolve bead-cycle capability buckets to harness model selectors and provider routes.

The bead-cycle skill names the buckets and their effort rules. Each harness maps a
bucket to its own model selector, and a provider profile maps the selector's route to
`native`, `auto`, or a model id. `scripts/goal` renders a profile for the selected
harness; `.agents/hooks/subagent_bucket.py` validates Claude Code spawns against the
same tables.

Built-in profiles:
  native  leave every slot on the harness default (the default profile)
  nexus   main on Nexus Auto; every Claude Code tier alias pinned to Nexus Auto
  hybrid  main and `deep` workers on native Claude Opus; the other tier aliases on Nexus Auto

A Claude Code main alias (haiku, sonnet, opus, fable, optionally with [1m]) whose
slot a route pins resolves to its native model id, so the main stays on Claude.

User profiles live in ~/.config/kuluu/harness-profiles.json (or $KULUU_PROFILE_FILE):
  {"profiles": {"name": {"main": "auto[1m]", "routes": {"frontier": "native"}}}}

Usage:
  harness_buckets.py render --harness claude --profile nexus [--route BUCKET=TARGET ...]
      [--main MODEL]
      [--format json|env|model|prompt|settings]
"""

import argparse
import copy
import json
import os
import sys
from pathlib import Path

# Effort rules from the bead-cycle skill, section "Worker capability".
BUCKETS = {
    "light": {"default_effort": "low", "other_efforts": ()},
    "standard": {"default_effort": "medium", "other_efforts": ("low", "high")},
    "deep": {"default_effort": "high", "other_efforts": ("low", "medium")},
    "frontier": {"default_effort": "high", "other_efforts": ()},
}

# Model selector each harness uses for a bucket. Claude Code's Agent tool takes these
# four aliases; its ANTHROPIC_DEFAULT_* env slot decides what each alias resolves to.
HARNESS_MODELS = {
    "claude": {"light": "haiku", "standard": "sonnet", "deep": "opus", "frontier": "fable"},
    "codex": {},
    "pi": {},
}

CLAUDE_SLOT_ENV = {
    "haiku": "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "sonnet": "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "opus": "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "fable": "ANTHROPIC_DEFAULT_FABLE_MODEL",
}

# Fireworks models Nexus serves with a 1M context window. The `[1m]` tag sizes Claude
# Code's window; Claude Code strips it before the request. Unknown ids stay untagged.
ONE_MILLION_CONTEXT = {
    "auto",
    "deepseek-flash-latest",
    "deepseek-v4p1-flash",
    "glm-fast-latest",
    "glm-flash-latest",
    "glm-latest",
    "glm-5p3",
    "glm-5p3-flash",
    "kimi-fast-latest",
    "kimi-k3",
    "kimi-k3p1-pro",
    "kimi-latest",
    "glm-5p2",
}

# Native model id behind each Claude Code alias, for a main model whose alias slot is pinned.
CLAUDE_NATIVE_IDS = {
    "haiku": "claude-haiku-5-5",
    "sonnet": "claude-sonnet-5-5",
    "opus": "claude-opus-5-5",
    "fable": "claude-fable-5-2",
}

DEFAULT_PROFILE_FILE = "~/.config/kuluu/harness-profiles.json"


def _native_routes():
    return {bucket: "native" for bucket in BUCKETS}


BUILTIN_PROFILES = {
    "native": {"main": None, "routes": _native_routes()},
    "nexus": {"main": "auto[1m]", "routes": {bucket: "auto" for bucket in BUCKETS}},
    "hybrid": {"main": "opus", "routes": {**{bucket: "auto" for bucket in BUCKETS}, "deep": "native"}},
}


class ProfileError(ValueError):
    """A profile name, route, or target is invalid."""


def profile_path(path=None):
    return Path(os.path.expanduser(path or os.environ.get("KULUU_PROFILE_FILE") or DEFAULT_PROFILE_FILE))


def _validate_target(bucket, target, *, allow_native=True):
    if not isinstance(target, str) or not target.strip():
        raise ProfileError(f"route {bucket}: target is empty")
    value = target.strip()
    if value == "native":
        if allow_native:
            return value
        raise ProfileError(f"route {bucket}: `native` is not allowed for the main model")
    base = value[:-4] if value.lower().endswith("[1m]") else value
    lowered = base.lower()
    if lowered == "firerouter" or lowered.startswith("firerouter/"):
        raise ProfileError(f"route {bucket}: {value} is retired; use auto")
    if lowered.startswith("auto-instant"):
        raise ProfileError(f"route {bucket}: {value} is retired; use auto")
    if lowered == "claude-default":
        raise ProfileError(f"route {bucket}: {value} is not a model id; use native")
    if "/" in base and not lowered.startswith("accounts/"):
        raise ProfileError(f"route {bucket}: {value} must be a model slug or accounts/... id")
    return value


def _pin_value(target):
    """Model id for a Claude Code tier-slot env pin."""
    base = target[:-4] if target.lower().endswith("[1m]") else target
    if base.lower() in ONE_MILLION_CONTEXT:
        return f"{base}[1m]"
    return target


def load_profiles(path=None):
    """Return built-in profiles plus user profiles merged over them."""
    profiles = copy.deepcopy(BUILTIN_PROFILES)
    file_path = profile_path(path)
    if not file_path.is_file():
        return profiles
    try:
        raw = json.loads(file_path.read_text())
    except (OSError, ValueError) as error:
        raise ProfileError(f"cannot read profile file {file_path}: {error}") from error
    entries = raw.get("profiles") if isinstance(raw, dict) else None
    if not isinstance(entries, dict):
        raise ProfileError(f"{file_path}: expected {{\"profiles\": {{...}}}}")
    for name, entry in entries.items():
        if not isinstance(entry, dict):
            raise ProfileError(f"{file_path}: profile {name} must be an object")
        base = profiles.get(name, {"main": None, "routes": _native_routes()})
        routes = {**base["routes"], **(entry.get("routes") or {})}
        main = entry["main"] if "main" in entry else base["main"]
        profiles[name] = {"main": main, "routes": routes}
    return profiles


def resolve(profile="native", overrides=(), path=None, main=None):
    """Return a validated profile with per-run route and main overrides applied."""
    profiles = load_profiles(path)
    if profile not in profiles:
        known = ", ".join(sorted(profiles))
        raise ProfileError(f"unknown profile `{profile}`; known profiles: {known}")
    resolved = copy.deepcopy(profiles[profile])
    for item in overrides:
        bucket, sep, target = item.partition("=")
        bucket = bucket.strip()
        if not sep or bucket not in BUCKETS:
            raise ProfileError(f"route `{item}` must be BUCKET=TARGET with a known bucket")
        resolved["routes"][bucket] = target
    if main is not None:
        resolved["main"] = main
    main = resolved.get("main")
    if main is not None:
        resolved["main"] = _validate_target("main", main, allow_native=False)
    for bucket in BUCKETS:
        if bucket not in resolved["routes"]:
            resolved["routes"][bucket] = "native"
        resolved["routes"][bucket] = _validate_target(bucket, resolved["routes"][bucket])
    return resolved


def _claude_main(main, env):
    """Keep a main alias on native Claude when a route pins that alias's slot."""
    if main is None:
        return None
    tagged = main.lower().endswith("[1m]")
    base = main[:-4] if tagged else main
    alias = base.lower()
    if alias in CLAUDE_NATIVE_IDS and CLAUDE_SLOT_ENV[alias] in env:
        return CLAUDE_NATIVE_IDS[alias] + ("[1m]" if tagged else "")
    return main


def render(harness, profile="native", overrides=(), path=None, main=None):
    """Render a resolved profile into the launch facts for one harness."""
    if harness not in HARNESS_MODELS:
        raise ProfileError(f"unknown harness `{harness}`")
    resolved = resolve(profile, overrides, path, main)
    env = {}
    models = HARNESS_MODELS[harness]
    if harness == "claude":
        for bucket, target in resolved["routes"].items():
            if target == "native":
                continue
            alias = models[bucket]
            env[CLAUDE_SLOT_ENV[alias]] = _pin_value(target)
        prompt = ""
    else:
        prompt = profile_prompt(profile, resolved, harness)
    return {
        "harness": harness,
        "profile": profile,
        "model": _claude_main(resolved["main"], env) if harness == "claude" else None,
        "env": env,
        "routes": resolved["routes"],
        "prompt": prompt,
    }


def profile_prompt(profile, resolved, harness):
    routes = ", ".join(f"{bucket}={resolved['routes'][bucket]}" for bucket in BUCKETS)
    models = HARNESS_MODELS.get(harness) or {}
    selectors = ""
    if models:
        selectors = " Selectors: " + ", ".join(f"{bucket}={models[bucket]}" for bucket in BUCKETS) + "."
    return (
        f"Bucket profile `{profile}`: {routes}.{selectors} "
        "Give each worker the route of its bucket and the effort the skill states."
    )


def _print_render(args):
    try:
        rendered = render(args.harness, args.profile, args.route or (), main=args.main)
    except ProfileError as error:
        print(f"harness_buckets: {error}", file=sys.stderr)
        return 2
    if args.format == "json":
        print(json.dumps(rendered, sort_keys=True))
    elif args.format == "model":
        print(rendered["model"] or "")
    elif args.format == "prompt":
        print(rendered["prompt"])
    elif args.format == "env":
        print(f"KULUU_GOAL_PROFILE={rendered['profile']}")
        for key, value in rendered["env"].items():
            print(f"{key}={value}")
    elif args.format == "settings":
        print(json.dumps({"env": rendered["env"]}) if rendered["env"] else "")
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)
    render_cmd = sub.add_parser("render", help="render a profile for a harness")
    render_cmd.add_argument("--harness", required=True, choices=sorted(HARNESS_MODELS))
    render_cmd.add_argument("--profile", default="native")
    render_cmd.add_argument("--route", action="append", metavar="BUCKET=TARGET")
    render_cmd.add_argument("--main", metavar="MODEL", help="override the profile's main model")
    render_cmd.add_argument("--format", choices=("json", "env", "model", "prompt", "settings"), default="json")
    args = parser.parse_args(argv)
    if args.command == "render":
        return _print_render(args)
    return 2


if __name__ == "__main__":
    sys.exit(main())
