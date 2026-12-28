//! The Job Abil. list as a tree of actions and groups, and the recast and
//! charge reading of its rows.
//!
//! The command metadata record of a group, such as Phantom Roll, names the
//! kind of command it groups; members are the known abilities of that kind.
//! No ability name takes part (ffxi_dat::catalogue_icons, record byte 14).

use kuluu_render::hud::catalogue_menu::{AbilityCategory, CatalogueCounter};
use kuluu_render::hud::menu_navigation::{MenuPageId, MenuProviderRow, MenuRowAction};
use kuluu_snapshot::ability_charges::{charge_profile, ChargeState};
use kuluu_snapshot::SceneSnapshot;

/// Kind of a plain job ability record.
pub(super) const JOB_ABILITY_KIND: u8 = 1;
/// Group child pages sit above the sort pages and the category pages.
const GROUP_PAGE_BASE: u64 = 1 << 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum AbilityRow {
    Action(u16),
    Group { ability: u16, members: Vec<u16> },
}

/// Page of the list a group opens.
pub(super) fn group_page(ability: u16) -> MenuPageId {
    MenuPageId(GROUP_PAGE_BASE | u64::from(ability))
}

/// The group ability whose list `page` is, if it is a group page.
pub(super) fn group_of_page(page: MenuPageId) -> Option<u16> {
    (page.0 >> 16 == GROUP_PAGE_BASE >> 16).then_some((page.0 & 0xFFFF) as u16)
}

/// Files `ids` under the groups among them. A group is a record of kind
/// `group_kind` that names a member kind. `kinds` returns a record's own
/// kind and the kind it groups. A member whose group is not known stays in
/// the list, and a record without metadata ends the build.
pub(super) fn build_rows(
    ids: &[u16],
    group_kind: u8,
    kinds: impl Fn(u16) -> Option<(u8, Option<u8>)>,
) -> Option<Vec<AbilityRow>> {
    let records = ids
        .iter()
        .map(|&id| kinds(id).map(|record| (id, record)))
        .collect::<Option<Vec<_>>>()?;
    let group_kinds: Vec<u8> = records
        .iter()
        .filter_map(|(_, (kind, member))| member.filter(|_| *kind == group_kind))
        .collect();
    Some(
        records
            .iter()
            .filter_map(|&(id, (kind, member))| match member {
                Some(member_kind) if kind == group_kind => Some(AbilityRow::Group {
                    ability: id,
                    members: records
                        .iter()
                        .filter(|(_, (other, _))| *other == member_kind)
                        .map(|(other_id, _)| *other_id)
                        .collect(),
                }),
                _ if group_kinds.contains(&kind) => None,
                _ => Some(AbilityRow::Action(id)),
            })
            .collect(),
    )
}

/// Seconds a job ability row stays unusable, or None when it is ready.
/// A charge ability stays usable while a charge is ready.
pub(super) fn unavailable_secs(snapshot: &SceneSnapshot, ability_id: u16, now: u32) -> Option<u32> {
    let remaining = kuluu_render::hud::menu::action_recast_remaining(
        &snapshot.ability_recasts,
        &kuluu_render::hud::menu::DynamicMenuAction::JobAbility { ability_id },
        now,
    );
    match charges(snapshot, ability_id, now) {
        Some(state) => (state.charges == 0).then_some(state.next_secs),
        None => remaining,
    }
}

/// Charge state of a charge ability on the current jobs.
pub(super) fn charges(snapshot: &SceneSnapshot, ability_id: u16, now: u32) -> Option<ChargeState> {
    let jobs = snapshot.received_clistatus_jobs?;
    let group = ffxi_vocab::recast::ability_recast_id(ability_id)?;
    let profile = charge_profile(
        group,
        (jobs.main_job, jobs.main_level),
        (jobs.sub_job, jobs.sub_level),
    )?;
    let remaining = snapshot
        .ability_recasts
        .iter()
        .find(|(id, _)| *id == group)
        .map_or(0, |(_, expiry)| expiry.saturating_sub(now));
    let adjustment = snapshot
        .ability_charge_adjustments
        .iter()
        .find(|(id, _)| *id == group)
        .map_or(0, |(_, secs)| *secs);
    Some(profile.reduced(adjustment).state(remaining))
}

/// The ability a list row stands for: an action row, or the group it opens.
pub(super) fn row_ability(row: &MenuProviderRow) -> Option<u16> {
    match row.action {
        MenuRowAction::Domain(id) => Some(id.0 as u16),
        MenuRowAction::OpenPage(page) => group_of_page(page),
        _ => None,
    }
}

/// The recast box: a Charge row for a charge ability, then Next.
pub(super) fn recast_counters(
    snapshot: &SceneSnapshot,
    selected: Option<&MenuProviderRow>,
    now: u32,
) -> Vec<CatalogueCounter> {
    let ability = selected.and_then(row_ability);
    if let Some(state) = ability.and_then(|id| charges(snapshot, id, now)) {
        return vec![
            CatalogueCounter::Charge(state.charges),
            CatalogueCounter::Next(state.next_secs),
        ];
    }
    let remaining = ability.and_then(|id| {
        kuluu_render::hud::menu::action_recast_remaining(
            &snapshot.ability_recasts,
            &kuluu_render::hud::menu::DynamicMenuAction::JobAbility { ability_id: id },
            now,
        )
    });
    vec![CatalogueCounter::Next(remaining.unwrap_or(0))]
}

