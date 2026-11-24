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

## Placement, size and fill against the model and the nameplate

Bead `kuluu-next-ptu4.24` holds the trial record. Recorded before the Kuluu change.

Identity: reference pin `4cb22de`, game `30261102_0`, launcher baseline profile at 1280x720.
The launch manifest was `launches/baseline-ylivu79t`; effective FX settings matched the baseline (`match: true`).
No texture packs, DAT overrides or addons. 30 fps backbuffer bursts. Server `xi-trial`. Date: 2026-11-24.
Kuluu binary sha256 prefix `eb13aecc`, from commit `4451d410` without local changes.
Kuluu ran with the saved graphics profile and a private empty HOME, at 1280x720 and HiDPI.
Kuluu pixel values below are halved to the 720-line frame.

Scenario: West Ronfaure at night. Shadecheck (reference) and Shadenative (Kuluu), both WAR99/WHM49.
Each client fights its own Forest Hare (17186877, 17186878), pinned with `NO_MOVE` and unkillable.
Each hare stands 1.7 yalms ahead and 1.2 yalms to the left of its player, so both frames have the same layout.
Melee with a Bronze Knife gives the near case. For a large model, `setModelId(296)` (Goobbue) and then `setModelId(344)` (ram) were applied to both hares.
They were moved 10 yalms ahead, and Pebbles thrown with `/ra` gave the far case.
The ptu4.19 ranged trial (`ref/ranged4`) adds a Forest Hare at a similar far depth.

Skeleton data (first authored box top and nameplate reference 2, in yalms above the feet):
Forest Hare (model 268) 1.30 and 1.70; Goobbue (296) 4.12 and 4.25; ram (344) 4.21 and 4.75; Hume male 1.90 and 2.00.

### Measurements

Positions are the centre of the settled number (popup frame 10 or later) and of the nameplate text line.

| Case | Client | Glyph fill height | Nameplate cap height | Popup below nameplate | Popup above model top |
| --- | --- | --- | --- | --- | --- |
| Hare, near | reference (`hare2` f89) | 24 px | 13 px | 33.5 px | 49.5 px, 0.68 of the hare height |
| Hare, near | Kuluu (`hare2-32`) | 25 px | 14 px | 36 px | 58 px, 0.64 of the hare height |
| Hare, far | reference (ptu4.19 `ranged4` f120) | 15 px | 8 px | 4.5 px | 34.5 px, 1.5 of the hare height |
| Goobbue, far | reference (`goob1` f68) | 15 px | 7 px | 2 px | 21 px |
| Goobbue, far | Kuluu (`goob1-07`) | 26 px | 6 px | 15 px | 14 px |
| Ram, far | reference (`ram1` f95) | (fading) | 7 px | about 0 px | 13 px |

- Glyph size: the reference number shrinks with distance, as the nameplate does.
  The glyph-to-nameplate-cap ratio stays near 1.9 (1.85 near, 1.9 to 2.1 far).
  Kuluu keeps one size, so a far number is about four nameplate caps tall.
- Glyph width: the reference "43" is 50 px wide for 24 px of height; Kuluu's "43" is 75 px wide.
  Kuluu's numerals are 1.5 times too wide. "Miss!" is 88 by 22 px in the reference and 94 by 22 px in Kuluu.
- Placement: near the camera, the number sits under the nameplate in both clients, and at the same fraction of the hare height.
  Far from the camera, the reference number moves up onto the nameplate line for all three models.
  It draws behind the nameplate text there. Kuluu keeps a fixed world drop, so its far number hangs well under the nameplate.
  The same hare model shows both cases, so the offset depends on depth, not on model size.
  With k the pixels per yalm at the actor's depth, the reference offset below the nameplate fits about 0.5 k minus 12 px at all four depths.
  It is 33.5 px at k 90, 4.5 px at k 29, 2 px at k 31, and about 47 px at k 125 (the player, ptu4.3).
- Fill: the reference damage-on-monster fill is a smooth vertical gradient.
  Its green and blue channels fall linearly from about 247 at the top to about 194 at the bottom; red stays near 252.
  Kuluu draws two flat tones, (252, 238, 236) above 58% of the glyph height and (238, 190, 190) below.

Not observed: "Miss!" on a far actor, and popups on large models near the camera.
The reference far nameplate also sits higher above the model than its world anchor predicts. The nameplate owner tracks that separately.

### Specification for Kuluu

- Scale the popup with the depth scale of the actor's nameplate, so the glyph stays about twice the nameplate cap height.
- Use numerals about as wide as they are tall: a two-digit number is about 2.1 glyph heights wide.
- Place the settled number 0.5 yalm below the nameplate anchor, then lift it by half the full-size glyph height on screen.
  "Miss!" keeps its fitted offset on the player and gets the same lift.
- Fill with a vertical gradient between the measured top and bottom colours.
- Tolerance: position within 0.2 nameplate-to-model gaps, glyph height within 10% of the reference ratio to the nameplate cap.

### Comparison checks after the change

- Near hare: the number stays under the nameplate at about 0.65 of the hare height above the model.
- Far large model: the number sits at or just under the nameplate line, about twice the nameplate cap height.
- Fill: a smooth top-to-bottom gradient with no visible step.

### Results after the change

Kuluu source: 4451d410 plus the kuluu-next-ptu4.24 change, with saved graphics at 1280x720 logical (2560x1440 capture).
Frames: `artifacts/ptu4.24-c7a1/n3/hare6-*.png` and `n3/goob3-*.png`.
Pairs: `artifacts/ptu4.24-c7a1/pair-hare.png` and `pair-goob-after.png`.
Sizes below use 720p logical pixels.

