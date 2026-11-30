//! Retail top menu bar (kuluu-5ndh): whenever a menu is open, a bar spans the
//! top of the game window — menu title, an inventory used/capacity counter for
//! item lists, a one-line help string for the highlighted entry, and a "Help"
//! label at the far right; observed on the horizonxi-2023 client. The counter
//! is bag fill, NOT cursor position.

mod marquee;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::catalogue_menu::{
    spawn_prepared, CatalogueArtAccess, CatalogueArtIdentity, OrdinaryLineArt,
};
use super::menu_navigation::{MenuProjectionKey, MenuRoute};
use crate::catalogue_panel_gate::CataloguePanelRequest;
pub use marquee::MenuHelpScrollSet;

use crate::hud::item_detail::{ItemMenuFocus, SortOptionId};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu::{self, DynamicMenu, DynamicMenuAction};
use crate::hud::style::{self, theme};
use crate::input_mode::{InputMode, MenuKind, PassiveCursorFocus};

#[derive(Component)]
pub struct MenuHelpBar;

#[derive(Component)]
pub struct MenuHelpTitle;

/// Numerator of the title segment's optional count.
#[derive(Component)]
pub struct MenuHelpCounter;

#[derive(Component)]
struct MenuHelpCapacity;

#[derive(Component)]
struct MenuHelpCounterGroup;

#[derive(Component)]
pub struct MenuHelpCaption;

/// Resolve toolbar content after the active menu's rows are fresh.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MenuHelpContentSet;

/// Own toolbar content and scrolling for the caller's session spawn schedule.
/// Session cleanup removes its `InGameEntity` root and linked children.
pub struct MenuHelpBarPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl MenuHelpBarPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for MenuHelpBarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(self.spawn_schedule, spawn_menu_help_bar)
            .add_systems(
                Update,
                update_menu_help_bar
                    .in_set(MenuHelpContentSet)
                    .after(menu::refresh_dynamic_menu_rows),
            );
        marquee::install(app);
    }
}

#[derive(Component)]
pub struct MenuHelpHint;

#[derive(Component)]
struct CatalogueHelpSurface {
    projection: MenuProjectionKey,
    cursor: usize,
    art: CatalogueArtIdentity,
    camera: Option<Entity>,
    title: String,
    hint: String,
}

