# Garuda-skeleton death: the `dead` routine runs a spell effect

Bead: `kuluu-next-s99b`. Actor: `survey-67d9-r8`. Game `30261102_0`. Recorded 2026-12-06.
Method: static DAT reading with `ffxi-dat` (`Scheduler::parse`, a scratch dump tool outside the repository), the recomp generated C of the pinned reference as evidence only, and re-reading the existing p123 captures frame by frame.

## Model DATs

| Model id | File id | Path | SHA-256 prefix | `dead` routine |
| --- | --- | --- | --- | --- |
| 796 (Pavan, the observed mob) | 2096 | `ROM/119/61.DAT` | `8cadd4bad995b106` | identical bytes |
| 21 (garuda skeleton) | 1321 | `ROM/97/71.DAT` | `d6e0e8247d8d3dd8` | identical bytes |

Kuluu resolved the Pavan as `modelid=796 dat_id=2096` (`build/survey-67d9-p123/kul.log`, line 1166).
The two DATs carry the same `garu` directory; 2096 adds only `bgbg` (Motion `bg0?`). Model 796 does not change the death behaviour.

## The `dead` routine

`garu/dead` has three stages: the start marker, opcode `0x19` (SpellEffect) with spell animation index 613 (`0x265`), and the end marker.
It has no Motion stage. The model has no `ded?` or `cor?` clip at all (its MO2 set is `idl0 btl0 wlk0 run0 at?0 ma?0 dbm1 dbi0 dfi0 dfm1 gud0 bg00 atm1`).
`garu/sdep` has the same three stages, so death and avatar departure share one effect.
Index 613 plus the spell file-table offset 2800 gives effect file 3413, `ROM/97/110.DAT` (SHA-256 prefix `b644a33bb9fe9d86`), directory `gal_`.

`garu/corp` and `garu/scop` play `gud?` for 2 frames, then opcode `0x29` fades the actor to RGBA (128,128,128,0). A garuda that loads already dead is invisible at once.

## Effect 3413 `main` timeline

Frames are 60 per second. "Frame" is the frame on which the stage fires.

| Frame | s | Opcode | Effect |
| --- | --- | --- | --- |
| 0 | 0.00 | 0x07, 0x2E, 0x59 | Animation and movement locks for 270 frames (4.5 s) |
| 0 | 0.00 | 0x29 | Caster colour to (128,128,128,128), instant (fully opaque) |
| 0 | 0.00 | 0x05 | Motion `gh00` from the effect DAT, 50 frames, transition in 7 half-frames: wings spread, body rears (the "tilt") |
| 28 | 0.47 | 0x0A | Caster sound SEP `2002` |
| 37 | 0.62 | 0x03 | Subroutine `sub0`: particle `in00` at 37 for 70 frames (mesh D3M `ln  `, the light column); particle `ds00` at 46 for 81 frames |
| 44 | 0.73 | 0x46 | Caster colour interpolation, mode 1, to (128,128,128,25) over 35 frames |
| 44 | 0.73 | 0x40 | Caster object built from resource `un  ` (an Img in the effect DAT) for 84 frames |
| 44 | 0.73 | 0x43 | Caster scalar interpolation to 0.6 over 84 frames |
| 50 | 0.83 | 0x05 | Motion `gh10` from the effect DAT, 107 frames: the body curls into a ball |
| 88 | 1.47 | 0x29 | Caster colour to (128,128,128,0) over 51 frames: the body is invisible at frame 139 (2.32 s) |
| 97 | 1.62 | 0x02 | Particle `kn00` for 46 frames (mesh D3M `kn  `) |
| 102 | 1.70 | 0x46 | Mode-1 colour to (128,128,128,0) over 26 frames |
| 168 | 2.80 | 0x43, 0x46 | Scalar to 0.0 over 4 frames; mode-1 colour to alpha 0 over 5 frames |
| 276 | 4.60 | 0x00 | Routine end |

## Opcode contracts from the recomp (interoperability notes)

The stage dispatcher at `0x10057fd8` indexes the jump table at `0x1005dc1c` by opcode minus 2.

- `0x29` (`0x1005bd1c`) and `0x2A` (`0x1005bd7a`) build a 0x88-byte colour interpolation task (constructor `0x1005f6c0`) on the caster or target, mode arguments (0,0).
- `0x46` (`0x1005b22b`) and `0x47` (`0x1005b2a4`) build the same task on the caster or target, mode arguments (1,0). They first require the actor to be of the class at `0x10331ebc`. Which colour channel mode 1 drives is not established.
- `0x42`/`0x43` (`0x1005bb38`) and `0x44`/`0x45` (`0x1005bb84`) build a 0x88-byte task on the caster or target, after the same class test. A flag records whether the opcode is `0x43` or `0x45`. The payload is a float (0.6, then 0.0). The quantity it drives is not established.
- `0x40` (`0x1005bc51`) and `0x41` (`0x1005bc43`) resolve the stage id (`un  `) as a resource of class 0xA and build an object of type 0x48 on the caster or target.

## Reference timeline (captures)

Source: `build/survey-67d9-p123/garuda/death` (about 12 fps) and `garuda2/death` (about 5 fps), reference window, frame `t_wall` minus the Kuluu-logged `hpp=0` receipt on the same host (12:00:46.670 and 12:01:51.252 UTC).

| Event | Run 1 | Run 2 | Predicted from `main` |
| --- | --- | --- | --- |
| Idle hover | to -0.04 s | to -0.14 s | — |
| Wings spread, body rears (`gh00`) | +0.48 s | +0.27 to +0.67 s | 0.00 s + start latency |
| Body curled (`gh10`) | +0.99 s | +0.91 s | 0.83 s |
| Light column visible | +1.25 to +2.51 s | +1.27 to +2.49 s | particles 0.62 to 2.4 s |
| Body invisible | by +2.75 s | by +2.89 s | 2.32 s + start latency |
| Nameplate gone (entity removed) | after capture end | between +16.73 and +18.36 s | not routine-driven |

Start latency from packet receipt to routine start is about 0.1 to 0.4 s at these frame rates.
The body stays invisible after the routine ends at 4.6 s. The entity (its nameplate) stays until about 17 to 18 s, as in Kuluu, where the nameplate is gone between +16.67 and +18.29 s.

## Kuluu at the same captures

Kuluu holds the idle hover pose with no motion, no light column and no fade until about +15 s; the body is gone by +16.7 s (`BaselineCorpseFadePlugin` hold and Departure fade).
Kuluu does start effect 3413 `main` on the death. At an earlier death of the same mob in the same process, `kul.log` (11:24:42.383 UTC) reports opcodes 0x46, 0x40 and 0x43 of that routine as unhandled, 0.15 s after `hpp=0`. The warning is printed once per process, so the later runs do not repeat it.
Kuluu has no generic consumer for opcode `0x29`; only `mount_departure.rs` reads it.
