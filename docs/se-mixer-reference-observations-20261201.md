# Reference sound-effect mixer law

Observable specification for Bead kuluu-next-zm81.23. Recorded 2026-12-01 by implement-9367-wh from static research and the zm81.6 paired audio trial log. Kuluu implements it in `kuluu-render/src/audio/se_mixer.rs` from this text, not from recomp output.

REFERENCE SPEC (implement-9367-wh, 2026-12-01, static research, no client launch)
Evidence: November baseline FFXiMain.retail.dll sha256 d809ebe3... (matches 
reference/baseline.json), recomp build/reference-november/generated/all; reference pin 4cb22de1; 
game 30261102_0. Trial log artifacts/zm81.6-paired-audio/ref/client.log (baseline profile, 
FFXI_SOUND_LOG=1, silent sink). Behaviour is described below; no recomp text is copied. Tables are 
data constants recorded as interoperability contracts (provenance: DLL .rdata, November VA 
0x10389ab8 volume table, 0x103899b8 pan-law table; identical in the October build).

Q1 base gain source. Answer: neither a per-file header field nor random. Each SE request carries a 
7-bit volume index V (0..127). For scheduler/actor-attached cues (level-up included) the caller 
base is 127, then a camera-distance term and the SE slider scale it. Confidence high for the 
formula, medium-high that the trial spread is the camera pose. The spread across trials is 
deterministic: the listener is the camera eye, not the player. The ±1 oscillation (-809/-823, 
-350/-357) is bone motion moving the distance. The SPW header byte 0x28 is used as a volume only on 
an internal path; with header byte 0x29 bit 0x80 it is a voice-steal priority instead (Kuluu 
ffxi-audio/src/header.rs ignores both; not needed for this cue path).

Q2 slider curve. Answer: a 128-entry table, not linear-amplitude and not raw SetVolume. Confidence 
high: every one of 15 observed play/update levels in the trial log maps exactly onto one table 
entry.
 - Slider: config id 9 (Sound Effects Volume) sets s = slider/100 (0 gives 0). Music (config id 10) 
is separate: music driver volume = slider/100 x 127.
 - Index: V = trunc( trunc(base x D x B) x s ), clamped 0..127. base 127 for attached cues.
 - D (distance term): d = |camera eye - source| with the vertical delta weighted x3 for attached 
sources (mode 1 keeps y; mode 2 drops y). Defaults near = 3, far = 30 yalms when the op gives 0. d 
<= near: D = 1. near < d <= far: D = 1 - (d-near)/(far-near). d > far: D = 0 (or minimum index 1 
when the "keep audible" flag is set). d < 0.1: no attenuation.
 - B (behind factor): 0.65 when the source is behind the camera (view-space depth > 0.1), else 1. 
Truncate after multiplying.
 - Gain: with T = volume table and Pc = pan-law value (centre Pc = 3974): y = trunc(T[V] x Pc / 
4096); hundredths h = trunc(y x 10000 / 4096) - 10000. Output amplitude = 10^(h/2000) (DirectSound 
convention, host runtime/portable/dsound.c:88-96). V = 0 gives h = -10000 (silent).
 - T (index 0..127): 
0,2340,2511,2633,2727,2804,2869,2925,2975,3019,3060,3096,3130,3161,3191,3218,3243,3268,3290,3312,333
3,3352,3371,3389,3406,3423,3439,3454,3469,3483,3497,3510,3523,3536,3548,3560,3572,3583,3594,3605,361
5,3625,3635,3645,3654,3664,3673,3682,3690,3699,3707,3715,3723,3731,3739,3747,3754,3761,3769,3776,378
3,3790,3796,3803,3809,3816,3822,3829,3835,3841,3847,3853,3858,3864,3870,3875,3881,3886,3892,3897,390
2,3908,3913,3918,3923,3928,3933,3937,3942,3947,3951,3956,3961,3965,3970,3974,3978,3983,3987,3991,399
6,4000,4004,4008,4012,4016,4020,4024,4028,4032,4035,4039,4043,4047,4050,4054,4058,4061,4065,4068,407
2,4075,4079,4082,4085,4089,4092,4096. Units: 4096 = 0 dB, linear in dB, 0 = -100 dB. Shape is close 
to 23.75 x log10((V+1)/128) dB.
 - P (pan-law, index 0..63): 
4096,4094,4092,4090,4088,4086,4084,4082,4081,4079,4077,4075,4073,4071,4069,4067,4065,4063,4061,4059,
4057,4055,4053,4051,4050,4048,4046,4044,4042,4040,4038,4036,4034,4032,4030,4028,4026,4024,4022,4020,
4019,4017,4015,4013,4011,4009,4007,4005,4003,4001,3999,3997,3995,3993,3991,3989,3988,3986,3984,3982,
3980,3978,3976,3974. Index i = p for p < 64, else 127 - p (p = pan byte).
 - Observed index fit (log line: hundredths -> V): 1206: -367->119, -547->99; 13465: -298->127, 
