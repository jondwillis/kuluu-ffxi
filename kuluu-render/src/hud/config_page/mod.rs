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

mod presenter;

use std::collections::BTreeMap;

use bevy::prelude::*;

pub use presenter::{ConfigPagePresenterPlugin, ConfigPagePresenterSet, ConfigPageText};

/// A Config page that opens from a category row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConfigPageId {
    Gameplay,
}

impl ConfigPageId {
    pub const ALL: [Self; 1] = [Self::Gameplay];

    /// The page a Config category row opens, if it has one.
    pub fn for_category(label: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|page| page.page().category == label)
    }

    pub fn page(self) -> &'static ConfigPage {
        match self {
            Self::Gameplay => &GAMEPLAY,
        }
    }
}

/// A setting that a Config field edits. The host binds each key to its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConfigKey {
    AutoTarget,
    EffectsVolume,
    MusicVolume,
    GammaRed,
    GammaGreen,
    GammaBlue,
    InventorySort,
    InventorySortType,
}

impl ConfigKey {
    pub const ALL: [Self; 8] = [
        Self::AutoTarget,
        Self::EffectsVolume,
        Self::MusicVolume,
        Self::GammaRed,
        Self::GammaGreen,
        Self::GammaBlue,
        Self::InventorySort,
        Self::InventorySortType,
    ];

    /// The key's name in a settings file.
    pub const fn name(self) -> &'static str {
        match self {
            Self::AutoTarget => "auto_target",
            Self::EffectsVolume => "effects_volume",
            Self::MusicVolume => "music_volume",
            Self::GammaRed => "gamma_red",
            Self::GammaGreen => "gamma_green",
            Self::GammaBlue => "gamma_blue",
            Self::InventorySort => "inventory_sort",
            Self::InventorySortType => "inventory_sort_type",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.name() == name)
    }

    /// The field that edits this key.
    pub fn field(self) -> Option<&'static ConfigField> {
        ConfigPageId::ALL
            .into_iter()
            .flat_map(|page| page.page().fields())
            .find(|field| field.key == self)
    }

    /// The value before any edit: the state the reference trial characters
    /// showed on their first visit.
    pub fn initial(self) -> u16 {
        self.field().map_or(0, |field| field.control.initial())
    }

    /// Clamps a stored value to the values the field can hold.
    pub fn admit(self, value: u16) -> Option<u16> {
        let field = self.field()?;
        match field.control {
            ConfigControl::Choice { options, .. } => options
                .iter()
                .any(|option| option.value == value)
                .then_some(value),
            ConfigControl::Slider(slider) => Some(value.min(slider.max)),
        }
    }
}

/// An entry of the install's menu help table (`ffxi_dat::menu_text`
/// `MENU_HELP_FILE_ID`, `ROM/165/75.DAT` on the retail-2026-11 install).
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
    /// At the control's left end instead of the slider's Min mark.
    AtControl,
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
    /// Options side by side.
    Choice {
        options: &'static [ChoiceOption],
        initial: u16,
    },
    Slider(SliderSpec),
}

