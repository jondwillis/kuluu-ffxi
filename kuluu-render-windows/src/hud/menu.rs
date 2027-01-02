use crate::hud::list_hover::ListHover;
use crate::hud::style::pt;
use bevy::picking::events::PointerRelease;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::hud::style;
use kuluu_render_core::client_settings::SettingField;
use kuluu_render_core::graphics_settings::{
    config_rows, dlss_config_rows, graphics_rows, GraphicsSection, GraphicsSettings, MenuRow,
    CONFIG_SECTIONS, DLSS_CONFIG_SECTIONS, GRAPHICS_SECTIONS,
};
use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};

pub const ROOT_LOG_OUT: &str = "Log Out";
pub const ROOT_SHUT_DOWN: &str = "Shut Down";
pub const ROOT_CURRENT_TIME: &str = "Current Time";
pub const ROOT_COMMUNICATION: &str = "Communication";
pub const COMM_EMOTE_LIST: &str = "Emote List";
pub const COMM_FRIEND_LIST: &str = "Friend List";
const COMMUNICATION_WITH_FRIENDS: &[&str] = &[COMM_FRIEND_LIST, COMM_EMOTE_LIST];

#[cfg(test)]
use super::command_menu::ROOT_PAGE_1_LEN;
pub use super::command_menu::{
    root_entries, root_entry_disabled, root_other_page_cursor, root_page_bounds,
};
use super::command_menu::{RootMenuModel, ROOT_ENTRIES};
use super::config_page::ConfigPageIdExt;
use super::menu_list::{self, MenuList, MenuListRow};
use super::menu_navigation::{
    root_projection_ready, MenuPageId, MenuProjection, MenuProjectionKey, MenuProviderHovered,
    MenuProviderId, MenuRoute, MenuRowId, MenuRowSelection, MenuSurface,
};
use super::party_menu::PartyRoleRows;

const COMMUNICATION_ENTRIES: &[&str] = &[COMM_EMOTE_LIST];

/// Reference searchma rows.
pub const SEARCH_ENTRIES: &[&str] = &[
    "Area",
    "Name",
    "Job",
    "Country",
    "Race",
    "Level",
    "Master Level",
    "Rank",
    "Request",
    "Unity",
    "Friend",
    "Linkshell",
    "Linkshell 2",
    "Ballista",
    "Monstrosity",
    "Comment",
    "Edit Comment",
];

/// Reference Config categories in order. Advanced is the port's addition; it holds the native
/// settings page.
pub const CONFIG_CATEGORY_ENTRIES: &[&str] = &[
    "Gameplay",
    "Chat Filters",
    "Font Colors",
    "Windows",
    "Log",
    "Misc.",
    "Misc. 2",
    "Misc. 3",
    "Misc. 4",
    "Effects",
    "Mouse/Cam.",
    "Global",
    "Gamepad",
    CONFIG_ADVANCED,
];

pub const CONFIG_ADVANCED: &str = "Advanced";

/// Whether an item is equipped in a zero-based linkshell slot.
pub(super) fn linkshell_equipped(snapshot: &kuluu_snapshot::SceneSnapshot, slot: usize) -> bool {
    snapshot
        .self_chat_sources
        .as_ref()
        .is_some_and(|sources| sources.linkshell_name(slot).is_some())
}

/// The pill colour of the Search rows the reference sets apart.
fn search_row_tint(kind: MenuKind, label: &str) -> Option<Color> {
    use crate::hud::style::theme;
    match (kind, label) {
        (MenuKind::Search, "Monstrosity") => Some(theme::PILL_TINT_RED),
        (MenuKind::Search, "Edit Comment") => Some(theme::PILL_TINT_OLIVE),
        _ => None,
    }
}

/// Search rows the reference draws dimmed for a solo character without
/// friends or linkshells; the cursor still lands on them.
pub fn search_entry_dimmed(label: &str) -> bool {
    matches!(label, "Friend" | "Linkshell" | "Linkshell 2" | "Ballista")
}

/// The linkshell slot a row searches, zero-based.
pub(super) fn linkshell_row_slot(label: &str) -> Option<usize> {
    match label {
        "Linkshell" => Some(0),
        "Linkshell 2" => Some(1),
        _ => None,
    }
}

/// [`search_entry_dimmed`] for this character: a linkshell row is enabled by
/// an item in its slot.
fn search_row_dimmed(label: &str, snapshot: &kuluu_snapshot::SceneSnapshot) -> bool {
    search_entry_dimmed(label)
        && !linkshell_row_slot(label).is_some_and(|slot| linkshell_equipped(snapshot, slot))
}

pub const DROP_CONFIRM_YES: &str = "Yes";

pub const DROP_CONFIRM_NO: &str = "No";

/// The drop confirm's rows; the cursor opens on No (`DROP_CONFIRM_DEFAULT`),
/// like the reference Log Out (unverified lead) prompt.
pub const DROP_CONFIRM_ENTRIES: &[&str] = &[DROP_CONFIRM_YES, DROP_CONFIRM_NO];

pub const DROP_CONFIRM_DEFAULT: usize = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicMenuRow {
    pub label: String,

    pub action: DynamicMenuAction,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum DynamicMenuAction {
    CastSpell {
        spell_id: u16,
    },

    JobAbility {
        ability_id: u16,
    },

    Weaponskill {
        skill_id: u16,
    },

    /// A monipulator's skill, by its monster skill id.
    MonsterSkill {
        skill_id: u16,
    },

    PetAbility {
        ability_id: u16,
    },

    /// Ranged attack (c2s action 0x10). Carries no id — only a target, picked
    /// through the same sub-target cursor as a weapon skill.
    RangedAttack,

    /// Get off the mount (c2s action 0x12).
    /// GP_CLI_COMMAND_ACTION_ACTIONID,
    /// vendor/server/src/map/packets/c2s/0x01a_action.h.
    Dismount,

    /// Dig with the chocobo for a buried item (c2s action 0x11). Self-targeted
    /// like Dismount. GP_CLI_COMMAND_ACTION_ACTIONID,
    /// vendor/server/src/map/packets/c2s/0x01a_action.h.
    ChocoboDig,

    /// Call the mount with this number (c2s action 0x1A). Self-targeted and
    /// sent without a sub-target step, like Dismount.
    Mount {
        mount_id: u8,
    },

    UseItem {
        container: u8,
        index: u8,
        item_no: u16,
    },

    /// c2s 0x029 ITEM_MOVE (full stack, server-picked destination slot).
    MoveItem {
        quantity: u32,
        from_container: u8,
        from_slot: u8,
        to_container: u8,
        item_no: u16,
    },

    /// Open the per-item context submenu for a slot.
    OpenItemAction {
        container: u8,
        index: u8,
        item_no: u16,
    },

    /// Item submenu "Drop": opens the Yes/No confirm for the whole stack
    /// (c2s 0x028 ITEM_DUMP on Yes;
    /// vendor/server/src/map/packets/c2s/0x028_item_dump.cpp).
    DropItem {
        container: u8,
        index: u8,
        item_no: u16,
        quantity: u32,
    },

    SelectEquipmentItem {
        container: u8,
        container_index: u8,
        item_no: u16,
    },

    EquipItem {
        container: u8,
        container_index: u8,
        equip_slot: u8,
        item_no: u16,
    },

    /// Key Items category row: opens that section's item list.
    KeyItemCategory {
        section: Option<u8>,
    },

    /// Terminal Key Items row; selecting it opens the examine confirm
    /// (kuluu-next-zdd.3).
    KeyItem {
        id: u16,
    },

    /// Emote List row: dispatches the same AgentCommand::Emote as the slash
    /// command, at the current target.
    Emote {
        emote_id: u8,
    },

    /// Treasure Pool row: opens Cast Lot / Pass for this pool slot.
    TreasureSlot {
        slot: u8,
        item_no: u16,
    },
}

impl DynamicMenuAction {
    /// The item id a row acts on, for rows that carry one (item list, usable
    /// list, per-item context, equip). Lets the item window resolve icon +
    /// detail without matching each variant at every call site.
    pub fn item_no(&self) -> Option<u16> {
        match *self {
            DynamicMenuAction::UseItem { item_no, .. }
            | DynamicMenuAction::MoveItem { item_no, .. }
            | DynamicMenuAction::OpenItemAction { item_no, .. }
            | DynamicMenuAction::DropItem { item_no, .. }
            | DynamicMenuAction::EquipItem { item_no, .. }
            | DynamicMenuAction::SelectEquipmentItem { item_no, .. }
            | DynamicMenuAction::TreasureSlot { item_no, .. } => Some(item_no),
            _ => None,
        }
    }

    /// The source `(container, index)` of an item-bearing action, so per-slot
    /// state (charges, recast) resolves the exact instance rather than the
    /// first item of the same id.
    pub fn item_slot(&self) -> Option<(u8, u8)> {
        match *self {
            DynamicMenuAction::UseItem {
                container, index, ..
            }
            | DynamicMenuAction::OpenItemAction {
                container, index, ..
            }
            | DynamicMenuAction::DropItem {
                container, index, ..
            } => Some((container, index)),
            DynamicMenuAction::EquipItem {
                container,
                container_index,
                ..
            }
            | DynamicMenuAction::SelectEquipmentItem {
                container,
                container_index,
                ..
            } => Some((container, container_index)),
            _ => None,
        }
    }
}

/// One item row's label: the name, suffixed " xN" only for a real stack. Shared
/// by the inventory list and the usable-item list so partial stacks read the
/// same wherever an item appears.
pub fn item_qty_label(name: &str, quantity: u32) -> String {
    if quantity > 1 {
        format!("{name} x{quantity}")
    } else {
        name.to_string()
    }
}

/// Bullet of a seen key item.
pub const KEY_ITEM_SEEN_BULLET: &str = "\u{2022}";
/// Large orb the reference draws before a key item not yet examined.
pub const KEY_ITEM_NEW_ORB: &str = "\u{25CF}";

pub fn key_item_row_label(id: u16) -> String {
    ffxi_vocab::key_item_names::lookup(id)
        .map(str::to_string)
        .unwrap_or_else(|| format!("Key Item #{id}"))
}

#[derive(bevy::prelude::Resource, Debug, Clone, Default)]
pub struct DynamicMenu {
    pub rows: Vec<DynamicMenuRow>,
    pub(crate) root: RootMenuModel,
    pub(crate) provider: Option<MenuProjection>,
    /// The route root list a page keeps drawn under it
    /// ([`super::menu_navigation::MenuPresentation::retain_route_root`]).
    pub(crate) provider_parent: Option<MenuProjection>,
    pub(crate) provider_roots: std::collections::BTreeMap<MenuRoute, MenuProjectionKey>,
    pub(crate) provider_owners: std::collections::BTreeMap<MenuRoute, MenuProviderId>,
    /// The Key Items window plugin draws the key-item lists, so the general
    /// pane keeps the Commands column behind them.
    pub(crate) key_item_window: bool,
    /// Rows the Key Items window draws while it has room for less than its
    /// full page.
    pub(crate) key_item_rows: Option<usize>,
    /// The Config page presenter is installed, so category rows with a page
    /// open it.
    pub(crate) config_pages: bool,
    /// The Friend List owner is installed, so Communication offers its row.
    pub(crate) friend_list: bool,
    /// Entries in the Blacklist; the window owner sets it.
    pub(crate) blacklist_len: usize,
    /// The Config submenu presenter is installed, so Windows, Log and Font
    /// Colors open their submenus.
    pub(crate) config_submenus: bool,
    /// The install's name for the last Status row
    /// ([`super::status_text::StatusTextPlugin`] sets it).
    pub(crate) status_alter_ego_row: super::status_text::AlterEgoRow,
    /// The stored party invitation sound, marked on the Alarm Type list.
    pub party_alarm: u16,
    /// The mask of the open party language list, whose rows mark it.
    pub party_languages: u8,
    /// The server's seek-party bit; the solo Seek Party row reads it.
    pub(crate) party_seek: bool,
    /// The server's autogroup bit; the solo Autogroup row reads it.
    pub(crate) party_auto_party: bool,
    /// The server's request-acceptance bit; the Request row reads it.
    pub(crate) party_request: bool,
    pub(crate) party_level_synced: bool,
    /// The first drawn row of a [`super::menu_navigation::MenuVerticalPolicy::Paged`] page.
    pub paged_start: usize,
    /// Provider rows the owner marks as set, such as an active filter.
    pub set_rows: Vec<(MenuRoute, MenuPageId, MenuRowId)>,
    /// Provider rows that draw an item's icon before their label.
    pub row_icons: Vec<(MenuRoute, MenuPageId, MenuRowId, u16)>,
}

impl DynamicMenu {
    /// Sets the seek and autogroup bits the solo Party rows read.
    pub fn set_party_flags(&mut self, seek: bool, auto_party: bool) {
        self.party_seek = seek;
        self.party_auto_party = auto_party;
    }

    fn set_row_tint(&self, kind: MenuKind, row: MenuRowId) -> Option<Color> {
        let MenuKind::Provided { route, page } = kind else {
            return None;
        };
        self.set_rows
            .contains(&(route, page, row))
            .then_some(SET_ROW_TINT)
    }

    fn row_icon(&self, kind: MenuKind, row: MenuRowId) -> Option<u16> {
        let MenuKind::Provided { route, page } = kind else {
            return None;
        };
        self.row_icons
            .iter()
            .find(|&&(at_route, at_page, at_row, _)| {
                (at_route, at_page, at_row) == (route, page, row)
            })
            .map(|&(.., item)| item)
    }

    pub fn provider_projection(&self, kind: MenuKind) -> Option<&MenuProjection> {
        let MenuKind::Provided { route, page } = kind else {
            return None;
        };
        [&self.provider, &self.provider_parent]
            .into_iter()
            .flatten()
            .find(|projection| projection.key.route == route && projection.key.page == page)
    }

    /// The page a Config category row opens. `None` without the page
    /// presenter, where the row stays inert.
    pub fn config_page_for(&self, label: &str) -> Option<super::config_page::ConfigPageId> {
        self.config_pages
            .then(|| super::config_page::ConfigPageId::for_category(label))
            .flatten()
    }

    /// The level a Config category or submenu row opens: a submenu, page or
    /// list. `None` leaves the row inert.
    pub fn config_row_opens(&self, kind: MenuKind, label: &str) -> Option<MenuKind> {
        let submenu = self
            .config_submenus
            .then(|| super::config_submenu::row_opens(kind, label))
            .flatten();
        submenu.or_else(|| {
            (kind == MenuKind::ConfigCategories)
                .then(|| self.config_page_for(label))
                .flatten()
                .map(MenuKind::ConfigPage)
        })
    }

    /// Installed ownership survives an unavailable root projection.
    pub fn root_provider_route(&self, cursor: usize) -> Option<MenuRoute> {
        let label = self.root.entries().get(cursor)?;
        let route = MenuRoute::from_root_label(label)?;
        self.provider_owners.contains_key(&route).then_some(route)
    }

    pub fn root_entry_disabled_at(&self, cursor: usize) -> bool {
        let Some(label) = self.root.entries().get(cursor) else {
            return true;
        };
        if self.root.house_refusal(label).is_some() || self.root.monipulator_refusal(label) {
            return true;
        }
        if let Some(route) = self.root_provider_route(cursor) {
            return !root_projection_ready(route, self.provider_roots.get(&route));
        }
        root_entry_disabled(label)
    }
}

pub const DYNAMIC_VISIBLE_ROWS: usize = 22;
/// The reference draws a set filter and an equipped instinct in green.
pub(super) const SET_ROW_TINT: Color = Color::Srgba(bevy::color::palettes::css::LIMEGREEN);

const EQUIPMENT_ENTRIES: &[&str] = &[
    "Main", "Sub", "Ranged", "Ammo", "Head", "Body", "Hands", "Legs", "Feet", "Neck", "Waist",
    "L.Ear", "R.Ear", "L.Ring", "R.Ring", "Back",
];

const CONTROLS_ENTRIES: &[&str] = &[
    "Standard",
    "Compact 1",
    "Compact 2",
    "Reset to defaults",
    "Show current bindings",
];

pub const DEBUG_PERF: &str = "Diagnostics";
pub const DEBUG_TARGET_CYCLE: &str = "Target Cycle";
pub const DEBUG_MESH: &str = "Mesh Debug";
pub const DEBUG_NET_STATUS: &str = "Net Status";
pub const DEBUG_NOCLIP: &str = "NoClip";
/// Enhanced build only: forces the reference weapon draw/sheathe movement hold
/// back on (the gated build lifts it by default). Default off.
#[cfg(feature = "enhanced-engage-move-lock-off")]
pub const DEBUG_ENGAGE_ANIM_LOCK: &str = "Engage_anim_lock";
/// Debug auto-enter row (enternity-style): [on] = event-dialog message frames
/// advance themselves after their read time instead of parking on Enter;
/// choice frames, item lines, text-entry frames, server custom menus, and the
/// enternity blacklist (Paintbrush of Souls, Geomantic Reservoir) stay manual.
/// Off by default.
pub const DEBUG_AUTO_ENTER_CS: &str = "Auto-Enter CS";
/// Debug weather gate row: [on] = the active-weather modifier (ambient tint,
/// sun mul, lightning) and precipitation particles are applied; toggling it
/// off suppresses them for isolating scene-graphic errors. Default on.
pub const DEBUG_WEATHER: &str = "Weather";
/// Debug fog gate row: [on] = every fog layer (DAT distance fog, volumetric
/// ground haze) renders; toggling it off strips all of them. Default on.
pub const DEBUG_FOG: &str = "Fog";
/// Debug clock-gate row: [on] = the Vana clock is frozen at 18:00 (lamp
/// night-scene testing); off thaws it back to live time.
pub const DEBUG_FORCE_18: &str = "Force_18:00";
/// Debug Entity List overlay row: [on] = the scrollable live-entity dump
/// (id/name/kind/pos/status/hp/invis flags from the EntityTable) is shown.
/// Mouse wheel scrolls. Default off.
pub const DEBUG_ENTITY_LIST: &str = "Entity List";
pub const DEBUG_SOUND: &str = "Sound";
pub const DEBUG_VOLUME: &str = "Volume";
pub const DEBUG_PRINT_POS: &str = "Print POS";
pub const DEBUG_STAIR_DRAW: &str = "Draw Stair Climber";
pub const DEBUG_STAIR_STATUS: &str = "Show Stair Status";
pub const DEBUG_GRAPHICS_DEBUG: &str = "Graphics Debug";
pub const DEBUG_POSITION_LOG: &str = "Panel Pos Log";
pub const DEBUG_NAMEPLATES: &str = "Nameplate Debug";

/// Retail+ section (dev-only Debug menu): a separator row, the section label,
/// then DLSS On/Off, and Mob HP Under and Knockback in enhanced builds. DLSS
/// On/Off persists in GraphicsSettings, Mob HP Under in HudSettings and
/// Knockback in InputFeedbackSettings, all through graphics.json.
/// Camera_leash (CameraPreferences) lasts for the session only.
pub const DEBUG_RETAIL_SEPARATOR: &str = "────────────────────────────";
pub const DEBUG_RETAIL_LABEL: &str = "Retail+";
/// Makes DLSS selectable in the Graphics menu. Does NOT turn DLSS on — with
/// it off (the default) every DLSS row reads N/A even on capable machines.
pub const RETAIL_DLSS_MENU: &str = "DLSS On/Off";
/// Gates the mob/pet HP readout on nameplates (billboard bar + pct suffix;
/// default off). The row exists only with `enhanced-mob-hp-under`.
pub const RETAIL_MOB_HP_UNDER: &str = "Mob HP Under";
/// Debug dev row: [on] = the player character takes knockback displacement
/// (the reference behavior, the default); off drops the travel only — flinch,
/// facing and the movement lock still play. The row exists only with
/// `enhanced-ignore-knockback-self`.
#[cfg(feature = "enhanced-ignore-knockback-self")]
pub const RETAIL_KNOCKBACK: &str = "Knockback";
/// Retail+ camera leash row: the chase camera's focus dead zone in yalms
/// (camera_collision.rs resolve_camera). Left/Right step it by
/// CAMERA_LEASH_STEP_YALMS; 0 turns the leash off. It lasts for the
/// session.
pub const RETAIL_CAMERA_LEASH: &str = "Camera_leash";

const DEBUG_ENTRIES: &[&str] = &[
    DEBUG_PERF,
    DEBUG_TARGET_CYCLE,
    DEBUG_MESH,
    DEBUG_NET_STATUS,
    DEBUG_NOCLIP,
    #[cfg(feature = "enhanced-engage-move-lock-off")]
    DEBUG_ENGAGE_ANIM_LOCK,
    DEBUG_AUTO_ENTER_CS,
    DEBUG_WEATHER,
    DEBUG_FOG,
    DEBUG_FORCE_18,
    DEBUG_ENTITY_LIST,
    DEBUG_SOUND,
    DEBUG_VOLUME,
    DEBUG_PRINT_POS,
    DEBUG_STAIR_DRAW,
    DEBUG_STAIR_STATUS,
    DEBUG_GRAPHICS_DEBUG,
    DEBUG_POSITION_LOG,
    DEBUG_NAMEPLATES,
    DEBUG_RETAIL_SEPARATOR,
    DEBUG_RETAIL_LABEL,
    RETAIL_DLSS_MENU,
    #[cfg(feature = "enhanced-mob-hp-under")]
    RETAIL_MOB_HP_UNDER,
    #[cfg(feature = "enhanced-ignore-knockback-self")]
    RETAIL_KNOCKBACK,
    RETAIL_CAMERA_LEASH,
];

/// The settings pages whose rows are derived from `GraphicsSection` lists.
/// `None` for every other menu, which uses `static_entries`.
pub fn settings_rows(kind: MenuKind, dlss_supported: bool) -> Option<Vec<MenuRow>> {
    Some(match kind {
        MenuKind::Graphics => graphics_rows(dlss_supported),
        MenuKind::Config => config_rows(),
        MenuKind::GraphicsDlss => dlss_config_rows(),
        _ => return None,
    })
}

pub fn settings_row_at(kind: MenuKind, slot: usize, dlss_supported: bool) -> Option<MenuRow> {
    settings_rows(kind, dlss_supported)?.get(slot).copied()
}

/// The cyclable field at a cursor slot, or `None` on a header or action row.
pub fn settings_field_at(
    kind: MenuKind,
    slot: usize,
    dlss_supported: bool,
) -> Option<SettingField> {
    settings_row_at(kind, slot, dlss_supported)?.field()
}

/// Nudge a cursor off a header row in the direction it was already moving,
/// wrapping. Headers are chrome, so the cursor does not rest on one.
pub fn settle_cursor(kind: MenuKind, dlss_supported: bool, cursor: usize, down: bool) -> usize {
    let Some(rows) = settings_rows(kind, dlss_supported) else {
        return cursor;
    };
    if rows.is_empty() {
        return cursor;
    }
    let mut at = cursor.min(rows.len() - 1);
    for _ in 0..rows.len() {
        if rows[at].is_selectable() {
            return at;
        }
        at = if down {
            (at + 1) % rows.len()
        } else {
            at.checked_sub(1).unwrap_or(rows.len() - 1)
        };
    }
    cursor
}

/// Upper bound on a section page: one header per section plus its fields.
/// Callers add their own action rows.
const fn section_row_count(sections: &[GraphicsSection]) -> usize {
    let mut total = 0;
    let mut i = 0;
    while i < sections.len() {
        total += sections[i].fields.len() + 1;
        i += 1;
    }
    total
}

const MAX_ENTRY_COUNT: usize = {
    let r = ROOT_ENTRIES.len();
    let c = section_row_count(CONFIG_SECTIONS) + 1;
    let g = section_row_count(GRAPHICS_SECTIONS) + 2;
    let e = EQUIPMENT_ENTRIES.len();
    let s = super::status_panel::STATUS_ENTRIES.len();

    let gd = section_row_count(DLSS_CONFIG_SECTIONS) + 1;

    let d = DYNAMIC_VISIBLE_ROWS;
    let rc = if r >= c { r } else { c };
    let rcg = if rc >= g { rc } else { g };
    let rcgd = if rcg >= gd { rcg } else { gd };
    let rcge = if rcgd >= e { rcgd } else { e };
    let rcges = if rcge >= s { rcge } else { s };
    if rcges >= d {
        rcges
    } else {
        d
    }
};

pub const EQUIPMENT_STORAGE_IDS: [u8; 9] = [0, 8, 10, 11, 12, 13, 14, 15, 16];
pub const EQUIPMENT_STORAGE_LABELS: [&str; 9] = [
    "Inventory",
    "Mog Wardrobe",
    "Mog Wardrobe 2",
    "Mog Wardrobe 3",
    "Mog Wardrobe 4",
    "Mog Wardrobe 5",
    "Mog Wardrobe 6",
    "Mog Wardrobe 7",
    "Mog Wardrobe 8",
];

pub fn is_dynamic(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::Magic
            | MenuKind::Abilities
            | MenuKind::Items
            | MenuKind::KeyItemCategories
            | MenuKind::KeyItems { .. }
            | MenuKind::UsableItems
            | MenuKind::TreasurePool
            | MenuKind::ItemAction { .. }
            | MenuKind::EquipSlot(_)
            | MenuKind::EquipInventory
            | MenuKind::EmoteList
    )
}

