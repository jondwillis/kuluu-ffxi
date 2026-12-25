//! Config pages: the windows that the original Config category rows open.
//!
//! Each page is data: sections of typed fields bound to a [`ConfigKey`]. One
//! presenter draws any page, and one cursor model navigates it. The page owns
//! no setting. It reads [`ConfigFieldValues`] and writes [`ConfigFieldEdited`];
//! the host binds each key to the plugin that consumes it.
//!
//! Observed in the reference (docs/config-page-observations.md):
//! - Up and Down move between fields and wrap.
//! - On a choice row, Left and Right move the cursor between options, wrap,
//!   and do not apply. Enter applies the option under the cursor. An underline marks
//!   the applied option, which can differ from the cursor option.
//! - On a slider row, Enter grabs the slider. Left and Right then step it
//!   by one level, clamped at both ends, and the value applies at once.
//!   Left and Right do nothing on a slider that is not grabbed.
//! - Escape releases a grabbed slider and keeps its value. Escape on a field
//!   row closes the page and returns to the same Config category row.
//! - Each page remembers its cursor, also after other pages were open.
//! - The help line follows the field, and on a choice row the option, under
//!   the cursor.

mod key_assign;
mod keyboard_preview;
mod list;
mod list_pages;
mod list_presenter;
mod pages;
mod presenter;

use std::collections::BTreeMap;

use bevy::prelude::*;

pub use key_assign::{
    KeyAssignOutcome, KeyAssignScreen, KeyAssignTables, KeyAssignView, COMMANDS_BUTTON,
    DEFAULT_BUTTON, KEYBOARD_TITLE, MOVEMENT_BUTTON, RESET_QUESTION,
};
pub use keyboard_preview::KeyboardLayoutPreview;
pub use list::{
    system_level, system_level_follow, ListCursor, ListPage, ListPageCursors, ListRow, ListStates,
    STATE_CHIME, STATE_HOLD, STATE_MASK,
};
pub use list_presenter::ListPagePresenterPlugin;
pub(in crate::hud) use list_presenter::{row_label, row_tracking_px, spawn_title_text};
pub use presenter::{
    ConfigPagePointer, ConfigPagePointerSet, ConfigPagePresenterPlugin, ConfigPagePresenterSet,
    ConfigPageText, ConfigSliderTrack,
};

pub use kuluu_render_core::config_values::{ConfigFieldValues, ConfigKey};

pub use kuluu_render_ui::config_ids::ConfigPageId;

/// The page-table side of [`ConfigPageId`]: the page and list each id opens.
pub trait ConfigPageIdExt: Sized {
    /// The page a Config category row opens, if it has one. A category with
    /// a submenu opens the submenu instead.
    fn for_category(label: &str) -> Option<Self>;

    fn page(self) -> &'static ConfigPage;

    /// The row list, for the pages that are lists rather than fields.
    fn list(self) -> Option<&'static ListPage>;
}

impl ConfigPageIdExt for ConfigPageId {
    fn for_category(label: &str) -> Option<Self> {
        if crate::hud::config_submenu::ConfigSubmenuId::for_category(label).is_some() {
            return None;
        }
        Self::ALL
            .into_iter()
            .find(|page| page.page().category == label)
    }

    fn page(self) -> &'static ConfigPage {
        match self {
            Self::Gameplay => &pages::GAMEPLAY,
            Self::Misc => &pages::MISC,
            Self::Misc2 => &pages::MISC_2,
            Self::Misc3 => &pages::MISC_3,
            Self::Misc4 => &pages::MISC_4,
            Self::MouseCam => &pages::MOUSE_CAM,
            Self::Global => &pages::GLOBAL,
            Self::ChatFilters => &list_pages::CHAT_FILTERS_PAGE,
            Self::Effects => &list_pages::EFFECTS_PAGE,
            Self::WindowsShared => &crate::hud::config_submenu::WINDOWS_SHARED,
            Self::WindowsOne => &crate::hud::config_submenu::WINDOWS_ONE,
            Self::WindowsTwo => &crate::hud::config_submenu::WINDOWS_TWO,
        }
    }

    fn list(self) -> Option<&'static ListPage> {
        match self {
            Self::ChatFilters => Some(&list_pages::CHAT_FILTERS),
            Self::Effects => Some(&list_pages::EFFECTS),
            _ => None,
        }
    }
}

