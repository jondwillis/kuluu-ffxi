# Actor colour stages: RGB tint of the body

Bead: `kuluu-next-fk50.112`. Actor: `implement-846d-r58`. Recorded 2026-12-21 on host MacBookPro.
Method: static research. Reference pin `reference/xi-on-anything` 4cb22de, game `30261102_0`,
executable `FFXiMain.retail.dll` sha256 `d809ebe3...`, read through the recomp's unpacked image.
Addresses are for the research record only. The recomp C was read as evidence; none is copied here.
Frames are 60 per second. A stage fires at the sum of its own delay and the delays of the stages before it.

## Rule

Opcodes `0x29` (caster) and `0x2A` (target) drive the actor colour, as `docs/synmob-dead-routine-fade-research-20261211.md` records.
That record and Kuluu use only the alpha byte. The RGB bytes also change the drawn body:

- The 4-byte payload is in R, G, B, A byte order. 0x80 is neutral in every channel.
- The colour task (constructor `0x1005f6c0`, update `0x1005f820`) moves each byte linearly from the current colour to the payload.
  It truncates to an integer each frame. 0 frames sets the colour at once.
- A new colour task on the same actor removes the older one. The new task starts from the colour the actor has now.
- The task stores the colour on the actor (`+0x660`, setter `0x100a4830`, getter `0x100a4840`).
- The task outlives its routine. It does not end on status loss. Only a later colour stage changes the colour.
- The skeleton draw (`0x1002b6e0`, called from the actor draw at `0x100ccdc1` and `0x100ccdf5`) gets the colour (RGB from `+0x660`, alpha from the actor fade).
  It writes the material ambient as `(R, G, B, A) / 128`, then sets the material (D3D8 `SetMaterial`).
  The material diffuse stays at the template value 0.5 per channel. Specular and emissive are 0.
- So the RGB bytes scale only the ambient term of the body lighting. 0x80 gives the unscaled ambient; 0xF0 gives 1.875 times.
- The same colour task class with its mode byte set drives the overlay colour of `0x46` (actor `+0x74c`).
  See `docs/level-up-presentation-reference-observations-20261207.md`, Body glow.

The install has 489 hued colour stages (R, G and B not all equal) in 316 DAT files, and many grey ones that darken or brighten.
Examples: target tints in `ROM/307/84.DAT` `tgt1` (`26 58 80 80`), caster tints in `ROM9/3/77.DAT` `cstc` (`9b 76 3a 80`).

## Bomb Berserk (mob skill 510)

LSB `mob_skills` row 510 gives animation 254. File id 254 + 0xF3C = 4154, which the tables resolve to `ROM/14/98.DAT` (sha256 prefix `dabc58476fb84ee6`).
Its `main` routine runs on the 0x028 category 11 (mob skill finish) action. The target is the bomb itself.
The colour stages in `main`:

| Frame | s | Stage |
| --- | --- | --- |
| 90 | 1.50 | `0x2A` target colour to `F0 80 80 80` (R 240) over 52 frames |
| 142 | 2.37 | colour reaches R 240, G 128, B 128, A 128 and holds |
| 252 | 4.20 | `0x2A` target colour to `80 80 80 80` over 42 frames |
| 294 | 4.90 | colour neutral again |

Other stages of `main`, for timing context: motions at 24 and 50, sound `3025` at 48, particle generators from 72 (`ln00`, `gu01`, `gu00`) to 235 (`kp00`), idle transition at 236, subroutine `mdam` at 288.
The routine has no `0x46`, `0x54` or `0x42`/`0x43` stage. The overlay texture path is not used.

Corroboration: the 10 fps paired clip (`docs/lock-bundle-obdg2-paired-observations-20261204-w14.json`, family bomb, action) shows an orange glow from about 1.5 s for about 4 s.

## Uncertainty

- The visible strength depends on the scene ambient light and the light ambient terms. Those were not read live.
- The interval between the 0x028 arrival and the routine's frame 0 was not measured here.
