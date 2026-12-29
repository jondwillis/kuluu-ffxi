#!/usr/bin/env python3
"""Record and summarize macOS system audio output with timestamps on the capture clock.

capture_windows.py --audio records audio beside the frames in one ScreenCaptureKit helper.
This script records audio alone, and summarizes either recording:

    record_audio.py --out DIR --seconds 10
    record_audio.py --analyze DIR [--threshold-dbfs -60] [--merge-gap 0.05]

The recording is the host output mix (all apps), not one client. Attribute sounds with each
client's sound event log, or mute one client to record the other. Each buffer's t_mono is the
host-uptime presentation time, the same clock as capture_windows frame stamps, so a sample
offset maps to a wall time with sample_time().
"""
import argparse
from array import array
import json
import math
import os
import signal
import subprocess
import sys
import wave

SILENCE_DBFS = -120.0


def dbfs(amplitude):
    """Convert a linear amplitude (1.0 is full scale) to dBFS, floored at SILENCE_DBFS."""
    if amplitude <= 0:
        return SILENCE_DBFS
    return max(SILENCE_DBFS, round(20.0 * math.log10(amplitude), 2))


def read_wav(path):
    """Read a PCM16 WAV file and return (sample_rate, channels, samples)."""
    with wave.open(str(path), "rb") as w:
        if w.getsampwidth() != 2:
            raise ValueError("expected 16-bit PCM")
        rate, channels = w.getframerate(), w.getnchannels()
        samples = array("h")
        samples.frombytes(w.readframes(w.getnframes()))
    if sys.byteorder != "little":
        samples.byteswap()
    return rate, channels, samples


def level_summary(samples, channels):
    """Return peak_dbfs and rms_dbfs over all channels."""
    if not samples:
        return {"peak_dbfs": SILENCE_DBFS, "rms_dbfs": SILENCE_DBFS}
    peak = max(abs(min(samples)), abs(max(samples))) / 32768.0
    rms = math.sqrt(sum(s * s for s in samples) / len(samples)) / 32768.0
    return {"peak_dbfs": dbfs(peak), "rms_dbfs": dbfs(rms)}


def timing_summary(buffers, rate):
    """Return coverage of the audio buffers by presentation time.

    Gaps are missing time between one buffer's end and the next buffer's start; overlaps are the
    reverse. Drift is the covered span minus the total sample duration, so a nonzero drift means
    buffers overlap or repeat.
    """
    if not buffers:
        raise ValueError("no audio buffers recorded")
    ordered = sorted(buffers, key=lambda b: b["t_mono"])
    frames = sum(int(b["samples"]) for b in ordered)
    gaps = overlaps = 0.0
    for current, following in zip(ordered, ordered[1:]):
        end = current["t_mono"] + current["samples"] / rate
        delta = following["t_mono"] - end
        if delta > 0:
            gaps = max(gaps, delta)
        else:
            overlaps = max(overlaps, -delta)
    first = ordered[0]["t_mono"]
    last = max(b["t_mono"] + b["samples"] / rate for b in ordered)
    return {"buffer_count": len(ordered), "frames": frames, "seconds": round(frames / rate, 3),
            "first_t_mono": first, "last_t_mono": last,
            "max_gap_s": round(gaps, 4), "max_overlap_s": round(overlaps, 4),
            "drift_s": round((last - first) - frames / rate, 4)}


def sample_time(buffers, rate, offset):
    """Return the host-uptime time of a WAV sample offset."""
    for b in buffers:
        start = int(b["sample_offset"])
        end = start + int(b["samples"])
        if start <= offset < end or (offset == end and b is buffers[-1]):
            return b["t_mono"] + (offset - start) / rate
    raise ValueError(f"sample offset {offset} is outside the recorded buffers")


def detect_events(samples, channels, rate, threshold_dbfs=-60.0, merge_gap_s=0.05, window_s=0.02):
    """Return sound intervals whose window peak rises above threshold_dbfs.

    Offsets are in frames, the unit of the WAV buffer offsets. Windows shorter than merge_gap_s
    apart join one event. Each event reports its frame range, duration, peak and RMS level. The
    threshold is on the peak, so a short click is not lost.
    """
    frames = len(samples) // channels
    step = max(1, int(round(rate * window_s)))
    limit = 32768.0 * (10.0 ** (threshold_dbfs / 20.0))
    active = []
    for start in range(0, frames, step):
        chunk = samples[start * channels:min(frames, start + step) * channels]
        if chunk and max(abs(min(chunk)), abs(max(chunk))) > limit:
            active.append((start, min(frames, start + step)))
    if not active:
        return []
    merge = int(round(rate * merge_gap_s))
    merged = [list(active[0])]
    for start, end in active[1:]:
        if start - merged[-1][1] <= merge:
            merged[-1][1] = end
        else:
            merged.append([start, end])
    events = []
    for start, end in merged:
        levels = level_summary(samples[start * channels:end * channels], channels)
        events.append({"start_sample": start, "end_sample": end,
                       "duration_s": round((end - start) / rate, 3), **levels})
    return events