pub fn entry_count(kind: MenuKind, dynamic: &DynamicMenu, dlss_supported: bool) -> usize {
    if matches!(kind, MenuKind::Provided { .. }) {
        dynamic
            .provider_projection(kind)
            .map_or(0, |projection| projection.rows.len())
    } else if kind == MenuKind::Blacklist {
        dynamic.blacklist_len
    } else if kind == MenuKind::Root {
        dynamic.root.entries().len()
    } else if kind.is_equipment_items() {
        dynamic.rows.len() + 1
    } else if is_dynamic(kind) {
        dynamic.rows.len().max(1)
    } else {
        entries_for(kind, dlss_supported, dynamic).len()
    }
}

/// Visible row count for page navigation in each vertical list.
pub fn list_page_rows(kind: MenuKind) -> usize {
    match kind {
        MenuKind::Items
        | MenuKind::UsableItems
        | MenuKind::TreasurePool
        | MenuKind::EquipSlot(_)
        | MenuKind::EquipInventory => crate::hud::list_view::LIST_ROWS,
        _ => DYNAMIC_VISIBLE_ROWS,
    }
}

impl DynamicMenu {
    /// [`list_page_rows`], or the drawn page of a list its window cut short.
    pub fn page_rows(&self, kind: MenuKind) -> usize {
        match kind {
            MenuKind::KeyItemCategories | MenuKind::KeyItems { .. } => {
                self.key_item_rows.unwrap_or_else(|| list_page_rows(kind))
            }
            _ => list_page_rows(kind),
        }
    }
}

/// New cursor after a Left/Right page press: jump `rows` toward `forward`
/// (Right/Down = true), clamped to the list — the reference pages with no wrap (unverified lead), unlike
/// Up/Down which wrap one row at a time.
pub fn page_cursor(cursor: usize, entry_count: usize, rows: usize, forward: bool) -> usize {
    if forward {
        (cursor + rows).min(entry_count.saturating_sub(1))
    } else {
        cursor.saturating_sub(rows)
    }
}

/// The label at a cursor slot. Dynamic menus read the live row; every other
/// menu reads `static_entries`, which is empty for the section-derived pages
/// (Config/Graphics/GraphicsDlss) — callers that need those rows use
/// `entries_for`, which resolves them through `settings_rows`.
pub fn entry_label(kind: MenuKind, idx: usize, dynamic: &DynamicMenu) -> &str {
    if matches!(kind, MenuKind::Provided { .. }) {
        return dynamic
            .provider_projection(kind)
            .and_then(|projection| projection.rows.get(idx))
            .map_or("", |row| row.label.as_str());
    }
    if kind == MenuKind::ConfigCategories {
        return dynamic
            .root
            .config_entries()
            .get(idx)
            .copied()
            .unwrap_or("<unknown>");
    }
    if kind == MenuKind::Root {
        return dynamic
            .root
            .entries()
            .get(idx)
            .copied()
            .unwrap_or("<unknown>");
    }
    if kind == MenuKind::Status {
        return status_label(idx, dynamic).unwrap_or("<unknown>");
    }
    if kind == MenuKind::Communication && dynamic.friend_list {
        return COMMUNICATION_WITH_FRIENDS
            .get(idx)
            .copied()
            .unwrap_or("<unknown>");
    }
    let idx = if kind.is_equipment_items() {
        let Some(idx) = idx.checked_sub(1) else {
            return "Storage Options";
        };
        idx
    } else {
        idx
    };
    if let MenuKind::Party(role) = kind {
        return role.row(idx).map_or("<unknown>", |_| {
            role.label(
                idx,
                dynamic.party_seek,
                dynamic.party_auto_party,
                dynamic.party_request,
                dynamic.party_level_synced,
            )
        });
    }
    if is_dynamic(kind) {
        if dynamic.rows.is_empty() {
            return empty_dynamic_hint(kind);
        }
        return dynamic
            .rows
            .get(idx)
            .map(|r| r.label.as_str())
            .unwrap_or("<unknown>");
    }
    static_entries(kind)
        .get(idx)
        .copied()
        .unwrap_or("<unknown>")
}

pub fn entry_action(
    kind: MenuKind,
    idx: usize,
    dynamic: &DynamicMenu,
) -> Option<DynamicMenuAction> {
    if !is_dynamic(kind) {
        return None;
    }
    let idx = if kind.is_equipment_items() {
        idx.checked_sub(1)?
    } else {
        idx
    };
    dynamic.rows.get(idx).map(|r| r.action)
}

/// Remaining recast (seconds) for a menu action, or `None` if ready. `now` must
/// be [`kuluu_snapshot::recast_now_unix`] — the clock the 0x119 ABIL_RECAST
/// expiries are stamped with. The single
/// source of truth for both greying a menu row and blocking its confirm. Spells
/// have no snapshot recast field yet (LSB never sends magic recasts), so only
/// job/pet abilities resolve here.
pub fn action_recast_remaining(
    ability_recasts: &[(u16, u32)],
    action: &DynamicMenuAction,
    now: u32,
) -> Option<u32> {
    let ability_id = match action {
        DynamicMenuAction::JobAbility { ability_id }
        | DynamicMenuAction::PetAbility { ability_id } => *ability_id,
        _ => return None,
    };
    let recast_id = ffxi_vocab::recast::ability_recast_id(ability_id)?;
    let expiry = ability_recasts
        .iter()
        .find(|(rid, _)| *rid == recast_id)
        .map(|(_, e)| *e)?;
    let remaining = expiry.saturating_sub(now);
    (remaining > 0).then_some(remaining)
}

fn empty_dynamic_hint(kind: MenuKind) -> &'static str {
    match kind {
        MenuKind::Magic => "(no spells learned yet)",
        MenuKind::Abilities => "(no abilities available — wrong job?)",
        MenuKind::Items => "(bag empty)",
        MenuKind::KeyItems { .. } => KEY_ITEMS_EMPTY,
        MenuKind::UsableItems => "(no usable items)",
        MenuKind::TreasurePool => "(no treasure)",
        MenuKind::ItemAction { .. } => "(item no longer in this bag)",
        MenuKind::EquipSlot(_) => "(no equippable items for this slot)",
        MenuKind::EquipInventory => "(no equipment in this storage)",
        MenuKind::EmoteList => "(emote table unavailable)",
        _ => "(empty)",
    }
}

/// Every row label of a page, whichever model backs it.
pub fn entries_for(
    kind: MenuKind,
    dlss_supported: bool,
    dynamic: &DynamicMenu,
) -> Vec<&'static str> {
    if kind == MenuKind::ConfigCategories {
        return dynamic.root.config_entries().to_vec();
    }
    if kind == MenuKind::Root {
        return dynamic.root.entries().to_vec();
    }
    if kind == MenuKind::Communication && dynamic.friend_list {
        return COMMUNICATION_WITH_FRIENDS.to_vec();
    }
    if kind == MenuKind::Status {
        return (0..super::status_panel::STATUS_ENTRIES.len())
            .filter_map(|idx| status_label(idx, dynamic))
            .collect();
    }
    if let MenuKind::Party(role) = kind {
        return (0..role.rows().len())
            .map(|idx| {
                role.label(
                    idx,
                    dynamic.party_seek,
                    dynamic.party_auto_party,
                    dynamic.party_request,
                    dynamic.party_level_synced,
                )
            })
            .collect();
    }
    match settings_rows(kind, dlss_supported) {
        Some(rows) => rows.iter().map(|r| r.label()).collect(),
        None => static_entries(kind).to_vec(),
    }
}

/// A Status row's label; the last row takes the install's name.
fn status_label(idx: usize, dynamic: &DynamicMenu) -> Option<&'static str> {
    use super::status_panel::{StatusEntryKind, STATUS_ENTRIES};
    STATUS_ENTRIES.get(idx).map(|entry| match entry.kind {
        StatusEntryKind::AlterEgoPoints => dynamic.status_alter_ego_row.label(),
        _ => entry.label,
    })
}

fn static_entries(kind: MenuKind) -> &'static [&'static str] {
    match kind {
        MenuKind::Provided { .. } => &[],
        MenuKind::Root => ROOT_ENTRIES,
        MenuKind::Config => &[],
        // The page's own cursor model owns its rows (hud::config_page).
        MenuKind::ConfigPage(_) => &[],
        MenuKind::ConfigSubmenu(id) => id.labels(),
        // The list's own window draws its rows (hud::config_submenu).
        MenuKind::ConfigList(_) => &[],
        MenuKind::Controls => CONTROLS_ENTRIES,
        MenuKind::Debug => DEBUG_ENTRIES,
        MenuKind::Graphics => &[],

        MenuKind::Magic => &[],
        MenuKind::Abilities => &[],
        MenuKind::Items => &[],
        MenuKind::KeyItemCategories | MenuKind::KeyItems { .. } => &[],
        MenuKind::UsableItems => &[],
        MenuKind::TreasurePool => &[],
        MenuKind::TreasureAction { .. } => TREASURE_ACTION_ENTRIES,

        MenuKind::Equipment => EQUIPMENT_ENTRIES,

        // `status_label` resolves the rows; the last one depends on the install.
        MenuKind::Status => &[],

        MenuKind::ItemAction { .. } => &[],
        MenuKind::ItemDropConfirm { .. } | MenuKind::ItemDropQuestion { .. } => {
            DROP_CONFIRM_ENTRIES
        }
        MenuKind::ItemRetrieve { .. } => &[],
        MenuKind::KeyItemExamine { .. } => DROP_CONFIRM_ENTRIES,
        MenuKind::SessionExitConfirm { .. } => DROP_CONFIRM_ENTRIES,
        // Rendered from `key_item_detail_lines`; the pane has no cursor rows.
        MenuKind::KeyItemDetail { .. } => &[],
        MenuKind::EquipSlot(_) | MenuKind::EquipInventory => &["(loading equippable items…)"],
        MenuKind::EquipmentStorage => &EQUIPMENT_STORAGE_LABELS,
        MenuKind::EquipmentChoice => &super::automaton_equipment::CHOICE_ROWS,
        // Drawn by `hud::automaton_equipment`.
        MenuKind::Automaton | MenuKind::MazeTabula => &[],
        // Drawn by `hud::blue_spell_editor`.
        MenuKind::BlueSpells => &[],

        MenuKind::Communication => COMMUNICATION_ENTRIES,
        MenuKind::Blacklist => &[],
        MenuKind::BlacklistOptions => &[super::blacklist::DELETE_LABEL],
        MenuKind::FriendList => super::friend_list::FRIEND_LIST_ENTRIES,
        MenuKind::FriendView(super::friend_list::FriendView::OnlineStat) => {
            &["Online", "Away", "Invisible"]
        }
        MenuKind::FriendView(_) => &[],
        MenuKind::Party(role) => role.labels(),
        MenuKind::PartyDistribution => &super::party_menu::DISTRIBUTION_LABELS,
        MenuKind::PartyAlliance => &super::party_menu::ALLIANCE_LABELS,
        MenuKind::PartyInvitation => &super::party_menu::INVITATION_LABELS,
        MenuKind::PartyAlarmType => &super::party_menu::ALARM_TYPE_LABELS,
        MenuKind::PartyLanguages => &super::party_menu::LANGUAGE_LABELS,
        MenuKind::Search => SEARCH_ENTRIES,
        MenuKind::ConfigCategories => CONFIG_CATEGORY_ENTRIES,
        // One blank per row: the currency panel draws the install's labels.
        MenuKind::Currencies { page } => {
            &CURRENCY_ROW_SLOTS[..super::currencies::currency_rows(page).len()]
        }
        MenuKind::Macros
        | MenuKind::MacroBooks { .. }
        | MenuKind::MacroBookOptions { .. }
        | MenuKind::EquipSets { .. }
        | MenuKind::EquipSetOptions { .. } => super::macro_menu::macro_entries(kind).unwrap_or(&[]),
        // Drawn by `hud::macro_editor`; the keys move a 2x10 grid.
        MenuKind::MacroEditor { .. } | MenuKind::MacroEdit { .. } => &[],
        // Drawn by `hud::equip_set`; its owner moves the grid and piece list.
        MenuKind::EquipSetEdit { .. }
        | MenuKind::EquipSetPiece { .. }
        | MenuKind::EquipSetStorage { .. } => &[],
        MenuKind::EquipSetConfirm { .. }
        | MenuKind::MacroBookConfirm { .. }
        | MenuKind::MacroSetConfirm { .. } => DROP_CONFIRM_ENTRIES,
        MenuKind::EmoteList => &[],
        MenuKind::GraphicsDlss => &[],
        // The Map screen renders its own bespoke panes; it has no generic list.
        MenuKind::Map => &[],
    }
}

/// The mark of an enabled party language. The reference draws a green '!' there
/// (docs/party-submenu-observations-implement-084c-w13-20261223.json `languages.behaviour`).
const PARTY_LANGUAGE_MARK: Color = Color::Srgba(bevy::color::palettes::css::LIME);

const CURRENCY_ROW_SLOTS: [&str; 128] = [""; 128];

pub fn menu_title(kind: MenuKind) -> &'static str {
    match kind {
        MenuKind::Provided { route, .. } => route.root_label(),
        MenuKind::Root => "Commands",
        MenuKind::Config => "Config",
        MenuKind::ConfigPage(page) => page.page().category,
        MenuKind::ConfigSubmenu(_) => "Config",
        MenuKind::ConfigList(list) => list.title(),
        MenuKind::Controls => "Controls",
        MenuKind::Debug => "Debug",
        MenuKind::Graphics => "Graphics",
        MenuKind::Equipment | MenuKind::EquipmentChoice | MenuKind::Automaton => "Equipment",
        MenuKind::MazeTabula => crate::hud::maze_monger::LIST_TITLE,
        MenuKind::Magic => "Magic",
        MenuKind::BlueSpells => "Blue Magic",
        MenuKind::Abilities => "Abilities",
        MenuKind::Items | MenuKind::ItemRetrieve { .. } => "Items",
        MenuKind::KeyItemCategories | MenuKind::KeyItems { .. } => "Key Items",
        MenuKind::UsableItems => "Items",
        MenuKind::TreasurePool | MenuKind::TreasureAction { .. } => TREASURE_POOL_TITLE,
        MenuKind::ItemAction { .. } => "Item",
        MenuKind::ItemDropConfirm { .. }
        | MenuKind::ItemDropQuestion { .. }
        | MenuKind::SessionExitConfirm { .. } => "Commands",
        MenuKind::KeyItemExamine { .. } | MenuKind::KeyItemDetail { .. } => "Key Items",
        MenuKind::Status => "Status",
        MenuKind::EquipSlot(_) => "Equip",
        MenuKind::EquipInventory => "Equipment",
        MenuKind::EquipmentStorage => "Equipment",
        MenuKind::Communication => "Communication",
        MenuKind::Blacklist | MenuKind::BlacklistOptions => "Blacklist",
        MenuKind::FriendList => "Friend List",
        MenuKind::FriendView(_) => "Friend List",
        // The list frame reads "Party" for every role; the help bar has the role title.
        MenuKind::Party(_)
        | MenuKind::PartyDistribution
        | MenuKind::PartyAlliance
        | MenuKind::PartyAlarmType
        | MenuKind::PartyLanguages => "Party",
        MenuKind::PartyInvitation => super::party_menu::INVITATION_TITLE,
        MenuKind::Search => "Search",
        MenuKind::ConfigCategories => "Config",
        MenuKind::Currencies { .. } => "Currencies",
        MenuKind::Macros
        | MenuKind::MacroBooks { .. }
        | MenuKind::MacroBookOptions { .. }
        | MenuKind::EquipSets { .. }
        | MenuKind::EquipSetOptions { .. } => {
            super::macro_menu::macro_title(kind).unwrap_or("Macro")
        }
        MenuKind::MacroEditor { .. } | MenuKind::MacroEdit { .. } => "Macro",
        MenuKind::EquipSetEdit { .. } => "Equipment",
        MenuKind::EquipSetPiece { .. } | MenuKind::EquipSetStorage { .. } => "Storage Options",
        MenuKind::EquipSetConfirm { .. }
        | MenuKind::MacroBookConfirm { .. }
        | MenuKind::MacroSetConfirm { .. } => "Options",
        MenuKind::EmoteList => "Emote List",
        MenuKind::GraphicsDlss => "DLSS Config",
        MenuKind::Map => "Map",
    }
}

/// The submenu a Root category drills into, and thus the level the right pane
/// previews while that category is highlighted at Root. Single source for the
/// Root → submenu mapping: `text_input::resolve_menu_entry` drills through this
/// so the client dispatch and the preview can't disagree (guarded by a test in
/// the client). `None` = a Root entry with no browsable submenu (Party/Search/
/// Macros fire commands or aren't built; Current Time/Log Out/Shut Down act
/// directly), so the right pane shows no preview.
pub fn root_child_kind(label: &str) -> Option<MenuKind> {
    Some(match label {
        "Magic" => MenuKind::Magic,
        "Abilities" => MenuKind::Abilities,
        "Items" => MenuKind::Items,
        "Key Items" => MenuKind::KeyItemCategories,
        "Equipment" => MenuKind::Equipment,
        "Status" => MenuKind::Status,
        // The role is a placeholder here; the open path sets the current one.
        "Party" => MenuKind::Party(Default::default()),
        "Search" => MenuKind::Search,
        "Macros" => MenuKind::Macros,
        ROOT_COMMUNICATION => MenuKind::Communication,
        "Graphics" => MenuKind::Graphics,
        "Config" => MenuKind::ConfigCategories,
        "Debug" => MenuKind::Debug,
        _ => return None,
    })
}

/// Kinds that render their own framed multi-panel screen (item_screen /
/// equipment_screen) instead of the generic two-pane list, so the generic pane
/// is suppressed and its pane-toggle does not apply while one is on top.
pub fn renders_bespoke_screen(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::Equipment
            | MenuKind::Automaton
            | MenuKind::MazeTabula
            | MenuKind::EquipSlot(_)
            | MenuKind::EquipInventory
            | MenuKind::Items
            | MenuKind::ItemRetrieve { .. }
            | MenuKind::UsableItems
            | MenuKind::TreasurePool
            | MenuKind::Map
            | MenuKind::Currencies { .. }
            | MenuKind::FriendView(_)
            | MenuKind::Blacklist
            | MenuKind::BlacklistOptions
            | MenuKind::ConfigPage(_)
            | MenuKind::ConfigList(_)
            | MenuKind::MacroEditor { .. }
            | MenuKind::MacroEdit { .. }
            | MenuKind::EquipSetEdit { .. }
            | MenuKind::EquipSetPiece { .. }
            | MenuKind::EquipSetStorage { .. }
    )
}

pub(crate) fn generic_menu_suppressed(kind: MenuKind, dynamic: &DynamicMenu) -> bool {
    renders_bespoke_screen(kind)
        // `treasure_window` hangs the Cast Lot / Pass rows beside the pool row.
        || matches!(kind, MenuKind::TreasureAction { .. })
        // The Yes/No window answers the row; the root column stays drawn.
        || matches!(kind, MenuKind::SessionExitConfirm { .. })
        // `hud::item_drop_confirm` hangs Yes/No under the Item submenu.
        || matches!(kind, MenuKind::ItemDropConfirm { .. })
        // The Yes | No window asks the further questions.
        || matches!(kind, MenuKind::ItemDropQuestion { .. })
        // `hud::equip_set` hangs Options and the questions beside the set list.
        || matches!(
            kind,
            MenuKind::EquipSetOptions { .. }
                | MenuKind::EquipSetConfirm { .. }
                | MenuKind::MacroBookOptions { .. }
                | MenuKind::MacroBookConfirm { .. }
                | MenuKind::MacroSetConfirm { .. }
        )
        || (dynamic.key_item_window && super::key_item_window::is_key_item_view(kind))
        || dynamic
            .provider_projection(kind)
            .is_some_and(|projection| projection.presentation.surface == MenuSurface::FeatureOwned)
}

#[derive(Component)]
pub struct MainMenu;

#[derive(Component)]
pub struct MainMenuTitle;

/// The title row of the general menu pane.
#[derive(Component)]
pub struct MainMenuTitleRow;

/// The page arrows beside the general menu pane, shown for the two-page Root.
#[derive(Component)]
pub(super) struct MainMenuPageArrows;

#[derive(Component)]
pub struct MainMenuRow {
    pub slot: usize,
}

/// The general menu pane's rows, where an Options window hangs beside its
/// list row. Other lists mark their rows [`MainMenuRow`] too and stay spawned
/// while hidden, so a slot alone does not name the row.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct MainPaneRows<'w, 's> {
    rows: Query<'w, 's, (Entity, &'static MainMenuRow, &'static ChildOf)>,
    panes: Query<'w, 's, (), With<MainMenuPane>>,
}

impl MainPaneRows<'_, '_> {
    pub(crate) fn at(&self, slot: usize) -> Option<Entity> {
        self.rows
            .iter()
            .find(|(_, row, parent)| row.slot == slot && self.panes.contains(parent.parent()))
            .map(|(entity, ..)| entity)
    }
}

#[derive(Message, Debug, Clone, Copy)]
pub struct MenuRowActivated {
    pub slot: usize,
    pub provider: Option<MenuRowSelection>,
}

/// Retains the identity drawn for a row until the next presentation update.
#[derive(Component, Default)]
pub struct ProviderMenuRow {
    pub slot: usize,
    pub selection: Option<MenuRowSelection>,
}

/// The least width of a plain text list, such as the Magic List.
pub const MENU_PANE_WIDTH: f32 = 220.0;

/// The least width of a settings list. Its rows are `label:<16>[value]`
/// pairs, and the pane must not change width when a value does.
pub const GRAPHICS_PANE_WIDTH: f32 = 320.0;

/// The least pane width of a menu kind. A longer label widens the pane.
fn pane_width_for(kind: MenuKind) -> f32 {
    match kind {
        // The reference draws this list about half the Party menu's width
        // (docs/party-submenu-observations-implement-084c-w13-20261223.json
        // `alarm_type`).
        MenuKind::PartyAlarmType => style::space::PANEL_WIDTH.times(0.5).pt(),
        MenuKind::Config | MenuKind::Graphics | MenuKind::GraphicsDlss => GRAPHICS_PANE_WIDTH,
        // Retail pre-wraps key-item descriptions at about 32 columns and the
        // examine prompt carries the full in-text name.
        // The retail wrap width is unverified.
        MenuKind::KeyItemCategories
        | MenuKind::KeyItems { .. }
        | MenuKind::KeyItemExamine { .. }
        | MenuKind::KeyItemDetail { .. } => GRAPHICS_PANE_WIDTH,
        // Every other pill list is a side menu as wide as the Commands column.
        kind if menu_kind_draws_pill(&kind) => style::space::PANEL_WIDTH.pt(),
        _ => MENU_PANE_WIDTH,
    }
}

/// The framed pane of the general menu. Its [`MenuList`] holds the rows
/// `update_main_menu` wants drawn.
#[derive(Component)]
pub struct MainMenuPane;

/// A full-screen page under the command menu's layer. While one is up, the
/// command pane is not drawn and keeps its place in the layout.
#[derive(Component)]
pub(super) struct CoversCommandMenu;

pub(super) fn hide_pane_under_pages(
    pages: Query<(), With<CoversCommandMenu>>,
    mut panes: Query<&mut Visibility, With<MainMenuPane>>,
) {
    let want = if pages.is_empty() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut panes {
        visibility.set_if_neq(want);
    }
}

