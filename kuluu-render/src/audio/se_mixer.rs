//! Reference sound-effect mixer law: a 7-bit volume index, a dB curve, and a pan law.
//!
//! Specification: docs/se-mixer-reference-observations-20261201.md, from static research of
//! the November baseline executable checked against a paired audio trial log. Every SE request reduces
//! to a volume index `V` (0..=127) and a pan byte `p` (0..=127). The driver turns `V` into
//! hundredths of a decibel through a logarithmic curve and a pan-law attenuation, then pans
//! by attenuating one ear.
//!
//! The two curves are computed from closed forms that reproduce the recorded 128-entry
//! volume table and 64-entry pan-law table exactly (see the tests).

/// Driver full scale: a curve value of 4096 is 0 dB.
const UNITY: i32 = 4096;

/// Reference silence floor, in hundredths of a decibel.
pub const SILENT_HUNDREDTHS: i32 = -10_000;

/// Volume index of a full-scale request, the base for actor-attached cues.
pub const FULL_INDEX: u8 = 127;

/// Pan byte of a centred source. Bytes 63 and 64 both map to pan 0.
pub const CENTRE_PAN: u8 = 64;

/// Gain factor for a source behind the camera, applied before truncation to an index.
pub const BEHIND_CAMERA_FACTOR: f32 = 0.65;

/// View-space depth past which a source counts as behind the camera.
pub const BEHIND_CAMERA_DEPTH: f32 = 0.1;

/// Volume curve: 0 dB at index 127, falling logarithmically to the floor at index 0.
pub fn volume_curve(index: u8) -> i32 {
    let index = index.min(FULL_INDEX);
    if index == 0 {
        return 0;
    }
    let octaves = f64::from(u32::from(index) + 1).ln() / 128f64.ln();
    (2048.0 * (1.0 + octaves)).floor() as i32
}

/// Pan-law attenuation for a pan byte; the centre costs about 0.29 dB.
pub fn pan_law(pan: u8) -> i32 {
    let pan = pan.min(127);
    let side = if pan < 64 { pan } else { 127 - pan };
    (f64::from(UNITY) - 122.0 * f64::from(side) / 63.0).round() as i32
}

/// Level of a request in hundredths of a decibel, before the pan itself.
pub fn level_hundredths(index: u8, pan: u8) -> i32 {
    let scaled = volume_curve(index) * pan_law(pan) / UNITY;
    scaled * 10_000 / UNITY + SILENT_HUNDREDTHS
}

/// Pan in hundredths of a decibel: positive pans right by attenuating the left ear.
pub fn pan_hundredths(pan: u8) -> i32 {
    let pan = i32::from(pan.min(127));
    if pan > 64 {
        (pan - 64) * 10_000 / 63
    } else if pan < 63 {
        -((63 - pan) * 10_000 / 63)
    } else {
        0
    }
}

/// Linear amplitude of a level in hundredths of a decibel.
pub fn amplitude(hundredths: i32) -> f32 {
    if hundredths <= SILENT_HUNDREDTHS {
        return 0.0;
    }
    10f32.powf(hundredths as f32 / 2000.0)
}

/// Per-ear linear gains `[left, right]` for a pan byte, excluding the level itself.
pub fn ear_gains(pan: u8) -> [f32; 2] {
    // The host mixer has no silence floor for pan: a full pan leaves the far ear at -100 dB.
    let ear = |hundredths: i32| 10f32.powf(hundredths as f32 / 2000.0);
    let pan = pan_hundredths(pan);
    if pan > 0 {
        [ear(-pan), 1.0]
    } else if pan < 0 {
        [1.0, ear(pan)]
    } else {
        [1.0, 1.0]
    }
}

/// Volume index of a request.
///
/// `base` is the caller's full-scale fraction (1.0 for actor-attached cues), `distance`
/// the 0..=1 near/far falloff, `behind` whether the source is behind the camera, and
/// `effects` the Sound Effects Volume setting as 0..=1. The reference truncates after the
/// distance and behind factors, then again after the setting.
pub fn volume_index(base: f32, distance: f32, behind: bool, effects: f32) -> u8 {
    let behind = if behind { BEHIND_CAMERA_FACTOR } else { 1.0 };
    let placed = (f32::from(FULL_INDEX) * base * distance * behind).clamp(0.0, 127.0);
    (placed.trunc() * effects.clamp(0.0, 1.0)).trunc() as u8
}

/// Linear amplitude of a request at a volume index and pan byte, excluding the ear gains.
pub fn index_amplitude(index: u8, pan: u8) -> f32 {
    amplitude(level_hundredths(index, pan))
}

/// Camera-to-source distance below which the reference skips the pan step.
pub const PAN_MIN_DISTANCE: f32 = 0.1;

