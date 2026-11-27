#!/usr/bin/env python3
"""Normalize diagnostic records without treating buffer hashes as sound identities."""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
from pathlib import Path
import re

ANSI = re.compile(r"\x1b\[[0-9;]*m")
SOUND = re.compile(r"\[sound\] t=(\d+) (open|play|stop) (.*)")
FIELDS = re.compile(r'(\w+)=("(?:[^"\\]|\\.)*"|Some\(\[[^]]*\]\)|\S+)')
FILE_ID = re.compile(r"(se|music)(\d+)\.(spw|bgw)\b", re.IGNORECASE)


def scalar(value):
    if value.startswith('"'):
        return json.loads(value)
    if value in ("true", "false"):
        return value == "true"
    if re.fullmatch(r"-?\d+", value):
        return int(value)
    if re.fullmatch(r"-?\d+\.\d+(?:[eE][+-]?\d+)?", value):
        return float(value)
    return value


def file_id(path):
    found = FILE_ID.search(path)
    if not found:
        return None
    prefix, number, extension = found.groups()
    if (prefix.lower(), extension.lower()) not in (("se", "spw"), ("music", "bgw")):
        return None
    return {"kind": "sfx" if prefix.lower() == "se" else "music", "id": int(number)}


def normalize_reference(lines, candidate_window_ms=5):
    events, recent, aliases = [], [], {}
    for number, raw in enumerate(lines, 1):
        line = ANSI.sub("", raw.rstrip("\n"))
        match = SOUND.search(line)
        if not match:
            continue
        millis, action, rest = match.groups()
        millis = int(millis)
        event = {"source": "reference", "line": number, "timestamp_ms": millis, "phase": action}
        if action == "open":
            path, separator, handle = rest.rpartition(" handle=")
            event.update(path=path if separator else rest, handle=handle if separator else None)
            event["file_id"] = file_id(event["path"])
            if event["file_id"] and event["file_id"]["kind"] == "sfx":
                recent.append((millis, event["file_id"]["id"]))
        else:
            event["fields"] = {key: value if key == "hash" else scalar(value) for key, value in FIELDS.findall(rest)}
            fingerprint = str(event["fields"].get("hash", ""))
            recent = [(at, ident) for at, ident in recent if millis - at <= candidate_window_ms]
            candidates = sorted({ident for at, ident in recent if 0 <= millis - at <= candidate_window_ms})
            event["nearby_file_candidates"] = candidates if action == "play" else []
            event["identification"] = "unresolved"
            if action == "play" and fingerprint:
                aliases.setdefault(fingerprint, set()).update(candidates)
        events.append(event)
    for event in events:
        if event["phase"] in ("play", "stop"):
            fingerprint = str(event["fields"].get("hash", ""))
            event["session_hash_candidates"] = sorted(aliases.get(fingerprint, set()))
    return events


def normalize_kuluu(lines):
    events = []
    for number, raw in enumerate(lines, 1):
        line = ANSI.sub("", raw.rstrip("\n"))
        if "audio::diagnostics" not in line and "audio::sfx" not in line:
            continue
        fields = {key: scalar(value) for key, value in FIELDS.findall(line)}
        if "audio::diagnostics" in line and fields.get("diagnostic_schema") == 1:
            phase = fields.get("event_kind", "unknown_diagnostic")
        elif "audio::sfx" in line:
            phase = "compact_record"
        else:
            phase = "unknown_diagnostic"
        event = {"source": "kuluu", "line": number, "phase": phase, "fields": fields}
        stamp = re.search(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:Z|[+-]\d\d:\d\d)", line)
        if stamp:
            event["timestamp_ms"] = datetime.datetime.fromisoformat(stamp[0]).timestamp() * 1000
        events.append(event)
    return events


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", choices=("reference", "kuluu"))
    parser.add_argument("log", type=Path)
    parser.add_argument("--candidate-window-ms", type=int, default=5)
    parser.add_argument("--since-ms", type=float)
    parser.add_argument("--until-ms", type=float)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.candidate_window_ms < 0:
        parser.error("--candidate-window-ms must be nonnegative")
    payload = args.log.read_bytes()
    lines = payload.decode(errors="replace").splitlines()
    events = normalize_reference(lines, args.candidate_window_ms) if args.source == "reference" else normalize_kuluu(lines)
    missing_timestamps = sum("timestamp_ms" not in event for event in events)
    if args.since_ms is not None or args.until_ms is not None:
        events = [event for event in events if "timestamp_ms" in event
                  and (args.since_ms is None or event["timestamp_ms"] >= args.since_ms)
                  and (args.until_ms is None or event["timestamp_ms"] <= args.until_ms)]
    result = {"schema": 1, "source": args.source, "input": str(args.log.resolve()),
              "input_sha256": hashlib.sha256(payload).hexdigest(),
              "candidate_window_ms": args.candidate_window_ms if args.source == "reference" else None,
              "events": events,
              "missing_timestamps_before_filter": missing_timestamps,
              "limits": ["Nearby opens and hash candidates are associations, not sound identities.",
                         "Sink creation and buffer starts do not establish acoustic onset."]}
    text = json.dumps(result, indent=2) + "\n"
    if args.output:
        args.output.write_text(text)
    else:
        print(text, end="")


if __name__ == "__main__":
    main()