/// A command pane under the cover system, for a page presenter's tests.
#[cfg(test)]
pub(super) fn probe_covered_pane(app: &mut App) -> Entity {
    app.add_systems(PostUpdate, hide_pane_under_pages);
    app.world_mut()
        .spawn((MainMenuPane, Visibility::default()))
        .id()
}

/// Draws the command menu and turns pointer input on its rows into
/// [`MenuRowActivated`].
///
/// The menu model, its row refresh and the [`MenuStack`] writers stay with
/// the HUD's shared state and the input owner, so omitting this plugin
/// leaves keyboard navigation and the help bar working without a pane.
pub struct MainMenuPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl MainMenuPresentationPlugin {
    /// `schedule` spawns the pane; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for MainMenuPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.add_systems(self.spawn_schedule, spawn_main_menu)
            .add_systems(
                Update,
                (
                    hide_pane_under_pages,
                    update_main_menu
                        .after(refresh_dynamic_menu_rows)
                        .before(menu_list::MenuListSet)
                        .before(crate::hud::chrome::apply_panel_chrome),
                    order_command_pane.after(refresh_dynamic_menu_rows),
                    menu_mouse_hover_system
                        .in_set(super::menu_navigation::MenuNavigationSet::Pointer),
                    menu_mouse_click_system
                        .in_set(super::menu_navigation::MenuNavigationSet::Pointer),
                ),
            );
    }
}

/// The command pane's place in the HUD draw order. A Macro Palette book or set
/// list covers the party box; every other command list stays under it.
fn pane_layer(kind: MenuKind) -> (GlobalZIndex, ZIndex) {
    match kind {
        MenuKind::MacroBooks { .. } | MenuKind::EquipSets { .. } => style::macro_list_layer(),
        _ => style::command_menu_layer(),
    }
}

fn order_command_pane(
    mode: Res<InputMode>,
    dynamic: Res<DynamicMenu>,
    mut menus: Query<&mut ZIndex, With<MainMenu>>,
) {
    let InputMode::Menu(stack) = mode.menu_presentation() else {
        return;
    };
    let Some(view) = rendered_generic_view(stack, &dynamic) else {
        return;
    };
    let (_, want) = pane_layer(view.kind);
    for mut layer in &mut menus {
        layer.set_if_neq(want);
    }
}

pub fn spawn_main_menu(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            MainMenu,
            crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::RightMenus),
            style::command_menu_layer(),
            Node {
                display: Display::None,
                ..default()
            },
        ))
        .with_children(spawn_pane_column);
}

fn spawn_pane_column(parent: &mut ChildSpawnerCommands) {
    let (list, mut node, fill, border) = menu_list::frame();
    // The menu root shows and hides the pane.
    node.display = Display::Flex;
    menu_list::place_titled_pane(&mut node);
    parent
        .spawn((MainMenuPane, list, node, fill, border))
        .with_children(|pane| {
            let title_row = crate::hud::chrome::spawn_title_row(pane, |row| {
                style::spawn_title(row, MainMenuTitle, "");
            });
            pane.commands().entity(title_row).insert(MainMenuTitleRow);
            let arrows = menu_list::spawn_side_page_arrows(pane);
            pane.commands()
                .entity(arrows)
                .insert((MainMenuPageArrows, Visibility::Hidden));
            menu_list::spawn_slots(pane, MAX_ENTRY_COUNT, |row, slot| {
                row.insert((
                    MainMenuRow { slot },
                    ProviderMenuRow {
                        slot,
                        selection: None,
                    },
                ));
            });
        });
}

/// Whether the character's current main job and level can equip `info`.
/// Missing job or level data leaves the item allowed.
pub fn equipment_job_fits(
    snap: &kuluu_snapshot::SceneSnapshot,
    info: &ffxi_vocab::equip_info::EquipInfo,
) -> bool {
    let (main_job, main_lv) = kuluu_render_core::snapshot::self_jobs(snap)
        .map(|jobs| (jobs.main, jobs.main_level))
        .unwrap_or((0, 0));
    (main_job == 0 || ffxi_vocab::equip_info::fits_job(info, main_job))
        && (main_lv == 0 || info.level <= main_lv)
}

/// Whether the race bit of the player's look is in the item's race mask. A race
/// not yet known refuses nothing.
pub fn equipment_race_fits(snap: &kuluu_snapshot::SceneSnapshot, races_mask: u16) -> bool {
    crate::hud::auction::self_race(snap).is_none_or(|race| {
        1u16.checked_shl(u32::from(race))
            .is_some_and(|bit| races_mask & bit != 0)
    })
}

/// Whether the Equipment lists draw the item bright and let a confirm choose it. A worn item is
/// always open. Another needs a fitting job, level, race and superior level, and no locked slot
/// among its slots (docs/charts/ui-menus-equipment-window.md, "Rows that are open"). `needs` is
/// the item's record in the install. A value not yet known refuses nothing.
pub fn equipment_item_open(
    snap: &kuluu_snapshot::SceneSnapshot,
    reference: kuluu_snapshot::EquippedRef,
    item_no: u16,
    needs: Option<super::item_name_tone::EquipNeeds>,
) -> bool {
    snap.equipped_refs.contains(&Some(reference))
        || (ffxi_vocab::equip_info::lookup(item_no).is_none_or(|info| {
            equipment_job_fits(snap, &info) && info.slot_mask & snap.equip_lock_slots == 0
        }) && needs.is_none_or(|needs| {
            equipment_race_fits(snap, needs.races_mask)
                && snap
                    .stats
                    .is_none_or(|stats| needs.superior_level <= stats.su_level)
        }))
}

/// Build the shared Equipment membership, exact-instance actions, and display order.
/// With a slot, the rows keep every item that fits the slot, including items the
/// job cannot equip or the race cannot wear; callers read `equipment_item_open` to dim those
/// rows.
pub fn equipment_item_rows(
    snap: &kuluu_snapshot::SceneSnapshot,
    container: u8,
    equip_slot: Option<u8>,
    order: Option<&super::equipment_screen::EquipmentItemOrder>,
) -> Vec<DynamicMenuRow> {
    let mut rows: Vec<DynamicMenuRow> = snap
        .container(container)
        .map(|bag| bag.items.as_slice())
        .unwrap_or_default()
        .iter()
        .filter_map(|slot| {
            let info = ffxi_vocab::equip_info::lookup(slot.item_no)?;
            if let Some(equip_slot) = equip_slot {
                if !ffxi_vocab::equip_info::fits_slot(&info, equip_slot) {
                    return None;
                }
            }
            let name = ffxi_vocab::item_names::lookup(slot.item_no)?;
            let label = if info.level > 0 {
                format!("{name} (Lv{})", info.level)
            } else {
                name.to_string()
            };
            Some(DynamicMenuRow {
                label,
                action: match equip_slot {
                    Some(equip_slot) => DynamicMenuAction::EquipItem {
                        container: slot.container,
                        container_index: slot.index,
                        equip_slot,
                        item_no: slot.item_no,
                    },
                    None => DynamicMenuAction::SelectEquipmentItem {
                        container: slot.container,
                        container_index: slot.index,
                        item_no: slot.item_no,
                    },
                },
            })
        })
        .collect();
    order
        .unwrap_or(&super::equipment_screen::EquipmentItemOrder::default())
        .sort(&mut rows);
    rows
}

pub fn refresh_dynamic_menu_rows(
    mut mode: ResMut<InputMode>,
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    sort: Res<crate::hud::item_detail::SortOptions>,
    active_bag: Res<crate::hud::item_screen::ItemScreenContainer>,
    key_item_texts: Option<Res<super::key_item_detail::KeyItemDescriptions>>,
    equipment_order: Option<Res<super::equipment_screen::EquipmentItemOrder>>,
    emote_list: Option<Res<super::emote_list::EmoteListState>>,
    action_names: Option<Res<super::action_names::ActionNames>>,
    mut dynamic: ResMut<DynamicMenu>,
) {
    // The Emote List keeps its rows while its pick is open.
    let presented = super::emote_list::shown_stack(&mode).map(|_| MenuKind::EmoteList);
    let active_kind = presented.or_else(|| match mode.menu_presentation() {
        InputMode::Menu(stack) => stack.current().and_then(|level| {
            if level.kind == MenuKind::EquipmentStorage {
                stack
                    .levels
                    .iter()
                    .rev()
                    .find_map(|level| level.kind.is_equipment_items().then_some(level.kind))
            } else {
                // The Item submenu retained under the drop confirm keeps its rows.
                Some(retained_item_action(stack).map_or(level.kind, |view| view.kind))
            }
        }),
        _ => None,
    });

    let Some(kind) = active_kind.filter(|k| is_dynamic(*k)) else {
        if !dynamic.rows.is_empty() {
            dynamic.rows.clear();
        }
        return;
    };
    let snap = &scene.snapshot;
    let built_in = super::action_names::ActionNames::default();
    let names = action_names.as_deref().unwrap_or(&built_in);
    let rows: Vec<DynamicMenuRow> = match kind {
        MenuKind::Magic => snap
            .spells_known
            .iter()
            .filter_map(|&id| {
                names.spell(id).map(|name| DynamicMenuRow {
                    label: name.to_string(),
                    action: DynamicMenuAction::CastSpell { spell_id: id },
                })
            })
            .collect(),
        MenuKind::Abilities => {
            let mut out: Vec<DynamicMenuRow> = Vec::with_capacity(
                snap.job_abilities_known.len()
                    + snap.weaponskills_known.len()
                    + snap.pet_abilities_known.len(),
            );
            out.extend(snap.job_abilities_known.iter().filter_map(|&id| {
                names.ability(id).map(|name| DynamicMenuRow {
                    label: name.to_string(),
                    action: DynamicMenuAction::JobAbility { ability_id: id },
                })
            }));
            out.extend(snap.weaponskills_known.iter().filter_map(|&id| {
                names.weapon_skill(id).map(|name| DynamicMenuRow {
                    label: format!("{name} (WS)"),
                    action: DynamicMenuAction::Weaponskill { skill_id: id },
                })
            }));
            out.extend(snap.pet_abilities_known.iter().filter_map(|&id| {
                names.ability(id).map(|name| DynamicMenuRow {
                    label: format!("{name} (Pet)"),
                    action: DynamicMenuAction::PetAbility { ability_id: id },
                })
            }));
            out
        }
        MenuKind::Items => items_window_rows(snap, active_bag.0, &sort.order),
        MenuKind::KeyItemCategories => key_item_category_rows(key_item_texts.as_deref()),
        MenuKind::KeyItems { section } => key_item_rows(snap, key_item_texts.as_deref(), section),
        MenuKind::EmoteList => emote_list
            .as_deref()
            .map_or_else(Vec::new, |emotes| emote_rows(snap, emotes)),
        MenuKind::UsableItems => usable_item_rows(snap),
        MenuKind::TreasurePool => treasure_pool_rows(snap),
        MenuKind::ItemAction {
            container,
            index,
            item_no,
        } => item_action_rows(snap, container, index, item_no),
        MenuKind::EquipSlot(_) | MenuKind::EquipInventory => {
            let container = match &*mode {
                InputMode::Menu(stack) => stack.equipment_container,
                _ => 0,
            };
            let slot = match kind {
                MenuKind::EquipSlot(slot) => Some(slot),
                _ => None,
            };
            equipment_item_rows(snap, container, slot, equipment_order.as_deref())
        }
        _ => Vec::new(),
    };

    let mut rows = rows;
    if !kind.is_equipment_items() {
        order_dynamic_rows(kind, &mut rows);
    }
    if kind.is_equipment_items() {
        let changed = if let InputMode::Menu(stack) = mode.bypass_change_detection() {
            stack.reconcile_equipment_items(rows.len() + 1)
        } else {
            false
        };
        if changed {
            mode.set_changed();
        }
    }
    if rows != dynamic.rows {
        dynamic.rows = rows;
    }
}

/// One row per slot of `container`, labelled with the bare item name (the item
/// window draws the stack count as an icon badge). Inventory rows follow the
/// stored display `order` (slot indices, see `SortOptions::order`); other bags
/// and an empty order keep the raw slot order.
pub fn inventory_rows(
    snap: &kuluu_snapshot::SceneSnapshot,
    container: u8,
    order: &[u8],
) -> Vec<DynamicMenuRow> {
    let mut rows: Vec<DynamicMenuRow> = snap
        .container(container)
        .map(|c| c.items.as_slice())
        .unwrap_or(&[])
        .iter()
        // The reference lists no gil row.
        .filter(|slot| slot.item_no != ffxi_proto::map::GIL_ITEM_NO)
        .filter_map(|slot| {
            let name = ffxi_vocab::item_names::lookup(slot.item_no)?;
            Some(DynamicMenuRow {
                label: name.to_string(),
                action: DynamicMenuAction::OpenItemAction {
                    container: slot.container,
                    index: slot.index,
                    item_no: slot.item_no,
                },
            })
        })
        .collect();
    if container == ffxi_proto::map::container::LOC_INVENTORY {
        sort_by_display_order(order, &mut rows, item_row_slot);
    }
    rows
}

/// The Items window list for `bag`. Outside the Mog House the window has no
/// Temporary pane, so the temporary items lead the inventory rows in slot
/// order (docs/items-window-observations.md). Each row keeps its own bag.
pub fn items_window_rows(
    snap: &kuluu_snapshot::SceneSnapshot,
    bag: u8,
    order: &[u8],
) -> Vec<DynamicMenuRow> {
    use ffxi_proto::map::container as c;
    let rows = inventory_rows(snap, bag, order);
    if bag != c::LOC_INVENTORY || super::item_screen::items_window_shows(snap, c::LOC_TEMPITEMS) {
        return rows;
    }
    let mut merged = inventory_rows(snap, c::LOC_TEMPITEMS, &[]);
    merged.extend(rows);
    merged
}

/// Whether an Items window row lists a temporary item.
pub fn is_temporary_row(row: &DynamicMenuRow) -> bool {
    row.action
        .item_slot()
        .is_some_and(|(container, _)| container == ffxi_proto::map::container::LOC_TEMPITEMS)
}

/// The inventory slot an Items row lists. Rows of other bags have none, so
/// the inventory display order and Manual move skip them.
pub fn item_row_slot(row: &DynamicMenuRow) -> Option<u8> {
    match row.action {
        DynamicMenuAction::OpenItemAction {
            container: ffxi_proto::map::container::LOC_INVENTORY,
            index,
            ..
        } => Some(index),
        _ => None,
    }
}

/// Sort the rows of an Inventory list by their slot's position in the display
/// `order`, the one order rule of every such list. Slots missing from it follow
/// in the order given, which is slot order (unobserved). An empty order keeps
/// the rows as given.
pub fn sort_by_display_order<T>(order: &[u8], rows: &mut [T], slot_of: impl Fn(&T) -> Option<u8>) {
    if order.is_empty() {
        return;
    }
    rows.sort_by_key(|row| {
        slot_of(row)
            .and_then(|slot| order.iter().position(|&o| o == slot))
            .unwrap_or(usize::MAX)
    });
}

/// The display order Sort Type 1 writes on Auto Yes and on an item arrival:
/// the Inventory's rows by [`ItemSortValues::key`], ties in slot order.
///
/// [`ItemSortValues::key`]: super::item_detail::ItemSortValues::key
pub fn items_auto_order(
    snap: &kuluu_snapshot::SceneSnapshot,
    values: &super::item_detail::ItemSortValues,
) -> Vec<u8> {
    let mut rows = inventory_rows(snap, ffxi_proto::map::container::LOC_INVENTORY, &[]);
    rows.sort_by_key(|row| values.key(item_row_sort_key(row)));
    rows.iter().filter_map(item_row_slot).collect()
}

/// The display order after a Manual move: the shown `rows` with the `picked`
/// slot reinserted at row `to`, shifting the rows between by one.
/// Rows of other bags above
/// `to`, such as temporary items, do not count toward the inventory position.
pub fn items_moved_order(rows: &[DynamicMenuRow], picked: u8, to: usize) -> Vec<u8> {
    let to = rows
        .iter()
        .take(to)
        .filter(|row| item_row_slot(row).is_some())
        .count();
    let mut slots: Vec<u8> = rows.iter().filter_map(item_row_slot).collect();
    if let Some(from) = slots.iter().position(|&s| s == picked) {
        let slot = slots.remove(from);
        slots.insert(to.min(slots.len()), slot);
    }
    slots
}

/// Apply the menu's display policy without changing its row actions.
fn order_dynamic_rows(kind: MenuKind, rows: &mut [DynamicMenuRow]) {
    match kind {
        MenuKind::EquipSlot(_) | MenuKind::EquipInventory => {
            super::equipment_screen::EquipmentItemOrder::default().sort(rows)
        }
        // Key items keep id order: ascending global id groups the 512-id
        // tables together (whether reference sections match the tables is an
        // open question, bead kuluu-h7x retail_unknowns). Emotes keep the
        // Emote List window's order.
        MenuKind::Items
        | MenuKind::UsableItems
        | MenuKind::TreasurePool
        | MenuKind::ItemAction { .. }
        | MenuKind::KeyItemCategories
        | MenuKind::KeyItems { .. }
        | MenuKind::EmoteList => {}
        _ => rows.sort_by(|a, b| a.label.cmp(&b.label)),
    }
}

/// A key-item pane title: the category name, else "Key Items".
pub(crate) fn key_item_section_title(
    texts: Option<&super::key_item_detail::KeyItemDescriptions>,
    section: Option<u8>,
) -> String {
    section
        .and_then(|s| texts?.0.sections().get(usize::from(s)).cloned())
        .unwrap_or_else(|| menu_title(MenuKind::KeyItemCategories).to_string())
}

/// Empty category text (kuluu-next-zdd.4, reference frames 36 and 12).
pub const KEY_ITEMS_EMPTY: &str = "You do not possess any key items.";

/// Every category of the install's key-item table, owned or not, in table
/// order (kuluu-next-zdd.4). Without sections, one row opens the flat list.
pub fn key_item_category_rows(
    texts: Option<&super::key_item_detail::KeyItemDescriptions>,
) -> Vec<DynamicMenuRow> {
    let sections = texts.map(|t| t.0.sections()).unwrap_or_default();
    if sections.is_empty() {
        return vec![DynamicMenuRow {
            label: "Key Items".to_string(),
            action: DynamicMenuAction::KeyItemCategory { section: None },
        }];
    }
    sections
        .iter()
        .enumerate()
        .filter_map(|(i, name)| {
            Some(DynamicMenuRow {
                label: name.clone(),
                action: DynamicMenuAction::KeyItemCategory {
                    section: Some(u8::try_from(i).ok()?),
                },
            })
        })
        .collect()
}

/// Owned key items of one section (every owned id for `None`) in the text
/// table's row order, ascending global id without a table. Names are the reference in-text names (unverified lead) with the first letter
/// capitalised, else the scraped LSB names. Each label starts with its
/// bullet: [`KEY_ITEM_NEW_ORB`] for an unseen id, else [`KEY_ITEM_SEEN_BULLET`].
pub fn key_item_rows(
    snap: &kuluu_snapshot::SceneSnapshot,
    texts: Option<&super::key_item_detail::KeyItemDescriptions>,
    section: Option<u8>,
) -> Vec<DynamicMenuRow> {
    let mut ids: Vec<u16> = snap
        .key_items
        .iter()
        .copied()
        .filter(|&id| {
            section.is_none() || texts.and_then(|t| t.0.get(id)).and_then(|t| t.section) == section
        })
        .collect();
    // The client lists a category in its table's row order.
    ids.sort_unstable_by_key(|&id| texts.map_or((0, id), |t| t.0.row_rank(id)));
    ids.into_iter()
        .map(|id| {
            let name = super::key_item_detail::key_item_display_name(id, texts);
            let seen = snap.key_items_seen.binary_search(&id).is_ok();
            let bullet = if seen {
                KEY_ITEM_SEEN_BULLET
            } else {
                KEY_ITEM_NEW_ORB
            };
            DynamicMenuRow {
                label: format!("{bullet} {name}"),
                action: DynamicMenuAction::KeyItem { id },
            }
        })
        .collect()
}

/// One row per entry of the open list, in the window's order. HELM-only ids
/// are server-initiated and skipped. Without the installed row table the Job
/// row opens no list, and appears only when the 0x11A bitfield unlocks the
/// current main job's gesture (bit = job id - 1).
pub fn emote_rows(
    snap: &kuluu_snapshot::SceneSnapshot,
    emotes: &super::emote_list::EmoteListState,
) -> Vec<DynamicMenuRow> {
    use ffxi_proto::map::emote;
    let main_job = kuluu_render_core::snapshot::self_jobs(snap).map_or(0, |jobs| jobs.main);
    emotes
        .open_entries()
        .filter(|entry| !emote::HELM_ONLY.contains(&entry.emote_id))
        .filter(|entry| {
            entry.emote_id != emote::JOB
                || entry.opens
                || snap
                    .emote_jobs
                    .is_some_and(|bits| ffxi_proto::decode::EmoteList::job_bit_set(bits, main_job))
        })
        .map(|entry| DynamicMenuRow {
            label: entry.name.clone(),
            action: DynamicMenuAction::Emote {
                emote_id: entry.emote_id,
            },
        })
        .collect()
}

/// The slash-command word for an emote id — the scraped name lowercased,
/// except Job whose command is /jobemote.
pub fn emote_command_word(id: u8) -> String {
    if id == ffxi_proto::map::emote::JOB {
        return "jobemote".to_string();
    }
    ffxi_vocab::emote_names::lookup(id)
        .map(str::to_lowercase)
        .unwrap_or_else(|| format!("emote{id}"))
}

pub(super) const SORT_GROUP_WEAPON: u8 = 1;
pub(super) const SORT_GROUP_ARMOR: u8 = 2;

/// Item category by DAT id range: usable items, weapons, armor, then the
/// rest. Items and Equipment sort by the DAT sort value; this is their
/// approximate fallback when the item DAT is unavailable.
pub(super) fn item_auto_sort_key(id: u16) -> (u8, u16) {
    let group = match id {
        0x1000..=0x1FFF => 0,
        0x4000..=0x59FF => SORT_GROUP_WEAPON,
        0x2800..=0x3FFF | 0x5A00..=0x6FFF => SORT_GROUP_ARMOR,
        _ => 3,
    };
    (group, id)
}

fn item_row_sort_key(row: &DynamicMenuRow) -> u16 {
    match row.action {
        DynamicMenuAction::OpenItemAction { item_no, .. } => item_no,
        DynamicMenuAction::UseItem { item_no, .. } => item_no,
        DynamicMenuAction::EquipItem { item_no, .. }
        | DynamicMenuAction::SelectEquipmentItem { item_no, .. } => item_no,
        _ => u16::MAX,
    }
}

/// LSB 0x037 item-use gate (vendor/server/src/map/packets/c2s — 0x037 item
/// use → CState checks + `item_usable`): an item can fire right now iff it
/// appears in `item_usable` and either
/// - it is a plain consumable (maxCharges == 0) sitting unlocked in
///   LOC_INVENTORY or LOC_TEMPITEMS, or
/// - it is charged equipment (maxCharges > 0) that is currently equipped
///   (equipping is what locks the slot; the equipped item ids are mirrored
///   in `SceneSnapshot::equipped`).
pub fn item_usable_now(
    snap: &kuluu_snapshot::SceneSnapshot,
    slot: &kuluu_snapshot::InventoryItem,
) -> bool {
    use ffxi_proto::map::container as c;

    let Some(info) = ffxi_vocab::item_usable::lookup(slot.item_no) else {
        return false;
    };
    let is_equipment = ffxi_vocab::equip_info::lookup(slot.item_no).is_some();
    if is_equipment {
        // Charged equipment: usable only while equipped. Equipment without
        // charges never fires from the menu even though it may sit in
        // item_usable (enchantment already consumed server-side).
        info.max_charges > 0
            && slot.locked
            && snap.equipped.contains(&Some(slot.item_no))
            && (slot.container == c::LOC_INVENTORY || c::is_wardrobe(slot.container))
    } else {
        // Consumables: LOC_INVENTORY / LOC_TEMPITEMS only, and never from a
        // locked (bazaar/linkshell-reserved) slot.
        (slot.container == c::LOC_INVENTORY || slot.container == c::LOC_TEMPITEMS) && !slot.locked
    }
}

