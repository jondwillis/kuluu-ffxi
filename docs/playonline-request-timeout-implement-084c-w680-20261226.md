# PlayOnline requests: when the 100 s limit starts and what follows it

This record settles the time limit for `kuluu-next-7m8.27.27`.
It is a source reading. No client ran and no live service was contacted.

- Reference: `reference/xi-on-anything` pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`.
- Sources: `specs/gamecore-slots.presence.txt` (section 0), `specs/gamecore-slots.session.txt` (slots 195 and 196), `host/host64.c` (`pol_req_stdio_begin`, `pol_req_stdio_poll`).

| Rule | Certainty |
| --- | --- |
| The game starts a request, then polls it once per frame. The start does no network I/O. | read (`specs`) |
| Each poll checks the age of the request before it does the next network step. A request older than 100000 ms fails with -260 and its context is freed. | read (`specs`) |
| The age is that of the request, so it starts before the connect. | read for the port, which stamps the time in `begin`; inferred for retail, where the `specs` text says "request older than 100 s" and does not name the instruction that writes the time |
| A received byte does not restart the limit. A service that sends one byte every 50 s fails at 100 s. | inferred from the two rows above; neither source has a second write of the start time |
| The port fails at an age of 100000 ms or more. The `specs` text says "older than". The difference is at most one poll. | read |
| The lobby stops its bring-up for any negative result. A service job ends and reports the code. | read (`specs`) |
| The game image has no comparison with -260, so it treats the code as it treats other failures. It does not send the request again. | read for the absent constant; inferred for the retry |

## Kuluu

- Each `TcpConnector::connect` starts one 100 s limit. Profile requests use one connection each, so the limit is per request.
- The chat sign-in uses one connection of its own. It gets the same limit. The game has no counterpart for it, so this is a Kuluu choice.
- The limit covers the connect, all sends, and all reads. Expiry returns `ffxi_pol::Error::Timeout`, whose code is -260.
- A name lookup counts against the limit but cannot be interrupted.
- A connection that the system refuses or abandons before 100 s keeps its own error text. The reference code for that case is not recorded.
- No request that was off is now on.
