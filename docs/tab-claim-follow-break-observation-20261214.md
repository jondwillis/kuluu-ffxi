# Tab and claimed mobs, and follow after the leader leaves the list (kuluu-next-f6s0.36.3, kuluu-next-f6s0.37.11)

Observed 2026-12-14 on local server slot 1, actor implement-6f5f-w48. Reference: pinned baseline profile.
Kuluu: baseline menu profile. Characters Shadecheck (reference, charid 7) and Shadenative (Kuluu, charid 8), West Ronfaure (zone 100).
Target ids come from the reference Target window (`scripts/reference_target.py --read`) and from the Kuluu `target.id` state.

## Tab and a claimed Forest Hare (f6s0.36.3)

Setup: the tabbing character stands at (-468, 380) facing east with Forest Hare 17186880 about 13 yalms ahead (nearest candidate).
The other character stands about 17 yalms behind, out of view. The claim is set with the GM line
`updateClaim` on the hare for the claimer's charid. The hare name turns magenta (other player's claim) or red (party member's claim) in both clients.
The claim is not a fight: the hare did not engage.

| Case | Tabber | Target ids over four Tab presses from no target |
|---|---|---|
| hare unclaimed | reference | 17186880, 17186884 (Carrion Worm), 17186880, 17186884 |
| claimed by non-party player | reference | 17186880, 17186884, 17186880, 17186884 |
| claimed by non-party player | Kuluu | 17186880, 17186878, 17186880, 17186878 |
| claimed by party member | reference | 17186880, 17186884, 17186878, 17186880 |
| claimed by party member | Kuluu | 17186880, 17186878, 17186880, 17186878 |

Reading: neither client skips a claimed hare, in or out of a party. The first press picks the claimed hare in every case.
Later presses differ only in which other mob is second (a worm or another hare). Both lists differ by view and position, not by claim.
The November note that the reference skips a claimed mob (separate runs) did not reproduce.
Kuluu needs no claim filter, so `build_tab_candidates` is unchanged.

### Engaged claimer (f6s0.36.3, implement-6f5f-w52, local slot 4)

Setup: Shadenative (Kuluu) engaged Forest Hare 17186880 beside it; the hare had EVA and DEF raised by GM `!exec` so the fight lasted.
The log showed `Shadenative misses the Forest Hare` and `The Forest Hare hits Shadenative`, so combat claimed the hare.
The reference Shadecheck stood about 6.6 yalms from the hare, with a Carrion Worm (3.5) and Shadenative (6.0) nearer.
Two runs from no target, three Tab presses each: Carrion Worm 17186883, Shadenative (id 8), Forest Hare 17186880 (claimed, third nearest).
Reading: the reference includes a mob that a non-party player is fighting, in nearest order. It does not skip it.
Kuluu: `build_tab_candidates` has no claim test (only pet ownership in target_list_hud), so it includes it as well.
The Kuluu half is by code reading, not a swapped run (the Kuluu client was the fighter).

## Follow with a boosted leader (f6s0.37.11)

Setup: leader at `!speed 150` runs east from (-430, 368) for 9 s (about 140 yalms). The follower issues `/follow` on the leader.
Samples every 0.15 s from each client: own position, leader position (from the leader's own client) and chat lines.

| Case | Follower | Cancel line | Leader distance at cancel | Follower after the cancel |
|---|---|---|---|---|
| reference follows Kuluu | reference | `Follow canceled.` once | between 45.9 and 54.7 yalms | keeps running east at run speed, passes the stopped leader, still running 30 s later |
| Kuluu follows reference (before this change) | Kuluu | `Follow canceled.` once | between 60.8 and 63.2 yalms | stops in place (-407.2, 367.8) and stays |

The distance is the leader's true position at the sample. The follower sees the leader about 0.6 s late, so the leader is up to 9 yalms
further than the follower's view. Both cut at the server's 50 yalm publication limit. The survey figure of 31.6 yalms did not reproduce.

Rule: when /follow ends because the leader left the entity list, a follower that was running keeps running in its last heading.
A follower standing still at the cancel (the same-zone warp cases in follow-cancel-observation-20261214.md) stays still.
Kuluu: `follow_break_autorun_system` latches auto-run when a followed goal ends, the leader is no longer listed, and the player moved
in the last 0.6 s.
