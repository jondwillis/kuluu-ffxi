//! The Remodel levels of the Mog Menu: the second floor style list and its
//! question (docs/world-npc-mog-house-paired-observations-20261128.json). The
//! session sends the chosen style as c2s 0x0CB; the server answers with the
//! result line.

use kuluu_snapshot::{ChoiceColorRun, MogHouseMenuLevel};

use super::{
    frame, mog_level, Action, LocalMenuSession, Menu, CONFIRM_NO_ROW, CONFIRM_YES_ROW,
    DIALOG_COLOR_UNAVAILABLE, REMODEL_ROW,
};
use crate::state::DialogState;

/// The rows of the Remodel style list and their c2s styles. The reference lists
/// all five and draws Mog Patio dim without its design plan
/// (docs/world-npc-mog-house-paired-observations-20261128.json).
pub const NO_CHANGES_ROW: &str = "No changes";
pub const REMODEL_STYLE_ROWS: [(&str, u16); 4] = [
    (
        "San d'Orian style",
        ffxi_proto::map::myroom_remodel::SANDORIAN,
    ),
    ("Bastokan style", ffxi_proto::map::myroom_remodel::BASTOKAN),
    (
        "Windurstian style",
        ffxi_proto::map::myroom_remodel::WINDURSTIAN,
    ),
    ("Mog Patio", ffxi_proto::map::myroom_remodel::MOG_PATIO),
];

impl LocalMenuSession {
    /// Back to the Mog Menu with the Remodel row selected. `None`, with the
    /// menu cleared, when `/remodel` opened the style list by itself.
    pub(super) fn return_to_remodel_row(&mut self) -> Option<DialogState> {
        self.levels.truncate(1);
        let Some(root) = self
            .levels
            .last()
            .filter(|menu| menu.level == Some(MogHouseMenuLevel::Root))
        else {
            self.clear();
            return None;
        };
        let mut dialog = frame(root);
        dialog.default_choice = root
            .rows
            .iter()
            .position(|(label, _)| label == REMODEL_ROW)
            .map(|row| row as u32);
        Some(dialog)
    }

    /// Leaves the style list as the only level. The typed `/remodel` closes to
    /// the field and not to the Mog Menu
    /// (docs/charts/slash-commands-mog-house-words.md).
    pub(super) fn drop_menu_under_remodel(&mut self) {
        let list = self
            .levels
            .iter()
            .position(|menu| menu.level == Some(MogHouseMenuLevel::RemodelStyles));
        if let Some(list) = list {
            self.levels.drain(..list);
        }
    }
}

pub(super) fn unavailable_colour(label: &str, unavailable: bool) -> Vec<ChoiceColorRun> {
    if !unavailable {
        return Vec::new();
    }
    vec![ChoiceColorRun {
        start: 0,
        end: label.len() as u32,
        code: DIALOG_COLOR_UNAVAILABLE,
    }]
}

/// The style list. A Mog Patio row without its plan is dim and does nothing.
pub(super) fn remodel_menu(patio_plan: bool) -> Menu {
    let mut rows = vec![(NO_CHANGES_ROW.to_string(), Action::CloseRemodel)];
    let mut colors = vec![Vec::new()];
    for (label, style) in REMODEL_STYLE_ROWS {
        let locked = style == ffxi_proto::map::myroom_remodel::MOG_PATIO && !patio_plan;
        colors.push(unavailable_colour(label, locked));
        let action = if locked {
            Action::Inert
        } else {
            Action::AskRemodel(style)
        };
        rows.push((label.to_string(), action));
    }
    let mut menu = mog_level(MogHouseMenuLevel::RemodelStyles, rows);
    menu.view.colors = colors;
    menu
}

/// The remodel question. The cursor starts on No.
pub(super) fn remodel_confirm_menu(style: u16, patio_plan: bool) -> Menu {
    let mut menu = mog_level(
        MogHouseMenuLevel::RemodelConfirm,
        vec![
            (CONFIRM_YES_ROW.to_string(), Action::Remodel(style)),
            (CONFIRM_NO_ROW.to_string(), Action::KeepStyle),
        ],
    );
    menu.view.default_choice = Some(1);
    menu.view.nums = vec![i32::from(patio_plan)];
    menu
}

#[cfg(test)]
mod tests {
    use super::super::{Advance, Back};
    use super::*;
    use crate::state::MogMenuRow;

    fn pick(session: &mut LocalMenuSession, frame: &DialogState, label: &str) -> Advance {
        let row = frame
            .choices
            .iter()
            .position(|choice| choice == label)
            .unwrap_or_else(|| panic!("row `{label}` in {:?}", frame.choices));
        session.advance(Some(row as u32))
    }

    fn colour_code(frame: &DialogState, row: usize) -> Option<u8> {
        frame.choice_colors.get(row)?.first().map(|run| run.code)
    }

    #[test]
    fn remodel_is_dim_without_the_second_floor_away_or_while_open() {
        for (home, open, second_floor) in [
            (true, false, false),
            (false, false, true),
            (true, true, true),
        ] {
            let mut s = LocalMenuSession::new();
            s.set_house(home, open);
            s.set_remodel(second_floor, true);
            let root = s.open_mog_menu(None);
            let row = root.choices.iter().position(|c| c == REMODEL_ROW).unwrap();
            assert_eq!(colour_code(&root, row), Some(DIALOG_COLOR_UNAVAILABLE));
            let Advance::Frame(same) = pick(&mut s, &root, REMODEL_ROW) else {
                panic!("a dim row only redraws");
            };
            assert_eq!(same.choices, root.choices);
        }
    }

