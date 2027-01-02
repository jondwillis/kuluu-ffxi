//! Root menu composition from the earlier executable UI audit.
//!
//! This model owns row identity and paging only. Feature actions and input
//! arbitration remain with their existing owners (kuluu-next-7m8.30).
use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

use super::menu::DynamicMenu;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

pub(crate) const ROOT_PAGE_1_LEN: usize = 12;
pub(crate) const ROOT_ENTRIES: &[&str] = &[
    "Status",
    "Equipment",
    "Magic",
    "Items",
    "Synthesis",
    "Abilities",
    "Party",
    "Trade",
    "Search",
    "Linkshell",
    "Region Info",
    "Map",
    "Missions",
    "Quests",
    "Key Items",
    "View House",
    "Bazaar",
    "Macros",
    "Config",
    "Help Desk",
    "Current Time",
    "Communication",
    "Shut Down",
    "Log Out",
];

/// Selects menu rows, without asserting fidelity of their feature handlers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CommandMenuProfile {
    #[default]
    Baseline,
    Enhanced,
}

impl std::str::FromStr for CommandMenuProfile {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "baseline" => Ok(Self::Baseline),
            "enhanced" => Ok(Self::Enhanced),
            _ => Err("menu profile must be baseline or enhanced"),
        }
    }
}

/// Configure with `CommandMenuPlugins.build().set(CommandMenuModelPlugin { profile })`.
#[derive(Default)]
pub struct CommandMenuPlugins;

impl PluginGroup for CommandMenuPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(CommandMenuModelPlugin::default())
            .add(CommandMenuMemoryPlugin)
            .add(super::menu_navigation::MenuNavigationPlugin)
            .add(super::macro_menu::MacroMenuMemoryPlugin)
            .add(super::party_menu::PartyMenuPlugin)
            .add(super::status_text::StatusTextPlugin)
            .add(super::session_exit_prompt::SessionExitPromptPlugin)
    }
}

/// Reopening Search restores its row, and Config its category row. The Commands root row belongs
/// to the host's `CommandsRowMemoryPlugin` (player-close semantics, page-one restore); a second
/// owner here restored the flat row over its page-one restore (kuluu-next-vxne.56). Hosts order
/// [`CommandMenuMemorySet`] after the menu opens and before menu keys run.
pub struct CommandMenuMemoryPlugin;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommandMenuMemorySet;

/// Rows remembered for submenus of the Commands menu.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RootMenuMemory {
    /// Last Search row while Search was on top.
    pub search_row: usize,
    /// Last Config category row while Config was on top. The reference
    /// reopened the category list on the page last used.
    pub config_row: usize,
}

impl Plugin for CommandMenuMemoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RootMenuMemory>().add_systems(
            Update,
            (remember_search_row, remember_config_row).in_set(CommandMenuMemorySet),
        );
    }
}

fn remember_search_row(
    mut mode: ResMut<InputMode>,
    mut memory: ResMut<RootMenuMemory>,
    mut was_on_top: Local<bool>,
) {
    let opened = !*was_on_top;
    let on_top = match mode.bypass_change_detection() {
        InputMode::Menu(stack) => stack.current().filter(|l| l.kind == MenuKind::Search),
        _ => None,
    };
    let Some(level) = on_top else {
        *was_on_top = false;
        return;
    };
    *was_on_top = true;
    let cursor = level.cursor;
    if opened && cursor == 0 {
        let restored = memory.search_row.min(super::menu::SEARCH_ENTRIES.len() - 1);
        if restored != 0 {
            if let InputMode::Menu(stack) = &mut *mode {
                if let Some(level) = stack.current_mut() {
                    level.cursor = restored;
                }
            }
        }
        return;
    }
    memory.search_row = cursor;
}

fn remember_config_row(
    mut mode: ResMut<InputMode>,
    mut memory: ResMut<RootMenuMemory>,
    mut was_on_top: Local<bool>,
) {
    let opened = !*was_on_top;
    let on_top = match mode.bypass_change_detection() {
        InputMode::Menu(stack) => stack.current().filter(|l| l.kind == MenuKind::Config),
        _ => None,
    };
    let Some(level) = on_top else {
        *was_on_top = false;
        return;
    };
    *was_on_top = true;
    let cursor = level.cursor;
    if opened && cursor == 0 {
        let restored = memory
            .config_row
            .min(super::menu::CONFIG_CATEGORY_ENTRIES.len() - 1);
        if restored != 0 {
            if let InputMode::Menu(stack) = &mut *mode {
                if let Some(level) = stack.current_mut() {
                    level.cursor = restored;
                }
            }
        }
        return;
    }
    memory.config_row = cursor;
}

