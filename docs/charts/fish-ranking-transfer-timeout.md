# Fish Ranking transfer: wait, repeat and failure

Bead: kuluu-next-zdd.167. Reference pin 4cb22de1, game 30261102_0.
This corrects `families.ranking.contract.timing` ("no timeout") in
`docs/event-vm-query-opcodes-observations-implement-9e1d-w9-20261215.json`.
The poll case has no limit of its own. The transfer object that fills its descriptor does.

## Static rule

Read in the transfer object (constructor 100a2790, update 100a2840, slot pass 100a2a20,
failure 100a29f0, reply 100a2dd0).

- A round ends when no fragment has been accepted for more than 450 ticks of frame time (7.5 s).
- A request with no reply is due once more than 3 whole seconds of a one-second clock have passed.
- Kind 1 repeats a due request once. Then the round ends. The transfer restarts once from offset 0.
- Kinds 10 to 13 neither repeat nor restart. A due request ends the transfer.
- An ended transfer with no restart left writes descriptor status 0xFF (-1).
- A fragment that does not match the transfer state also ends it, with status -1.
  A second kind 1 first fragment, after the first was accepted, is such a fragment.

Event 10006 reads status -1 and prints "I must apologize. I was unable to access the ranking board.".
It then returns to its menu.

## Observation (2027-01-02, shared xi-trial, `--timing`)

The stock server does answer the kind 1 request. The reference refused because its answers were slow.
Its datagrams left about 2 s apart. It repeated the kind 1 request before the first answer arrived.
The server answered both. The second first fragment arrived while the transfer was paging rows.
The refusal line printed about 0.2 s after it, 5.3 s and 8.0 s after the Yes key in two runs.
Evidence: `artifacts/implement-ae58-w51/` (`tap-c2s-yes.json`, `tap-s2c-yes.json`, `r7_ref.png`, `r8_ref.png`).

Kuluu gets its answers in milliseconds, so it sends one request and opens the board.
The stock board has no ranked entry, so the window draws no row. Escape closes it.

## Kuluu check (2027-01-02, private local server behind `fault_proxy.py`)

- s2c blackhole of 17 s at the Yes key: the refusal line printed at 15.4 s. The late replies were ignored.
- s2c delay of 4.5 s: the refusal line printed at 9.4 s through the second first fragment.
- No fault: the board opened with no row. Escape closed it, and "Nothing." ended the event. The player then walked.

Evidence: `artifacts/implement-ae58-w51/` (`k4_apology.png`, `k7_slow.png`, `k8_board.png`, `k14_moved.png`, `kuluu.log`, `fp.jsonl`).
Not observed: the reference with no reply at all. The 7.5 s and 3 s values come from the static rule.
