//! The pose an angler holds while a hooked fish fights: which routine, by the side of the
//! fish arrow.
//!
//! Observable contract (record
//! `docs/combined-build-checks-implement-d433-w277-20261227.json`, `fishing_fight`, 37
//! arrows): the fight pose is the `fsh7` routine (`fhb?`). A left arrow starts `fsh8`
//! (`fhc?`) and a right arrow starts `fsh9` (`fhd?`), on the frame the arrow starts. `fsh7`
//! returns on the frame the arrow ends. Each of the three stops the other two.
//!
//! The choice is client-local state: no packet carries it.

/// The routine that holds the fight pose while no arrow shows.
pub const FIGHT_ROUTINE: [u8; 4] = *b"fsh7";
/// The routines of the arrow sides: left, then right.
pub const ARROW_ROUTINES: [[u8; 4]; 2] = [*b"fsh8", *b"fsh9"];
/// Every routine that can hold the angler's fight pose. Each one stops the others, and all of
/// them must end when the fight does.
pub const FIGHT_ROUTINES: [[u8; 4]; 3] = [FIGHT_ROUTINE, ARROW_ROUTINES[0], ARROW_ROUTINES[1]];

/// The fight routine for the arrow on screen: `Some(true)` for a left arrow, `Some(false)`
/// for a right one, `None` while no arrow shows.
pub fn fight_routine(arrow_left: Option<bool>) -> [u8; 4] {
    match arrow_left {
        None => FIGHT_ROUTINE,
        Some(true) => ARROW_ROUTINES[0],
        Some(false) => ARROW_ROUTINES[1],
    }
}

/// A small deterministic generator, so a sequence is reproducible from its seed.
#[derive(Debug, Clone, Copy)]
pub struct Draws(u64);

impl Draws {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// The next value in `[0, 1)` (splitmix64).
    pub fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 40) as f32) / (1u64 << 24) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_arrow_side_has_its_routine_and_no_arrow_holds_fsh7() {
        assert_eq!(fight_routine(None), *b"fsh7");
        assert_eq!(fight_routine(Some(true)), *b"fsh8");
        assert_eq!(fight_routine(Some(false)), *b"fsh9");
    }

    #[test]
    fn draws_stay_in_the_unit_interval_and_repeat_per_seed() {
        let mut a = Draws::new(7);
        let mut b = Draws::new(7);
        for _ in 0..1000 {
            let v = a.unit();
            assert!((0.0..1.0).contains(&v));
            assert_eq!(v, b.unit());
        }
    }
}