/// Rows for the Command Menu "Items" submenu: every currently-usable item
/// across all containers, firing Use directly (kuluu-268h), in slot order.
pub fn usable_item_rows(snap: &kuluu_snapshot::SceneSnapshot) -> Vec<DynamicMenuRow> {
    // Rows keep slot order: an Antidote in slot 6 lists above Potions in slots 9 to 11
    // (docs/quick-commands-observations.json usable_items).
    let mut slots: Vec<_> = snap
        .containers
        .iter()
        .flat_map(|cont| cont.items.iter())
        .filter(|slot| item_usable_now(snap, slot))
        .collect();
    slots.sort_by_key(|slot| (slot.container, slot.index));
    let mut rows: Vec<DynamicMenuRow> = slots
        .into_iter()
        .filter_map(|slot| {
            let name = ffxi_vocab::item_names::lookup(slot.item_no)?;
            Some(DynamicMenuRow {
                label: name.to_string(),
                action: DynamicMenuAction::UseItem {
                    container: slot.container,
                    index: slot.index,
                    item_no: slot.item_no,
                },
            })
        })
        .collect();
    order_dynamic_rows(MenuKind::UsableItems, &mut rows);
    rows
}

pub const TREASURE_POOL_TITLE: &str = "Treasure Pool";

pub const TREASURE_CAST_LOT: &str = "Cast Lot";

pub const TREASURE_PASS: &str = "Pass";

/// The pool slot's decision rows, in the reference order.
pub const TREASURE_ACTION_ENTRIES: &[&str] = &[TREASURE_CAST_LOT, TREASURE_PASS];

/// One row per occupied pool slot, in slot order. Empty slots draw no row;
/// the window still draws their empty icon boxes.
pub fn treasure_pool_rows(snap: &kuluu_snapshot::SceneSnapshot) -> Vec<DynamicMenuRow> {
    let mut slots: Vec<&kuluu_snapshot::TreasurePoolSlot> = snap.treasure_pool.iter().collect();
    slots.sort_by_key(|s| s.slot);
    slots
        .into_iter()
        .map(|s| DynamicMenuRow {
            label: s.item_name.clone(),
            action: DynamicMenuAction::TreasureSlot {
                slot: s.slot,
                item_no: s.item_id,
            },
        })
        .collect()
}

/// Why the client refuses a lot without sending it. The texts are entries
/// 126 and 125 of the install's refusal table (`ERROR_MESSAGE_FILE_ID`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LotRefusal {
    AlreadyHeld,
    InventoryFull,
}

impl LotRefusal {
    pub fn text(self) -> &'static str {
        match self {
            Self::AlreadyHeld => "You can only hold one item of this type.",
            Self::InventoryFull => "You cannot cast lots. Your inventory is full.",
        }
    }

    /// Chat log mode of the refusal line. The full-bag refusal prints in the
    /// pink mode-123 refusal colour (docs/multi-client-followup-paired-observations-20261128.json,
    /// case treasure-full-bag-lot-refusal). The colour of the one-of-a-kind
    /// refusal is unobserved, so it keeps the system line.
    pub fn log_mode(self) -> Option<u8> {
        match self {
            Self::AlreadyHeld => None,
            Self::InventoryFull => Some(123),
        }
    }
}

impl LotRefusal {
    /// Every variant, so a test can prove each one has text.
    pub const ALL: [LotRefusal; 2] = [Self::AlreadyHeld, Self::InventoryFull];
}

#[cfg(test)]
mod lot_refusal_text_tests {
    use super::LotRefusal;

    #[test]
    fn every_lot_refusal_has_text() {
        for refusal in LotRefusal::ALL {
            assert!(!refusal.text().is_empty(), "{refusal:?}");
        }
    }

    #[test]
    fn the_full_bag_refusal_takes_the_refusal_log_mode() {
        assert_eq!(LotRefusal::InventoryFull.log_mode(), Some(123));
        assert_eq!(LotRefusal::AlreadyHeld.log_mode(), None);
    }
}

/// The main-bag slot a lot on `item_no` names: the lowest empty slot from 1.
/// A Rare item already in the bag is refused first. A partial stack of the
/// same item does not count as space (docs/feature-census-treasure.json).
pub fn treasure_lot_slot(
    snap: &kuluu_snapshot::SceneSnapshot,
    item_no: u16,
) -> Result<u8, LotRefusal> {
    let bag = snap.container(ffxi_proto::map::container::LOC_INVENTORY);
    let items = bag.map(|b| b.items.as_slice()).unwrap_or_default();
    let rare = ffxi_vocab::item_flags::lookup(item_no) & ffxi_vocab::item_flags::RARE != 0;
    if rare && items.iter().any(|it| it.item_no == item_no) {
        return Err(LotRefusal::AlreadyHeld);
    }
    let capacity = bag.map_or(0, |b| b.capacity);
    (1..=capacity.min(u16::from(u8::MAX)) as u8)
        .find(|slot| !items.iter().any(|it| it.index == *slot))
        .ok_or(LotRefusal::InventoryFull)
}

/// Whether the quick-menu "Items" entry should be enabled at all.
pub fn any_usable_item(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    snap.containers
        .iter()
        .flat_map(|cont| cont.items.iter())
        .any(|slot| item_usable_now(snap, slot))
}

pub const ITEM_ACTION_USE: &str = "Use";

pub const ITEM_ACTION_DROP: &str = "Drop";

/// Context rows for one slot: the reference Use and Drop (Use is listed for every
/// item and silently refused when the LSB 0x037 gate would reject it, see
/// `item_usable_now`), then the moves LSB 0x029 allows
/// (vendor/server/src/map/packets/c2s/0x029_item_move.cpp): Gil and Temporary
/// items never move, wardrobes only take equipment, and "Take Out" leads when
/// browsing a storage bag. Drop is never offered for Gil. A locked slot keeps
/// its Drop row, drawn like any other, and the confirm path ignores it
/// (docs/equipped-item-drop-paired-observations-implement-084c-w53-20261224.json).
pub fn item_action_rows(
    snap: &kuluu_snapshot::SceneSnapshot,
    container: u8,
    index: u8,
    item_no: u16,
) -> Vec<DynamicMenuRow> {
    use ffxi_proto::map::container as c;

    let Some(slot) = snap
        .container(container)
        .and_then(|v| v.items.iter().find(|s| s.index == index))
        .filter(|s| s.item_no == item_no)
    else {
        return Vec::new();
    };

    let mut rows = vec![DynamicMenuRow {
        label: ITEM_ACTION_USE.to_string(),
        action: DynamicMenuAction::UseItem {
            container,
            index,
            item_no,
        },
    }];

    // The recycle bin is the one container the 0x028 ITEM_DUMP handler does
    // not accept as a source
    // (vendor/server/src/map/packets/c2s/0x028_item_dump.cpp).
    if item_no != ffxi_proto::map::GIL_ITEM_NO && container != c::LOC_RECYCLEBIN {
        rows.push(DynamicMenuRow {
            label: ITEM_ACTION_DROP.to_string(),
            action: DynamicMenuAction::DropItem {
                container,
                index,
                item_no,
                quantity: slot.quantity,
            },
        });
    }
    // Locked = equipped / linkshell / bazaar-reserved: the server rejects the
    // move silently, so don't offer it.
    let movable =
        item_no != ffxi_proto::map::GIL_ITEM_NO && !slot.locked && container != c::LOC_TEMPITEMS;
    if movable {
        let equipable = ffxi_vocab::equip_info::lookup(item_no).is_some();
        let access = crate::hud::item_container_access::ContainerAccess::from_snapshot(snap);
        for route in access.routes() {
            let dest = route.id;
            if dest == container || !route.can_receive(equipable) {
                continue;
            }
            // 0x029 item-move: recycle-bin items only come back out to the
            // inventory or the locker
            // (vendor/server/src/map/packets/c2s/0x029_item_move.cpp).
            if container == c::LOC_RECYCLEBIN
                && dest != c::LOC_INVENTORY
                && dest != c::LOC_MOGLOCKER
            {
                continue;
            }
            let Some(name) = c::name(dest) else { continue };
            let label = if dest == c::LOC_INVENTORY {
                "Take Out".to_string()
            } else {
                format!("Put in {name}")
            };
            rows.push(DynamicMenuRow {
                label,
                action: DynamicMenuAction::MoveItem {
                    quantity: slot.quantity,
                    from_container: container,
                    from_slot: index,
                    to_container: dest,
                    item_no,
                },
            });
        }
    }
    rows
}

/// The generic column can show its retained root while a feature owns input and help.
struct PaneView {
    kind: MenuKind,
    cursor: usize,
}

fn current_view(stack: &MenuStack) -> Option<PaneView> {
    let level = stack.current()?;
    Some(PaneView {
        kind: level.kind,
        cursor: level.cursor,
    })
}

fn retained_root_backdrop(stack: &MenuStack, dynamic: &DynamicMenu) -> Option<PaneView> {
    let top = stack.current()?;
    let exit_prompt = matches!(top.kind, MenuKind::SessionExitConfirm { .. });
    let windowed = dynamic.key_item_window && super::key_item_window::is_key_item_view(top.kind);
    let retained = dynamic
        .provider_projection(top.kind)
        .is_some_and(|projection| {
            projection.presentation.surface == MenuSurface::FeatureOwned
                && projection.presentation.retain_root_backdrop
        });
    if !windowed && !retained && !exit_prompt {
        return None;
    }
    stack
        .levels
        .iter()
        .rev()
        .skip(1)
        .find(|level| level.kind == MenuKind::Root)
        .map(|level| PaneView {
            kind: level.kind,
            cursor: level.cursor,
        })
}

/// The set list stays drawn, without focus, under its Options and questions.
fn retained_equip_set_list(stack: &MenuStack) -> Option<PaneView> {
    if !matches!(
        stack.current()?.kind,
        MenuKind::EquipSetOptions { .. } | MenuKind::EquipSetConfirm { .. }
    ) {
        return None;
    }
    let level = &stack.levels[stack.levels.len().checked_sub(2)?];
    matches!(level.kind, MenuKind::EquipSets { .. }).then_some(PaneView {
        kind: level.kind,
        cursor: level.cursor,
    })
}

/// The macro book list stays drawn, without focus, under its Options and
/// questions.
fn retained_macro_book_list(stack: &MenuStack) -> Option<PaneView> {
    if !matches!(
        stack.current()?.kind,
        MenuKind::MacroBookOptions { .. } | MenuKind::MacroBookConfirm { .. }
    ) {
        return None;
    }
    let level = &stack.levels[stack.levels.len().checked_sub(2)?];
    matches!(level.kind, MenuKind::MacroBooks { .. }).then_some(PaneView {
        kind: level.kind,
        cursor: level.cursor,
    })
}

fn retained_currency_status(stack: &MenuStack) -> Option<PaneView> {
    if !matches!(stack.current()?.kind, MenuKind::Currencies { .. }) {
        return None;
    }
    let parent_index = stack.levels.len().checked_sub(2)?;
    let level = &stack.levels[parent_index];
    (level.kind == MenuKind::Status).then_some(PaneView {
        kind: level.kind,
        cursor: level.cursor,
    })
}

/// A Friend List view keeps the Friend List rows drawn, with the cursor on
/// the row that opened it.
fn retained_friend_list(stack: &MenuStack) -> Option<PaneView> {
    if !matches!(stack.current()?.kind, MenuKind::FriendView(_)) {
        return None;
    }
    let level = &stack.levels[stack.levels.len().checked_sub(2)?];
    (level.kind == MenuKind::FriendList).then_some(PaneView {
        kind: level.kind,
        cursor: level.cursor,
    })
}

/// A Config page or list keeps the category list or submenu that opened it
/// drawn, with the cursor on the row that opened it.
fn retained_config_categories(stack: &MenuStack) -> Option<PaneView> {
    if !matches!(
        stack.current()?.kind,
        MenuKind::ConfigPage(_) | MenuKind::ConfigList(_)
    ) {
        return None;
    }
    let level = &stack.levels[stack.levels.len().checked_sub(2)?];
    matches!(
        level.kind,
        MenuKind::ConfigCategories | MenuKind::ConfigSubmenu(_)
    )
    .then_some(PaneView {
        kind: level.kind,
        cursor: level.cursor,
    })
}

/// The Job Points list and the pages it opens keep the Status rows that
/// opened it drawn.
fn retained_progression_status(stack: &MenuStack) -> Option<PaneView> {
    let is_progression = |kind: MenuKind| {
        matches!(
            kind,
            MenuKind::Provided {
                route: super::menu_navigation::MenuRoute::Progression,
                ..
            }
        )
    };
    if !is_progression(stack.current()?.kind) {
        return None;
    }
    let job_list = stack.levels.iter().rposition(|level| {
        level.kind
            == MenuKind::Provided {
                route: super::menu_navigation::MenuRoute::Progression,
                page: super::progression_panel::JOB_LIST_PAGE,
            }
    });
    let opened_from = job_list.unwrap_or(stack.levels.len() - 1).checked_sub(1)?;
    let level = &stack.levels[opened_from];
    (level.kind == MenuKind::Status).then_some(PaneView {
        kind: level.kind,
        cursor: level.cursor,
    })
}

/// A provider page that keeps its route's root list draws that list in place
/// of Commands, with the cursor on the row that was opened.
fn retained_route_root(stack: &MenuStack, dynamic: &DynamicMenu) -> Option<PaneView> {
    let parent = dynamic.provider_parent.as_ref()?;
    let kind = MenuKind::Provided {
        route: parent.key.route,
        page: parent.key.page,
    };
    dynamic.provider_projection(stack.current()?.kind)?;
    stack
        .levels
        .iter()
        .rev()
        .skip(1)
        .find(|level| level.kind == kind)
        .map(|level| PaneView {
            kind: level.kind,
            cursor: level.cursor,
        })
}

/// The Item submenu stays drawn, without focus, under the drop questions.
fn retained_item_action(stack: &MenuStack) -> Option<PaneView> {
    if !matches!(
        stack.current()?.kind,
        MenuKind::ItemDropConfirm { .. } | MenuKind::ItemDropQuestion { .. }
    ) {
        return None;
    }
    let level = &stack.levels[stack.levels.len().checked_sub(2)?];
    matches!(level.kind, MenuKind::ItemAction { .. }).then_some(PaneView {
        kind: level.kind,
        cursor: level.cursor,
    })
}

/// The retained backdrop never receives input intended for its child.
fn read_only_backdrop(stack: &MenuStack, dynamic: &DynamicMenu) -> Option<PaneView> {
    retained_currency_status(stack)
        .or_else(|| retained_progression_status(stack))
        .or_else(|| retained_friend_list(stack))
        .or_else(|| retained_config_categories(stack))
        .or_else(|| retained_equip_set_list(stack))
        .or_else(|| retained_macro_book_list(stack))
        .or_else(|| retained_item_action(stack))
        .or_else(|| retained_route_root(stack, dynamic))
        .or_else(|| retained_root_backdrop(stack, dynamic))
}

fn rendered_generic_view(stack: &MenuStack, dynamic: &DynamicMenu) -> Option<PaneView> {
    // A command opens the Search Results window without the Search rows, and
    // an Options box replaces the rows it opened from.
    if super::player_search::hides_search_rows(stack) || super::row_options::replaces_rows(stack) {
        return None;
    }
    if stack
        .party_pick
        .as_ref()
        .is_some_and(|pick| pick.action.closes_menus())
    {
        return None;
    }
    let view = current_view(stack)?;
    // `EmoteListUiPlugin` draws its own window.
    if view.kind == MenuKind::EmoteList {
        return None;
    }
    // The Set Spells editor draws its own title in the help bar; the reference shows no list.
    if view.kind == MenuKind::BlueSpells {
        return None;
    }
    if generic_menu_suppressed(view.kind, dynamic) {
        read_only_backdrop(stack, dynamic)
    } else {
        Some(view)
    }
}
/// Writes the general menu's title, rows and row identities for the current
/// menu level. The shared menu list draws the rows.
#[allow(clippy::too_many_arguments)]
pub(super) fn update_main_menu(
    mode: Res<InputMode>,
    settings: kuluu_render_core::client_settings::SettingsReader,
    panels: Res<crate::hud::HudPanels>,
    net_status: Res<crate::hud::network_status::NetStatusVisible>,
    vana_clock: Option<Res<kuluu_render_core::vana_time::VanaClock>>,
    #[cfg(not(target_arch = "wasm32"))] audio_mute: Res<
        kuluu_render_core::audio_state::AudioMuteState,
    >,

    scene: Res<kuluu_render_core::snapshot::SceneState>,
    target: Option<Res<kuluu_render_core::target_state::Target>>,
    dynamic: Res<DynamicMenu>,
    row_sources: MenuRowSources,
    mut menu_q: Query<&mut Node, (With<MainMenu>, Without<MainMenuPane>)>,
    mut pane_q: Query<(&mut Node, &mut MenuList), With<MainMenuPane>>,
    mut row_q: Query<&mut ProviderMenuRow>,
    mut title_q: Query<&mut Text, With<MainMenuTitle>>,
    mut title_rules: TitleRuleVisibility,
) {
    let MenuRowSources {
        key_item_texts,
        equip_sets,
        macro_library,
        mut item_icons,
        item_root,
        mut images,
    } = row_sources;
    let Ok(mut node) = menu_q.single_mut() else {
        return;
    };
    let presented = mode.menu_presentation();
    let (stack, takes_input) = match presented {
        InputMode::Menu(stack) => (Some(stack), matches!(*mode, InputMode::Menu(_))),
        // The reference keeps Commands drawn behind the Mog House menus and
        // removes it for the safe chooser and the Layout view.
        InputMode::Dialog(cursor) => (
            cursor
                .mog_house_origin
                .as_ref()
                .filter(|_| {
                    scene
                        .snapshot
                        .dialog
                        .as_ref()
                        .and_then(|dialog| dialog.mog_house_menu_level())
                        .is_none_or(kuluu_snapshot::MogHouseMenuLevel::keeps_commands)
                })
                .map(|origin| &*origin.parent),
            false,
        ),
        _ => (None, false),
    };
    let Some((stack, view)) =
        stack.and_then(|stack| Some((stack, rendered_generic_view(stack, &dynamic)?)))
    else {
        if node.display != Display::None {
            node.display = Display::None;
        }
        // A hidden list must not keep the pointer.
        for (_, mut list) in &mut pane_q {
            if *list != MenuList::default() {
                *list = MenuList::default();
            }
        }
        return;
    };
    if node.display != Display::Flex {
        node.display = Display::Flex;
    }
    let want_width = pt(pane_width_for(view.kind));
    for (mut pane_node, _) in &mut pane_q {
        if pane_node.min_width != want_width {
            pane_node.min_width = want_width;
        }
    }

    let key_item_texts = key_item_texts.as_deref();
    let want_title = match view.kind {
        // The reference Master / Automaton choice box has no frame title, and
        // neither has the Synthesis side menu. Its help bar keeps the name.
        MenuKind::EquipmentChoice => String::new(),
        kind if kind == crate::hud::synthesis::SynthesisPage::Root.kind() => String::new(),
        // The reference Alarm Type list has no frame title
        // (docs/party-submenu-observations-implement-084c-w13-20261223.json
        // `alarm_type.window_title`).
        MenuKind::PartyAlarmType => String::new(),
        MenuKind::KeyItemExamine { id } => {
            super::key_item_detail::key_item_examine_prompt(id, key_item_texts)
        }
        MenuKind::KeyItems { section: Some(s) } => key_item_section_title(key_item_texts, Some(s)),
        // The reference header keeps the item's category on the detail.
        MenuKind::KeyItemDetail { id } => key_item_section_title(
            key_item_texts,
            key_item_texts
                .and_then(|t| t.0.get(id))
                .and_then(|t| t.section),
        ),
        _ => root_aware_title(&view, &dynamic),
    };
    for mut text in &mut title_q {
        if **text != want_title {
            (**text).clone_from(&want_title);
        }
    }
    title_rules.show(view.kind, want_title.is_empty());

    // A retained parent list keeps its cursor colour and gives the pointer
    // to the page or list drawn over it.
    let focused = takes_input
        && stack.current().is_some_and(|level| level.kind == view.kind)
        && !(view.kind == MenuKind::Search && super::player_search::child_list_open(stack));
    let mut want = MenuList {
        focused,
        ..default()
    };
    let mut selections: Vec<Option<MenuRowSelection>> = Vec::new();
    if let MenuKind::KeyItemDetail { id } = view.kind {
        // The detail has no cursor. The description lines align under the
        // name, which follows a bullet.
        want.rows = super::key_item_detail::key_item_detail_lines(id, key_item_texts)
            .into_iter()
            .take(DYNAMIC_VISIBLE_ROWS)
            .enumerate()
            .map(|(slot, line)| {
                MenuListRow::new(if slot == 0 { line } else { format!("  {line}") })
            })
            .collect();
    } else {
        let (total, viewport_start) = paged_viewport(view.kind, &dynamic).unwrap_or_else(|| {
            resolve_viewport(
                view.kind,
                view.cursor,
                &dynamic,
                settings.graphics.dlss_supported,
            )
        });
        let window = visible_window(view.kind, total).min(MAX_ENTRY_COUNT);
        let clock_debug_hold = vana_clock
            .as_ref()
            .is_some_and(|clock| clock.debug_hold_active());
        #[cfg(not(target_arch = "wasm32"))]
        let (sound_on, master_pct) = (!(audio_mute.bgm && audio_mute.sfx), audio_mute.master_pct());
        #[cfg(target_arch = "wasm32")]
        let (sound_on, master_pct) = (false, 0);
        let projection = dynamic.provider_projection(view.kind);
        // The reference empty-category text has no cursor.
        let empty_key_items =
            matches!(view.kind, MenuKind::KeyItems { .. }) && dynamic.rows.is_empty();
        for list_idx in (viewport_start..total).take(window) {
            let provided = projection.and_then(|projection| projection.rows.get(list_idx));
            selections.push(
                projection
                    .zip(provided)
                    .map(|(projection, row)| MenuRowSelection {
                        projection: projection.key,
                        row: row.id,
                    }),
            );
            let label_owned: String = if let (MenuKind::EquipSets { page }, Some(sets)) =
                (view.kind, equip_sets.as_deref())
            {
                sets.row_label(usize::from(super::macro_menu::list_index(page, list_idx)))
            } else if let (MenuKind::MacroBooks { page }, Some(library)) =
                (view.kind, macro_library.as_deref())
            {
                library.row_label(super::macro_menu::list_index(page, list_idx))
            } else if view.kind == MenuKind::Root
                || is_dynamic(view.kind)
                || matches!(view.kind, MenuKind::Provided { .. })
            {
                entry_label(view.kind, list_idx, &dynamic).to_string()
            } else {
                entries_for(view.kind, settings.graphics.dlss_supported, &dynamic)
                    .get(list_idx)
                    .copied()
                    .unwrap_or("<unknown>")
                    .to_string()
            };
            let disabled = (view.kind == MenuKind::Root
                && dynamic.root_entry_disabled_at(list_idx))
                || provided.is_some_and(|row| !row.enabled)
                || (view.kind == MenuKind::Search
                    && search_row_dimmed(&label_owned, &scene.snapshot))
                || matches!(view.kind, MenuKind::Party(role)
                if role.row(list_idx).is_some_and(|row| {
                    !row.enabled
                        || super::party_menu::row_needs_target(
                            row,
                            target.as_ref().is_some_and(|t| t.id.is_some()),
                        )
                }))
                || super::macro_menu::macro_entry_dimmed(
                    view.kind,
                    &label_owned,
                    macro_library
                        .as_deref()
                        .is_some_and(|library| library.book_clipboard.is_some()),
                )
                || (view.kind == MenuKind::Status
                    && super::status_panel::STATUS_ENTRIES
                        .get(list_idx)
                        .is_some_and(|e| {
                            let live = scene.snapshot.is_monipulator();
                            super::status_panel::status_entry_dimmed(
                                e,
                                &scene.snapshot,
                                mode.window_monipulator(MenuKind::Status, live),
                            )
                        }));
            if view.cursor == list_idx && !empty_key_items {
                want.cursor = Some(list_idx - viewport_start);
            }
            let language = (view.kind == MenuKind::PartyLanguages)
                .then(|| super::party_menu::LANGUAGE_ROWS.get(list_idx))
                .flatten();
            let spoken = language.is_some_and(|row| dynamic.party_languages & row.mask != 0);
            // The reference underlines the macro book in use. The equipment
            // set list was not observed and takes no mark.
            let book_in_use = matches!(view.kind, MenuKind::MacroBooks { page }
            if macro_library.as_deref().is_some_and(|library| {
                library.book == super::macro_menu::list_index(page, list_idx)
            }));
            let party_mark = spoken
                || (view.kind == MenuKind::PartyAlarmType
                    && list_idx == usize::from(dynamic.party_alarm));
            want.rows.push(MenuListRow {
                enabled: !disabled,
                // Every language row keeps the mark's room, so the rows line up.
                note: provided
                    .and_then(|row| row.note.clone())
                    .or_else(|| language.map(|_| "!".to_owned())),
                note_tint: language.map(|_| match spoken {
                    true => PARTY_LANGUAGE_MARK,
                    false => Color::NONE,
                }),
                trailing: language.map(|row| row.letter.to_string()),
                centered: view.kind == MenuKind::PartyAlarmType,
                underlined: party_mark
                    || book_in_use
                    || projection.zip(provided).is_some_and(|(projection, row)| {
                        projection.presentation.underlined_row == Some(row.id)
                    }),
                pill: menu_kind_draws_pill(&view.kind),
                badge: (view.kind == MenuKind::FriendList)
                    .then(|| super::friend_list::row_badge(list_idx))
                    .flatten(),
                label_tint: provided.and_then(|row| dynamic.set_row_tint(view.kind, row.id)),
                pill_tint: search_row_tint(view.kind, &label_owned),
                icon: provided
                    .and_then(|row| dynamic.row_icon(view.kind, row.id))
                    .and_then(|item| {
                        item_icons.as_deref_mut()?.ensure(
                            item,
                            item_root.as_deref()?,
                            images.as_deref_mut()?,
                        )
                    }),
                ..MenuListRow::new(format_row_body(
                    view.kind,
                    list_idx,
                    &label_owned,
                    &settings,
                    &panels,
                    net_status.0,
                    sound_on,
                    clock_debug_hold,
                    master_pct,
                    &scene.snapshot,
                ))
            });
        }
    }
    for (_, mut list) in &mut pane_q {
        if *list != want {
            list.clone_from(&want);
        }
    }
    for mut row in &mut row_q {
        let selection = selections.get(row.slot).copied().flatten();
        if row.selection != selection {
            row.selection = selection;
        }
    }
}

