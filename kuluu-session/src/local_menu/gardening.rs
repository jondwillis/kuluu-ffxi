//! The Gardening levels of the Mog Menu: the placed flowerpots of a safe,
//! the menu of one pot, the seeds and crystals of a safe and the Yes / No
//! questions
//! (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json,
//! docs/world-npc-mog-house-paired-observations-20261128.json).
//!
//! The levels are built here and pushed on the shared level stack. The
//! session prints the Moogle lines of each step and sends the c2s 0x0FC,
//! 0x0FD, 0x0FE and 0x0FF requests. The server's result lines and planted-pot
//! details arrive as ordinary message packets.
//!
//! Which rows a pot menu has and which line Examine prints come from static
//! reading of the pinned FFXiMain: the stage table at 0x103865bc and the
//! function at 0x10207e40. Both use only the stage and dried flag of the pot.

use ffxi_proto::decode::FlowerpotExtdata;
use kuluu_snapshot::{GardeningPot, MogHouseMenuLevel};
use serde::{Deserialize, Serialize};

use super::{
    item_name, mog_level, Action, Advance, Back, LocalMenuSession, Menu, CONFIRM_NO_ROW,
    CONFIRM_YES_ROW, GARDENING_ROW, MOG_SAFE2_ROW, MOG_SAFE_ROW,
};
use crate::state::DialogState;

/// A Moogle line of the install's system-message table, by entry number. The
/// reference prints the line with this number at each step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoogleLine {
    /// Always this entry.
    Entry(u16),
    /// One of two wordings, this entry or the next, which the reference picks
    /// with `rand() & 1` on each Examine.
    Either(u16),
}

/// Printed each time the pot list is shown, also after Escape, No and Yes.
pub const POT_LIST_LINE: MoogleLine = MoogleLine::Entry(61);
/// Printed when the chosen safe has no placed flowerpot
/// (docs/charts/mog-house-moogle-lines.md).
pub const NO_POT_LINE: MoogleLine = MoogleLine::Entry(59);
/// Printed when a safe is chosen in the seed chooser, as the seed list opens.
pub const SEED_SAFE_LINE: MoogleLine = MoogleLine::Entry(75);
/// Printed when a safe is chosen in the crystal chooser.
pub const CRYSTAL_SAFE_LINE: MoogleLine = MoogleLine::Entry(76);
/// Printed when a seed row is chosen, before "Sow seeds?".
pub const SOW_LINE: MoogleLine = MoogleLine::Entry(83);
/// Printed when a crystal row is chosen, before the question.
pub const FEED_LINE: MoogleLine = MoogleLine::Entry(84);
/// Printed when Dry Flowers is chosen, before "Dry out this plant?".
pub const DRY_LINES: [MoogleLine; 2] = [MoogleLine::Entry(77), MoogleLine::Entry(86)];
/// Printed when Harvest is chosen, before the question.
pub const HARVEST_LINES: [MoogleLine; 2] = [MoogleLine::Entry(78), MoogleLine::Entry(85)];
/// Printed when Empty Pot is chosen, before "Throw this away?".
pub const EMPTY_LINES: [MoogleLine; 2] = [MoogleLine::Entry(79), MoogleLine::Entry(87)];

const EXAMINE_EMPTY_ENTRY: u16 = 62;
const EXAMINE_SEEDS_ENTRY: u16 = 63;
const EXAMINE_GROWING_ENTRY: u16 = 65;
const EXAMINE_POORLY_ENTRY: u16 = 67;
const EXAMINE_BLOOMING_ENTRY: u16 = 69;
const EXAMINE_READY_ENTRY: u16 = 71;
const EXAMINE_WITHERED_ENTRY: u16 = 73;
const EXAMINE_DRIED_ENTRY: u16 = 139;

/// The line Examine prints for `pot`, or `None` for a stage past the last.
pub fn examine_line(pot: FlowerpotExtdata) -> Option<MoogleLine> {
    if pot.dried {
        return Some(MoogleLine::Entry(EXAMINE_DRIED_ENTRY));
    }
    Some(match pot.stage {
        0 => MoogleLine::Entry(EXAMINE_EMPTY_ENTRY),
        1 => MoogleLine::Either(EXAMINE_SEEDS_ENTRY),
        2 | 3 | 5 | 6 | 8 => MoogleLine::Either(EXAMINE_GROWING_ENTRY),
        4 | 7 => MoogleLine::Either(EXAMINE_POORLY_ENTRY),
        9 => MoogleLine::Either(EXAMINE_BLOOMING_ENTRY),
        10 => MoogleLine::Either(EXAMINE_READY_ENTRY),
        11 => MoogleLine::Either(EXAMINE_WITHERED_ENTRY),
        _ => return None,
    })
}

/// The six pot menus of the reference, `plnt1` to `plnt4` and `plnt6`.
/// `plnt5` (Examine, Harvest, Exit) is not in its stage table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PotMenu {
    Empty,
    Growing,
    Hungry,
    Mature,
    Finished,
}