/// Selects a fixed profile. Contextual rows follow the current scene snapshot.
#[derive(Default)]
pub struct CommandMenuModelPlugin {
    pub profile: CommandMenuProfile,
}

impl Plugin for CommandMenuModelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DynamicMenu>();
        app.world_mut().resource_mut::<DynamicMenu>().root = RootMenuModel::new(self.profile);
        app.add_systems(
            Update,
            project_root_context
                .in_set(CommandMenuContextSet)
                .before(super::menu::update_main_menu)
                .before(super::menu::refresh_dynamic_menu_rows)
                .before(super::menu_help_bar::MenuHelpContentSet)
                .before(CommandMenuMemorySet),
        );
    }
}

/// Hosts order input after contextual labels are projected from the ingested snapshot.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandMenuContextSet;

/// The dialog integration can accept the contextual house command.
#[derive(Resource, Default)]
pub struct MogHouseMenuAvailable;

fn project_root_context(
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    house_menu: Option<Res<MogHouseMenuAvailable>>,
    status_text: Option<Res<crate::hud::status_text::StatusText>>,
    mut dynamic: ResMut<DynamicMenu>,
) {
    let snapshot = scene.as_ref().map(|s| &s.snapshot);
    let label = if house_menu.is_some() && snapshot.is_some_and(|s| s.self_in_mog_house()) {
        HOUSE_ROW
    } else {
        "Map"
    };
    if dynamic.root.entries[11] != label {
        dynamic.root.entries[11] = label;
    }
    let refusal = snapshot
        .is_some_and(|s| s.self_in_another_mog_house() || s.self_house_record_pending())
        .then(|| {
            status_text
                .and_then(|text| text.help.get(HOUSE_REFUSAL_HELP).map(str::to_owned))
                .unwrap_or_default()
        });
    if dynamic.root.house_refusal != refusal {
        dynamic.root.house_refusal = refusal;
    }
}

const HOUSE_ROW: &str = "Mog House";
const EQUIPMENT_ROW: usize = 1;
/// The row that replaces Equipment for a monipulator.
pub const CUSTOMIZATION_ROW: &str = "Customization";
/// Rows the reference draws dim for a monipulator
/// (docs/monstrosity-paired-observations-20261202.json step 3).
const MONIPULATOR_DIM_ROWS: [&str; 2] = ["Synthesis", "Party"];
/// Entry of the menu help table that refuses the Mog House row to a visitor,
/// and to the owner before the own house record arrives.
const HOUSE_REFUSAL_HELP: u16 = 42;

/// The Abilities row of the monipulator's main menu.
const MONIPULATOR_ABILITIES_HELP: &str = "Display monster skills and abilities.";

#[derive(Debug, Clone)]
pub(crate) struct RootMenuModel {
    entries: Vec<&'static str>,
    config_entries: Vec<&'static str>,
    page_hint: bool,
    /// The help line of the Mog House row while it is refused: in another
    /// player's house, or before the own house record. Empty without an install.
    house_refusal: Option<String>,
    /// The monipulator rows are on show: Synthesis and Party are refused.
    monipulator: bool,
}

impl Default for RootMenuModel {
    fn default() -> Self {
        Self::new(CommandMenuProfile::Baseline)
    }
}

impl RootMenuModel {
    pub(crate) fn new(profile: CommandMenuProfile) -> Self {
        let entries = ROOT_ENTRIES
            .iter()
            .copied()
            .chain(
                (profile == CommandMenuProfile::Enhanced && cfg!(feature = "debug-menu"))
                    .then_some("Debug"),
            )
            .collect();
        let mut config_entries = super::menu::CONFIG_CATEGORY_ENTRIES.to_vec();
        if profile == CommandMenuProfile::Enhanced {
            config_entries.push("Graphics");
        }
        Self {
            entries,
            config_entries,
            page_hint: profile == CommandMenuProfile::Enhanced,
            house_refusal: None,
            monipulator: false,
        }
    }

