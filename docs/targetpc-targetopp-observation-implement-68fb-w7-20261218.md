# /targetpc, /targetopp and /focustarget with two players in view

Beads: kuluu-next-1yjl.10.1 (observation), kuluu-next-1yjl.49 (`/target <name>` filter).
Scorecard: targeting rows "/targetpc <name> selects the named PC" and "/target <NPC or mob name>".

## Identity

- Reference xi-on-anything 4cb22de1a9997df324e0b25e77bd2eda1dac0ef2, game 30261102_0, baseline profile, 1280x720.
- Shared xi-trial server, Pashhow Marshlands (zone 109). Reference character Shadecheck (id 7), heading 0.
- Candidates: Shadenative (id 8, Kuluu client) and Trialmk (id 65, Kuluu client), both PCs outside any party.
- Placement by `!pos x y z 109` from each leased character. Positions are server x, y (north), z 25.
- The selection was read with `scripts/reference_target.py --port P --read` after each input.
  `state().target` is not a readback (stays 3887118678).

## Observed selection order (reference)

The reference player stood at x 548, y 696 facing heading 0 (toward +x).

| Candidates (x, y) | Selected before | Input | Selected after |
| --- | --- | --- | --- |
| Shadenative 535, Trialmk 554 | none/Trialmk | /targetpc (x4) | Trialmk (nearer, ahead) |
| Shadenative 535, Trialmk 554 | Shadenative | /targetpc | Trialmk |
| Shadenative 552, Trialmk 530 | Trialmk | /targetpc | Shadenative (4 vs 18 yalms) |
| Shadenative 552, Trialmk 530 | Shadenative | /targetpc | Shadenative (no cycling) |
| Shadenative 552, Trialmk 530 | Shadenative | /targetpc Trialmk | Shadenative (argument ignored) |
| Shadenative 552, Trialmk 530 | Trialmk | /targetpc Shadenative | Shadenative |
| Shadenative 535, Trialmk 554 | Shadenative | /targetpc Shadenative | Trialmk (argument ignored) |
| Shadenative 544 (behind, 4), Trialmk 566 (ahead, 18) | Trialmk | /targetpc | Trialmk |
| Shadenative 544 (behind, 4), Trialmk 566 (ahead, 18) | Shadenative | /targetpc | Trialmk |
| Shadenative 544 and Trialmk 530, both behind | either | /targetpc | selection kept |
| Trialmk 566; Shadenative 548,700 (beside, 90 deg) | Trialmk | /targetpc | Shadenative |
| Trialmk 566; Shadenative 551,699 / 553,696.5 / 549,699 (ahead) | Trialmk | /targetpc | Shadenative |
| Trialmk 566; Shadenative 547,696.5 / 546,699 / 545,699 / 547.5,701 (behind, 95 deg or more) | Trialmk | /targetpc | Trialmk |

Rule: `/targetpc` selects the nearest other player in the player's front half-plane, the F8 rule
(docs/nearest-target-cull-window-implement-ad37-w56-20261216.md) limited to players. It does not cycle.
It ignores its argument: `/targetpc Shadenative` selected the nearer Trialmk. It prints nothing.
A player behind the player is skipped. With no player ahead the selection stays.
The earlier row (survey 8409, one candidate) is consistent: the only player was selected.

`/targetopp` with the same two players (no party, no PvP): no change, no chat line.
The rule that makes a player an opponent is not observed; the trial had no PvP or Ballista setup.

A bare `/target` is not decided here: the Target window readback kept its last reading.

## /focustarget

With the target Trialmk (not in a party):

- `/focustarget <t>`, `/focustarget Trialmk` and `/focustarget <me>` each printed
  "Focus targeting can only be applied to other party members." (mode 123) and kept the target.

Kuluu already refuses the same inputs (kuluu-next-f6s0.57). Target loss with a party member is unobserved:
no party was formed in this trial.

## Kuluu rule

- `/targetpc [anything]`: SetTarget(nearest player ahead), silent when none. Facts: `SlashFacts::nearest_player`
  from `nearest_target::nearest_in_view(Candidates::Players)`.
- `/targetopp [anything]`: silent no-op.
- `/target <name>`: prefix match among players only (nearest wins); NPC and mob names select nothing, no line.
