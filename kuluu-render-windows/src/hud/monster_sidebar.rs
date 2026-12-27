//! The monipulator's variant of the Status sidebar (`mp_stat`): the species
//! in place of the name and job, and Mon. Rank and Infamy in place of the item
//! level.

use kuluu_snapshot::SceneSnapshot;

use super::status_sidebar::StatusSidebarModel;

/// The reference reads "Mon" at rank 0; other ranks are unobserved.
const BASE_RANK: &str = "Mon";

fn rank_label(rank: u8) -> String {
    if rank == 0 {
        BASE_RANK.to_string()
    } else {
        rank.to_string()
    }
}

/// The level the server reports as the main job's, which is the species'
/// level. The 0x063 blocks hold none for a variant species.
fn monster_level(snap: &SceneSnapshot, record_level: u8) -> u8 {
    kuluu_render_core::snapshot::self_jobs(snap)
        .map(|jobs| jobs.main_level)
        .filter(|&level| level != 0)
        .unwrap_or(record_level)
}

/// Turns the job sidebar into the monster one. A window that did not open as
/// a monipulator's, or whose species is not yet known, keeps the job sidebar.
pub(super) fn apply_monster(
    model: &mut StatusSidebarModel,
    snap: &SceneSnapshot,
    monipulator: bool,
    species_name: impl FnOnce(u16) -> Option<String>,
) {
    let Some(monster) = snap.self_monster.filter(|_| monipulator) else {
        return;
    };
    let Some(name) = species_name(monster.species) else {
        return;
    };
    model.name = name;
    model.job = format!("Lv{:>2}", monster_level(snap, monster.level));
    model.sub_job.clear();
    // The vitals and attributes follow the item level line of the job sidebar.
    model.lines.splice(
        ..1,
        [
            ("Mon. Rank", rank_label(monster.rank)),
            ("Infamy", monster.infamy.to_string()),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::status_sidebar::status_sidebar_model;
    use crate::hud::status_text::StatusText;

    #[test]
    fn a_monipulator_reads_species_rank_and_infamy() {
        let mut snap = SceneSnapshot {
            main_job: kuluu_snapshot::MONSTROSITY_JOB,
            self_monster: Some(kuluu_snapshot::SelfMonster {
                species: 1,
                level: 99,
                rank: 0,
                infamy: 0,
                name_tokens: [0; 2],
                party_name: None,
            }),
            ..Default::default()
        };
        let text = StatusText::default();
        let mut model = status_sidebar_model(&snap, &text);
        apply_monster(&mut model, &snap, snap.is_monipulator(), |_| {
            Some("Rabbit".into())
        });
        assert_eq!(model.name, "Rabbit");
        assert_eq!(model.job, "Lv99");
        let labels: Vec<_> = model.lines.iter().map(|(label, _)| *label).collect();
        assert_eq!(
            labels,
            [
                "Mon. Rank",
                "Infamy",
                "HP",
                "MP",
                "TP",
                "STR",
                "DEX",
                "VIT",
                "AGI",
                "INT",
                "MND",
                "CHR"
            ]
        );
        assert_eq!(model.lines[0].1, "Mon");

        let mut variant = snap.clone();
        variant.self_monster = variant
            .self_monster
            .map(|monster| kuluu_snapshot::SelfMonster {
                species: 0x102,
                level: 0,
                ..monster
            });
        variant.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: kuluu_snapshot::MONSTROSITY_JOB,
            main_level: 99,
            sub_job: kuluu_snapshot::MONSTROSITY_JOB,
            sub_level: 99,
        });
        let mut model = status_sidebar_model(&variant, &text);
        apply_monster(&mut model, &variant, variant.is_monipulator(), |_| {
            Some("Lapinion".into())
        });
        assert_eq!(model.job, "Lv99");

        // A login word of zero with another job is the normal panel.
        snap.main_job = 1;
        snap.received_self_login_form = Some(0);
        let jobbed = status_sidebar_model(&snap, &text);
        let mut model = jobbed.clone();
        apply_monster(&mut model, &snap, snap.is_monipulator(), |_| {
            Some("Rabbit".into())
        });
        assert_eq!(model, jobbed);

        // A window opened before the change to job 23 keeps the normal panel.
        snap.main_job = kuluu_snapshot::MONSTROSITY_JOB;
        let jobbed = status_sidebar_model(&snap, &text);
        let mut model = jobbed.clone();
        apply_monster(&mut model, &snap, false, |_| Some("Rabbit".into()));
        assert_eq!(model, jobbed);
    }
}