/// Pan byte for a scaled horizontal offset, `-1.0` (full left) to `1.0` (full right).
///
/// The caller scales view-space x by the focal length over 512 and divides by the depth.
/// The reference clamps the offset, then truncates `64 + 64 * offset` to a byte.
pub fn pan_byte(offset: f32) -> u8 {
    (f32::from(CENTRE_PAN) + 64.0 * offset.clamp(-1.0, 1.0)).clamp(0.0, 127.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    // Recorded volume table, docs/se-mixer-reference-observations-20261201.md.
    const VOLUME_TABLE: [i32; 128] = [
        0, 2340, 2511, 2633, 2727, 2804, 2869, 2925, 2975, 3019, 3060, 3096, 3130, 3161, 3191,
        3218, 3243, 3268, 3290, 3312, 3333, 3352, 3371, 3389, 3406, 3423, 3439, 3454, 3469, 3483,
        3497, 3510, 3523, 3536, 3548, 3560, 3572, 3583, 3594, 3605, 3615, 3625, 3635, 3645, 3654,
        3664, 3673, 3682, 3690, 3699, 3707, 3715, 3723, 3731, 3739, 3747, 3754, 3761, 3769, 3776,
        3783, 3790, 3796, 3803, 3809, 3816, 3822, 3829, 3835, 3841, 3847, 3853, 3858, 3864, 3870,
        3875, 3881, 3886, 3892, 3897, 3902, 3908, 3913, 3918, 3923, 3928, 3933, 3937, 3942, 3947,
        3951, 3956, 3961, 3965, 3970, 3974, 3978, 3983, 3987, 3991, 3996, 4000, 4004, 4008, 4012,
        4016, 4020, 4024, 4028, 4032, 4035, 4039, 4043, 4047, 4050, 4054, 4058, 4061, 4065, 4068,
        4072, 4075, 4079, 4082, 4085, 4089, 4092, 4096,
    ];

    // Recorded pan-law table, docs/se-mixer-reference-observations-20261201.md.
    const PAN_TABLE: [i32; 64] = [
        4096, 4094, 4092, 4090, 4088, 4086, 4084, 4082, 4081, 4079, 4077, 4075, 4073, 4071, 4069,
        4067, 4065, 4063, 4061, 4059, 4057, 4055, 4053, 4051, 4050, 4048, 4046, 4044, 4042, 4040,
        4038, 4036, 4034, 4032, 4030, 4028, 4026, 4024, 4022, 4020, 4019, 4017, 4015, 4013, 4011,
        4009, 4007, 4005, 4003, 4001, 3999, 3997, 3995, 3993, 3991, 3989, 3988, 3986, 3984, 3982,
        3980, 3978, 3976, 3974,
    ];

    #[test]
    fn the_curves_reproduce_the_recorded_tables() {
        for (index, &want) in VOLUME_TABLE.iter().enumerate() {
            assert_eq!(volume_curve(index as u8), want, "volume index {index}");
        }
        for (side, &want) in PAN_TABLE.iter().enumerate() {
            assert_eq!(pan_law(side as u8), want, "pan side {side}");
            assert_eq!(pan_law(127 - side as u8), want, "mirrored pan side {side}");
        }
    }

    #[test]
    fn centred_levels_match_the_trial_log() {
        let cases = [
            (127, -298),
            (126, -308),
            (121, -350),
            (120, -357),
            (119, -367),
            (99, -547),
            (80, -760),
            (76, -809),
            (75, -823),
            (74, -835),
            (62, -1011),
            (46, -1302),
            (39, -1463),
            (1, -4459),
            (0, SILENT_HUNDREDTHS),
        ];
        for (index, want) in cases {
            assert_eq!(level_hundredths(index, CENTRE_PAN), want, "index {index}");
            assert_eq!(
                level_hundredths(index, 63),
                want,
                "index {index} at byte 63"
            );
        }
        assert_eq!(index_amplitude(0, CENTRE_PAN), 0.0);
    }

    #[test]
    fn pan_bytes_map_to_whole_steps_of_a_sixty_third() {
        assert_eq!(pan_hundredths(127), 10_000);
        assert_eq!(pan_hundredths(0), -10_000);
        assert_eq!(pan_hundredths(65), 158);
        assert_eq!(pan_hundredths(62), -158);
        assert_eq!(pan_hundredths(63), 0);
        assert_eq!(pan_hundredths(64), 0);
        assert_eq!(ear_gains(CENTRE_PAN), [1.0, 1.0]);
        let [left, right] = ear_gains(127);
        assert_eq!(right, 1.0);
        assert!(
            (left - 1e-5).abs() < 1e-7,
            "full right leaves the left at -100 dB"
        );
        let [left, right] = ear_gains(0);
        assert_eq!(left, 1.0);
        assert!((right - 1e-5).abs() < 1e-7);
    }

    #[test]
    fn the_index_truncates_after_placement_and_after_the_setting() {
        assert_eq!(volume_index(1.0, 1.0, false, 1.0), 127);
        assert_eq!(volume_index(1.0, 1.0, true, 1.0), 82);
        assert_eq!(volume_index(1.0, 0.5, false, 1.0), 63);
        assert_eq!(volume_index(1.0, 0.0, false, 1.0), 0);
        assert_eq!(volume_index(1.0, 1.0, false, 0.0), 0);
        // Steady index 74 under a 63% setting: trunc(0.63 x 74) = 46.
        assert_eq!(volume_index(74.0 / 127.0, 1.0, false, 0.63), 46);
    }

    #[test]
    fn a_centred_source_gets_a_centred_pan_byte() {
        assert_eq!(pan_byte(0.0), CENTRE_PAN);
        assert_eq!(pan_byte(1.0), 127);
        assert_eq!(pan_byte(-1.0), 0);
        assert_eq!(pan_byte(5.0), 127);
        // The sum truncates, so a small left offset lands on byte 63, still centred.
        assert_eq!(pan_byte(-0.001), 63);
        assert_eq!(pan_hundredths(pan_byte(-0.001)), 0);
    }
}
