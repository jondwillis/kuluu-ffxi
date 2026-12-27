# Controller vibration

Static chart, game 30261102_0 (`build/reference-november` translation). No trial.

## Effect vibration sources and level

Question: which events start a controller vibration, at what level, and what stops it?

Sources. Only three code paths add to the vibration input of the pad object (pointer at 0x10456dd0):

1. Effect generator command 0x5F (generator interpreter 0x1004a980, case at 0x1004c0d9). This is the only source found for battle effects.
2. The call-sound pulse (0x100381d0), for chat call sounds.
3. A timed track (0x102542f0, reached through 0x10252b30 from the boot path 0x10011a00), read as the opening movie player.

The routine interpreter 0x10057fb0 writes no vibration input, and no packet handler writes it directly.
So a skillchain vibrates the pad only if an effect that it plays holds a generator with command 0x5F.
No path to the motors reads the skillchain kind, the damage, or the target.

Command 0x5F:

- Parameters: near distance, far distance, and in the four-word form a camera-shake scale. A curve channel is named in the command word.
- Skipped when bit 17 of config value 0x92 is set. An exemption state (0x10087070) ignores that bit.
- Distance runs from the effect position to the camera position. At or below near the factor is 1. Above far nothing is added.
- Between them the factor falls linearly. No actor identity or target check was found.
- Added amount = curve value x channel gain x distance factor x 255, never below 0. Live particles sum.
- The curve gives any fade. No other fade exists.
- A nonzero shake scale also shakes the camera by amount x scale.
- Many effect files of the pinned game hold such generators, often named `vib0` and `vib1`.

Motor output (0x10007ae0, XInput path at 0x10007cd0):

- Gate: `padmode000` field 2 (force feedback). Field 6 selects XInput.
- Each frame: value = effect sum plus one tenth of a second sum that has no writer; the sums then reset.
- Value x 2; below 10 becomes 0; above 256 becomes 256.
- The motors are written when a 5-tick hold expires, from that frame's value only. Other frames are discarded.
- Both motors get value x 10000 / 256 x 4, so the highest level is 40000 of 65535.
- The DirectInput path uses a force-feedback effect instead. The reference host ignores it (`runtime/portable/dinput.c`).

Ending: the next write with value 0 stops the motors. A sent nonzero speed holds until another write (`runtime/portable/input.c`).
No separate stop for zone change, focus loss or death was found.

Read: the addresses above; curve evaluation at 0x1004e530; gate parsing at 0x10005490.

Unknowns:

- The menu row that sets config 0x92 bit 17. It was not followed in this chart.
- The state that 0x10087070 reports.
- How often command 0x5F runs for one particle. Per frame is inferred.
- The content of the timed track at 0x102542f0.

## Skillchain vibration

Question: what starts a vibration when a skillchain lands on the fought monster, and how strong and long is it?

Start:

- Routine command 0x80 (interpreter 0x10057fb0, case at 0x1005baa0) calls 0x100a8e30, the add-effect stage.
- It reads the add-effect kind of the action result and indexes the word table at 0x1035CC3C.
- The file id is 0xAF0 plus that word. Kinds 0 and 17 up, or a zero word, play nothing. It runs routine `main`.
- That routine starts a generator with command 0x5F. All sixteen skillchain files hold one (kind 12 holds two).
- So the vibration starts with the generator stage of the effect, not with the packet itself.

Level, from the generator data:

- Kinds 1 to 14: near 2, far 10. The base value (channel gain) is 1.0 when the effect's target is the local player.
- Otherwise it is 0.4 (kinds 1, 2) or 0.3 (kinds 3 to 14). The caster does not count. A fought monster gets 0.4 or 0.3.
- At full curve and at or inside 2 yalms from the camera: 31872 (gain 0.4) or 23748 (gain 0.3) of 65535 on both motors.
- Kind 15: near 1, far 10, gain 1.0 with a local caster or target, else 0.1 (7812 at full curve).
- Kind 16: near 1, far 10, gain 1.0 always (40000 at its curve peak).
- Base value rule: initializer command 0x82 (0x1004e8d0, case at 0x10050cd2) calls 0x1003c7d0.
  Flag bit 1 ignores the caster, bit 2 ignores the target, bit 0 swaps the two branches.
- The level follows the curve times the distance factor, so beyond 10 yalms from the camera there is none.

Duration and fade: the particle life in ticks, and a keyframe curve over that life (value at progress 0 to 1).

| Kind | File id | Life (ticks) | Curve shape |
| --- | --- | --- | --- |
| 1 Light | 3279 | 60 | rise, hold 1.0, step to 0.7, fade to 0 |
| 2 Darkness | 3280 | 190 | low 0.26, gap, then 1.0 near 0.63, fade |
| 3 to 6 | 3275 to 3278 | 90, 60, 70, 160 | per file; each ends at 0 |
| 7 to 11 | 3267, 3269, 3274, 3271, 3272 | 110, 120, 100, 100, 90 | per file; each ends at 0 |
| 12 Scission | 3273 | 24, and 60 for the second | hold 1.0, fade |
| 13 Detonation | 3270 | 60 | 1.0 to 0.18, 0.7 at 0.24, 0.66 at 0.42, linear to 0 |
| 14 Impaction | 3268 | 50 | 1.0 to 0.16, 0.72 at 0.24, linear to 0 |
| 15, 16 | 3813, 3814 | 160, 280 | many peaks; ends at 0 |

At 60 ticks a second (inferred), Detonation lasts about 1 s.

Read: the addresses above; the files of the pinned game (generators `vb00`, `vb01`, `vib1` and their keyframe chunks).

Unknowns:

- The time of the generator stage inside each file's `main` routine, so the onset delay after the add-effect stage.
- Which command of the weapon skill routine carries 0x80, and when it runs.
- That vtable slot 0x304 means the local player, and that the add-effect actor pair is caster and monster.
- That the word at +0x20 of the read record is the s2c 0x028 add-effect kind. The table order supports it.
- The number of particles that each generator emits; overlapping particles would sum.
