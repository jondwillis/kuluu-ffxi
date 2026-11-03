//! Retail top menu bar (kuluu-5ndh): whenever a menu is open, a bar spans the
//! top of the game window — menu title, an inventory used/capacity counter for
//! item lists, a one-line help string for the highlighted entry, and a "Help"
//! label at the far right; observed on the horizonxi-2023 client. The counter
//! is bag fill, NOT cursor position.

use bevy::prelude::*;

use crate::hud::item_detail::{ItemMenuFocus, SortOptionId};
use crate::hud::menu::{self, DynamicMenu, DynamicMenuAction};
use crate::hud::style::{self, theme};
use crate::input_mode::{InputMode, MenuKind, PassiveCursorFocus};

#[derive(Component)]
pub struct MenuHelpBar;

#[derive(Component)]
pub struct MenuHelpTitle;

#[derive(Component)]
pub struct MenuHelpCounter;

#[derive(Component)]
pub struct MenuHelpHint;

/// The persistent "- : page" affordance segment; shown while a menu is open,
/// hidden during the status-ribbon buff bar. "-" flips the Command menu's two
/// pages (and toggles map/list focus on the Map screen).
#[derive(Component)]
pub struct MenuHelpPaneSwitch;

const PANE_SWITCH_HINT: &str = "- : page";

// Retail's bazaar window titles the bar itself, not the window;
// observed on the horizonxi-2023 client.
const BAZAAR_TITLE: &str = "Bazaar";
const BAZAAR_HINT: &str = "Purchase merchandise.";

pub const BAR_HEIGHT: f32 = style::HUD_TOP_ROW_HEIGHT_PX;
/// Retail frames the active menu title in its own boxed segment, flush left.
pub const TITLE_BOX_W: f32 = 118.0;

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
            Node {
                position_type: PositionType::Absolute,
                // Left column, top row; Network holds the right column
                // (kuluu-next-q7y.3).
                top: Val::Px(style::HUD_MARGIN_PX),
                left: Val::Px(style::HUD_MARGIN_PX),
                right: Val::Px(
                    style::PANEL_COLUMN_RIGHT_PX + style::PANEL_WIDTH_PX + style::HUD_GUTTER_PX,
                ),
                height: Val::Px(BAR_HEIGHT),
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
            // Framed title segment (retail draws this as its own box).
            p.spawn((
                Node {
                    min_width: Val::Px(TITLE_BOX_W),
                    max_width: Val::Percent(50.0),
                    overflow: Overflow::clip_x(),
                    flex_shrink: 0.0,
                    padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                    border: UiRect::right(Val::Px(1.0)),
                    align_items: AlignItems::Center,
                    ..default()
                },
                BorderColor::all(theme::FRAME_EDGE),
            ))
            .with_children(|seg| {
                seg.spawn((
                    MenuHelpTitle,
                    Text::new(""),
                    text_nowrap(),
                    style::text_font(14.0),
                    TextColor(theme::TITLE),
                ));
            });
            // Counter + help text clip instead of wrapping over the world view.
            p.spawn(Node {
                flex_grow: 1.0,
                flex_shrink: 1.0,
                min_width: Val::Px(0.0),
                overflow: Overflow::clip_x(),
                margin: UiRect::right(Val::Px(8.0)),
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(2.0)),
                ..default()
            })
            .with_children(|mid| {
                mid.spawn((
                    MenuHelpCounter,
                    Text::new(""),
                    text_nowrap(),
                    style::text_font(12.0),
                    TextColor(theme::MUTED),
                ));
                mid.spawn((
                    MenuHelpHint,
                    Text::new(""),
                    text_nowrap(),
                    style::text_font(14.0),
                    TextColor(theme::TEXT),
                ));
            });
            // Persistent pane-toggle affordance (retail's two-pane menus map
            // it to the Minus key); shown only while a menu is open.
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
            // "Help" closes the bar; the network panel no longer overlaps it.
            p.spawn(Node {
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                margin: UiRect::right(Val::Px(8.0)),
                ..default()
            })
            .with_children(|seg| {
                seg.spawn((
                    Text::new("Help"),
                    text_nowrap(),
                    style::text_font(12.0),
                    TextColor(theme::MUTED),
                ));
            });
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
        "Abilities" => "Use abilities.",
        "Items" => "Use an item.",
        "Key Items" => "View list of key items. Key items cannot be traded or dropped.",
        "Equipment" => "Equip weapons and armor.",
        "Status" => "Check current status.",
        "Party" => "Organize party settings.",
        // 17f frame 03.
        "Trade" => "Trade items or money with current target.",
        "Search" => "Search for other players according to various conditions.",
        "Map" => "Display the map.",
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
        MenuKind::Root => root_entry_help(menu::entry_label(kind, cursor, dynamic)).to_string(),
        MenuKind::Items | MenuKind::UsableItems => "Select an item.".to_string(),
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
        MenuKind::Party => party_entry_help(menu::entry_label(kind, cursor, dynamic)).to_string(),
        MenuKind::Search => search_entry_help(menu::entry_label(kind, cursor, dynamic)).to_string(),
        MenuKind::ConfigCategories => {
            config_category_help(menu::entry_label(kind, cursor, dynamic)).to_string()
        }
        MenuKind::EmoteList => "Select an emote.".to_string(),
        MenuKind::Status => status_entry_help(menu::entry_label(kind, cursor, dynamic)).to_string(),
        _ => "Select an option.".to_string(),
    }
}

