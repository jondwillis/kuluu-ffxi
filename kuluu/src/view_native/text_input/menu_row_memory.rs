//! The row a menu opens on. The reference keeps one row for each menu definition: the close
//! stores it and the next open reads it back (docs/charts/ui-menus-remembered-row.md).
//!
//! [`RememberedMenu`] names the menus whose row lives here. A menu with an opening row of its
//! own, such as a question or a book's Options box, stays out of it. A list that also keeps its
//! scroll has its own memory.

use std::collections::{HashMap, HashSet};

use super::catalogue_menu::{magic_sort_page, MagicSortPage};
use super::progression::MERIT_MENU;
use super::provider_menu::NativeProviderMenuSet;
use super::*;
use kuluu_render::hud::catalogue_menu::MagicCategory;
use kuluu_render::hud::config_submenu::ConfigSubmenuId;
use kuluu_render::hud::menu::{entries_for, DynamicMenu};
use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
use kuluu_render::hud::synthesis::SynthesisPage;
use kuluu_render::hud::world_commands::ABILITY_CATEGORIES;

/// A menu that opens on the row it was closed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum RememberedMenu {
    AbilityCategories,
    MagicCategories,
    /// The Options box of every spell list except Blue Magic.
    SpellOptions,
    /// The Options box of the Blue Magic list. It has one more row and a row memory of its own.
    BlueSpellOptions,
    ConfigCategories,
    ConfigWindows,
    ConfigLog,
    ConfigFontColors,
    Synthesis,
    SynthesisCrystals,
    Status,
    MeritPoints,
    Communication,
    FriendList,
    Macros,
    EquipmentChoice,
    /// The slot grid of the equipment set editor.
    EquipSetSlots,
    PartyAlliance,
    PartyDistribution,
    Missions,
    RegionInfo,
}

impl RememberedMenu {
    pub(super) fn spell_options(category: MagicCategory) -> Self {
        if category == MagicCategory::Blue {
            Self::BlueSpellOptions
        } else {
            Self::SpellOptions
        }
    }

    /// The menu that a level of the stack shows, if this store keeps its row.
    fn of(kind: MenuKind) -> Option<Self> {
        Some(match kind {
            MenuKind::ConfigCategories => Self::ConfigCategories,
            MenuKind::ConfigSubmenu(ConfigSubmenuId::Windows) => Self::ConfigWindows,
            MenuKind::ConfigSubmenu(ConfigSubmenuId::Log) => Self::ConfigLog,
            MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors) => Self::ConfigFontColors,
            MenuKind::Status => Self::Status,
            MenuKind::Communication => Self::Communication,
            MenuKind::FriendList => Self::FriendList,
            MenuKind::Macros => Self::Macros,
            MenuKind::EquipmentChoice => Self::EquipmentChoice,
            MenuKind::EquipSetEdit { .. } => Self::EquipSetSlots,
            MenuKind::PartyAlliance => Self::PartyAlliance,
            MenuKind::PartyDistribution => Self::PartyDistribution,
            MenuKind::Provided { route, page } => return Self::of_page(route, page),
            _ => return None,
        })
    }

    fn of_page(route: MenuRoute, page: MenuPageId) -> Option<Self> {
        let crystals = SynthesisPage::Crystals.kind() == MenuKind::Provided { route, page };
        match route {
            MenuRoute::Abilities if page == ABILITY_CATEGORIES => Some(Self::AbilityCategories),
            MenuRoute::Magic if page == MenuPageId::ROOT => Some(Self::MagicCategories),
            MenuRoute::Magic => magic_sort_page(page)
                .filter(|(_, kind)| *kind == MagicSortPage::Options)
                .map(|(category, _)| Self::spell_options(category)),
            MenuRoute::Synthesis if page == MenuPageId::ROOT => Some(Self::Synthesis),
            MenuRoute::Synthesis if crystals => Some(Self::SynthesisCrystals),
            MenuRoute::Progression if page == MERIT_MENU => Some(Self::MeritPoints),
            MenuRoute::Missions if page == MenuPageId::ROOT => Some(Self::Missions),
            MenuRoute::RegionInfo if page == MenuPageId::ROOT => Some(Self::RegionInfo),
            _ => None,
        }
    }
}