-350->121; 17249: -308->126, -367->119; 4694 steady -835->74, -1011->62; 7378 steady -760->80, 
-809->76, -823->75.
 - First-frame quirk: the voice start applies s a second time for the first update only (about 
20-30 ms). Lowered slider (s = 0.63 from vol-c.png): start levels 46, 50, 39, 47 = trunc(0.63 x 74, 
80, 62, 76) exactly (log 4694, 7378). At slider max s = 1 hides it.

Q3 pan for self-sited cues. Answer: always 0. Confidence high (2300 pan=0 lines; all level-up lines 
pan 0). Pan byte p = 64 + clamp(Q x viewX / max(|viewZ|,1) / 512, -1, 1) x 64, clamped 0..127 (Q = 
render-context projection scale, unresolved). The camera looks at the player, so viewX ~ 0 and p is 
63 or 64. Both map to pan 0 and P index 63. Off-centre sources: p > 64 gives pan = trunc((p-64) x 
10000/63); p < 63 gives pan = -trunc((63-p) x 10000/63). Log nonzero pans are all multiples of 
10000/63 (1587, 6825, -7619, ±10000). Host mixer: pan > 0 scales left by 10^(-pan/2000); pan < 0 
scales right by 10^(pan/2000).

Per-frame update: attached SE objects recompute D, B, and p each frame and resend volume only when 
V changes, pan only when p changes.

UNIT TESTS IMPLIED
 1. h(V=127, p=64) = -298; h(126) = -308; h(121) = -350; h(120) = -357; h(119) = -367; h(99) = -547.
 2. h(74) = -835; h(80) = -760; h(62) = -1011; h(76) = -809; h(75) = -823; h(46) = -1302; h(39) = 
-1463.
 3. h(0) = -10000 (silent); h(1) = -4459.
 4. p = 63 and p = 64 give pan 0 and the same h. p = 127 -> +10000; p = 0 -> -10000; p = 65 -> 
+158; p = 62 -> -158.
 5. Slider: s = 0.63 with steady index 74 -> first-frame index 46 (only if the quirk is kept).
 6. Behind camera: base 127 at d <= near -> 82.
 7. Distance (near 3, far 30): d = 3 -> 127; d = 16.5 -> 63; d = 30 -> 0 (just inside: trunc > 0); 
d = 30.01 -> 0, or 1 with keep-audible flag. Vertical delta of 1 counts as 3.
 8. Slider 0 -> V = 0 -> silent. Slider 100 with V 127 -> -298 (not 0 dB: the centre pan law costs 
0.29 dB).
 9. Self-sited cue (source at player, camera behind the player looking at it) -> pan 0.
10. Level-up still requests se012094 then se000007, same ids and order.

DIFFERENCES FROM KULUU (kuluu-render/src/audio.rs:672-1000)
 - No 128-entry index curve and centre pan law; gain is master x effects linear: needs-fix.
 - Listener is the player (sfx_listener_pos), reference uses the camera eye: needs-fix (or record 
an explicit intentional decision).
 - No 0.65 behind-camera factor: needs-fix.
 - No pan: needs-fix.
 - Near/far ramp 3/30 with x3 vertical weight already matches in shape: keep; check it feeds V 
before the table.
 - First-frame double slider application: undecided (candidate intentional/reference-defect if 
omitted).

LIVE TRIAL STILL USEFUL (not blocking the formula)
 A. Reference SE-slider sweep at a fixed camera pose: play the level-up cue (or another attached 
self-sited cue such as a /emote or job ability SE) at Sound Effects Volume 0, 25, 50, 63, 75, 100. 
Repeat with the camera zoomed fully in and fully out. Expect steady V = trunc(trunc(127 x D) x s) 
and the 0.63-style first-frame dip. Confirms s = slider/100 and the camera-distance term.
 B. Optional: one off-centre emitter (NPC or other player SE with the camera turned 45 and 90 
degrees) to fix Q, the pan scale.
Unresolved: Q; near/far values carried by the level-up scheduler ops; exact camera eye field 
(render context camera object, position fields).

## Pan scale

Static research, 2026-12-01, implement-9367-wm. No client launch. Same evidence identity as above: November `FFXiMain.dll` recomp (`build/reference-november/generated/all`, constants from `FFXiMain.unpacked.dll`), reference pin 4cb22de, game 30261102_0. Addresses are guest virtual addresses in that build. Behaviour is described; no recomp text is copied. Projection facts reuse `docs/reference-camera-focal-research-20261201.md`.