/// Which rows of a Job Abil. or Pet Command list draw dimmed.
pub(super) fn recast_dim(
    snapshot: &SceneSnapshot,
    rows: &[MenuProviderRow],
    category: AbilityCategory,
    now: u32,
) -> Vec<bool> {
    rows.iter()
        .map(|row| {
            matches!(category, AbilityCategory::Job | AbilityCategory::Pet)
                && row_ability(row).is_some_and(|id| unavailable_secs(snapshot, id, now).is_some())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::menu_navigation::MenuActionId;

    // Kinds as the November install records them: Phantom Roll groups 8,
    // Quick Draw groups 9, Stratagems group 15.
    fn kinds(id: u16) -> Option<(u8, Option<u8>)> {
        Some(match id {
            97 => (1, Some(8)),
            124 => (1, Some(9)),
            223 => (1, Some(15)),
            91 => (2, Some(6)),
            98..=122 => (8, None),
            125..=132 => (9, None),
            215..=218 => (15, None),
            _ => (1, None),
        })
    }

    #[test]
    fn rolls_and_shots_nest_under_their_groups_in_list_order() {
        let ids = [16, 97, 105, 114, 123, 124, 125, 126, 20];
        assert_eq!(
            build_rows(&ids, JOB_ABILITY_KIND, kinds).unwrap(),
            vec![
                AbilityRow::Action(16),
                AbilityRow::Group {
                    ability: 97,
                    members: vec![105, 114]
                },
                AbilityRow::Action(123),
                AbilityRow::Group {
                    ability: 124,
                    members: vec![125, 126]
                },
                AbilityRow::Action(20),
            ]
        );
    }

    #[test]
    fn a_group_without_members_is_still_a_group() {
        assert_eq!(
            build_rows(&[97, 123], JOB_ABILITY_KIND, kinds).unwrap(),
            vec![
                AbilityRow::Group {
                    ability: 97,
                    members: vec![]
                },
                AbilityRow::Action(123)
            ]
        );
    }

    #[test]
    fn grouping_follows_the_record_kind_for_another_job() {
        let rows = build_rows(&[210, 223, 215, 216, 218], JOB_ABILITY_KIND, kinds).unwrap();
        assert_eq!(
            rows,
            vec![
                AbilityRow::Action(210),
                AbilityRow::Group {
                    ability: 223,
                    members: vec![215, 216, 218]
                }
            ]
        );
    }

    #[test]
    fn pet_command_records_and_orphan_members_stay_in_the_list() {
        assert_eq!(
            build_rows(&[91, 105], JOB_ABILITY_KIND, kinds).unwrap(),
            vec![AbilityRow::Action(91), AbilityRow::Action(105)]
        );
    }

    #[test]
    fn a_record_without_metadata_ends_the_build() {
        assert!(build_rows(&[16, 17], JOB_ABILITY_KIND, |id| (id != 17)
            .then_some((1, None)))
        .is_none());
    }

    fn scholar(level: u8) -> SceneSnapshot {
        SceneSnapshot {
            received_clistatus_jobs: Some(kuluu_snapshot::CliStatusJobContext {
                main_job: 20,
                main_level: level,
                sub_job: 3,
                sub_level: level / 2,
            }),
            ..Default::default()
        }
    }

    /// Penury and Celerity share the stratagem group.
    #[test]
    fn a_stratagem_stays_usable_while_a_charge_remains() {
        let now = 1000;
        let mut snapshot = scholar(40);
        snapshot.ability_recasts = vec![(231, now + 43)];
        assert_eq!(unavailable_secs(&snapshot, 216, now), None);
        assert_eq!(
            charges(&snapshot, 216, now).map(|state| state.charges),
            Some(1)
        );
        snapshot.ability_recasts = vec![(231, now + 163)];
        assert_eq!(unavailable_secs(&snapshot, 216, now), Some(43));
    }

    /// The recast box of the three observed reductions: Stratagems under the
    /// 550 job point gift, Quick Draw and Ready under five merits.
    #[test]
    fn the_recast_box_divides_the_reduced_full_time() {
        let now = 1000;
        for (job, level, ability, group, adjustment, remaining, charges, next) in [
            (20, 99, 216, 231, 0, 39, 4, 39),
            (20, 99, 216, 231, -75, 108, 1, 9),
            (17, 75, 125, 195, -20, 63, 0, 13),
            (9, 75, 672, 102, -30, 33, 1, 13),
        ] {
            let snapshot = SceneSnapshot {
                received_clistatus_jobs: Some(kuluu_snapshot::CliStatusJobContext {
                    main_job: job,
                    main_level: level,
                    sub_job: 1,
                    sub_level: level / 2,
                }),
                ability_recasts: vec![(group, now + remaining)],
                ability_charge_adjustments: vec![(group, adjustment)],
                ..Default::default()
            };
            let row = MenuProviderRow {
                id: kuluu_render::hud::menu_navigation::MenuRowId(ability),
                label: String::new(),
                help: String::new(),
                enabled: true,
                action: MenuRowAction::Domain(MenuActionId(ability)),
                note: None,
            };
            assert_eq!(
                recast_counters(&snapshot, Some(&row), now),
                vec![
                    CatalogueCounter::Charge(charges),
                    CatalogueCounter::Next(next)
                ],
                "job {job} adjustment {adjustment}"
            );
        }
    }

    #[test]
    fn group_pages_round_trip_and_miss_the_category_and_sort_pages() {
        assert_eq!(group_of_page(group_page(223)), Some(223));
        assert_eq!(group_of_page(MenuPageId(1)), None);
        assert_eq!(group_of_page(MenuPageId((3 << 8) | 1)), None);
    }
}