/// The last row of each [`RememberedMenu`]. The rows end with the login.
#[derive(Resource, Default, Debug)]
pub(super) struct MenuRowMemory {
    owner: Option<u32>,
    rows: HashMap<RememberedMenu, usize>,
    open: HashSet<RememberedMenu>,
}

impl MenuRowMemory {
    /// The row `menu` opens on.
    pub(super) fn row(&self, menu: RememberedMenu) -> usize {
        self.rows.get(&menu).copied().unwrap_or_default()
    }
}

pub(super) struct MenuRowMemoryPlugin;

impl MenuRowMemoryPlugin {
    /// Adds the store for a plugin that reads it. Later calls do nothing.
    pub(super) fn ensure(app: &mut App) {
        if !app.is_plugin_added::<Self>() {
            app.add_plugins(Self);
        }
    }
}

impl Plugin for MenuRowMemoryPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        // The second run sees a page that a provider opened in this frame. Without it, a key in
        // the next frame would move the cursor before the stored row is set.
        app.init_resource::<MenuRowMemory>()
            .add_systems(
                Update,
                (
                    keep_menu_rows
                        .after(handle_input_system)
                        .after(super::text_input_system),
                    keep_menu_rows
                        .after(super::text_input_system)
                        .after(NativeProviderMenuSet::Settle),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), forget_menu_rows);
    }
}

fn forget_menu_rows(mut memory: ResMut<MenuRowMemory>) {
    *memory = MenuRowMemory::default();
}

/// Puts a menu that appears on its stored row, and stores the row of each open menu.
fn keep_menu_rows(
    mode: Option<ResMut<InputMode>>,
    scene: Option<Res<SceneState>>,
    dynamic: Option<Res<DynamicMenu>>,
    mut memory: ResMut<MenuRowMemory>,
) {
    let (Some(mut mode), Some(scene)) = (mode, scene) else {
        return;
    };
    let memory = &mut *memory;
    // A snapshot without a character says nothing about its owner.
    let owner = scene.snapshot.self_char_id.or(memory.owner);
    if memory.owner != owner {
        memory.owner = owner;
        memory.rows.clear();
    }
    let mut open = HashSet::new();
    let mut moved = false;
    if let InputMode::Menu(stack) = mode.bypass_change_detection() {
        for level in &mut stack.levels {
            let Some(menu) = RememberedMenu::of(level.kind).filter(|menu| open.insert(*menu))
            else {
                continue;
            };
            let stored = memory.rows.get(&menu).copied();
            if let Some(row) = stored.filter(|_| !memory.open.contains(&menu)) {
                let row = row.min(last_row(level.kind, dynamic.as_deref()));
                moved |= level.cursor != row;
                level.cursor = row;
            }
            memory.rows.insert(menu, level.cursor);
        }
    }
    memory.open = open;
    if moved {
        mode.set_changed();
    }
}