/// Optional resources that fill the rows of the key item, equipment set and
/// macro book menus. Grouped so `update_main_menu` stays within Bevy's system
/// parameter limit.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct MenuRowSources<'w> {
    key_item_texts: Option<Res<'w, super::key_item_detail::KeyItemDescriptions>>,
    equip_sets: Option<Res<'w, super::equip_set::EquipmentSets>>,
    macro_library: Option<Res<'w, crate::hud::macro_bar::MacroLibrary>>,
    item_icons: Option<ResMut<'w, super::item_dat_root::ItemIconCache>>,
    item_root: Option<Res<'w, super::item_dat_root::ItemDatRoot>>,
    images: Option<ResMut<'w, Assets<Image>>>,
}

/// The menu pane's title row, the full-width rule it shows when untitled, and
/// its page arrows.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct TitleRuleVisibility<'w, 's> {
    title_rows: Query<'w, 's, &'static Children, With<MainMenuTitleRow>>,
    full_rules: Query<
        'w,
        's,
        &'static mut Visibility,
        (
            With<crate::hud::chrome::TitleRuleFull>,
            Without<MainMenuPageArrows>,
        ),
    >,
    page_arrows: Query<
        'w,
        's,
        &'static mut Visibility,
        (
            With<MainMenuPageArrows>,
            Without<crate::hud::chrome::TitleRuleFull>,
        ),
    >,
}

impl TitleRuleVisibility<'_, '_> {
    /// Shows the parts of the pane frame that `kind` draws.
    fn show(&mut self, kind: MenuKind, untitled: bool) {
        // A pane with no title draws the full-width top rule instead of the
        // sides.
        let full_rule = if untitled {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for children in &self.title_rows {
            for child in children.iter() {
                if let Ok(mut visibility) = self.full_rules.get_mut(child) {
                    visibility.set_if_neq(full_rule);
                }
            }
        }
        // The reference draws the page arrows on both Root pages, also while a
        // window is drawn over the list
        // (docs/title-track-vanabout-cursor-delivery-count-observations-implement-084c-w248-20261225.json,
        // `commands_menu_page_arrows`).
        let arrows = if kind == MenuKind::Root {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        for mut visibility in &mut self.page_arrows {
            visibility.set_if_neq(arrows);
        }
    }
}

/// The pane title, with a `1/2` page marker appended for the Root Command
/// menu in the Enhanced profile (the reference titles both pages "Commands") so the two-page flip (the reference's "-") is discoverable. ASCII only: the
/// HUD font has no angle-quote glyphs (kuluu-next-q7y.12).
fn root_aware_title(view: &PaneView, dynamic: &DynamicMenu) -> String {
    if let Some(projection) = dynamic.provider_projection(view.kind) {
        return if projection.presentation.untitled_list {
            String::new()
        } else {
            projection.title.clone()
        };
    }
    let title = menu_title(view.kind);
    if view.kind == MenuKind::Root && dynamic.root.page_hint() {
        let page = dynamic.root.page_number(view.cursor);
        format!("{title} {page}/{}", dynamic.root.page_count())
    } else {
        title.to_string()
    }
}

fn visible_window(kind: MenuKind, total: usize) -> usize {
    if kind == MenuKind::Root {
        total
    } else {
        total.min(DYNAMIC_VISIBLE_ROWS)
    }
}

/// The drawn rows of a [`MenuVerticalPolicy::Paged`] page as `(end, start)`.
fn paged_viewport(kind: MenuKind, dynamic: &DynamicMenu) -> Option<(usize, usize)> {
    let projection = dynamic.provider_projection(kind)?;
    use super::menu_navigation::MenuVerticalPolicy;
    let MenuVerticalPolicy::Paged(rows) = projection.vertical else {
        return None;
    };
    let (total, rows) = (projection.rows.len(), usize::from(rows));
    let start = dynamic.paged_start.min(total.saturating_sub(rows));
    Some((total.min(start + rows), start))
}

fn resolve_viewport(
    kind: MenuKind,
    cursor: usize,
    dynamic: &DynamicMenu,
    dlss_supported: bool,
) -> (usize, usize) {
    if kind == MenuKind::Root {
        // Show only the page the cursor is on: rows [start, end).
        let (start, end) = dynamic.root.page_bounds(cursor);
        return (end, start);
    }
    let total = entry_count(kind, dynamic, dlss_supported);
    if total <= DYNAMIC_VISIBLE_ROWS {
        return (total, 0);
    }
    // A list taller than the viewport (e.g. the 27-row Graphics menu) scrolls a
    // fixed window that keeps the cursor centered, so its bottom rows stay
    // reachable at the default window height instead of overflowing off-screen.
    let half = DYNAMIC_VISIBLE_ROWS / 2;
    let max_start = total.saturating_sub(DYNAMIC_VISIBLE_ROWS);
    let start = cursor.saturating_sub(half).min(max_start);
    (total, start)
}

pub fn menu_mouse_hover_system(
    mut mode: ResMut<InputMode>,
    settings: Res<GraphicsSettings>,
    dynamic: Res<DynamicMenu>,
    mut hover: ListHover,
    rows: Query<(Entity, &Hovered, &MainMenuRow, Option<&ProviderMenuRow>)>,
    mut provided: MessageWriter<MenuProviderHovered>,
) {
    let pointed = hover.take(rows.iter().map(|(row, hovered, _, _)| (row, hovered.0)));
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    if read_only_backdrop(stack, &dynamic).is_some() {
        return;
    }
    let Some(level_idx) = stack.levels.len().checked_sub(1) else {
        return;
    };
    let kind = stack.levels[level_idx].kind;
    if kind == MenuKind::EquipmentStorage {
        return;
    }
    if let Some((_, _, row, identity)) = pointed.and_then(|row| rows.get(row).ok()) {
        if matches!(kind, MenuKind::Provided { .. }) {
            if let Some(selection) = identity.and_then(|identity| identity.selection) {
                provided.write(MenuProviderHovered(selection));
            }
            return;
        }
        let cursor = stack.levels[level_idx].cursor;
        let (total, viewport_start) =
            resolve_viewport(kind, cursor, &dynamic, settings.dlss_supported);
        let window = visible_window(kind, total);
        let list_idx = viewport_start + row.slot;
        if list_idx >= total || row.slot >= window {
            return;
        }
        if stack.levels[level_idx].cursor != list_idx {
            stack.levels[level_idx].cursor = list_idx;
        }
    }
}

pub fn menu_mouse_click_system(
    mode: Res<InputMode>,
    settings: Res<GraphicsSettings>,
    dynamic: Res<DynamicMenu>,
    rows: Query<&ProviderMenuRow>,
    mut out: MessageWriter<MenuRowActivated>,
    mut releases: MessageReader<PointerRelease>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = super::primary_released_rows(&mut releases, &rows, &parents);
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    if read_only_backdrop(stack, &dynamic).is_some() {
        return;
    }
    let Some(level) = stack.current() else {
        return;
    };
    let kind = level.kind;
    if kind == MenuKind::EquipmentStorage {
        return;
    }
    for row in pressed_rows {
        let provider = row.selection;
        if matches!(kind, MenuKind::Provided { .. }) {
            if let Some(selection) = provider {
                out.write(MenuRowActivated {
                    slot: row.slot,
                    provider: Some(selection),
                });
            }
            continue;
        }
        let (total, viewport_start) =
            resolve_viewport(kind, level.cursor, &dynamic, settings.dlss_supported);
        let window = visible_window(kind, total);
        let list_idx = viewport_start + row.slot;
        if list_idx < total && row.slot < window {
            out.write(MenuRowActivated {
                slot: list_idx,
                provider,
            });
        }
    }
}

/// Whether the reference draws this menu list as pill buttons. Pills are the
/// default for main-menu lists; the denylist names the item-style lists that
/// the reference draws as plain text rows beside an icon: the Magic List, the Items window and the
/// Treasure Pool. The Config, Commands and Abilities lists are pills.
fn menu_kind_draws_pill(kind: &MenuKind) -> bool {
    !matches!(
        kind,
        MenuKind::Magic | MenuKind::Items | MenuKind::UsableItems | MenuKind::TreasurePool
    )
}

fn format_row_body(
    kind: MenuKind,
    slot: usize,
    label: &str,
    settings: &kuluu_render_core::client_settings::SettingsReader,
    panels: &crate::hud::HudPanels,
    net_status_on: bool,
    sound_on: bool,
    clock_debug_hold: bool,
    master_pct: i32,
    snapshot: &kuluu_snapshot::SceneSnapshot,
) -> String {
    match kind {
        MenuKind::Config | MenuKind::Graphics | MenuKind::GraphicsDlss => {
            match settings_field_at(kind, slot, settings.graphics.dlss_supported) {
                Some(field) => format!(
                    "{:<16}[{}]",
                    format!("{}:", field.label()),
                    settings.value_label(field)
                ),
                None => label.to_string(),
            }
        }
        MenuKind::Debug => {
            if label == DEBUG_VOLUME {
                format!("{label:<14}[{master_pct:>3}]")
            } else if label == DEBUG_PRINT_POS {
                format!("{label:<14}[enter]")
            } else if label == DEBUG_RETAIL_SEPARATOR || label == DEBUG_RETAIL_LABEL {
                label.to_string()
            } else if label == RETAIL_DLSS_MENU {
                format!(
                    "{label:<14}[{}]",
                    if !settings.graphics.dlss_supported {
                        "N/A"
                    } else if settings.graphics.dlss_menu_enabled {
                        "on"
                    } else {
                        "off"
                    }
                )
            } else {
                #[cfg(feature = "enhanced-mob-hp-under")]
                if label == RETAIL_MOB_HP_UNDER {
                    return format!(
                        "{label:<14}[{}]",
                        if settings.hud.mob_hp_under {
                            "on"
                        } else {
                            "off"
                        }
                    );
                }
                #[cfg(feature = "enhanced-ignore-knockback-self")]
                if label == RETAIL_KNOCKBACK {
                    return format!(
                        "{label:<14}[{}]",
                        if settings.feedback.ignore_knockback_self {
                            "off"
                        } else {
                            "on"
                        }
                    );
                }
                if label == RETAIL_CAMERA_LEASH {
                    return format!("{label:<14}[{:.1}]", settings.camera.leash_yalms);
                }
                let on =
                    debug_panel_state(label, panels, net_status_on, sound_on, clock_debug_hold);
                format!("{label:<14}[{}]", if on { "on" } else { "off" })
            }
        }
        MenuKind::Equipment => {
            let item_name = snapshot
                .equipped
                .get(slot)
                .copied()
                .flatten()
                .and_then(ffxi_vocab::item_names::lookup)
                .unwrap_or("—");
            format!("{label:<7}: {item_name}")
        }
        _ => label.to_string(),
    }
}

pub fn debug_panel_state(
    label: &str,
    panels: &crate::hud::HudPanels,
    net_status_on: bool,
    sound_on: bool,
    clock_debug_hold: bool,
) -> bool {
    match label {
        DEBUG_PERF => panels.perf,
        DEBUG_TARGET_CYCLE => panels.target_cycle,
        DEBUG_MESH => panels.mesh_debug,
        DEBUG_NOCLIP => panels.noclip,
        #[cfg(feature = "enhanced-engage-move-lock-off")]
        DEBUG_ENGAGE_ANIM_LOCK => panels.engage_anim_lock,
        DEBUG_AUTO_ENTER_CS => panels.auto_enter_cs,
        DEBUG_WEATHER => !panels.weather_off,
        DEBUG_FOG => !panels.fog_off,
        DEBUG_FORCE_18 => clock_debug_hold,
        DEBUG_ENTITY_LIST => panels.entity_list,
        DEBUG_NET_STATUS => net_status_on,
        DEBUG_SOUND => sound_on,
        DEBUG_STAIR_DRAW => panels.stair_draw,
        DEBUG_STAIR_STATUS => panels.stair_debug,
        DEBUG_GRAPHICS_DEBUG => panels.graphics_debug,
        DEBUG_POSITION_LOG => panels.position_log,
        DEBUG_NAMEPLATES => panels.nameplate_debug,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_core::graphics_settings::GraphicsField;

    fn snapshot_with_shells(slots: [bool; 2]) -> kuluu_snapshot::SceneSnapshot {
        use kuluu_snapshot::{
            ChatItemMetadata, ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource,
            ChatSourceValue, SelfChatSources,
        };
        let source = |equipped: bool| ChatLinkshellSource {
            reference: ChatSourceValue::received(ChatLinkshellReference {
                container: 0,
                index: u8::from(equipped),
            }),
            item: ChatSourceValue::received(ChatLinkshellItem {
                item_number: if equipped { 515 } else { 0 },
                name: equipped.then(|| "Surveyshell".to_string()),
                metadata: ChatItemMetadata::Received([1; 24]),
            }),
        };
        kuluu_snapshot::SceneSnapshot {
            self_chat_sources: Some(SelfChatSources {
                self_id: 1,
                zone_generation: 0,
                epoch: 1,
                revision: 1,
                linkshells: slots.map(source),
                linkshell_bypass: ChatSourceValue::initialized(0),
                unity_affiliation: ChatSourceValue::initialized(0),
                unity_ready: ChatSourceValue::initialized(false),
                unity_chat_preference: ChatSourceValue::initialized(0),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn each_linkshell_row_is_enabled_by_an_item_in_its_own_slot() {
        for slots in [[false, false], [true, false], [false, true], [true, true]] {
            let snapshot = snapshot_with_shells(slots);
            assert_eq!(
                search_row_dimmed("Linkshell", &snapshot),
                !slots[0],
                "{slots:?}"
            );
            assert_eq!(
                search_row_dimmed("Linkshell 2", &snapshot),
                !slots[1],
                "{slots:?}"
            );
            assert!(search_row_dimmed("Friend", &snapshot));
            assert!(!search_row_dimmed("Area", &snapshot));
        }
    }

    #[test]
    fn the_search_menu_tints_monstrosity_and_edit_comment() {
        use crate::hud::style::theme;
        let tint = |label| search_row_tint(MenuKind::Search, label);
        assert_eq!(tint("Monstrosity"), Some(theme::PILL_TINT_RED));
        assert_eq!(tint("Edit Comment"), Some(theme::PILL_TINT_OLIVE));
        for plain in ["Area", "Unity", "Comment"] {
            assert_eq!(tint(plain), None, "{plain}");
        }
        assert_eq!(search_row_tint(MenuKind::Root, "Monstrosity"), None);
    }

    #[test]
    fn menu_lists_draw_pills_except_the_item_style_lists() {
        use kuluu_render_ui::config_ids::{ConfigPageId, ConfigSubmenuId};
        let pills = [
            MenuKind::Root,
            MenuKind::Config,
            MenuKind::ConfigPage(ConfigPageId::Gameplay),
            MenuKind::ConfigSubmenu(ConfigSubmenuId::Windows),
            MenuKind::Abilities,
            MenuKind::KeyItemCategories,
            MenuKind::KeyItems { section: None },
            MenuKind::ItemAction {
                container: 0,
                index: 0,
                item_no: 1,
            },
            MenuKind::TreasureAction {
                slot: 0,
                item_no: 1,
            },
            MenuKind::SessionExitConfirm {
                exit: kuluu_render_ui::input_mode::SessionExit::LogOut,
            },
            MenuKind::Status,
            MenuKind::EquipmentChoice,
            MenuKind::Search,
        ];
        for kind in pills {
            assert!(menu_kind_draws_pill(&kind), "{kind:?} should draw pills");
        }
        for kind in [
            MenuKind::Magic,
            MenuKind::Items,
            MenuKind::UsableItems,
            MenuKind::TreasurePool,
        ] {
            assert!(!menu_kind_draws_pill(&kind), "{kind:?} should draw plain");
        }
    }

    #[test]
    fn flat_abilities_use_skill_names_without_changing_job_abilities_or_membership() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Abilities);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(InputMode::Menu(stack))
            .insert_resource(kuluu_render_core::snapshot::SceneState {
                snapshot: kuluu_snapshot::SceneSnapshot {
                    weaponskills_known: vec![32, u16::MAX, 16, 1],
                    job_abilities_known: vec![16],
                    ..Default::default()
                },
                ..Default::default()
            })
            .init_resource::<crate::hud::item_detail::SortOptions>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<DynamicMenu>()
            .add_systems(Update, refresh_dynamic_menu_rows);
        app.update();
        assert_eq!(
            app.world().resource::<DynamicMenu>().rows,
            vec![
                DynamicMenuRow {
                    label: "Combo (WS)".into(),
                    action: DynamicMenuAction::Weaponskill { skill_id: 1 },
                },
                DynamicMenuRow {
                    label: "Fast Blade (WS)".into(),
                    action: DynamicMenuAction::Weaponskill { skill_id: 32 },
                },
                DynamicMenuRow {
                    label: "Mighty Strikes".into(),
                    action: DynamicMenuAction::JobAbility { ability_id: 16 },
                },
                DynamicMenuRow {
                    label: "Wasp Sting (WS)".into(),
                    action: DynamicMenuAction::Weaponskill { skill_id: 16 },
                },
            ]
        );
        assert_eq!(
            app.world()
                .resource::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .weaponskills_known,
            [32, u16::MAX, 16, 1]
        );
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .weaponskills_known = vec![u16::MAX];
        app.update();
        assert_eq!(
            app.world().resource::<DynamicMenu>().rows,
            vec![DynamicMenuRow {
                label: "Mighty Strikes".into(),
                action: DynamicMenuAction::JobAbility { ability_id: 16 },
            }]
        );
    }

    #[test]
    fn action_recast_remaining_gates_on_cooldown_abilities() {
        let provoke = DynamicMenuAction::JobAbility { ability_id: 35 };
        let rid = ffxi_vocab::recast::ability_recast_id(35).expect("provoke has a recast group");
        // On cooldown: expiry 30s in the future -> Some(remaining).
        assert_eq!(
            action_recast_remaining(&[(rid, 1030)], &provoke, 1000),
            Some(30)
        );
        // Ready: expiry in the past -> None.
        assert_eq!(action_recast_remaining(&[(rid, 990)], &provoke, 1000), None);
        // No recast entry -> None.
        assert_eq!(action_recast_remaining(&[], &provoke, 1000), None);
        // Non-ability action -> None.
        assert_eq!(
            action_recast_remaining(
                &[(rid, 1030)],
                &DynamicMenuAction::CastSpell { spell_id: 1 },
                1000
            ),
            None
        );
    }

    #[test]
    fn recast_expiry_stamped_with_recast_now_unix_reads_back_undrifted() {
        // Guard for kuluu-t815: expiries are absolute seconds on the
        // recast_now_unix() clock, so a consumer passing that same clock as
        // `now` must read back the stamped duration (to within one tick).
        // The gate (text_input) and the menu display both do; a
        // consumer on any other clock (e.g. VanaClock) would drift by the
        // client/server skew this test cannot see — keep them on this helper.
        const REMAINING_SECS: u32 = 45;
        let provoke = DynamicMenuAction::JobAbility { ability_id: 35 };
        let rid = ffxi_vocab::recast::ability_recast_id(35).expect("provoke has a recast group");
        let expiry = kuluu_snapshot::recast_now_unix() + REMAINING_SECS;

        let remaining = action_recast_remaining(
            &[(rid, expiry)],
            &provoke,
            kuluu_snapshot::recast_now_unix(),
        )
        .expect("ability still on recast");
        assert!(
            (REMAINING_SECS - 1..=REMAINING_SECS).contains(&remaining),
            "remaining {remaining} drifted from stamped {REMAINING_SECS}"
        );
    }

    #[test]
    fn root_pages_split_and_flip_by_cursor() {
        // Page 1 is the first ROOT_PAGE_1_LEN entries; page 2 the rest.
        let (s1, e1) = root_page_bounds(0);
        assert_eq!((s1, e1), (0, ROOT_PAGE_1_LEN));
        let (s2, e2) = root_page_bounds(ROOT_PAGE_1_LEN);
        assert_eq!((s2, e2), (ROOT_PAGE_1_LEN, ROOT_ENTRIES.len()));

        // "Map" lives on page 1, "Config" on page 2 (reference grouping; unverified lead).
        let map = ROOT_ENTRIES.iter().position(|e| *e == "Map").unwrap();
        let config = ROOT_ENTRIES.iter().position(|e| *e == "Config").unwrap();
        assert!(map < ROOT_PAGE_1_LEN && config >= ROOT_PAGE_1_LEN);

        // Flipping from either page lands on the other page's first row.
        assert_eq!(root_other_page_cursor(0), ROOT_PAGE_1_LEN);
        assert_eq!(root_other_page_cursor(ROOT_PAGE_1_LEN), 0);
    }

    #[test]
    fn the_book_list_underlines_only_the_book_in_use() {
        let mut app = root_menu_app(0);
        app.insert_resource(crate::hud::macro_bar::MacroLibrary {
            book: 24,
            ..Default::default()
        });
        let underlined = |app: &mut App, page: u8| {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Macros);
            stack.push(MenuKind::MacroBooks { page });
            app.insert_resource(InputMode::Menu(stack));
            app.update();
            let world = app.world_mut();
            let mut panes = world.query_filtered::<&MenuList, With<MainMenuPane>>();
            let list = panes.single(world).unwrap();
            list.rows
                .iter()
                .enumerate()
                .filter_map(|(row, entry)| entry.underlined.then_some(row))
                .collect::<Vec<_>>()
        };
        // Book25 is row 5 of the second page.
        assert_eq!(underlined(&mut app, 1), [4]);
        assert!(underlined(&mut app, 0).is_empty());
    }

    #[test]
    fn only_the_macro_book_and_set_lists_draw_over_the_party_box() {
        let mut app = root_menu_app(0);
        app.add_systems(Update, order_command_pane);
        let order = |(global, local): (GlobalZIndex, ZIndex)| (global.0, local.0);
        let mut layer_of = |levels: &[MenuKind]| {
            let mut stack = MenuStack::root();
            for &kind in levels {
                stack.push(kind);
            }
            app.insert_resource(InputMode::Menu(stack));
            app.update();
            let world = app.world_mut();
            let mut menus = world.query_filtered::<(&GlobalZIndex, &ZIndex), With<MainMenu>>();
            let (global, local) = menus.single(world).unwrap();
            order((*global, *local))
        };
        let party = order(style::party_box_layer());
        let books = [MenuKind::Macros, MenuKind::MacroBooks { page: 0 }];
        assert!(layer_of(&books) > party);
        assert!(layer_of(&[MenuKind::Macros, MenuKind::EquipSets { page: 0 }]) > party);
        assert!(layer_of(&[MenuKind::Macros]) < party);
        assert!(layer_of(&[]) < party);
        assert!(order(style::macro_list_layer()) > order(style::target_panel_layer()));
        assert!(order(style::macro_list_layer()) < order((style::window_layer(), ZIndex(0))));
    }

    fn root_menu_app(cursor: usize) -> App {
        use crate::hud::network_status::NetStatusVisible;
        use kuluu_render_core::snapshot::SceneState;

        let mut app = App::new();
        app.add_plugins(kuluu_render_core::client_settings::ClientSettingsPlugin)
            .init_resource::<crate::hud::HudPanels>()
            .init_resource::<NetStatusVisible>()
            .init_resource::<SceneState>()
            .init_resource::<DynamicMenu>();
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<kuluu_render_core::audio_state::AudioMuteState>();

        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = cursor;
        app.insert_resource(InputMode::Menu(stack));

        app.add_systems(Startup, spawn_main_menu);
        app.add_systems(Update, update_main_menu.before(menu_list::MenuListSet));
        menu_list::probe::add_draw(&mut app);
        app.update();
        app
    }

    #[test]
    fn one_list_owns_the_pointer_while_a_search_child_list_is_open() {
        use crate::hud::player_search::{spawn_area_list, update_area_list};
        use kuluu_render_ui::menu_nav::ListFocus;

        let mut app = root_menu_app(0);
        app.add_systems(PostStartup, spawn_area_list);
        app.add_systems(Update, update_area_list.before(menu_list::MenuListSet));
        app.world_mut().run_schedule(PostStartup);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        let focused = |app: &mut App| {
            let world = app.world_mut();
            world
                .query::<(&MenuList, Has<MainMenuPane>)>()
                .iter(world)
                .filter(|(list, _)| list.focused)
                .map(|(_, main)| main)
                .collect::<Vec<_>>()
        };

        app.insert_resource(InputMode::Menu(stack.clone()));
        app.update();
        assert_eq!(focused(&mut app), [true], "the Search rows alone");

        for cursor in [0, 2, 1] {
            stack.search_area = Some(ListFocus { cursor, top: 0 });
            app.insert_resource(InputMode::Menu(stack.clone()));
            app.update();
            assert_eq!(focused(&mut app), [false], "only the area list");
        }

        stack.search_area = None;
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        assert_eq!(focused(&mut app), [true]);
    }

    /// The menu and the log windows build and update in a composition that
    /// omits the Equipment window.
    #[test]
    fn the_menu_and_the_log_update_without_the_equipment_window() {
        use crate::hud::chat_panel::{ChatPanel, ChatPanelPlugin};
        use crate::hud::equipment_screen::EquipScreenRoot;
        use bevy::input::mouse::MouseWheel;
        use bevy::picking::events::{PointerPress, PointerRelease};
        use kuluu_render_core::pointer_state::MousePointer;

        let mut app = root_menu_app(0);
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<UiScale>()
            .init_resource::<MousePointer>()
            .add_message::<MouseWheel>()
            .add_message::<PointerPress>()
            .add_message::<PointerRelease>()
            .add_systems(PreStartup, crate::hud::spawn_bottom_left_stack)
            .add_plugins(ChatPanelPlugin::new(PreStartup));
        app.world_mut().run_schedule(PreStartup);
        app.update();
        app.update();

        assert_eq!(title_text(&mut app), "Commands");
        assert!(!visible_rows(&mut app).is_empty());
        let world = app.world_mut();
        assert!(world.query::<&ChatPanel>().iter(world).count() > 0);
        assert_eq!(world.query::<&EquipScreenRoot>().iter(world).count(), 0);
    }

    fn title_text(app: &mut App) -> String {
        let mut q = app.world_mut().query::<(&MainMenuTitle, &Text)>();
        q.iter(app.world())
            .map(|(_, text)| text.0.clone())
            .next()
            .expect("title exists")
    }

    fn shown_rows(app: &mut App) -> Vec<menu_list::probe::Shown> {
        let pane = app
            .world_mut()
            .query_filtered::<Entity, With<MainMenuPane>>()
            .single(app.world())
            .expect("pane exists");
        menu_list::probe::shown(app.world(), pane)
    }

    /// The drawn rows: slot and label.
    fn visible_rows(app: &mut App) -> Vec<(usize, String)> {
        shown_rows(app)
            .into_iter()
            .map(|row| (row.slot, row.label))
            .collect()
    }

    /// The label of the cursor row, and whether the pointer is on it.
    fn cursor_row(app: &mut App) -> Option<(String, bool)> {
        use crate::hud::menu_cell_art::FOCUS_TINT;
        shown_rows(app)
            .into_iter()
            .find(|row| row.color == FOCUS_TINT)
            .map(|row| (row.label, row.pointer))
    }

    fn install_feature_owned_projection(app: &mut App, retain_root_backdrop: bool) -> MenuKind {
        use super::super::menu_navigation::{
            MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId, MenuProviderRow,
            MenuProviders, MenuRowAction, MenuRowId, MenuVerticalPolicy,
        };
        let route = MenuRoute::HelpDesk;
        let owner = MenuProviderId("backdrop-test");
        let mut providers = MenuProviders::default();
        providers.register(route, owner).unwrap();
        providers
            .publish_presented(
                route,
                owner,
                MenuPageId::ROOT,
                MenuPageContent {
                    title: "Help Desk".into(),
                    rows: vec![MenuProviderRow {
                        note: None,
                        id: MenuRowId(0),
                        label: "Q&A".into(),
                        help: "You can search Q&A by typing in keywords.".into(),
                        enabled: true,
                        action: MenuRowAction::ReadOnly,
                    }],
                    vertical: MenuVerticalPolicy::Clamp,
                    presentation: MenuPresentation {
                        surface: MenuSurface::FeatureOwned,
                        retain_root_backdrop,
                        counter: None,
                        underlined_row: None,
                        retain_route_root: false,
                        untitled_list: false,
                        sideways: None,
                    },
                },
            )
            .unwrap();
        let projection = providers
            .projection(route, MenuPageId::ROOT)
            .unwrap()
            .clone();
        let mut dynamic = app.world_mut().resource_mut::<DynamicMenu>();
        dynamic.provider_owners.insert(route, owner);
        dynamic.provider_roots.insert(route, projection.key);
        dynamic.provider = Some(projection);
        MenuKind::Provided {
            route,
            page: MenuPageId::ROOT,
        }
    }

    fn main_menu_display(app: &mut App) -> Display {
        let world = app.world_mut();
        world
            .query_filtered::<&Node, With<MainMenu>>()
            .single(world)
            .unwrap()
            .display
    }

    #[test]
    fn feature_owned_page_can_retain_the_read_only_root_column_without_replacing_child_context() {
        let mut app = root_menu_app(19);
        let kind = install_feature_owned_projection(&mut app, true);
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 19;
        stack.push(kind);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        assert_eq!(main_menu_display(&mut app), Display::Flex);
        assert!(title_text(&mut app).contains("Commands"));
        let labels = visible_rows(&mut app);
        assert!(labels.iter().any(|(_, label)| label == "Help Desk"));
        // The retained list keeps its cursor colour without the pointer.
        assert_eq!(cursor_row(&mut app), Some(("Help Desk".into(), false)));
        assert!(!labels.iter().any(|(_, label)| label.contains("Q&A")));
        let world = app.world_mut();
        assert!(world
            .query::<&ProviderMenuRow>()
            .iter(world)
            .all(|row| row.selection.is_none()));
        let InputMode::Menu(stack) = world.resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().kind, kind);
        assert_eq!(stack.current().unwrap().cursor, 0);
        assert_eq!(stack.levels[0].cursor, 19);
        let projection = world
            .resource::<DynamicMenu>()
            .provider_projection(kind)
            .unwrap();
        assert_eq!(projection.title, "Help Desk");
        assert_eq!(
            projection.rows[0].help,
            "You can search Q&A by typing in keywords."
        );
    }

    #[test]
    fn currencies_retain_their_status_parent_as_a_read_only_backdrop() {
        use crate::hud::status_panel::{StatusEntryKind, STATUS_ENTRIES};
        let selected = STATUS_ENTRIES
            .iter()
            .position(|row| row.kind == StatusEntryKind::Currencies)
            .unwrap();
        let mut app = root_menu_app(0);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        stack.current_mut().unwrap().cursor = selected;
        stack.push(MenuKind::Currencies { page: 1 });
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        assert_eq!(main_menu_display(&mut app), Display::Flex);
        assert_eq!(title_text(&mut app), "Status");
        assert_eq!(visible_rows(&mut app)[selected].1, "Currencies");
        assert_eq!(cursor_row(&mut app), Some(("Currencies".into(), false)));
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert!(matches!(
            stack.current().map(|level| level.kind),
            Some(MenuKind::Currencies { page: 1 })
        ));
        assert_eq!(stack.current().unwrap().cursor, 0);
        let world = app.world_mut();
        assert!(world
            .query::<&ProviderMenuRow>()
            .iter(world)
            .all(|row| row.selection.is_none()));
    }

    #[test]
    fn direct_or_non_opted_in_feature_pages_keep_the_generic_column_suppressed() {
        for retain in [false, true] {
            let mut app = root_menu_app(19);
            let kind = install_feature_owned_projection(&mut app, retain);
            app.insert_resource(InputMode::Menu(MenuStack::direct(kind)));
            app.update();
            assert_eq!(main_menu_display(&mut app), Display::None);
            if !retain {
                let mut stack = MenuStack::root();
                stack.current_mut().unwrap().cursor = 19;
                stack.push(kind);
                app.insert_resource(InputMode::Menu(stack));
                app.update();
                assert_eq!(main_menu_display(&mut app), Display::None);
            }
        }
    }

    #[test]
    fn the_drop_confirm_keeps_the_item_submenu_drawn_under_it() {
        let action = MenuKind::ItemAction {
            container: 0,
            index: 1,
            item_no: 4096,
        };
        let mut stack = MenuStack::direct(action);
        stack.current_mut().unwrap().cursor = 1;
        stack.push(MenuKind::ItemDropConfirm {
            container: 0,
            index: 1,
            item_no: 4096,
            quantity: 1,
        });
        let dynamic = DynamicMenu::default();
        let view = rendered_generic_view(&stack, &dynamic).expect("the submenu stays");
        assert!(view.kind == action);
        assert_eq!(view.cursor, 1);
        assert_eq!(pane_width_for(view.kind), style::space::PANEL_WIDTH.pt());
    }

    #[test]
    fn the_drop_confirm_keeps_the_item_submenu_rows() {
        let snapshot = mh_snapshot();
        let mut stack = MenuStack::direct(MenuKind::ItemAction {
            container: 0,
            index: 1,
            item_no: 4509,
        });
        stack.push(MenuKind::ItemDropConfirm {
            container: 0,
            index: 1,
            item_no: 4509,
            quantity: 1,
        });
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .insert_resource(kuluu_render_core::snapshot::SceneState {
                snapshot,
                ..Default::default()
            })
            .init_resource::<crate::hud::item_detail::SortOptions>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<DynamicMenu>()
            .add_systems(Update, refresh_dynamic_menu_rows);
        app.update();
        let labels: Vec<&str> = app
            .world()
            .resource::<DynamicMenu>()
            .rows
            .iter()
            .map(|row| row.label.as_str())
            .collect();
        assert_eq!(&labels[..2], [ITEM_ACTION_USE, ITEM_ACTION_DROP]);
    }

    #[test]
    fn a_page_keeps_its_route_root_list_on_the_opened_row() {
        let mut app = root_menu_app(0);
        let root = install_feature_owned_projection(&mut app, true);
        let MenuKind::Provided { route, .. } = root else {
            panic!("provider root");
        };
        let mut dynamic = app.world().resource::<DynamicMenu>().clone();
        let parent = dynamic.provider.clone().unwrap();
        let mut page = parent.clone();
        page.key.page = super::super::menu_navigation::MenuPageId(1);
        let child = MenuKind::Provided {
            route,
            page: page.key.page,
        };
        dynamic.provider = Some(page);
        let mut stack = MenuStack::root();
        stack.push(root);
        stack.current_mut().unwrap().cursor = 3;
        stack.push(child);

        let without = read_only_backdrop(&stack, &dynamic).unwrap();
        assert_eq!(without.kind, MenuKind::Root);
        dynamic.provider_parent = Some(parent);
        let with = read_only_backdrop(&stack, &dynamic).unwrap();
        assert_eq!((with.kind, with.cursor), (root, 3));
        assert!(dynamic.provider_projection(with.kind).is_some());
    }

    #[test]
    fn retained_root_backdrop_hover_and_click_do_not_emit_child_or_root_actions() {
        use bevy::camera::NormalizedRenderTarget;
        use bevy::picking::backend::HitData;
        use bevy::picking::events::Pointer;
        use bevy::picking::pointer::{Location, PointerButton, PointerId};
        let mut app = root_menu_app(19);
        let kind = install_feature_owned_projection(&mut app, true);
        let mut stack = MenuStack::root();
        stack.current_mut().unwrap().cursor = 19;
        stack.push(kind);
        app.insert_resource(InputMode::Menu(stack));
        app.add_message::<MenuProviderHovered>()
            .add_message::<bevy::picking::pointer::PointerInput>()
            .add_message::<MenuRowActivated>()
            .add_message::<PointerRelease>()
            .add_systems(
                Update,
                (menu_mouse_hover_system, menu_mouse_click_system).after(update_main_menu),
            );
        app.update();
        let world = app.world_mut();
        let entity = world
            .query::<(Entity, &MainMenuRow)>()
            .iter(world)
            .find(|(_, row)| row.slot == 7)
            .map(|(entity, _)| entity)
            .unwrap();
        world.entity_mut(entity).insert(Hovered(true));
        crate::hud::list_hover::test_pointer::move_mouse(&mut app);
        let world = app.world_mut();
        world
            .resource_mut::<Messages<PointerRelease>>()
            .write(PointerRelease {
                entity,
                pointer: Pointer::new(
                    PointerId::Mouse,
                    Location {
                        target: NormalizedRenderTarget::None {
                            width: 1280,
                            height: 720,
                        },
                        position: Vec2::ZERO,
                    },
                ),
                button: PointerButton::Primary,
                hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            });
        // Keep the press buffered across both updates so message expiry cannot hide replay.
        app.world_mut().run_schedule(Update);
        assert!(app
            .world()
            .resource::<Messages<MenuProviderHovered>>()
            .is_empty());
        assert!(app
            .world()
            .resource::<Messages<MenuRowActivated>>()
            .is_empty());
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().kind, kind);
        assert_eq!(stack.current().unwrap().cursor, 0);
        assert_eq!(stack.levels[0].cursor, 19);
        assert!(!app
            .world()
            .resource::<Messages<PointerRelease>>()
            .is_empty());
        {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                unreachable!()
            };
            assert!(stack.pop());
        }
        app.world_mut().run_schedule(Update);
        assert!(app
            .world()
            .resource::<Messages<MenuRowActivated>>()
            .is_empty());
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            unreachable!()
        };
        assert_eq!(stack.current().unwrap().kind, MenuKind::Root);
        assert_eq!(stack.current().unwrap().cursor, 19);
    }

