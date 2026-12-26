//! The creation stages, their order and the rows each one offers.

use bevy::prelude::Resource;

use super::super::text::race_label;

use crate::view_native::launcher_ui::char_create::{FACES, HAIRS, JOBS, NATIONS, RACES, SIZES};
use crate::view_native::launcher_ui::lobby_dialog::NATION_HELP;
use crate::view_native::launcher_ui::{CharCreateField, CharCreateForm};

/// Default size of a new character. The reference starts every race at Size S.
const DEFAULT_SIZE: u8 = 0;

/// One view of character creation, in the reference's order. The `Register`
/// confirm that follows [`Self::Nation`] is its own launcher state.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum CreationStage {
    #[default]
    Race,
    Face,
    Hair,
    Size,
    Job,
    Name,
    World,
    Pass,
    Nation,
}

impl CreationStage {
    #[cfg(test)]
    pub(super) const ALL: [Self; 9] = [
        Self::Race,
        Self::Face,
        Self::Hair,
        Self::Size,
        Self::Job,
        Self::Name,
        Self::World,
        Self::Pass,
        Self::Nation,
    ];

    /// The stage Enter leads to; `None` means the final confirm.
    pub(super) fn next(self) -> Option<Self> {
        Some(match self {
            Self::Race => Self::Face,
            Self::Face => Self::Hair,
            Self::Hair => Self::Size,
            Self::Size => Self::Job,
            Self::Job => Self::Name,
            Self::Name => Self::World,
            Self::World => Self::Pass,
            Self::Pass => Self::Nation,
            Self::Nation => return None,
        })
    }

    /// The stage Escape leads to; `None` leaves creation. The reference goes
    /// from the nation stage to the race stage, not to the pass stage.
    pub(super) fn back(self) -> Option<Self> {
        Some(match self {
            Self::Race => return None,
            Self::Face => Self::Race,
            Self::Hair => Self::Face,
            Self::Size => Self::Hair,
            Self::Job => Self::Size,
            Self::Name => Self::Job,
            Self::World => Self::Name,
            Self::Pass => Self::World,
            Self::Nation => Self::Race,
        })
    }

    /// The lobby text table entry of the help line, with the game 30261102_0
    /// text as the fallback. The name stage scrolls its own string instead.
    pub(super) fn help(self) -> Option<(usize, &'static str)> {
        Some(match self {
            Self::Race => (107, "Choose your character's race and gender."),
            Self::Face => (108, "Choose your character's face type."),
            Self::Hair => (109, "Choose your character's hair color."),
            Self::Size => (110, "Choose your character's size."),
            Self::Job => (111, "Choose your character's initial job."),
            Self::Name => return None,
            Self::World => (
                112,
                "Choose the world on which you wish to create your character.",
            ),
            Self::Pass => (
                113,
                "Input a password if you have received a \"Gold World Pass\" from a friend.",
            ),
            Self::Nation => NATION_HELP,
        })
    }

    /// The form field a row stage edits, with its rows. The name, world and
    /// pass stages have none.
    pub(super) fn choices(self) -> Option<(CharCreateField, &'static [(u8, &'static str)])> {
        Some(match self {
            Self::Race => (CharCreateField::Race, RACES),
            Self::Face => (CharCreateField::Face, FACES),
            Self::Hair => (CharCreateField::Hair, HAIRS),
            Self::Size => (CharCreateField::Size, SIZES),
            Self::Job => (CharCreateField::Job, JOBS),
            Self::Nation => (CharCreateField::Nation, NATIONS),
            Self::Name | Self::World | Self::Pass => return None,
        })
    }
}

/// The text of a stage row.
pub(super) fn row_label(stage: CreationStage, value: u8, short: &str) -> String {
    match stage {
        CreationStage::Face => format!("Face {short}"),
        CreationStage::Hair => format!("Hair {short}"),
        CreationStage::Job => job_name(value).to_owned(),
        CreationStage::Race => race_symbol(value).to_owned(),
        _ => short.to_owned(),
    }
}

/// The race and gender as the reference's rows and title name them.
pub(super) fn race_symbol(race: u8) -> &'static str {
    match race {
        1 => "Hume \u{2642}",
        2 => "Hume \u{2640}",
        3 => "Elvaan \u{2642}",
        4 => "Elvaan \u{2640}",
        5 => "Tarutaru \u{2642}",
        6 => "Tarutaru \u{2640}",
        7 => "Mithra \u{2640}",
        8 => "Galka \u{2642}",
        _ => "",
    }
}

