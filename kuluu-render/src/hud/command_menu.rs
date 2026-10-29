//! Root menu composition from the earlier executable UI audit.
//!
//! This model owns row identity and paging only. Feature actions and input
//! arbitration remain with their existing owners (kuluu-next-7m8.30).
use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

use super::menu::DynamicMenu;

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
        PluginGroupBuilder::start::<Self>().add(CommandMenuModelPlugin::default())
    }
}

/// Installs one immutable root model before startup; runtime switching is unsupported.
#[derive(Default)]
pub struct CommandMenuModelPlugin {
    pub profile: CommandMenuProfile,
}

impl Plugin for CommandMenuModelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DynamicMenu>();
        app.world_mut().resource_mut::<DynamicMenu>().root = RootMenuModel::new(self.profile);
    }
}

#[derive(Debug, Clone)]
pub(crate) struct RootMenuModel {
    entries: Vec<&'static str>,
}

impl Default for RootMenuModel {
    fn default() -> Self {
        Self::new(CommandMenuProfile::Baseline)
    }
}

impl RootMenuModel {
    fn new(profile: CommandMenuProfile) -> Self {
        let mut entries = ROOT_ENTRIES.to_vec();
        if profile == CommandMenuProfile::Enhanced {
            // Append host settings without shifting any observed page-two row.
            entries.push("Graphics");
            #[cfg(feature = "debug-menu")]
            entries.push("Debug");
        }
        Self { entries }
    }

    pub(crate) fn entries(&self) -> &[&'static str] {
        &self.entries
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
            | "Trade"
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
    use crate::input_mode::MenuKind;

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
            assert_eq!(
                extensions.contains(&"Graphics"),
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