impl PotMenu {
    pub const COUNT: usize = 5;

    pub fn of(pot: FlowerpotExtdata) -> Option<Self> {
        if pot.dried && pot.stage < 12 {
            return Some(Self::Finished);
        }
        Some(match pot.stage {
            0 => Self::Empty,
            2 | 3 | 5 | 6 | 8 | 9 => Self::Growing,
            4 | 7 => Self::Hungry,
            10 => Self::Mature,
            1 | 11 => Self::Finished,
            _ => return None,
        })
    }

    pub fn rows(self) -> &'static [&'static str] {
        match self {
            Self::Empty => &[EXAMINE_ROW, PLANT_SEEDS_ROW, EXIT_ROW],
            Self::Growing => &[EXAMINE_ROW, DRY_FLOWERS_ROW, EMPTY_POT_ROW, EXIT_ROW],
            Self::Hungry => &[
                EXAMINE_ROW,
                FEED_CRYSTAL_ROW,
                DRY_FLOWERS_ROW,
                EMPTY_POT_ROW,
                EXIT_ROW,
            ],
            Self::Mature => &[
                EXAMINE_ROW,
                HARVEST_ROW,
                DRY_FLOWERS_ROW,
                EMPTY_POT_ROW,
                EXIT_ROW,
            ],
            Self::Finished => &[EXAMINE_ROW, EMPTY_POT_ROW, EXIT_ROW],
        }
    }
}

pub const EXAMINE_ROW: &str = "Examine";
pub const PLANT_SEEDS_ROW: &str = "Plant Seeds";
pub const FEED_CRYSTAL_ROW: &str = "Feed Crystal";
pub const DRY_FLOWERS_ROW: &str = "Dry Flowers";
pub const HARVEST_ROW: &str = "Harvest";
pub const EMPTY_POT_ROW: &str = "Empty Pot";
pub const EXIT_ROW: &str = "Exit";

/// A stack of seeds or crystals in a safe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeedStack {
    pub container: u8,
    pub slot: u8,
    pub item: u16,
}

/// A Gardening request that the session sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GardeningRequest {
    /// c2s 0x0FD.
    Examine(GardeningPot),
    /// c2s 0x0FC, which plants a seed and also feeds a crystal.
    Add { pot: GardeningPot, item: SeedStack },
    /// c2s 0x0FE with its cancel flag clear.
    Harvest(GardeningPot),
    /// c2s 0x0FE with its cancel flag set.
    Empty(GardeningPot),
    /// c2s 0x0FF.
    Dry(GardeningPot),
}

/// One Gardening step: the Moogle lines to print in order, the request to
/// send, and the frame to show.
#[derive(Debug)]
pub struct GardeningStep {
    pub lines: Vec<MoogleLine>,
    pub request: Option<GardeningRequest>,
    pub frame: DialogState,
}

/// What a Gardening row does.
#[derive(Debug, Clone, Copy)]
pub(super) enum GardeningAction {
    /// A safe row of the Gardening chooser.
    OpenPotList {
        container: u8,
    },
    OpenPot(GardeningPot),
    Examine(GardeningPot),
    PlantSeeds(GardeningPot),
    OpenSeedList {
        pot: GardeningPot,
        container: u8,
    },
    PickSeed {
        pot: GardeningPot,
        seed: SeedStack,
    },
    Sow {
        pot: GardeningPot,
        seed: SeedStack,
    },
    FeedCrystal(GardeningPot),
    OpenCrystalList {
        pot: GardeningPot,
        container: u8,
    },
    PickCrystal {
        pot: GardeningPot,
        crystal: SeedStack,
    },
    Feed {
        pot: GardeningPot,
        crystal: SeedStack,
    },
    AskDry(GardeningPot),
    Dry(GardeningPot),
    AskHarvest(GardeningPot),
    Harvest(GardeningPot),
    AskEmpty(GardeningPot),
    Empty(GardeningPot),
    /// No, or Exit on the pot menu: the pot list again.
    PotList(GardeningPot),
}

