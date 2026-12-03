# Reference readback helper: live results (kuluu-next-1tch)

Tool: `python3 scripts/reference_readback.py --port PORT --option 0x3c --option 0x3e --models`.
It reads Config option values and the model-pass counter through read-only `xi.memory.read_*`.
Addresses are the w37 live addresses (not the h27 source-derived ones), keyed by pin and game.

## Identity

| Item | Value |
| --- | --- |
| Reference pin | 4cb22de (`reference/xi-on-anything`), runtime 0.2.40 |
| Game | 30261102_0, macOS Metal (Apple M1) |
| Profile | launcher baseline, `--reference-profile baseline --accept-agreement`, 1280x720 |
| Launch id | `baseline-2x5q090t` (`reference-profile.json` has `live_verified: false`; the Config sliders and screenshots below are the live check) |
| Account and character | `sv4ref1114`, Surveyfour (charid 15), Southern San d'Oria, not moved |
| Server | `xi-trial`, host JonathaMini8044, 2026-12-03 |
| Control port | 54910 (leased); raw reads in `artifacts/survey-f8a8/w31/readback-*.json` (untracked) |

## Results

Inputs after the fresh read: `-`, Right (page 2), Down x6 and Enter (Config), Down x5 and Enter (Misc.),
Down x4 to Character Models Displayed. The help line read "Limit the number of characters shown on screen to improve frame rate."

| Step | 0x3c | 0x3e | 0x99 | 0xc4 | counter | limit |
| --- | --- | --- | --- | --- | --- | --- |
| Fresh baseline launch | 50 | 25 | 0 | 10 | 12 | 50 |
| Enter (grab), Left x25 | 25 | 25 | 0 | 10 | 12 | 25 |
| One more Left (clamp), Enter (release) | 25 | | | | 12 | 25 |
| Enter, Right x1 | 26 | | | | 12 | 26 |
| Enter..., Right x26 more, Enter | 50 | | | | 12 | 50 |

Acceptance 2 holds: the fresh values match, and after Enter, Left x25, Enter option 0x3c reads 25 and the live limit global reads 25.
Findings:

- One slider tap changes the value by 1, as the census contract says (25 to 50 inclusive).
- The slider clamps at 25. The extra Left left it at 25.
- The limit global follows the option immediately, while the slider is still grabbed.
- Counter 12 is the per-pass count in Southern San d'Oria with the character stationary; it did not change with the limit.
- Option 0x3e is the Clipping Plane slider (Misc. 2, first row), not Models. See below.
- The setting was restored to 50 and the menus closed. Menu state read empty afterwards.

## Clipping Plane readback (option 0x3e)

Same launch. Config > Misc. 2 first row, Enter, then keys. Models stayed 50 and counter 1 throughout.

| Step | 0x3e |
| --- | --- |
| Fresh | 25 |
| Enter, Left x25 | 0 |
| One more Left | 0 (clamp) |
| Right x1 | 1 |
| Right x24 more | 25 |
| One more Right | 25 (clamp) |

The Clipping Plane value runs 0 to 25 in steps of 1, default 25. Models runs 25 to 50, default 50.
Raw reads: `artifacts/survey-f8a8/w31/readback-clipping.json` (untracked).

## Limits of this result

This establishes the readback tool and the slider-to-limit link. It does not show which actors are counted
or dropped; that waits on a per-model observer and an unobstructed fixture with more than 25 actors
(kuluu-next-vxne.15, kuluu-next-ctw2.3, kuluu-next-vxne.23).