#[derive(SystemParam)]
pub struct CatalogueHelpViews<'w, 's> {
    commands: Commands<'w, 's>,
    art: CatalogueArtAccess<'w, 's>,
    surfaces: Query<'w, 's, (Entity, &'static CatalogueHelpSurface)>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    scale: Option<Res<'w, UiScale>>,
    camera: Query<'w, 's, Option<&'static bevy::ui::UiTargetCamera>, With<MenuHelpBar>>,
}
impl CatalogueHelpViews<'_, '_> {
    fn clear(&mut self) {
        for (entity, _) in &self.surfaces {
            self.commands.entity(entity).despawn();
        }
    }
    fn update(
        &mut self,
        mode: &InputMode,
        dynamic: &DynamicMenu,
        title: &str,
        hint: &str,
    ) -> (bool, bool) {
        let active = match mode {
            InputMode::Menu(stack) => stack.active_level().and_then(|level| match level.kind {
                MenuKind::Provided {
                    route: MenuRoute::Magic | MenuRoute::Abilities | MenuRoute::WorldCommands,
                    ..
                } => dynamic
                    .provider_projection(level.kind)
                    .map(|projection| (projection.key, level.cursor)),
                _ => None,
            }),
            _ => None,
        };
        // Fixed clip bounds are qualified only at this effective UI viewport; other sizes retain native layout.
        let scale = self.scale.as_deref().map_or(1.0, |scale| scale.0);
        let matched = scale.is_finite()
            && scale > 0.0
            && self.windows.single().is_ok_and(|window| {
                Vec2::new(window.width(), window.height()) / scale == Vec2::new(1280.0, 720.0)
            });
        let Some((projection, cursor)) =
            active.filter(|_| self.art.ordinary_face().is_some() && matched)
        else {
            self.clear();
            return (false, false);
        };
        let prepared = self
            .art
            .identity()
            .zip(self.art.ordinary_line(title, 104.0))
            .zip(self.art.ordinary_line(hint, 1008.0));
        let Some(((art, title_art), hint_art)) = prepared else {
            self.clear();
            return if projection.route == MenuRoute::WorldCommands {
                (false, false)
            } else {
                (true, true)
            };
        };
        let camera = self.camera.single().ok().flatten().map(|camera| camera.0);
        let hide_title = matches!(&title_art, OrdinaryLineArt::Glyphs(_));
        let hide_hint = matches!(&hint_art, OrdinaryLineArt::Glyphs(_));
        if self.surfaces.iter().any(|(_, surface)| {
            surface.projection == projection
                && surface.cursor == cursor
                && surface.art == art
                && surface.camera == camera
                && surface.title == title
                && surface.hint == hint
        }) {
            return (hide_title, hide_hint);
        }
        self.clear();
        if !(hide_title || hide_hint) {
            return (false, false);
        }
        let mut required = Vec::new();
        let mut root = self.commands.spawn((
            crate::components::InGameEntity,
            CatalogueHelpSurface {
                projection,
                cursor,
                art,
                camera,
                title: title.into(),
                hint: hint.into(),
            },
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(0.0),
                width: Val::Px(1280.0),
                height: Val::Px(720.0),
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
        ));
        if let Some(camera) = camera {
            root.insert(bevy::ui::UiTargetCamera(camera));
        }
        root.with_children(|surface| {
            for (x, width, line) in [(20.0, 104.0, title_art), (136.0, 1008.0, hint_art)] {
                let OrdinaryLineArt::Glyphs(glyphs) = line else {
                    continue;
                };
                surface
                    .spawn((
                        Pickable::IGNORE,
                        Visibility::Inherited,
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(x),
                            top: Val::Px(0.0),
                            width: Val::Px(width),
                            height: Val::Px(720.0),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                    ))
                    .with_children(|viewport| {
                        for glyph in glyphs {
                            spawn_prepared(
                                viewport,
                                &glyph.element,
                                glyph.origin + Vec2::new(0.0, 24.0),
                                0x80808080,
                                &mut required,
                            );
                        }
                    });
            }
        });
        root.insert(CataloguePanelRequest {
            required_quads: required,
        });
        (hide_title, hide_hint)
    }
}

/// The native "- : page" segment retains legacy menu policy, including root pages and Map pane switching.
/// Provider-managed pages consume that key without a transition, so their hint stays hidden.
#[derive(Component)]
pub struct MenuHelpPaneSwitch;

const PANE_SWITCH_HINT: &str = "- : page";

// Retail's bazaar window titles the bar itself, not the window;
// observed on the horizonxi-2023 client.
const BAZAAR_TITLE: &str = "Bazaar";
const BAZAAR_HINT: &str = "Purchase merchandise.";

/// Retail frames the active menu title in its own boxed segment, flush left.
pub const TITLE_BOX_W: f32 = 113.0;

/// Single-line text that truncates instead of wrapping when the bar is narrow.
fn text_nowrap() -> TextLayout {
    TextLayout {
        linebreak: LineBreak::NoWrap,
        ..default()
    }
}

pub fn spawn_menu_help_bar(mut commands: Commands) {
    commands
        .spawn((
            crate::components::InGameEntity,
            MenuHelpBar,
            crate::hud::chrome::PanelChrome::HELP_BAR,
            HudPlace::at(HudRegion::TopBar),
            Node {
                // The bar takes the row that the network panel leaves.
                flex_grow: 1.0,
                min_width: Val::ZERO,
                border: UiRect::all(Val::Px(1.0)),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Stretch,
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme::FRAME_BG),
            BorderColor::all(theme::FRAME_EDGE),
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                Node {
                    min_width: Val::Px(TITLE_BOX_W),
                    max_width: Val::Percent(50.0),
                    overflow: Overflow::clip_x(),
                    flex_shrink: 0.0,
                    padding: UiRect::axes(Val::Px(2.0), Val::Px(2.0)),
                    border: UiRect::right(Val::Px(1.0)),
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    ..default()
                },
                BorderColor::all(theme::FRAME_EDGE),
            ))
            .with_children(|title| {
                title.spawn((
                    MenuHelpTitle,
                    Text::new(""),
                    text_nowrap(),
                    style::text_font(14.0),
                    TextColor(theme::TITLE),
                ));
                title
                    .spawn((
                        MenuHelpCounterGroup,
                        Node {
                            display: Display::None,
                            height: Val::Px(20.0),
                            margin: UiRect::left(Val::Auto),
                            flex_shrink: 0.0,
                            ..default()
                        },
                    ))
                    .with_children(|count| {
                        count.spawn((
                            MenuHelpCounter,
                            Text::new(""),
                            text_nowrap(),
                            style::text_font(10.0),
                            TextColor(theme::TEXT),
                            Node {
                                align_self: AlignSelf::FlexStart,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                        count.spawn((
                            MenuHelpCapacity,
                            Text::new(""),
                            text_nowrap(),
                            style::text_font(10.0),
                            TextColor(theme::TEXT),
                            Node {
                                align_self: AlignSelf::FlexEnd,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                    });
            });
            p.spawn(Node {
                flex_grow: 1.0,
                flex_shrink: 1.0,
                flex_basis: Val::Px(0.0),
                min_width: Val::Px(0.0),
                padding: UiRect::horizontal(Val::Px(6.0)),
                align_items: AlignItems::Stretch,
                ..default()
            })
            .with_children(marquee::spawn_hint);
            p.spawn((
                MenuHelpPaneSwitch,
                Node {
                    flex_shrink: 0.0,
                    align_items: AlignItems::Center,
                    margin: UiRect::right(Val::Px(12.0)),
                    ..default()
                },
            ))
            .with_children(|seg| {
                seg.spawn((
                    Text::new(PANE_SWITCH_HINT),
                    text_nowrap(),
                    style::text_font(12.0),
                    TextColor(theme::MUTED),
                ));
            });
            // Captions share the panel-title outline, including over transparent scenes.
            p.spawn(Node {
                position_type: PositionType::Absolute,
                top: (-style::space::TITLE_RULE_OFFSET).val(),
                right: Val::Px(0.0),
                width: style::space::PANEL_WIDTH.val(),
                justify_content: JustifyContent::Center,
                ..default()
            })
            .with_children(|caption| style::spawn_title(caption, MenuHelpCaption, "Help"));
        });
}

/// One-line help for the highlighted entry. "Use an item." / "Select an item."
/// are retail-confirmed (kuluu-5ndh capture); the rest are provisional
/// retail-style phrasing pending captures (tracked on kuluu-5ndh).
fn root_entry_help(label: &str) -> &'static str {
    if menu::root_entry_disabled(label) {
        return "This command is not available yet.";
    }

    match label {
        "Magic" => "Cast magic.",
        // docs/mighty-strikes-menu-observations.json, capture 07.
        "Abilities" => "View job abilities, weapon skills, etc.",
        "Items" => "Use an item.",
        "Key Items" => "View list of key items. Key items cannot be traded or dropped.",
        "Equipment" => "Equip weapons and armor.",
        "Status" => "Check current status.",
        "Party" => "Organize party settings.",
        // 17f frame 03.
        "Trade" => "Trade items or money with current target.",
        "Search" => "Search for other players according to various conditions.",
        "Map" => "Display the map.",
        "Mog House" => "Open the Mog House menu.",
        menu::ROOT_COMMUNICATION => "Communicate with other players.",
        "Macros" => crate::hud::macro_menu::MACROS_ROOT_HELP,
        "Graphics" => "Adjust graphics settings.",
        // artifacts/rmo-config-20261030 frame 04.
        "Config" => "Change the game's options.",
        menu::ROOT_CURRENT_TIME => "Check the current time.",
        "Debug" => "Toggle debug panels.",
        menu::ROOT_LOG_OUT => "Log out of the game.",
        menu::ROOT_SHUT_DOWN => "Shut down and exit the game.",
        _ => "",
    }
}

fn entry_help(kind: MenuKind, cursor: usize, dynamic: &DynamicMenu) -> String {
    match kind {
        MenuKind::Provided { .. } => dynamic
            .provider_projection(kind)
            .and_then(|projection| projection.rows.get(cursor))
            .map(|row| row.help.clone())
            .unwrap_or_default(),
        MenuKind::Root => {
            if !dynamic.root_entry_disabled_at(cursor)
                && dynamic.root_provider_route(cursor)
                    == Some(super::menu_navigation::MenuRoute::ViewHouse)
            {
                "View contents of Mog House, Mog Case, and other such storage.".into()
            } else if !dynamic.root_entry_disabled_at(cursor)
                && dynamic.root_provider_route(cursor)
                    == Some(super::menu_navigation::MenuRoute::Linkshell)
            {
                super::linkshell::ROOT_HELP.into()
            } else if !dynamic.root_entry_disabled_at(cursor)
                && dynamic.root_provider_route(cursor)
                    == Some(super::menu_navigation::MenuRoute::HelpDesk)
            {
                super::help_desk::ROOT_HELP.into()
            } else if !dynamic.root_entry_disabled_at(cursor)
                && dynamic.root_provider_route(cursor)
                    == Some(super::menu_navigation::MenuRoute::RegionInfo)
            {
                super::conquest_map::ROOT_HELP.into()
            } else if !dynamic.root_entry_disabled_at(cursor)
                && dynamic.root_provider_route(cursor)
                    == Some(super::menu_navigation::MenuRoute::Bazaar)
            {
                super::own_bazaar::ROOT_HELP.into()
            } else if !dynamic.root_entry_disabled_at(cursor)
                && dynamic.root_provider_route(cursor)
                    == Some(super::menu_navigation::MenuRoute::Synthesis)
            {
                super::synthesis::ROOT_HELP.into()
            } else {
                root_entry_help(menu::entry_label(kind, cursor, dynamic)).to_string()
            }
        }
        MenuKind::Items | MenuKind::UsableItems => "Select an item.".to_string(),
        // Menu help entries 300-302 of the install's help table.
        MenuKind::TreasurePool => "Cast lots on the treasure you want.".to_string(),
        MenuKind::TreasureAction { .. } => match menu::entry_label(kind, cursor, dynamic) {
            menu::TREASURE_CAST_LOT => "Cast lots to decide who receives this treasure.",
            menu::TREASURE_PASS => {
                "Forfeit claim on this treasure. Even if you cast lots on a treasure, you can still pass on it afterwards."
            }
            _ => "",
        }
        .to_string(),
        MenuKind::Magic => "Select a spell.".to_string(),
        MenuKind::Abilities => "Select an ability.".to_string(),
        // Blank on the category page and item lists (kuluu-next-zdd.4 frames
        // 04-12), as on the examine panes below.
        MenuKind::KeyItemCategories | MenuKind::KeyItems { .. } => String::new(),
        MenuKind::Equipment => crate::hud::equipment_screen::slot_help(
            crate::equip_slot::EquipmentIndex::from_index(cursor as u8)
                .unwrap_or(crate::equip_slot::EquipmentIndex::Main),
        )
        .to_string(),
        MenuKind::EquipSlot(_) | MenuKind::EquipInventory
            if cursor == 0 || dynamic.rows.is_empty() =>
        {
            "Select an item.".to_string()
        }
        MenuKind::EquipSlot(_) | MenuKind::EquipInventory => {
            crate::hud::equipment_screen::CANDIDATE_HELP.to_string()
        }
        MenuKind::EquipmentStorage => format!(
            "Display equipment in your {}.",
            if cursor == 0 {
                "inventory"
            } else {
                menu::EQUIPMENT_STORAGE_LABELS
                    .get(cursor)
                    .copied()
                    .unwrap_or("Mog Wardrobe")
            }
        ),
        // Use / Drop wording per .agents/skills/retail-observe/references/2026-09-11-items-window.md;
        // the move rows have no retail counterpart in that capture's bag layout.
        MenuKind::ItemAction { .. } => match menu::entry_action(kind, cursor, dynamic) {
            Some(DynamicMenuAction::UseItem { .. }) => "Use an item.".to_string(),
            Some(DynamicMenuAction::DropItem { .. }) => ITEM_DROP_HELP.to_string(),
            Some(DynamicMenuAction::MoveItem { .. }) => "Move this item.".to_string(),
            _ => "Select an action.".to_string(),
        },
        MenuKind::ItemDropConfirm { .. } => ITEM_DROP_CONFIRM_HELP.to_string(),
        // The reference help bar is blank on the examine confirm and detail
        // (artifacts/zdd-menus-20261029 frames 40 and 42).
        MenuKind::KeyItemExamine { .. } | MenuKind::KeyItemDetail { .. } => String::new(),
        MenuKind::Party(role) => role.row(cursor).map_or("", |row| row.help).to_string(),
        MenuKind::PartyDistribution => crate::hud::party_menu::DISTRIBUTION_ROWS
            .get(cursor)
            .map_or("", |row| row.help)
            .to_string(),
        MenuKind::Search => search_entry_help(menu::entry_label(kind, cursor, dynamic)).to_string(),
        MenuKind::ConfigCategories => {
            config_category_help(menu::entry_label(kind, cursor, dynamic)).to_string()
        }
        MenuKind::EmoteList => "Select an emote.".to_string(),
        MenuKind::Status => status_help(None, cursor).to_string(),
        _ => "Select an option.".to_string(),
    }
}

fn provider_bar_content(
    kind: MenuKind,
    cursor: usize,
    dynamic: &DynamicMenu,
) -> Option<BarContent> {
    let projection = dynamic.provider_projection(kind)?;
    // The Bazaar side menu is titled "Bazaar"; the help bar reads "Set Bazaar"
    // on every Bazaar page.
    let title = match kind {
        MenuKind::Provided {
            route: super::menu_navigation::MenuRoute::Bazaar,
            ..
        } => super::own_bazaar::HELP_TITLE.to_string(),
        _ => projection.title.clone(),
    };
    Some(BarContent {
        title,
        counter: projection.presentation.counter,
        hint: if projection.rows.is_empty()
            && matches!(
                kind,
                MenuKind::Provided {
                    route: super::menu_navigation::MenuRoute::Linkshell,
                    page: super::menu_navigation::MenuPageId::ROOT,
                }
            ) {
            super::linkshell::EMPTY_HELP.into()
        } else {
            projection
                .rows
                .get(cursor)
                .map(|row| row.help.clone())
                .unwrap_or_default()
        },
    })
}

pub const ITEM_DROP_HELP: &str = "Dispose of item. Most items will be placed in the recycle bin. \
                                  If the recycle bin is full, the oldest item in the recycle bin \
                                  will be deleted.";

/// Help-bar text of the Drop prompt in the reference.
pub const ITEM_DROP_CONFIRM_HELP: &str = "Dispose of item?";

/// Help-bar title and hint of the reference Recycle Bin window.
pub const RECYCLE_BIN_TITLE: &str = "Recycle Bin";
pub const RECYCLE_BIN_HINT: &str = "Move an item to your inventory.";

/// Help-bar hint while an Items window use waits for its target.
const ITEM_TARGET_HINT: &str = "Select target to use item on.";

/// Help-bar title and hint while the Items window's Options box has focus
/// (.agents/skills/retail-observe/references/2026-09-11-items-window.md).
const SORT_CONFIRM_HINT: &str = "Sort items?";
const MOVE_ITEM_HINT: &str = "Select item to move.";

pub fn option_help(id: SortOptionId) -> (&'static str, &'static str) {
    match id {
        SortOptionId::Auto => ("Auto-sort", "Automatically rearrange items."),
        SortOptionId::Manual => ("Manual Sort", "Manually rearrange items."),
        SortOptionId::RecycleBin => (
            "Recycling Bin",
            "Display thrown-away items. They will disappear for good when you change \
             areas, log out, or disconnect.",
        ),
    }
}

/// The help line of the Status row at `cursor`, from the install's help
/// table when [`StatusText`](crate::hud::status_text::StatusText) is loaded.
fn status_help(text: Option<&crate::hud::status_text::StatusText>, cursor: usize) -> &str {
    let Some(entry) = crate::hud::status_panel::STATUS_ENTRIES.get(cursor) else {
        return "";
    };
    match text {
        Some(text) => text.help(entry.kind),
        None => crate::hud::status_text::default_help(entry.kind),
    }
}

/// Settled reference help for the Search rows (kuluu-next-cfv).
/// Settled reference help for the Config categories (kuluu-next-rmo.1,
/// artifacts/rmo-config-20261030 frames 06 and 101-113).
fn config_category_help(label: &str) -> &'static str {
    match label {
        "Graphics" => "Adjust graphics settings.",
        "Gameplay" => "Adjust in-game settings exclusive to FINAL FANTASY XI.",
        "Chat Filters" => "Adjust the filter settings for text in the log window.",
        "Font Colors" => "Adjust the color of different types of text in the log window.",
        "Windows" => "Adjust log window settings.",
        "Log" => {
            "Designate which messages appear in which window. Only active when multiple log \
             windows are displayed."
        }
        "Misc." => "Adjust miscellaneous settings for FINAL FANTASY XI.",
        "Misc. 2" => "Adjust other miscellaneous settings for FINAL FANTASY XI.",
        "Misc. 3" => "Adjust further miscellaneous settings for FINAL FANTASY XI.",
        "Misc. 4" => "Adjust yet more miscellaneous settings for FINAL FANTASY XI.",
        "Effects" => "Remove onscreen battle effects to improve frame rate.",
        "Mouse/Cam." => "Adjust the mouse and camera settings.",
        "Global" => "Adjust global options that affect all of PlayOnline.",
        "Gamepad" => "Boots up the FINAL FANTASY XI GAMEPAD Config program.",
        menu::CONFIG_ADVANCED => {
            "Display, graphics, shadows, lighting, atmosphere, water, the interface and addons."
        }
        _ => "",
    }
}

fn search_entry_help(label: &str) -> &'static str {
    match label {
        "Area" => "Search for people by area.",
        "Name" => "Search for people by name.",
        "Job" => "Search for people by job.",
        "Country" => "Search for people by allegiance.",
        "Race" => "Search for people by race.",
        "Level" => "Search for people by level.",
        "Master Level" => "Search for people by master level.",
        "Rank" => "Search for people by mission rank.",
        "Request" => "Search for players currently requesting to join.",
        "Unity" => "Designate a Unity and perform a search.",
        "Friend" => "Search for people on your Friend List.",
        "Linkshell" => "Search for people in your current linkshell group.",
        "Linkshell 2" => "Search for people in your current linkshell 2 group.",
        "Ballista" => {
            "Search for people who have entered, or are currently participating in Ballista."
        }
        "Monstrosity" => "Search for monipulators ready to be engaged in belligerency.",
        "Comment" => "Search for people by comment.",
        "Edit Comment" => "Edit your search comment.",
        _ => "",
    }
}

/// At Root the reference titles the bar with the highlighted row ("Party",
/// "Key Items"; Bazaar reads "Set Bazaar"), artifacts/dif-root-20261030 and
/// artifacts/yxy-party-20261030. Other rows follow the same rule unobserved.
fn root_help_title(label: &str) -> &str {
    match label {
        "Bazaar" => "Set Bazaar",
        "Macros" => crate::hud::macro_menu::MACRO_HELP_TITLE,
        label => label,
    }
}

/// The bar keeps the list's title while the per-item submenu is up (retail:
/// `Items | Use an item.`), even though the submenu pane itself says "Item".
/// The Cast Lot / Pass submenu likewise keeps "Treasure Pool".
fn help_bar_title(kind: MenuKind) -> &'static str {
    if matches!(kind, MenuKind::TreasureAction { .. }) {
        menu::menu_title(MenuKind::TreasurePool)
    } else if matches!(
        kind,
        MenuKind::Equipment
            | MenuKind::EquipSlot(_)
            | MenuKind::EquipInventory
            | MenuKind::EquipmentStorage
    ) {
        menu::menu_title(MenuKind::Equipment)
    } else if crate::hud::item_screen::is_item_submenu(kind) {
        menu::menu_title(MenuKind::Items)
    } else if let MenuKind::Party(role) = kind {
        role.title()
    } else if kind == MenuKind::PartyDistribution {
        crate::hud::party_menu::DISTRIBUTION_TITLE
    } else {
        menu::menu_title(kind)
    }
}

/// The bag whose fill the Items title shows: the temporary bag while the
/// cursor is on a temporary row, else the shown bag. The reference reads
/// 2/50 on a temporary row and 38/40 on an inventory row
/// (docs/items-window-observations.md).
fn counter_bag(kind: MenuKind, cursor: usize, dynamic: &DynamicMenu, active_bag: u8) -> u8 {
    let temporary =
        kind == MenuKind::Items && dynamic.rows.get(cursor).is_some_and(menu::is_temporary_row);
    if temporary {
        ffxi_proto::map::container::LOC_TEMPITEMS
    } else {
        active_bag
    }
}

/// Retail shows bag fill (used/capacity, not cursor position) beside the title
/// for item lists (kuluu-5ndh: "20/58" fixed while the cursor scrolled), and
/// drops it while the per-item submenu is up.
fn bag_counter(
    kind: MenuKind,
    snap: &kuluu_snapshot::SceneSnapshot,
    active_bag: u8,
) -> Option<(usize, usize)> {
    let container = match kind {
        MenuKind::Items => active_bag,
        MenuKind::UsableItems => ffxi_proto::map::container::LOC_INVENTORY,
        _ => return None,
    };
    // Gil rides slot 0 but is not an item: 6 items read "6/30" (zdd15-detail frame 04).
    if container == ffxi_proto::map::container::LOC_MOGLOCKER
        && snap.container(container).is_none_or(|c| c.capacity == 0)
        && crate::hud::item_screen::locker_opened_without_lease(snap, container)
    {
        // The unleased Locker reads its legacy display capacity, empty.
        let facts = snap.storage_access.as_ref()?;
        let capacity = facts
            .legacy_display_capacities
            .get(usize::from(container))?;
        return Some((0, usize::from(*capacity)));
    }
    snap.container(container)
        .filter(|c| c.capacity > 0 || !c.items.is_empty())
        .map(|c| {
            let used = c
                .items
                .iter()
                .filter(|i| i.item_no != ffxi_proto::map::GIL_ITEM_NO)
                .count();
            if kind == MenuKind::UsableItems {
                // Usable over carried: four usable of nine carried read "4/9"
                // (docs/quick-commands-observations.json usable_items).
                (crate::hud::menu::usable_item_rows(snap).len(), used)
            } else {
                (used, usize::from(c.capacity))
            }
        })
}

/// The /check window is titled with the target's name and their jobs in
/// retail; observed on the horizonxi-2023 client.
#[allow(clippy::type_complexity)]
pub fn update_menu_help_bar(
    mode: Res<InputMode>,
    dynamic: Res<DynamicMenu>,
    scene: Res<crate::snapshot::SceneState>,
    active_bag: Res<crate::hud::item_screen::ItemScreenContainer>,
    item_focus: Res<ItemMenuFocus>,
    check: Res<crate::hud::check_view::CheckTarget>,
    auction_screen: Option<Res<crate::hud::auction::AuctionScreenState>>,
    shop_screen: Res<crate::hud::shop::ShopScreenState>,
    auction_inv: Option<Res<crate::hud::auction::AuctionSellInventory>>,
    sources: HelpSources,
    mut views: HelpBarViews,
    mut ordinary: CatalogueHelpViews,
) {
    let Ok(mut node) = views.bar.single_mut() else {
        ordinary.clear();
        return;
    };

    // The help line follows the active pane's level: at Root the left column,
    // after a drill the right column, and the parent again once focus toggles.
    let (content, is_menu) = match &*mode {
        // The bar stays drawn and empty while the party-list member picker is
        // open (docs/party-menu-observations.json `member_picker`).
        InputMode::Menu(stack) if stack.party_pick.is_some() => (
            Some(BarContent {
                title: String::new(),
                counter: None,
                hint: String::new(),
            }),
            false,
        ),
        mode if crate::hud::party_member_list::window_open(mode) => (
            Some(BarContent {
                title: "Party".to_string(),
                counter: None,
                hint: String::new(),
            }),
            false,
        ),
        // The Search title stays while the area list or the results window
        // owns the keys, with the window's own line.
        mode if crate::hud::player_search::area_list_open(mode) => (
            Some(BarContent {
                title: "Search".to_string(),
                counter: None,
                hint: crate::hud::player_search::AREA_HELP.to_string(),
            }),
            false,
        ),
        mode if crate::hud::player_search::results_open(mode) => (
            Some(BarContent {
                title: "Search".to_string(),
                counter: None,
                hint: crate::hud::player_search::results_help(mode).to_string(),
            }),
            false,
        ),
        InputMode::Menu(stack) => (
            stack.active_level().map(|l| {
                let items = l.kind == MenuKind::Items;
                let option = items.then(|| item_focus.sort_selection()).flatten();
                match option {
                    Some(id) => {
                        let (title, hint) = option_help(id);
                        BarContent {
                            title: title.to_string(),
                            counter: None,
                            hint: hint.to_string(),
                        }
                    }
                    // zdd16-sort frame 20.
                    None if items && matches!(*item_focus, ItemMenuFocus::SortConfirm { .. }) => {
                        BarContent {
                            title: help_bar_title(l.kind).to_string(),
                            counter: None,
                            hint: SORT_CONFIRM_HINT.to_string(),
                        }
                    }
                    // zdd8-macros frames 08-20.
                    None if matches!(
                        l.kind,
                        MenuKind::MacroEditor { .. } | MenuKind::MacroEdit { .. }
                    ) =>
                    {
                        let (title, hint) = sources
                            .macro_editor
                            .as_ref()
                            .and_then(|help| help.0.clone())
                            .unwrap_or_default();
                        BarContent {
                            title,
                            counter: None,
                            hint,
                        }
                    }
                    // The page names its category and helps the field or
                    // option under its own cursor.
                    // Config submenus and lists read their help from the
                    // install's menu help table.
                    None if matches!(
                        l.kind,
                        MenuKind::ConfigSubmenu(_) | MenuKind::ConfigList(_)
                    ) =>
                    {
                        let (title, hint) = sources
                            .config_submenu
                            .as_ref()
                            .and_then(|help| help.0.clone())
                            .unwrap_or_default();
                        BarContent {
                            title,
                            counter: None,
                            hint,
                        }
                    }
                    None if matches!(l.kind, MenuKind::ConfigPage(_)) => {
                        let (title, hint) = sources
                            .config_page
                            .as_ref()
                            .and_then(|help| help.0.clone())
                            .unwrap_or_default();
                        BarContent {
                            title,
                            counter: None,
                            hint,
                        }
                    }
                    None => match (
                        provider_bar_content(l.kind, l.cursor, &dynamic),
                        crate::hud::macro_menu::macro_help(l.kind, l.cursor),
                    ) {
                        (Some(content), _) => content,
                        (None, Some((title, hint))) => BarContent {
                            title,
                            counter: None,
                            hint,
                        },
                        (None, None) => BarContent {
                            title: if l.kind == MenuKind::Root {
                                root_help_title(menu::entry_label(l.kind, l.cursor, &dynamic))
                                    .to_string()
                            } else if l.kind == MenuKind::Map && sources.map_event_view() {
                                // An event-opened map has an empty title cell
                                // (reference-v15-mines-shots 40-adv-25).
                                String::new()
                            } else if let Some(title) = (l.kind == MenuKind::Map)
                                .then(|| sources.map_submode_title())
                                .flatten()
                            {
                                title.to_string()
                            } else if l.kind == MenuKind::Items
                                && active_bag.0 == ffxi_proto::map::container::LOC_RECYCLEBIN
                            {
                                RECYCLE_BIN_TITLE.to_string()
                            } else if l.kind == MenuKind::Items
                                && crate::hud::item_screen::unleased_locker_pane(
                                    &scene.snapshot,
                                    active_bag.0,
                                )
                            {
                                "Locker".to_string()
                            } else {
                                help_bar_title(l.kind).to_string()
                            },
                            counter: bag_counter(
                                l.kind,
                                &scene.snapshot,
                                counter_bag(l.kind, l.cursor, &dynamic, active_bag.0),
                            )
                            .filter(|_| {
                                l.kind != MenuKind::Items
                                    || active_bag.0 != ffxi_proto::map::container::LOC_RECYCLEBIN
                            }),
                            hint: match l.kind {
                                MenuKind::Items
                                    if active_bag.0
                                        == ffxi_proto::map::container::LOC_RECYCLEBIN
                                        && !matches!(*item_focus, ItemMenuFocus::Move { .. }) =>
                                {
                                    RECYCLE_BIN_HINT.to_string()
                                }
                                MenuKind::Currencies { page } => sources
                                    .currency_text
                                    .as_deref()
                                    .map(|t| {
                                        crate::hud::currencies::currency_help(t, page, l.cursor)
                                    })
                                    .unwrap_or_default(),
                                MenuKind::Status => {
                                    status_help(sources.status_text.as_deref(), l.cursor)
                                        .to_string()
                                }
                                // zdd16-sort frame 36.
                                MenuKind::Items
                                    if matches!(*item_focus, ItemMenuFocus::Move { .. }) =>
                                {
                                    MOVE_ITEM_HINT.to_string()
                                }
                                // The reference titles the map with its zone
                                // (reference-v23-map 84-pos0-a).
                                MenuKind::Map => sources
                                    .map_zone_name(scene.snapshot.zone_id)
                                    .unwrap_or_default(),
                                // The reference names the open category.
                                MenuKind::KeyItems {
                                    section: section @ Some(_),
                                } => menu::key_item_section_title(
                                    sources.key_items.as_deref(),
                                    section,
                                ),
                                // The examine prompt and detail keep the item's category.
                                MenuKind::KeyItemExamine { id }
                                | MenuKind::KeyItemDetail { id } => {
                                    let texts = sources.key_items.as_deref();
                                    texts
                                        .and_then(|t| t.0.get(id))
                                        .map(|t| menu::key_item_section_title(texts, t.section))
                                        .unwrap_or_default()
                                }
                                _ => entry_help(l.kind, l.cursor, &dynamic),
                            },
                        },
                    },
                }
            }),
            true,
        ),
        InputMode::PassiveCursor(s) if s.focus == PassiveCursorFocus::StatusIcons => {
            (buff_bar_content(&scene.snapshot, s.status_cursor), false)
        }
        InputMode::Check => (
            check.target_id.map(|id| BarContent {
                title: crate::hud::check_view::target_name(&scene.snapshot, id),
                counter: None,
                hint: crate::hud::check_view::job_ribbon(
                    scene.snapshot.check.as_ref().filter(|c| c.target_id == id),
                ),
            }),
            false,
        ),
        // The player pane is titled like the Items window, with its bag fill
        // (zdd10-player-trade a/10); the NPC pane reads "Trade" (17f frame 15).
        InputMode::Trade if sources.trade.as_ref().is_some_and(|t| t.open) => (
            Some(BarContent {
                title: if sources.trade.as_ref().is_some_and(|t| t.player) {
                    "Items".to_string()
                } else {
                    "Trade".to_string()
                },
                counter: sources.trade.as_ref().filter(|t| t.player).and_then(|_| {
                    bag_counter(
                        MenuKind::Items,
                        &scene.snapshot,
                        ffxi_proto::map::container::LOC_INVENTORY,
                    )
                }),
                hint: sources
                    .trade
                    .as_ref()
                    .map_or("", |t| crate::hud::trade::help_hint(t))
                    .to_string(),
            }),
            false,
        ),
        InputMode::SubTarget(st)
            if st.provider_origin.as_ref().is_some_and(|origin| {
                matches!(
                    origin.selection.projection.route,
                    super::menu_navigation::MenuRoute::Magic
                        | super::menu_navigation::MenuRoute::Abilities
                )
            }) =>
        {
            (
                catalogue_target_help(
                    st,
                    sources.providers.as_deref(),
                    &scene.snapshot,
                    sources.provider_input.is_some(),
                ),
                false,
            )
        }
        // A use from the Items window keeps the window title and asks for the
        // target (docs/items-window-observations.md).
        InputMode::SubTarget(st)
            if st
                .item_origin
                .as_ref()
                .is_some_and(|origin| origin.is_current(&scene.snapshot)) =>
        {
            (
                Some(BarContent {
                    title: help_bar_title(MenuKind::Items).to_string(),
                    counter: None,
                    hint: ITEM_TARGET_HINT.to_string(),
                }),
                false,
            )
        }
        // The usable list keeps its title and shows no help while the target is picked
        // (docs/quick-commands-observations.json usable_items).
        InputMode::SubTarget(st)
            if matches!(st.action, crate::input_mode::SubTargetAction::Item { .. })
                && matches!(&*st.return_to, InputMode::Menu(stack) if stack.current().is_some_and(|l| l.kind == MenuKind::UsableItems)) =>
        {
            (
                Some(BarContent {
                    title: help_bar_title(MenuKind::UsableItems).to_string(),
                    counter: None,
                    hint: String::new(),
                }),
                false,
            )
        }
        InputMode::SubTarget(st)
            if matches!(st.action, crate::input_mode::SubTargetAction::Trade { .. }) =>
        {
            (
                Some(BarContent {
                    title: "Trade".to_string(),
                    counter: None,
                    hint: crate::hud::trade::TRADE_PICK_HINT.to_string(),
                }),
                false,
            )
        }
        InputMode::Bazaar => (
            Some(BarContent {
                title: BAZAAR_TITLE.to_string(),
                counter: None,
                hint: BAZAAR_HINT.to_string(),
            }),
            false,
        ),
        InputMode::Shop => (
            crate::hud::shop::help_bar_content(&shop_screen, &scene.snapshot).map(
                |(title, hint)| BarContent {
                    title,
                    counter: None,
                    hint,
                },
            ),
            false,
        ),
        // The bar stays empty when the profile omits the auction owners.
        InputMode::Auction => (
            auction_screen
                .as_deref()
                .zip(auction_inv.as_deref())
                .map(|(screen, inv)| {
                    let (title, hint) = crate::hud::auction::help_bar_content(
                        screen,
                        &scene.snapshot,
                        inv,
                        sources.status_text.as_deref().map(|text| &text.help),
                    );
                    BarContent {
                        title,
                        counter: None,
                        hint,
                    }
                }),
            false,
        ),
        // zdd8-macros frames 58-60: the held Ctrl/Alt bar. The K.O. prompt
        // owns the bar while the player is down (kuluu-next-ehv).
        InputMode::World => (
            sources
                .death
                .as_ref()
                .and_then(|help| help.0.clone())
                .or_else(|| sources.macro_bar.as_ref().and_then(|help| help.0.clone()))
                .map(|(title, hint)| BarContent {
                    title,
                    counter: None,
                    hint,
                }),
            false,
        ),
        // reference-v30-mh 13-enter: the bar names the focused Mog House row.
        InputMode::Dialog(_) => (
            sources
                .mog_house
                .as_ref()
                .and_then(|help| help.0.clone())
                // The bar of an event's map preview has an empty title cell
                // and names the area of the map, as an event-opened map does.
                .or_else(|| Some((String::new(), sources.event_map_zone_name()?)))
                .map(|(title, hint)| BarContent {
                    title,
                    counter: None,
                    hint,
                }),
            false,
        ),
        InputMode::DeliveryBox => (
            sources
                .delivery
                .as_ref()
                .and_then(|state| {
                    crate::hud::delivery::help_bar_content(
                        state,
                        scene.snapshot.delivery_box.as_ref(),
                    )
                })
                .map(|(title, hint)| BarContent {
                    title: title.into(),
                    counter: None,
                    hint: hint.into(),
                }),
            false,
        ),
        _ => (None, false),
    };

    let Some(content) = content else {
        ordinary.clear();
        if node.display != Display::None {
            node.display = Display::None;
        }
        return;
    };
    if node.display != Display::Flex {
        node.display = Display::Flex;
    }

    let (hide_title, hide_hint) = ordinary.update(&mode, &dynamic, &content.title, &content.hint);
    for (mut legacy, title) in &mut views.legacy_nodes {
        legacy.display = if if title { hide_title } else { hide_hint } {
            Display::None
        } else {
            Display::Flex
        };
    }

    let no_page_action = matches!(&*mode, InputMode::Menu(stack) if stack.current().is_some_and(|l| matches!(l.kind, MenuKind::Map | MenuKind::Provided { .. } | MenuKind::UsableItems | MenuKind::Equipment | MenuKind::EquipSlot(_) | MenuKind::EquipInventory | MenuKind::EquipmentStorage)));
    for (mut node, page, counter) in &mut views.controls {
        let shown = if page {
            is_menu && !no_page_action
        } else {
            counter && content.counter.is_some()
        };
        let want = if shown { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    }
    let (used, capacity) = content.counter.map_or_else(
        || (String::new(), String::new()),
        |(used, capacity)| (used.to_string(), format!("/{capacity}")),
    );
    for (mut text, title, counter, denominator, hint) in &mut views.texts {
        let want = if title {
            content.title.as_str()
        } else if counter {
            used.as_str()
        } else if denominator {
            capacity.as_str()
        } else if hint {
            content.hint.as_str()
        } else {
            continue;
        };
        if text.0 != want {
            text.0 = want.to_string();
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
#[allow(clippy::type_complexity)]
pub struct HelpBarViews<'w, 's> {
    bar: Query<'w, 's, &'static mut Node, With<MenuHelpBar>>,
    controls: Query<
        'w,
        's,
        (
            &'static mut Node,
            Has<MenuHelpPaneSwitch>,
            Has<MenuHelpCounterGroup>,
        ),
        (
            Without<MenuHelpBar>,
            Or<(With<MenuHelpPaneSwitch>, With<MenuHelpCounterGroup>)>,
        ),
    >,
    legacy_nodes: Query<
        'w,
        's,
        (&'static mut Node, Has<MenuHelpTitle>),
        (
            Or<(With<MenuHelpTitle>, With<marquee::HintViewport>)>,
            Without<MenuHelpBar>,
            Without<MenuHelpPaneSwitch>,
            Without<MenuHelpCounterGroup>,
        ),
    >,
    texts: Query<
        'w,
        's,
        (
            &'static mut Text,
            Has<MenuHelpTitle>,
            Has<MenuHelpCounter>,
            Has<MenuHelpCapacity>,
            Has<MenuHelpHint>,
        ),
        Or<(
            With<MenuHelpTitle>,
            With<MenuHelpCounter>,
            With<MenuHelpCapacity>,
            With<MenuHelpHint>,
        )>,
    >,
}

/// Optional help providers, grouped to keep the system under Bevy's
/// parameter limit.
#[derive(bevy::ecs::system::SystemParam)]
pub struct HelpSources<'w> {
    providers: Option<Res<'w, super::menu_navigation::MenuProviders>>,
    provider_input: Option<Res<'w, super::menu_navigation::ProviderMenuInputAvailable>>,
    currency_text: Option<Res<'w, crate::hud::currencies::CurrencyText>>,
    status_text: Option<Res<'w, crate::hud::status_text::StatusText>>,
    trade: Option<Res<'w, crate::hud::trade::TradeState>>,
    macro_bar: Option<Res<'w, crate::hud::macro_bar::MacroBarHelp>>,
    macro_editor: Option<Res<'w, crate::hud::macro_editor::MacroEditorHelp>>,
    config_page: Option<Res<'w, crate::hud::config_page::ConfigPageHelp>>,
    config_submenu: Option<Res<'w, crate::hud::config_submenu::ConfigSubmenuHelp>>,
    death: Option<Res<'w, crate::hud::death_prompt::DeathPromptHelp>>,
    // Map presentation providers are not installed on wasm.
    #[cfg(not(target_arch = "wasm32"))]
    map: Option<Res<'w, crate::hud::map_screen::MapScreenState>>,
    #[cfg(not(target_arch = "wasm32"))]
    zone_names: Option<Res<'w, crate::hud::zone_flash::ZoneNameResolver>>,
    mog_house: Option<Res<'w, crate::hud::mog_house_menu::MogHouseMenuHelp>>,
    delivery: Option<Res<'w, crate::hud::delivery::DeliveryScreenState>>,
    #[cfg(not(target_arch = "wasm32"))]
    event_map: Option<Res<'w, crate::hud::event_map_preview::EventMapPreview>>,
    key_items: Option<Res<'w, crate::hud::key_item_detail::KeyItemDescriptions>>,
}

impl HelpSources<'_> {
    fn map_event_view(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.map.as_ref().is_some_and(|map| map.event_view)
        }
        #[cfg(target_arch = "wasm32")]
        {
            false
        }
    }

    fn map_submode_title(&self) -> Option<&'static str> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.map.as_ref()?.help_title()
        }
        #[cfg(target_arch = "wasm32")]
        {
            None
        }
    }

    fn event_map_zone_name(&self) -> Option<String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let preview = self.event_map.as_ref()?;
            let zone = preview.zone()?;
            match preview.area_name() {
                Some(name) => Some(name.to_string()),
                None => Some((self.zone_names.as_ref()?.0)(zone)?.replace('_', " ")),
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            None
        }
    }

