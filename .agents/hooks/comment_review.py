#!/usr/bin/env python3
"""Schedule bounded self-review; the active model judges comment quality."""

import contextlib
import hashlib
import json
import os
from pathlib import Path
import stat
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
POLICY = ROOT / "docs/comment-policy.md"
EDIT_TOOLS = {"apply_patch", "Edit", "Write", "MultiEdit", "NotebookEdit"}
SHELL_TOOLS = {"Bash", "exec_command", "shell", "shell_command"}
# Edits to these files hold no source comments, so they do not use up the turn's policy delivery.
PROSE_OR_DATA = {".md", ".json", ".jsonl", ".txt", ".csv", ".yaml", ".yml", ".png", ".jpg"}
SHELL_REMINDER = (
    "If this command or this turn changed source comments, review only your own edits "
    "against docs/comment-policy.md before committing or finishing. "
    "Use model judgment. Read-only work needs no comment cleanup. "
    "A dirty file does not establish ownership."
)


def response(event, text):
    return {"hookSpecificOutput": {"hookEventName": event, "additionalContext": text}}


def schedule(payload, state):
    try:
        cwd = Path(payload.get("cwd") or ROOT).resolve()
        if not cwd.is_relative_to(ROOT):
            return None, state
    except (OSError, TypeError, ValueError):
        return None, state
    event = payload.get("hook_event_name")
    turn = payload.get("turn_id")
    if event == "UserPromptSubmit":
        return None, {"turn_id": turn, "boundary": True, "sent": []}
    if event != "PostToolUse":
        return None, state
    tool = payload.get("tool_name")
    category = "edit" if tool in EDIT_TOOLS else "shell" if tool in SHELL_TOOLS else None
    if category is None:
        return None, state
    path = (payload.get("tool_input") or {}).get("file_path") if category == "edit" else None
    if isinstance(path, str) and Path(path).suffix.lower() in PROSE_OR_DATA:
        return None, state
    if turn is not None and state.get("turn_id") != turn:
        state = {"turn_id": turn, "boundary": True, "sent": []}
    bounded = bool(turn is not None or state.get("boundary"))
    sent = list(state.get("sent", []))
    if bounded and category in sent:
        return None, state
    text = SHELL_REMINDER
    if category == "edit":
        text = "Model-led source-comment review for your own edits:\n\n" + POLICY.read_text(encoding="utf-8")
    if len(text) > 6000:
        raise ValueError("Review context exceeds its configured bound")
    if category not in sent:
        sent.append(category)
    updated = {"turn_id": turn, "boundary": bounded, "sent": sent}
    return response(event, text), updated


def state_file(session):
    if not isinstance(session, str) or not session:
        return None
    uid = getattr(os, "getuid", lambda: "local")()
    directory = Path(tempfile.gettempdir()) / f"kuluu-comment-review-{uid}"
    directory.mkdir(mode=0o700, exist_ok=True)
    info = directory.lstat()
    if not stat.S_ISDIR(info.st_mode) or directory.is_symlink():
        raise OSError("Review state is not a private directory")
    if hasattr(os, "getuid") and info.st_uid != os.getuid():
        raise OSError("Review state belongs to another user")
    if info.st_mode & 0o077:
        raise OSError("Review state directory is not private")
    key = hashlib.sha256((str(ROOT) + "\0" + session).encode()).hexdigest()
    return directory / (key + ".json")


@contextlib.contextmanager
def state_lock(path):
    try:
        import fcntl
    except ImportError:
        yield
        return
    fd = os.open(path.with_suffix(".lock"), os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    try:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise OSError("Review state lock is not a regular file")
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


def deliver(payload, path):
    state = {}
    try:
        if path is not None and not path.is_symlink() and path.exists():
            loaded = json.loads(path.read_text(encoding="utf-8"))
            if isinstance(loaded, dict) and isinstance(loaded.get("sent", []), list):
                state = loaded
    except (OSError, ValueError):
        pass
    output, updated = schedule(payload, state)
    if path is not None and updated != state:
        temporary = None
        try:
            with tempfile.NamedTemporaryFile(mode="w", dir=path.parent, delete=False, encoding="utf-8") as stream:
                temporary = Path(stream.name)
                json.dump(updated, stream)
            os.replace(temporary, path)
        except OSError:
            pass
        finally:
            if temporary is not None:
                try:
                    temporary.unlink(missing_ok=True)
                except OSError:
                    pass
    return output


def handle(payload):
    try:
        path = state_file(payload.get("session_id"))
        if path is not None:
            with state_lock(path):
                return deliver(payload, path)
    except (OSError, ValueError):
        pass
    return deliver(payload, None)


def main():
    try:
        payload = json.load(sys.stdin)
        if not isinstance(payload, dict):
            return
        output = handle(payload)
        if output is not None:
            print(json.dumps(output))
    except (OSError, ValueError, TypeError):
        print("Comment review context was unavailable; follow docs/comment-policy.md directly.", file=sys.stderr)


if __name__ == "__main__":
    main()
