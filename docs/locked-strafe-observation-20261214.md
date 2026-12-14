# Locked-on strafe observation (kuluu-next-f6s0.37.3)

Kuluu sampled live 2026-12-14, local server slot, Bastok Mines Mog House (zone 234), actor implement-6f5f-w44.
Lock-on target: the Mog House Moogle at (0, 1.5), stationary, taken with Tab then H.
The key was held on one key-drive connection (down, 1.5 s, up) and the pose was polled about every 30 ms.

| Quantity | Reference (Bead, rows 869 and 1015) | Kuluu |
|---|---|---|
| Chord over a 1.5 s hold | 5.58 yalms | 5.57 yalms (5.31 at the 1.5 s mark, drift after release) |
| Speed while held | 3.72 yalms/s | 3.1 to 4.2 yalms/s per 30 fps frame, mean 3.75 |
| Heading change | 0.909 rad (-1.16 to -2.07) | 0.859 rad (187 to 152 of 256) |
| Radius | 6.26 to 6.28 | 6.42 to 6.55 (a tangent step grows it) |

The orbit stays near the lock radius, so the strafe is an arc around the target.
The earlier Kuluu figure of 3.63 yalms came from a hold harness that timed the key from outside
the client; `pair_drive.py key --hold` on this build gave 3.9 and 4.3 yalms for the same hold because
the process start and stop shorten the held span. A per-sample trace from one connection shows the full 3.75 yalms/s.
No code change was needed. The side step is 60/16 yalms/s (1/16 yalm per retail tick).

The reference side was not re-driven: the reference control target readout stays unset for a Tab pick,
so a live lock could not be confirmed. The reference figures are the recorded observation.