    /// The refusal help when `label` is the refused Mog House row.
    pub(crate) fn house_refusal(&self, label: &str) -> Option<&str> {
        self.house_refusal.as_deref().filter(|_| label == HOUSE_ROW)
    }

    /// The help line that replaces the usual one of `label` in this state.
    pub(crate) fn help_override(&self, label: &str) -> Option<&str> {
        let monster = self.monipulator && label == "Abilities";
        self.house_refusal(label)
            .or(monster.then_some(MONIPULATOR_ABILITIES_HELP))
    }

    /// Whether the monipulator rows refuse `label`.
    pub(crate) fn monipulator_refusal(&self, label: &str) -> bool {
        self.monipulator && MONIPULATOR_DIM_ROWS.contains(&label)
    }

    /// The reference help bar never draws a page-key hint, so only the enhanced profile does.
    pub(crate) fn page_hint(&self) -> bool {
        self.page_hint
    }

    pub(crate) fn entries(&self) -> &[&'static str] {
        &self.entries
    }

    pub(crate) fn config_entries(&self) -> &[&'static str] {
        &self.config_entries
    }

    pub(crate) fn page_bounds(&self, cursor: usize) -> (usize, usize) {
        if cursor < ROOT_PAGE_1_LEN {
            (0, ROOT_PAGE_1_LEN)
        } else {
            (ROOT_PAGE_1_LEN, self.entries.len())
        }
    }

    pub(crate) fn other_page_cursor(&self, cursor: usize) -> usize {
        let (start, end) = self.page_bounds(cursor);
        let row = cursor.min(end - 1) - start;
        let (other_start, other_end) = if start == 0 {
            self.page_bounds(ROOT_PAGE_1_LEN)
        } else {
            self.page_bounds(0)
        };
        other_start + row.min(other_end - other_start - 1)
    }

    pub(crate) fn page_number(&self, cursor: usize) -> usize {
        if cursor < ROOT_PAGE_1_LEN {
            1
        } else {
            2
        }
    }

    pub(crate) fn page_count(&self) -> usize {
        2
    }
}

impl DynamicMenu {
    pub fn root_page_bounds(&self, cursor: usize) -> (usize, usize) {
        self.root.page_bounds(cursor)
    }

    pub fn root_other_page_cursor(&self, cursor: usize) -> usize {
        self.root.other_page_cursor(cursor)
    }

    pub fn root_entry_at(&self, cursor: usize) -> Option<&'static str> {
        self.root.entries().get(cursor).copied()
    }

    pub fn has_monipulator_root(&self) -> bool {
        self.root.monipulator
    }

    /// Swaps in the monipulator rows of the main menu. The Customization
    /// feature owns the call; without it the rows never change.
    pub fn set_monipulator_root(&mut self, monipulator: bool) {
        self.root.monipulator = monipulator;
        self.root.entries[EQUIPMENT_ROW] = if monipulator {
            CUSTOMIZATION_ROW
        } else {
            ROOT_ENTRIES[EQUIPMENT_ROW]
        };
    }
}

/// Baseline rows for inventory tools. Runtime consumers use `entry_label`.
pub fn root_entries() -> &'static [&'static str] {
    ROOT_ENTRIES
}

/// Baseline geometry; runtime consumers use the selected `DynamicMenu` model.
pub fn root_page_bounds(cursor: usize) -> (usize, usize) {
    RootMenuModel::default().page_bounds(cursor)
}

pub fn root_other_page_cursor(cursor: usize) -> usize {
    RootMenuModel::default().other_page_cursor(cursor)
}