    #[test]
    fn house_dialog_retains_commands_without_changing_its_input_owner() {
        let mut app = root_menu_app(11);
        let InputMode::Menu(stack) = app.world().resource::<InputMode>().clone() else {
            unreachable!()
        };
        app.insert_resource(InputMode::Dialog(
            kuluu_render_ui::input_mode::DialogCursor {
                mog_house_origin: Some(kuluu_render_ui::input_mode::MogHouseMenuOrigin {
                    parent: Box::new(stack),
                    self_char_id: Some(3),
                    zone_generation: 1,
                    opened: true,
                }),
                ..Default::default()
            },
        ));
        app.update();
        assert_eq!(visible_rows(&mut app).len(), 12);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::Dialog(_)
        ));
        app.insert_resource(InputMode::Dialog(Default::default()));
        app.update();
        assert!(
            visible_rows(&mut app).is_empty() || {
                let mut q = app.world_mut().query_filtered::<&Node, With<MainMenu>>();
                q.single(app.world()).unwrap().display == Display::None
            }
        );
    }

    #[test]
    fn enhanced_rendering_uses_the_same_rows_as_labels_and_mouse_viewport() {
        use super::super::command_menu::{CommandMenuModelPlugin, CommandMenuProfile};
        let mut app = root_menu_app(18);
        app.add_plugins(CommandMenuModelPlugin {
            profile: CommandMenuProfile::Enhanced,
        });
        app.update();
        let rows = visible_rows(&mut app);
        assert_eq!(rows[6].1, "Config");
        assert_eq!(rows[11].1, "Log Out");
        assert_eq!(cursor_row(&mut app), Some(("Config".into(), true)));
        assert!(!rows.iter().any(|(_, label)| label.contains("Graphics")));
        let dynamic = app.world().resource::<DynamicMenu>();
        let config = entries_for(MenuKind::ConfigCategories, false, dynamic);
        let graphics = config
            .iter()
            .position(|label| *label == "Graphics")
            .unwrap();
        assert_eq!(
            entry_label(MenuKind::ConfigCategories, graphics, dynamic),
            "Graphics"
        );
        assert_eq!(
            entry_count(MenuKind::ConfigCategories, dynamic, false),
            config.len()
        );
        assert_eq!(resolve_viewport(MenuKind::Root, 18, dynamic, false).1, 12);
    }

    #[test]
    fn reference_root_entries_keep_order_and_missing_screens_are_muted() {
        assert_eq!(
            &ROOT_ENTRIES[..ROOT_PAGE_1_LEN],
            &[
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
            ]
        );
        let reference_page_two = ROOT_ENTRIES[ROOT_PAGE_1_LEN..]
            .iter()
            .copied()
            .filter(|entry| !matches!(*entry, "Graphics" | "Debug"))
            .collect::<Vec<_>>();
        assert_eq!(
            reference_page_two,
            [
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
                "Log Out"
            ]
        );
        for label in ROOT_ENTRIES
            .iter()
            .copied()
            .filter(|label| root_entry_disabled(label))
        {
            let cursor = ROOT_ENTRIES
                .iter()
                .position(|entry| *entry == label)
                .unwrap();
            let mut app = root_menu_app(cursor);
            // A disabled row is dim under the cursor and keeps the pointer.
            assert!(
                shown_rows(&mut app).iter().any(|row| row.label == label
                    && row.color == style::theme::DISABLED_PILL_TEXT
                    && row.pointer),
                "{label}"
            );
        }
    }

    #[test]
    fn each_menu_kind_sets_the_least_pane_width_and_a_long_label_can_widen_it() {
        let mut app = root_menu_app(0);
        let pane = |app: &mut App| {
            let mut q = app.world_mut().query::<(&MainMenuPane, &Node)>();
            q.iter(app.world())
                .map(|(_, node)| (node.min_width, node.width))
                .next()
                .expect("pane exists")
        };
        let column = pt(style::space::PANEL_WIDTH.pt());
        // The width stays automatic, so the content can widen the pane.
        assert_eq!(pane(&mut app), (column, Val::Auto));

        // The settings rows are `label:<16>[value]` pairs.
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Graphics);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        assert_eq!(pane(&mut app), (pt(GRAPHICS_PANE_WIDTH), Val::Auto));

        app.insert_resource(InputMode::Menu(MenuStack::root()));
        app.update();
        assert_eq!(pane(&mut app), (column, Val::Auto));

        let mut q = app
            .world_mut()
            .query_filtered::<&TextLayout, With<MainMenuTitle>>();
        assert!(q
            .iter(app.world())
            .all(|l| l.linebreak == LineBreak::NoWrap));
    }

    #[test]
    fn the_friend_list_menu_takes_the_right_column_width() {
        assert_eq!(
            pane_width_for(MenuKind::FriendList),
            style::space::PANEL_WIDTH.pt()
        );
    }

    #[test]
    fn side_pill_menus_take_the_right_column_width() {
        let provided = |route| MenuKind::Provided {
            route,
            page: crate::hud::menu_navigation::MenuPageId::ROOT,
        };
        for kind in [
            MenuKind::Communication,
            provided(crate::hud::menu_navigation::MenuRoute::Bazaar),
            provided(crate::hud::menu_navigation::MenuRoute::Linkshell),
        ] {
            assert_eq!(
                pane_width_for(kind),
                style::space::PANEL_WIDTH.pt(),
                "{kind:?}"
            );
        }
        assert_eq!(pane_width_for(MenuKind::Magic), MENU_PANE_WIDTH);
    }

    #[test]
    fn the_item_submenu_takes_the_right_column_width() {
        let item_action = MenuKind::ItemAction {
            container: 0,
            index: 1,
            item_no: 4096,
        };
        assert_eq!(pane_width_for(item_action), style::space::PANEL_WIDTH.pt());
    }

    #[test]
    fn the_alarm_list_has_no_title_and_the_other_party_lists_keep_theirs() {
        let mut app = root_menu_app(0);
        for (kind, title) in [
            (MenuKind::PartyAlarmType, ""),
            (MenuKind::PartyLanguages, "Party"),
        ] {
            let mut stack = MenuStack::root();
            stack.push(kind);
            app.insert_resource(InputMode::Menu(stack));
            app.update();
            assert_eq!(title_text(&mut app), title, "{kind:?}");
        }
        assert!(
            pane_width_for(MenuKind::PartyAlarmType) < pane_width_for(MenuKind::PartyLanguages)
        );
    }

    /// The HUD font has no glyphs outside ASCII for the title.
    #[test]
    fn the_root_title_is_ascii_in_both_profiles() {
        use super::super::command_menu::{CommandMenuModelPlugin, CommandMenuProfile};
        for profile in [CommandMenuProfile::Baseline, CommandMenuProfile::Enhanced] {
            let mut app = root_menu_app(0);
            app.add_plugins(CommandMenuModelPlugin { profile });
            app.update();
            let title = title_text(&mut app);
            assert!(title.is_ascii(), "{title}");
        }
    }

    #[test]
    fn single_pane_shows_only_the_cursors_root_page() {
        // Cursor on page 1 (Status at index 0): only page-1 entries render, and
        // the baseline title stays "Commands" (reference r1/r2 frames).
        let mut app = root_menu_app(0);
        assert_eq!(title_text(&mut app), "Commands");
        let rows = visible_rows(&mut app);
        assert_eq!(rows.len(), ROOT_PAGE_1_LEN, "only page 1 rows: {rows:?}");
        assert_eq!(rows[0].1, "Status");
        assert_eq!(cursor_row(&mut app), Some(("Status".into(), true)));
        assert!(rows.iter().any(|(_, t)| t.contains("Map")));
        assert!(
            !rows.iter().any(|(_, t)| t.contains("Config")),
            "page 2 entries stay hidden on page 1"
        );

        // Cursor on page 2 (Config): only page-2 entries render, marker flips.
        let config = ROOT_ENTRIES.iter().position(|e| *e == "Config").unwrap();
        let mut app = root_menu_app(config);
        assert_eq!(title_text(&mut app), "Commands");
        let rows = visible_rows(&mut app);
        assert_eq!(rows.len(), ROOT_ENTRIES.len() - ROOT_PAGE_1_LEN);
        assert!(rows.iter().any(|(_, t)| t.contains("Config")));
        assert!(!rows.iter().any(|(_, t)| t.contains("Status")));
    }

    #[test]
    fn the_root_menu_shows_page_arrows_on_both_pages_and_its_submenus_do_not() {
        fn shown(app: &mut App) -> (Visibility, Vec<bool>) {
            let world = app.world_mut();
            let visibility = *world
                .query_filtered::<&Visibility, With<MainMenuPageArrows>>()
                .single(world)
                .expect("the pane has one arrow line");
            let mut sides: Vec<bool> = world
                .query::<&crate::hud::pixel_shape::PageArrow>()
                .iter(world)
                .map(|arrow| arrow.points_left)
                .collect();
            sides.sort_unstable();
            (visibility, sides)
        }

        let config = ROOT_ENTRIES.iter().position(|e| *e == "Config").unwrap();
        for cursor in [0, config] {
            let mut app = root_menu_app(cursor);
            assert_eq!(
                shown(&mut app),
                (Visibility::Inherited, vec![false, true]),
                "page of row {cursor}"
            );
        }

        let mut app = root_menu_app(0);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Search);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        assert_eq!(shown(&mut app).0, Visibility::Hidden);
    }

    #[test]
    fn list_page_rows_matches_owning_panel_viewport() {
        assert_eq!(
            list_page_rows(MenuKind::Items),
            crate::hud::item_screen::ITEM_LIST_ROWS
        );
        assert_eq!(
            list_page_rows(MenuKind::UsableItems),
            crate::hud::item_screen::ITEM_LIST_ROWS
        );
        assert_eq!(list_page_rows(MenuKind::Magic), DYNAMIC_VISIBLE_ROWS);
        assert_eq!(
            list_page_rows(MenuKind::KeyItems { section: None }),
            DYNAMIC_VISIBLE_ROWS
        );
    }

    #[test]
    fn page_cursor_jumps_a_page_and_clamps_without_wrap() {
        // Forward jumps by `rows`, clamped to the last index (no wrap past end).
        assert_eq!(page_cursor(0, 30, 13, true), 13);
        assert_eq!(page_cursor(13, 30, 13, true), 26);
        assert_eq!(page_cursor(26, 30, 13, true), 29);
        assert_eq!(page_cursor(29, 30, 13, true), 29);
        // Backward jumps by `rows`, clamped to 0 (no wrap past start).
        assert_eq!(page_cursor(29, 30, 13, false), 16);
        assert_eq!(page_cursor(5, 30, 13, false), 0);
        assert_eq!(page_cursor(0, 30, 13, false), 0);
        // A page press moves more than one row — the whole point of the bug fix.
        assert!(page_cursor(0, 30, 13, true) > 1);
        // Empty list stays put.
        assert_eq!(page_cursor(0, 0, 13, true), 0);
    }

    #[test]
    fn item_qty_label_suffixes_only_real_stacks() {
        assert_eq!(item_qty_label("Bird Egg", 1), "Bird Egg");
        assert_eq!(item_qty_label("Bird Egg", 0), "Bird Egg");
        assert_eq!(item_qty_label("Bird Egg", 12), "Bird Egg x12");
    }

    #[test]
    fn action_item_no_covers_item_bearing_variants() {
        let use_it = DynamicMenuAction::UseItem {
            container: 0,
            index: 3,
            item_no: 4096,
        };
        let open = DynamicMenuAction::OpenItemAction {
            container: 0,
            index: 3,
            item_no: 4096,
        };
        assert_eq!(use_it.item_no(), Some(4096));
        assert_eq!(open.item_no(), Some(4096));
        assert_eq!(DynamicMenuAction::KeyItem { id: 5 }.item_no(), None);
        assert_eq!(DynamicMenuAction::CastSpell { spell_id: 1 }.item_no(), None);
    }

    /// The Items list skips the gil slot and keeps slot order.
    #[test]
    fn items_list_skips_gil_in_slot_order() {
        let rows = inventory_rows(
            &mh_snapshot(),
            ffxi_proto::map::container::LOC_INVENTORY,
            &[],
        );
        let slots: Vec<u8> = rows
            .iter()
            .map(|r| match r.action {
                DynamicMenuAction::OpenItemAction { index, .. } => index,
                _ => panic!("unexpected row action"),
            })
            .collect();
        assert_eq!(slots, [1]);
    }

    /// Outside the Mog House the temporary rows lead the inventory rows and
    /// keep their bag; inside it the Temporary pane lists them instead.
    #[test]
    fn items_window_lists_temporary_items_first_outside_the_mog_house() {
        use ffxi_proto::map::container as c;
        let mut snap = mh_snapshot();
        let second = kuluu_snapshot::InventoryItem {
            index: 1,
            item_no: 5394,
            ..snap.containers[3].items[0]
        };
        snap.containers[3].items.push(second);
        snap.containers[3].items[0].item_no = 5431;
        let slots = |rows: &[DynamicMenuRow]| -> Vec<(u8, u8)> {
            rows.iter().filter_map(|r| r.action.item_slot()).collect()
        };
        let inside = items_window_rows(&snap, c::LOC_INVENTORY, &[]);
        assert_eq!(slots(&inside), [(c::LOC_INVENTORY, 1)]);

        snap.myroom = None;
        let outside = items_window_rows(&snap, c::LOC_INVENTORY, &[]);
        assert_eq!(
            slots(&outside),
            [
                (c::LOC_TEMPITEMS, 0),
                (c::LOC_TEMPITEMS, 1),
                (c::LOC_INVENTORY, 1)
            ]
        );
        assert!(is_temporary_row(&outside[0]) && !is_temporary_row(&outside[2]));
        assert_eq!(item_row_slot(&outside[0]), None, "no inventory slot");
        assert_eq!(
            outside.iter().filter_map(item_row_slot).collect::<Vec<_>>(),
            [1]
        );

        // The server empties the bag on a zone change; the list follows it.
        snap.containers[3].items.clear();
        assert_eq!(
            slots(&items_window_rows(&snap, c::LOC_INVENTORY, &[])),
            [(c::LOC_INVENTORY, 1)]
        );
    }

    #[test]
    fn items_auto_fallback_orders_usables_weapons_armor_then_the_rest() {
        // Slots 1-6 hold Boots, Slacks, Tunic, Gloves, Onion Sword and
        // Adventurer Cpn. Meat Jerky and Fire Crystal lead the Auto order.
        let mut rows: Vec<DynamicMenuRow> = [13005u16, 12883, 12631, 12754, 16534, 536, 4376, 4096]
            .into_iter()
            .enumerate()
            .map(|(i, item_no)| DynamicMenuRow {
                label: String::new(),
                action: DynamicMenuAction::OpenItemAction {
                    container: 0,
                    index: i as u8 + 1,
                    item_no,
                },
            })
            .collect();
        let values = crate::hud::item_detail::ItemSortValues::default();
        rows.sort_by_key(|row| values.key(item_row_sort_key(row)));
        let ids: Vec<u16> = rows.iter().map(item_row_sort_key).collect();
        assert_eq!(ids, [4096, 4376, 16534, 12631, 12754, 12883, 13005, 536]);
    }

    fn slot_rows(slots: &[u8]) -> Vec<DynamicMenuRow> {
        slots
            .iter()
            .map(|&index| DynamicMenuRow {
                label: String::new(),
                action: DynamicMenuAction::OpenItemAction {
                    container: 0,
                    index,
                    item_no: 4096,
                },
            })
            .collect()
    }

    fn row_slots(rows: &[DynamicMenuRow]) -> Vec<u8> {
        rows.iter().filter_map(item_row_slot).collect()
    }

    #[test]
    fn display_order_leads_and_unlisted_slots_follow_in_slot_order() {
        let mut rows = slot_rows(&[1, 2, 3, 4, 5]);
        sort_by_display_order(&[4, 2, 9], &mut rows, item_row_slot);
        assert_eq!(row_slots(&rows), [4, 2, 1, 3, 5]);
        let mut rows = slot_rows(&[1, 2, 3]);
        sort_by_display_order(&[], &mut rows, item_row_slot);
        assert_eq!(row_slots(&rows), [1, 2, 3]);
    }

    /// Onion Sword picked on row 1 and dropped on
    /// row 3 (Hume M Gloves) lands on row 3; Tunic and Gloves shift up.
    #[test]
    fn manual_move_inserts_the_picked_slot_at_the_target_row() {
        // Auto order: Onion Sword 5, Tunic 3, Gloves 4, Slacks 2, Boots 1, Cpn. 6.
        let rows = slot_rows(&[5, 3, 4, 2, 1, 6]);
        assert_eq!(items_moved_order(&rows, 5, 2), [3, 4, 5, 2, 1, 6]);
        assert_eq!(items_moved_order(&rows, 6, 0), [6, 5, 3, 4, 2, 1]);
        assert_eq!(items_moved_order(&rows, 5, 0), [5, 3, 4, 2, 1, 6]);
    }

    #[test]
    fn auto_order_lists_the_inventory_in_auto_key_order() {
        let order = items_auto_order(
            &mh_snapshot(),
            &crate::hud::item_detail::ItemSortValues::default(),
        );
        assert_eq!(order, [1]);
    }

    fn mh_snapshot() -> kuluu_snapshot::SceneSnapshot {
        use ffxi_proto::map::container as c;
        let bag =
            |id: u8, capacity: u16, items: Vec<(u8, u16, u32)>| kuluu_snapshot::ContainerView {
                id,
                capacity,
                items: items
                    .into_iter()
                    .map(|(index, item_no, quantity)| kuluu_snapshot::InventoryItem {
                        container: id,
                        index,
                        item_no,
                        quantity,
                        locked: false,
                        unselectable: false,
                        lock_flg: 0,
                        charges_remaining: None,
                        next_use_vana_ts: None,
                        use_delay_end_vana_ts: None,
                        ready: None,
                        bazaar_price: 0,
                    })
                    .collect(),
            };
        kuluu_snapshot::SceneSnapshot {
            myroom: Some(kuluu_snapshot::MyRoom {
                model: 289,
                sub_map: 0,
            }),
            containers: vec![
                // Slot 0 carries Gil (unverified lead: the reference keeps it in inventory slot 0).
                bag(
                    c::LOC_INVENTORY,
                    30,
                    vec![(0, ffxi_proto::map::GIL_ITEM_NO, 1000), (1, 4509, 12)],
                ),
                bag(c::LOC_MOGSAFE, 50, vec![(1, 13327, 1)]),
                bag(c::LOC_STORAGE, 8, vec![]),
                bag(c::LOC_TEMPITEMS, 20, vec![(0, 4212, 1)]),
                bag(c::LOC_WARDROBE, 8, vec![]),
            ],
            ..Default::default()
        }
    }

    /// Pins LSB 0x029 isValidMovement's rejection: locked slots (equipped /
    /// placed furniture / bazaar-priced, the states 0x020 lockFlagFor puts on
    /// the wire) get no move rows. Use and Drop stay listed as on the reference
    /// (docs/equipped-item-drop-paired-observations-implement-084c-w53-20261224.json).
    #[test]
    fn locked_slot_offers_use_and_drop_but_no_moves() {
        use ffxi_proto::map::container as c;
        let mut snap = mh_snapshot();
        snap.containers[0].items[1].locked = true;
        let rows = item_action_rows(&snap, c::LOC_INVENTORY, 1, 4509);
        assert!(
            !rows
                .iter()
                .any(|r| matches!(r.action, DynamicMenuAction::MoveItem { .. })),
            "{rows:?}"
        );
        assert_eq!(labels(&rows), [ITEM_ACTION_USE, ITEM_ACTION_DROP]);
    }

    /// Pins the LSB validContainers Safe-2F gate (mhflag & 0x20,
    /// 0x029_item_move.cpp): capacity alone must not offer Mog Safe 2.
    #[test]
    fn safe2_requires_the_2f_flag() {
        use crate::hud::item_screen::container_accessible;
        use ffxi_proto::map::container as c;
        let mut snap = mh_snapshot();
        snap.containers.push(kuluu_snapshot::ContainerView {
            id: c::LOC_MOGSAFE2,
            capacity: 60,
            items: Vec::new(),
        });
        assert!(
            !container_accessible(&snap, c::LOC_MOGSAFE2),
            "flag unknown"
        );
        snap.mh_2f_unlocked = Some(false);
        assert!(!container_accessible(&snap, c::LOC_MOGSAFE2));
        snap.mh_2f_unlocked = Some(true);
        assert!(container_accessible(&snap, c::LOC_MOGSAFE2));
        assert!(
            container_accessible(&snap, c::LOC_MOGSAFE),
            "the 2F flag must not gate the 1F safe"
        );
    }

    #[test]
    fn storage_item_leads_with_take_out() {
        use ffxi_proto::map::container as c;
        // 13327 = an equipable ring in the item id space; equip_info lookup
        // decides wardrobe eligibility, not this test.
        let rows = item_action_rows(&mh_snapshot(), c::LOC_MOGSAFE, 1, 13327);
        assert_eq!(
            &labels(&rows)[..3],
            [ITEM_ACTION_USE, ITEM_ACTION_DROP, "Take Out"],
            "retail order: Use, Drop, then the moves"
        );
        match rows[2].action {
            DynamicMenuAction::MoveItem {
                from_container,
                to_container,
                from_slot,
                quantity,
                ..
            } => {
                assert_eq!(from_container, c::LOC_MOGSAFE);
                assert_eq!(to_container, c::LOC_INVENTORY);
                assert_eq!(from_slot, 1);
                assert_eq!(quantity, 1);
            }
            _ => panic!("Take Out must be a MoveItem"),
        }
    }

    #[test]
    fn inventory_item_offers_use_and_put_in_bags() {
        use ffxi_proto::map::container as c;
        let rows = item_action_rows(&mh_snapshot(), c::LOC_INVENTORY, 1, 4509);
        assert_eq!(rows[0].label, ITEM_ACTION_USE);
        assert!(
            matches!(
                rows[1].action,
                DynamicMenuAction::DropItem {
                    container: c::LOC_INVENTORY,
                    index: 1,
                    item_no: 4509,
                    quantity: 12,
                }
            ),
            "Drop carries the whole stack: {rows:?}"
        );
        assert!(rows.iter().any(|r| r.label == "Put in Mog Safe"));
        assert!(rows.iter().any(|r| r.label == "Put in Storage"));
        assert!(
            !rows.iter().any(|r| r.label.contains("Temporary")),
            "temp items bag is never a move destination: {rows:?}"
        );
        // 4509 (Distilled Water) is not equipment, so no wardrobe row.
        assert!(!rows.iter().any(|r| r.label.contains("Wardrobe")));
    }

    #[test]
    fn outdoors_the_item_box_offers_use_and_drop_only() {
        use ffxi_proto::map::container as c;
        let mut snap = mh_snapshot();
        snap.myroom = None;
        let rows = item_action_rows(&snap, c::LOC_INVENTORY, 1, 4509);
        assert_eq!(
            labels(&rows),
            [ITEM_ACTION_USE, ITEM_ACTION_DROP],
            "{rows:?}"
        );
    }

    #[test]
    fn visitor_mog_house_item_box_offers_use_and_drop_only() {
        use ffxi_proto::map::container as c;
        let mut snap = mh_snapshot();
        snap.mh_guest = Some(true);
        let rows = item_action_rows(&snap, c::LOC_INVENTORY, 1, 4509);
        assert_eq!(
            labels(&rows),
            [ITEM_ACTION_USE, ITEM_ACTION_DROP],
            "{rows:?}"
        );
    }

    #[test]
    fn own_mog_house_item_box_follows_container_capacity() {
        use ffxi_proto::map::container as c;
        let mut snap = mh_snapshot();
        snap.mh_guest = Some(false);
        let rows = item_action_rows(&snap, c::LOC_INVENTORY, 1, 4509);
        assert!(
            rows.iter().any(|r| r.label == "Put in Mog Safe"),
            "{rows:?}"
        );
        snap.containers.retain(|v| v.id != c::LOC_MOGSAFE);
        let rows = item_action_rows(&snap, c::LOC_INVENTORY, 1, 4509);
        assert!(
            !rows.iter().any(|r| r.label == "Put in Mog Safe"),
            "{rows:?}"
        );
    }

    #[test]
    fn outdoors_equipment_and_linkshell_item_boxes_offer_use_and_drop_only() {
        use ffxi_proto::map::container as c;

        for (item_no, name) in [
            (12631, "Hume Tunic"),
            (512, "New Linkshell"),
            (16534, "Onion Sword"),
        ] {
            let mut snap = mh_snapshot();
            snap.myroom = None;
            snap.containers[0].items[1].item_no = item_no;

            let rows = item_action_rows(&snap, c::LOC_INVENTORY, 1, item_no);
            assert_eq!(
                labels(&rows),
                [ITEM_ACTION_USE, ITEM_ACTION_DROP],
                "{name}: {rows:?}"
            );
        }
    }

    /// Gil and Temporary items never move (LSB 0x029 isValidMovement /
    /// validContainers); Gil cannot be dropped either, Temporary items can
    /// (0x028_item_dump.cpp validContainers).
    #[test]
    fn gil_and_temp_items_cannot_move() {
        use ffxi_proto::map::container as c;
        let snap = mh_snapshot();
        let gil = item_action_rows(&snap, c::LOC_INVENTORY, 0, ffxi_proto::map::GIL_ITEM_NO);
        assert_eq!(labels(&gil), [ITEM_ACTION_USE], "{gil:?}");
        let temp = item_action_rows(&snap, c::LOC_TEMPITEMS, 0, 4212);
        assert_eq!(
            labels(&temp),
            [ITEM_ACTION_USE, ITEM_ACTION_DROP],
            "{temp:?}"
        );
    }

    #[test]
    fn stale_slot_yields_no_rows() {
        use ffxi_proto::map::container as c;
        let snap = mh_snapshot();
        assert!(item_action_rows(&snap, c::LOC_MOGSAFE, 5, 13327).is_empty());
        assert!(
            item_action_rows(&snap, c::LOC_MOGSAFE, 1, 999).is_empty(),
            "item id mismatch means the slot changed under the menu"
        );
    }

    fn war_party_member(id: u32) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            id,
            act_index: 0x100,
            name: Some("Kupo".into()),
            hp: 30,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 0,
            zone_no: 230,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: true,
            is_alliance_leader: false,
            is_level_sync: false,
            in_mog_house: false,
            party_no: 0,
        }
    }

    /// Pins the emote-list gating: HELM-only ids never appear (server-initiated,
    /// emote.h), and the Job row needs both a known main job and its 0x11A bit.
    #[test]
    fn emote_rows_skip_helm_and_gate_job_on_0x11a_bits() {
        use ffxi_proto::map::emote;
        let mut snap = kuluu_snapshot::SceneSnapshot::default();
        let emotes = super::super::emote_list::EmoteListState {
            catalogue: super::super::emote_list::fallback_catalogue(),
            ..Default::default()
        };
        let rows = emote_rows(&snap, &emotes);
        assert!(rows.iter().any(|r| r.label == "/wave"));
        assert!(rows.iter().any(|r| r.label == "/aim"));
        assert!(
            !rows.iter().any(|r| r.label.contains("Logging")),
            "HELM-only emotes are server-initiated"
        );
        let is_job = |r: &DynamicMenuRow| matches!(r.action, DynamicMenuAction::Emote { emote_id } if emote_id == emote::JOB);
        assert!(
            !rows.iter().any(is_job),
            "Job row hidden until 0x11A unlocks it"
        );

        snap.self_char_id = Some(1);
        snap.party = vec![war_party_member(1)];
        snap.emote_jobs = Some(0);
        assert!(
            !emote_rows(&snap, &emotes).iter().any(is_job),
            "WAR bit not set"
        );
        snap.emote_jobs = Some(1 << 0);
        assert!(
            emote_rows(&snap, &emotes).iter().any(is_job),
            "WAR main + WAR gesture bit shows the Job row"
        );

        snap.party[0].main_job = 33;
        snap.emote_jobs = Some(u32::MAX);
        assert!(
            !emote_rows(&snap, &emotes).iter().any(is_job),
            "wire-supplied main job past the u32 bit width reads locked (no shift panic)"
        );
    }

    #[test]
    fn emote_command_words_lowercase_names_except_job() {
        use ffxi_proto::map::emote;
        assert_eq!(emote_command_word(8), "wave");
        assert_eq!(emote_command_word(65), "dance1");
        assert_eq!(emote_command_word(emote::JOB), "jobemote");
    }

    #[test]
    fn the_last_status_row_takes_the_install_name() {
        use crate::hud::status_text::AlterEgoRow;
        let mut dynamic = DynamicMenu::default();
        let labels = entries_for(MenuKind::Status, false, &dynamic);
        assert_eq!(labels.len(), crate::hud::status_panel::STATUS_ENTRIES.len());
        assert_eq!(labels[0], "Profile");
        assert_eq!(*labels.last().unwrap(), "Alter Ego Points");
        dynamic.status_alter_ego_row = AlterEgoRow::TrustAscension;
        let last = labels.len() - 1;
        assert_eq!(
            entry_label(MenuKind::Status, last, &dynamic),
            "Trust Ascension"
        );
        assert_eq!(
            *entries_for(MenuKind::Status, false, &dynamic)
                .last()
                .unwrap(),
            "Trust Ascension"
        );
    }

    #[test]
    fn static_menus_fit_pool_and_window_when_taller_than_viewport() {
        for kind in [
            MenuKind::Root,
            MenuKind::Config,
            MenuKind::Debug,
            MenuKind::Graphics,
            MenuKind::Equipment,
            MenuKind::Status,
            MenuKind::Communication,
        ] {
            let total = static_entries(kind).len();
            assert!(
                total <= MAX_ENTRY_COUNT,
                "{kind:?} has {total} rows, exceeds row pool {MAX_ENTRY_COUNT}"
            );
            // Root pages internally; every other static menu that outgrows the
            // viewport must scroll a DYNAMIC_VISIBLE_ROWS window rather than
            // render every row off the bottom of the screen (kuluu-b9kr).
            let expected = if kind == MenuKind::Root {
                total
            } else {
                total.min(DYNAMIC_VISIBLE_ROWS)
            };
            assert_eq!(
                visible_window(kind, total),
                expected,
                "{kind:?} visible window must cap at the viewport height"
            );
        }
    }

    #[test]
    fn graphics_menu_scrolls_bottom_rows_into_view() {
        let total = graphics_rows(true).len();
        assert!(
            total > DYNAMIC_VISIBLE_ROWS,
            "test presumes Graphics outgrows the viewport"
        );
        let dynamic = DynamicMenu::default();
        let last = total - 1;
        let (t, start) = resolve_viewport(MenuKind::Graphics, last, &dynamic, true);
        let window = visible_window(MenuKind::Graphics, t);
        assert!(
            last >= start && last < start + window,
            "bottom row {last} not in window [{start}, {})",
            start + window
        );
    }

    #[test]
    fn current_time_appears_exactly_once_in_root() {
        assert_eq!(
            ROOT_ENTRIES
                .iter()
                .filter(|l| **l == ROOT_CURRENT_TIME)
                .count(),
            1
        );
    }

    #[test]
    fn debug_rows_map_to_distinct_panel_state() {
        let panels = crate::hud::HudPanels {
            perf: true,
            target_cycle: false,
            mesh_debug: true,
            noclip: true,
            ..Default::default()
        };
        assert!(debug_panel_state(DEBUG_PERF, &panels, false, false, false));
        assert!(!debug_panel_state(
            DEBUG_TARGET_CYCLE,
            &panels,
            false,
            false,
            false
        ));
        assert!(debug_panel_state(DEBUG_MESH, &panels, false, false, false));
        assert!(debug_panel_state(
            DEBUG_NOCLIP,
            &panels,
            false,
            false,
            false
        ));
        assert!(debug_panel_state(
            DEBUG_NET_STATUS,
            &panels,
            true,
            false,
            false
        ));
        assert!(!debug_panel_state(
            DEBUG_NET_STATUS,
            &panels,
            false,
            false,
            false
        ));
        assert!(debug_panel_state(
            DEBUG_FORCE_18,
            &panels,
            false,
            false,
            true
        ));
        assert!(!debug_panel_state(
            DEBUG_FORCE_18,
            &panels,
            false,
            false,
            false
        ));

        for label in DEBUG_ENTRIES {
            assert_eq!(
                static_entries(MenuKind::Debug)
                    .iter()
                    .filter(|e| *e == label)
                    .count(),
                1,
                "Debug row {label:?} must appear exactly once"
            );
        }
    }

    /// Two rows whose label order (Apple, Zeta) disagrees with their item-id
    /// order (50, 10), so each ordering branch is distinguishable.
    fn conflicting_item_rows() -> Vec<DynamicMenuRow> {
        let item_row = |item_no: u16| DynamicMenuAction::OpenItemAction {
            container: 0,
            index: 0,
            item_no,
        };
        vec![
            DynamicMenuRow {
                label: "Apple".to_string(),
                action: item_row(50),
            },
            DynamicMenuRow {
                label: "Zeta".to_string(),
                action: item_row(10),
            },
        ]
    }

    fn labels(rows: &[DynamicMenuRow]) -> Vec<&str> {
        rows.iter().map(|r| r.label.as_str()).collect()
    }

    #[test]
    fn key_item_rows_sorted_by_id_with_new_orb() {
        // Key items 1/8 = Zeruhn Report / Airship Pass
        // (vendor/server/data/enums/key_item.yaml).
        let snap = kuluu_snapshot::SceneSnapshot {
            key_items: vec![8, 1],
            key_items_seen: vec![8],
            ..Default::default()
        };
        let rows = key_item_rows(&snap, None, None);
        assert_eq!(
            labels(&rows),
            [
                format!("{KEY_ITEM_NEW_ORB} Zeruhn Report").as_str(),
                format!("{KEY_ITEM_SEEN_BULLET} Airship Pass").as_str()
            ]
        );
        assert_eq!(rows[0].action, DynamicMenuAction::KeyItem { id: 1 });

        let mut rows = rows;
        order_dynamic_rows(MenuKind::KeyItems { section: None }, &mut rows);
        assert_eq!(
            rows[0].action,
            DynamicMenuAction::KeyItem { id: 1 },
            "key items keep id order, never alphabetical"
        );
    }

    fn sectioned_texts() -> crate::hud::key_item_detail::KeyItemDescriptions {
        use ffxi_dat::{KeyItemText, KeyItemTextTable};
        let row = |section, name: &str| KeyItemText {
            category: 2,
            section: Some(section),
            name: name.into(),
            plural: String::new(),
            description: Vec::new(),
        };
        let entries = [
            (1, row(0, "Zeruhn report")),
            (1738, row(1, "job gesture: warrior")),
            (1739, row(1, "job gesture: monk")),
        ]
        .into_iter()
        .collect();
        crate::hud::key_item_detail::KeyItemDescriptions(KeyItemTextTable::from_parts(
            entries,
            vec!["Temporary Key Items".into(), "Permanent Key Items".into()],
        ))
    }

    #[test]
    fn key_item_titles_name_the_category() {
        let texts = sectioned_texts();
        assert_eq!(
            key_item_section_title(Some(&texts), Some(1)),
            "Permanent Key Items"
        );
        assert_eq!(key_item_section_title(Some(&texts), Some(9)), "Key Items");
        assert_eq!(key_item_section_title(None, Some(1)), "Key Items");
    }

    #[test]
    fn key_item_categories_list_every_section_owned_or_not() {
        let texts = sectioned_texts();
        let rows = key_item_category_rows(Some(&texts));
        assert_eq!(
            labels(&rows),
            ["Temporary Key Items", "Permanent Key Items"]
        );
        assert_eq!(
            rows[1].action,
            DynamicMenuAction::KeyItemCategory { section: Some(1) }
        );
        let fallback = key_item_category_rows(None);
        assert_eq!(
            fallback[0].action,
            DynamicMenuAction::KeyItemCategory { section: None },
            "without sections one row opens the flat list"
        );
    }

    #[test]
    fn key_item_rows_filter_by_section_with_retail_names() {
        let texts = sectioned_texts();
        let snap = kuluu_snapshot::SceneSnapshot {
            key_items: vec![1739, 1, 1738],
            key_items_seen: vec![1738],
            ..Default::default()
        };
        let rows = key_item_rows(&snap, Some(&texts), Some(1));
        assert_eq!(
            labels(&rows),
            [
                format!("{KEY_ITEM_SEEN_BULLET} Job gesture: warrior").as_str(),
                format!("{KEY_ITEM_NEW_ORB} Job gesture: monk").as_str()
            ]
        );
        let temporary = key_item_rows(&snap, Some(&texts), Some(0));
        assert_eq!(temporary.len(), 1);
        let empty = sectioned_texts();
        let none_owned = key_item_rows(&Default::default(), Some(&empty), Some(1));
        assert!(none_owned.is_empty());
        assert_eq!(
            entry_label(
                MenuKind::KeyItems { section: Some(1) },
                0,
                &DynamicMenu::default()
            ),
            KEY_ITEMS_EMPTY
        );
    }

    #[test]
    fn item_rows_keep_built_order() {
        let mut rows = conflicting_item_rows();
        order_dynamic_rows(MenuKind::Items, &mut rows);
        assert_eq!(labels(&rows), ["Apple", "Zeta"]);
    }

    #[test]
    fn item_action_rows_keep_built_order() {
        let mut rows = conflicting_item_rows();
        order_dynamic_rows(
            MenuKind::ItemAction {
                container: 0,
                index: 0,
                item_no: 50,
            },
            &mut rows,
        );
        assert_eq!(labels(&rows), ["Apple", "Zeta"]);
    }

    #[test]
    fn other_dynamic_menus_sort_alphabetically() {
        let mut rows = conflicting_item_rows();
        rows.swap(0, 1); // start Zeta-first so the sort has work to do
        order_dynamic_rows(MenuKind::Magic, &mut rows);
        assert_eq!(labels(&rows), ["Apple", "Zeta"]);
    }

    #[test]
    fn config_page_groups_fields_and_keeps_controls_reachable() {
        use kuluu_render_core::graphics_settings::MenuAction;
        let rows = config_rows();
        assert_eq!(
            rows.last(),
            Some(&MenuRow::Action(MenuAction::Controls)),
            "Controls must stay the last row of Config"
        );
        assert!(matches!(rows.first(), Some(MenuRow::Header(_))));
        assert_eq!(root_child_kind("Config"), Some(MenuKind::ConfigCategories));
        assert!(static_entries(MenuKind::Controls).contains(&"Standard"));
        assert_eq!(pane_width_for(MenuKind::Config), GRAPHICS_PANE_WIDTH);
    }

    #[test]
    fn automaton_choice_and_screen_use_the_bespoke_layout() {
        assert!(renders_bespoke_screen(MenuKind::Automaton));
        assert!(!renders_bespoke_screen(MenuKind::EquipmentChoice));
        assert_eq!(
            pane_width_for(MenuKind::EquipmentChoice),
            style::space::PANEL_WIDTH.pt()
        );
    }

    #[test]
    fn settings_pages_are_disjoint_and_have_no_duplicate_rows() {
        let mut seen: Vec<SettingField> = Vec::new();
        for sections in [GRAPHICS_SECTIONS, CONFIG_SECTIONS, DLSS_CONFIG_SECTIONS] {
            let page = kuluu_render_core::graphics_settings::section_fields(sections);
            for f in page {
                assert!(!seen.contains(&f), "{f:?} appears on more than one page");
                seen.push(f);
            }
        }
        assert!(
            kuluu_render_core::graphics_settings::dlss_config_fields()
                .iter()
                .all(|f| f.is_dlss_config()),
            "every DLSS submenu row must be flagged is_dlss_config"
        );
        assert!(
            !kuluu_render_core::graphics_settings::graphics_fields()
                .iter()
                .any(|f| f.is_dlss_config()),
            "DLSS submenu rows must not also sit on the main Graphics page"
        );
    }

    #[test]
    fn field_rows_carry_their_field_label() {
        for kind in [MenuKind::Graphics, MenuKind::Config, MenuKind::GraphicsDlss] {
            for (slot, row) in settings_rows(kind, true).unwrap().iter().enumerate() {
                if let MenuRow::Field(field) = row {
                    assert_eq!(
                        settings_field_at(kind, slot, true),
                        Some(*field),
                        "{kind:?} slot {slot} resolves to the wrong field"
                    );
                    assert_eq!(row.label(), field.label());
                }
            }
        }
    }

    #[test]
    fn graphics_rows_drop_both_dlss_rows_when_unsupported() {
        use kuluu_render_core::graphics_settings::MenuAction;
        let bare = graphics_rows(false);
        assert!(!bare.iter().any(|r| *r
            == MenuRow::Field(SettingField::Graphics(GraphicsField::Dlss))
            || *r == MenuRow::Action(MenuAction::DlssConfig)));
        assert_eq!(
            bare.last(),
            Some(&MenuRow::Action(MenuAction::ResetToMinimum))
        );

        let full = graphics_rows(true);
        let dlss = full
            .iter()
            .position(|r| *r == MenuRow::Field(SettingField::Graphics(GraphicsField::Dlss)))
            .expect("DLSS row present when supported");
        assert_eq!(
            full[dlss + 1],
            MenuRow::Action(MenuAction::DlssConfig),
            "the config row must sit directly under the DLSS on/off row"
        );
        assert_eq!(bare.len(), full.len() - 2);
    }

    #[test]
    fn the_cursor_never_rests_on_a_header() {
        for kind in [MenuKind::Graphics, MenuKind::Config, MenuKind::GraphicsDlss] {
            for dlss in [true, false] {
                let rows = settings_rows(kind, dlss).unwrap();
                for (slot, _) in rows.iter().enumerate() {
                    for down in [true, false] {
                        let settled = settle_cursor(kind, dlss, slot, down);
                        assert!(
                            rows[settled].is_selectable(),
                            "{kind:?} slot {slot} settled onto header row {settled}"
                        );
                    }
                }
                assert!(rows[settle_cursor(kind, dlss, 0, true)].is_selectable());
            }
        }
    }

    #[test]
    fn enhanced_only_rows_sit_in_the_trailing_group() {
        use kuluu_render_core::graphics_settings::{ENHANCED_SECTION, GRAPHICS_SECTIONS};
        let last = GRAPHICS_SECTIONS.last().expect("sections");
        assert_eq!(
            last.header, ENHANCED_SECTION,
            "the no-Vanilla-equivalent group must be the last section on the page"
        );
        for section in GRAPHICS_SECTIONS
            .iter()
            .filter(|s| s.header != ENHANCED_SECTION)
        {
            assert!(
                !section
                    .fields
                    .contains(&SettingField::Graphics(GraphicsField::DepthOfField))
                    && !section
                        .fields
                        .contains(&SettingField::Graphics(GraphicsField::BloomIntensity)),
                "{} must not hold a row the original client never had",
                section.header
            );
        }
    }

    /// One-slot snapshot builder for the LSB 0x037 usability gate tests
    /// (kuluu-268h). Item ids pinned against vendor/server/sql:
    /// 4112 = potion (consumable), 15840 = kupofried's ring (charged
    /// equipment), 13327 = silver earring (plain equipment, no activation).
    fn slot_snapshot(container: u8, item_no: u16, locked: bool) -> kuluu_snapshot::SceneSnapshot {
        kuluu_snapshot::SceneSnapshot {
            containers: vec![kuluu_snapshot::ContainerView {
                id: container,
                capacity: 30,
                items: vec![kuluu_snapshot::InventoryItem {
                    container,
                    index: 0,
                    item_no,
                    quantity: 1,
                    locked,
                    unselectable: false,
                    lock_flg: 0,
                    charges_remaining: None,
                    next_use_vana_ts: None,
                    use_delay_end_vana_ts: None,
                    ready: None,
                    bazaar_price: 0,
                }],
            }],
            ..Default::default()
        }
    }

    fn only_slot(snap: &kuluu_snapshot::SceneSnapshot) -> &kuluu_snapshot::InventoryItem {
        &snap.containers[0].items[0]
    }

    /// Consumables fire from LOC_INVENTORY and LOC_TEMPITEMS only
    /// (0x037 → CState container check).
    #[test]
    fn consumable_usable_from_inventory_and_tempitems_only() {
        use ffxi_proto::map::container as c;
        for (container, expect) in [
            (c::LOC_INVENTORY, true),
            (c::LOC_TEMPITEMS, true),
            (c::LOC_MOGSAFE, false),
            (c::LOC_STORAGE, false),
            (c::LOC_WARDROBE, false),
        ] {
            let snap = slot_snapshot(container, 4112, false);
            assert_eq!(
                item_usable_now(&snap, only_slot(&snap)),
                expect,
                "potion in container {container}"
            );
        }
    }

    /// Locked (bazaar/linkshell-reserved) consumables are rejected by the
    /// server, so the menu must not offer them.
    #[test]
    fn locked_consumable_is_not_usable() {
        use ffxi_proto::map::container as c;
        let snap = slot_snapshot(c::LOC_INVENTORY, 4112, true);
        assert!(!item_usable_now(&snap, only_slot(&snap)));
    }

    /// Charged equipment (kupofried's ring) is usable only while equipped:
    /// locked slot + mirrored in SceneSnapshot::equipped.
    #[test]
    fn charged_equipment_usable_only_while_equipped() {
        use ffxi_proto::map::container as c;
        let mut snap = slot_snapshot(c::LOC_INVENTORY, 15840, true);
        snap.equipped[13] = Some(15840);
        assert!(item_usable_now(&snap, only_slot(&snap)));

        // Sitting unequipped in the bag: not usable.
        let unequipped = slot_snapshot(c::LOC_INVENTORY, 15840, false);
        assert!(!item_usable_now(&unequipped, only_slot(&unequipped)));

        // Equipped but stored via a non-wardrobe container: not usable.
        let mut stored = slot_snapshot(c::LOC_MOGSAFE, 15840, true);
        stored.equipped[13] = Some(15840);
        assert!(!item_usable_now(&stored, only_slot(&stored)));
    }

    /// Plain equipment (no item_usable entry) never appears, even equipped.
    #[test]
    fn plain_equipment_is_never_usable() {
        use ffxi_proto::map::container as c;
        let mut snap = slot_snapshot(c::LOC_INVENTORY, 13327, true);
        snap.equipped[11] = Some(13327);
        assert!(!item_usable_now(&snap, only_slot(&snap)));
    }

    #[test]
    fn usable_item_rows_keep_slot_order() {
        use ffxi_proto::map::container as c;
        // Potions before the Antidote in the publication, as an id sort would also place them.
        let mut snap = slot_snapshot(c::LOC_INVENTORY, 4112, false);
        let mut potion = *only_slot(&snap);
        potion.index = 9;
        let mut antidote = potion;
        antidote.index = 6;
        antidote.item_no = 4148;
        snap.containers[0].items = vec![potion, antidote];
        let labels: Vec<_> = usable_item_rows(&snap)
            .into_iter()
            .map(|row| row.label)
            .collect();
        assert_eq!(labels, ["Antidote", "Potion"]);
    }

    /// ref-sh14 (party member targeted) lists Wind Crystal, Hare Meat and Wind
    /// Crystal out of 16 carried items. Both are self-only items, so the list
    /// does not depend on the target; the provider takes no target at all.
    #[test]
    fn usable_list_keeps_self_only_items_for_any_target() {
        let mut held: Vec<(u8, u16)> = (1..=13).map(|i| (i, 16534)).collect();
        held[3].1 = 4098;
        held[6].1 = 4358;
        held[9].1 = 4098;
        let snap = bag(30, &held);
        for item_no in [4098, 4358] {
            let info = ffxi_vocab::item_usable::lookup(item_no).expect("usable");
            assert_eq!(
                info.valid_targets,
                ffxi_vocab::valid_target::TargetFlags::SELF
            );
        }
        let labels: Vec<_> = usable_item_rows(&snap)
            .into_iter()
            .map(|row| row.label)
            .collect();
        assert_eq!(labels.len(), 3, "{labels:?}");
        assert_eq!(labels[0], labels[2]);
    }

    /// The quick-menu Items rows fire Use directly and skip unusable slots;
    /// any_usable_item gates the entry itself.
    #[test]
    fn usable_item_rows_fire_use_directly() {
        use ffxi_proto::map::container as c;
        let snap = slot_snapshot(c::LOC_INVENTORY, 4112, false);
        let rows = usable_item_rows(&snap);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(matches!(
            rows[0].action,
            DynamicMenuAction::UseItem {
                container: c::LOC_INVENTORY,
                index: 0,
                item_no: 4112,
            }
        ));
        assert!(any_usable_item(&snap));

        let safe = slot_snapshot(c::LOC_MOGSAFE, 4112, false);
        assert!(usable_item_rows(&safe).is_empty());
        assert!(!any_usable_item(&safe));
    }

    fn bag(capacity: u16, items: &[(u8, u16)]) -> kuluu_snapshot::SceneSnapshot {
        use ffxi_proto::map::container as c;
        let mut snap = kuluu_snapshot::SceneSnapshot::default();
        snap.containers.push(kuluu_snapshot::ContainerView {
            id: c::LOC_INVENTORY,
            capacity,
            items: items
                .iter()
                .map(|&(index, item_no)| kuluu_snapshot::InventoryItem {
                    container: c::LOC_INVENTORY,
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
                })
                .collect(),
        });
        snap
    }

    #[test]
    fn a_lot_names_the_lowest_empty_bag_slot_or_refuses() {
        // Slot 0 is gil; 1 and 2 are taken, so the lot names 3.
        let snap = bag(5, &[(0, 65535), (1, 4358), (2, 16534)]);
        assert_eq!(treasure_lot_slot(&snap, 4358), Ok(3));
        let full = bag(2, &[(1, 4358), (2, 16534)]);
        assert_eq!(
            treasure_lot_slot(&full, 4358),
            Err(LotRefusal::InventoryFull),
            "a partial stack is not space"
        );
        let rare = (1..u16::MAX)
            .find(|&id| ffxi_vocab::item_flags::lookup(id) & ffxi_vocab::item_flags::RARE != 0)
            .expect("the item table names a Rare item");
        let held = bag(5, &[(1, rare)]);
        assert_eq!(treasure_lot_slot(&held, rare), Err(LotRefusal::AlreadyHeld));
    }

    #[test]
    fn pool_rows_follow_slot_order_and_carry_the_item() {
        let mut snap = kuluu_snapshot::SceneSnapshot::default();
        for (slot, item_id, name) in [(3, 4358, "Hare Meat"), (0, 856, "Rabbit Hide")] {
            snap.treasure_pool.push(kuluu_snapshot::TreasurePoolSlot {
                slot,
                item_id,
                item_name: name.into(),
                ..Default::default()
            });
        }
        let rows = treasure_pool_rows(&snap);
        assert_eq!(rows[0].label, "Rabbit Hide");
        assert_eq!(rows[1].action.item_no(), Some(4358));
        assert_eq!(
            rows[1].action,
            DynamicMenuAction::TreasureSlot {
                slot: 3,
                item_no: 4358
            }
        );
    }
}

