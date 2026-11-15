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
These observations cover W, A, and D in chase mode.
First-person, lock-on, Q/E, mouse, gamepad, follow, autorun termination, and forced movement remain unqualified.
Natural spell applications were not observed.
