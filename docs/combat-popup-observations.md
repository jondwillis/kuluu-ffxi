# Combat popups: action types and observer view

## Recorded baseline

These observations extend the melee, weapon-skill and skillchain specification on Bead `kuluu-next-ptu4.3`.
That specification covers colour, size, outline, the 21-frame lifetime, the bounce and per-swing release.
Bead `kuluu-next-ptu4.19` holds the trial record for the rows below.

Identity: reference pin `4cb22de`, game `30261102_0`, launcher baseline profile at 1280x720.
The launch manifest was `launches/baseline-zpu_wkvz`; effective FX settings matched the baseline (`match: true`).
No texture packs, DAT overrides or addons were loaded. Frame pacing was 30 fps.
Server: local LSB trial (`xi-trial`). Date: 2026-11-23.
Captures are 30 fps backbuffer bursts, one capture per game frame (0.034 s).
Frames stay under `artifacts/ptu4.19-c7a1/ref/`.

Scenario: West Ronfaure near (-429, -50.4, 368).
The reference character is Shadecheck (charid 7), BLM99/DRG49 with Stone, Pebbles in the ammo slot, and all skills capped.
The paired Kuluu character is Shadenative (charid 8), WAR99/WHM49 with a Bronze Knife.
Forest Hares 17186877 and 17186878 were pinned with `NO_MOVE` and made unkillable.

## Which results show text

| Result (battle message) | Category | Popup | Trial |
| --- | --- | --- | --- |
| Spell damage, "casts Stone. The Forest Hare takes 200 points of damage." (2) | 4 | Number over the target | spell2, spell5 |
| Ranged hit (352) | 2 | Number over the target | ranged4 |
| Ranged hit squarely (576) | 2 | Number over the target | ranged2 |
| Ranged miss, "Shadecheck's ranged attack misses." (354) | 2 | "Miss!" over the target | ranged3 |
| Jump, "uses Jump. The Forest Hare takes 46 points of damage." (317) | 3 | Number over the target | ja1 |
| Another player's melee hit or critical hit on a monster (1, 67) | 1 | Number over the monster | obs2, obs3, obs5 |
| A monster's melee miss on another player (15) | 1 | "Miss!" over that player | obs2, obs4 |
| A monster's melee hit on another player (1), not in the party | 1 | No popup | obs6 |
| A monster's melee hit on a party member (1) | 1 | No popup | obs7 |

The style follows the existing rules: damage on a monster is the near-white over pink number, and a miss is light green.
The observer sees the same size, outline, lifetime and bounce as the attacker.
Damage on the local player keeps the salmon number (`kuluu-next-ptu4.3`).

Not observed: ranged critical (353), ranged "pummels" (577), job-ability messages other than 317 (such as 110 and 522), a job-ability miss (324), additional-effect and enspell damage, and pets or trusts as targets.
Ranged 353 and 577 are the same result family as the observed 352 and 576; Kuluu treats them alike.
The other unobserved messages stay silent until a trial shows them.

## Timing

Times are from the reference chat command to the first visible popup frame.
Kuluu times come from the same trial: it logged the 0x028 arrival and the caster's routine stages.

- Stone: the cast-finish 0x028 arrives about 0.9 s after the command.
  The rocks strike the hare about 3.4 to 4.6 s after the command.
  The number appears after the strike, about 5.7 s after the command (spell5 frame 163).
  So it shows about 4.8 s after the 0x028 arrives.
  Kuluu's caster routine reached its damage-callback stage 4.57 s after arrival.
- Ranged: the finish 0x028 arrives about 2.8 s after the command.
  The number fades in at frame 107, with the impact spark, about 3.76 s after the command (0.9 s after arrival).
  Kuluu runs no routine with a damage callback for another player's ranged finish.
  So Kuluu shows ranged results a fixed 0.9 s after the 0x028; `kuluu-next-ptu4.21` tracks the impact-stage release.
- Jump: the number appears with the pink impact burst, about 2.2 s after the command (ja1 frames 62 to 65).
  Kuluu's caster routine reached its damage callback 1.93 s after the command.

## Occlusion note

Scenery can cover a reference popup and a nameplate in the same place.
In spell2 the tree trunk covers the right side of "200" and "Forest Hare" at the same screen column.
This is not part of the popup contract here; it is recorded for the nameplate draw-order follow-up.

## Kuluu before this change

Kuluu binary `4556f9078c7d509d` (sha256 prefix), built from commit `75b9f53b` without local changes.
Kuluu trial `n1` ran with the saved graphics profile and a private empty HOME, at 1280x720 and HiDPI.

- Stone: number shown, but 3.1 s after arrival, from the 3 s fallback, about 1.7 s before the reference.
- Ranged 352/576 and Jump 317: no popup.
- A monster's hit on another player: Kuluu shows the near-white number; the reference shows nothing.

## Comparison checks after implementation

- Ranged hit and ranged miss show a number and "Miss!" over the target.
- Jump shows a number over the target.
- Spell damage shows at the caster's damage callback, within 0.3 s of the reference offset from arrival.
- A monster's hit on another player shows nothing; its miss still shows "Miss!".
- Melee, weapon-skill and skillchain behaviour from `kuluu-next-ptu4.3` stays unchanged.