def summarize(directory, threshold_dbfs=-60.0, merge_gap_s=0.05, window_s=0.02):
    """Summarize one recording directory that holds timestamps.json and audio.wav."""
    directory = str(directory)
    with open(os.path.join(directory, "timestamps.json"), encoding="utf-8") as handle:
        stamps = json.load(handle)
    buffers = stamps.get("buffers") or []
    if not buffers:
        raise ValueError("no audio buffers recorded")
    rate, channels, samples = read_wav(os.path.join(directory, "audio.wav"))
    if rate != stamps.get("sample_rate"):
        raise ValueError(f"WAV rate {rate} differs from timestamps {stamps.get('sample_rate')}")
    timing = timing_summary(buffers, rate)
    events = detect_events(samples, channels, rate, threshold_dbfs, merge_gap_s, window_s)
    for event in events:
        event["start_mono"] = sample_time(buffers, rate, event["start_sample"])
        event["end_mono"] = sample_time(buffers, rate, min(event["end_sample"], timing["frames"] - 1))
    return {"sample_rate": rate, "channels": channels, "frames": len(samples) // channels,
            **{k: v for k, v in timing.items() if k != "frames"},
            **level_summary(samples, channels), "events": events,
            "threshold_dbfs": threshold_dbfs, "merge_gap_s": merge_gap_s}


def record(out, seconds, lock_timeout=60.0):
    """Record system audio into out with the ScreenCaptureKit helper; return its exit code."""
    import capture_windows
    os.makedirs(out, exist_ok=True)
    exe = capture_windows.helper_binary()
    cmd = [exe, "30", str(seconds), "1", "0.6", f"audio={out}"]
    with capture_windows.helper_lock(lock_timeout):
        proc = subprocess.Popen(cmd, stdin=subprocess.DEVNULL)
        try:
            proc.wait(timeout=seconds + 15)
        except (KeyboardInterrupt, subprocess.TimeoutExpired):
            proc.send_signal(signal.SIGINT)
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
    return proc.returncode


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", help="recording directory to create and fill")
    ap.add_argument("--seconds", type=float, default=10)
    ap.add_argument("--analyze", metavar="DIR", help="summarize an existing recording instead of recording")
    ap.add_argument("--threshold-dbfs", type=float, default=-60.0)
    ap.add_argument("--merge-gap", type=float, default=0.05)
    ap.add_argument("--window", type=float, default=0.02, help="event detection window in seconds")
    ap.add_argument("--lock-timeout", type=float, default=60.0)
    ap.add_argument("--json", action="store_true", help="print the full summary as JSON")
    a = ap.parse_args()
    directory = a.analyze
    if not directory:
        if not a.out:
            ap.error("--out or --analyze is required")
        code = record(a.out, a.seconds, a.lock_timeout)
        if code == 3:
            sys.exit("ScreenCaptureKit was denied (TCC -3801). Grant Screen Recording and System Audio Recording "
                     "to the app that runs this script, then restart that app.")
        if code != 0:
            sys.exit(f"audio capture failed (exit {code})")
        directory = a.out
    try:
        summary = summarize(directory, a.threshold_dbfs, a.merge_gap, a.window)
    except (OSError, ValueError, KeyError) as err:
        sys.exit(f"audio summary unavailable: {err}")
    if a.analyze is None:
        with open(os.path.join(directory, "recording.json"), "w", encoding="utf-8") as handle:
            json.dump(summary, handle, indent=1)
    if a.json:
        print(json.dumps(summary, indent=1))
    else:
        print(f"audio: {summary['seconds']} s, {summary['sample_rate']} Hz x{summary['channels']}, "
              f"{summary['buffer_count']} buffers, max gap {summary['max_gap_s'] * 1000:.0f} ms, "
              f"peak {summary['peak_dbfs']} dBFS, rms {summary['rms_dbfs']} dBFS, "
              f"{len(summary['events'])} events above {summary['threshold_dbfs']} dBFS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