/// The heading over the stat block. Unlike the roster, creation names the
/// gender of the one-gender races too.
pub(super) fn stat_heading(race: u8) -> &'static str {
    match race {
        7 => "Mithra Female",
        8 => "Galka Male",
        _ => race_label(race),
    }
}

fn job_name(job: u8) -> &'static str {
    match job {
        1 => "Warrior",
        2 => "Monk",
        3 => "White Mage",
        4 => "Black Mage",
        5 => "Red Mage",
        6 => "Thief",
        _ => "",
    }
}

/// Moves a row stage's selection by `delta`, wrapping at both ends.
pub(super) fn cycle(form: &mut CharCreateForm, stage: CreationStage, delta: i32) {
    let Some((field, table)) = stage.choices() else {
        return;
    };
    let current = form.field_selection(field);
    let at = table.iter().position(|(v, _)| *v == current).unwrap_or(0) as i32;
    let next = (at + delta).rem_euclid(table.len() as i32) as usize;
    form.set_field(field, table[next].0);
}

/// The `Face 1  Hair A  Size S` line under the stat block.
pub(super) fn summary(form: &CharCreateForm) -> String {
    let face = form.field_selection(CharCreateField::Face) + 1;
    let hair = if form.field_selection(CharCreateField::Hair) == 0 {
        'A'
    } else {
        'B'
    };
    let size = ['S', 'M', 'L']
        .get(usize::from(form.size))
        .copied()
        .unwrap_or('S');
    format!("Face {face}  Hair {hair}  Size {size}")
}

const STAT_NAMES: [&str; 7] = ["STR", "DEX", "VIT", "AGI", "INT", "MND", "CHR"];

/// What each starting job adds to a race's Warrior stats, Warrior to Thief,
/// the same for every race. Recorded in
/// docs/copied-game-tables-static-read-implement-084c-w310-20261225.json.
const JOB_STAT_OFFSETS: [[i8; 7]; 6] = [
    [0, 0, 0, 0, 0, 0, 0],
    [-1, 0, 2, -2, 0, 1, 0],
    [-2, -2, 0, -1, 1, 3, 1],
    [-3, 0, -1, 0, 3, 1, 0],
    [-2, -1, 0, -1, 2, 2, 0],
    [-2, 1, 0, 0, 2, 0, -1],
];

/// The base-stat block of a lobby race and starting job, STR to CHR, as the
/// reference's creation stages show it on game 30261102_0.
pub(super) fn stat_block(race: u8, job: u8) -> Option<String> {
    let warrior: [u8; 7] = match race {
        1 | 2 => [8, 7, 6, 7, 5, 5, 6],
        3 | 4 => [9, 7, 7, 6, 4, 6, 6],
        5 | 6 => [7, 7, 6, 8, 7, 5, 6],
        7 => [8, 9, 6, 8, 5, 5, 5],
        8 => [9, 7, 8, 7, 5, 5, 5],
        _ => return None,
    };
    let offsets = JOB_STAT_OFFSETS.get(usize::from(job).checked_sub(1)?)?;
    let lines: Vec<String> = STAT_NAMES
        .iter()
        .zip(warrior.iter().zip(offsets))
        .map(|(name, (base, offset))| format!("{name}: {}", base.saturating_add_signed(*offset)))
        .collect();
    Some(lines.join("\n"))
}