    fn map_zone_name(&self, live_zone: Option<u16>) -> Option<String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.map
                .as_ref()?
                .viewed_zone_name(live_zone, self.zone_names.as_ref()?)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = live_zone;
            None
        }
    }
}

/// Help for the target step of a spell or a job ability picked from its list:
/// the row's name and the line the reference shows
/// (docs/mighty-strikes-menu-observations.json). Other actions have no
/// observed line and get no help.
fn catalogue_target_help(
    state: &crate::input_mode::SubTargetState,
    providers: Option<&super::menu_navigation::MenuProviders>,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    input_available: bool,
) -> Option<BarContent> {
    use super::menu_navigation::{MenuActionId, MenuRoute, MenuRowAction};
    let origin = state.provider_origin.as_ref()?;
    let (route, id, hint) = match state.action {
        crate::input_mode::SubTargetAction::Spell(id) => {
            (MenuRoute::Magic, id, "Select target of spell.")
        }
        crate::input_mode::SubTargetAction::Ability(id) => {
            (MenuRoute::Abilities, id, "Select target of ability.")
        }
        _ => return None,
    };
    if !input_available
        || origin.selection.projection.route != route
        || snapshot.stage != kuluu_snapshot::Stage::InZone
        || snapshot.self_char_id != Some(origin.self_id)
        || snapshot.zone_generation != origin.zone_generation
    {
        return None;
    }
    let row = providers?.resolve(origin.selection).ok()?;
    if row.action != MenuRowAction::Domain(MenuActionId(u64::from(id))) {
        return None;
    }
    Some(BarContent {
        title: row.label.clone(),
        counter: None,
        hint: hint.into(),
    })
}