    #[test]
    fn remodel_lists_the_styles_and_sends_only_after_yes() {
        let mut s = LocalMenuSession::new();
        s.set_house(true, false);
        s.set_remodel(true, false);
        let root = s.open_mog_menu(None);
        let row = root.choices.iter().position(|c| c == REMODEL_ROW);
        assert_eq!(colour_code(&root, row.unwrap()), None);
        let Advance::Frame(list) = pick(&mut s, &root, REMODEL_ROW) else {
            panic!("Remodel opens the list");
        };
        assert_eq!(
            list.choices,
            [
                NO_CHANGES_ROW,
                "San d'Orian style",
                "Bastokan style",
                "Windurstian style",
                "Mog Patio"
            ]
        );
        assert_eq!(colour_code(&list, 4), Some(DIALOG_COLOR_UNAVAILABLE));
        assert_eq!(list.default_choice, Some(0), "the list opens on No changes");
        let Advance::Frame(ask) = pick(&mut s, &list, "Bastokan style") else {
            panic!("a style asks");
        };
        assert_eq!(ask.choices, [CONFIRM_YES_ROW, CONFIRM_NO_ROW]);
        assert_eq!(ask.default_choice, Some(1), "the cursor starts on No");
        let Advance::Frame(kept) = pick(&mut s, &ask, CONFIRM_NO_ROW) else {
            panic!("No goes back to the list");
        };
        assert_eq!(kept.choices, list.choices);
        assert_eq!(kept.default_choice, None, "No keeps the chosen style");
        s.back();
        let Advance::Frame(reopened) = pick(&mut s, &root, REMODEL_ROW) else {
            panic!("Remodel opens the list");
        };
        assert_eq!(reopened.default_choice, Some(0));
        let Advance::Frame(ask) = pick(&mut s, &kept, "Bastokan style") else {
            panic!("a style asks");
        };
        match pick(&mut s, &ask, CONFIRM_YES_ROW) {
            Advance::Remodel { style, frame } => {
                assert_eq!(style, ffxi_proto::map::myroom_remodel::BASTOKAN);
                let menu = frame.expect("the Mog Menu is beneath");
                assert_eq!(menu.default_choice.map(|r| r as usize), row);
            }
            _ => panic!("Yes sends the style"),
        }
    }

    /// The three ways out of the list that `/remodel` opens.
    #[test]
    fn the_typed_remodel_list_closes_to_the_field() {
        let open = || {
            let mut s = LocalMenuSession::new();
            s.set_house(true, false);
            s.set_remodel(true, false);
            s.open_mog_menu(None);
            let Some(Advance::Frame(list)) = s.take_root_row(MogMenuRow::Remodel) else {
                panic!("/remodel opens the list");
            };
            assert_eq!(list.choices[0], NO_CHANGES_ROW);
            assert_eq!(list.default_choice, Some(0));
            (s, list)
        };

        let (mut s, list) = open();
        assert!(matches!(
            pick(&mut s, &list, NO_CHANGES_ROW),
            Advance::Close
        ));
        assert!(!s.active());

        let (mut s, _) = open();
        assert!(matches!(s.back(), Back::Close));

        let (mut s, list) = open();
        let Advance::Frame(ask) = pick(&mut s, &list, "Bastokan style") else {
            panic!("a style asks");
        };
        let Advance::Frame(kept) = pick(&mut s, &ask, CONFIRM_NO_ROW) else {
            panic!("No goes back to the list");
        };
        assert_eq!(kept.choices, list.choices);
        let Advance::Frame(ask) = pick(&mut s, &kept, "Bastokan style") else {
            panic!("a style asks");
        };
        assert!(matches!(
            pick(&mut s, &ask, CONFIRM_YES_ROW),
            Advance::Remodel {
                style: ffxi_proto::map::myroom_remodel::BASTOKAN,
                frame: None
            }
        ));
        assert!(!s.active());
    }

    #[test]
    fn the_typed_remodel_opens_nothing_while_the_row_is_dim() {
        for (open, second_floor) in [(true, true), (false, false)] {
            let mut s = LocalMenuSession::new();
            s.set_house(true, open);
            s.set_remodel(second_floor, true);
            s.open_mog_menu(None);
            assert!(s.take_root_row(MogMenuRow::Remodel).is_none());
        }
    }

    #[test]
    fn the_design_plan_makes_the_patio_selectable() {
        let mut s = LocalMenuSession::new();
        s.set_house(true, false);
        s.set_remodel(true, true);
        let root = s.open_mog_menu(None);
        let Advance::Frame(list) = pick(&mut s, &root, REMODEL_ROW) else {
            panic!("Remodel opens the list");
        };
        assert_eq!(colour_code(&list, 4), None);
        let Advance::Frame(ask) = pick(&mut s, &list, "Mog Patio") else {
            panic!("the patio asks");
        };
        assert!(matches!(
            pick(&mut s, &ask, CONFIRM_YES_ROW),
            Advance::Remodel {
                style: ffxi_proto::map::myroom_remodel::MOG_PATIO,
                ..
            }
        ));
    }
}