/// The choices a new creation starts from.
pub(super) fn initial_form() -> CharCreateForm {
    CharCreateForm {
        size: DEFAULT_SIZE,
        ..CharCreateForm::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stat blocks by starting job, Warrior to Thief, as
    /// docs/copied-game-tables-static-read-implement-084c-w310-20261225.json
    /// gives them.
    const HUME: [[u8; 7]; 6] = [
        [8, 7, 6, 7, 5, 5, 6],
        [7, 7, 8, 5, 5, 6, 6],
        [6, 5, 6, 6, 6, 8, 7],
        [5, 7, 5, 7, 8, 6, 6],
        [6, 6, 6, 6, 7, 7, 6],
        [6, 8, 6, 7, 7, 5, 5],
    ];
    const ELVAAN: [[u8; 7]; 6] = [
        [9, 7, 7, 6, 4, 6, 6],
        [8, 7, 9, 4, 4, 7, 6],
        [7, 5, 7, 5, 5, 9, 7],
        [6, 7, 6, 6, 7, 7, 6],
        [7, 6, 7, 5, 6, 8, 6],
        [7, 8, 7, 6, 6, 6, 5],
    ];
    const TARUTARU: [[u8; 7]; 6] = [
        [7, 7, 6, 8, 7, 5, 6],
        [6, 7, 8, 6, 7, 6, 6],
        [5, 5, 6, 7, 8, 8, 7],
        [4, 7, 5, 8, 10, 6, 6],
        [5, 6, 6, 7, 9, 7, 6],
        [5, 8, 6, 8, 9, 5, 5],
    ];
    const MITHRA: [[u8; 7]; 6] = [
        [8, 9, 6, 8, 5, 5, 5],
        [7, 9, 8, 6, 5, 6, 5],
        [6, 7, 6, 7, 6, 8, 6],
        [5, 9, 5, 8, 8, 6, 5],
        [6, 8, 6, 7, 7, 7, 5],
        [6, 10, 6, 8, 7, 5, 4],
    ];
    const GALKA: [[u8; 7]; 6] = [
        [9, 7, 8, 7, 5, 5, 5],
        [8, 7, 10, 5, 5, 6, 5],
        [7, 5, 8, 6, 6, 8, 6],
        [6, 7, 7, 7, 8, 6, 5],
        [7, 6, 8, 6, 7, 7, 5],
        [7, 8, 8, 7, 7, 5, 4],
    ];

    fn drawn(race: u8, job: u8) -> Vec<u8> {
        stat_block(race, job)
            .unwrap()
            .lines()
            .zip(STAT_NAMES)
            .map(|(line, name)| {
                let value = line.strip_prefix(&format!("{name}: ")).unwrap();
                value.parse().unwrap()
            })
            .collect()
    }

    #[test]
    fn every_race_and_starting_job_has_its_own_stat_block() {
        let races = [
            HUME, HUME, ELVAAN, ELVAAN, TARUTARU, TARUTARU, MITHRA, GALKA,
        ];
        for ((race, _), jobs) in RACES.iter().zip(races) {
            for ((job, _), expected) in JOBS.iter().zip(jobs) {
                assert_eq!(drawn(*race, *job), expected, "race {race} job {job}");
            }
        }
        assert_eq!(drawn(1, 2), [7, 7, 8, 5, 5, 6, 6]);
        assert_eq!(stat_block(1, 0), None);
        assert_eq!(stat_block(1, 7), None);
        assert_eq!(stat_block(9, 1), None);
    }

    #[test]
    fn enter_walks_the_stages_in_order_and_ends_at_the_confirm() {
        let mut walked = vec![CreationStage::default()];
        while let Some(next) = walked.last().unwrap().next() {
            walked.push(next);
        }
        assert_eq!(walked, CreationStage::ALL);
    }

    #[test]
    fn escape_steps_back_one_stage_and_nation_returns_to_race() {
        for pair in CreationStage::ALL.windows(2) {
            let expected = if pair[1] == CreationStage::Nation {
                CreationStage::Race
            } else {
                pair[0]
            };
            assert_eq!(pair[1].back(), Some(expected), "{:?}", pair[1]);
        }
        assert_eq!(CreationStage::Race.back(), None);
    }

    #[test]
    fn a_new_creation_starts_at_size_s_and_keeps_choices_across_stages() {
        let mut form = initial_form();
        assert_eq!(summary(&form), "Face 1  Hair A  Size S");
        cycle(&mut form, CreationStage::Face, 1);
        cycle(&mut form, CreationStage::Hair, 1);
        cycle(&mut form, CreationStage::Size, -1);
        cycle(&mut form, CreationStage::Race, -2);
        assert_eq!(summary(&form), "Face 2  Hair B  Size L");
        assert_eq!(form.race, 7);
        assert_eq!(
            stat_block(form.race, form.job).unwrap().lines().nth(1),
            Some("DEX: 9")
        );
        assert_eq!(stat_heading(form.race), "Mithra Female");
        assert_eq!(stat_heading(1), "Hume Male");
    }
}