struct BarContent {
    title: String,
    counter: Option<(usize, usize)>,
    hint: String,
}

/// Retail's status window names the highlighted buff in the top bar. We mirror
/// it while the F-cycle cursor sits on the ribbon: title "Status", a
/// position/total counter, and the buff's name (from the scraped effect table)
/// as the help line. Returns `None` when the player has no active effects.
fn buff_bar_content(snap: &kuluu_snapshot::SceneSnapshot, cursor: usize) -> Option<BarContent> {
    let icons = &snap.status_icons;
    if icons.is_empty() {
        return None;
    }
    let cursor = cursor.min(icons.len() - 1);
    let icon = icons[cursor];
    let name = ffxi_vocab::status_names::lookup(icon).unwrap_or("(Unknown effect)");
    Some(BarContent {
        title: menu::menu_title(MenuKind::Status).to_string(),
        counter: Some((cursor + 1, icons.len())),
        hint: name.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_house_root_help_requires_an_available_provider() {
        use super::super::menu_navigation::{
            MenuPageId, MenuProviderId, MenuProviders, MenuRoute, MenuVerticalPolicy,
        };
        let mut providers = MenuProviders::default();
        let route = MenuRoute::ViewHouse;
        let owner = MenuProviderId("root-help-test");
        providers.register(route, owner).unwrap();
        let key = providers
            .publish(
                route,
                owner,
                MenuPageId::ROOT,
                MenuVerticalPolicy::Clamp,
                "View House".into(),
                Vec::new(),
            )
            .unwrap();
        let mut dynamic = DynamicMenu::default();
        assert_eq!(
            entry_help(MenuKind::Root, 15, &dynamic),
            "This command is not available yet."
        );
        dynamic.provider_owners.insert(route, owner);
        dynamic.provider_roots.insert(route, key);
        assert_eq!(
            entry_help(MenuKind::Root, 15, &dynamic),
            "View contents of Mog House, Mog Case, and other such storage."
        );
        assert_eq!(
            entry_help(MenuKind::Root, 8, &dynamic),
            "Search for other players according to various conditions."
        );
        dynamic.provider_roots.clear();
        assert_eq!(dynamic.root_provider_route(15), Some(route));
        assert_eq!(
            entry_help(MenuKind::Root, 15, &dynamic),
            "This command is not available yet."
        );
        dynamic.provider_owners.clear();
        assert_eq!(
            entry_help(MenuKind::Root, 15, &dynamic),
            "This command is not available yet."
        );
    }

    #[test]
    fn help_desk_root_help_requires_ready_root_not_only_installed_owner() {
        use super::super::menu_navigation::{
            MenuPageId, MenuProviderId, MenuProviders, MenuRoute, MenuVerticalPolicy,
        };
        let route = MenuRoute::HelpDesk;
        let owner = MenuProviderId("help-readiness-test");
        let mut providers = MenuProviders::default();
        providers.register(route, owner).unwrap();
        let key = providers
            .publish(
                route,
                owner,
                MenuPageId::ROOT,
                MenuVerticalPolicy::Clamp,
                "Help Desk".into(),
                Vec::new(),
            )
            .unwrap();
        let mut dynamic = DynamicMenu::default();
        dynamic.provider_owners.insert(route, owner);
        assert_eq!(
            entry_help(MenuKind::Root, 19, &dynamic),
            "This command is not available yet."
        );
        dynamic.provider_roots.insert(route, key);
        assert_eq!(
            entry_help(MenuKind::Root, 19, &dynamic),
            super::super::help_desk::ROOT_HELP
        );
        dynamic.provider_roots.clear();
        assert_eq!(dynamic.root_provider_route(19), Some(route));
        assert_eq!(
            entry_help(MenuKind::Root, 19, &dynamic),
            "This command is not available yet."
        );
    }

    #[test]
    fn provider_header_uses_only_the_projected_page_title_help_and_counter() {
        use crate::hud::menu_navigation::{
            MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId, MenuProviderRow,
            MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface, MenuVerticalPolicy,
        };
        let mut providers = MenuProviders::default();
        let route = MenuRoute::ViewHouse;
        let owner = MenuProviderId("header-test");
        providers.register(route, owner).unwrap();
        providers
            .publish_presented(
                route,
                owner,
                MenuPageId::ROOT,
                MenuPageContent {
                    title: "Storage header".into(),
                    rows: vec![MenuProviderRow {
                        id: MenuRowId(1),
                        label: "Entry".into(),
                        help: "Browse details.".into(),
                        enabled: true,
                        action: MenuRowAction::ReadOnly,
                    }],
                    vertical: MenuVerticalPolicy::Clamp,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        retain_root_backdrop: false,
                        counter: Some((1, 50)),
                    },
                },
            )
            .unwrap();
        let dynamic = DynamicMenu {
            provider: providers.projection(route, MenuPageId::ROOT).cloned(),
            ..Default::default()
        };
        let kind = MenuKind::Provided {
            route,
            page: MenuPageId::ROOT,
        };
        let header = provider_bar_content(kind, 0, &dynamic).unwrap();
        assert_eq!(header.title, "Storage header");
        assert_eq!(header.counter, Some((1, 50)));
        assert_eq!(header.hint, "Browse details.");
        assert!(provider_bar_content(MenuKind::Root, 0, &dynamic).is_none());
        assert!(provider_bar_content(
            MenuKind::Provided {
                route,
                page: MenuPageId(1)
            },
            0,
            &dynamic
        )
        .is_none());
        assert_eq!(provider_bar_content(kind, 1, &dynamic).unwrap().hint, "");
    }

    #[test]
    fn empty_linkshell_provider_keeps_its_help_without_a_selected_row() {
        use crate::hud::menu_navigation::{
            MenuPageId, MenuProviderId, MenuProviders, MenuRoute, MenuVerticalPolicy,
        };
        let mut providers = MenuProviders::default();
        let route = MenuRoute::Linkshell;
        let owner = MenuProviderId("empty-linkshell-test");
        providers.register(route, owner).unwrap();
        providers
            .publish(
                route,
                owner,
                MenuPageId::ROOT,
                MenuVerticalPolicy::Clamp,
                "Linkshell".into(),
                Vec::new(),
            )
            .unwrap();
        let dynamic = DynamicMenu {
            provider: providers.projection(route, MenuPageId::ROOT).cloned(),
            ..Default::default()
        };
        let kind = MenuKind::Provided {
            route,
            page: MenuPageId::ROOT,
        };
        assert_eq!(
            provider_bar_content(kind, 0, &dynamic).unwrap().hint,
            super::super::linkshell::EMPTY_HELP
        );
    }

    #[test]
    fn a_temporary_row_counts_the_temporary_bag() {
        use ffxi_proto::map::container as c;
        let row = |container| crate::hud::menu::DynamicMenuRow {
            label: String::new(),
            action: DynamicMenuAction::OpenItemAction {
                container,
                index: 1,
                item_no: 5431,
            },
        };
        let dynamic = DynamicMenu {
            rows: vec![row(c::LOC_TEMPITEMS), row(c::LOC_INVENTORY)],
            ..Default::default()
        };
        let inv = c::LOC_INVENTORY;
        assert_eq!(
            counter_bag(MenuKind::Items, 0, &dynamic, inv),
            c::LOC_TEMPITEMS
        );
        assert_eq!(counter_bag(MenuKind::Items, 1, &dynamic, inv), inv);
        assert_eq!(counter_bag(MenuKind::UsableItems, 0, &dynamic, inv), inv);
    }

    #[test]
    fn usable_items_list_hides_the_page_hint_and_titles_its_target_step() {
        use crate::input_mode::{MenuStack, SubTargetAction, SubTargetState};
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<InputMode>()
            .init_resource::<DynamicMenu>()
            .init_resource::<crate::snapshot::SceneState>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<ItemMenuFocus>()
            .init_resource::<crate::hud::check_view::CheckTarget>()
            .init_resource::<crate::hud::auction::AuctionScreenState>()
            .init_resource::<crate::hud::auction::AuctionSellInventory>()
            .init_resource::<crate::hud::shop::ShopScreenState>()
            .add_plugins(MenuHelpBarPlugin::new(Startup));
        let list = InputMode::Menu(MenuStack::direct(MenuKind::UsableItems));
        app.insert_resource(list.clone());
        app.update();
        let world = app.world_mut();
        let page = world
            .query_filtered::<&Node, With<MenuHelpPaneSwitch>>()
            .single(world)
            .unwrap();
        assert_eq!(page.display, Display::None);

        let action = SubTargetAction::Item {
            container: 0,
            index: 6,
            item_no: 4148,
        };
        app.insert_resource(InputMode::SubTarget(SubTargetState::open(action, 0, list)));
        app.update();
        let world = app.world_mut();
        let bar = world
            .query_filtered::<&Node, With<MenuHelpBar>>()
            .single(world)
            .unwrap();
        assert_eq!(bar.display, Display::Flex);
        let title = world
            .query_filtered::<&Text, With<MenuHelpTitle>>()
            .single(world)
            .unwrap();
        assert_eq!(title.0, "Items");
        let hint = world
            .query_filtered::<&Text, With<MenuHelpHint>>()
            .single(world)
            .unwrap();
        assert_eq!(hint.0, "");

        // An item target step entered from another menu has no observed bar.
        let other = InputMode::Menu(MenuStack::direct(MenuKind::Items));
        app.insert_resource(InputMode::SubTarget(SubTargetState::open(
            action,
            0,
            other.clone(),
        )));
        app.update();
        let world = app.world_mut();
        let bar = world
            .query_filtered::<&Node, With<MenuHelpBar>>()
            .single(world)
            .unwrap();
        assert_eq!(bar.display, Display::None);

        // A use from the Items window keeps its title and asks for the target
        // until the zone changes.
        let snapshot = &mut world.resource_mut::<crate::snapshot::SceneState>().snapshot;
        snapshot.stage = kuluu_snapshot::Stage::InZone;
        snapshot.self_char_id = Some(7);
        let snapshot = snapshot.clone();
        let mut picker = SubTargetState::open(action, 0, other);
        picker.item_origin =
            crate::input_mode::ItemListOrigin::new(MenuStack::direct(MenuKind::Items), &snapshot);
        app.insert_resource(InputMode::SubTarget(picker));
        app.update();
        let world = app.world_mut();
        let title = world
            .query_filtered::<&Text, With<MenuHelpTitle>>()
            .single(world)
            .unwrap();
        assert_eq!(title.0, "Items");
        let hint = world
            .query_filtered::<&Text, With<MenuHelpHint>>()
            .single(world)
            .unwrap();
        assert_eq!(hint.0, "Select target to use item on.");
        world
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        let world = app.world_mut();
        let bar = world
            .query_filtered::<&Node, With<MenuHelpBar>>()
            .single(world)
            .unwrap();
        assert_eq!(bar.display, Display::None);
    }

    #[test]
    fn bazaar_pages_keep_the_set_bazaar_title_over_their_menu_title() {
        use crate::hud::menu_navigation::{
            MenuPageId, MenuProviderId, MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction,
            MenuRowId, MenuVerticalPolicy,
        };
        use crate::hud::own_bazaar;
        let mut providers = MenuProviders::default();
        let route = MenuRoute::Bazaar;
        let owner = MenuProviderId("bazaar-title-test");
        providers.register(route, owner).unwrap();
        providers
            .publish(
                route,
                owner,
                MenuPageId::ROOT,
                MenuVerticalPolicy::Wrap,
                own_bazaar::MENU_TITLE.into(),
                vec![MenuProviderRow {
                    id: MenuRowId(0),
                    label: "Set Prices".into(),
                    help: own_bazaar::SET_PRICES_HELP.into(),
                    enabled: true,
                    action: MenuRowAction::ReadOnly,
                }],
            )
            .unwrap();
        let dynamic = DynamicMenu {
            provider: providers.projection(route, MenuPageId::ROOT).cloned(),
            ..Default::default()
        };
        let bar =
            provider_bar_content(own_bazaar::OwnBazaarPage::Root.kind(), 0, &dynamic).unwrap();
        assert_eq!(bar.title, "Set Bazaar");
        assert_eq!(bar.hint, own_bazaar::SET_PRICES_HELP);
    }

    #[test]
    fn provider_page_hint_is_hidden_without_changing_header_or_legacy_controls() {
        use crate::hud::menu_navigation::{
            MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId, MenuProviderRow,
            MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuVerticalPolicy,
        };
        use crate::input_mode::MenuStack;
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<InputMode>()
            .init_resource::<DynamicMenu>()
            .init_resource::<crate::snapshot::SceneState>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<ItemMenuFocus>()
            .init_resource::<crate::hud::check_view::CheckTarget>()
            .init_resource::<crate::hud::auction::AuctionScreenState>()
            .init_resource::<crate::hud::auction::AuctionSellInventory>()
            .init_resource::<crate::hud::shop::ShopScreenState>()
            .add_plugins(MenuHelpBarPlugin::new(Startup));
        let page_display = |world: &mut World| {
            world
                .query_filtered::<&Node, With<MenuHelpPaneSwitch>>()
                .single(world)
                .unwrap()
                .display
        };
        for route in MenuRoute::ALL {
            let owner = MenuProviderId("hint-policy-test");
            let mut providers = MenuProviders::default();
            providers.register(route, owner).unwrap();
            providers
                .publish_presented(
                    route,
                    owner,
                    MenuPageId::ROOT,
                    MenuPageContent {
                        title: "Owned header".into(),
                        rows: vec![MenuProviderRow {
                            id: MenuRowId(1),
                            label: "Entry".into(),
                            help: "Owned help.".into(),
                            enabled: true,
                            action: MenuRowAction::ReadOnly,
                        }],
                        vertical: MenuVerticalPolicy::Clamp,
                        presentation: MenuPresentation {
                            counter: Some((7, 50)),
                            ..Default::default()
                        },
                    },
                )
                .unwrap();
            app.world_mut().resource_mut::<DynamicMenu>().provider =
                providers.projection(route, MenuPageId::ROOT).cloned();
            let kind = MenuKind::Provided {
                route,
                page: MenuPageId::ROOT,
            };
            for root_origin in [false, true] {
                let stack = if root_origin {
                    let mut stack = MenuStack::root();
                    stack.push(kind);
                    stack
                } else {
                    MenuStack::direct(kind)
                };
                app.insert_resource(InputMode::Menu(stack));
                app.update();
                let world = app.world_mut();
                assert_eq!(page_display(world), Display::None);
                assert_eq!(
                    world
                        .query_filtered::<&Text, With<MenuHelpTitle>>()
                        .single(world)
                        .unwrap()
                        .0,
                    if route == MenuRoute::Bazaar {
                        crate::hud::own_bazaar::HELP_TITLE
                    } else {
                        "Owned header"
                    }
                );
                assert_eq!(
                    world
                        .query_filtered::<&Text, With<MenuHelpHint>>()
                        .single(world)
                        .unwrap()
                        .0,
                    "Owned help."
                );
                assert_eq!(
                    world
                        .query_filtered::<&Text, With<MenuHelpCounter>>()
                        .single(world)
                        .unwrap()
                        .0,
                    "7"
                );
                assert_eq!(
                    world
                        .query_filtered::<&Text, With<MenuHelpCapacity>>()
                        .single(world)
                        .unwrap()
                        .0,
                    "/50"
                );
                assert_eq!(
                    world
                        .query_filtered::<&Node, With<MenuHelpCounterGroup>>()
                        .single(world)
                        .unwrap()
                        .display,
                    Display::Flex
                );
            }
            app.world_mut().resource_mut::<DynamicMenu>().provider = None;
            app.update();
            assert_eq!(
                page_display(app.world_mut()),
                Display::None,
                "provider loss must not advertise a transition"
            );
        }
        for (kind, expected) in [
            (MenuKind::Root, Display::Flex),
            // The reference Map help bar carries no page key hint
            // (artifacts/parity-survey-20261111/ref-sh104/ws-a.png).
            (MenuKind::Map, Display::None),
            (MenuKind::Equipment, Display::None),
            (MenuKind::EquipSlot(0), Display::None),
            (MenuKind::EquipInventory, Display::None),
            (MenuKind::EquipmentStorage, Display::None),
        ] {
            app.insert_resource(InputMode::Menu(MenuStack::direct(kind)));
            app.update();
            assert_eq!(
                page_display(app.world_mut()),
                expected,
                "legacy policy for {kind:?}"
            );
        }
        app.insert_resource(InputMode::World);
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<&Node, With<MenuHelpBar>>()
                .single(world)
                .unwrap()
                .display,
            Display::None
        );
    }

    #[test]
    fn the_treasure_decision_keeps_the_pool_title_in_the_bar() {
        let decision = MenuKind::TreasureAction {
            slot: 0,
            item_no: 4096,
        };
        assert_eq!(help_bar_title(decision), "Treasure Pool");
        assert_eq!(help_bar_title(MenuKind::TreasurePool), "Treasure Pool");
        let item = MenuKind::ItemAction {
            container: 0,
            index: 1,
            item_no: 4096,
        };
        assert_eq!(help_bar_title(item), "Items");
    }

    #[test]
    fn equipment_help_tracks_internal_slot_indices_and_candidate_focus() {
        let dynamic = DynamicMenu::default();
        assert_eq!(help_bar_title(MenuKind::Equipment), "Equipment");
        assert_eq!(help_bar_title(MenuKind::EquipSlot(6)), "Equipment");
        assert_eq!(
            entry_help(MenuKind::Equipment, 6, &dynamic),
            "Hands (Gauntlets, gloves, etc.)"
        );
        assert_eq!(
            entry_help(MenuKind::Equipment, 8, &dynamic),
            "Feet (Greaves, boots, and other footwear)"
        );
        assert_eq!(
            entry_help(MenuKind::EquipSlot(6), 0, &dynamic),
            "Select an item."
        );
        assert_eq!(entry_help(MenuKind::Items, 0, &dynamic), "Select an item.");
    }

    /// kuluu-next-rmo.1: every observed Config category has its settled help.
    #[test]
    fn every_config_category_has_reference_help() {
        for label in menu::CONFIG_CATEGORY_ENTRIES {
            assert!(!config_category_help(label).is_empty(), "{label}");
        }
        assert_eq!(
            config_category_help("Windows"),
            "Adjust log window settings."
        );
        assert_eq!(root_entry_help("Config"), "Change the game's options.");
    }

    #[test]
    fn root_help_covers_every_root_entry() {
        // A root entry without a help line renders an empty bar segment —
        // catch new entries that forget to add one.
        let dynamic = DynamicMenu::default();
        for idx in 0..menu::entry_count(MenuKind::Root, &dynamic, true) {
            let label = menu::entry_label(MenuKind::Root, idx, &dynamic);
            assert!(
                !root_entry_help(label).is_empty(),
                "root entry {label:?} has no help line"
            );
        }
    }

    #[test]
    fn known_zero_capacity_empty_bag_keeps_legacy_header_omission() {
        let snap = kuluu_snapshot::SceneSnapshot {
            containers: vec![kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 0,
                items: Vec::new(),
            }],
            ..default()
        };
        assert_eq!(bag_counter(MenuKind::Items, &snap, 0), None);
        assert_eq!(bag_counter(MenuKind::UsableItems, &snap, 0), None);
    }

    #[test]
    fn item_lists_count_bag_fill_not_cursor() {
        use kuluu_snapshot::{ContainerView, InventoryItem, SceneSnapshot};
        let inv = ffxi_proto::map::container::LOC_INVENTORY;
        let item = |index: u8, item_no: u16| InventoryItem {
            container: inv,
            index,
            item_no,
            quantity: 1,
            locked: false,
            unselectable: false,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        };
        let snap = SceneSnapshot {
            containers: vec![ContainerView {
                id: inv,
                capacity: 58,
                // Gil in slot 0 is not counted (zdd15-detail frame 04).
                items: vec![
                    item(0, ffxi_proto::map::GIL_ITEM_NO),
                    item(1, 4096),
                    item(2, 4097),
                ],
            }],
            ..Default::default()
        };
        assert_eq!(bag_counter(MenuKind::Items, &snap, inv), Some((2, 58)));
        // The usable list counts usable over carried.
        assert_eq!(
            bag_counter(MenuKind::UsableItems, &snap, inv),
            Some((crate::hud::menu::usable_item_rows(&snap).len(), 2))
        );
        assert_eq!(bag_counter(MenuKind::Root, &snap, inv), None);
    }

    /// The Mog Menu opens the Locker without a lease as an empty bag; the
    /// reference counts it against the legacy display capacity.
    #[test]
    fn unleased_locker_counts_against_its_display_capacity() {
        let locker = ffxi_proto::map::container::LOC_MOGLOCKER;
        let mut snap = kuluu_snapshot::SceneSnapshot {
            myroom: Some(kuluu_snapshot::MyRoom {
                model: 1,
                sub_map: 0,
            }),
            storage_access: Some(kuluu_snapshot::StorageAccessFacts {
                legacy_display_capacities: vec![30; 18],
                satchel_selectable: true,
                locker_access: false,
            }),
            ..default()
        };
        assert_eq!(bag_counter(MenuKind::Items, &snap, locker), Some((0, 30)));
        snap.myroom = None;
        assert_eq!(bag_counter(MenuKind::Items, &snap, locker), None);
    }

    #[test]
    fn unleased_locker_pane_stands_alone() {
        let locker = ffxi_proto::map::container::LOC_MOGLOCKER;
        let mut snap = kuluu_snapshot::SceneSnapshot {
            myroom: Some(kuluu_snapshot::MyRoom {
                model: 1,
                sub_map: 0,
            }),
            storage_access: Some(kuluu_snapshot::StorageAccessFacts {
                legacy_display_capacities: vec![0; 18],
                satchel_selectable: true,
                locker_access: false,
            }),
            ..default()
        };
        assert!(crate::hud::item_screen::unleased_locker_pane(&snap, locker));
        assert!(!crate::hud::item_screen::unleased_locker_pane(
            &snap,
            ffxi_proto::map::container::LOC_INVENTORY
        ));
        snap.myroom = None;
        assert!(!crate::hud::item_screen::unleased_locker_pane(
            &snap, locker
        ));
    }

    #[test]
    fn buff_bar_names_the_cursor_slot() {
        use kuluu_snapshot::SceneSnapshot;
        // 40 = Protect, 41 = Shell (status_names scrape).
        let snap = SceneSnapshot {
            status_icons: vec![40, 41],
            ..Default::default()
        };
        let c = buff_bar_content(&snap, 1).expect("has effects");
        assert_eq!(c.title, "Status");
        assert_eq!(c.counter, Some((2, 2)));
        assert_eq!(c.hint, "Shell");
    }

    #[test]
    fn ribbon_focus_drives_the_live_bar_system() {
        use crate::hud::item_screen::ItemScreenContainer;
        use crate::input_mode::{PassiveCursorFocus, PassiveCursorState};
        use crate::snapshot::SceneState;
        use kuluu_snapshot::SceneSnapshot;

        let mut app = App::new();
        app.init_resource::<InputMode>()
            .init_resource::<DynamicMenu>()
            .init_resource::<ItemScreenContainer>()
            .init_resource::<ItemMenuFocus>()
            .init_resource::<crate::hud::check_view::CheckTarget>()
            .init_resource::<crate::hud::auction::AuctionScreenState>()
            .init_resource::<crate::hud::auction::AuctionSellInventory>()
            .init_resource::<crate::hud::shop::ShopScreenState>();

        let scene = SceneState {
            snapshot: SceneSnapshot {
                status_icons: vec![40, 41],
                ..Default::default()
            },
            ..Default::default()
        };
        app.insert_resource(scene);
        app.insert_resource(InputMode::PassiveCursor(PassiveCursorState {
            focus: PassiveCursorFocus::StatusIcons,
            status_cursor: 1,
            chat_expanded: false,
        }));

        app.add_systems(Startup, spawn_menu_help_bar);
        app.add_systems(Update, update_menu_help_bar);
        app.update();

        // The bar unhides and its title/counter/hint reflect the highlighted buff.
        let bar_shown = app
            .world_mut()
            .query_filtered::<&Node, With<MenuHelpBar>>()
            .single(app.world())
            .map(|n| n.display == Display::Flex)
            .unwrap();
        assert!(
            bar_shown,
            "bar must be visible while ribbon holds the cursor"
        );

        let title = app
            .world_mut()
            .query_filtered::<&Text, With<MenuHelpTitle>>()
            .single(app.world())
            .unwrap()
            .0
            .clone();
        let hint = app
            .world_mut()
            .query_filtered::<&Text, With<MenuHelpHint>>()
            .single(app.world())
            .unwrap()
            .0
            .clone();
        assert_eq!(title, "Status");
        assert_eq!(hint, "Shell", "cursor 1 names the second effect");
    }

    /// A profile without the auction owners leaves no auction state; the bar
    /// still runs in auction mode and stays hidden.
    #[test]
    fn auction_mode_without_auction_owners_hides_the_bar() {
        let mut app = App::new();
        app.init_resource::<DynamicMenu>()
            .init_resource::<crate::snapshot::SceneState>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<ItemMenuFocus>()
            .init_resource::<crate::hud::check_view::CheckTarget>()
            .init_resource::<crate::hud::shop::ShopScreenState>()
            .insert_resource(InputMode::Auction);
        app.add_systems(Startup, spawn_menu_help_bar);
        app.add_systems(Update, update_menu_help_bar);
        app.update();

        let display = app
            .world_mut()
            .query_filtered::<&Node, With<MenuHelpBar>>()
            .single(app.world())
            .unwrap()
            .display;
        assert_eq!(display, Display::None);
    }

    #[test]
    fn buff_bar_clamps_stale_cursor_and_hides_when_empty() {
        use kuluu_snapshot::SceneSnapshot;
        let snap = SceneSnapshot {
            status_icons: vec![40],
            ..Default::default()
        };
        // Cursor past the end (e.g. a buff expired) clamps to the last slot.
        assert_eq!(buff_bar_content(&snap, 9).unwrap().hint, "Protect");
        let empty = SceneSnapshot::default();
        assert!(buff_bar_content(&empty, 0).is_none());
    }
    #[test]
    fn plugin_owns_one_toolbar_and_updates_capacity_without_stale_content() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<InputMode>()
            .init_resource::<DynamicMenu>()
            .init_resource::<crate::snapshot::SceneState>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<ItemMenuFocus>()
            .init_resource::<crate::hud::check_view::CheckTarget>()
            .init_resource::<crate::hud::auction::AuctionScreenState>()
            .init_resource::<crate::hud::auction::AuctionSellInventory>()
            .init_resource::<crate::hud::shop::ShopScreenState>()
            .add_plugins(MenuHelpBarPlugin::new(Startup));
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .containers
            .push(kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 30,
                items: vec![],
            });
        let mut stack = crate::input_mode::MenuStack::root();
        stack.push(MenuKind::Items);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<Entity, With<MenuHelpBar>>()
                .iter(world)
                .count(),
            1
        );
        let count = world
            .query_filtered::<(&Text, &ChildOf), With<MenuHelpCounter>>()
            .single(world)
            .unwrap();
        assert_eq!(count.0 .0, "0");
        let group = count.1.parent();
        assert!(world.get::<MenuHelpCounterGroup>(group).is_some());
        let title_segment = world.get::<ChildOf>(group).unwrap().parent();
        let title = world
            .query_filtered::<&ChildOf, With<MenuHelpTitle>>()
            .single(world)
            .unwrap();
        assert_eq!(title.parent(), title_segment);
        assert_eq!(
            world
                .query_filtered::<&Text, With<MenuHelpCapacity>>()
                .single(world)
                .unwrap()
                .0,
            "/30"
        );
        world
            .resource_mut::<crate::hud::item_screen::ItemScreenContainer>()
            .0 = 1;
        app.update();
        let world = app.world_mut();
        assert_eq!(world.get::<Node>(group).unwrap().display, Display::None);
        assert!(world
            .query_filtered::<&Text, With<MenuHelpCounter>>()
            .single(world)
            .unwrap()
            .0
            .is_empty());
        app.insert_resource(InputMode::World);
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<&Node, With<MenuHelpBar>>()
                .single(world)
                .unwrap()
                .display,
            Display::None
        );
        let root = world
            .query_filtered::<Entity, With<MenuHelpBar>>()
            .single(world)
            .unwrap();
        assert!(world.get::<crate::components::InGameEntity>(root).is_some());
        world.despawn(root);
        assert_eq!(
            world
                .query_filtered::<Entity, With<MenuHelpHint>>()
                .iter(world)
                .count(),
            0
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<MenuHelpCaption>>()
                .iter(world)
                .count(),
            0
        );
    }

    #[test]
    fn owned_spell_picker_help_uses_the_current_qualified_row_only() {
        use super::super::menu_navigation::{
            MenuActionId, MenuPageId, MenuProviderId, MenuProviderRow, MenuProviders, MenuRoute,
            MenuRowAction, MenuRowId, MenuRowSelection, MenuVerticalPolicy,
        };
        let snapshot = kuluu_snapshot::SceneSnapshot {
            stage: kuluu_snapshot::Stage::InZone,
            self_char_id: Some(7),
            ..default()
        };
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("target-help-test");
        providers.register(MenuRoute::Magic, owner).unwrap();
        let key = providers
            .publish(
                MenuRoute::Magic,
                owner,
                MenuPageId(1),
                MenuVerticalPolicy::Wrap,
                "Magic List".into(),
                vec![MenuProviderRow {
                    id: MenuRowId(1),
                    label: "Cure".into(),
                    help: "Restores HP.".into(),
                    enabled: true,
                    action: MenuRowAction::Domain(MenuActionId(1)),
                }],
            )
            .unwrap();
        let mut picker = crate::input_mode::SubTargetState::open(
            crate::input_mode::SubTargetAction::Spell(1),
            0,
            InputMode::World,
        );
        assert!(catalogue_target_help(&picker, Some(&providers), &snapshot, true).is_none());
        picker.provider_origin = Some(crate::input_mode::ProviderTargetOrigin {
            selection: MenuRowSelection {
                projection: key,
                row: MenuRowId(1),
            },
            self_id: 7,
            zone_generation: 0,
            confirm_to: None,
        });
        let content = catalogue_target_help(&picker, Some(&providers), &snapshot, true).unwrap();
        assert_eq!(content.title, "Cure");
        assert_eq!(content.hint, "Select target of spell.");
        assert_eq!(content.counter, None);
        assert!(catalogue_target_help(&picker, None, &snapshot, true).is_none());
        assert!(catalogue_target_help(&picker, Some(&providers), &snapshot, false).is_none());
        let mut replaced = snapshot.clone();
        replaced.self_char_id = Some(8);
        assert!(catalogue_target_help(&picker, Some(&providers), &replaced, true).is_none());

        picker.action = crate::input_mode::SubTargetAction::Spell(2);
        assert!(catalogue_target_help(&picker, Some(&providers), &snapshot, true).is_none());
        picker.action = crate::input_mode::SubTargetAction::Spell(1);
        providers.clear_page(MenuRoute::Magic, MenuPageId(1));
        assert!(catalogue_target_help(&picker, Some(&providers), &snapshot, true).is_none());
    }
    /// The reference shows the ability's name and this line in the target
    /// step of Mighty Strikes (docs/mighty-strikes-menu-observations.json).
    #[test]
    fn a_job_ability_target_step_names_the_ability() {
        use crate::hud::menu_navigation::{
            MenuActionId, MenuPageId, MenuProviderId, MenuProviderRow, MenuProviders, MenuRoute,
            MenuRowAction, MenuRowId, MenuRowSelection, MenuVerticalPolicy,
        };
        let snapshot = kuluu_snapshot::SceneSnapshot {
            stage: kuluu_snapshot::Stage::InZone,
            self_char_id: Some(7),
            ..default()
        };
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("ability-target-help-test");
        providers.register(MenuRoute::Abilities, owner).unwrap();
        let key = providers
            .publish(
                MenuRoute::Abilities,
                owner,
                MenuPageId(2),
                MenuVerticalPolicy::Wrap,
                "Abilities".into(),
                vec![MenuProviderRow {
                    id: MenuRowId(528),
                    label: "Mighty Strikes".into(),
                    help: "Turns all melee attacks into critical hits.".into(),
                    enabled: true,
                    action: MenuRowAction::Domain(MenuActionId(16)),
                }],
            )
            .unwrap();
        let mut picker = crate::input_mode::SubTargetState::open(
            crate::input_mode::SubTargetAction::Ability(16),
            0,
            InputMode::World,
        );
        picker.provider_origin = Some(crate::input_mode::ProviderTargetOrigin {
            selection: MenuRowSelection {
                projection: key,
                row: MenuRowId(528),
            },
            self_id: 7,
            zone_generation: 0,
            confirm_to: None,
        });
        let content = catalogue_target_help(&picker, Some(&providers), &snapshot, true).unwrap();
        assert_eq!(content.title, "Mighty Strikes");
        assert_eq!(content.hint, "Select target of ability.");

        // A weapon skill has no observed line.
        picker.action = crate::input_mode::SubTargetAction::WeaponSkill(16);
        assert!(catalogue_target_help(&picker, Some(&providers), &snapshot, true).is_none());
    }

    fn ordinary_help_fixture() -> App {
        let mut app = App::new();
        super::super::catalogue_menu::tests::synthetic_art(&mut app);
        app.add_plugins(super::super::catalogue_menu::CatalogueOrdinaryTypographyPlugin)
            .init_resource::<Time<Real>>()
            .init_resource::<DynamicMenu>()
            .init_resource::<crate::snapshot::SceneState>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<ItemMenuFocus>()
            .init_resource::<crate::hud::check_view::CheckTarget>()
            .init_resource::<crate::hud::auction::AuctionScreenState>()
            .init_resource::<crate::hud::auction::AuctionSellInventory>()
            .init_resource::<crate::hud::shop::ShopScreenState>()
            .add_plugins(MenuHelpBarPlugin::new(Startup));
        app.world_mut().spawn((
            Window {
                resolution: (1280, 720).into(),
                ..default()
            },
            PrimaryWindow,
        ));
        set_ordinary_help_page(&mut app, "Magic List", "Restores target's HP.");
        app
    }
    fn set_ordinary_help_page(app: &mut App, title: &str, hint: &str) {
        use super::super::menu_navigation::*;
        let mut providers = MenuProviders::default();
        let owner = MenuProviderId("ordinary-help-fixture");
        providers.register(MenuRoute::Magic, owner).unwrap();
        providers
            .publish(
                MenuRoute::Magic,
                owner,
                MenuPageId::ROOT,
                MenuVerticalPolicy::Clamp,
                title.into(),
                vec![MenuProviderRow {
                    id: MenuRowId(1),
                    label: "White Magic".into(),
                    help: hint.into(),
                    enabled: true,
                    action: MenuRowAction::ReadOnly,
                }],
            )
            .unwrap();
        app.world_mut().resource_mut::<DynamicMenu>().provider = providers
            .projection(MenuRoute::Magic, MenuPageId::ROOT)
            .cloned();
        app.insert_resource(InputMode::Menu(crate::MenuStack::direct(
            MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MenuPageId::ROOT,
            },
        )));
    }
    fn legacy_title_display(world: &mut World) -> Display {
        world
            .query_filtered::<&Node, With<MenuHelpTitle>>()
            .single(world)
            .unwrap()
            .display
    }
    #[test]
    fn ordinary_help_uses_fixed_clips_one_writer_and_cleans_up_on_profile_or_mode_loss() {
        let mut app = ordinary_help_fixture();
        app.update();
        assert_eq!(legacy_title_display(app.world_mut()), Display::None);
        let world = app.world_mut();
        let surface = world
            .query_filtered::<Entity, With<CatalogueHelpSurface>>()
            .single(world)
            .unwrap();
        assert!(world.get::<Pickable>(surface).is_some());
        let request = world.get::<CataloguePanelRequest>(surface).unwrap();
        assert_eq!(
            request.required_quads.len(),
            "Magic ListRestores target's HP.".chars().count()
        );
        for (index, entity) in request.required_quads.iter().enumerate() {
            let parent = world.get::<ChildOf>(*entity).unwrap().parent();
            let clip = world.get::<Node>(parent).unwrap();
            assert_eq!(
                (clip.left, clip.width, clip.height),
                if index < 10 {
                    (Val::Px(20.0), Val::Px(104.0), Val::Px(720.0))
                } else {
                    (Val::Px(136.0), Val::Px(1008.0), Val::Px(720.0))
                }
            );
            assert_eq!(world.get::<Node>(*entity).unwrap().top, Val::Px(24.0));
            assert_eq!(
                world
                    .get::<crate::byte_space_ui::ByteSpaceUiQuad>(*entity)
                    .unwrap()
                    .tint_argb,
                0x80808080
            );
            assert!(world
                .get::<crate::byte_space_ui::ByteSpaceUiAlphaTest>(*entity)
                .is_some());
        }
        app.update();
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<CatalogueHelpSurface>>()
                .iter(app.world())
                .count(),
            1
        );
        app.world_mut()
            .remove_resource::<crate::catalogue_art::CatalogueOrdinaryFaceSelection>();
        app.update();
        assert_eq!(legacy_title_display(app.world_mut()), Display::Flex);
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<CatalogueHelpSurface>>()
                .iter(app.world())
                .count(),
            0
        );
        app.insert_resource(crate::catalogue_art::CatalogueOrdinaryFaceSelection(Some(
            crate::catalogue_art::CatalogueOrdinaryFace::OctoberEnglish,
        )));
        app.update();
        set_ordinary_help_page(&mut app, "", "Sort list?");
        app.update();
        let world = app.world_mut();
        let request = world
            .query::<&CataloguePanelRequest>()
            .single(world)
            .unwrap();
        assert_eq!(request.required_quads.len(), "Sort list?".chars().count());
        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<CatalogueHelpSurface>>()
                .iter(app.world())
                .count(),
            0
        );
    }
    #[test]
    fn ordinary_help_supported_asset_loss_hides_both_and_restores_without_a_fallback() {
        let mut app = ordinary_help_fixture();
        app.update();
        let image = app
            .world()
            .resource::<crate::catalogue_art::CatalogueArt>()
            .ordinary_glyph(
                Some(crate::catalogue_art::CatalogueOrdinaryFace::OctoberEnglish),
                'M',
            )
            .unwrap()
            .element
            .parts()[0]
            .prepared
            .image
            .clone();
        let saved = app
            .world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(image.id())
            .unwrap();
        app.update();
        assert_eq!(legacy_title_display(app.world_mut()), Display::None);
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<CatalogueHelpSurface>>()
                .iter(app.world())
                .count(),
            0
        );
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(image.id(), saved)
            .unwrap();
        app.update();
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<CatalogueHelpSurface>>()
                .iter(app.world())
                .count(),
            1
        );
        set_ordinary_help_page(&mut app, "é", &"W".repeat(200));
        app.update();
        assert_eq!(legacy_title_display(app.world_mut()), Display::Flex);
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<CatalogueHelpSurface>>()
                .iter(app.world())
                .count(),
            0
        );
        set_ordinary_help_page(&mut app, "Magic List", "Restores HP.");
        app.world_mut()
            .query_filtered::<&mut Window, With<PrimaryWindow>>()
            .single_mut(app.world_mut())
            .unwrap()
            .resolution
            .set(1024.0, 768.0);
        app.update();
        assert_eq!(legacy_title_display(app.world_mut()), Display::Flex);
    }
    #[test]
    fn ordinary_help_matches_the_effective_ui_viewport_and_rejects_invalid_scales() {
        let mut app = ordinary_help_fixture();
        app.insert_resource(UiScale(2.0));
        app.update();
        assert_eq!(legacy_title_display(app.world_mut()), Display::Flex);
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<CatalogueHelpSurface>>()
                .iter(app.world())
                .count(),
            0
        );
        {
            let world = app.world_mut();
            world
                .query_filtered::<&mut Window, With<PrimaryWindow>>()
                .single_mut(world)
                .unwrap()
                .resolution
                .set(2560.0, 1440.0);
        }
        app.update();
        assert_eq!(legacy_title_display(app.world_mut()), Display::None);
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<CatalogueHelpSurface>>()
                .iter(app.world())
                .count(),
            1
        );
        for invalid in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            app.insert_resource(UiScale(invalid));
            app.update();
            assert_eq!(legacy_title_display(app.world_mut()), Display::Flex);
            assert_eq!(
                app.world_mut()
                    .query_filtered::<Entity, With<CatalogueHelpSurface>>()
                    .iter(app.world())
                    .count(),
                0
            );
        }
        app.insert_resource(UiScale(2.0));
        app.update();
        assert_eq!(legacy_title_display(app.world_mut()), Display::None);
    }

    #[test]
    fn ordinary_help_rebuilds_for_explicit_camera_change_and_default_camera_handoff() {
        fn surface(world: &mut World) -> Entity {
            world
                .query_filtered::<Entity, With<CatalogueHelpSurface>>()
                .single(world)
                .unwrap()
        }
        let mut app = ordinary_help_fixture();
        app.update();
        let initial = surface(app.world_mut());
        assert!(app
            .world()
            .get::<bevy::ui::UiTargetCamera>(initial)
            .is_none());
        let bar = app
            .world_mut()
            .query_filtered::<Entity, With<MenuHelpBar>>()
            .single(app.world())
            .unwrap();
        let first_camera = app.world_mut().spawn_empty().id();
        let second_camera = app.world_mut().spawn_empty().id();
        for camera in [first_camera, second_camera] {
            let previous = surface(app.world_mut());
            app.world_mut()
                .entity_mut(bar)
                .insert(bevy::ui::UiTargetCamera(camera));
            app.update();
            let replacement = surface(app.world_mut());
            assert_ne!(previous, replacement);
            assert!(app.world().get::<CatalogueHelpSurface>(previous).is_none());
            assert_eq!(
                app.world()
                    .get::<bevy::ui::UiTargetCamera>(replacement)
                    .unwrap()
                    .0,
                camera
            );
            assert_eq!(
                app.world()
                    .get::<CatalogueHelpSurface>(replacement)
                    .unwrap()
                    .camera,
                Some(camera)
            );
        }
        let previous = surface(app.world_mut());
        app.world_mut()
            .entity_mut(bar)
            .remove::<bevy::ui::UiTargetCamera>();
        app.update();
        let inherited = surface(app.world_mut());
        assert_ne!(previous, inherited);
        assert!(app
            .world()
            .get::<bevy::ui::UiTargetCamera>(inherited)
            .is_none());
        assert_eq!(
            app.world()
                .get::<CatalogueHelpSurface>(inherited)
                .unwrap()
                .camera,
            None
        );
        assert_eq!(legacy_title_display(app.world_mut()), Display::None);
    }
}
