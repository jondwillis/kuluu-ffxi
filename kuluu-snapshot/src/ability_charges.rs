//! Charges of the abilities that recharge one use at a time.
//!
//! The server sends one remaining time per recast group. For a charge
//! ability that time covers every charge still to come back, so the ready
//! charges and the wait for the next one follow from it and the group's
//! charge profile. The Abilities recast box reads this typed state; the
//! recast list itself stays the only stored fact.

/// Recast group the Beastmaster Ready moves share, from `ffxi_vocab::recast`.
pub const READY_RECAST_GROUP: u16 = 102;
/// Recast group the Corsair Quick Draw shots share.
pub const QUICK_DRAW_RECAST_GROUP: u16 = 195;
/// Recast group the Scholar stratagems share.
pub const STRATAGEM_RECAST_GROUP: u16 = 231;

const JOB_BEASTMASTER: u8 = 9;
const JOB_CORSAIR: u8 = 17;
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

/// One row of the server's charge table: from `min_level` of `job`, the group
/// holds `max_charges` that return `charge_secs` apart.
struct ChargeRow {
    recast_group: u16,
    job: u8,
    min_level: u8,
    profile: ChargeProfile,
}

const fn charge_row(
    recast_group: u16,
    job: u8,
    min_level: u8,
    max_charges: u8,
    charge_secs: u32,
) -> ChargeRow {
    ChargeRow {
        recast_group,
        job,
        min_level,
        profile: ChargeProfile {
            max_charges,
            charge_secs,
        },
    }
}

/// The server builds a group timer from these charge times (LandSandBoat
/// `sql/abilities_charges.sql`), so the client needs them to read it back.
/// They are unreduced; [`ChargeProfile::reduced`] applies merits and job
/// point gifts.
///
/// The reference (pin 4cb22de, game 30261102_0) showed these maxima: SCH40 2,
/// SCH75 4, SCH99 5, COR75 Quick Draw 2, BST75 Ready 3
/// (docs/shared-server-leftovers-paired-observations-survey-b64a-w36-20261227.json),
/// and a 48 s charge at SCH99. The other charge times and the level
/// thresholds are the server's and are unverified against the reference.
static CHARGE_TABLE: [ChargeRow; 7] = [
    charge_row(READY_RECAST_GROUP, JOB_BEASTMASTER, 25, 3, 30),
    charge_row(QUICK_DRAW_RECAST_GROUP, JOB_CORSAIR, 40, 2, 60),
    charge_row(STRATAGEM_RECAST_GROUP, JOB_SCHOLAR, 10, 1, 240),
    charge_row(STRATAGEM_RECAST_GROUP, JOB_SCHOLAR, 30, 2, 120),
    charge_row(STRATAGEM_RECAST_GROUP, JOB_SCHOLAR, 50, 3, 80),
    charge_row(STRATAGEM_RECAST_GROUP, JOB_SCHOLAR, 70, 4, 60),
    charge_row(STRATAGEM_RECAST_GROUP, JOB_SCHOLAR, 90, 5, 48),
];

/// The profile for a recast group on the player's jobs, or None when the group
/// has no charges at their level. `main` and `sub` are (job, level). A support
/// job counts at its own level, as the server does; the reference was not
/// observed with one.
pub fn charge_profile(recast_group: u16, main: (u8, u8), sub: (u8, u8)) -> Option<ChargeProfile> {
    let rows = || {
        CHARGE_TABLE
            .iter()
            .filter(move |row| row.recast_group == recast_group)
    };
    let (_, level) = [main, sub]
        .into_iter()
        .find(|&(job, _)| rows().any(|row| row.job == job))?;
    rows()
        .filter(|row| row.min_level <= level)
        .max_by_key(|row| row.min_level)
        .map(|row| row.profile)
}

impl ChargeProfile {
    /// The profile under the group's s2c 0x119 `Calc2`, the signed change in
    /// seconds of the time all charges take to come back. The reference
    /// divides that reduced time by the charge count
    /// (docs/runsheets/charge-time-reductions-survey-b64a-w51.md).
    pub fn reduced(self, adjustment_secs: i16) -> ChargeProfile {
        let max = u32::from(self.max_charges);
        let full = (max * self.charge_secs).saturating_add_signed(i32::from(adjustment_secs));
        ChargeProfile {
            charge_secs: full / max.max(1),
            ..self
        }
    }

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

    const NONE: (u8, u8) = (0, 0);

    fn main_job(group: u16, job: u8, level: u8) -> Option<(u8, u32)> {
        charge_profile(group, (job, level), NONE)
            .map(|profile| (profile.max_charges, profile.charge_secs))
    }

    #[test]
    fn the_maxima_match_the_reference_observations() {
        for (group, job, level, max) in [
            (STRATAGEM_RECAST_GROUP, JOB_SCHOLAR, 40, 2),
            (STRATAGEM_RECAST_GROUP, JOB_SCHOLAR, 75, 4),
            (STRATAGEM_RECAST_GROUP, JOB_SCHOLAR, 99, 5),
            (QUICK_DRAW_RECAST_GROUP, JOB_CORSAIR, 75, 2),
            (READY_RECAST_GROUP, JOB_BEASTMASTER, 75, 3),
        ] {
            assert_eq!(main_job(group, job, level).map(|(max, _)| max), Some(max));
        }
        assert_eq!(
            charge_profile(STRATAGEM_RECAST_GROUP, (JOB_SCHOLAR, 99), NONE),
            Some(SCH99)
        );
    }

    #[test]
    fn a_stratagem_row_starts_at_its_level() {
        let at = |level| main_job(STRATAGEM_RECAST_GROUP, JOB_SCHOLAR, level);
        assert_eq!(at(9), None);
        assert_eq!(at(10), Some((1, 240)));
        assert_eq!(at(29), Some((1, 240)));
        assert_eq!(at(30), Some((2, 120)));
        assert_eq!(at(89), Some((4, 60)));
        assert_eq!(at(90), Some((5, 48)));
    }

    #[test]
    fn a_support_job_counts_at_its_own_level() {
        let sub = charge_profile(STRATAGEM_RECAST_GROUP, (3, 99), (JOB_SCHOLAR, 49));
        assert_eq!(sub.map(|profile| profile.max_charges), Some(2));
    }

    #[test]
    fn a_group_without_charges_or_of_another_job_has_no_profile() {
        assert_eq!(main_job(STRATAGEM_RECAST_GROUP, 17, 99), None);
        assert_eq!(main_job(193, JOB_SCHOLAR, 99), None);
    }
}