impl LocalMenuSession {
    /// Runs the Gardening row `choice` of the current level.
    pub(super) fn gardening(&mut self, action: GardeningAction, choice: Option<u32>) -> Advance {
        if let Some(menu) = self.levels.last() {
            if menu.level == Some(MogHouseMenuLevel::GardeningPot) {
                if let Some(kind) =
                    GardeningPot::from_nums(&menu.view.nums).and_then(|pot| self.pot_menu_kind(pot))
                {
                    self.garden_rows[kind as usize] = choice.unwrap_or_default();
                }
            }
        }
        let step = |lines: Vec<MoogleLine>, request, frame| {
            Advance::Gardening(GardeningStep {
                lines,
                request,
                frame,
            })
        };
        match action {
            GardeningAction::OpenPotList { container }
                if !self.furniture.has_placed_pot(container) =>
            {
                let root = self.gardening_row_of_root();
                step(vec![NO_POT_LINE], None, root)
            }
            GardeningAction::OpenPotList { container } => {
                let list = self.pot_list_menu(container, None);
                step(vec![POT_LIST_LINE], None, self.push(list))
            }
            GardeningAction::OpenPot(pot) => match self.pot_menu(pot) {
                Some(menu) => Advance::Frame(self.push(menu)),
                None => Advance::Frame(self.back_to_pot_list(pot)),
            },
            GardeningAction::Examine(pot) => {
                let lines = self
                    .furniture
                    .pot_state(pot)
                    .and_then(examine_line)
                    .into_iter()
                    .collect();
                let frame = match self.pot_menu(pot) {
                    Some(menu) => self.set(menu),
                    None => self.back_to_pot_list(pot),
                };
                step(lines, Some(GardeningRequest::Examine(pot)), frame)
            }
            GardeningAction::PlantSeeds(pot) => Advance::Frame(self.push(seed_safe_menu(pot))),
            GardeningAction::OpenSeedList { pot, container } => {
                let seeds = self.furniture.seeds(container);
                let list = seed_list_menu(pot, container, &seeds);
                step(vec![SEED_SAFE_LINE], None, self.push(list))
            }
            GardeningAction::PickSeed { pot, seed } => {
                step(vec![SOW_LINE], None, self.push(sow_menu(pot, seed)))
            }
            GardeningAction::Sow { pot, seed } => step(
                vec![POT_LIST_LINE],
                Some(GardeningRequest::Add { pot, item: seed }),
                self.back_to_pot_list(pot),
            ),
            GardeningAction::FeedCrystal(pot) => Advance::Frame(self.push(crystal_safe_menu(pot))),
            GardeningAction::OpenCrystalList { pot, container } => {
                let crystals = self.furniture.crystals(container);
                let list = crystal_list_menu(pot, container, &crystals);
                step(vec![CRYSTAL_SAFE_LINE], None, self.push(list))
            }
            GardeningAction::PickCrystal { pot, crystal } => step(
                vec![FEED_LINE],
                None,
                self.push(question(
                    MogHouseMenuLevel::GardeningFeedConfirm,
                    pot,
                    GardeningAction::Feed { pot, crystal },
                )),
            ),
            GardeningAction::Feed { pot, crystal } => step(
                vec![POT_LIST_LINE],
                Some(GardeningRequest::Add { pot, item: crystal }),
                self.back_to_pot_list(pot),
            ),
            GardeningAction::AskDry(pot) => step(
                DRY_LINES.to_vec(),
                None,
                self.push(question(
                    MogHouseMenuLevel::GardeningDryConfirm,
                    pot,
                    GardeningAction::Dry(pot),
                )),
            ),
            GardeningAction::Dry(pot) => step(
                vec![POT_LIST_LINE],
                Some(GardeningRequest::Dry(pot)),
                self.back_to_pot_list(pot),
            ),
            GardeningAction::AskHarvest(pot) => step(
                HARVEST_LINES.to_vec(),
                None,
                self.push(question(
                    MogHouseMenuLevel::GardeningHarvestConfirm,
                    pot,
                    GardeningAction::Harvest(pot),
                )),
            ),
            GardeningAction::Harvest(pot) => step(
                vec![POT_LIST_LINE],
                Some(GardeningRequest::Harvest(pot)),
                self.back_to_pot_list(pot),
            ),
            GardeningAction::AskEmpty(pot) => {
                step(EMPTY_LINES.to_vec(), None, self.push(empty_menu(pot)))
            }
            GardeningAction::Empty(pot) => step(
                vec![POT_LIST_LINE],
                Some(GardeningRequest::Empty(pot)),
                self.back_to_pot_list(pot),
            ),
            GardeningAction::PotList(pot) => {
                step(vec![POT_LIST_LINE], None, self.back_to_pot_list(pot))
            }
        }
    }

    /// One Escape on a Gardening level, or `None` where a plain pop applies.
    /// Escape on the pot list returns to the Mog Menu on Gardening, with no
    /// chooser between. Escape on the pot menu or a question returns to the
    /// pot list with its line.
    pub(super) fn gardening_back(&mut self) -> Option<Back> {
        let menu = self.levels.last()?;
        match menu.level? {
            MogHouseMenuLevel::GardeningPotList => Some(Back::Frame(self.gardening_row_of_root())),
            MogHouseMenuLevel::GardeningPot
            | MogHouseMenuLevel::GardeningSowConfirm
            | MogHouseMenuLevel::GardeningEmptyConfirm
            | MogHouseMenuLevel::GardeningFeedConfirm
            | MogHouseMenuLevel::GardeningDryConfirm
            | MogHouseMenuLevel::GardeningHarvestConfirm => {
                let pot = GardeningPot::from_nums(&menu.view.nums)?;
                Some(Back::Gardening(GardeningStep {
                    lines: vec![POT_LIST_LINE],
                    request: None,
                    frame: self.back_to_pot_list(pot),
                }))
            }
            _ => None,
        }
    }

