//! The job and level rule that both the Magic list and the typed cast
//! commands apply to a spell
//! (docs/spell-castability-command-check-20261202.md).

use ffxi_dat::spell_info::SpellStatic;
use kuluu_snapshot::CliStatusJobContext;

/// The receipt or record the rule needed and did not have. Callers refuse
/// nothing on an unknown input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SpellPermissionUnknown {
    Jobs,
    Supplementary,
}

/// Every job's required level reads this on a spell no job can cast.
const NO_JOB_LEVEL: u16 = u16::MAX;
/// The main level from which a masked spell is judged by the job's operand.
const MASKED_SPELL_MAIN_LEVEL: u8 = 99;

/// Whether the main job, or else the sub job, may cast the spell.
pub(crate) fn job_permits(
    spell: &SpellStatic,
    jobs: CliStatusJobContext,
    operands: Option<&[u16; 24]>,
) -> Result<bool, SpellPermissionUnknown> {
    if spell
        .required_levels_by_job
        .iter()
        .all(|&level| level == NO_JOB_LEVEL)
    {
        return Ok(false);
    }
    let required = |job| {
        spell
            .required_level_for_job(job)
            .ok_or(SpellPermissionUnknown::Jobs)
    };
    let main_required = required(jobs.main_job)?;
    if spell.job_permission_mask & (1u32 << jobs.main_job) == 0 {
        return Ok(main_required <= u16::from(jobs.main_level)
            || required(jobs.sub_job)? <= u16::from(jobs.sub_level));
    }
    if jobs.main_level < MASKED_SPELL_MAIN_LEVEL {
        return Ok(false);
    }
    operands
        .and_then(|words| words.get(usize::from(jobs.main_job)))
        .map(|&operand| main_required <= operand)
        .ok_or(SpellPermissionUnknown::Supplementary)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const WHM: u8 = 3;
    const NIN: u8 = 13;

    /// A spell that only the listed jobs learn, at the listed levels.
    pub(crate) fn spell(levels: &[(u8, u16)], mask: u32) -> SpellStatic {
        let mut required_levels_by_job = [NO_JOB_LEVEL; 24];
        for &(job, level) in levels {
            required_levels_by_job[usize::from(job)] = level;
        }
        SpellStatic {
            magic_type: ffxi_dat::spell_info::MagicType::WhiteMagic,
            base_mp_cost: 0,
            cost_restriction_flags: 0,
            required_levels_by_job,
            job_permission_mask: mask,
            raw_target_specification: 0,
            sort_rank: 0,
            primary_icon_selector: 0,
            alternate_icon_selector: 0,
            preparation_scalar: 0,
            area_radius_code: 0,
            area_shape: 0,
            range_code: 0,
            cast_time_ms: 0,
            recast_ms: 0,
        }
    }

    fn jobs(main_job: u8, main_level: u8, sub_job: u8, sub_level: u8) -> CliStatusJobContext {
        CliStatusJobContext {
            main_job,
            main_level,
            sub_job,
            sub_level,
        }
    }

    #[test]
    fn the_main_job_needs_the_level() {
        let cure3 = spell(&[(WHM, 21)], 0);
        assert_eq!(job_permits(&cure3, jobs(WHM, 20, 1, 10), None), Ok(false));
        assert_eq!(job_permits(&cure3, jobs(WHM, 21, 1, 10), None), Ok(true));
        assert_eq!(job_permits(&cure3, jobs(NIN, 99, 1, 49), None), Ok(false));
    }

    #[test]
    fn the_sub_job_is_judged_by_its_own_level() {
        let cure3 = spell(&[(WHM, 21)], 0);
        assert_eq!(job_permits(&cure3, jobs(1, 50, WHM, 25), None), Ok(true));
        assert_eq!(job_permits(&cure3, jobs(1, 50, WHM, 20), None), Ok(false));
    }

    #[test]
    fn a_white_mage_spell_is_refused_to_a_red_mage_with_a_black_mage_sub() {
        let cure5 = spell(&[(WHM, 61)], 0);
        assert_eq!(job_permits(&cure5, jobs(5, 99, 4, 37), None), Ok(false));
    }

    #[test]
    fn a_masked_spell_needs_level_99_and_the_operand() {
        let masked = spell(&[(WHM, 100)], 1 << WHM);
        let mut operands = [0u16; 24];
        assert_eq!(
            job_permits(&masked, jobs(WHM, 98, 1, 49), Some(&operands)),
            Ok(false)
        );
        assert_eq!(
            job_permits(&masked, jobs(WHM, 99, 1, 49), Some(&operands)),
            Ok(false)
        );
        operands[usize::from(WHM)] = 100;
        assert_eq!(
            job_permits(&masked, jobs(WHM, 99, 1, 49), Some(&operands)),
            Ok(true)
        );
        assert_eq!(
            job_permits(&masked, jobs(WHM, 99, 1, 49), None),
            Err(SpellPermissionUnknown::Supplementary)
        );
    }

    #[test]
    fn a_spell_no_job_learns_is_refused_whatever_the_operand() {
        let none = spell(&[], 1 << WHM);
        let operands = [u16::MAX; 24];
        assert_eq!(
            job_permits(&none, jobs(WHM, 99, 1, 49), Some(&operands)),
            Ok(false)
        );
    }
}
