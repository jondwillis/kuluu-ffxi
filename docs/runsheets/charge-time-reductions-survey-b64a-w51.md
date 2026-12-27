# Charge and Next with charge-time reductions (kuluu-next-zdd.29.65.1)

Desk research, survey-b64a-w51, 2026-12-27. No client was launched.
Sources: static read of the pinned recomp (`build/reference-november/generated`, game 30261102_0) and the LSB server source. Addresses are evidence locators.

## What the reference computes

The client hardcodes the charge count and the unreduced full recharge time. It reads only two values from s2c 0x119 per recast group: the remaining time and `Calc2`.
(`0x102242a0` picks the profile; `0x10226830` counts charges; `0x10226730` gives the time to the next charge.)

| Ability type | Charges | Unreduced full time | Job test |
| --- | --- | --- | --- |
| Stratagems | (level - 10) / 20 + 1, so 1, 2, 3, 4, 5 from levels 10, 30, 50, 70, 90 | 240 s | SCH main, else SCH sub |
| Quick Draw | 2 from level 40 | 120 s | COR main, else COR sub |
| Ready | 3 from level 25 | 90 s | BST main; the sub-job branch tests job 20 (SCH), not 9 |

- full = unreduced time + `Calc2`, read as a signed 16-bit number.
- per = full / charges.
- Charge = (full - remaining) / per.
- Next = remaining mod per; a zero result with time left shows per.
- `Calc1` (low 6 bits) also shortens full, in sixtieths. The server sends 0.

The Ready sub-job test looks like a defect in the reference: a BST sub job gets no charges by static reading. It is not observed.

## What the server sends

`src/map/packets/s2c/0x119_abil_recast.cpp`: when the group's live charge time is below the `abilities_charges` value, `Calc2 = 65536 - (table - live) * maxCharges`.
This is the same total the client needs, so `Calc2` is the negative of the reduction for all charges.

| Source of the reduction | Changes `Calc2` | Note |
| --- | --- | --- |
| Quick Draw Recast merit (id 1410, 2 s a level) | yes | from job level 75 |
| Sic Recast merit (id 902, 2 s a level; used by Ready) | yes | from job level 75 |
| SCH job point gift at 550 spent: 15 s per stratagem | only after a stratagem use | the list rebuild at zoning subtracts merits only |
| COR job point gift at 550 spent: 10 s | no | `corsair.lua` takes it off the timer, not the charge time |

## Staging on a trial server

Use fixture characters. `masterJob` spends every job point of the current job, and that persists.
Run each row on both clients and open Abilities > Job Abilities (or Pet Commands), where the recast box shows Charge and Next.
The predicted values follow from the rules above; none is observed.

| Case | Setup | Predicted after one use |
| --- | --- | --- |
| S1 SCH99 plain | `!changejob SCH 99` | Charge 4, Next 0:48 |
| S2 SCH99 job points | `!changejob SCH 99`, `!exec player:masterJob()`, zone once, Light Arts, one stratagem | Charge 4, Next 0:33 (`Calc2` -75) |
| C1 COR99 plain | `!changejob COR 99`, gun, bullets and elemental cards | Charge 1, Next 1:00 |
| C2 COR75 merits | `!changejob COR 75`, `!setmerits 30`, raise Quick Draw Recast 5 times in Merit Points | Charge 1, Next 0:50 (`Calc2` -20) |
| C3 COR99 job points, no merits | COR99, `!exec player:masterJob()`, zone once | Charge 1, Next 0:50 (`Calc2` 0) |
| B1 BST75 merits | `!changejob BST 75`, jug pet, `!setmerits 30`, raise Sic Recast 5 times | Charge 2, Next 0:20 (`Calc2` -30) |
| B2 BST sub | a job with BST 49 as sub job and a charmed pet | reference predicted to show no Charge row |

The merit upgrades go through the Merit Points menu (c2s 0x0BE). A `char_merit` fixture row and a relog do the same.
Capture the box before any use as well: Charge shows the full count and Next 0:00.
