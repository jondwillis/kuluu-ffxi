//! The Gardening levels of the Mog Menu: the placed flowerpots of a safe,
//! the menu of one pot, the seeds of a safe and the two Yes / No questions
//! (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json).
//!
//! The levels are built here and pushed on the shared level stack. The
//! session prints the Moogle lines of each step and sends the c2s 0x0FC,
//! 0x0FD and 0x0FE requests. The server's sow result and sown-pot details
//! arrive as ordinary message packets.

use kuluu_snapshot::{GardeningPot, MogHouseMenuLevel};
use serde::{Deserialize, Serialize};

use super::{
    frame, item_name, mog_level, Action, Advance, Back, LocalMenuSession, Menu, CONFIRM_NO_ROW,
    CONFIRM_YES_ROW, GARDENING_ROW, MOG_SAFE2_ROW, MOG_SAFE_ROW,
};
use crate::state::DialogState;

/// Printed each time the pot list is shown, also after Escape, No and Yes.
pub const POT_LIST_LINE: &str = "Moogle : Choose a flowerpot, kupo.";
/// Printed when a safe is chosen in the seed chooser, as the seed list opens.
pub const SEED_SAFE_LINE: &str = "Moogle : Choose which type of seeds to plant, kupo.";
/// Printed when a seed row is chosen, before "Sow seeds?".
pub const SOW_LINE: &str = "Moogle : Plant these seeds, kupo?";
/// Examine on an empty pot.
pub const EXAMINE_EMPTY_LINE: &str = "Moogle : There is no plant in this flowerpot, kupo.";
/// Examine on a sown pot. The reference printed this wording twice and "There
/// are seeds planted in this flowerpot, kupo." once; what selects one is not
/// known.
pub const EXAMINE_SOWN_LINE: &str = "Moogle : There are seeds in this pot, kupo.";
/// Printed when Empty Pot is chosen, before "Throw this away?".
pub const EMPTY_LINES: [&str; 2] = [
    "Moogle : This plant will be gone forever if I throw it out, kupo.",
    "Moogle : Throw it away, kupo!?",
];

pub const EXAMINE_ROW: &str = "Examine";
pub const PLANT_SEEDS_ROW: &str = "Plant Seeds";
pub const EMPTY_POT_ROW: &str = "Empty Pot";
pub const EXIT_ROW: &str = "Exit";

/// A stack of seeds in a safe.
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
    /// c2s 0x0FC.
    Sow { pot: GardeningPot, seed: SeedStack },
    /// c2s 0x0FE.
    Empty(GardeningPot),
}

/// One Gardening step: the Moogle lines to print in order, the request to
/// send, and the frame to show.
#[derive(Debug)]
pub struct GardeningStep {
    pub lines: Vec<&'static str>,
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
                let sown = GardeningPot::from_nums(&menu.view.nums)
                    .is_some_and(|pot| self.furniture.pot_is_sown(pot));
                self.garden_rows[usize::from(sown)] = choice.unwrap_or_default();
            }
        }
        let step = |lines: Vec<&'static str>, request, frame| {
            Advance::Gardening(GardeningStep {
                lines,
                request,
                frame,
            })
        };
        match action {
            GardeningAction::OpenPotList { container } => {
                let list = self.pot_list_menu(container, None);
                step(vec![POT_LIST_LINE], None, self.push(list))
            }
            GardeningAction::OpenPot(pot) => {
                let menu = self.pot_menu(pot);
                Advance::Frame(self.push(menu))
            }
            GardeningAction::Examine(pot) => {
                let line = if self.furniture.pot_is_sown(pot) {
                    EXAMINE_SOWN_LINE
                } else {
                    EXAMINE_EMPTY_LINE
                };
                let menu = self.pot_menu(pot);
                step(
                    vec![line],
                    Some(GardeningRequest::Examine(pot)),
                    self.set(menu),
                )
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
                Some(GardeningRequest::Sow { pot, seed }),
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
            MogHouseMenuLevel::GardeningPotList => {
                self.levels.truncate(1);
                let mut root = frame(self.levels.last()?);
                root.default_choice = root
                    .choices
                    .iter()
                    .position(|label| label == GARDENING_ROW)
                    .map(|row| row as u32);
                Some(Back::Frame(root))
            }
            MogHouseMenuLevel::GardeningPot
            | MogHouseMenuLevel::GardeningSowConfirm
            | MogHouseMenuLevel::GardeningEmptyConfirm => {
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

    /// plnt1 for an empty pot, plnt6 for a sown one. The cursor starts on the
    /// row last chosen in a pot menu of the same kind.
    fn pot_menu(&self, pot: GardeningPot) -> Menu {
        let sown = self.furniture.pot_is_sown(pot);
        let (label, action) = if sown {
            (EMPTY_POT_ROW, GardeningAction::AskEmpty(pot))
        } else {
            (PLANT_SEEDS_ROW, GardeningAction::PlantSeeds(pot))
        };
        let mut menu = mog_level(
            MogHouseMenuLevel::GardeningPot,
            vec![
                (
                    EXAMINE_ROW.to_string(),
                    Action::Gardening(GardeningAction::Examine(pot)),
                ),
                (label.to_string(), Action::Gardening(action)),
                (
                    EXIT_ROW.to_string(),
                    Action::Gardening(GardeningAction::PotList(pot)),
                ),
            ],
        );
        menu.view.nums = pot.to_nums().to_vec();
        menu.view.default_choice = Some(self.garden_rows[usize::from(sown)].min(2));
        menu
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

/// The seeds of `container` in slot order. An empty list has no rows.
fn seed_list_menu(pot: GardeningPot, container: u8, seeds: &[(u8, u16)]) -> Menu {
    let mut menu = mog_level(
        MogHouseMenuLevel::GardeningSeedList,
        seeds
            .iter()
            .map(|&(slot, item)| {
                let seed = SeedStack {
                    container,
                    slot,
                    item,
                };
                (
                    item_name(item),
                    Action::Gardening(GardeningAction::PickSeed { pot, seed }),
                )
            })
            .collect(),
    );
    menu.view.nums = pot
        .to_nums()
        .into_iter()
        .chain(std::iter::once(i32::from(container)))
        .chain(seeds.iter().map(|&(slot, _)| i32::from(slot)))
        .collect();
    menu.view.item_rows = seeds.iter().map(|&(_, item)| Some(item)).collect();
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
    fn examine_sends_0x0fd_and_the_line_follows_the_pot_state() {
        let mut s = session();
        let list = pot_list(&mut s);
        let menu = shown(row(&mut s, &list, "Brass Flowerpot"));
        assert_eq!(level(&menu), Some(MogHouseMenuLevel::GardeningPot));
        assert_eq!(menu.choices, [EXAMINE_ROW, PLANT_SEEDS_ROW, EXIT_ROW]);
        assert_eq!(menu.default_choice, Some(0));
        let examined = step(row(&mut s, &menu, EXAMINE_ROW));
        assert_eq!(examined.lines, [EXAMINE_EMPTY_LINE]);
        assert_eq!(examined.request, Some(GardeningRequest::Examine(POT)));
        assert_eq!(examined.frame.choices, menu.choices);

        s.furnishings_mut().apply_attr(&attr(1, 1, 217, &SOWN));
        let examined = step(row(&mut s, &menu, EXAMINE_ROW));
        assert_eq!(examined.lines, [EXAMINE_SOWN_LINE]);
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
            Some(GardeningRequest::Sow {
                pot: POT,
                seed: SeedStack {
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
        s.garden_rows[0] = 1;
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
}