    /// Unwinds to the Mog Menu, with the cursor on Gardening. After `/garden`
    /// the menu opens on the row it was last closed on.
    fn gardening_row_of_root(&mut self) -> DialogState {
        self.return_to_root_row(GARDENING_ROW)
    }

    /// Unwinds to the pot list, built again from the safe, with the cursor
    /// on `pot`.
    fn back_to_pot_list(&mut self, pot: GardeningPot) -> DialogState {
        let depth = self
            .levels
            .iter()
            .position(|menu| menu.level == Some(MogHouseMenuLevel::GardeningPotList))
            .unwrap_or(self.levels.len().saturating_sub(1));
        self.levels.truncate(depth + 1);
        let list = self.pot_list_menu(pot.container, Some(pot));
        self.set(list)
    }

    /// The placed flowerpots of `container` on this floor.
    fn pot_list_menu(&self, container: u8, cursor_on: Option<GardeningPot>) -> Menu {
        let pots = self.furniture.placed_pots(container, self.layout_floor);
        let mut menu = mog_level(
            MogHouseMenuLevel::GardeningPotList,
            pots.iter()
                .map(|&pot| {
                    (
                        item_name(pot.item),
                        Action::Gardening(GardeningAction::OpenPot(pot)),
                    )
                })
                .collect(),
        );
        menu.view.nums = std::iter::once(i32::from(container))
            .chain(pots.iter().map(|pot| i32::from(pot.slot)))
            .collect();
        menu.view.item_rows = pots.iter().map(|pot| Some(pot.item)).collect();
        menu.view.default_choice = cursor_on
            .and_then(|on| pots.iter().position(|pot| pot.slot == on.slot))
            .map(|row| row as u32);
        menu
    }

    fn pot_menu_kind(&self, pot: GardeningPot) -> Option<PotMenu> {
        self.furniture.pot_state(pot).and_then(PotMenu::of)
    }

    /// The menu of `pot` for its stage. The cursor starts on the row last
    /// chosen in a pot menu of the same kind.
    fn pot_menu(&self, pot: GardeningPot) -> Option<Menu> {
        let kind = self.pot_menu_kind(pot)?;
        let rows = kind
            .rows()
            .iter()
            .map(|&label| {
                let action = match label {
                    EXAMINE_ROW => GardeningAction::Examine(pot),
                    PLANT_SEEDS_ROW => GardeningAction::PlantSeeds(pot),
                    FEED_CRYSTAL_ROW => GardeningAction::FeedCrystal(pot),
                    HARVEST_ROW => GardeningAction::AskHarvest(pot),
                    DRY_FLOWERS_ROW => GardeningAction::AskDry(pot),
                    EMPTY_POT_ROW => GardeningAction::AskEmpty(pot),
                    _ => GardeningAction::PotList(pot),
                };
                (label.to_string(), Action::Gardening(action))
            })
            .collect();
        let mut menu = mog_level(MogHouseMenuLevel::GardeningPot, rows);
        menu.view.nums = pot.to_nums().to_vec();
        let last = kind.rows().len() as u32 - 1;
        menu.view.default_choice = Some(self.garden_rows[kind as usize].min(last));
        Some(menu)
    }
}

/// The rows of the Gardening safe chooser. Enter on Mog Safe 2 did nothing in
/// the reference, in this chooser and in the seed chooser.
pub(super) fn safe_rows(open: impl Fn(u8) -> GardeningAction) -> Vec<(String, Action)> {
    let [safe, _] = crate::furnishing::LAYOUT_CONTAINERS;
    vec![
        (MOG_SAFE_ROW.to_string(), Action::Gardening(open(safe))),
        (MOG_SAFE2_ROW.to_string(), Action::Inert),
    ]
}

fn seed_safe_menu(pot: GardeningPot) -> Menu {
    let mut menu = mog_level(
        MogHouseMenuLevel::GardeningSeedSafe,
        safe_rows(|container| GardeningAction::OpenSeedList { pot, container }),
    );
    menu.view.nums = pot.to_nums().to_vec();
    menu
}

fn crystal_safe_menu(pot: GardeningPot) -> Menu {
    let mut menu = mog_level(
        MogHouseMenuLevel::GardeningCrystalSafe,
        safe_rows(|container| GardeningAction::OpenCrystalList { pot, container }),
    );
    menu.view.nums = pot.to_nums().to_vec();
    menu
}

/// The seeds of `container` in slot order. An empty list has no rows.
fn seed_list_menu(pot: GardeningPot, container: u8, seeds: &[(u8, u16)]) -> Menu {
    item_list_menu(
        MogHouseMenuLevel::GardeningSeedList,
        pot,
        container,
        seeds,
        |seed| GardeningAction::PickSeed { pot, seed },
    )
}

