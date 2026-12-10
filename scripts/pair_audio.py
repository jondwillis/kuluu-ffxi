"""Supplied audio logs for paired trials, bounded by marks and two health cues."""

from dataclasses import dataclass
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
import os
import re
import stat


_spec = spec_from_file_location("audio_event_log", Path(__file__).with_name("audio-event-log.py"))
_normalizers = module_from_spec(_spec)
_spec.loader.exec_module(_normalizers)
_FINGERPRINT = re.compile(r"[a-fA-F0-9]{8}\Z")
_MAX_BYTES = 8 * 1024 * 1024
_ANCHOR_BYTES = 64


class AudioUnavailable(RuntimeError):
    """The requested audio interval does not have a working capture."""


@dataclass(frozen=True)
class Mark:
    file_id: tuple[int, int]
    end: int
    anchor: bytes


def _tail(stream, end):
    size = min(end, _ANCHOR_BYTES)
    stream.seek(end - size)
    return stream.read(size)


def _open_log(path):
    return open(path, "rb", opener=lambda name, flags: os.open(name, flags | os.O_NONBLOCK))


def _mark(path):
    try:
        with _open_log(path) as stream:
            meta = os.fstat(stream.fileno())
            if not stat.S_ISREG(meta.st_mode):
                raise AudioUnavailable("expected a regular audio log")
            tail = _tail(stream, meta.st_size)
    except OSError as err:
        raise AudioUnavailable("cannot read audio log") from err
    if meta.st_size and not tail.endswith(b"\n"):
        raise AudioUnavailable("audio log has an unfinished line at the mark")
    return Mark((meta.st_dev, meta.st_ino), meta.st_size, tail)


def _read(path, before, after):
    size = after.end - before.end
    if before.file_id != after.file_id or size < 0:
        raise AudioUnavailable("audio log rotated or was truncated between marks")
    if size > _MAX_BYTES:
        raise AudioUnavailable("audio interval exceeds 8 MiB")
    try:
        with _open_log(path) as stream:
            meta = os.fstat(stream.fileno())
            if ((meta.st_dev, meta.st_ino) != after.file_id or meta.st_size < after.end
                    or _tail(stream, before.end) != before.anchor or _tail(stream, after.end) != after.anchor):
                raise AudioUnavailable("audio log changed after a mark")
            stream.seek(before.end)
            data = stream.read(size)
    except OSError as err:
        raise AudioUnavailable("cannot read audio interval") from err
    if len(data) != size:
        raise AudioUnavailable("incomplete audio log interval")
    return data.decode(errors="replace").splitlines()


def _identifier(side, value):
    if side == "ref" and isinstance(value, str) and _FINGERPRINT.fullmatch(value):
        return value.lower()
    if side == "kuluu" and type(value) is int and value >= 0:
        return value
    if side == "ref":
        raise ValueError("reference cue identity must be an eight-digit buffer hash")
    raise ValueError("Kuluu cue identity must be a nonnegative semantic sound id")


def _reference_starts(lines):
    rows = []
    for event in _normalizers.normalize_reference(lines):
        if event["phase"] != "play":
            continue
        fields = event["fields"]
        fingerprint = fields.get("hash", "")
        if not _FINGERPRINT.fullmatch(fingerprint) or type(fields.get("bytes")) is not int or fields["bytes"] <= 0:
            raise AudioUnavailable("reference play has no usable buffer fingerprint")
        rows.append({"fingerprint": fingerprint.lower(), "identification": event["identification"],
                     "nearby_file_candidates": event["nearby_file_candidates"],
                     "window_hash_candidates": event["session_hash_candidates"]})
    return rows


def _kuluu_cues(lines, mode):
    rows = []
    for event in _normalizers.normalize_kuluu(lines):
        fields = event["fields"]
        if mode == "start" and event["phase"] == "sfx_sink_added":
            if type(fields.get("empty")) is not bool:
                raise AudioUnavailable("Kuluu sink record has no usable empty flag")
            if not fields["empty"]:
                rows.append({"se_id": _identifier("kuluu", fields.get("se_id"))})
        if mode == "request" and event["phase"] == "compact_record" and "se_id" in fields:
            rows.append({"se_id": _identifier("kuluu", fields["se_id"]), "muted": fields.get("muted") is True})
    return rows


class AudioCapture:
    """One action window. The named health cue must appear before and after it."""

    def __init__(self, logs, health, cue=None, kuluu_mode="start"):
        if not logs or set(logs) - {"ref", "kuluu"} or set(logs) != set(health):
            raise ValueError("audio logs and health cues must name the same attached sides")
        if kuluu_mode not in {"start", "request"}:
            raise ValueError("kuluu_mode must be start or request")
        self.paths = {side: Path(path).resolve() for side, path in logs.items()}
        if len(set(self.paths.values())) != len(self.paths):
            raise ValueError("each side must name its own audio log")
        self.health = {side: _identifier(side, value) for side, value in health.items()}
        self.cue = {side: _identifier(side, value) for side, value in (cue or {}).items() if side in self.paths}
        self.kuluu_mode = kuluu_mode
        self.marks = {"calibrate": self._marks()}
        self.results = None

    def _marks(self):
        return {side: _mark(path) for side, path in self.paths.items()}

    def _rows(self, side, before, after):
        try:
            lines = _read(self.paths[side], before[side], after[side])
            return _reference_starts(lines) if side == "ref" else _kuluu_cues(lines, self.kuluu_mode)
        except (AudioUnavailable, ValueError) as err:
            raise AudioUnavailable(f"{side} audio capture unavailable: {err}") from err

    @staticmethod
    def _count(side, rows, ident):
        key = "fingerprint" if side == "ref" else "se_id"
        return sum(row[key] == ident for row in rows)

    def _validate_health(self, before, after, label):
        for side, ident in self.health.items():
            if not self._count(side, self._rows(side, before, after), ident):
                raise AudioUnavailable(f"{side} audio capture unavailable: missing {label} health cue")

    def advance(self, phase):
        expected = ("calibrate", "start", "end", "verify")
        if len(self.marks) >= len(expected) or phase != expected[len(self.marks)]:
            raise ValueError("audio marks must follow calibrate, start, end, verify")
        marks = self._marks()
        if phase == "start":
            self._validate_health(self.marks["calibrate"], marks, "pre-action")
        elif phase == "verify":
            self._validate_health(self.marks["end"], marks, "post-action")
            self.results = {side: self._summarize(side) for side in self.paths}
        self.marks[phase] = marks

    def _summarize(self, side):
        rows = self._rows(side, self.marks["start"], self.marks["end"])
        if side == "ref":
            kind, basis = "start", "reference_buffer_play"
        elif self.kuluu_mode == "start":
            kind, basis = "start", "kuluu_nonempty_sink"
        else:
            kind, basis = "request", "kuluu_compact_request"
        summary = {"basis": basis, f"{kind}_count": len(rows), f"{kind}_present": bool(rows), f"{kind}s": rows}
        if side in self.cue:
            count = self._count(side, rows, self.cue[side])
            summary.update({f"cue_{kind}_count": count, f"cue_{kind}_present": count > 0})
        return summary

    def value(self, side):
        if self.results is None or side not in self.results:
            raise AudioUnavailable(f"{side} audio capture unavailable: verify a complete window first")
        return self.results[side]
