use super::super::{in_step_start, LoopParams, SkeletonAnimationContext};
use super::anim;

// Original prepared-resource key clocks from the 108-case matrix in e4eab48.
// Bit patterns preserve the observed f32 outputs without decimal rounding.
const EXPECTED: [f32; 108] = [
    f32::from_bits(0x3e95c290),
    f32::from_bits(0x3e95c290),
    f32::from_bits(0x3e95c290),
    f32::from_bits(0x3ebf5c2a),
    f32::from_bits(0x3f1e147b),
    f32::from_bits(0x40afc290),
    f32::from_bits(0x3ee8f5c3),
    f32::from_bits(0x3f7147af),
    f32::from_bits(0x412b147b),
    f32::from_bits(0x3f1e147b),
    f32::from_bits(0x3fcbd70b),
    f32::from_bits(0x41a8bd71),
    f32::from_bits(0x3e0a3d71),
    f32::from_bits(0x3e0a3d71),
    f32::from_bits(0x3e0a3d71),
    f32::from_bits(0x3e2147af),
    f32::from_bits(0x3e666668),
    f32::from_bits(0x3fc9999b),
    f32::from_bits(0x3e3851ed),
    f32::from_bits(0x3ea147af),
    f32::from_bits(0x4040f5c4),
    f32::from_bits(0x3e666668),
    f32::from_bits(0x3efd70a5),
    f32::from_bits(0x40bca3d8),
    f32::from_bits(0x3f075c29),
    f32::from_bits(0x3f075c29),
    f32::from_bits(0x3f075c29),
    f32::from_bits(0x3f528f5d),
    f32::from_bits(0x3fda147c),
    f32::from_bits(0x419aa148),
    f32::from_bits(0x3f8ee148),
    f32::from_bits(0x40383d71),
    f32::from_bits(0x421883d8),
    f32::from_bits(0x3fda147c),
    f32::from_bits(0x40a751ec),
    f32::from_bits(0x41e5d47d),
    f32::from_bits(0x3f15c290),
    f32::from_bits(0x3f15c290),
    f32::from_bits(0x3f15c290),
    f32::from_bits(0x3f3f5c2a),
    f32::from_bits(0x3f9e147b),
    f32::from_bits(0x412fc290),
    f32::from_bits(0x3f68f5c3),
    f32::from_bits(0x3ff147af),
    f32::from_bits(0x41ab147b),
    f32::from_bits(0x3f9e147b),
    f32::from_bits(0x404bd70b),
    f32::from_bits(0x41817ae2),
    f32::from_bits(0x3e8a3d71),
    f32::from_bits(0x3e8a3d71),
    f32::from_bits(0x3e8a3d71),
    f32::from_bits(0x3ea147af),
    f32::from_bits(0x3ee66668),
    f32::from_bits(0x4049999b),
    f32::from_bits(0x3eb851ed),
    f32::from_bits(0x3f2147af),
    f32::from_bits(0x40c0f5c4),
    f32::from_bits(0x3ee66668),
    f32::from_bits(0x3f7d70a5),
    f32::from_bits(0x413ca3d8),
    f32::from_bits(0x3f875c29),
    f32::from_bits(0x3f875c29),
    f32::from_bits(0x3f875c29),
    f32::from_bits(0x3fd28f5d),
    f32::from_bits(0x405a147c),
    f32::from_bits(0x421aa148),
    f32::from_bits(0x400ee148),
    f32::from_bits(0x40b83d71),
    f32::from_bits(0x41ea0f5f),
    f32::from_bits(0x405a147c),
    f32::from_bits(0x412751ec),
    f32::from_bits(0x412751f5),
    f32::from_bits(0x3f4bc14e),
    f32::from_bits(0x3f4bc14e),
    f32::from_bits(0x3f4bc14e),
    f32::from_bits(0x3f5cbc15),
    f32::from_bits(0x3f87d634),
    f32::from_bits(0x40a14e5e),
    f32::from_bits(0x3f6db6db),
    f32::from_bits(0x3fa9cbc1),
    f32::from_bits(0x41149249),
    f32::from_bits(0x3f87d634),
    f32::from_bits(0x3fedb6db),
    f32::from_bits(0x418e343e),
    f32::from_bits(0x3ebc14e6),
    f32::from_bits(0x3ebc14e6),
    f32::from_bits(0x3ebc14e6),
    f32::from_bits(0x3ec57c58),
    f32::from_bits(0x3ee1b2ae),
    f32::from_bits(0x3fc57c58),
    f32::from_bits(0x3ecee3ca),
    f32::from_bits(0x3f03a83b),
    f32::from_bits(0x402df9bc),
    f32::from_bits(0x3ee1b2ae),
    f32::from_bits(0x3f294602),
    f32::from_bits(0x40a2386d),
    f32::from_bits(0x3fb829cc),
    f32::from_bits(0x3fb829cc),
    f32::from_bits(0x3fb829cc),
    f32::from_bits(0x3fd6db6d),
    f32::from_bits(0x4019782a),
    f32::from_bits(0x41864924),
    f32::from_bits(0x3ff58d0f),
    f32::from_bits(0x4056db6d),
    f32::from_bits(0x420087d6),
    f32::from_bits(0x4019782a),
    f32::from_bits(0x40a8d0fa),
    f32::from_bits(0x417d3975),
];

#[test]
fn prepared_resource_alignment_matches_observed_clocks() {
    let mut expected = EXPECTED.into_iter();
    for (old_count, old_rate, clock) in
        [(13, 0.3, 0.45000002), (7, 0.3, 0.45000002), (50, 1.0, 1.5)]
    {
        for (new_count, new_rate) in [(27, 0.5), (13, 0.3), (48, 1.0)] {
            for speed in [0.0, 0.5, 1.0, 2.0] {
                for fade in [1.0, 4.0, 64.0] {
                    let mut outgoing = SkeletonAnimationContext::new(
                        anim("out0", old_count, old_rate),
                        LoopParams::low_priority_loop(),
                        None,
                    );
                    outgoing.current_frame = clock / old_rate;
                    let incoming = anim("in0", new_count, new_rate);
                    let actual = in_step_start(&outgoing, &incoming, fade * 0.5 * speed) * new_rate;
                    let expected = expected.next().unwrap();
                    assert!((actual - expected).abs() <= 1e-5, "old={old_count}/{old_rate}, new={new_count}/{new_rate}, clock={clock}, speed={speed}, fade={fade}: {actual} != {expected}");
                }
            }
        }
    }
    assert!(expected.next().is_none());
}

/// The covered bee idl0-to-ded0 request enters ded0 at key clock 1.625
/// (`docs/skeletal-terminal-key-observations.json`, `prepared_alignment`).
/// Encoded sample counts instead give 1.5576924.
#[test]
fn bee_idle_to_death_enters_at_the_observed_prepared_clock() {
    // idl0 has 13 samples at key rate 0.3 and stands at key clock 1.5.
    // ded0 has 27 samples at key rate 0.5. The blend leads by two skeleton frames.
    let mut outgoing =
        SkeletonAnimationContext::new(anim("idl0", 13, 0.3), LoopParams::low_priority_loop(), None);
    outgoing.current_frame = 1.5 / 0.3;
    let incoming = anim("ded0", 27, 0.5);
    let key_clock = in_step_start(&outgoing, &incoming, 2.0) * 0.5;
    assert!((key_clock - 1.625).abs() <= 1e-5, "{key_clock}");
}
