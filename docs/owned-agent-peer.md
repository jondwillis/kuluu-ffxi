# Kuluu agent peer

`scripts/owned_agent_peer.py` provides a host-only verification helper.
One worker owns one persistent Unix connection for event collection and queued commands.
This helper changes no game behavior and has no executable reference counterpart.
It replaces the private trial helper's transport ownership contract.
It contains independently maintained Python harness code, without original game code.

Import `OwnedPeer` with `scripts` on the Python module search path.
Create it with the agent socket path and two new output paths.

```python
from owned_agent_peer import OwnedPeer

peer = OwnedPeer(socket_path, trial_dir / 'events.jsonl', trial_dir / 'sends.jsonl')
peer.start()
try:
    if not peer.connected.wait(10):
        raise RuntimeError('Agent connection unavailable') from peer.failure
    receipt = peer.send({'cmd': 'snapshot'})
finally:
    peer.stop()
```

The parent directories must exist.
Existing output files cause failure; the helper never overwrites them.
The helper retries missing or refused sockets until stopped.
It never reconnects an established peer after failure.
Callers must lease their socket and account before starting a live trial.

Concurrent callers enqueue commands for one writer.
Chat text has a 120-byte UTF-8 limit.
Encoded command rows have a 65,536-byte limit, including their newline.
Receipt rows contain sequence, byte count, SHA-256, monotonic completion time, and evidence scope.
They exclude command contents, which can contain private values.
Avoid sending credentials through the agent interface.
Collected inbound events remain raw trial evidence and require private storage.

A receipt establishes completed `sendall`, without establishing server acknowledgement or command effects.
A caller timeout cancels queued work when possible.
An active write can finish after that timeout; inspect receipts and observed effects before retrying.
A blocked write fails within the socket timeout and can have sent partial bytes.
Do not retry an uncertain command automatically.
Worker failures remain available in `failure` and reject later sends.
Failed active and pending sends receive exceptions.

Event output preserves received bytes, including incomplete or invalid rows.
The worker validates complete JSON rows and fails on invalid or oversized rows.
A partial final row remains evidence after EOF.
This helper provides no acknowledgement matching or freshness barrier.
Before dependent commands, establish a complete-row boundary and qualify later matching events independently.
Never treat file growth or a substring in a partial row as acknowledgement.

`stop()` closes the peer and joins the worker.
It sends no logout request and owns no game process, account restoration, or fixture cleanup.
Complete and verify those lifecycle steps separately before closing a trial.
An unexpected remote EOF remains a failure, including after a requested game shutdown.
That transport outcome alone cannot establish shutdown failure or success.

Run the direct socket tests:

```sh
python3 -m unittest discover -s scripts -p test_owned_agent_peer.py -v
```

The tests cover interleaved events, concurrent serialization, queue cancellation, blocked writes, injected write failure, partial rows, limits, and close.
An active-write gate verifies completion after caller timeout.
These tests establish transport contracts only.
Live acceptance requires separately recorded snapshot, chat effects, normal shutdown, and restoration of the captured fixture.
Historical restoration evidence does not establish restoration of another trial's fixture.
