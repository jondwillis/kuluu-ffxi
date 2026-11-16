# Selected NPC packet tracing

The existing `map_packet` trace can include one explicitly selected NPC.
This host diagnostic changes no decoded state, packet submission, or presentation policy.

Enable the `map_packet` target at TRACE level, then select one input:

- `KULUU_TRACE_NPC_ACTOR`: a nonzero decimal `u32` actor ID.
- `KULUU_TRACE_NPC_ACTOR_FILE`: an absolute path containing that ID, with an optional trailing newline.

The file must be regular, nonsymlinked, and at most 11 bytes.
The reader checks the opened file identity on Unix and bounds every read.
Both inputs configured together select nothing. Invalid or missing input selects nothing.
Atomic file replacement can select an allocated actor without restarting the client.
Each datagram rechecks the selection; removed files do not retain a cached actor.

Only incoming `0x00E` packets with the selected little-endian actor ID in their first four body bytes enter this trace.
The receipt retains the original subpacket header, sequence, and bytes.
Existing movement and action trace selection remains unchanged.
Without the TRACE target enabled, no selector is read.

Lease the account, endpoint, and fixture before tracing a trial actor.
Publish the selector inside the trial's private directory after allocation acknowledgment.
Keep actual packet receipts, published snapshots, model readiness, and inspected rendered frames distinct.
Remove only the owned selector after the client exits.

Verification covers bounded selection, conflicts, atomic replacement, symlink rejection, and a controlled allocated-NPC trial on macOS.
Opened-file identity checking is Unix-specific. Whole-NPC reference fidelity remains separate acceptance work.