Placement routine `0x10036c70` computes the volume index and the pan byte for one SE request.

- Q is the camera focal length: float `cam[+0x2F4]` of the render-context object (global `0x10457aac`), read by `0x100152c0`.
  - The same field sets the projection: vertical FOV = `2 * atan(192 / Q)`. So Q = `192 / tan(vfov / 2)`.
  - Default Q = 350.0 (vertical FOV 57.50°). Third-person zoom moves it in 242..900 and saves it in config slot `0x49`. The first-person focal is 280.0.
  - Q does not depend on the window size or the aspect ratio. At the 1280x720 baseline window it is still 350 unless a saved zoom applies.
- Divisor W: the request gives a scale s_p. W = 512 when s_p = 0, else W = 512 x s_p. All scheduler and actor SE paths (level-up included) give s_p = 0, so W = 512. One caller at `0x1025440f` gives s_p = 512, so its cues stay centred.
- Base pan b: a float on the request. Every observed caller gives b = 64.0.
- View position: the source point goes through the D3D view matrix (`cam[+0x94]`, the matrix the game sets as `D3DTS_VIEW`). The projection is right-handed (`0x102d99f6` writes `_34 = -1`): visible points have viewZ < 0.
- Formula, in this order:
  1. z' = max(|viewZ|, 1).
  2. f = Q x viewX / z' / W, clamped to -1..1.
  3. p = b + f x b, as a float, clamped to 0.0..127.0.
  4. The pan byte is p truncated toward zero (`0x1031326c` sets the x87 rounding mode to chop). Because p >= 0, this equals floor(p). Rounding applies to the sum, not to the offset.
- When the camera-to-source distance is below 0.1, the routine returns before the pan step. p stays at b (64).
- Sign: +viewX is the right of the screen (the right-handed projection keeps the x sign; the viewport maps +NDC x to the right). p > 64 gives a positive host pan, which attenuates the left ear. So a source on the right of the screen sounds on the right.

Relation to the normalized screen x (NDC x, -1 at the left edge, +1 at the right edge):

