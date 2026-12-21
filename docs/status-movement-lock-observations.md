# Status movement restrictions

The baseline movement owner derives restrictions from the current status icon set.
It does not cache restrictions after effect removal.

Reference observations used pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` and game `30261102_0`.
The `FFXiMain.dll` SHA256 was `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
The macOS executable SHA256 was `34e15b0104e885b7a808c309722ab278ffaebbda85f20050075d99fd5ff09f36`.
Baseline effective graphics settings matched the launcher configuration, with no replacement textures or automatic addons.
The viewport was 1280×720, with muted audio.

The scenario used West Ronfaure and stationary players without a selected target.
The recorded reference runs used a 2.5-second delay after each effect command.
That delay did not guarantee effect activation in the Kuluu replay.

Apply `!addeffect <id> 1 120`.
Wait for a fresh effect receipt and its published client state.
In the reference, confirm the effect through a new rendered frame.
Receipts must follow the current command and identify the leased actor.
Then hold W for 1.5 seconds.
Abort the trial if its transport disconnects.
Read position before and after each hold.
Hold A and D separately for 1.2 seconds and read heading after each hold.
Remove the effect before the next case.

| Effect | Position under W | Body facing under A and D |
| --- | --- | --- |
| Sleep I (2) | Fixed | Fixed |
| Petrification (7) | Fixed | Fixed |
| Stun (10) | Fixed | Fixed |
| Bind (11) | Fixed | Changes toward the attempted movement direction |
| Sleep II (19) | Moves | Changes with movement |
| Terror (28) | Fixed | Fixed |

The GM fixture for Sleep II (19) remained freely movable in this reference build, despite displaying a sleep icon.
It is excluded from the movement-lock table.
Sleep I retained its position and heading across W, A, and D holds.
Bind changed facing while retaining position.

The fixture used database `pos_x=-432`, `pos_y=-50`, `pos_z=368`.
Database `pos_y` is vertical; the reference control response names that coordinate `z`.
An earlier observation swapped these database coordinates and placed the player outside the world.
Its displacement results are excluded from this specification.

Acceptance requires no displacement while each locking effect persists.
Hard locks must preserve heading exactly; bind must allow facing changes without translation.
Movement must resume after effect removal.
The first paired trial covered W, A, and D in chase mode.

## Compact 2 turns, follow and autorun

The November 20 trial used the same reference pin and game in West Ronfaure.
Kuluu used build `10e78103`, executable SHA256 prefix `dc37993b`, and an isolated Compact 2 preset.
The unrestricted Q/E control turned the body in both clients.
Wait for fresh status publication before holding Q and E for one second each.

| Effect | Reference body heading | Kuluu body heading |
| --- | --- | --- |
| Sleep I, petrification, stun, terror | Fixed | Fixed |
| Bind | Turns in place | Fixed |
| GM fixture 19 | Turns in place | Turns in place |

The camera orbited in both clients for all six effects.
Neither client translated during the Q/E samples.
The trial measures turn admission.

Reference follow retained the target during Sleep I, petrification, stun, and terror.
The follower stayed still and resumed pursuit when the effect cleared.
Bind canceled follow. Fixture 19 permitted pursuit throughout.
Reference autorun cleared on Bind.
Sleep I, petrification, and stun paused travel and preserved autorun, which resumed on removal.
Terror retained the flag during the lock. Terrain made its release sample inconclusive.
Fixture 19 permitted autorun throughout.

The Bead `kuluu-next-f6s0.35.6` records evidence and remaining trials.
Kuluu follow and autorun lack paired effect transitions.

## December 20 mouse, autorun and recovery trial

This trial used the same pin, game, and West Ronfaure fixture at database `pos_x=-432`, `pos_y=-50`, `pos_z=368`.
The layout was Compact 2 during the trial and was restored to Full afterwards.
The trial waited up to 20 seconds for the effect icon to publish in client state.
The icon appeared 2.5 to 7 seconds after the command.
Every effect was confirmed in client state before inputs and removed before the next case.

| Effect | W 1.5 s | Q/E 0.5 s body turn | Arrow and right-drag camera | Autorun while locked | After removal |
| --- | --- | --- | --- | --- | --- |
| None | 7.775 yalms | ±0.90 rad in place | ±0.726 rad, drag -0.505 rad | Moving | Stopped by S |
| Sleep I (2) | Fixed | Fixed | Free | Held, flag kept | Resumed 3.23 yalms |
| Sleep II (19) | 7.632 yalms | ±0.90 rad in place | Free | Moving | Moving |
| Bind (11) | Fixed | ±0.90 rad in place | Free | Flag cleared, held | Stayed fixed, flag clear |
| Petrification (7) | Fixed | Fixed | Free | Held, flag kept | Resumed 3.24 yalms |
| Stun (10) | Fixed | Fixed | Free | Held, flag kept | Resumed 3.25 yalms |
| Terror (28) | Fixed | Fixed | Free | Held, flag kept | Resumed 3.24 yalms |

Arrow keys orbited the camera 0.726 rad per 400 ms under every effect.
A right-button drag of 120 pixels orbited the camera -0.48 to -0.53 rad under every effect.
Right drag never turned the body or moved the player, even without an effect.
Left-drag mouse walking was not admitted by synthetic or real pointer events in this launch.
Body turn by mouse walking under these effects remains unobserved.
The flat fixture also closed the inconclusive terror autorun release sample.

Evidence lives in `build/implement-846d-w8/effects/matrix.json` under actor `implement-846d-w8`.
Follow evidence is the same-pin artifact `artifacts/status-input-c79a`.
First-person, lock-on, gamepad, forced movement, and natural application still need observation.