#[cfg(test)]
mod equipment_storage_tests {
    use super::*;

    #[test]
    fn equipment_full_list_builds_selection_actions_and_keeps_filtered_lists_separate() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<crate::hud::item_detail::SortOptions>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<DynamicMenu>()
            .init_resource::<InputMode>()
            .add_systems(Update, refresh_dynamic_menu_rows);
        app.world_mut().resource_mut::<kuluu_render_core::snapshot::SceneState>().snapshot.containers = vec![kuluu_snapshot::ContainerView {
            id: 0, capacity: 30,
            items: [13454, 16534, 4112].into_iter().enumerate().map(|(index, item_no)| {
                serde_json::from_value(serde_json::json!({"container":0,"index":index+1,"item_no":item_no,"quantity":1})).unwrap()
            }).collect(),
        }];
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.push(MenuKind::EquipInventory);
        app.insert_resource(InputMode::Menu(stack.clone()));
        app.update();
        let rows = &app.world().resource::<DynamicMenu>().rows;
        assert_eq!(
            rows.iter()
                .map(|row| row.action.item_no().unwrap())
                .collect::<Vec<_>>(),
            [16534, 13454]
        );
        assert!(rows
            .iter()
            .all(|row| matches!(row.action, DynamicMenuAction::SelectEquipmentItem { .. })));
        stack.current_mut().unwrap().kind = MenuKind::EquipSlot(14);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        let rows = &app.world().resource::<DynamicMenu>().rows;
        assert_eq!(rows.len(), 1);
        assert!(matches!(
            rows[0].action,
            DynamicMenuAction::EquipItem {
                item_no: 13454,
                equip_slot: 14,
                ..
            }
        ));
    }

    #[test]
    fn equipment_cursor_clamps_after_fresh_rows_and_survives_selector_refresh() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<crate::hud::item_detail::SortOptions>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<DynamicMenu>()
            .init_resource::<InputMode>()
            .add_systems(Update, refresh_dynamic_menu_rows);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.equipment_cursor = 3;
        stack.push(MenuKind::EquipSlot(2));
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
            panic!("equipment menu");
        };
        assert_eq!(stack.current().unwrap().cursor, 0);
        stack.pop();
        stack.push(MenuKind::EquipSlot(0));
        assert_eq!(stack.current().unwrap().cursor, 0);
        stack.push(MenuKind::EquipmentStorage);
        stack.current_mut().unwrap().cursor = 8;
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("storage selector");
        };
        assert_eq!(stack.current().unwrap().cursor, 8);
    }

    #[test]
    fn equipment_order_ignores_labels_slots_and_items_manual_order() {
        use kuluu_snapshot::{ContainerView, InventoryItem, SceneSnapshot};
        let item = |container, index, item_no| InventoryItem {
            container,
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
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<crate::hud::item_detail::SortOptions>()
            .init_resource::<crate::hud::item_screen::ItemScreenContainer>()
            .init_resource::<DynamicMenu>()
            .init_resource::<InputMode>()
            .add_systems(Update, refresh_dynamic_menu_rows);
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot = SceneSnapshot {
            containers: vec![
                ContainerView {
                    id: 0,
                    capacity: 30,
                    items: vec![item(0, 5, 16534), item(0, 10, 16535), item(0, 11, 16448)],
                },
                ContainerView {
                    id: 8,
                    capacity: 80,
                    items: vec![item(8, 1, 16534), item(8, 2, 16535), item(8, 3, 16448)],
                },
            ],
            ..default()
        };
        app.world_mut()
            .resource_mut::<crate::hud::item_detail::SortOptions>()
            .order = vec![10, 11, 5];
        for (container, slots) in [(0, [11, 5, 10]), (8, [3, 1, 2])] {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Equipment);
            stack.equipment_cursor = 99;
            stack.push(MenuKind::EquipSlot(0));
            stack.equipment_container = container;
            *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
            app.update();
            let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
                panic!("equipment menu");
            };
            assert_eq!(stack.current().unwrap().cursor, 3);
            let rows = app.world().resource::<DynamicMenu>();
            for (cursor, (item_no, index)) in
                [16448, 16534, 16535].into_iter().zip(slots).enumerate()
            {
                assert_eq!(
                    entry_action(MenuKind::EquipSlot(0), cursor + 1, rows),
                    Some(DynamicMenuAction::EquipItem {
                        container,
                        container_index: index,
                        equip_slot: 0,
                        item_no,
                    })
                );
            }
        }
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Items);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        assert_eq!(
            app.world()
                .resource::<DynamicMenu>()
                .rows
                .iter()
                .filter_map(item_row_slot)
                .collect::<Vec<_>>(),
            [10, 11, 5]
        );
    }

    #[test]
    fn header_has_no_equip_action_and_items_keep_their_container() {
        let action = DynamicMenuAction::EquipItem {
            container: 16,
            container_index: 4,
            equip_slot: 0,
            item_no: 16534,
        };
        let dynamic = DynamicMenu {
            rows: vec![DynamicMenuRow {
                label: "Onion Sword".into(),
                action,
            }],
            ..Default::default()
        };
        let kind = MenuKind::EquipSlot(0);
        assert_eq!(entry_count(kind, &dynamic, false), 2);
        assert_eq!(entry_label(kind, 0, &dynamic), "Storage Options");
        assert_eq!(entry_action(kind, 0, &dynamic), None);
        assert_eq!(entry_action(kind, 1, &dynamic), Some(action));
        assert_eq!(entry_action(kind, 2, &dynamic), None);
        assert_eq!(entry_count(kind, &DynamicMenu::default(), false), 1);
    }

    #[test]
    fn bag_survives_slot_cancel_and_resets_on_equipment_exit() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.push(MenuKind::EquipSlot(0));
        stack.equipment_container = 16;
        stack.push(MenuKind::EquipmentStorage);
        stack.pop();
        assert_eq!(stack.equipment_container, 16);
        stack.pop();
        assert_eq!(stack.equipment_container, 16);
        stack.pop();
        assert_eq!(stack.equipment_container, 0);
    }
}