/// Missing screens remain visible and inert in either composition.
pub fn root_entry_disabled(label: &str) -> bool {
    matches!(
        label,
        "Synthesis"
            | "Linkshell"
            | "Region Info"
            | "Missions"
            | "Quests"
            | "View House"
            | "Bazaar"
            | "Help Desk"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu::{entry_count, entry_label, DynamicMenuAction, DynamicMenuRow};
    use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

    #[test]
    fn the_house_row_is_refused_in_another_players_house() {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<MogHouseMenuAvailable>()
            .add_plugins(CommandMenuModelPlugin {
                profile: CommandMenuProfile::Baseline,
            });
        app.insert_resource(crate::hud::status_text::StatusText {
            help: crate::hud::status_text::test_table(&[(HOUSE_REFUSAL_HELP, "Refused.")]),
            ..Default::default()
        });
        let snapshot = &mut app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot;
        snapshot.myroom = Some(kuluu_snapshot::MyRoom {
            model: 1,
            sub_map: 0,
        });
        snapshot.mh_guest = Some(true);
        app.update();
        let dynamic = app.world().resource::<DynamicMenu>();
        assert!(dynamic.root_entry_disabled_at(11));
        assert_eq!(dynamic.root.house_refusal(HOUSE_ROW), Some("Refused."));
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .mh_guest = Some(false);
        app.update();
        let dynamic = app.world().resource::<DynamicMenu>();
        assert!(!dynamic.root_entry_disabled_at(11));
        assert_eq!(dynamic.root.house_refusal(HOUSE_ROW), None);
        let snapshot = &mut app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot;
        snapshot.mh_guest = None;
        snapshot.zone_id = Some(230);
        app.update();
        assert!(app
            .world()
            .resource::<DynamicMenu>()
            .root_entry_disabled_at(11));
    }

    #[test]
    fn reopening_config_restores_the_last_category_row() {
        let mut app = App::new();
        app.init_resource::<RootMenuMemory>()
            .insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Config)))
            .add_systems(Update, remember_config_row);
        app.update();
        let set_cursor = |app: &mut App, cursor: usize| {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                unreachable!()
            };
            stack.current_mut().unwrap().cursor = cursor;
        };
        set_cursor(&mut app, 6);
        app.update();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Menu(MenuStack::direct(MenuKind::Config));
        app.update();
        let mode = app.world().resource::<InputMode>();
        let InputMode::Menu(stack) = mode else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().cursor, 6);
    }

    #[test]
    fn house_context_projects_one_stable_row_and_requires_its_provider() {
        for profile in [CommandMenuProfile::Baseline, CommandMenuProfile::Enhanced] {
            let mut app = App::new();
            app.init_resource::<kuluu_render_core::snapshot::SceneState>()
                .add_plugins(CommandMenuModelPlugin { profile });
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .myroom = Some(kuluu_snapshot::MyRoom {
                model: 1,
                sub_map: 0,
            });
            app.update();
            assert_eq!(
                entry_label(MenuKind::Root, 11, app.world().resource::<DynamicMenu>()),
                "Map"
            );
            app.init_resource::<MogHouseMenuAvailable>();
            app.update();
            let dynamic = app.world().resource::<DynamicMenu>();
            assert_eq!(entry_label(MenuKind::Root, 11, dynamic), "Mog House");
            assert_eq!(dynamic.root.other_page_cursor(11), 23);
            assert_eq!(&dynamic.root.entries()[..11], &ROOT_ENTRIES[..11]);
            assert_eq!(&dynamic.root.entries()[12..24], &ROOT_ENTRIES[12..24]);
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .myroom = None;
            app.update();
            assert_eq!(
                entry_label(MenuKind::Root, 11, app.world().resource::<DynamicMenu>()),
                "Map"
            );
        }
    }

    #[test]
    fn profiles_share_observed_rows_without_duplicate_extensions_or_losing_dynamic_rows() {
        for profile in [CommandMenuProfile::Baseline, CommandMenuProfile::Enhanced] {
            let mut app = App::new();
            app.init_resource::<DynamicMenu>();
            app.world_mut()
                .resource_mut::<DynamicMenu>()
                .rows
                .push(DynamicMenuRow {
                    label: "Existing spell".into(),
                    action: DynamicMenuAction::CastSpell { spell_id: 1 },
                });
            app.add_plugins(
                CommandMenuPlugins
                    .build()
                    .set(CommandMenuModelPlugin { profile }),
            );
            let dynamic = app.world().resource::<DynamicMenu>();
            assert_eq!(&dynamic.root.entries()[..24], ROOT_ENTRIES);
            assert_eq!(dynamic.rows.len(), 1);
            assert_eq!(entry_count(MenuKind::Magic, dynamic, false), 1);
            assert_eq!(entry_label(MenuKind::Root, 20, dynamic), "Current Time");
            let extensions = &dynamic.root.entries()[24..];
            assert!(!extensions.contains(&"Graphics"));
            assert_eq!(
                dynamic.root.config_entries().contains(&"Graphics"),
                profile == CommandMenuProfile::Enhanced
            );
            #[cfg(feature = "debug-menu")]
            assert_eq!(
                extensions.contains(&"Debug"),
                profile == CommandMenuProfile::Enhanced
            );
            let unique: std::collections::HashSet<_> = dynamic.root.entries().iter().collect();
            assert_eq!(unique.len(), entry_count(MenuKind::Root, dynamic, false));
        }
    }

    /// docs/static-alias-reaudit-b0b-survey-8d0c-w66-20261208.json: the reference lists
    /// 14 categories ending in Advanced. Graphics is a port addition.
    #[test]
    fn baseline_config_lists_the_reference_categories_and_enhanced_adds_graphics() {
        let baseline = RootMenuModel::default();
        assert_eq!(
            baseline.config_entries(),
            crate::hud::menu::CONFIG_CATEGORY_ENTRIES
        );
        assert_eq!(baseline.config_entries().len(), 14);
        assert_eq!(baseline.config_entries().last(), Some(&"Advanced"));
        let enhanced = RootMenuModel::new(CommandMenuProfile::Enhanced);
        assert_eq!(
            enhanced.config_entries(),
            [baseline.config_entries(), &["Graphics"]].concat()
        );
    }

    #[test]
    fn observed_search_switch_preserves_row_and_extension_return_is_bounded() {
        let baseline = RootMenuModel::default();
        assert_eq!(baseline.other_page_cursor(8), 20);
        // Reverse/other rows are a defined native policy, pending executable comparison.
        for row in 0..12 {
            assert_eq!(baseline.other_page_cursor(row), row + 12);
            assert_eq!(baseline.other_page_cursor(row + 12), row);
        }
        let enhanced = RootMenuModel::new(CommandMenuProfile::Enhanced);
        for cursor in 24..enhanced.entries().len() {
            assert_eq!(enhanced.other_page_cursor(cursor), 11);
        }
    }

    fn memory_app() -> App {
        let mut app = App::new();
        app.insert_resource(InputMode::World)
            .add_plugins(CommandMenuPlugins);
        app
    }

    fn open(app: &mut App) {
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Menu(kuluu_render_ui::input_mode::MenuStack::root());
        app.update();
    }

    fn root_cursor(app: &App) -> Option<usize> {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.levels.first().map(|l| l.cursor),
            _ => None,
        }
    }

    fn set_root_cursor(app: &mut App, cursor: usize) {
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.levels[0].cursor = cursor;
        }
        app.update();
    }

    fn close(app: &mut App) {
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
    }

    #[test]
    fn reopening_search_restores_its_row() {
        let mut app = memory_app();
        open(&mut app);
        let push_search = |app: &mut App| {
            if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
                stack.push(MenuKind::Search);
            }
            app.update();
        };
        let search_cursor = |app: &App| match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.current().map(|l| (l.kind, l.cursor)),
            _ => None,
        };
        push_search(&mut app);
        assert_eq!(search_cursor(&app), Some((MenuKind::Search, 0)));
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = 16;
        }
        app.update();
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.pop();
        }
        app.update();
        push_search(&mut app);
        assert_eq!(
            search_cursor(&app),
            Some((MenuKind::Search, 16)),
            "Edit Comment"
        );
    }

    #[test]
    fn omitting_memory_keeps_the_first_row() {
        let mut app = App::new();
        app.insert_resource(InputMode::World).add_plugins(
            CommandMenuPlugins
                .build()
                .disable::<CommandMenuMemoryPlugin>(),
        );
        open(&mut app);
        set_root_cursor(&mut app, 2);
        close(&mut app);
        open(&mut app);
        assert_eq!(root_cursor(&app), Some(0));
        assert!(app.world().get_resource::<RootMenuMemory>().is_none());
    }

    #[test]
    fn omitted_model_plugin_leaves_baseline_and_unrelated_data_available() {
        let mut app = App::new();
        app.init_resource::<DynamicMenu>();
        app.add_plugins(
            CommandMenuPlugins
                .build()
                .disable::<CommandMenuModelPlugin>(),
        );
        assert_eq!(
            app.world().resource::<DynamicMenu>().root.entries(),
            ROOT_ENTRIES
        );
        assert!("unknown".parse::<CommandMenuProfile>().is_err());
    }
}