| Check | Reference | Kuluu before | Kuluu after |
|---|---|---|---|
| Near hare glyph height | 24 | 25 | 25 |
| Near hare "4x" width | 50 | 75 | 52–56 |
| Near hare placement, fraction of the gap from model top to name | 0.60 | 0.64H above model | 0.48 |
| Far Goobbue glyph height | 15 | 26 | 12 |
| Far Goobbue glyph / name cap | 2.1 | 4.3 | 1.7 |
| Far Goobbue gap under name | 2 | 15 | 6–10 |
| Fill green, top to bottom | 247 → 194, smooth | two tones, step at 58% | 237 → 191, 12 bands in even steps |

- The near placement and size are within tolerance. Kuluu's chase camera frames about 1.2 times closer, so its depth factor is larger.
- The far number now shrinks with the name and sits just under it, as in the reference.
  The residual gap and smaller glyph follow Kuluu's far nameplate ramp and framing. kuluu-next-91aj owns them.
- The fill now runs smoothly from light to dark with no visible step.
- The reference draws the number behind the name text. Kuluu draws it in front. kuluu-next-ptu4.25 owns this.

## Matched camera: name depth, far popup and draw order

Beads `kuluu-next-91aj` and `kuluu-next-ptu4.25` hold the trial record. Recorded before the Kuluu change.

Identity: reference pin `4cb22de`, game `30261102_0`, launcher baseline profile at 1280x720, control port 54382.
Server `xi-trial`. Date: 2026-11-24.
Kuluu: commit `757653d0`, saved graphics with a private empty HOME, baseline menu profile, 1280x720 logical (2560x1440 capture).
Both clients read the same game install. Kuluu pixel values below are halved to the 720-line frame.
Frames: `artifacts/91aj-c7a1/` (`ref/`, `k1/`, `pair-f350-L3-before.png`).

Scenario: West Ronfaure. Surveyref (reference) and Surveynat (Kuluu) stand at (-432, -50.242, 368), heading 64.
Forest Hares 17186877, 17186879, 17186881 and 17186876 are pinned with `NO_MOVE` and unkillable, at view depths 9.53, 15.14, 23.29 and 34.28 yalms.
The reference view and projection come from `d3d8_get_transform` through the control port. Kuluu's come from `camera_trace`.

### Camera

- Both clients put the eye 4.00 yalms behind and 2.64 above the feet, at the same pitch. The view matrices agree.
- The reference projection has a 0.1 near plane and no far plane, which the name depth ramp assumes.
- The reference zoned in at focal 542. ptu4.24's reference was zoomed out. Kuluu starts at 350.
  The "1.2 times closer" framing in the section above came from that zoom state, not from a camera parameter.
- Holding comma for 480 ms brought the reference to focal 350.0. All rows below use focal 350 in both clients.
- The reference projects 5.5% wider across: x scale 1.0815 against Kuluu's 1.0254 (aspect 1.686 against 1.778).
  The port rewrites the game's camera aspect from its screen size every frame. The original stretches a non-4:3 window.

### Names at four depths ("Forest Hare", letter rows and width)

| View depth | Reference rows | Kuluu rows | Reference width | Kuluu width |
| --- | --- | --- | --- | --- |
| 9.53 | 246–255 | 246–255 | 136 | 124 |
| 15.14 | 195–201 | 195.5–201 | 88 | 81 |
| 23.29 | 223.8–227 | 223.8–227 | 61 | 55 |
| 34.28 | 228.8–232 | 228.8–232 | 47 | 44 |

- Letter height and height above the model agree within 1 px at every depth. The depth ramp is unchanged.
- The name centres move apart by the wider reference projection (9 to 23.5 px). Reference names are also 7–11% wider.

### Far popup and draw order

Stone from Surveyref on the hare at 15.1 yalms: reference burst `ref/stone3` f173–f186, Kuluu `k1/stone3-05` and `-06`.

- Glyph height 9–10 px against 9; "142" 28 px wide in both. The settled top is at row 202 against 201, just under the name rows 195–201.
- The reference number centre sits 14.5 px right of the name centre. Kuluu centres it (one sample).
- Where they overlap, the reference name's letters and outline cover the number (`work/overlap-ref-top-kuluu-bottom.png`). Kuluu drew the number over the name.

### Specification for Kuluu

- Keep the name depth ramp and the chase camera.
- Draw the popup in the nameplate pass as a camera-facing quad, sorted a step behind the names at its anchor's depth.
  Scenery in front then hides it with the name, as the occlusion note above records.
- Keep the size and placement from "Placement, size and fill", now as points of a 720-line frame that scale with the viewport height.
- Fill with a continuous gradient between the measured top and bottom colours.
- Tolerance: overlap order exact; size and position within 1 px of the earlier Kuluu frames at 1280x720.

### Results after the change

Kuluu: `757653d0` plus the `kuluu-next-ptu4.25` change, same settings and scenario. Trial `k3`, reference at focal 350.
Pairs: `artifacts/91aj-c7a1/pair-overlap-ref-before-after.png`, `pair-near-popup-after.png` and `pair-far-popup-after.png`.

| Check | Reference | Kuluu before | Kuluu after |
| --- | --- | --- | --- |
| Overlap at 15.1 yalms | name over number | number over name | name over number |
| Far "142" box, 15.1 yalms | 30 × 10 | 30.5 × 10, rows 200.5–210.5 | 30.5 × 10, rows 200.5–210.5 |
| Near "156" box, 9.5 yalms | 44 × 15, top 264 | not captured | 47 × 14.5, top 264.5 |

- The name letters now cover the number where they overlap, as in the reference.
- Size and position are unchanged from the earlier Kuluu frames.
- The horizontal offset of the reference number (`kuluu-next-ptu4.26`) and the wider reference projection (`kuluu-next-tmsm`) remain.
