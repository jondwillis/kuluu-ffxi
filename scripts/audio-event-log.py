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


def peak_overlap(voices, since_ms=None, until_ms=None):
    """Peak number of overlapping (start, end) voices and the first window that holds it.

    A voice is live on [start, end). Voices are clipped to the optional window.
    """
    marks = []
    for start, end in voices:
        if since_ms is not None:
            start = max(start, since_ms)
        if until_ms is not None:
            end = min(end, until_ms)
        if end > start:
            marks += [(start, 1), (end, -1)]
    marks.sort(key=lambda mark: (mark[0], mark[1]))  # an end at the same instant frees its slot first
    live = peak = 0
    start = None
    for at, step in marks:
        live += step
        if live > peak:
            peak, start = live, at
    window = None
    if peak:
        live = 0
        for at, step in marks:
            live += step
            if at > start and live < peak:
                window = [start, at]
                break
    return {"peak": peak, "window_ms": window}


def reference_voices(events, candidate_window_ms=5):
    """Sound-effect voices of a normalized reference log as (start, end) pairs.

    A buffer is music when an open of a music file precedes its play within the candidate window.
    A buffer with no open association is counted as a sound effect and listed in `unclassified`.
    A non-looping voice ends at its stop record or at start + duration from bytes, rate, ch and bits.
    A looping voice ends only at a stop record, or at the last log time when none follows.
    """
    last_time = max((event["timestamp_ms"] for event in events), default=0)
    last_open, music, live, voices, unclassified = None, set(), {}, [], set()
    for event in events:
        phase, stamp, fields = event["phase"], event["timestamp_ms"], event.get("fields", {})
        if phase == "open":
            last_open = (stamp, event.get("file_id"))
        elif phase == "play":
            buf = fields.get("buf")
            if last_open and last_open[1] and last_open[1]["kind"] == "music" and stamp - last_open[0] <= candidate_window_ms:
                music.add(buf)
            if buf in music:
                continue
            if not event.get("nearby_file_candidates"):
                unclassified.add(buf)
            if buf in live:
                voices.append((live.pop(buf)[0], stamp))
            end = None
            if not fields.get("loop"):
                width = (fields.get("bits") or 0) // 8 * (fields.get("ch") or 0) * (fields.get("rate") or 0)
                if width and fields.get("bytes"):
                    end = stamp + fields["bytes"] * 1000.0 / width
            live[buf] = (stamp, end)
        elif phase == "stop":
            started = live.pop(event["fields"].get("buf"), None)
            if started:
                voices.append((started[0], min(stamp, started[1]) if started[1] is not None else stamp))
    for start, end in live.values():
        voices.append((start, end if end is not None else last_time))
    return voices, sorted(unclassified, key=str)


def kuluu_voices(events, duration_ms):
    """Sound-effect voices of a normalized Kuluu log as (start, end) pairs.

    Kuluu logs a request with no end, so each voice lasts `duration_ms` unless a later event
    with the same ordinal and a phase that names stop, end or finish closes it earlier.
    """
    if duration_ms is None:
        return None
    starts = [event for event in events if "timestamp_ms" in event and (
        event["phase"] == "sfx_spawn" or (event["phase"] == "compact_record" and "se_id" in event["fields"]
                                           and not event["fields"].get("muted")))]
    spawn = any(event["phase"] == "sfx_spawn" for event in starts)
    starts = [event for event in starts if (event["phase"] == "sfx_spawn") == spawn]
    ends = {event["fields"].get("ordinal"): event["timestamp_ms"] for event in events
            if "timestamp_ms" in event and re.search(r"stop|end|finish", event["phase"])
            and event["fields"].get("ordinal") is not None}
    voices = []
    for event in starts:
        stamp = event["timestamp_ms"]
        stop = ends.get(event["fields"].get("ordinal"))
        voices.append((stamp, stop if stop is not None and stop > stamp else stamp + duration_ms))
    return voices


def peak_summary(source, events, since_ms, until_ms, duration_ms, candidate_window_ms):
    if source == "reference":
        voices, unclassified = reference_voices(events, candidate_window_ms)
        basis = "play and stop records; non-looping voices end after bytes/rate/ch/bits"
    else:
        voices, unclassified = kuluu_voices(events, duration_ms), []
        basis = f"request records, each voice assumed to last {duration_ms} ms unless a stop-like phase closes it"
        if voices is None:
            return {"error": "kuluu has no end record; pass --assumed-duration-ms"}
    result = peak_overlap(voices, since_ms, until_ms)
    return {**result, "voices": len(voices), "basis": basis, "unclassified_buffers": unclassified,
            "limits": ["Music is excluded only when an open of a music file precedes the buffer play.",
                       "The peak counts logged starts; a start the log misses is not counted."]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", choices=("reference", "kuluu"))
    parser.add_argument("log", type=Path)
    parser.add_argument("--candidate-window-ms", type=int, default=5)
    parser.add_argument("--since-ms", type=float)
    parser.add_argument("--until-ms", type=float)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--peak-concurrent", action="store_true",
                        help="print the peak number of overlapping sound effects and its window, not the events")
    parser.add_argument("--assumed-duration-ms", type=float,
                        help="voice length for Kuluu requests, which have no end record")
    args = parser.parse_args()
    if args.candidate_window_ms < 0:
        parser.error("--candidate-window-ms must be nonnegative")
    payload = args.log.read_bytes()
    lines = payload.decode(errors="replace").splitlines()
    events = normalize_reference(lines, args.candidate_window_ms) if args.source == "reference" else normalize_kuluu(lines)
    if args.peak_concurrent:
        stamped = [event for event in events if "timestamp_ms" in event]
        summary = peak_summary(args.source, stamped, args.since_ms, args.until_ms,
                               args.assumed_duration_ms, args.candidate_window_ms)
        text = json.dumps({"schema": 1, "source": args.source, "input": str(args.log.resolve()),
                           "input_sha256": hashlib.sha256(payload).hexdigest(), **summary}, indent=2) + "\n"
        if args.output:
            args.output.write_text(text)
        else:
            print(text, end="")
        return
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
