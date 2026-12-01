//! Charges of the abilities that recharge one use at a time.
//!
//! The server sends one remaining time per recast group. For a charge
//! ability that time covers every charge still to come back, so the ready
//! charges and the wait for the next one follow from it and the group's
//! charge profile. The Abilities recast box reads this typed state; the
//! recast list itself stays the only stored fact.

/// Recast group the Scholar stratagems share, from `ffxi_vocab::recast`.
pub const STRATAGEM_RECAST_GROUP: u16 = 231;

const JOB_SCHOLAR: u8 = 20;

/// How a charge ability refills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargeProfile {
    pub max_charges: u8,
    /// Seconds one charge takes to come back.
    pub charge_secs: u32,
}

/// Charges ready and the wait for the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargeState {
    pub charges: u8,
    /// Seconds until the next charge returns; zero when every charge is ready.
    pub next_secs: u32,
}

/// The profile for a recast group on the player's main job, or None when the
/// group has no charges or its profile has not been observed.
///
/// Observed so far: Scholar level 99 stratagems hold 5 charges that return
/// 48 seconds apart (reference pin 4cb22de, game 30261102_0; the pairs and
/// timings are in kuluu-next-zdd.29.65). Other levels, Quick Draw and Ready
/// are unobserved and draw no Charge row.
pub fn charge_profile(recast_group: u16, main_job: u8, main_level: u8) -> Option<ChargeProfile> {
    (recast_group == STRATAGEM_RECAST_GROUP && main_job == JOB_SCHOLAR && main_level == 99)
        .then_some(ChargeProfile {
            max_charges: 5,
            charge_secs: 48,
        })
}

impl ChargeProfile {
    /// State for a recast group whose server timer has `remaining_secs` left.
    pub fn state(self, remaining_secs: u32) -> ChargeState {
        if remaining_secs == 0 || self.charge_secs == 0 {
            return ChargeState {
                charges: self.max_charges,
                next_secs: 0,
            };
        }
        let missing = remaining_secs.div_ceil(self.charge_secs);
        ChargeState {
            charges: u32::from(self.max_charges).saturating_sub(missing) as u8,
            next_secs: remaining_secs - (missing - 1) * self.charge_secs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCH99: ChargeProfile = ChargeProfile {
        max_charges: 5,
        charge_secs: 48,
    };

    #[test]
    fn a_full_group_shows_every_charge_and_no_wait() {
        assert_eq!(
            SCH99.state(0),
            ChargeState {
                charges: 5,
                next_secs: 0
            }
        );
    }

    #[test]
    fn one_use_costs_one_charge_and_the_wait_counts_down() {
        for (remaining, charges, next) in [(48, 4, 48), (25, 4, 25), (1, 4, 1)] {
            assert_eq!(
                SCH99.state(remaining),
                ChargeState {
                    charges,
                    next_secs: next
                }
            );
        }
    }

    #[test]
    fn later_uses_stack_and_an_empty_pool_waits_for_the_first_return() {
        assert_eq!(SCH99.state(49).charges, 3);
        assert_eq!(SCH99.state(49).next_secs, 1);
        assert_eq!(SCH99.state(240).charges, 0);
        assert_eq!(SCH99.state(240).next_secs, 48);
        assert_eq!(SCH99.state(500).charges, 0);
    }

    #[test]
    fn only_the_observed_stratagem_profile_exists() {
        assert_eq!(charge_profile(231, 20, 99), Some(SCH99));
        assert_eq!(charge_profile(231, 20, 98), None);
        assert_eq!(charge_profile(231, 17, 99), None);
        assert_eq!(charge_profile(193, 20, 99), None);
    }
}
