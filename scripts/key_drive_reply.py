"""The reply lines of Kuluu's key-drive listener (kuluu/src/view_native/key_drive/listener.rs).

A query is answered by its reading. Every other request line gets {"ack": true}, or {"ack": false,
"error": ...} when the client refused it. A client built before 2026-12-25 sends no ack, so a reader
skips acks and never waits for one."""
import json
import socket

# Longer than the listener takes to refuse a busy connection.
FINISH_TIMEOUT = 5.0


def accepted(reply):
    """Whether `reply` only acknowledges a request, so a reader waiting for a reading skips it."""
    return isinstance(reply, dict) and reply.get("ack") is True


def refusal(reply):
    """The reason the listener refused a request, else None."""
    if isinstance(reply, dict) and reply.get("ack") is False:
        return reply.get("error") or "request refused"
    return None


def finish(sock, timeout=FINISH_TIMEOUT):
    """End a connection that needs no reading: close the write side and read the replies to the end.

    A close with replies unread resets the connection, and a refusal would go unseen. Returns the first
    refusal reason, else None. A listener that never closes is left after `timeout` seconds."""
    sock.shutdown(socket.SHUT_WR)
    sock.settimeout(timeout)
    buf = b""
    try:
        while chunk := sock.recv(65536):
            buf += chunk
    except OSError:
        pass
    for line in buf.split(b"\n"):
        try:
            reason = refusal(json.loads(line))
        except ValueError:
            continue
        if reason:
            return reason
    return None