/// The last row of a menu that can have fewer rows than at its last close. A page of a provider
/// has no limit here; its rows are fixed.
fn last_row(kind: MenuKind, dynamic: Option<&DynamicMenu>) -> usize {
    dynamic
        .map(|dynamic| entries_for(kind, false, dynamic).len())
        .and_then(|rows| rows.checked_sub(1))
        .unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::config_submenu::LogWindow;
    use kuluu_render::menu_nav::MacroBookAsk;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<MenuRowMemory>()
            .insert_resource(InputMode::World)
            .insert_resource(SceneState::default())
            .add_systems(Update, keep_menu_rows);
        set_character(&mut app, 8);
        app
    }

    fn set_character(app: &mut App, id: u32) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(id);
        app.update();
    }

    fn stack_mut(app: &mut App) -> &mut MenuStack {
        match app.world_mut().resource_mut::<InputMode>().into_inner() {
            InputMode::Menu(stack) => stack,
            other => panic!("no menu is open: {other:?}"),
        }
    }

    /// Opens `kind` over the Commands menu and returns its row.
    fn open(app: &mut App, kind: MenuKind) -> usize {
        let mut stack = MenuStack::root();
        stack.push(kind);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        stack_mut(app).levels.last().unwrap().cursor
    }

    fn close(app: &mut App) {
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
    }

    /// Opens `kind`, moves to `row` and closes it.
    fn leave_on(app: &mut App, kind: MenuKind, row: usize) {
        open(app, kind);
        stack_mut(app).levels.last_mut().unwrap().cursor = row;
        app.update();
        close(app);
    }

    fn page(route: MenuRoute, page: MenuPageId) -> MenuKind {
        MenuKind::Provided { route, page }
    }

    fn spell_options(category: MagicCategory) -> MenuKind {
        // The Options page of a list is the list's page with 1 in the next byte.
        let options = page(MenuRoute::Magic, MenuPageId((1 << 8) | category.page().0));
        assert_eq!(
            RememberedMenu::of(options),
            Some(RememberedMenu::spell_options(category))
        );
        options
    }

    #[test]
    fn each_menu_opens_on_the_row_it_was_closed_on() {
        let menus = [
            page(MenuRoute::Abilities, ABILITY_CATEGORIES),
            page(MenuRoute::Magic, MenuPageId::ROOT),
            page(MenuRoute::Synthesis, MenuPageId::ROOT),
            SynthesisPage::Crystals.kind(),
            page(MenuRoute::Progression, MERIT_MENU),
            page(MenuRoute::Missions, MenuPageId::ROOT),
            page(MenuRoute::RegionInfo, MenuPageId::ROOT),
            spell_options(MagicCategory::White),
            spell_options(MagicCategory::Blue),
            MenuKind::ConfigCategories,
            MenuKind::ConfigSubmenu(ConfigSubmenuId::Windows),
            MenuKind::ConfigSubmenu(ConfigSubmenuId::Log),
            MenuKind::ConfigSubmenu(ConfigSubmenuId::FontColors),
            MenuKind::Status,
            MenuKind::Communication,
            MenuKind::FriendList,
            MenuKind::Macros,
            MenuKind::EquipmentChoice,
            MenuKind::EquipSetEdit { set: 0 },
            MenuKind::PartyAlliance,
            MenuKind::PartyDistribution,
        ];
        let mut app = app();
        for (row, kind) in menus.into_iter().enumerate() {
            assert_eq!(open(&mut app, kind), 0, "first open of {kind:?}");
            leave_on(&mut app, kind, row + 1);
        }
        for (row, kind) in menus.into_iter().enumerate() {
            assert_eq!(open(&mut app, kind), row + 1, "second open of {kind:?}");
            close(&mut app);
        }
    }

    /// The Blue Magic box stood on Set Spells while the boxes of the other lists kept their row.
    #[test]
    fn the_spell_lists_share_one_options_row_and_blue_magic_has_its_own() {
        let mut app = app();
        leave_on(&mut app, spell_options(MagicCategory::Blue), 2);
        assert_eq!(open(&mut app, spell_options(MagicCategory::White)), 0);
        leave_on(&mut app, spell_options(MagicCategory::White), 1);
        assert_eq!(open(&mut app, spell_options(MagicCategory::Black)), 1);
        assert_eq!(open(&mut app, spell_options(MagicCategory::Blue)), 2);
        let memory = app.world().resource::<MenuRowMemory>();
        assert_eq!(memory.row(RememberedMenu::SpellOptions), 1);
        assert_eq!(memory.row(RememberedMenu::BlueSpellOptions), 2);
    }

    /// The Blue Magic box opened on Manual, and then on Set Spells, after a job change and a
    /// zone change (docs/charts/ui-menus-remembered-row.md).
    #[test]
    fn a_job_change_and_a_zone_change_keep_the_row() {
        let mut app = app();
        let options = spell_options(MagicCategory::Blue);
        for row in [1, 2] {
            leave_on(&mut app, options, row);
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.received_clistatus_jobs = None;
                scene.snapshot.zone_generation += 1;
                scene.snapshot.self_char_id = None;
            }
            app.update();
            set_character(&mut app, 8);
            assert_eq!(open(&mut app, options), row);
            close(&mut app);
        }
    }

    #[test]
    fn a_menu_with_an_opening_row_of_its_own_is_not_kept() {
        let mut app = app();
        for kind in [
            MenuKind::MacroBookOptions { book: 0 },
            MenuKind::MacroBookConfirm {
                book: 0,
                ask: MacroBookAsk::Delete,
            },
            MenuKind::EquipSetOptions { set: 0 },
            MenuKind::ConfigSubmenu(ConfigSubmenuId::LogWindow(LogWindow::One)),
            page(MenuRoute::Quests, MenuPageId::ROOT),
        ] {
            leave_on(&mut app, kind, 2);
            assert_eq!(open(&mut app, kind), 0, "{kind:?}");
        }
    }

    /// The parent stays open under its child, so the return does not restore a row.
    #[test]
    fn a_page_over_a_menu_keeps_the_row_it_was_opened_from() {
        let mut app = app();
        open(&mut app, MenuKind::Macros);
        stack_mut(&mut app).levels.last_mut().unwrap().cursor = 1;
        app.update();
        stack_mut(&mut app).push(MenuKind::EquipSets { page: 0 });
        app.update();
        stack_mut(&mut app).pop();
        app.update();
        assert_eq!(stack_mut(&mut app).current().unwrap().cursor, 1);
        close(&mut app);
        assert_eq!(open(&mut app, MenuKind::Macros), 1);
    }

    /// A provider opens its page late in the frame, and the next frame starts with a key.
    #[test]
    fn a_key_right_after_a_provider_opens_a_page_moves_from_the_stored_row() {
        use crate::view_native::AppPhase;
        #[derive(Resource)]
        struct OpenNow(MenuKind);
        let options = spell_options(MagicCategory::White);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<AppPhase>()
            .insert_resource(InputMode::World)
            .insert_resource(SceneState::default())
            .add_plugins(MenuRowMemoryPlugin)
            .configure_sets(
                Update,
                (
                    NativeProviderMenuSet::Effects,
                    NativeProviderMenuSet::Settle,
                )
                    .chain()
                    .after(super::super::text_input_system),
            )
            .add_systems(
                Update,
                (|mut commands: Commands, now: Res<OpenNow>, mut mode: ResMut<InputMode>| {
                    let mut stack = MenuStack::root();
                    stack.push(now.0);
                    *mode = InputMode::Menu(stack);
                    commands.remove_resource::<OpenNow>();
                })
                .run_if(resource_exists::<OpenNow>)
                .in_set(NativeProviderMenuSet::Effects),
            );
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        set_character(&mut app, 8);
        leave_on(&mut app, options, 1);

        app.insert_resource(OpenNow(options));
        app.update();
        assert_eq!(stack_mut(&mut app).current().unwrap().cursor, 1);
        stack_mut(&mut app).levels.last_mut().unwrap().cursor = 0;
        app.update();
        assert_eq!(stack_mut(&mut app).current().unwrap().cursor, 0);
    }

    /// Edit puts the grid on the level of the Options box. Every set shares one row.
    #[test]
    fn the_set_editor_opens_on_its_last_slot_from_the_options_box() {
        let mut app = app();
        leave_on(&mut app, MenuKind::EquipSetEdit { set: 0 }, 5);
        assert_eq!(open(&mut app, MenuKind::EquipSetOptions { set: 3 }), 0);
        let level = stack_mut(&mut app).levels.last_mut().unwrap();
        level.kind = MenuKind::EquipSetEdit { set: 3 };
        level.cursor = 0;
        app.update();
        assert_eq!(stack_mut(&mut app).current().unwrap().cursor, 5);
    }

    #[test]
    fn a_shorter_menu_opens_on_its_last_row() {
        let mut app = app();
        let windows = MenuKind::ConfigSubmenu(ConfigSubmenuId::Windows);
        leave_on(&mut app, windows, 9);
        app.init_resource::<DynamicMenu>();
        let last = ConfigSubmenuId::Windows.labels().len() - 1;
        assert_eq!(open(&mut app, windows), last);
    }

    #[test]
    fn another_character_and_a_new_login_start_on_the_first_row() {
        let mut app = app();
        leave_on(&mut app, MenuKind::ConfigCategories, 11);
        set_character(&mut app, 9);
        assert_eq!(open(&mut app, MenuKind::ConfigCategories), 0);
        leave_on(&mut app, MenuKind::ConfigCategories, 3);
        app.add_systems(bevy::app::Last, forget_menu_rows);
        app.update();
        assert_eq!(
            app.world()
                .resource::<MenuRowMemory>()
                .row(RememberedMenu::ConfigCategories),
            0
        );
    }
}