fn crystal_list_menu(pot: GardeningPot, container: u8, crystals: &[(u8, u16)]) -> Menu {
    item_list_menu(
        MogHouseMenuLevel::GardeningCrystalList,
        pot,
        container,
        crystals,
        |crystal| GardeningAction::PickCrystal { pot, crystal },
    )
}

fn item_list_menu(
    level: MogHouseMenuLevel,
    pot: GardeningPot,
    container: u8,
    stacks: &[(u8, u16)],
    pick: impl Fn(SeedStack) -> GardeningAction,
) -> Menu {
    let mut menu = mog_level(
        level,
        stacks
            .iter()
            .map(|&(slot, item)| {
                let seed = SeedStack {
                    container,
                    slot,
                    item,
                };
                (item_name(item), Action::Gardening(pick(seed)))
            })
            .collect(),
    );
    menu.view.nums = pot
        .to_nums()
        .into_iter()
        .chain(std::iter::once(i32::from(container)))
        .chain(stacks.iter().map(|&(slot, _)| i32::from(slot)))
        .collect();
    menu.view.item_rows = stacks.iter().map(|&(_, item)| Some(item)).collect();
    menu
}

/// A Yes / No question with the cursor on No.
fn question(level: MogHouseMenuLevel, pot: GardeningPot, yes: GardeningAction) -> Menu {
    let mut menu = mog_level(
        level,
        vec![
            (CONFIRM_YES_ROW.to_string(), Action::Gardening(yes)),
            (
                CONFIRM_NO_ROW.to_string(),
                Action::Gardening(GardeningAction::PotList(pot)),
            ),
        ],
    );
    menu.view.nums = pot.to_nums().to_vec();
    menu.view.default_choice = Some(1);
    menu
}

fn sow_menu(pot: GardeningPot, seed: SeedStack) -> Menu {
    question(
        MogHouseMenuLevel::GardeningSowConfirm,
        pot,
        GardeningAction::Sow { pot, seed },
    )
}

fn empty_menu(pot: GardeningPot) -> Menu {
    question(
        MogHouseMenuLevel::GardeningEmptyConfirm,
        pot,
        GardeningAction::Empty(pot),
    )
}

#[cfg(test)]
mod tests {
    use super::super::MogMenuRow;
    use super::*;
    use crate::furnishing::tests::attr;
    use crate::furnishing::GardeningKind;

    const POT: GardeningPot = GardeningPot {
        container: 1,
        slot: 1,
        item: 217,
    };
    const PLACED: [u8; 9] = [0, 0x40, 0, 0, 0, 0, 8, 0, 9];
    const SOWN: [u8; 9] = [1, 0x40, 0, 0, 2, 0x19, 8, 0, 9];

    /// A Mog Safe with a placed Brass Flowerpot in slot 1 and Herb Seeds in
    /// slot 2, as the reference fixture held them.
    fn session() -> LocalMenuSession {
        let mut s = LocalMenuSession::new();
        s.set_house(true, false);
        let safe = s.furnishings_mut();
        safe.apply_attr(&attr(1, 1, 217, &PLACED));
        safe.apply_attr(&attr(1, 2, 572, &[]));
        safe.apply_attr(&attr(1, 3, 23, &[]));
        safe.classify(|item| match item {
            217 => Some(12),
            572 => Some(11),
            _ => Some(10),
        });
        s
    }

    fn row(s: &mut LocalMenuSession, frame: &DialogState, label: &str) -> Advance {
        let row = frame
            .choices
            .iter()
            // The vocabulary names the seeds "Bag of Herb Seeds"; the list
            // draws the item's own name.
            .position(|choice| choice.ends_with(label))
            .unwrap_or_else(|| panic!("row `{label}` in {:?}", frame.choices));
        s.advance(Some(row as u32))
    }

    fn step(advance: Advance) -> GardeningStep {
        match advance {
            Advance::Gardening(step) => step,
            other => panic!("{other:?}"),
        }
    }

    fn shown(advance: Advance) -> DialogState {
        match advance {
            Advance::Frame(frame) => frame,
            other => panic!("{other:?}"),
        }
    }

    fn level(frame: &DialogState) -> Option<MogHouseMenuLevel> {
        MogHouseMenuLevel::ALL
            .into_iter()
            .find(|level| frame.prompt.as_deref() == Some(level.prompt()))
    }

    /// Mog Safe in the Gardening chooser: the pot list with its line.
    fn pot_list(s: &mut LocalMenuSession) -> DialogState {
        let root = s.open_mog_menu(None);
        let safes = shown(row(s, &root, GARDENING_ROW));
        let opened = step(row(s, &safes, MOG_SAFE_ROW));
        assert_eq!(opened.lines, [POT_LIST_LINE]);
        assert_eq!(opened.request, None);
        opened.frame
    }

