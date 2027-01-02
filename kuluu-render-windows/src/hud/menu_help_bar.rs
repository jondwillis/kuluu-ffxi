//! Top menu bar (kuluu-5ndh): whenever a menu is open, a bar spans the
//! top of the game window — menu title, an inventory used/capacity counter for
//! item lists, a one-line help string for the highlighted entry, and a "Help"
//! label at the far right. Unverified lead: seen on a private-server client
//! (horizonxi-2023); no pinned-executable observation is recorded. The counter
//! is bag fill, NOT cursor position.

mod empty_fade;
mod marquee;
mod remove_all;
mod search_download;
mod spend_question;

use crate::hud::style::pt;
use bevy::prelude::*;

pub use marquee::MenuHelpScrollSet;

use crate::hud::chrome::{panel_frame, spawn_title_row_at, PanelChrome, TitlePlace};
use crate::hud::item_detail::{ItemMenuFocus, SortOptionId};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu::{self, DynamicMenu, DynamicMenuAction};
use crate::hud::party_menu::PartyRoleRows;
use crate::hud::style::{self, theme};
use kuluu_render_ui::input_hints::{HintText, InputHints};
use kuluu_render_ui::input_mode::{InputMode, MenuKind, PassiveCursorFocus};

#[derive(Component)]
#[require(crate::hud::chrome::HelpRowSurface)]
pub struct MenuHelpBar;

#[derive(Component)]
pub struct MenuHelpTitle;

/// The box at the bar's left that holds the highlighted entry's name.
#[derive(Component)]
struct MenuHelpNameBox;

/// The box right of the name box, which holds the help line.
#[derive(Component)]
struct MenuHelpTextBox;

/// A window that stands in the help bar's row, over its name box. While it is
/// displayed, the bar starts at its right edge and drops the box.
#[derive(Component)]
pub struct CoversHelpName;

/// Numerator of the title segment's optional count.
#[derive(Component)]
pub struct MenuHelpCounter;

#[derive(Component)]
struct MenuHelpCapacity;

#[derive(Component)]
struct MenuHelpCounterGroup;

#[derive(Component)]
pub struct MenuHelpCaption;

/// The caption on the top rule over the title box, shown while that box holds
/// the Friend List handle.
#[derive(Component)]
struct MenuHelpHandleCaption;

const HANDLE_TEXT_SIZE: style::Length = style::Length::points(10.0);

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
            )
            .add_systems(
                PostUpdate,
                exclude_covered_name_box.before(bevy::ui::UiSystems::Prepare),
            );
        marquee::install(app);
        search_download::install(app);
        empty_fade::install(app);
    }
}

#[derive(Component)]
pub struct MenuHelpHint;

/// The enhanced-profile "- : page" segment. The reference help bar draws no page hint, so baseline hides it.
/// Provider-managed pages consume that key without a transition, so their hint stays hidden.
#[derive(Component)]
pub struct MenuHelpPaneSwitch;

const PANE_SWITCH_HINT: HintText = HintText::MenuPage("page");

// The bazaar window titles the bar itself, not the window. Unverified lead:
// seen on a private-server client (horizonxi-2023), not on the pinned executable.
const BAZAAR_TITLE: &str = "Bazaar";
const BAZAAR_HINT: &str = "Purchase merchandise.";

/// The help line over another player's wares. A tax of at least one percent
/// replaces it with a note of the whole percent (format entry 19); the last
/// received ware carries the rate (docs/charts/chat-client-side-lines.md,
/// "Bazaar tax note").
fn bazaar_hint(bazaar: Option<&kuluu_snapshot::BazaarView>) -> String {
    const RATE_PER_PERCENT: u16 = 100;
    let percent = bazaar
        .and_then(|view| view.items.last())
        .map_or(0, |ware| ware.tax_rate / RATE_PER_PERCENT);
    if percent == 0 {
        return BAZAAR_HINT.to_string();
    }
    format!("Purchasing merchandise. (Note: A {percent}% tax is levied in this area.)")
}

