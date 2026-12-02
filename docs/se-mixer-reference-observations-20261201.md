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