impl ConfigControl {
    pub const fn initial(self) -> u16 {
        match self {
            Self::Choice { initial, .. } => initial,
            Self::Slider(slider) => slider.initial,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChoiceOption {
    pub label: &'static str,
    /// The value the key holds while this option is applied.
    pub value: u16,
    pub help: HelpEntry,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SliderSpec {
    /// The highest level. One Left or Right press moves one level.
    pub max: u16,
    pub initial: u16,
    pub help: HelpEntry,
    /// The Min and Max marks at the ends. Gamma sliders have none.
    pub end_marks: bool,
    /// Tint of a label drawn at the control: the red, green and blue gamma
    /// letters.
    pub label_tint: Option<LabelTint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelTint {
    Red,
    Green,
    Blue,
}

/// One press steps a volume slider by about 1.9 px of a 192 px bar, so the
/// range has about 100 levels.
const VOLUME_LEVELS: u16 = 100;

const ON_OFF_AUTO_TARGET: &[ChoiceOption] = &[
    ChoiceOption {
        label: "ON",
        value: 1,
        help: HelpEntry(155),
    },
    ChoiceOption {
        label: "OFF",
        value: 0,
        help: HelpEntry(156),
    },
];

const SORT: &[ChoiceOption] = &[
    ChoiceOption {
        label: "ON",
        value: 1,
        help: HelpEntry(671),
    },
    ChoiceOption {
        label: "OFF",
        value: 0,
        help: HelpEntry(672),
    },
];

const SORT_TYPE: &[ChoiceOption] = &[
    ChoiceOption {
        label: "Type 1",
        value: 0,
        help: HelpEntry(988),
    },
    ChoiceOption {
        label: "Type 2",
        value: 1,
        help: HelpEntry(989),
    },
];

const fn volume(key: ConfigKey, label: &'static str, help: u16) -> ConfigField {
    ConfigField {
        key,
        label,
        placement: LabelPlacement::OwnLine,
        control: ConfigControl::Slider(SliderSpec {
            max: VOLUME_LEVELS,
            initial: VOLUME_LEVELS,
            help: HelpEntry(help),
            end_marks: true,
            label_tint: None,
        }),
    }
}

/// Gamma sliders open at half fill; 50 presses empty the red one.
const fn gamma(key: ConfigKey, label: &'static str, tint: LabelTint, help: u16) -> ConfigField {
    ConfigField {
        key,
        label,
        placement: LabelPlacement::AtControl,
        control: ConfigControl::Slider(SliderSpec {
            max: VOLUME_LEVELS,
            initial: VOLUME_LEVELS / 2,
            help: HelpEntry(help),
            end_marks: false,
            label_tint: Some(tint),
        }),
    }
}

/// The reference Gameplay page: rows, labels and option sets from
/// docs/feature-census-october-config-controls.json.
pub static GAMEPLAY: ConfigPage = ConfigPage {
    category: "Gameplay",
    title: "Game Settings",
    sections: &[
        ConfigSection {
            heading: "Controls",
            fields: &[ConfigField {
                key: ConfigKey::AutoTarget,
                label: "Auto-target during battle",
                placement: LabelPlacement::AfterHeading,
                control: ConfigControl::Choice {
                    options: ON_OFF_AUTO_TARGET,
                    initial: 1,
                },
            }],
        },
        ConfigSection {
            heading: "Sound",
            fields: &[
                ConfigField {
                    placement: LabelPlacement::BesideHeading,
                    ..volume(ConfigKey::EffectsVolume, "Sound Effects Volume", 159)
                },
                volume(ConfigKey::MusicVolume, "Music Volume", 160),
            ],
        },
        ConfigSection {
            heading: "Gamma Adjustment",
            fields: &[
                gamma(ConfigKey::GammaRed, "R", LabelTint::Red, 162),
                gamma(ConfigKey::GammaGreen, "G", LabelTint::Green, 163),
                gamma(ConfigKey::GammaBlue, "B", LabelTint::Blue, 164),
            ],
        },
        ConfigSection {
            heading: "Inventory",
            fields: &[
                ConfigField {
                    key: ConfigKey::InventorySort,
                    label: "Sort",
                    placement: LabelPlacement::OwnLine,
                    control: ConfigControl::Choice {
                        options: SORT,
                        initial: 0,
                    },
                },
                ConfigField {
                    key: ConfigKey::InventorySortType,
                    label: "Type",
                    placement: LabelPlacement::OwnLine,
                    control: ConfigControl::Choice {
                        options: SORT_TYPE,
                        initial: 0,
                    },
                },
            ],
        },
    ],
};

/// The current value of every key, as the owners report it. The host writes
/// it before the presenter runs; a key it does not report shows its initial
/// value.
#[derive(Resource, Debug, Clone, Default, PartialEq)]
pub struct ConfigFieldValues(BTreeMap<ConfigKey, u16>);

impl ConfigFieldValues {
    pub fn get(&self, key: ConfigKey) -> u16 {
        self.0.get(&key).copied().unwrap_or_else(|| key.initial())
    }

    pub fn set(&mut self, key: ConfigKey, value: u16) {
        self.0.insert(key, value);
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
            let level = values.get(field.key).min(slider.max);
            let next = match key {
                PageKey::Left => level.saturating_sub(1),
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
                if let ConfigControl::Choice { options, .. } = field.control {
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
                    if let Some(option) = options.get(self.option) {
                        return PageOutcome::Edit(ConfigFieldEdited {
                            key: field.key,
                            value: option.value,
                        });
                    }
                }
                ConfigControl::Slider(_) => self.grabbed = true,
            },
            PageKey::Cancel => return PageOutcome::Close,
        }
        PageOutcome::Stay
    }

    /// Between two choice rows the cursor keeps its option column, clamped
    /// to the new row. From a slider it lands on the first option, even
    /// where another option is applied.
    fn move_to(&mut self, page: &'static ConfigPage, field: usize) {
        let options = |index: usize| match page.field(index).map(|f| f.control) {
            Some(ConfigControl::Choice { options, .. }) => Some(options.len()),
            _ => None,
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
            ConfigControl::Choice { options, .. } => options
                .get(self.option.min(options.len().saturating_sub(1)))
                .map(|option| option.help),
            ConfigControl::Slider(slider) => Some(slider.help),
        }
    }
}

/// The top-bar title and help line while a page is open. `None` when no page
/// is open. The help bar shows it instead of the menu's own help.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigPageHelp(pub Option<(String, String)>);

/// The open page, from the menu stack.
pub fn open_page(mode: &crate::input_mode::InputMode) -> Option<ConfigPageId> {
    match mode {
        crate::input_mode::InputMode::Menu(stack) => match stack.current()?.kind {
            crate::input_mode::MenuKind::ConfigPage(page) => Some(page),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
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
        for key in ConfigKey::ALL {
            let fields = ConfigPageId::ALL
                .into_iter()
                .flat_map(|page| page.page().fields())
                .filter(|field| field.key == key)
                .count();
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
                key: ConfigKey::AutoTarget,
                value: 0
            })
        );
        assert_eq!(cursor.help(&GAMEPLAY), Some(HelpEntry(156)));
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
                key: ConfigKey::MusicVolume,
                value: 99
            })
        );
        values.set(ConfigKey::MusicVolume, 0);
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
        assert_eq!(ConfigKey::InventorySortType.admit(1), Some(1));
        assert_eq!(ConfigKey::InventorySortType.admit(7), None);
        assert_eq!(ConfigKey::GammaRed.admit(500), Some(100));
        assert_eq!(ConfigKey::GammaRed.initial(), 50);
        assert_eq!(ConfigKey::AutoTarget.initial(), 1);
    }
}