/// Retail frames the active menu title in its own boxed segment, flush left.
/// The retail framing is unverified here.
pub const TITLE_BOX_W: f32 = 113.0;
/// The name box text inset: the reference starts it 4 points inside the box, border included.
const TITLE_PAD_X: f32 = 3.0;
/// The gap between the title and the counter. The reference's "Mog Safe" ends 2 points short of
/// where its two-digit counts start, so "11/50" leaves the name whole
/// (docs/reference-frames-index.json: `mog-house/layout-list` and the item windows).
const TITLE_COUNTER_GAP: f32 = 2.0;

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
            kuluu_render_core::components::InGameEntity,
            MenuHelpBar,
            HudPlace::at(HudRegion::TopBar),
            // The reference draws the name box and the help box as two panels with
            // the world between them, so each box takes the chrome and the row none.
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Stretch,
                column_gap: style::space::GUTTER.val(),
                border: UiRect::ZERO,
                ..help_row_node()
            },
            style::help_bar_layer(),
        ))
        .with_children(|p| {
            p.spawn((
                MenuHelpNameBox,
                panel_frame(PanelChrome::HELP_BAR),
                Node {
                    width: pt(TITLE_BOX_W),
                    overflow: Overflow::clip_x(),
                    // The chrome layers cover the border too.
                    overflow_clip_margin: OverflowClipMargin::border_box(),
                    flex_shrink: 0.0,
                    padding: UiRect::axes(pt(TITLE_PAD_X), pt(2.0)),
                    border: UiRect::all(pt(1.0)),
                    align_items: AlignItems::Center,
                    column_gap: pt(TITLE_COUNTER_GAP),
                    ..default()
                },
            ))
            .with_children(|title| {
                marquee::spawn_title(title);
                title
                    .spawn((
                        MenuHelpCounterGroup,
                        Node {
                            display: Display::None,
                            height: pt(20.0),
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
                            TextColor(theme::LIST_TEXT),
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
                            TextColor(theme::LIST_TEXT),
                            Node {
                                align_self: AlignSelf::FlexEnd,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                    });
            });
            p.spawn((
                MenuHelpTextBox,
                panel_frame(PanelChrome::HELP_BAR),
                Node {
                    flex_grow: 1.0,
                    flex_shrink: 1.0,
                    flex_basis: pt(0.0),
                    min_width: pt(0.0),
                    border: UiRect::all(pt(1.0)),
                    align_items: AlignItems::Stretch,
                    ..default()
                },
            ))
            .with_children(|body| {
                body.spawn((
                    search_download::HintSlot,
                    Node {
                        flex_grow: 1.0,
                        flex_shrink: 1.0,
                        flex_basis: pt(0.0),
                        min_width: pt(0.0),
                        padding: UiRect::horizontal(pt(6.0)),
                        align_items: AlignItems::Stretch,
                        ..default()
                    },
                ))
                .with_children(marquee::spawn_hint);
                body.spawn((
                    MenuHelpPaneSwitch,
                    Node {
                        flex_shrink: 0.0,
                        align_items: AlignItems::Center,
                        margin: UiRect::right(pt(12.0)),
                        ..default()
                    },
                ))
                .with_children(|seg| {
                    seg.spawn((
                        PANE_SWITCH_HINT,
                        Text::new(PANE_SWITCH_HINT.fixed()),
                        text_nowrap(),
                        style::text_font(12.0),
                        TextColor(theme::MUTED),
                    ));
                });
                search_download::spawn_slot(body);
                spawn_help_caption(body);
            });
            spawn_handle_caption(p);
        });
}

/// Ends the bar's name box and rules where a [`CoversHelpName`] window begins,
/// so that nothing of the bar shows through the window's translucent fill.
fn exclude_covered_name_box(
    covers: Query<
        &Node,
        (
            With<CoversHelpName>,
            Without<MenuHelpBar>,
            Without<MenuHelpNameBox>,
        ),
    >,
    mut bars: Query<&mut Node, (With<MenuHelpBar>, Without<MenuHelpNameBox>)>,
    mut boxes: Query<&mut Node, (With<MenuHelpNameBox>, Without<MenuHelpBar>)>,
) {
    let covered = covers.iter().any(|node| node.display != Display::None);
    let margin = if covered {
        UiRect::left(pt(TITLE_BOX_W))
    } else {
        UiRect::ZERO
    };
    let display = if covered {
        Display::None
    } else {
        Display::Flex
    };
    for mut node in &mut bars {
        if node.margin != margin {
            node.margin = margin;
        }
    }
    for mut node in &mut boxes {
        if node.display != display {
            node.display = display;
        }
    }
}

fn spawn_handle_caption(bar: &mut ChildSpawnerCommands) {
    bar.spawn((
        MenuHelpHandleCaption,
        Node {
            position_type: PositionType::Absolute,
            top: (-style::space::TITLE_RULE_OFFSET).val(),
            left: pt(0.0),
            width: pt(TITLE_BOX_W),
            justify_content: JustifyContent::Center,
            display: Display::None,
            ..default()
        },
    ))
    .with_children(|caption| {
        style::spawn_title(caption, (), crate::hud::friend_list::HANDLE_TITLE)
    });
}

/// The hidden root node of a help-row surface. The surface takes the row that the network
/// panel leaves. The 1 px border is the geometry that the panel chrome draws over.
pub fn help_row_node() -> Node {
    Node {
        flex_grow: 1.0,
        min_width: Val::ZERO,
        border: UiRect::all(pt(1.0)),
        display: Display::None,
        ..default()
    }
}

/// Spawns the "Help" caption in a break of the top rule, near the right end of
/// a panel that has [`PanelChrome`].
/// Captions share the panel-title outline, including over transparent scenes.
pub fn spawn_help_caption(panel: &mut ChildSpawnerCommands) {
    spawn_title_row_at(panel, TitlePlace::RightEnd, |row| {
        style::spawn_title(row, MenuHelpCaption, "Help")
    });
}

/// The menu help table entry of a Root row. A row Kuluu adds has none.
fn root_entry_help_id(label: &str) -> Option<u16> {
    Some(match label {
        "Status" => 321,
        "Equipment" => 322,
        "Magic" => 323,
        "Items" => 324,
        "Abilities" => 325,
        "Party" => 326,
        "Trade" => 327,
        "Search" => 328,
        // A provider owns this row, but a greyed provider row reads its line
        // here; the reference keeps it in monster form.
        super::synthesis::MENU_TITLE => 816,
        "Map" => 40,
        "Missions" => 468,
        "Quests" => 469,
        "Key Items" => 470,
        "Bazaar" => 472,
        "Macros" => 473,
        "Config" => 474,
        menu::ROOT_CURRENT_TIME => 477,
        menu::ROOT_LOG_OUT => 478,
        menu::ROOT_SHUT_DOWN => 479,
        super::command_menu::CUSTOMIZATION_ROW => 700,
        "Mog House" => 41,
        menu::ROOT_COMMUNICATION => 926,
        _ => return None,
    })
}

/// The menu help table entry and fallback of a Root row that a provider owns.
fn provider_root_help(route: super::menu_navigation::MenuRoute) -> Option<(u16, &'static str)> {
    use super::menu_navigation::MenuRoute as Route;
    Some(match route {
        Route::ViewHouse => (
            471,
            "View contents of Mog House, Mog Case, and other such storage.",
        ),
        Route::Linkshell => (329, super::linkshell::ROOT_HELP),
        Route::HelpDesk => (475, super::help_desk::ROOT_HELP),
        Route::RegionInfo => (331, super::conquest_map::ROOT_HELP),
        Route::Bazaar => (472, super::own_bazaar::ROOT_HELP),
        Route::Synthesis => (816, super::synthesis::ROOT_HELP),
        _ => return None,
    })
}

fn table_line(
    id: u16,
    fallback: &str,
    text: Option<&crate::hud::status_text::StatusText>,
) -> String {
    text.and_then(|text| text.menu_help(id))
        .filter(|line| !line.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

/// The help line of a Root row: the install's menu help table, else the line
/// this module carries for a row Kuluu adds or an install without the table.
fn root_help_line(label: &str, text: Option<&crate::hud::status_text::StatusText>) -> String {
    let fallback = root_entry_help(label);
    match root_entry_help_id(label) {
        Some(id) => table_line(id, fallback, text),
        None => fallback.to_string(),
    }
}

/// The fallback of [`root_help_line`].
fn root_entry_help(label: &str) -> &'static str {
    // Greyed rows still show a help line in the reference; only observed
    // texts are listed, so unobserved greyed rows stay empty.
    match label {
        // docs/root-menu-help-observations-20261214.json.
        "Magic" => "View spell and song lists.",
        // docs/mighty-strikes-menu-observations.json, capture 07.
        "Abilities" => "View job abilities, weapon skills, etc.",
        // docs/config-client-local-paired-observations-20261130.json.
        "Items" => "View current inventory.",
        "Key Items" => "View list of key items. Key items cannot be traded or dropped.",
        "Equipment" => "Equip weapons and armor.",
        // DAT 55651 entry 700.
        super::command_menu::CUSTOMIZATION_ROW => "Customize monster.",
        // docs/config-client-local-paired-observations-20261130.json.
        "Status" => "View status.",
        "Party" => "Organize party settings.",
        // 17f frame 03.
        "Trade" => "Trade items or money with current target.",
        "Search" => "Search for other players according to various conditions.",
        "Map" => "View map of current area.",
        super::synthesis::MENU_TITLE => super::synthesis::ROOT_HELP,
        "Missions" => "View list of current missions.",
        "Quests" => "View list of current quests.",
        "Bazaar" => super::own_bazaar::ROOT_HELP,
        "Mog House" => "Open the Mog House menu.",
        menu::ROOT_COMMUNICATION => "Display the Friend List and the Emote List.",
        "Macros" => crate::hud::macro_menu::MACROS_ROOT_HELP,
        "Graphics" => "Adjust graphics settings.",
        "Config" => "Change the game's options.",
        menu::ROOT_CURRENT_TIME => {
            "Display current time in Vana'diel and on Earth. \
             Also toggles the on-screen clock and weekday display."
        }
        "Debug" => "Toggle debug panels.",
        // The reference shows one help line for both rows (kuluu-next-vtci).
        menu::ROOT_LOG_OUT => LOG_OUT_HELP,
        menu::ROOT_SHUT_DOWN => SHUT_DOWN_HELP,
        _ => "",
    }
}

const LEVEL_SYNC_TITLE: &str = "Level Sync";
const LEVEL_SYNC_HELP: &str =
    "Please select the player to whom you would like to synchronize your level.";

fn entry_help(
    kind: MenuKind,
    cursor: usize,
    dynamic: &DynamicMenu,
    text: Option<&crate::hud::status_text::StatusText>,
) -> String {
    match kind {
        MenuKind::Provided { .. } => dynamic
            .provider_projection(kind)
            .and_then(|projection| projection.rows.get(cursor))
            .map(|row| row.help.clone())
            .unwrap_or_default(),
        MenuKind::Root => {
            if let Some(line) = dynamic
                .root
                .help_override(menu::entry_label(kind, cursor, dynamic))
            {
                line.to_string()
            } else if let Some((id, fallback)) = dynamic
                .root_provider_route(cursor)
                .filter(|_| !dynamic.root_entry_disabled_at(cursor))
                .and_then(provider_root_help)
            {
                table_line(id, fallback, text)
            } else {
                root_help_line(menu::entry_label(kind, cursor, dynamic), text)
            }
        }
        MenuKind::Items | MenuKind::UsableItems => crate::hud::item_ui::NO_ITEM_PROMPT.to_string(),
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
            kuluu_render_core::equip_slot::EquipmentIndex::from_index(cursor as u8)
                .unwrap_or(kuluu_render_core::equip_slot::EquipmentIndex::Main),
        )
        .to_string(),
        MenuKind::EquipSlot(_) | MenuKind::EquipInventory
            if cursor == 0 || dynamic.rows.is_empty() =>
        {
            crate::hud::item_ui::NO_ITEM_PROMPT.to_string()
        }
        MenuKind::EquipSlot(_) | MenuKind::EquipInventory => {
            crate::hud::equipment_screen::CANDIDATE_HELP.to_string()
        }
        MenuKind::EquipmentStorage => format!(
            "Display equipment in your {}.",
            equipment_storage_phrase(cursor)
        ),
        // Use / Drop wording per docs/items-window-observations.md;
        // the move rows have no reference counterpart in that capture's bag layout.
        MenuKind::ItemAction { .. } => match menu::entry_action(kind, cursor, dynamic) {
            Some(DynamicMenuAction::UseItem { .. }) => "Use an item.".to_string(),
            Some(DynamicMenuAction::DropItem { .. }) => ITEM_DROP_HELP.to_string(),
            Some(DynamicMenuAction::MoveItem { .. }) => "Move this item.".to_string(),
            _ => "Select an action.".to_string(),
        },
        MenuKind::ItemDropConfirm { .. } => ITEM_DROP_CONFIRM_HELP.to_string(),
        // The bar is blank under the reference's side-by-side question box.
        MenuKind::ItemDropQuestion { .. } => String::new(),
        MenuKind::ItemRetrieve { .. } => crate::hud::trade::TRADE_QUANTITY_HINT.to_string(),
        // The reference help bar is blank on the examine confirm and detail
        // screens.
        MenuKind::KeyItemExamine { .. } | MenuKind::KeyItemDetail { .. } => String::new(),
        // The help text on the prompt was not recorded.
        MenuKind::SessionExitConfirm { .. } => String::new(),
        MenuKind::Party(role) => role
            .row(cursor)
            .map_or("", |row| {
                if dynamic.party_level_synced
                    && row.intent == crate::hud::party_menu::PartyIntent::LevelSync
                {
                    crate::hud::party_menu::SYNC_OFF_HELP
                } else {
                    row.help
                }
            })
            .to_string(),
        MenuKind::PartyDistribution => crate::hud::party_menu::DISTRIBUTION_ROWS
            .get(cursor)
            .map_or("", |row| row.help)
            .to_string(),
        MenuKind::PartyAlliance => crate::hud::party_menu::ALLIANCE_ROWS
            .get(cursor)
            .map_or("", |row| row.help)
            .to_string(),
        MenuKind::PartyInvitation => crate::hud::party_menu::INVITATION_ROWS
            .get(cursor)
            .map_or("", |row| row.help)
            .to_string(),
        MenuKind::PartyAlarmType => crate::hud::party_menu::alarm_help(cursor),
        MenuKind::PartyLanguages => crate::hud::party_menu::LANGUAGE_ROWS
            .get(cursor)
            .map_or("", |row| row.help)
            .to_string(),
        MenuKind::Search => search_entry_help(menu::entry_label(kind, cursor, dynamic)).to_string(),
        MenuKind::Communication => {
            communication_entry_help(menu::entry_label(kind, cursor, dynamic)).to_string()
        }
        MenuKind::ConfigCategories => {
            config_category_help(menu::entry_label(kind, cursor, dynamic)).to_string()
        }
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

/// Help-bar text of the reference Root menu Log Out row.
const LOG_OUT_HELP: &str = "Quit FINAL FANTASY XI and return to title screen.";

/// Help-bar text of the reference Root menu Shut Down row.
const SHUT_DOWN_HELP: &str = "Log out from FINAL FANTASY XI and PlayOnline.";

pub const ITEM_DROP_CONFIRM_HELP: &str = "Dispose of item?";

/// Help-bar title and hint of the reference Recycle Bin window.
pub const RECYCLE_BIN_TITLE: &str = "Recycling Bin";
pub const RECYCLE_BIN_HINT: &str = "Move an item to your inventory.";

/// The menu help entry of Done in the Treasure Pool, and its text without the install's table.
const POOL_DONE_HELP_ID: u16 = 922;
const POOL_DONE_HELP: &str =
    "Relinquish rights on all spoils for which the player has yet to cast lots.";

/// Help-bar hint while an Items window use waits for its target.
const ITEM_TARGET_HINT: &str = "Select target to use item on.";

/// Help-bar title and hint while the Items window's Options box has focus
/// (docs/items-window-observations.md).
pub const SORT_CONFIRM_HINT: &str = "Sort items?";
pub const MOVE_ITEM_HINT: &str = "Select item to move.";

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

/// The Communication rows' help: entries 330 and 928 of the menu help table.
fn communication_entry_help(label: &str) -> &'static str {
    match label {
        menu::COMM_FRIEND_LIST => "Use the PlayOnline viewer's Friend List functions.",
        menu::COMM_EMOTE_LIST => "Display the Emote List.",
        _ => "",
    }
}

/// Settled reference help for the Search rows.
/// Settled reference help for the Config categories.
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
/// "Key Items"; Bazaar reads "Set Bazaar"). Other rows follow the same rule unobserved.
fn root_help_title(label: &str) -> &str {
    match label {
        "Bazaar" => "Set Bazaar",
        // docs/root-menu-help-observations-20261214.json: the bar title is
        // "Magic List" while the menu row reads "Magic".
        "Magic" => "Magic List",
        "Macros" => crate::hud::macro_menu::MACRO_HELP_TITLE,
        label => label,
    }
}

/// The bar keeps the list's title while the per-item submenu is up (unverified lead:
/// `Items | Use an item.`), even though the submenu pane itself says "Item".
/// The Cast Lot / Pass submenu likewise keeps "Treasure Pool".
fn help_bar_title(kind: MenuKind) -> &'static str {
    if matches!(kind, MenuKind::TreasureAction { .. }) {
        menu::menu_title(MenuKind::TreasurePool)
    } else if matches!(
        kind,
        MenuKind::Equipment
            | MenuKind::EquipmentChoice
            | MenuKind::Automaton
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
    } else if kind == MenuKind::PartyLanguages {
        crate::hud::party_menu::LANGUAGES_TITLE
    } else if kind == MenuKind::PartyAlliance {
        crate::hud::party_menu::ALLIANCE_TITLE
    } else if kind == MenuKind::PartyInvitation {
        menu::menu_title(MenuKind::Party(Default::default()))
    } else if matches!(kind, MenuKind::Blacklist | MenuKind::BlacklistOptions) {
        crate::hud::blacklist::help_for(kind).0
    } else if matches!(kind, MenuKind::FriendList | MenuKind::FriendView(_)) {
        crate::hud::friend_list::help_for(kind, 0).0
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

fn log_window_bar() -> BarContent {
    BarContent {
        title: crate::hud::log_view::LOG_WINDOW_TITLE.to_string(),
        counter: None,
        hint: crate::hud::log_view::LOG_WINDOW_HELP.to_string(),
    }
}

/// Retail shows bag fill (used/capacity, not cursor position) beside the title
/// for item lists (kuluu-5ndh: "20/58" fixed while the cursor scrolled), and
/// drops it while the per-item submenu is up.
/// The retail behaviour is unverified here (noted on kuluu-5ndh).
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
    // Gil rides slot 0 but is not an item: 6 items read "6/30".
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

/// The /check window is titled with the target's name and their jobs.
/// Unverified lead: seen on a private-server client (horizonxi-2023), not on
/// the pinned executable.
#[allow(clippy::type_complexity)]
pub fn update_menu_help_bar(
    mode: Res<InputMode>,
    dynamic: Res<DynamicMenu>,
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    active_bag: Res<crate::hud::item_screen::ItemScreenContainer>,
    item_focus: Res<ItemMenuFocus>,
    check: Res<crate::hud::check_view::CheckTarget>,
    auction_screen: Option<Res<crate::hud::auction::AuctionScreenState>>,
    shop_screen: Res<crate::hud::shop::ShopScreenState>,
    auction_inv: Option<Res<crate::hud::auction::AuctionSellInventory>>,
    sources: HelpSources,
    page: Option<Res<crate::hud::status_panel::StatusPageOpen>>,
    page_view: Option<Res<crate::hud::help_desk_page::PrimerPageView>>,
    mut empty_fade: Option<ResMut<empty_fade::EmptyBarFade>>,
    mut views: HelpBarViews,
) {
    let Ok(mut node) = views.bar.single_mut() else {
        return;
    };

    let empty_faded = empty_fade.as_ref().is_some_and(|fade| fade.gone());
    let empty_until_faded = || (!empty_faded).then(BarContent::default);
    // The help line follows the active pane's level: at Root the left column,
    // after a drill the right column, and the parent again once focus toggles.
    let presented = mode.menu_presentation();
    let (content, is_menu) = match presented {
        // A chat line over the Items window or the Status screen leaves the
        // bar empty.
        _ if mode.items_or_status_under_chat() => (Some(BarContent::default()), false),
        // The Link menu titles the bar and helps the row under its cursor. The bar
        // under its confirm question or a /tell line is unobserved and falls
        // through to the log's.
        InputMode::PassiveCursor(s)
            if s.link_confirm.is_none() && crate::hud::link_menu::open_row(&mode).is_some() =>
        {
            (
                crate::hud::link_menu::open_row(&mode).map(|row| {
                    let row = &crate::hud::link_menu::LINK_ROWS[row];
                    BarContent {
                        title: crate::hud::link_menu::LINK_TITLE.to_string(),
                        counter: None,
                        hint: table_line(row.help_id, row.help, sources.status_text.as_deref()),
                    }
                }),
                false,
            )
        }
        // The full-screen log opens with an empty bar above it, which then fades.
        _ if crate::hud::log_view::LogViewMode::of(&mode)
            == crate::hud::log_view::LogViewMode::FullScreen =>
        {
            (empty_until_faded(), false)
        }
        // An event map that fades out has already given up its title.
        InputMode::Menu(_) if sources.map_closing() => (empty_until_faded(), false),
        // The log window focused over the main menu titles the bar.
        InputMode::Menu(stack) if stack.log_focus.as_ref().is_some_and(|s| !s.chat_expanded) => {
            (Some(log_window_bar()), false)
        }
        // The party-list member picker opens with an empty bar, which then
        // fades and stays gone for the rest of the pick.
        InputMode::Menu(stack) if stack.party_pick.is_some() => (empty_until_faded(), false),
        // The reference bar is empty behind the removal question.
        InputMode::Menu(stack) if stack.level_sync.as_ref().is_some_and(|s| !s.shows_window()) => {
            (Some(BarContent::default()), false)
        }
        InputMode::Menu(stack) if stack.level_sync.is_some() => (
            Some(BarContent {
                title: LEVEL_SYNC_TITLE.to_string(),
                counter: None,
                hint: stack
                    .level_sync
                    .as_ref()
                    .filter(|s| s.question.is_none())
                    .map_or(String::new(), |_| LEVEL_SYNC_HELP.to_string()),
            }),
            false,
        ),
        // An Options box keeps the title of the window it opened from and
        // helps the row under its cursor.
        mode if crate::hud::row_options::help_line(mode).is_some() => (
            Some(BarContent {
                title: if crate::hud::party_member_list::window_open(mode) {
                    "Party".to_string()
                } else {
                    crate::hud::player_search::results_title(mode).to_string()
                },
                counter: None,
                hint: crate::hud::row_options::help_line(mode)
                    .unwrap_or_default()
                    .to_string(),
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
        // A pick list keeps the Search title until a search is sent, then
        // takes its own; its line follows the cursor.
        mode if crate::hud::search_criteria::pick_open(mode).is_some() => (
            crate::hud::search_criteria::pick_open(mode).map(|pick| BarContent {
                title: crate::hud::search_criteria::pick_title(
                    pick,
                    crate::hud::search_criteria::pick_titles_itself(mode),
                )
                .unwrap_or_else(|| crate::hud::player_search::results_title(mode))
                .to_string(),
                counter: None,
                hint: crate::hud::search_criteria::pick_help(
                    pick,
                    sources.search_comment.as_deref(),
                    &crate::hud::player_search::scope_rows(
                        sources
                            .search_areas
                            .as_deref()
                            .and_then(|table| table.0.as_ref()),
                        scene.snapshot.zone_id,
                    ),
                ),
            }),
            false,
        ),
        // The Search title stays while a criterion window or the refine menu
        // owns the keys, with the window's own line.
        mode if crate::hud::search_criteria::active(mode) => (
            Some(BarContent {
                title: crate::hud::player_search::results_title(mode).to_string(),
                counter: None,
                hint: crate::hud::search_criteria::active_help(
                    mode,
                    sources.search_criteria.as_deref(),
                ),
            }),
            false,
        ),
        // The Search title stays while the area list or the results window
        // owns the keys, with the window's own line.
        mode if crate::hud::player_search::area_list_open(mode) => (
            Some(BarContent {
                title: "Search".to_string(),
                counter: None,
                hint: crate::hud::player_search::area_help(
                    mode,
                    sources
                        .search_areas
                        .as_deref()
                        .and_then(|table| table.0.as_ref()),
                    scene.snapshot.zone_id,
                )
                .to_string(),
            }),
            false,
        ),
        mode if crate::hud::player_search::results_open(mode) => (
            Some(BarContent {
                title: crate::hud::player_search::results_title(mode).to_string(),
                counter: None,
                hint: crate::hud::player_search::results_help(
                    mode,
                    sources.mute_gate.as_deref().is_some_and(|gate| gate.0),
                )
                .to_string(),
            }),
            false,
        ),
        mode if crate::hud::search_comment::open(mode).is_some() => (
            Some(BarContent {
                title: crate::hud::search_comment::HELP_TITLE.to_string(),
                counter: None,
                hint: crate::hud::search_comment::open(mode)
                    .map(|nav| {
                        crate::hud::search_comment::help_line(
                            nav,
                            sources.search_comment.as_deref(),
                        )
                        .to_string()
                    })
                    .unwrap_or_default(),
            }),
            false,
        ),
        // A tabula an event shows keeps its title, with no help line.
        mode if !matches!(mode, InputMode::Menu(_))
            && sources
                .maze
                .as_ref()
                .is_some_and(|view| view.window.is_some()) =>
        {
            (
                Some(BarContent {
                    title: crate::hud::maze_monger::LIST_TITLE.to_string(),
                    counter: None,
                    hint: String::new(),
                }),
                false,
            )
        }
        // A primer page fills the screen and hides the help bar.
        InputMode::Menu(_) if page_view.as_ref().is_some_and(|view| view.is_open()) => {
            (None, false)
        }
        // The reference hides the help bar behind the Dismount question.
        InputMode::Menu(stack)
            if stack.active_level().is_some_and(|level| {
                level.kind
                    == MenuKind::Provided {
                        route: crate::hud::menu_navigation::MenuRoute::WorldCommands,
                        page: crate::hud::world_commands::DISMOUNT_CONFIRM,
                    }
            }) =>
        {
            (None, false)
        }
        // A Remove All prompt hides the help bar while it is open.
        InputMode::Menu(stack) if remove_all::open(stack, &sources) => (None, false),
        // The reference hides the help bar while a spend question shows.
        InputMode::Menu(stack) if spend_question::open(stack, &dynamic) => (None, false),
        // The Emote List helps the focused emote and names its sort steps,
        // also while its pick is open.
        mode if crate::hud::emote_list::shown_stack(mode).is_some()
            && sources.emote_list.is_some() =>
        {
            let content = crate::hud::emote_list::shown_stack(mode)
                .and_then(|stack| stack.current())
                .zip(sources.emote_list.as_ref())
                .map(|(level, emotes)| {
                    let (title, hint) = emotes.help(dynamic.rows.get(level.cursor));
                    BarContent {
                        title: title
                            .map_or_else(|| help_bar_title(level.kind).to_string(), str::to_string),
                        counter: None,
                        hint,
                    }
                });
            (content, true)
        }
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
                    // The Auto prompt shows its own hint.
                    None if items && matches!(*item_focus, ItemMenuFocus::SortConfirm { .. }) => {
                        BarContent {
                            title: help_bar_title(l.kind).to_string(),
                            counter: None,
                            hint: SORT_CONFIRM_HINT.to_string(),
                        }
                    }
                    None if l.kind == MenuKind::TreasurePool
                        && *item_focus == ItemMenuFocus::PoolDone =>
                    {
                        BarContent {
                            title: help_bar_title(l.kind).to_string(),
                            counter: None,
                            hint: table_line(
                                POOL_DONE_HELP_ID,
                                POOL_DONE_HELP,
                                sources.status_text.as_deref(),
                            ),
                        }
                    }
                    None if l.kind == MenuKind::PartyInvitation => BarContent {
                        title: help_bar_title(l.kind).to_string(),
                        counter: None,
                        hint: crate::hud::party_menu::invitation_question(&scene.snapshot)
                            .unwrap_or_else(|| entry_help(l.kind, l.cursor, &dynamic, None)),
                    },
                    // The macro editor shows its own hint.
                    None if matches!(
                        l.kind,
                        MenuKind::MacroEditor { .. }
                            | MenuKind::MacroEdit { .. }
                            | MenuKind::MacroSetConfirm { .. }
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
                        crate::hud::macro_menu::macro_help(
                            l.kind,
                            l.cursor,
                            sources.macro_library.as_deref(),
                            sources.equipment_sets.as_deref(),
                        ),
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
                            } else if let Some(title) = (l.kind == MenuKind::Automaton)
                                .then(|| sources.automaton.as_ref().and_then(|help| help.title))
                                .flatten()
                            {
                                title.to_string()
                            } else if matches!(l.kind, MenuKind::ItemRetrieve { .. }) {
                                crate::hud::view_house::QUANTITY_TITLE.to_string()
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
                            } else if l.kind == MenuKind::BlueSpells {
                                sources
                                    .blue_spells
                                    .as_ref()
                                    .map_or("Blue Magic", |view| {
                                        crate::hud::blue_spell_editor::title_text(view)
                                    })
                                    .to_string()
                            } else if l.kind == MenuKind::Communication {
                                // The reference titles this side menu's bar
                                // with the row under the cursor.
                                menu::entry_label(l.kind, l.cursor, &dynamic).to_string()
                            } else {
                                help_bar_title(l.kind).to_string()
                            },
                            counter: bag_counter(
                                l.kind,
                                &scene.snapshot,
                                counter_bag(l.kind, l.cursor, &dynamic, active_bag.0),
                            ),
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
                                MenuKind::Blacklist | MenuKind::BlacklistOptions => {
                                    crate::hud::blacklist::help_for(l.kind).1.to_string()
                                }
                                MenuKind::FriendList | MenuKind::FriendView(_) => {
                                    crate::hud::friend_list::help_for(l.kind, l.cursor).1
                                }
                                MenuKind::Status => match page.as_deref() {
                                    Some(crate::hud::status_panel::StatusPageOpen::Profile) => {
                                        let fallback =
                                            crate::hud::status_text::StatusText::default();
                                        crate::hud::status_panel::profile_help(
                                            &scene.snapshot,
                                            sources.status_text.as_deref().unwrap_or(&fallback),
                                        )
                                    }
                                    _ => status_help(sources.status_text.as_deref(), l.cursor)
                                        .to_string(),
                                },
                                MenuKind::EquipmentChoice => {
                                    crate::hud::automaton_equipment::choice_help(l.cursor)
                                        .to_string()
                                }
                                MenuKind::BlueSpells => sources
                                    .blue_spells
                                    .as_ref()
                                    .map(|view| crate::hud::blue_spell_editor::help_text(view))
                                    .unwrap_or_default(),
                                MenuKind::MazeTabula => sources
                                    .maze
                                    .as_ref()
                                    .map(|view| view.help.clone())
                                    .unwrap_or_default(),
                                MenuKind::Automaton => sources
                                    .automaton
                                    .as_ref()
                                    .map(|help| help.text.clone())
                                    .unwrap_or_default(),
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
                                _ => entry_help(
                                    l.kind,
                                    l.cursor,
                                    &dynamic,
                                    sources.status_text.as_deref(),
                                ),
                            },
                        },
                    },
                }
            }),
            true,
        ),
        // The reference titles the F-selected log window and points at the full log.
        InputMode::PassiveCursor(s) if s.focus == PassiveCursorFocus::Chat && !s.chat_expanded => {
            (Some(log_window_bar()), false)
        }
        InputMode::PassiveCursor(s) if s.focus == PassiveCursorFocus::StatusIcons => (
            buff_bar_content(
                &scene.snapshot,
                s.status_cursor,
                sources.status_icons.as_deref(),
            ),
            false,
        ),
        InputMode::Check => (
            check.target_id.map(|id| BarContent {
                title: crate::hud::check_view::target_name(&scene.snapshot, id),
                counter: None,
                hint: crate::hud::check_view::job_ribbon(
                    scene.snapshot.check.as_ref().filter(|c| c.target_id == id),
                    sources.status_text.as_deref(),
                ),
            }),
            false,
        ),
        // The player pane is titled like the Items window, with its bag fill;
        // the NPC pane reads "Trade".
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
            if matches!(
                st.action,
                kuluu_render_ui::input_mode::SubTargetAction::Item { .. }
            ) && matches!(&*st.return_to, InputMode::Menu(stack) if stack.current().is_some_and(|l| l.kind == MenuKind::UsableItems)) =>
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
            if matches!(
                st.action,
                kuluu_render_ui::input_mode::SubTargetAction::Trade { .. }
            ) =>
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
                hint: bazaar_hint(scene.snapshot.bazaar.as_ref()),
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
        // The held Ctrl/Alt bar. The K.O. prompt
        // owns the bar while the player is down (kuluu-next-ehv). An s2c 0x075
        // objective line shows when neither does (reference case 09-help).
        InputMode::World => (
            {
                let other = || {
                    sources
                        .macro_bar
                        .as_ref()
                        .and_then(|help| help.0.clone())
                        .or_else(|| {
                            sources
                                .objective
                                .as_ref()
                                .filter(|_| {
                                    sources
                                        .objective_return
                                        .as_ref()
                                        .is_none_or(|wait| wait.ready())
                                })
                                .and_then(|help| help.0.clone())
                        })
                };
                let line = match sources.death.as_deref() {
                    Some(death) => death.bar_or_else(other),
                    None => other(),
                };
                line.map(|(title, hint)| BarContent {
                    title,
                    counter: None,
                    hint,
                })
                // A closed menu leaves its bar empty for a while.
                .or_else(|| {
                    empty_fade
                        .as_ref()
                        .is_some_and(|fade| fade.stands_over_world())
                        .then(BarContent::default)
                })
            },
            false,
        ),
        InputMode::Dialog(_)
            if scene
                .snapshot
                .dialog
                .as_ref()
                .is_some_and(|dialog| dialog.concierge_list) =>
        {
            (
                Some(BarContent {
                    title: crate::hud::linkshell_concierge::HELP_TITLE.to_string(),
                    counter: None,
                    hint: crate::hud::linkshell_concierge::HELP_HINT.to_string(),
                }),
                false,
            )
        }
        #[cfg(not(target_arch = "wasm32"))]
        InputMode::Dialog(_)
            if scene
                .snapshot
                .dialog
                .as_ref()
                .is_some_and(|dialog| dialog.area_picker.is_some()) =>
        {
            (
                Some(BarContent {
                    title: crate::hud::map_change::SEARCH_BY_AREA_TITLE.to_string(),
                    counter: None,
                    hint: crate::hud::player_search::AREA_HELP.to_string(),
                }),
                false,
            )
        }
        // reference-v30-mh 13-enter: the bar names the focused Mog House row.
        InputMode::Dialog(_) => (
            sources
                .mog_house
                .as_ref()
                .and_then(|help| help.0.clone())
                // The exit door's destination list names the area choice.
                .or_else(|| {
                    scene
                        .snapshot
                        .dialog
                        .as_ref()
                        .filter(|dialog| dialog.is_exit_destinations())
                        .map(|_| {
                            let (title, hint) = kuluu_snapshot::MH_EXIT_DESTINATIONS_HELP;
                            (title.to_string(), hint.to_string())
                        })
                })
                // The bar of an event's map preview has an empty title cell
                // and names the area of the map, as an event-opened map does.
                .or_else(|| Some((String::new(), sources.event_map_zone_name()?)))
                .map(|(title, hint)| BarContent {
                    title,
                    counter: sources.mog_house.as_ref().and_then(|help| help.1),
                    hint,
                })
                .or_else(|| {
                    empty_fade
                        .as_ref()
                        .is_some_and(|fade| fade.holds_after_menu())
                        .then(BarContent::default)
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
    let handle = match presented {
        InputMode::Menu(stack)
            if stack
                .active_level()
                .is_some_and(|l| crate::hud::friend_list::shows_handle_box(l.kind)) =>
        {
            Some(sources.friend_list.as_deref().map_or_else(
                || crate::hud::friend_list::handle_box_text(&Default::default()),
                crate::hud::friend_list::handle_box_text,
            ))
        }
        _ => None,
    };

    let mut content = content;
    if let Some(fade) = empty_fade.as_mut() {
        let blank = content
            .as_ref()
            .map(|bar| bar.title.is_empty() && bar.hint.is_empty() && handle.is_none());
        if fade.blank_gone() && blank == Some(true) {
            content = None;
        }
        fade.set_blank(blank);
    }
    let Some(mut content) = content else {
        if node.display != Display::None {
            node.display = Display::None;
        }
        return;
    };
    if node.display != Display::Flex {
        node.display = Display::Flex;
    }

    // The pad's Main Menu button turns the page only on the main menu itself.
    let pad_without_page = sources.hints.as_ref().is_some_and(|hints| hints.pad)
        && !matches!(presented, InputMode::Menu(stack) if stack.current().is_some_and(|l| l.kind == MenuKind::Root));
    let no_page_action = !dynamic.root.page_hint()
        || pad_without_page
        || matches!(presented, InputMode::Menu(stack) if stack.current().is_some_and(|l| matches!(l.kind, MenuKind::Map | MenuKind::Provided { .. } | MenuKind::UsableItems | MenuKind::Equipment | MenuKind::EquipmentChoice | MenuKind::Automaton | MenuKind::MazeTabula | MenuKind::BlueSpells | MenuKind::EquipSlot(_) | MenuKind::EquipInventory | MenuKind::EquipmentStorage)));
    let title_size = if handle.is_some() {
        HANDLE_TEXT_SIZE
    } else {
        style::text_size::HELP
    };
    for (mut font, lane) in &mut views.title_font {
        if *lane != marquee::Lane::Title {
            continue;
        }
        let want = bevy::text::FontSize::from(title_size);
        if font.font_size != want {
            font.font_size = want;
        }
    }
    let shows_handle = handle.is_some();
    if let Some(text) = handle {
        content.title = text;
    }
    for (mut node, page, counter, handle_caption) in &mut views.controls {
        let shown = if handle_caption {
            shows_handle
        } else if page {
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
            Has<MenuHelpHandleCaption>,
        ),
        (
            Without<MenuHelpBar>,
            Or<(
                With<MenuHelpPaneSwitch>,
                With<MenuHelpCounterGroup>,
                With<MenuHelpHandleCaption>,
            )>,
        ),
    >,
    title_font: Query<'w, 's, (&'static mut TextFont, &'static marquee::Lane)>,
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
    hints: Option<Res<'w, InputHints>>,
    mute_gate: Option<Res<'w, crate::hud::player_search::MuteRemoveGate>>,
    maze: Option<Res<'w, crate::hud::maze_monger::MazePickerView>>,
    providers: Option<Res<'w, super::menu_navigation::MenuProviders>>,
    provider_input: Option<Res<'w, super::menu_navigation::ProviderMenuInputAvailable>>,
    currency_text: Option<Res<'w, crate::hud::currencies::CurrencyText>>,
    status_text: Option<Res<'w, crate::hud::status_text::StatusText>>,
    trade: Option<Res<'w, crate::hud::trade::TradeState>>,
    macro_bar: Option<Res<'w, crate::hud::macro_bar::MacroBarHelp>>,
    emote_list: Option<Res<'w, crate::hud::emote_list::EmoteListState>>,
    macro_editor: Option<Res<'w, crate::hud::macro_editor::MacroEditorHelp>>,
    macro_library: Option<Res<'w, crate::hud::macro_bar::MacroLibrary>>,
    equipment_sets: Option<Res<'w, crate::hud::equip_set::EquipmentSets>>,
    config_page: Option<Res<'w, crate::hud::config_page::ConfigPageHelp>>,
    config_submenu: Option<Res<'w, crate::hud::config_submenu::ConfigSubmenuHelp>>,
    death: Option<Res<'w, crate::hud::death_prompt::DeathPromptHelp>>,
    objective: Option<Res<'w, crate::hud::objective_utility::ObjectiveHelpText>>,
    objective_return: Option<Res<'w, crate::hud::objective_utility::ObjectiveHelpReturn>>,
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
    automaton: Option<Res<'w, crate::hud::automaton_equipment::AutomatonHelp>>,
    automaton_screen: Option<Res<'w, crate::hud::automaton_equipment::AutomatonScreen>>,
    blue_spells: Option<Res<'w, crate::hud::blue_spell_editor::BlueSpellView>>,
    search_comment: Option<Res<'w, crate::hud::search_comment::SearchCommentText>>,
    search_areas: Option<Res<'w, crate::hud::player_search::SearchAreaTable>>,
    search_criteria: Option<Res<'w, crate::hud::search_criteria::SearchCriteriaText>>,
    status_icons: Option<Res<'w, crate::hud::status_ribbon::StatusIconCache>>,
    friend_list: Option<Res<'w, crate::hud::friend_list::FriendListState>>,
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

    /// An event map fades out.
    fn map_closing(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.map.as_ref().is_some_and(|map| map.closing())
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

/// Help for the target step of a spell, job ability or weapon skill picked from its list:
/// the row's name and the line the reference shows
/// (docs/mighty-strikes-menu-observations.json; the weapon skill line is the
/// reference's ws3 frame). Other actions have no observed line and get no help.
fn catalogue_target_help(
    state: &kuluu_render_ui::input_mode::SubTargetState,
    providers: Option<&super::menu_navigation::MenuProviders>,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    input_available: bool,
) -> Option<BarContent> {
    use super::menu_navigation::{MenuActionId, MenuRoute, MenuRowAction};
    let origin = state.provider_origin.as_ref()?;
    let (route, id, hint) = match state.action {
        kuluu_render_ui::input_mode::SubTargetAction::Spell(id) => {
            (MenuRoute::Magic, id, "Select target of spell.")
        }
        kuluu_render_ui::input_mode::SubTargetAction::Ability(id)
        | kuluu_render_ui::input_mode::SubTargetAction::WeaponSkill(id)
        | kuluu_render_ui::input_mode::SubTargetAction::MonsterSkill(id) => {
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

#[derive(Default)]
struct BarContent {
    title: String,
    counter: Option<(usize, usize)>,
    hint: String,
}

/// The reference titles the bar with the highlighted effect's name and prints
/// its description beneath, with no position counter. The description comes
/// from the status DAT the ribbon already loaded; until then the hint is empty.
/// Returns `None` when the player has no active effects.
fn buff_bar_content(
    snap: &kuluu_snapshot::SceneSnapshot,
    cursor: usize,
    icons_dat: Option<&crate::hud::status_ribbon::StatusIconCache>,
) -> Option<BarContent> {
    let icons = &snap.status_icons;
    if icons.is_empty() {
        return None;
    }
    let cursor = cursor.min(icons.len() - 1);
    let icon = icons[cursor];
    let name = ffxi_vocab::status_names::lookup(icon).unwrap_or("(Unknown effect)");
    Some(BarContent {
        title: name.to_string(),
        counter: None,
        hint: icons_dat
            .and_then(|cache| cache.description(icon))
            .unwrap_or_default(),
    })
}

/// The storage named by an Equipment > Storage Options help line. The reference numbers the
/// later wardrobes with ordinals, though the rows themselves read "Mog Wardrobe 2" to "8".
fn equipment_storage_phrase(cursor: usize) -> String {
    const ORDINALS: [&str; 7] = [
        "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth",
    ];
    match cursor {
        0 => "inventory".to_string(),
        _ => match cursor.checked_sub(2).and_then(|i| ORDINALS.get(i)) {
            Some(ordinal) => format!("{ordinal} Mog Wardrobe"),
            None => "Mog Wardrobe".to_string(),
        },
    }
}

#[cfg(test)]
mod chat_line_tests;
#[cfg(test)]
mod empty_fade_tests;
#[cfg(test)]
mod mog_house_tests;
#[cfg(test)]
mod monipulator_tests;
#[cfg(test)]
mod search_tests;
#[cfg(test)]
mod side_menu_tests;
#[cfg(test)]
mod tests {
    #[test]
    fn storage_options_help_numbers_the_later_wardrobes_with_ordinals() {
        let phrases: Vec<String> = (0..9).map(super::equipment_storage_phrase).collect();
        assert_eq!(
            phrases,
            [
                "inventory",
                "Mog Wardrobe",
                "second Mog Wardrobe",
                "third Mog Wardrobe",
                "fourth Mog Wardrobe",
                "fifth Mog Wardrobe",
                "sixth Mog Wardrobe",
                "seventh Mog Wardrobe",
                "eighth Mog Wardrobe",
            ]
        );
    }

    use super::*;

    #[test]
    fn the_name_box_and_the_help_box_each_take_the_help_bar_chrome() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.run_system_once(spawn_menu_help_bar).unwrap();
        let bar = world
            .query_filtered::<Entity, With<MenuHelpBar>>()
            .single(&world)
            .unwrap();
        assert!(world.get::<PanelChrome>(bar).is_none());
        let name = world
            .query_filtered::<Entity, With<MenuHelpNameBox>>()
            .single(&world)
            .unwrap();
        let text = world
            .query_filtered::<Entity, With<MenuHelpTextBox>>()
            .single(&world)
            .unwrap();
        for segment in [name, text] {
            assert_eq!(world.get::<ChildOf>(segment).unwrap().parent(), bar);
            let chrome = world.get::<PanelChrome>(segment).unwrap();
            assert_eq!(chrome.scanline_shift, PanelChrome::HELP_BAR.scanline_shift);
        }
        let page = world
            .query_filtered::<&ChildOf, With<MenuHelpPaneSwitch>>()
            .single(&world)
            .unwrap();
        assert_eq!(page.parent(), text);
    }

    /// No help line, for any Root row, carries development status or a
    /// tracker identifier.
    #[test]
    fn root_help_lines_carry_no_placeholder_text() {
        let dynamic = DynamicMenu::default();
        for cursor in 0..menu::root_entries().len() {
            let help = entry_help(MenuKind::Root, cursor, &dynamic, None).to_lowercase();
            for banned in ["yet", "not available", "not implemented", "kuluu-"] {
                assert!(!help.contains(banned), "row {cursor}: {help}");
            }
        }
    }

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
        assert_eq!(entry_help(MenuKind::Root, 15, &dynamic, None), "");
        dynamic.provider_owners.insert(route, owner);
        dynamic.provider_roots.insert(route, key);
        assert_eq!(
            entry_help(MenuKind::Root, 15, &dynamic, None),
            "View contents of Mog House, Mog Case, and other such storage."
        );
        assert_eq!(
            entry_help(MenuKind::Root, 8, &dynamic, None),
            "Search for other players according to various conditions."
        );
        dynamic.provider_roots.clear();
        assert_eq!(dynamic.root_provider_route(15), Some(route));
        assert_eq!(entry_help(MenuKind::Root, 15, &dynamic, None), "");
        dynamic.provider_owners.clear();
        assert_eq!(entry_help(MenuKind::Root, 15, &dynamic, None), "");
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
        assert_eq!(entry_help(MenuKind::Root, 19, &dynamic, None), "");
        dynamic.provider_roots.insert(route, key);
        assert_eq!(
            entry_help(MenuKind::Root, 19, &dynamic, None),
            super::super::help_desk::ROOT_HELP
        );
        dynamic.provider_roots.clear();
        assert_eq!(dynamic.root_provider_route(19), Some(route));
        assert_eq!(entry_help(MenuKind::Root, 19, &dynamic, None), "");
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
                        note: None,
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
                        underlined_row: None,
                        retain_route_root: false,
                        untitled_list: false,
                        sideways: None,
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
        use kuluu_render_ui::input_mode::{MenuStack, SubTargetAction, SubTargetState};
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<InputMode>()
            .init_resource::<DynamicMenu>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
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
        let snapshot = &mut world
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot;
        snapshot.stage = kuluu_snapshot::Stage::InZone;
        snapshot.self_char_id = Some(7);
        let snapshot = snapshot.clone();
        let mut picker = SubTargetState::open(action, 0, other);
        picker.item_origin = kuluu_render_ui::input_mode::ItemListOrigin::new(
            MenuStack::direct(MenuKind::Items),
            &snapshot,
        );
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
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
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
                    note: None,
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
        use kuluu_render_ui::input_mode::MenuStack;
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<InputMode>()
            .init_resource::<DynamicMenu>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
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
                            note: None,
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
            (MenuKind::Root, Display::None),
            // The reference Map help bar carries no page key hint.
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
        empty_fade_tests::tick(&mut app, 0.0);
        empty_fade_tests::tick(&mut app, 4.0);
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
    fn enhanced_profile_keeps_the_page_hint_on_root() {
        use crate::hud::command_menu::{CommandMenuProfile, RootMenuModel};
        use kuluu_render_ui::input_mode::MenuStack;
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<InputMode>()
            .init_resource::<DynamicMenu>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<ItemMenuFocus>()
            .init_resource::<crate::hud::check_view::CheckTarget>()
            .init_resource::<crate::hud::auction::AuctionScreenState>()
            .init_resource::<crate::hud::auction::AuctionSellInventory>()
            .init_resource::<crate::hud::shop::ShopScreenState>()
            .add_plugins(MenuHelpBarPlugin::new(Startup));
        app.world_mut().resource_mut::<DynamicMenu>().root =
            RootMenuModel::new(CommandMenuProfile::Enhanced);
        app.insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Root)));
        app.update();
        let world = app.world_mut();
        let page = world
            .query_filtered::<&Node, With<MenuHelpPaneSwitch>>()
            .single(world)
            .unwrap()
            .display;
        assert_eq!(page, Display::Flex);

        let mut shown_with_pad = |kind| {
            app.insert_resource(InputHints {
                pad: true,
                ..default()
            });
            app.insert_resource(InputMode::Menu(MenuStack::direct(kind)));
            app.update();
            let world = app.world_mut();
            world
                .query_filtered::<&Node, With<MenuHelpPaneSwitch>>()
                .single(world)
                .unwrap()
                .display
        };
        assert_eq!(shown_with_pad(MenuKind::Items), Display::None);
        assert_eq!(shown_with_pad(MenuKind::Root), Display::Flex);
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
            entry_help(MenuKind::Equipment, 6, &dynamic, None),
            "Hands (Gauntlets, gloves, etc.)"
        );
        assert_eq!(
            entry_help(MenuKind::Equipment, 8, &dynamic, None),
            "Feet (Greaves, boots, and other footwear)"
        );
        assert_eq!(
            entry_help(MenuKind::EquipSlot(6), 0, &dynamic, None),
            "Select an item."
        );
        assert_eq!(
            entry_help(MenuKind::Items, 0, &dynamic, None),
            "Select an item."
        );
    }

    #[test]
    fn the_bazaar_help_names_a_tax_from_one_percent_up() {
        let view = |rates: &[u16]| kuluu_snapshot::BazaarView {
            items: rates
                .iter()
                .map(|&tax_rate| kuluu_snapshot::BazaarEntry {
                    tax_rate,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        assert_eq!(bazaar_hint(None), "Purchase merchandise.");
        let untaxed: [&[u16]; 3] = [&[], &[0], &[99]];
        for low in untaxed {
            assert_eq!(bazaar_hint(Some(&view(low))), "Purchase merchandise.");
        }
        assert_eq!(
            bazaar_hint(Some(&view(&[0, 550]))),
            "Purchasing merchandise. (Note: A 5% tax is levied in this area.)"
        );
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
        assert_eq!(
            root_entry_help("Missions"),
            "View list of current missions."
        );
        assert_eq!(root_help_title("Magic"), "Magic List");
        assert_eq!(root_help_title("Bazaar"), "Set Bazaar");
        assert_eq!(root_help_title("Macros"), "MacroPalette");
        assert_eq!(root_help_title("Quests"), "Quests");
        assert_eq!(root_entry_help("Quests"), "View list of current quests.");
        assert_eq!(
            root_entry_help("Bazaar"),
            "Select merchandise from your inventory to place on sale in your bazaar."
        );
        assert_eq!(root_entry_help("Magic"), "View spell and song lists.");
        assert_eq!(root_entry_help("Map"), "View map of current area.");
        assert_eq!(
            root_entry_help(menu::ROOT_COMMUNICATION),
            "Display the Friend List and the Emote List."
        );
        assert!(root_entry_help(menu::ROOT_CURRENT_TIME).ends_with("weekday display."));
    }

    /// kuluu-next-zdd.90: Status and Items read the reference lines recorded in
    /// docs/root-menu-help-observations-20261214.json.
    #[test]
    fn status_and_items_root_help_match_reference() {
        assert_eq!(root_entry_help("Status"), "View status.");
        assert_eq!(root_entry_help("Items"), "View current inventory.");
    }

    #[test]
    fn root_help_reads_the_menu_help_table() {
        let text = crate::hud::status_text::StatusText {
            help: crate::hud::status_text::test_table(&[(40, "Table map line.")]),
            ..Default::default()
        };
        assert_eq!(root_help_line("Map", Some(&text)), "Table map line.");
        // A row Kuluu adds has no entry.
        assert_eq!(
            root_help_line("Graphics", Some(&text)),
            "Adjust graphics settings."
        );
        assert_eq!(root_help_line("Map", None), "View map of current area.");
    }

    /// docs/monipulator-walk-root-help-name-aspect-paired-observations-survey-b64a-w136-20261228.json.
    #[test]
    fn a_greyed_synthesis_row_keeps_its_help_line() {
        assert_eq!(
            root_help_line("Synthesis", None),
            super::super::synthesis::ROOT_HELP
        );
        let text = crate::hud::status_text::StatusText {
            help: crate::hud::status_text::test_table(&[(816, "Table synthesis line.")]),
            ..Default::default()
        };
        assert_eq!(
            root_help_line("Synthesis", Some(&text)),
            "Table synthesis line."
        );
    }

    #[test]
    fn root_help_covers_every_root_entry() {
        // A root entry without a help line renders an empty bar segment —
        // catch new entries that forget to add one.
        let dynamic = DynamicMenu::default();
        for idx in 0..menu::entry_count(MenuKind::Root, &dynamic, true) {
            let label = menu::entry_label(MenuKind::Root, idx, &dynamic);
            // A greyed row has no help line until one is observed.
            if menu::root_entry_disabled(label) {
                continue;
            }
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
            lock_flg: 0,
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
                // Gil in slot 0 is not counted.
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
        let c = buff_bar_content(&snap, 1, None).expect("has effects");
        assert_eq!(c.title, "Shell");
        assert_eq!(c.counter, None, "the baseline bar prints no N/M counter");
        assert_eq!(c.hint, "");
    }

    #[test]
    fn ribbon_focus_drives_the_live_bar_system() {
        use crate::hud::item_screen::ItemScreenContainer;
        use kuluu_render_core::snapshot::SceneState;
        use kuluu_render_ui::input_mode::{PassiveCursorFocus, PassiveCursorState};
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
            full_log_tab: 0,
            full_log_tab_opened: Default::default(),
            full_log_cursor: 0,
            link_menu: None,
            link_row: 0,
            link_speaker: None,
            link_action: None,
            link_line: Default::default(),
            link_confirm: None,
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
        assert_eq!(title, "Shell", "cursor 1 names the second effect");
        assert_eq!(hint, "", "no status DAT loaded, so no description");
    }

    /// A profile without the auction owners leaves no auction state; the bar
    /// still runs in auction mode and stays hidden.
    #[test]
    fn auction_mode_without_auction_owners_hides_the_bar() {
        let mut app = App::new();
        app.init_resource::<DynamicMenu>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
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
        assert_eq!(buff_bar_content(&snap, 9, None).unwrap().title, "Protect");
        let empty = SceneSnapshot::default();
        assert!(buff_bar_content(&empty, 0, None).is_none());
    }
    #[test]
    fn plugin_owns_one_toolbar_and_updates_capacity_without_stale_content() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<InputMode>()
            .init_resource::<DynamicMenu>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<ItemMenuFocus>()
            .init_resource::<crate::hud::check_view::CheckTarget>()
            .init_resource::<crate::hud::auction::AuctionScreenState>()
            .init_resource::<crate::hud::auction::AuctionSellInventory>()
            .init_resource::<crate::hud::shop::ShopScreenState>()
            .add_plugins(MenuHelpBarPlugin::new(Startup));
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .containers
            .push(kuluu_snapshot::ContainerView {
                id: 0,
                capacity: 30,
                items: vec![],
            });
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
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
        let viewport = world.get::<ChildOf>(title.parent()).unwrap().parent();
        assert_eq!(
            world.get::<ChildOf>(viewport).unwrap().parent(),
            title_segment
        );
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
        empty_fade_tests::tick(&mut app, 0.0);
        empty_fade_tests::tick(&mut app, 4.0);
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
        assert!(world
            .get::<kuluu_render_core::components::InGameEntity>(root)
            .is_some());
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
    fn the_help_caption_breaks_the_help_box_top_rule() {
        use super::{spawn_menu_help_bar, MenuHelpCaption, MenuHelpTextBox};
        use bevy::prelude::*;
        let mut app = App::new();
        app.add_systems(Startup, spawn_menu_help_bar);
        app.update();
        let world = app.world_mut();
        let caption = world
            .query_filtered::<Entity, With<MenuHelpCaption>>()
            .single(world)
            .unwrap();
        let mut ancestor = world.get::<ChildOf>(caption).unwrap().parent();
        while world
            .get::<crate::hud::chrome::TitleRow>(ancestor)
            .is_none()
        {
            ancestor = world.get::<ChildOf>(ancestor).unwrap().parent();
        }
        let panel = world.get::<ChildOf>(ancestor).unwrap().parent();
        assert!(world.get::<MenuHelpTextBox>(panel).is_some());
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
                    note: None,
                    id: MenuRowId(1),
                    label: "Cure".into(),
                    help: "Restores HP.".into(),
                    enabled: true,
                    action: MenuRowAction::Domain(MenuActionId(1)),
                }],
            )
            .unwrap();
        let mut picker = kuluu_render_ui::input_mode::SubTargetState::open(
            kuluu_render_ui::input_mode::SubTargetAction::Spell(1),
            0,
            InputMode::World,
        );
        assert!(catalogue_target_help(&picker, Some(&providers), &snapshot, true).is_none());
        picker.provider_origin = Some(kuluu_render_ui::input_mode::ProviderTargetOrigin {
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

        picker.action = kuluu_render_ui::input_mode::SubTargetAction::Spell(2);
        assert!(catalogue_target_help(&picker, Some(&providers), &snapshot, true).is_none());
        picker.action = kuluu_render_ui::input_mode::SubTargetAction::Spell(1);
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
                    note: None,
                    id: MenuRowId(528),
                    label: "Mighty Strikes".into(),
                    help: "Turns all melee attacks into critical hits.".into(),
                    enabled: true,
                    action: MenuRowAction::Domain(MenuActionId(16)),
                }],
            )
            .unwrap();
        let mut picker = kuluu_render_ui::input_mode::SubTargetState::open(
            kuluu_render_ui::input_mode::SubTargetAction::Ability(16),
            0,
            InputMode::World,
        );
        picker.provider_origin = Some(kuluu_render_ui::input_mode::ProviderTargetOrigin {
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

        // A weapon skill shows its row's name and the same line.
        picker.action = kuluu_render_ui::input_mode::SubTargetAction::WeaponSkill(16);
        let content = catalogue_target_help(&picker, Some(&providers), &snapshot, true).unwrap();
        assert_eq!(content.hint, "Select target of ability.");
        picker.action = kuluu_render_ui::input_mode::SubTargetAction::WeaponSkill(17);
        assert!(catalogue_target_help(&picker, Some(&providers), &snapshot, true).is_none());
    }

    pub(super) fn ordinary_help_fixture() -> App {
        let mut app = App::new();
        super::super::catalogue_menu::tests::synthetic_art(&mut app);
        app.add_plugins(super::super::catalogue_menu::CatalogueOrdinaryTypographyPlugin)
            .init_resource::<Time<Real>>()
            .init_resource::<DynamicMenu>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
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
            bevy::window::PrimaryWindow,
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
                    note: None,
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
        app.insert_resource(InputMode::Menu(
            kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::Magic,
                page: MenuPageId::ROOT,
            }),
        ));
    }
    pub(super) fn help_texts(world: &mut World) -> Vec<String> {
        world
            .query_filtered::<&Text, Or<(With<MenuHelpTitle>, With<MenuHelpHint>)>>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect()
    }

    /// A provider page writes its title and help into the bar's own text
    /// nodes, which stay displayed. No second surface draws over the bar.
    #[test]
    fn provider_help_draws_in_the_bar_text_nodes() {
        let mut app = ordinary_help_fixture();
        app.update();
        app.update();
        let world = app.world_mut();
        let texts = help_texts(world);
        assert!(texts.iter().any(|t| t == "Magic List"), "{texts:?}");
        assert!(
            texts.iter().any(|t| t == "Restores target's HP."),
            "{texts:?}"
        );
        let title = world
            .query_filtered::<&Node, With<MenuHelpTitle>>()
            .single(world)
            .unwrap();
        assert_eq!(title.display, Display::Flex);
    }
}