    #[test]
    fn the_pot_list_holds_the_placed_flowerpots_and_escape_returns_to_gardening() {
        let mut s = session();
        let list = pot_list(&mut s);
        assert_eq!(level(&list), Some(MogHouseMenuLevel::GardeningPotList));
        assert_eq!(list.item_rows, [Some(217)]);
        assert_eq!(list.nums, [1, 1]);

        // Escape skips the safe chooser and lands on the Gardening row.
        match s.back() {
            Back::Frame(root) => {
                assert_eq!(level(&root), Some(MogHouseMenuLevel::Root));
                assert_eq!(root.default_choice, Some(3));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_safe_without_a_placed_flowerpot_returns_to_the_mog_menu_with_its_line() {
        const STORED: [u8; 9] = [0; 9];
        let mut s = session();
        s.furnishings_mut().apply_attr(&attr(1, 1, 217, &STORED));
        let root = s.open_mog_menu(None);
        let safes = shown(row(&mut s, &root, GARDENING_ROW));
        let refused = step(row(&mut s, &safes, MOG_SAFE_ROW));
        assert_eq!(refused.lines, [NO_POT_LINE]);
        assert_eq!(refused.request, None);
        assert_eq!(level(&refused.frame), Some(MogHouseMenuLevel::Root));
        assert_eq!(refused.frame.default_choice, Some(3));
    }

    /// The reference stood on the row used before `/garden`, not on Gardening.
    #[test]
    fn a_refused_garden_command_names_no_row_of_the_mog_menu() {
        const STORED: [u8; 9] = [0; 9];
        let mut s = session();
        s.furnishings_mut().apply_attr(&attr(1, 1, 217, &STORED));
        s.open_mog_menu(None);
        let Some(Advance::Frame(safes)) = s.take_root_row(MogMenuRow::Gardening) else {
            panic!("/garden opens the safe chooser");
        };
        let refused = step(row(&mut s, &safes, MOG_SAFE_ROW));
        assert_eq!(refused.lines, [NO_POT_LINE]);
        assert_eq!(level(&refused.frame), Some(MogHouseMenuLevel::Root));
        assert_eq!(refused.frame.default_choice, None);
    }

    #[test]
    fn examine_sends_0x0fd_and_the_line_follows_the_pot_state() {
        let mut s = session();
        let list = pot_list(&mut s);
        let menu = shown(row(&mut s, &list, "Brass Flowerpot"));
        assert_eq!(level(&menu), Some(MogHouseMenuLevel::GardeningPot));
        assert_eq!(menu.choices, [EXAMINE_ROW, PLANT_SEEDS_ROW, EXIT_ROW]);
        assert_eq!(menu.default_choice, Some(0));
        let examined = step(row(&mut s, &menu, EXAMINE_ROW));
        assert_eq!(examined.lines, [MoogleLine::Entry(62)]);
        assert_eq!(examined.request, Some(GardeningRequest::Examine(POT)));
        assert_eq!(examined.frame.choices, menu.choices);

        s.furnishings_mut().apply_attr(&attr(1, 1, 217, &SOWN));
        let examined = step(row(&mut s, &menu, EXAMINE_ROW));
        assert_eq!(examined.lines, [MoogleLine::Either(63)]);
        assert_eq!(
            examined.frame.choices,
            [EXAMINE_ROW, EMPTY_POT_ROW, EXIT_ROW]
        );

        // Escape on the pot menu: the pot list and its line again.
        match s.back() {
            Back::Gardening(back) => {
                assert_eq!(back.lines, [POT_LIST_LINE]);
                assert_eq!(
                    level(&back.frame),
                    Some(MogHouseMenuLevel::GardeningPotList)
                );
                assert_eq!(back.frame.default_choice, Some(0));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn plant_seeds_lists_the_safe_seeds_and_yes_sends_0x0fc() {
        let mut s = session();
        let list = pot_list(&mut s);
        let menu = shown(row(&mut s, &list, "Brass Flowerpot"));
        let chooser = shown(row(&mut s, &menu, PLANT_SEEDS_ROW));
        assert_eq!(level(&chooser), Some(MogHouseMenuLevel::GardeningSeedSafe));
        // Mog Safe 2 did nothing in the reference.
        let same = shown(row(&mut s, &chooser, MOG_SAFE2_ROW));
        assert_eq!(same.choices, chooser.choices);
        let opened = step(row(&mut s, &chooser, MOG_SAFE_ROW));
        assert_eq!(opened.lines, [SEED_SAFE_LINE], "the line follows the safe");
        let seeds = opened.frame;
        assert_eq!(level(&seeds), Some(MogHouseMenuLevel::GardeningSeedList));
        assert_eq!(seeds.item_rows, [Some(572)]);
        assert_eq!(seeds.nums, [1, 1, 217, 1, 2]);
        let ask = step(row(&mut s, &seeds, "Herb Seeds"));
        assert_eq!(ask.lines, [SOW_LINE]);
        assert_eq!(
            level(&ask.frame),
            Some(MogHouseMenuLevel::GardeningSowConfirm)
        );
        assert_eq!(ask.frame.choices, [CONFIRM_YES_ROW, CONFIRM_NO_ROW]);
        assert_eq!(ask.frame.default_choice, Some(1), "the cursor starts on No");

        // No returns to the pot list and sends nothing.
        let no = step(row(&mut s, &ask.frame, CONFIRM_NO_ROW));
        assert_eq!(
            (no.lines.as_slice(), no.request),
            ([POT_LIST_LINE].as_slice(), None)
        );
        assert_eq!(level(&no.frame), Some(MogHouseMenuLevel::GardeningPotList));

        // The pot menu remembers Plant Seeds.
        let menu = shown(row(&mut s, &no.frame, "Brass Flowerpot"));
        assert_eq!(menu.default_choice, Some(1));
        let chooser = shown(row(&mut s, &menu, PLANT_SEEDS_ROW));
        let seeds = step(row(&mut s, &chooser, MOG_SAFE_ROW)).frame;
        let ask = step(row(&mut s, &seeds, "Herb Seeds")).frame;
        let yes = step(row(&mut s, &ask, CONFIRM_YES_ROW));
        assert_eq!(yes.lines, [POT_LIST_LINE]);
        assert_eq!(
            yes.request,
            Some(GardeningRequest::Add {
                pot: POT,
                item: SeedStack {
                    container: 1,
                    slot: 2,
                    item: 572,
                },
            })
        );
        assert_eq!(level(&yes.frame), Some(MogHouseMenuLevel::GardeningPotList));
    }

    #[test]
    fn empty_pot_asks_first_and_yes_sends_0x0fe() {
        let mut s = session();
        s.furnishings_mut().apply_attr(&attr(1, 1, 217, &SOWN));
        // The pot menus of empty and sown pots each keep their own row.
        s.garden_rows[PotMenu::Empty as usize] = 1;
        let list = pot_list(&mut s);
        let menu = shown(row(&mut s, &list, "Brass Flowerpot"));
        assert_eq!(
            menu.default_choice,
            Some(0),
            "a first sown view is on Examine"
        );
        let ask = step(row(&mut s, &menu, EMPTY_POT_ROW));
        assert_eq!(ask.lines, EMPTY_LINES);
        assert_eq!(
            level(&ask.frame),
            Some(MogHouseMenuLevel::GardeningEmptyConfirm)
        );
        assert_eq!(ask.frame.default_choice, Some(1));
        // Escape on the question is No.
        let Back::Gardening(back) = s.back() else {
            panic!("the pot list");
        };
        assert_eq!(back.request, None);
        let menu = shown(row(&mut s, &back.frame, "Brass Flowerpot"));
        assert_eq!(menu.default_choice, Some(1), "Empty Pot is remembered");
        let ask = step(row(&mut s, &menu, EMPTY_POT_ROW)).frame;
        let yes = step(row(&mut s, &ask, CONFIRM_YES_ROW));
        assert_eq!(yes.request, Some(GardeningRequest::Empty(POT)));
        assert_eq!(yes.lines, [POT_LIST_LINE]);
    }

    #[test]
    fn an_empty_seed_list_keeps_its_frame_on_enter() {
        let mut s = session();
        s.furnishings_mut().apply_list(&{
            let mut body = [0u8; 12];
            body[4..6].copy_from_slice(&572u16.to_le_bytes());
            body[6] = 1;
            body[7] = 2;
            ffxi_proto::decode::ItemList::decode(&body).unwrap()
        });
        let list = pot_list(&mut s);
        let menu = shown(row(&mut s, &list, "Brass Flowerpot"));
        let chooser = shown(row(&mut s, &menu, PLANT_SEEDS_ROW));
        let seeds = step(row(&mut s, &chooser, MOG_SAFE_ROW)).frame;
        assert!(seeds.choices.is_empty());
        let kept = shown(s.advance(Some(0)));
        assert_eq!(level(&kept), Some(MogHouseMenuLevel::GardeningSeedList));
        assert_eq!(
            GardeningKind::from_item_type(11),
            Some(GardeningKind::Seeds)
        );
    }

    fn staged(stage: u8, dried: bool) -> [u8; 9] {
        let flags = if dried { 0xC0 } else { 0x40 };
        [stage, flags, 0, 0, 2, 0x19, 8, 0, 9]
    }

    /// The pot menu of a flowerpot whose extdata holds `stage`.
    fn pot_menu_at(s: &mut LocalMenuSession, stage: u8, dried: bool) -> DialogState {
        s.furnishings_mut()
            .apply_attr(&attr(1, 1, 217, &staged(stage, dried)));
        let list = pot_list(s);
        shown(row(s, &list, "Brass Flowerpot"))
    }

    #[test]
    fn the_pot_menu_rows_follow_the_stage_and_the_dried_flag() {
        let growing: &[&str] = &["Examine", "Dry Flowers", "Empty Pot", "Exit"];
        let hungry: &[&str] = &[
            "Examine",
            "Feed Crystal",
            "Dry Flowers",
            "Empty Pot",
            "Exit",
        ];
        let mature: &[&str] = &["Examine", "Harvest", "Dry Flowers", "Empty Pot", "Exit"];
        let finished: &[&str] = &["Examine", "Empty Pot", "Exit"];
        let cases = [
            (0, false, ["Examine", "Plant Seeds", "Exit"].as_slice()),
            (1, false, finished),
            (2, false, growing),
            (4, false, hungry),
            (5, false, growing),
            (7, false, hungry),
            (9, false, growing),
            (10, false, mature),
            (11, false, finished),
            (6, true, finished),
            (10, true, finished),
        ];
        for (stage, dried, rows) in cases {
            let mut s = session();
            let menu = pot_menu_at(&mut s, stage, dried);
            assert_eq!(menu.choices, rows, "stage {stage} dried {dried}");
        }
    }

    #[test]
    fn examine_prints_the_line_of_the_stage() {
        let line = |stage, dried| {
            examine_line(FlowerpotExtdata {
                stage,
                dried,
                seed: 2,
            })
        };
        assert_eq!(line(1, false), Some(MoogleLine::Either(63)));
        for stage in [2, 3, 5, 6, 8] {
            assert_eq!(line(stage, false), Some(MoogleLine::Either(65)));
        }
        for stage in [4, 7] {
            assert_eq!(line(stage, false), Some(MoogleLine::Either(67)));
        }
        assert_eq!(line(9, false), Some(MoogleLine::Either(69)));
        assert_eq!(line(10, false), Some(MoogleLine::Either(71)));
        assert_eq!(line(11, false), Some(MoogleLine::Either(73)));
        assert_eq!(line(6, true), Some(MoogleLine::Entry(139)));
        assert_eq!(line(12, false), None);
    }

    #[test]
    fn feed_lists_the_crystals_and_yes_sends_0x0fc() {
        let mut s = session();
        s.furnishings_mut().apply_attr(&attr(1, 4, 4096, &[]));
        let menu = pot_menu_at(&mut s, 4, false);
        let chooser = shown(row(&mut s, &menu, FEED_CRYSTAL_ROW));
        assert_eq!(
            level(&chooser),
            Some(MogHouseMenuLevel::GardeningCrystalSafe)
        );
        let opened = step(row(&mut s, &chooser, MOG_SAFE_ROW));
        assert_eq!(opened.lines, [CRYSTAL_SAFE_LINE]);
        assert_eq!(opened.frame.item_rows, [Some(4096)]);
        assert_eq!(opened.frame.nums, [1, 1, 217, 1, 4]);
        let ask = step(row(&mut s, &opened.frame, "Fire Crystal"));
        assert_eq!(ask.lines, [FEED_LINE]);
        assert_eq!(
            level(&ask.frame),
            Some(MogHouseMenuLevel::GardeningFeedConfirm)
        );
        assert_eq!(ask.frame.default_choice, Some(1), "the cursor starts on No");
        let yes = step(row(&mut s, &ask.frame, CONFIRM_YES_ROW));
        assert_eq!(yes.lines, [POT_LIST_LINE]);
        assert_eq!(
            yes.request,
            Some(GardeningRequest::Add {
                pot: POT,
                item: SeedStack {
                    container: 1,
                    slot: 4,
                    item: 4096,
                },
            })
        );
    }

    #[test]
    fn dry_and_harvest_ask_first_with_the_cursor_on_no() {
        for (label, level_asked, lines, request) in [
            (
                DRY_FLOWERS_ROW,
                MogHouseMenuLevel::GardeningDryConfirm,
                DRY_LINES,
                GardeningRequest::Dry(POT),
            ),
            (
                HARVEST_ROW,
                MogHouseMenuLevel::GardeningHarvestConfirm,
                HARVEST_LINES,
                GardeningRequest::Harvest(POT),
            ),
        ] {
            let mut s = session();
            let menu = pot_menu_at(&mut s, 10, false);
            let ask = step(row(&mut s, &menu, label));
            assert_eq!(ask.lines, lines);
            assert_eq!(ask.request, None);
            assert_eq!(level(&ask.frame), Some(level_asked));
            assert_eq!(ask.frame.default_choice, Some(1));
            let no = step(row(&mut s, &ask.frame, CONFIRM_NO_ROW));
            assert_eq!(no.request, None);
            let menu = shown(row(&mut s, &no.frame, "Brass Flowerpot"));
            let ask = step(row(&mut s, &menu, label));
            let yes = step(row(&mut s, &ask.frame, CONFIRM_YES_ROW));
            assert_eq!(yes.request, Some(request), "{label}");
        }
    }
}
