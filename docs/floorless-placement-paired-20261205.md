# Floorless placement paired check (kuluu-next-9wsn acceptance 4)

2026-12-05, impl-9wsn-w48. Kuluu build: detached worktree of origin/kuluu-main 6d422b2b.
Reference: pin 4cb22de baseline, game 30261102_0. Local server slot 2 seeded from xi-trial; chars Surveyref and Surveynat.

## Hold at `!pos -290 102 380 106`
- Kuluu-only golden `floorless-hold-gustaberg-106`: match true after 45 s (4 paths, no diffs).
- Pose height: reference 102, Kuluu 102.0 after at least 40 s idle. Eye y: reference motion log 99.3602, Kuluu 99.3600.
- A 2 s numpad8 hold moved neither client.
- Screenshots (idle and pitched down about 0.8 rad, both clients): uniform fog, no kt river tiles visible. The 40-yalm fade band and river tile pair stay unobserved from this pose.

## Height above floor (floor about 40.0 at x -290, y 380; 2 s numpad8 hold after 12 s)
Height above floor | reference | Kuluu
--- | --- | ---
5 | not run | snaps to floor, walks 10.4
10 | snaps to 39.97, walks 10.3 | holds, no walk
12.5 | snaps, walks | holds
14.5, 20, 40 | holds | holds

The reference threshold lies between 12.5 and 14.5 yalms above the floor. The Kuluu threshold lies between 5 and 10. Kuluu holds in the 10 to 12.5 band where the reference falls.
Ledge-edge placement was not run.