/// The page-table side of [`ConfigKey`]: the field, initial value and
/// admitted values that the Config pages define for each key.
pub trait ConfigKeyExt: Sized {
    /// Every key, in page and cursor order.
    fn all() -> impl Iterator<Item = Self>;

    fn from_name(name: &str) -> Option<Self>;

    /// The field that edits this key.
    fn field(self) -> Option<&'static ConfigField>;

    /// The value before any edit: the state the reference trial characters
    /// showed on their first visit.
    fn initial(self) -> u16;

    /// Clamps a stored value to the values the field can hold.
    fn admit(self, value: u16) -> Option<u16>;
}

impl ConfigKeyExt for ConfigKey {
    fn all() -> impl Iterator<Item = Self> {
        all_fields()
            .map(|field| field.key)
            .chain(list::keys())
            .chain([Self::PARTY_INVITATION_SOUND])
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::all().find(|key| key.name() == name)
    }

    fn field(self) -> Option<&'static ConfigField> {
        all_fields().find(|field| field.key == self)
    }

    fn initial(self) -> u16 {
        match (self.field(), list::row_for(self)) {
            (Some(field), _) => field.control.initial(),
            (None, Some((_, row))) => row.initial,
            (None, None) => 0,
        }
    }

    fn admit(self, value: u16) -> Option<u16> {
        // Set from the Party menu, not from a Config page field.
        if self == Self::PARTY_INVITATION_SOUND {
            return (value <= 7).then_some(value);
        }
        let Some(field) = self.field() else {
            let (_, row) = list::row_for(self)?;
            return row.states.admits(value).then_some(value);
        };
        match field.control {
            ConfigControl::Choice { options, .. } => options
                .iter()
                .any(|option| option.value == value)
                .then_some(value),
            ConfigControl::Slider(slider) => Some(value.clamp(slider.min, slider.max)),
            ConfigControl::Actions(_) => None,
        }
    }
}

fn all_fields() -> impl Iterator<Item = &'static ConfigField> {
    ConfigPageId::ALL
        .into_iter()
        .flat_map(|page| page.page().fields())
        .chain(crate::hud::config_submenu::list_fields())
}

/// An entry of the install's menu help table (`ffxi_dat::menu_text`
/// `MENU_HELP_FILE_ID`, `ROM/165/75.DAT` on the identified retail-2026-11 install).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpEntry(pub u16);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConfigPage {
    /// The Config category row that opens the page.
    pub category: &'static str,
    /// The window title. The help bar shows the category instead.
    pub title: &'static str,
    pub sections: &'static [ConfigSection],
}

