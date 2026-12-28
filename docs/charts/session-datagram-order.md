# Session datagram order charts

Read from game 30261102_0 (`scripts/reference_function.py`, image base 0x10000000). No client run checked these rules.

## Sub-packet numbered at or below the last accepted datagram

Scenario: `A server sub-packet numbered at or below the last accepted datagram`.

### Question

What does the client do with a sub-packet whose number is not above the last accepted datagram's number?

### Rule

- The client keeps the number of the last accepted datagram. It is the u16 at bytes 0 and 1 of the decoded datagram header.
- While it walks a datagram, it compares each sub-packet's u16 at bytes 2 and 3 with that stored number.
- It skips the sub-packet when `(stored - number) mod 65536` is 0 to 32767. So an equal or lower number is skipped.
- A skipped sub-packet runs no handler. The client counts it as a drop and reports it. The walk goes on to the next sub-packet.
- The client stores the new datagram number after the walk. So the comparison always uses the previous datagram, not the current one.
- This test has no connection-state condition. A separate test drops a whole old datagram, and only in connection state 3.

### Inputs

The stored number, the sub-packet number, and the sub-packet size. A size of 0 ends the walk.

### Where it was read

Datagram handler `f_100fa710`: whole-datagram test `0x100FA849`, sub-packet test `0x100FA8BB` to `0x100FA8CF`,
store `0x100FA9C1`. Callers `f_100fa2d0` and `f_100fa5f0`.

### Unknowns

- The stored number when a connection starts, and what else writes it.
- What the report function `f_100fab10` sends or logs for a skipped sub-packet.
- LSB does not produce the case: each sub-packet takes the number of the datagram that carries it, and the counter then advances.