pub const ITEM_DROP_HELP: &str = "Dispose of item. Most items will be placed in the recycle bin. \
                                  If the recycle bin is full, the oldest item in the recycle bin \
                                  will be deleted.";

/// Provisional: retail's Drop flow past the submenu row is unobserved.
pub const ITEM_DROP_CONFIRM_HELP: &str = "Drop this item?";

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

/// Settled reference help for the Status rows (kuluu-next-vgn,
/// artifacts/vgn-status-20261030 s00-s13).
fn status_entry_help(label: &str) -> &'static str {
    match label {
        "Profile" => "View your profile including current allegiance and title.",
        "Job Levels" => "View all job levels achieved so far.",
        "Master Levels" => "View all master levels achieved so far.",
        "Combat Skl." => "View current combat skills.",
        "Magic Skl." => "View current magic skills.",
        "Craft Skl." => "View current craft skills.",
        "Currencies" | "Currencies 2" => {
            "Displays the currencies earned from various pieces of content."
        }
        "Unity" => "Display a list of items related to Unity Concord.",
        "Play Time" => "Display total time spent in Vana'diel.",
        "Merit Points" => {
            "Specialize your character by trading merit points for various skill and attribute adjustments."
        }
        "Job Points" => "Displays the list of jobs to which you may apply job points.",
        "Alter Ego Points" => {
            "Displays Categories for which alter ego points may be spent to increase attributes."
        }
        _ => "",
    }
}

/// Settled reference help for the Party rows (kuluu-next-yxy).
fn party_entry_help(label: &str) -> &'static str {
    match label {
        "Seek Party" => "Toggle party flag.",
        "Find Member" => "Search current region for characters who are seeking parties.",
        "Request" => "Enter request acceptance mode.",
        "View Request" => "Display players currently requesting to join.",
        "Autogroup" => "Make yourself available for automatic party formation.",
        "Languages" => "Set party language.",
        "Alarm Type" => "Set audio alert for when you have been invited to a party.",
        _ => "",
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
fn help_bar_title(kind: MenuKind) -> &'static str {
    if matches!(
        kind,
        MenuKind::Equipment
            | MenuKind::EquipSlot(_)
            | MenuKind::EquipInventory
            | MenuKind::EquipmentStorage
    ) {
        menu::menu_title(MenuKind::Equipment)
    } else if crate::hud::item_screen::is_item_submenu(kind) {
        menu::menu_title(MenuKind::Items)
    } else {
        menu::menu_title(kind)
    }
}