impl ConfigPage {
    /// Every field in cursor order.
    pub fn fields(&'static self) -> impl Iterator<Item = &'static ConfigField> {
        self.sections.iter().flat_map(|section| section.fields)
    }

    pub fn field(&'static self, index: usize) -> Option<&'static ConfigField> {
        self.fields().nth(index)
    }

    pub fn field_count(&'static self) -> usize {
        self.sections
            .iter()
            .map(|section| section.fields.len())
            .sum()
    }
}

/// A bulleted heading and the fields under it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConfigSection {
    pub heading: &'static str,
    pub fields: &'static [ConfigField],
}

/// Where a field's label stands relative to its section heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelPlacement {
    /// On the heading line after a colon: "Controls : Auto-target during battle".
    AfterHeading,
    /// On the heading line, in the control column.
    BesideHeading,
    /// On its own line in the control column.
    OwnLine,
    /// At the control's left end: in place of a slider's Min mark, or
    /// before a choice row's options.
    AtControl,
    /// The section heading is the label; no other line shows it.
    Heading,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConfigField {
    pub key: ConfigKey,
    pub label: &'static str,
    pub placement: LabelPlacement,
    pub control: ConfigControl,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConfigControl {
    /// Options side by side. Enter applies one; an underline marks it.
    Choice {
        options: &'static [ChoiceOption],
        initial: u16,
        size: PillSize,
    },
    Slider(SliderSpec),
    /// Buttons side by side that act on Enter and hold no value.
    Actions(&'static [ChoiceOption]),
}

/// The width of a choice row's option pills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillSize {
    Wide,
    /// Short labels, such as the seven Auto-Disconnect times.
    Narrow,
    /// Round buttons with one character, such as Icon Type 1 and 2.
    Dot,
}

impl ConfigControl {
    pub const fn initial(self) -> u16 {
        match self {
            Self::Choice { initial, .. } => initial,
            Self::Slider(slider) => slider.initial,
            Self::Actions(_) => 0,
        }
    }

    /// The options a Left or Right press moves between.
    pub const fn options(self) -> Option<&'static [ChoiceOption]> {
        match self {
            Self::Choice { options, .. } | Self::Actions(options) => Some(options),
            Self::Slider(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChoiceOption {
    pub label: &'static str,
    /// The value the key holds while this option is applied.
    pub value: u16,
    pub help: HelpEntry,
    /// Drawn in grey. The cursor still rests on it and shows its help.
    pub greyed: bool,
}

impl ChoiceOption {
    pub const fn greyed(self) -> Self {
        Self {
            greyed: true,
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliderSpec {
    /// The lowest level. The fill is empty there.
    pub min: u16,
    /// The highest level. One Left or Right press moves one level.
    pub max: u16,
    pub initial: u16,
    pub help: HelpEntry,
    /// The Min and Max marks at the ends. Gamma sliders have none.
    pub end_marks: bool,
    /// Tint of a label drawn at the control: the red, green and blue gamma
    /// letters.
    pub label_tint: Option<LabelTint>,
    /// The level as a number at the right end of the label line, as on the
    /// Windows line-count sliders.
    pub value_text: bool,
    /// A name for each level, drawn after the Max mark, as the Background
    /// Aspect Ratio slider shows "(16:9)". Its length is `max + 1`.
    pub level_labels: Option<&'static [&'static str]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelTint {
    Red,
    Green,
    Blue,
}

/// [`ConfigFieldValues`] read through the page tables.
pub trait ConfigFieldValuesExt {
    /// The stored value of `key`, or its page-table initial value.
    fn get(&self, key: ConfigKey) -> u16;
}

impl ConfigFieldValuesExt for ConfigFieldValues {
    fn get(&self, key: ConfigKey) -> u16 {
        self.get_or(key, key.initial())
    }
}

/// A field edit from the page. The owner of `key` applies it.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigFieldEdited {
    pub key: ConfigKey,
    pub value: u16,
}

/// A page's cursor: the field, the option under the cursor on a choice row,
/// and whether a slider is grabbed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageCursor {
    pub field: usize,
    pub option: usize,
    pub grabbed: bool,
}

/// What a key press did to a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageOutcome {
    Stay,
    Edit(ConfigFieldEdited),
    /// Enter on an action button: the field's key and the button's value.
    Action(ConfigFieldEdited),
    Close,
}

/// A navigation key, after the host's bindings resolved it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageKey {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
}

/// Every page's cursor, kept while the page is closed.
#[derive(Resource, Debug, Clone, Default)]
pub struct ConfigPageCursors(BTreeMap<ConfigPageId, PageCursor>);

impl ConfigPageCursors {
    pub fn get(&self, page: ConfigPageId) -> PageCursor {
        self.0.get(&page).copied().unwrap_or_default()
    }

    pub fn get_mut(&mut self, page: ConfigPageId) -> &mut PageCursor {
        self.0.entry(page).or_default()
    }
}

/// Choice rows drawn disabled for now. Only the drawing changes: the cursor
/// still moves along the row and Enter still applies an option. The plugin
/// that owns a row's key adds and removes it.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct DisabledConfigRows(Vec<ConfigKey>);

impl DisabledConfigRows {
    pub fn contains(&self, key: ConfigKey) -> bool {
        self.0.contains(&key)
    }

    pub fn set(&mut self, key: ConfigKey, disabled: bool) {
        match (disabled, self.contains(key)) {
            (true, false) => self.0.push(key),
            (false, true) => self.0.retain(|row| *row != key),
            _ => {}
        }
    }
}

impl PageCursor {
    /// Applies one key. `values` gives the slider's current level.
    pub fn press(
        &mut self,
        page: &'static ConfigPage,
        values: &ConfigFieldValues,
        key: PageKey,
    ) -> PageOutcome {
        let count = page.field_count();
        if count == 0 {
            return if key == PageKey::Cancel {
                PageOutcome::Close
            } else {
                PageOutcome::Stay
            };
        }
        self.field = self.field.min(count - 1);
        let Some(field) = page.field(self.field) else {
            return PageOutcome::Stay;
        };
        if self.grabbed {
            let ConfigControl::Slider(slider) = field.control else {
                self.grabbed = false;
                return PageOutcome::Stay;
            };
            let level = values.get(field.key).clamp(slider.min, slider.max);
            let next = match key {
                PageKey::Left => level.saturating_sub(1).max(slider.min),
                PageKey::Right => (level + 1).min(slider.max),
                PageKey::Cancel | PageKey::Confirm => {
                    self.grabbed = false;
                    return PageOutcome::Stay;
                }
                PageKey::Up | PageKey::Down => return PageOutcome::Stay,
            };
            return if next == level {
                PageOutcome::Stay
            } else {
                PageOutcome::Edit(ConfigFieldEdited {
                    key: field.key,
                    value: next,
                })
            };
        }
        match key {
            PageKey::Up => self.move_to(page, (self.field + count - 1) % count),
            PageKey::Down => self.move_to(page, (self.field + 1) % count),
            PageKey::Left | PageKey::Right => {
                if let Some(options) = field.control.options() {
                    let count = options.len().max(1);
                    self.option = if key == PageKey::Left {
                        (self.option + count - 1) % count
                    } else {
                        (self.option + 1) % count
                    };
                }
            }
            PageKey::Confirm => match field.control {
                ConfigControl::Choice { options, .. } => {
                    // A greyed option ignores Enter
                    // (docs/software-keyboard-research-20261202.md s1).
                    if let Some(option) = options.get(self.option).filter(|o| !o.greyed) {
                        return PageOutcome::Edit(ConfigFieldEdited {
                            key: field.key,
                            value: option.value,
                        });
                    }
                }
                ConfigControl::Slider(_) => self.grabbed = true,
                ConfigControl::Actions(options) => {
                    if let Some(option) = options.get(self.option) {
                        return PageOutcome::Action(ConfigFieldEdited {
                            key: field.key,
                            value: option.value,
                        });
                    }
                }
            },
            PageKey::Cancel => return PageOutcome::Close,
        }
        PageOutcome::Stay
    }

    /// Between two choice rows the cursor keeps its option column, clamped
    /// to the new row. From a slider it lands on the first option, even
    /// where another option is applied.
    fn move_to(&mut self, page: &'static ConfigPage, field: usize) {
        let options = |index: usize| {
            page.field(index)
                .and_then(|f| f.control.options())
                .map(<[_]>::len)
        };
        self.option = match (options(self.field), options(field)) {
            (Some(_), Some(count)) => self.option.min(count.saturating_sub(1)),
            _ => 0,
        };
        self.field = field;
    }

    /// The help entry for the cursor position.
    pub fn help(&self, page: &'static ConfigPage) -> Option<HelpEntry> {
        let field = page.field(self.field)?;
        match field.control {
            ConfigControl::Slider(slider) => Some(slider.help),
            control => {
                let options = control.options()?;
                options
                    .get(self.option.min(options.len().saturating_sub(1)))
                    .map(|option| option.help)
            }
        }
    }
}

/// The top-bar title and help line while a page is open. `None` when no page
/// is open. The help bar shows it instead of the menu's own help.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigPageHelp(pub Option<(String, String)>);

/// The open page, from the menu stack, if it is a field page.
pub fn open_field_page(mode: &kuluu_render_ui::input_mode::InputMode) -> Option<ConfigPageId> {
    open_page(mode).filter(|page| page.list().is_none())
}

/// The open page, from the menu stack.
pub fn open_page(mode: &kuluu_render_ui::input_mode::InputMode) -> Option<ConfigPageId> {
    match mode {
        kuluu_render_ui::input_mode::InputMode::Menu(stack) => match stack.current()?.kind {
            kuluu_render_ui::input_mode::MenuKind::ConfigPage(page) => Some(page),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::pages::GAMEPLAY;
    use super::*;

    fn press(cursor: &mut PageCursor, values: &ConfigFieldValues, key: PageKey) -> PageOutcome {
        cursor.press(&GAMEPLAY, values, key)
    }

    #[test]
    fn gameplay_lists_the_reference_fields_in_order() {
        let labels: Vec<_> = GAMEPLAY.fields().map(|f| f.label).collect();
        assert_eq!(
            labels,
            [
                "Auto-target during battle",
                "Sound Effects Volume",
                "Music Volume",
                "R",
                "G",
                "B",
                "Sort",
                "Type",
            ]
        );
        assert_eq!(
            ConfigPageId::for_category("Gameplay"),
            Some(ConfigPageId::Gameplay)
        );
        assert_eq!(ConfigPageId::for_category("Gamepad"), None);
    }

    #[test]
    fn every_key_has_one_field() {
        for key in all_fields().map(|field| field.key) {
            let fields = all_fields().filter(|field| field.key == key).count();
            assert_eq!(fields, 1, "{key:?}");
            assert_eq!(ConfigKey::from_name(key.name()), Some(key));
        }
    }

    #[test]
    fn up_and_down_wrap_and_keep_the_option_column_between_choices() {
        let values = ConfigFieldValues::default();
        let mut cursor = PageCursor::default();
        press(&mut cursor, &values, PageKey::Right);
        assert_eq!(cursor.option, 1);
        press(&mut cursor, &values, PageKey::Up);
        assert_eq!((cursor.field, cursor.option), (7, 1), "Up wraps to Type 2");
        press(&mut cursor, &values, PageKey::Down);
        assert_eq!((cursor.field, cursor.option), (0, 1), "Down wraps to OFF");
        press(&mut cursor, &values, PageKey::Down);
        assert_eq!(cursor.field, 1);
        for _ in 0..5 {
            press(&mut cursor, &values, PageKey::Down);
        }
        assert_eq!((cursor.field, cursor.option), (6, 0), "from B to Sort ON");
    }

    #[test]
    fn a_choice_applies_only_on_confirm() {
        let values = ConfigFieldValues::default();
        let mut cursor = PageCursor::default();
        assert_eq!(
            press(&mut cursor, &values, PageKey::Right),
            PageOutcome::Stay
        );
        assert_eq!(
            press(&mut cursor, &values, PageKey::Right),
            PageOutcome::Stay
        );
        assert_eq!(cursor.option, 0, "the cursor wraps to the first option");
        press(&mut cursor, &values, PageKey::Left);
        assert_eq!(cursor.option, 1, "and back to the last");
        assert_eq!(
            press(&mut cursor, &values, PageKey::Confirm),
            PageOutcome::Edit(ConfigFieldEdited {
                key: ConfigKey::AUTO_TARGET,
                value: 0
            })
        );
        assert_eq!(cursor.help(&GAMEPLAY), Some(HelpEntry(156)));
    }

    #[test]
    fn animation_frame_rate_has_four_positions_opening_on_max() {
        let key = ConfigKey::new("animation_frame_rate");
        let ConfigControl::Slider(slider) = key.field().expect("Misc. 2 field").control else {
            panic!("Animation Frame Rate is a slider");
        };
        assert_eq!((slider.min, slider.max, slider.initial), (0, 3, 3));
        assert_eq!(key.initial(), 3);
        assert_eq!(key.admit(100), Some(3), "a legacy 0..100 value shows Max");
        assert_eq!(key.admit(0), Some(0));
    }

    #[test]
    fn character_models_has_26_positions_from_25_to_50() {
        let key = ConfigKey::new("character_models");
        let ConfigControl::Slider(slider) = key.field().expect("Misc. field").control else {
            panic!("Character Models Displayed is a slider");
        };
        assert_eq!((slider.min, slider.max, slider.initial), (25, 50, 50));
        assert_eq!(key.initial(), 50);
        assert_eq!(key.admit(100), Some(50), "a legacy 0..100 value shows 50");
        assert_eq!(key.admit(3), Some(25));
        let mut values = ConfigFieldValues::default();
        values.set(key, 25);
        let mut cursor = PageCursor {
            field: 4,
            grabbed: true,
            ..default()
        };
        let mut steps = 0;
        while let PageOutcome::Edit(edit) = cursor.press(&pages::MISC, &values, PageKey::Right) {
            values.set(edit.key, edit.value);
            steps += 1;
        }
        assert_eq!((steps, values.get(key)), (25, 50));
        assert_eq!(
            cursor.press(&pages::MISC, &values, PageKey::Left),
            PageOutcome::Edit(ConfigFieldEdited { key, value: 49 })
        );
    }

    #[test]
    fn a_slider_steps_only_while_grabbed_and_clamps() {
        let mut values = ConfigFieldValues::default();
        let mut cursor = PageCursor {
            field: 2,
            ..default()
        };
        assert_eq!(
            press(&mut cursor, &values, PageKey::Left),
            PageOutcome::Stay
        );
        press(&mut cursor, &values, PageKey::Confirm);
        assert!(cursor.grabbed);
        assert_eq!(
            press(&mut cursor, &values, PageKey::Right),
            PageOutcome::Stay,
            "full volume stays full"
        );
        let edit = press(&mut cursor, &values, PageKey::Left);
        assert_eq!(
            edit,
            PageOutcome::Edit(ConfigFieldEdited {
                key: ConfigKey::MUSIC_VOLUME,
                value: 99
            })
        );
        values.set(ConfigKey::MUSIC_VOLUME, 0);
        assert_eq!(
            press(&mut cursor, &values, PageKey::Left),
            PageOutcome::Stay
        );
        assert_eq!(
            press(&mut cursor, &values, PageKey::Down),
            PageOutcome::Stay
        );
        assert_eq!(cursor.field, 2, "a grabbed slider keeps the cursor");
    }

    #[test]
    fn escape_releases_a_grab_then_closes() {
        let values = ConfigFieldValues::default();
        let mut cursor = PageCursor {
            field: 1,
            ..default()
        };
        press(&mut cursor, &values, PageKey::Confirm);
        assert_eq!(
            press(&mut cursor, &values, PageKey::Cancel),
            PageOutcome::Stay
        );
        assert!(!cursor.grabbed);
        assert_eq!(
            press(&mut cursor, &values, PageKey::Cancel),
            PageOutcome::Close
        );
    }

    #[test]
    fn stored_values_are_admitted_only_when_the_field_can_hold_them() {
        assert_eq!(ConfigKey::INVENTORY_SORT_TYPE.admit(1), Some(1));
        assert_eq!(ConfigKey::INVENTORY_SORT_TYPE.admit(7), None);
        assert_eq!(ConfigKey::GAMMA_RED.admit(500), Some(100));
        assert_eq!(ConfigKey::GAMMA_RED.initial(), 50);
        assert_eq!(ConfigKey::AUTO_TARGET.initial(), 1);
    }

    fn labels(page: ConfigPageId) -> Vec<&'static str> {
        page.page().fields().map(|f| f.label).collect()
    }

    #[test]
    fn the_misc_and_camera_pages_list_the_reference_rows() {
        assert_eq!(
            labels(ConfigPageId::Misc2),
            [
                "Clipping Plane",
                "Footstep Effects",
                "Animation Frame Rate",
                "Keyboard Size",
                "Background Aspect Ratio",
                "Key Assignment",
                "Macro Palette Size",
                "Macro Palette Position",
            ]
        );
        let aspect = ConfigKey::new("background_aspect_ratio");
        let ConfigControl::Slider(slider) = ConfigPageId::Misc2
            .page()
            .fields()
            .find(|field| field.key == aspect)
            .unwrap()
            .control
        else {
            panic!("Background Aspect Ratio is a slider");
        };
        let ratios = slider.level_labels.expect("each level has a name");
        assert_eq!(ratios.len(), usize::from(slider.max) + 1);
        assert_eq!(ratios[usize::from(slider.initial)], "(16:9)");
        assert_eq!((ratios[0], ratios[5]), ("(4:3)", "(5:4)"));
        assert_eq!(
            labels(ConfigPageId::MouseCam),
            [
                "Mouse Control",
                "Screen Edge Panning",
                "Camera View",
                "Y Axis",
                "X Axis",
                "Y Axis",
                "X Axis",
            ]
        );
        for (category, page) in [
            ("Misc.", ConfigPageId::Misc),
            ("Misc. 3", ConfigPageId::Misc3),
            ("Misc. 4", ConfigPageId::Misc4),
            ("Mouse/Cam.", ConfigPageId::MouseCam),
            ("Global", ConfigPageId::Global),
        ] {
            assert_eq!(ConfigPageId::for_category(category), Some(page));
        }
        assert_eq!(ConfigPageId::MouseCam.page().title, "Mouse/Camera");
    }

    #[test]
    fn an_action_button_acts_and_holds_no_value() {
        let values = ConfigFieldValues::default();
        let page = ConfigPageId::Misc2.page();
        let mut cursor = PageCursor {
            field: 5,
            ..default()
        };
        cursor.press(page, &values, PageKey::Right);
        assert_eq!(
            cursor.press(page, &values, PageKey::Confirm),
            PageOutcome::Action(ConfigFieldEdited {
                key: ConfigKey::new("key_assignment"),
                value: 1
            })
        );
        assert_eq!(cursor.help(page), Some(HelpEntry(152)));
        assert_eq!(ConfigKey::new("key_assignment").admit(0), None);
        // Down from Default (third) to the two-option row clamps to Compact.
        cursor.press(page, &values, PageKey::Right);
        cursor.press(page, &values, PageKey::Down);
        assert_eq!((cursor.field, cursor.option), (6, 1));
    }

    #[test]
    fn a_greyed_option_takes_the_cursor_and_shows_its_help() {
        let values = ConfigFieldValues::default();
        let page = ConfigPageId::Misc4.page();
        let mut cursor = PageCursor::default();
        cursor.press(page, &values, PageKey::Left);
        assert_eq!(cursor.option, 2, "Left wraps to the greyed Compact");
        assert_eq!(cursor.help(page), Some(HelpEntry(148)));
        assert_eq!(
            cursor.press(page, &values, PageKey::Confirm),
            PageOutcome::Stay,
            "Enter on the greyed Compact applies nothing"
        );
    }

    #[test]
    fn disabled_rows_hold_each_key_once() {
        let term = ConfigKey::new("term_filter");
        let mut rows = DisabledConfigRows::default();
        rows.set(term, true);
        rows.set(term, true);
        assert!(rows.contains(term));
        rows.set(term, false);
        assert_eq!(rows, DisabledConfigRows::default());
    }
}