- f = Q x viewX / (z' x 512) = 0.375 x viewX / (z' x tan(vfov / 2)). It uses the vertical half-angle, not the horizontal one.
- NDC x = viewX / (z' x tan(hfov / 2)), and tan(hfov / 2) = aspect x tan(vfov / 2). So f = 0.375 x aspect x NDC x.
- The substitution f = NDC x is therefore not exact. The factor is 0.375 x aspect: 0.667 at a 16:9 projection aspect, 0.5 at 4:3.
- The reference projection aspect is `1 / (cam[+0x2F0] x cam[+0x2E8])`. `cam[+0x2F0]` = h / (0.75 w). `cam[+0x2E8]` = 0.791, set once at construction (`0x1001086b`). At 1280x720 the reference aspect is about 1.686, so f = 0.632 x NDC x there. A source at the reference screen edge gets p = 104 (right) or 23 (left). Confidence medium for the 0.791 term; it does not affect the formula.

Kuluu formula (exact, aspect-independent):

- Q = 192 / tan(vfov / 2), with vfov the live Kuluu vertical FOV (Bevy `PerspectiveProjection::fov`). At Kuluu's default 57.50° this gives Q = 350.
- f = clamp(Q x viewX / (max(|viewZ|, 1) x 512), -1, 1). Equivalent: f = clamp(0.375 x viewX / (max(|viewZ|, 1) x tan(vfov / 2)), -1, 1).
- p = trunc(clamp(64 + 64 x f, 0, 127)).
- Test values (Q = 350): viewX 1, viewZ -10 gives f = 0.0684, p = 68 (pan +634). viewX -0.1, viewZ -10 gives f = -0.00684, p = 63 (pan 0). viewX -1, viewZ -2 gives f = -0.342, p = 42 (pan -3333). viewX 10, viewZ -1 gives p = 127. viewX -10, viewZ -1 gives p = 0. A source at a 16:9 screen edge gives f = 0.667, p = 106.

Difference from Kuluu (`se_mixer::pan_byte`, `SfxCameraEar::place`): Kuluu uses the horizontal half-angle (f = NDC x, 1.5x too wide at 16:9) and truncates the offset before adding 64 (negative offsets land one byte high). Reason class: needs-fix. The fallback lens in `SfxCameraEar::new` (60° vertical) should use Kuluu's default FOV (Q = 350).

## Player-only scheduler sounds

The November dispatch table at `0x1005dc1c` selects the target-sound handler for opcode `0x0B`.
Opcode `0x4A` tests whether the routine target is the locally controlled player, then joins the same handler.
An eligible cue uses the target's world position and the stage's near and far distances.
The handlers converge at `0x1005b61c` and submit the placed sound at `0x1005b7bd`.

In game `30261102_0`, the level-up routine in `ROM/13/35.DAT` uses opcode `0x4A` for SEP `0007`.
The stage has zero near and far distances, which selects the placement defaults.
The other cue uses generator `g0s0` and SEP `2094` (SE 12094), with zero near distance and a 60-yalm far distance.
At maximum effects volume, the reference played this cue at −367 and −350 hundredths of a decibel in two camera poses.
Both poses produced centred pan. See [the paired level-up observations](zm81.6-paired-audio-observations-20261201.json).

The earlier Kuluu classification followed `research/xim`, `EffectRoutineParser.kt`, `parseSection2` (PlayerOnly and Global).
The November executable establishes placement and local-player eligibility for the PlayerOnly case.

### Kuluu level-up check

The Kuluu executable SHA-256 was `a414ac18839d536eabefe7b3c8fbe41410cf84e14ee5f5d5c9091bfa8010ac0e`.
It used the player-only routing change over `15cecc52`, November game data, baseline menus, Minimum graphics at 30 FPS, and master volume 0.01.
Surveyfoun stood in Southern San d'Oria. Each trial changed to MNK10 and granted 2,000 experience points.
The table shows requested mixer levels in hundredths of a decibel before master scaling.
Each row contained one SE 12094 followed by one SE 7. Both cues had centred pan throughout.

| Effects volume | Chase yaw (radians) | SE 12094 | SE 7 |
| --- | ---: | ---: | ---: |
| 100% | −4.688 | −367 | −435 |
| 100% | −4.688, repeat | −408 | −528 |
| 100% | −3.068 | −315 | −325 |
| 63% | −4.688 | −782 | −809 |
| 63% | −3.068 | −782 | −782 |

The volume store confirmed the 63% setting. The two pan bytes, 63 and 64, both represent centre.
The reference started these cues between −1463 and −1221 at lowered volume.
The first changes on their playing buffers followed 18, 19, 27 and 30 milliseconds later.
They reached −1011, −835, −809 and −760 across the four buffers.
Kuluu's lowered-volume requests lacked that initial attenuation.
The two runs share chase-yaw scenarios but lack identical camera-eye and source coordinates.

## Voice limit

Static research, 2026-12-08, survey-131d-w357, for Bead kuluu-next-f6s0.67.22. No client was launched.
Evidence: November `FFXiMain.dll` recomp (`build/reference-november/generated/all`) and its unpacked image, reference pin 4cb22de, game 30261102_0.
Addresses are guest virtual addresses in that build. The text describes behaviour; it copies no recomp text.

The start routine `0x10038330` is the only caller of the voice start `0x10247660`. Its two callers are the wrapper `0x10036f50` (three call sites) and `0x100382c0`.
Before each start it applies this test:

1. Limit L = the word at `0x10457c44`.
2. If the event-state predicate `0x10087060` is true and the 0xD9 flag byte `0x10464ad4` is nonzero, L = 20.
3. Busy count B = the number of slots in the voice pool with a nonzero word at +0x3C. The pool pointer is at `0x1066a280`. It holds 20 slots of 0xF4 bytes.
4. If B >= L, the start is refused and the routine returns -1. No older voice is stopped. Otherwise the voice starts.

- The word at `0x10457c44` is config entry 0x1D, which is registry value `0029`. The table at `0x103518cc` maps that entry to the word.
  The config defaults routine `0x100178b0` sets it to 12. The reference host also writes `"0029"` = 12 (`reference/xi-on-anything/ffxi.reg`, `host/signin.c`).
  So the unraised cap in the baseline profile is 12 busy voices.
- The raised limit 20 equals the pool size. While it applies, only a full pool refuses a start.
- The 0xD9 handler stores 1 for operand 0 and 0 for any other operand. So `d9 00` raises and `d9 01` restores.
- The predicate `0x10087060` has 10 other call sites. It is true when the byte `0x10488ff8` is set. It can also be true when the word `0x1048712a` is nonzero and some local-player status bits are set.
  Its meaning is not resolved. A flag left at 1 after an event raises the limit only while this predicate is true.
- It is not known whether music streams hold pool slots. A refused start creates no buffer, so the `FFXI_SOUND_LOG` log has no record of it.
- `scripts/reference_readback.py --se-concurrency` reads the flag, the cap word and the busy count. With `--samples N --interval S` it repeats the reading and reports `peak_busy`.

Every one of the 18 events that hold `d9 01` (survey-131d-w245 sweep) runs both the raise and the restore on every path that ends the event.
The control-flow check is from survey-131d-w357 and is static only.