/// Retail shows bag fill (used/capacity, not cursor position) beside the title
/// for item lists (kuluu-5ndh: "20/58" fixed while the cursor scrolled), and
/// drops it while the per-item submenu is up.
fn bag_counter(
    kind: MenuKind,
    snap: &kuluu_snapshot::SceneSnapshot,
    active_bag: u8,
) -> Option<(usize, u16)> {
    let container = match kind {
        MenuKind::Items => active_bag,
        MenuKind::UsableItems => ffxi_proto::map::container::LOC_INVENTORY,
        _ => return None,
    };
    // Gil rides slot 0 but is not an item: 6 items read "6/30" (zdd15-detail frame 04).
    snap.container(container).map(|c| {
        let used = c
            .items
            .iter()
            .filter(|i| i.item_no != ffxi_proto::map::GIL_ITEM_NO)
            .count();
        (used, c.capacity)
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
    auction_screen: Res<crate::hud::auction::AuctionScreenState>,
    shop_screen: Res<crate::hud::shop::ShopScreenState>,
    auction_inv: Res<crate::hud::auction::AuctionSellInventory>,
    sources: HelpSources,
    mut bar_q: Query<&mut Node, With<MenuHelpBar>>,
    mut title_q: Query<
        &mut Text,
        (
            With<MenuHelpTitle>,
            Without<MenuHelpCounter>,
            Without<MenuHelpHint>,
        ),
    >,
    mut counter_q: Query<
        &mut Text,
        (
            With<MenuHelpCounter>,
            Without<MenuHelpTitle>,
            Without<MenuHelpHint>,
        ),
    >,
    mut hint_q: Query<
        &mut Text,
        (
            With<MenuHelpHint>,
            Without<MenuHelpTitle>,
            Without<MenuHelpCounter>,
        ),
    >,
    mut pane_switch_q: Query<&mut Node, (With<MenuHelpPaneSwitch>, Without<MenuHelpBar>)>,
) {
    let Ok(mut node) = bar_q.single_mut() else {
        return;
    };

    // The help line follows the active pane's level: at Root the left column,
    // after a drill the right column, and the parent again once focus toggles.
    let (content, is_menu) = match &*mode {
        InputMode::Menu(stack) => (
            stack.active_level().map(|l| {
                let items = l.kind == MenuKind::Items;
                let option = items.then(|| item_focus.sort_selection()).flatten();
                match option {
                    Some(id) => {
                        let (title, hint) = option_help(id);
                        BarContent {
                            title: title.to_string(),
                            counter: String::new(),
                            hint: hint.to_string(),
                        }
                    }
                    // zdd16-sort frame 20.
                    None if items && matches!(*item_focus, ItemMenuFocus::SortConfirm { .. }) => {
                        BarContent {
                            title: help_bar_title(l.kind).to_string(),
                            counter: String::new(),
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
                            counter: String::new(),
                            hint,
                        }
                    }
                    None => match crate::hud::macro_menu::macro_help(l.kind, l.cursor) {
                        Some((title, hint)) => BarContent {
                            title,
                            counter: String::new(),
                            hint,
                        },
                        None => BarContent {
                            title: if l.kind == MenuKind::Root {
                                root_help_title(menu::entry_label(l.kind, l.cursor, &dynamic))
                                    .to_string()
                            } else {
                                help_bar_title(l.kind).to_string()
                            },
                            counter: match bag_counter(l.kind, &scene.snapshot, active_bag.0) {
                                Some((used, capacity)) => format!("{used}/{capacity}"),
                                None => String::new(),
                            },
                            hint: match l.kind {
                                MenuKind::Currencies { page } => sources
                                    .currency_text
                                    .as_deref()
                                    .map(|t| {
                                        crate::hud::currencies::currency_help(t, page, l.cursor)
                                    })
                                    .unwrap_or_default(),
                                // zdd16-sort frame 36.
                                MenuKind::Items
                                    if matches!(*item_focus, ItemMenuFocus::Move { .. }) =>
                                {
                                    MOVE_ITEM_HINT.to_string()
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
                counter: String::new(),
                hint: crate::hud::check_view::job_ribbon(
                    scene.snapshot.check.as_ref().filter(|c| c.target_id == id),
                ),
            }),
            false,
        ),
        // The player pane is titled like the Items window, with its bag fill
        // (zdd10-player-trade a/10); the NPC pane reads "Trade" (17f frame 15).
        InputMode::TargetAction(_) if sources.trade.as_ref().is_some_and(|t| t.open) => (
            Some(BarContent {
                title: if sources.trade.as_ref().is_some_and(|t| t.player) {
                    "Items".to_string()
                } else {
                    "Trade".to_string()
                },
                counter: match bag_counter(MenuKind::UsableItems, &scene.snapshot, 0) {
                    Some((used, capacity)) if sources.trade.as_ref().is_some_and(|t| t.player) => {
                        format!("{used}/{capacity}")
                    }
                    _ => String::new(),
                },
                hint: sources
                    .trade
                    .as_ref()
                    .map_or("", |t| crate::hud::trade::help_hint(t))
                    .to_string(),
            }),
            false,
        ),
        InputMode::SubTarget(st)
            if matches!(st.action, crate::input_mode::SubTargetAction::Trade { .. }) =>
        {
            (
                Some(BarContent {
                    title: "Trade".to_string(),
                    counter: String::new(),
                    hint: crate::hud::trade::TRADE_PICK_HINT.to_string(),
                }),
                false,
            )
        }
        InputMode::Bazaar => (
            Some(BarContent {
                title: BAZAAR_TITLE.to_string(),
                counter: String::new(),
                hint: BAZAAR_HINT.to_string(),
            }),
            false,
        ),
        InputMode::Shop => {
            let (title, hint) = crate::hud::shop::help_bar_content(&shop_screen, &scene.snapshot);
            (
                Some(BarContent {
                    title,
                    counter: String::new(),
                    hint,
                }),
                false,
            )
        }
        InputMode::Auction => {
            let (title, hint) = crate::hud::auction::help_bar_content(
                &auction_screen,
                &scene.snapshot,
                &auction_inv,
            );
            (
                Some(BarContent {
                    title,
                    counter: String::new(),
                    hint,
                }),
                false,
            )
        }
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
                    counter: String::new(),
                    hint,
                }),
            false,
        ),
        _ => (None, false),
    };

    let Some(content) = content else {
        if node.display != Display::None {
            node.display = Display::None;
        }
        return;
    };
    if node.display != Display::Flex {
        node.display = Display::Flex;
    }

    if let Ok(mut pane_node) = pane_switch_q.single_mut() {
        let equipment = matches!(&*mode, InputMode::Menu(stack) if stack.current().is_some_and(|l| matches!(l.kind, MenuKind::Equipment | MenuKind::EquipSlot(_) | MenuKind::EquipInventory | MenuKind::EquipmentStorage)));
        let want = if is_menu && !equipment {
            Display::Flex
        } else {
            Display::None
        };
        if pane_node.display != want {
            pane_node.display = want;
        }
    }

    if let Ok(mut text) = title_q.single_mut() {
        if **text != content.title {
            **text = content.title;
        }
    }

    if let Ok(mut text) = counter_q.single_mut() {
        if **text != content.counter {
            **text = content.counter;
        }
    }

    if let Ok(mut text) = hint_q.single_mut() {
        if **text != content.hint {
            **text = content.hint;
        }
    }
}

/// Optional help providers, grouped to keep the system under Bevy's
/// parameter limit.
#[derive(bevy::ecs::system::SystemParam)]
pub struct HelpSources<'w> {
    currency_text: Option<Res<'w, crate::hud::currencies::CurrencyText>>,
    trade: Option<Res<'w, crate::hud::trade::TradeState>>,
    macro_bar: Option<Res<'w, crate::hud::macro_bar::MacroBarHelp>>,
    macro_editor: Option<Res<'w, crate::hud::macro_editor::MacroEditorHelp>>,
    death: Option<Res<'w, crate::hud::death_prompt::DeathPromptHelp>>,
}

struct BarContent {
    title: String,
    counter: String,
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
        counter: format!("{}/{}", cursor + 1, icons.len()),
        hint: name.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(
            bag_counter(MenuKind::UsableItems, &snap, inv),
            Some((2, 58))
        );
        assert_eq!(bag_counter(MenuKind::Root, &snap, inv), None);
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
        assert_eq!(c.counter, "2/2");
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
}
