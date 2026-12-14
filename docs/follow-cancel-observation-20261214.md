# Follow cancel observation (kuluu-next-f6s0.37.2)

Observed live 2026-12-14 on a local server slot, actor implement-6f5f-w44.
Reference: pinned baseline profile, character Surveyref follows Surveynat (Kuluu) in Bastok Mines (zone 234).
The leader (Surveynat) stood at one spot. `!pos` moved it along one axis by a stepped distance
after the follower held 1 yalm behind. Each step waited 5 s and read the follower's chat log for mode 121.

| Warp distance (yalms) | 'Follow canceled.' (mode 121) |
|---|---|
| 10, 13, 15, 16, 17, 20, 25, 30, 40 | no; follower runs toward the leader |
| 45, 48, 49, 49.5 | no |
| 50, 60, 70, 80 | yes, one line |

After a cancel from a warp the follower stood still. It did not auto-run.

Reading: the reference cancels when the leader leaves the follower's entity list, which the
server causes at 50 yalms. A jump that keeps the leader published, up to 49.5 yalms, does not cancel.
The earlier survey note of a cancel at 15-17 yalms (w2) did not reproduce. That fixture was Southern San d'Oria
with the reference as follower; the 17 yalm warp there may have crossed the publication boundary.

Kuluu rule (kuluu-session reactor): cancel `Goal::Following` when the leader, seen published since /follow began,
is no longer in the entity list. Print `Follow canceled.` once, as a game-message line with log mode 121. The goal
then idles, so the follow step stops.

Not covered: the boosted-leader run (w6) where the reference kept running in its last heading after the cancel.
