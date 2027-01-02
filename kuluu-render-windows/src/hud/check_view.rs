//! The /check window for a PC target. A private-server client (horizonxi-2023) draws a compact window — a
//! 4x4 equipment grid over a View Wares entry — with the target's name and jobs in
//! the top menu bar and the focused slot's item card in a panel underneath;
//! an unverified lead with no pinned-executable observation; notes in
//! (untracked note vanilla-menu-spec.md,
//! "`/check` on a player → wares + gear").
//!
//! The grid layout is [`equipment_screen::EQUIP_GRID`] — the same one our own
//! Equipment window uses, since both windows show the same 16 SAVE_EQUIP_KIND
//! slots and must not drift apart.

use crate::hud::style::{self, pt};
use crate::hud::tinted_text::{add_tinted_text, write_game_text, TintedText};
use bevy::prelude::*;

use crate::hud::chrome::menu_frame;
use crate::hud::detail_badges::{spawn_title_row, DetailBadges, TitleInset};
use crate::hud::equipment_screen::EQUIP_GRID;
use crate::hud::exchange_panes::{self, CELL_PX, GAP_PX};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_grid::slot_name_style;
use crate::hud::item_ui::{self, text_font, theme, transparent_placeholder};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_cell_art::{self, MenuCellArt, MenuCellCursor, MenuCellFocus};
use crate::hud::menu_list::{self, MenuList, MenuListSet};
use kuluu_render_core::equip_slot::EquipmentIndex;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;

#[derive(Resource, Debug, Clone, Default)]
pub struct CheckTarget {
    pub open: bool,
    pub target_id: Option<u32>,
    /// Grid cursor, as an [`EquipmentIndex`] discriminant.
    pub slot: u8,
    /// Focus sits on View Wares rather than on the grid.
    pub on_wares: bool,
    caller: Option<kuluu_render_ui::input_mode::MenuStack>,
}

impl CheckTarget {
    /// The window opens with the cursor on View Wares whenever the cursor can
    /// take that entry (see [`wares_focusable`]).
    pub fn open(&mut self, target_id: u32, wares_focusable: bool) {
        *self = Self {
            open: true,
            target_id: Some(target_id),
            slot: if wares_focusable {
                EquipmentIndex::Back
            } else {
                EquipmentIndex::Main
            } as u8,
            on_wares: wares_focusable,
            caller: None,
        };
    }

    pub fn open_from_commands(
        &mut self,
        target_id: u32,
        wares_focusable: bool,
        caller: &kuluu_render_ui::input_mode::MenuStack,
    ) {
        self.open(target_id, wares_focusable);
        self.caller = Some(caller.clone());
    }

    pub fn cancel(&mut self) -> kuluu_render_ui::input_mode::InputMode {
        let caller = self.caller.take();
        self.close();
        caller.map_or(
            kuluu_render_ui::input_mode::InputMode::World,
            kuluu_render_ui::input_mode::InputMode::Menu,
        )
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// Move the cursor. A row wraps sideways. Up from the top row and Down from the bottom row
    /// reach View Wares when the cursor can take it, and stay put otherwise. The button leads to
    /// the bottom or the top of the first column (docs/charts/ui-menus-cursor-ends.md).
    pub fn move_focus(&mut self, dx: i32, dy: i32, wares_focusable: bool) {
        let bottom = EQUIP_GRID.len() - 1;
        if self.on_wares {
            if dy != 0 {
                self.on_wares = false;
                self.slot = EQUIP_GRID[if dy < 0 { bottom } else { 0 }][0] as u8;
            }
            return;
        }
        let edge = match dy {
            0 => None,
            _ if dy < 0 => Some(EQUIP_GRID[0]),
            _ => Some(EQUIP_GRID[bottom]),
        };
        if edge.is_some_and(|row| row.iter().any(|&slot| slot as u8 == self.slot)) {
            self.on_wares = wares_focusable;
            return;
        }
        let row = EQUIP_GRID
            .iter()
            .find(|row| row.iter().any(|&slot| slot as u8 == self.slot));
        self.slot = match row {
            Some(row) if dy == 0 => {
                crate::hud::equipment_screen::step_among(&row.map(|slot| slot as u8), self.slot, dx)
            }
            _ => crate::hud::equipment_screen::grid_move(self.slot, dx, dy),
        };
    }
}

const SHELL_ICON_SIZE: crate::hud::style::Length = crate::hud::style::Length::points(16.0);
/// Stand-in while the checked entity is not (or no longer) in the scene.
const UNKNOWN_NAME: &str = "???";
const GRID_COL_PX: f32 = 176.0;
/// The four equipment cells of a row with the gaps between them.
const GRID_WIDTH_PX: f32 = 4.0 * CELL_PX + 3.0 * GAP_PX;
/// The focused item card under the window, as wide as the reference frame.
const CARD_PX: f32 = 360.0;
/// The Ballista team words that show chevrons, for the checked player and for
/// the local one (observation: bead kuluu-next-f6s0.27.2.6).
const BALLISTA_TEAMS: std::ops::RangeInclusive<u16> = 2..=6;
/// Side of the generated chevron and star marks, in texels.
const MARK_TEXELS: u32 = 16;
/// The empty slot box in the item card (reference Check item-card frame).
const DETAIL_ICON_PX: f32 = 24.0;
/// The bazaar message bar over the chat log (reference manual Check frame).
const MESSAGE_BAR_WIDTH_PX: f32 = 368.0;
const MESSAGE_BAR_MIN_HEIGHT_PX: f32 = 52.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CheckRole {
    Linkshell,
    Chevrons,
    Message,
    CellLabel(EquipmentIndex),
    DetailName,
    DetailRow(usize),
}

/// This screen's item detail badge row (kuluu-next-zdd.14.3).
#[derive(Component)]
pub(crate) struct CheckDetailBadges;

#[derive(Component, Clone, Copy)]
pub(crate) struct CheckText(CheckRole);

#[derive(Clone, Copy, PartialEq, Eq)]
enum IconSlot {
    Cell(EquipmentIndex),
    Linkshell,
    /// The generated marks of the Ballista chevron row.
    Chevron,
    ChevronMark,
    Detail,
}

/// Which of the owned Ballista marks a texture draws.
#[derive(Clone, Copy)]
enum Mark {
    Chevron,
    Star,
}

impl Mark {
    /// Whether the texel at `(x, y)` of a [`MARK_TEXELS`] square is painted.
    fn covers(self, x: f32, y: f32) -> bool {
        let side = MARK_TEXELS as f32;
        let (dx, dy) = (x + 0.5 - side / 2.0, y + 0.5 - side / 2.0);
        match self {
            // Two stacked upward chevrons.
            Mark::Chevron => [-4.0, 2.0].into_iter().any(|lift| {
                let edge = dy - lift - (dx.abs() * 0.75 - 2.0);
                dx.abs() <= side * 0.42 && (0.0..3.0).contains(&edge)
            }),
            // A five-point star as a polar radius between the two point rings.
            Mark::Star => {
                const POINTS: f32 = 5.0;
                let sector = std::f32::consts::TAU / POINTS;
                let angle = dx.atan2(-dy).rem_euclid(sector);
                let off = (angle - sector / 2.0).abs() / (sector / 2.0);
                let radius = side * (0.22 + 0.26 * off);
                dx.hypot(dy) <= radius
            }
        }
    }

    fn image(self) -> Image {
        let data = (0..MARK_TEXELS)
            .flat_map(|y| (0..MARK_TEXELS).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let alpha = if self.covers(x as f32, y as f32) {
                    u8::MAX
                } else {
                    0
                };
                [u8::MAX, u8::MAX, u8::MAX, alpha]
            })
            .collect();
        Image::new(
            bevy::render::render_resource::Extent3d {
                width: MARK_TEXELS,
                height: MARK_TEXELS,
                depth_or_array_layers: 1,
            },
            bevy::render::render_resource::TextureDimension::D2,
            data,
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            bevy::asset::RenderAssetUsages::default(),
        )
    }
}

/// The checked player's chevron block when the window shows it: the window is
/// open on that player and both players are on a Ballista team. The row takes
/// the linkshell line's place.
fn chevron_row(
    target: &CheckTarget,
    check: Option<&kuluu_snapshot::CheckResult>,
    own_team: Option<u8>,
) -> Option<kuluu_snapshot::CheckBallista> {
    let target_id = target.target_id.filter(|_| target.open)?;
    let ballista = check.filter(|c| c.target_id == target_id)?.ballista?;
    let own = u16::from(own_team?);
    (BALLISTA_TEAMS.contains(&ballista.team) && BALLISTA_TEAMS.contains(&own)).then_some(ballista)
}

fn own_team(snap: &kuluu_snapshot::SceneSnapshot) -> Option<u8> {
    snap.entities
        .iter()
        .find(|e| Some(e.id) == snap.self_char_id)
        .map(|e| e.char_flags.allegiance)
}

#[derive(Component, Clone, Copy)]
pub(crate) struct CheckIcon(IconSlot);

#[derive(Component, Clone, Copy)]
pub(crate) struct CheckCellFrame(EquipmentIndex);

#[derive(Component)]
pub(crate) struct CheckWaresButton;

#[derive(Component)]
pub struct CheckView;

/// The focused slot's item card under the grid.
#[derive(Component)]
pub(crate) struct CheckDetailCard;

/// The target's bazaar message bar over the chat log, shown on View Wares.
#[derive(Component)]
pub(crate) struct CheckMessageBar;

/// Draws the /check window from [`CheckTarget`]. The HUD keeps the target
/// and the input owner opens and closes it, so omitting this plugin leaves
/// /check routing intact with no window.
pub struct CheckViewPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl CheckViewPresentationPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for CheckViewPresentationPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.add_systems(self.spawn_schedule, spawn_check_view)
            .add_systems(Update, update_check_view.before(MenuListSet));
    }
}

pub(crate) fn spawn_check_view(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = transparent_placeholder(&mut images);

    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            CheckView,
            crate::hud::item_screen::CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            Node {
                row_gap: pt(6.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                display: Display::None,
                ..default()
            },
            GlobalZIndex(item_ui::WINDOW_Z),
        ))
        .with_children(|root| {
            // The window itself: the 4x4 slot grid over the View Wares entry.
            let (mut n, bg, bd) = menu_frame();
            n.width = pt(GRID_COL_PX);
            root.spawn((n, bg, bd)).with_children(|p| {
                // One grid-wide column in the middle of the card: View Wares
                // centres under the grid and the linkshell line starts at its
                // left edge.
                p.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_self: AlignSelf::Center,
                    width: pt(GRID_WIDTH_PX),
                    row_gap: pt(GAP_PX),
                    ..default()
                })
                .with_children(|p| {
                    p.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: pt(GAP_PX),
                        ..default()
                    })
                    .with_children(|grid| {
                        for row in EQUIP_GRID.iter() {
                            grid.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: pt(GAP_PX),
                                ..default()
                            })
                            .with_children(|line| {
                                for &slot in row.iter() {
                                    spawn_check_cell(line, slot, placeholder.clone());
                                }
                            });
                        }
                    });
                    p.spawn((
                        CheckWaresButton,
                        view_wares_button(false),
                        Node {
                            align_self: AlignSelf::Center,
                            ..menu_list::fitted_pill_node()
                        },
                    ))
                    .with_children(|list| menu_list::spawn_slots(list, 1, |_, _| {}));
                    p.spawn(Node {
                        align_items: AlignItems::Center,
                        column_gap: crate::hud::style::space::GUTTER.val(),
                        ..default()
                    })
                    .with_children(|row| {
                        row.spawn((
                            CheckIcon(IconSlot::Linkshell),
                            Node {
                                width: SHELL_ICON_SIZE.val(),
                                height: SHELL_ICON_SIZE.val(),
                                display: Display::None,
                                ..default()
                            },
                            ImageNode::new(placeholder.clone()),
                        ));
                        spawn_text(row, CheckRole::Linkshell, 13.0, theme::TEXT);
                        spawn_mark(
                            row,
                            IconSlot::Chevron,
                            images.add(Mark::Chevron.image()),
                            theme::CHECK_CHEVRON_MARK,
                        );
                        spawn_text(row, CheckRole::Chevrons, 13.0, theme::TEXT);
                        spawn_mark(
                            row,
                            IconSlot::ChevronMark,
                            images.add(Mark::Star.image()),
                            theme::CHECK_STAR_MARK,
                        );
                    });
                });
            });

            // The focused grid slot's item card sits beneath the window.
            let (mut n, bg, bd) = menu_frame();
            n.width = pt(CARD_PX);
            n.min_height = pt(MESSAGE_BAR_MIN_HEIGHT_PX);
            root.spawn((CheckDetailCard, n, bg, bd)).with_children(|p| {
                p.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexStart,
                    column_gap: pt(6.0),
                    ..default()
                })
                .with_children(|h| {
                    h.spawn((
                        CheckIcon(IconSlot::Detail),
                        Node {
                            width: pt(DETAIL_ICON_PX),
                            height: pt(DETAIL_ICON_PX),
                            flex_shrink: 0.0,
                            display: Display::None,
                            ..default()
                        },
                        ImageNode::new(placeholder.clone()),
                    ));
                    h.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        min_width: pt(0.0),
                        ..default()
                    })
                    .with_children(|t| {
                        spawn_title_row(t, TitleInset::MENU, CheckDetailBadges, |title| {
                            spawn_text(title, CheckRole::DetailName, 14.0, theme::TITLE);
                        });
                        for i in 0..style::DETAIL_ROWS_COMPACT {
                            spawn_text(t, CheckRole::DetailRow(i), 12.0, theme::TEXT);
                        }
                    });
                });
            });
        });

    // The target's bazaar message stands on the chat log while View Wares is
    // focused. It is drawn empty when the target has no message.
    let (mut n, bg, bd) = menu_frame();
    n.width = pt(MESSAGE_BAR_WIDTH_PX);
    n.min_height = pt(MESSAGE_BAR_MIN_HEIGHT_PX);
    n.flex_direction = FlexDirection::Column;
    n.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            CheckMessageBar,
            HudPlace::at(HudRegion::AboveChat),
            n,
            bg,
            bd,
            GlobalZIndex(item_ui::WINDOW_Z),
        ))
        .with_children(|p| {
            spawn_text(p, CheckRole::Message, 13.0, theme::TEXT);
        });
}

/// The View Wares pill. Its label keeps the same room at both ends.
fn view_wares_button(focused: bool) -> menu_list::MenuList {
    menu_list::centered_pill_button("View Wares", focused)
}

/// One equipment slot: the slot's name under its item's icon.
fn spawn_check_cell(line: &mut ChildSpawnerCommands, slot: EquipmentIndex, icon: Handle<Image>) {
    let node = exchange_panes::cell_node();
    menu_cell_art::spawn_menu_cell(
        line,
        CheckCellFrame(slot),
        MenuCellArt::Slot,
        node,
        |cell| {
            cell.spawn((
                CheckText(CheckRole::CellLabel(slot)),
                Text::new(slot.abbr()),
                text_font(10.0),
                slot_name_style(),
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
            ));
            cell.spawn((
                CheckIcon(IconSlot::Cell(slot)),
                Node {
                    width: pt(CELL_PX - 2.0),
                    height: pt(CELL_PX - 2.0),
                    flex_shrink: 0.0,
                    display: Display::None,
                    ..default()
                },
                ImageNode::new(icon),
            ));
        },
    );
}

fn spawn_mark(p: &mut ChildSpawnerCommands, slot: IconSlot, image: Handle<Image>, tint: Color) {
    p.spawn((
        CheckIcon(slot),
        Node {
            width: SHELL_ICON_SIZE.val(),
            height: SHELL_ICON_SIZE.val(),
            display: Display::None,
            ..default()
        },
        ImageNode::new(image).with_color(tint),
    ));
}

fn spawn_text(p: &mut ChildSpawnerCommands, role: CheckRole, size: f32, color: Color) {
    style::spawn_text(p, CheckText(role), size, color).insert((
        Node {
            display: Display::None,
            ..default()
        },
        TintedText::default(),
    ));
}

/// Everything the window renders, resolved once per update from the snapshot.
struct CheckModel<'a> {
    check: Option<&'a kuluu_snapshot::CheckResult>,
    chevrons: Option<kuluu_snapshot::CheckBallista>,
    message: Option<&'a str>,
    /// View Wares is drawn lit rather than grey.
    wares_lit: bool,
}

/// The checked PC's name as the scene knows it; the 0x0C9/0x0CA answers carry
/// no name the window can trust on their own.
pub fn target_name(snap: &kuluu_snapshot::SceneSnapshot, target_id: u32) -> String {
    snap.entities
        .iter()
        .find(|e| e.id == target_id)
        .and_then(|e| e.name.clone())
        .unwrap_or_else(|| UNKNOWN_NAME.to_string())
}

/// Whether the cursor can take View Wares for `target_id`: on a check of any
/// player, whether or not that player sells anything. The player's own check
/// opens on it too (reference observations:
/// docs/check-comment-and-assist-delivery-paired-observations-implement-0e8f-w58-20261224.json,
/// docs/observe-check-self-rod-shadow-implement-084c-w628-20261226.json).
/// Shared with the input layer so the rendered state and the cursor cannot
/// disagree.
pub fn wares_focusable(snap: &kuluu_snapshot::SceneSnapshot, target_id: u32) -> bool {
    has_wares(snap, target_id)
        || snap.self_char_id == Some(target_id)
        || snap
            .entities
            .iter()
            .any(|e| e.id == target_id && e.kind == kuluu_snapshot::EntityKind::Pc)
}

/// Whether View Wares is drawn lit. Another player's entry is lit whenever the
/// cursor can take it. The player's own is grey until an item is priced, which
/// the inventory slots tell; the own nameplate flag may not.
fn wares_lit(snap: &kuluu_snapshot::SceneSnapshot, target_id: u32) -> bool {
    if snap.self_char_id != Some(target_id) {
        return wares_focusable(snap, target_id);
    }
    has_wares(snap, target_id)
        || snap
            .containers
            .iter()
            .flat_map(|container| &container.items)
            .any(|item| item.bazaar_price > 0)
}

/// Whether confirming View Wares has a wares list to open: the target's
/// nameplate bazaar flag, which LSB sets from `PChar->hasBazaar()`, that is
/// from any priced inventory slot (server contract:
/// vendor/server/src/map/packets/char_update.cpp
/// CCharUpdatePacket::updateWith).
pub fn has_wares(snap: &kuluu_snapshot::SceneSnapshot, target_id: u32) -> bool {
    snap.entities
        .iter()
        .any(|e| e.id == target_id && e.char_flags.bazaar)
}

fn model<'a>(target: &CheckTarget, snap: &'a kuluu_snapshot::SceneSnapshot) -> CheckModel<'a> {
    let target_id = target.target_id.unwrap_or_default();
    let name = target_name(snap, target_id);
    // 0x0CA carries only the target's name, so it is only theirs if it matches.
    let message = snap
        .check_message
        .as_ref()
        .filter(|m| m.name == name)
        .map(|m| m.message.trim())
        .filter(|m| !m.is_empty());
    CheckModel {
        check: snap.check.as_ref().filter(|c| c.target_id == target_id),
        chevrons: chevron_row(target, snap.check.as_ref(), own_team(snap)),
        message,
        wares_lit: wares_lit(snap, target_id),
    }
}

#[allow(clippy::too_many_arguments)]
fn update_check_view(
    target: Res<CheckTarget>,
    mode: Res<InputMode>,
    state: Res<SceneState>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut badges_q: Query<&mut DetailBadges, With<CheckDetailBadges>>,
    mut view_q: Query<
        &mut Node,
        (
            With<CheckView>,
            Without<CheckText>,
            Without<CheckIcon>,
            Without<CheckWaresButton>,
            Without<CheckDetailCard>,
            Without<CheckMessageBar>,
        ),
    >,
    mut card_q: Query<
        &mut Node,
        (
            With<CheckDetailCard>,
            Without<CheckView>,
            Without<CheckText>,
            Without<CheckIcon>,
            Without<CheckMessageBar>,
        ),
    >,
    mut bar_q: Query<
        &mut Node,
        (
            With<CheckMessageBar>,
            Without<CheckView>,
            Without<CheckDetailCard>,
            Without<CheckText>,
            Without<CheckIcon>,
        ),
    >,
    mut text_q: Query<
        (
            &CheckText,
            &mut Text,
            Option<&mut TintedText>,
            &mut TextColor,
            &mut Node,
        ),
        (Without<CheckView>, Without<CheckIcon>),
    >,
    mut icon_q: Query<(&CheckIcon, &mut Node, &mut ImageNode), Without<CheckView>>,
    mut cell_q: Query<(&CheckCellFrame, &mut MenuCellFocus, &mut MenuCellCursor)>,
    mut wares_q: Query<&mut MenuList, With<CheckWaresButton>>,
    mut card_page: Option<ResMut<crate::hud::item_detail::WindowCardPage>>,
) {
    let (Ok(mut view_node), Ok(mut card_node), Ok(mut bar_node)) =
        (view_q.single_mut(), card_q.single_mut(), bar_q.single_mut())
    else {
        return;
    };
    // The reference replaces the Check window with the wares list while the
    // bazaar is browsed (reference wares frame).
    let Some(_) = target
        .target_id
        .filter(|_| target.open && !matches!(*mode, InputMode::Bazaar))
    else {
        if view_node.display != Display::None {
            view_node.display = Display::None;
        }
        if card_node.display != Display::None {
            card_node.display = Display::None;
        }
        if bar_node.display != Display::None {
            bar_node.display = Display::None;
        }
        // A hidden list must not keep the pointer.
        if let Ok(mut wares) = wares_q.single_mut() {
            wares.set_if_neq(MenuList::default());
        }
        // The shared pointer follows any cell that still asks for it.
        for (.., mut cursor) in cell_q.iter_mut() {
            if *cursor != MenuCellCursor::Hidden {
                *cursor = MenuCellCursor::Hidden;
            }
        }
        return;
    };
    let show = |shown: bool| {
        if shown {
            Display::Flex
        } else {
            Display::None
        }
    };
    if view_node.display != Display::Flex {
        view_node.display = Display::Flex;
    }
    let card_want = show(!target.on_wares);
    if card_node.display != card_want {
        card_node.display = card_want;
    }
    let bar_want = show(target.on_wares);
    if bar_node.display != bar_want {
        bar_node.display = bar_want;
    }

    let snap = &state.snapshot;
    let m = model(&target, snap);
    let focused_slot = EquipmentIndex::from_index(target.slot).unwrap_or(EquipmentIndex::Main);
    let equipped = |slot: EquipmentIndex| -> Option<u16> {
        m.check
            .and_then(|c| c.equipped.get(slot as usize).copied().flatten())
    };
    let focused_item = equipped(focused_slot);
    let (detail_name, detail_rows) = item_ui::focus_detail_page(
        focused_item,
        item_ui::ItemInstance::InventoryItem,
        snap,
        &dat_root,
        &mut icon_cache,
        card_page.as_deref_mut().map(|page| &mut page.0),
    );
    let mut badge_input = item_ui::badge_input(focused_item, &dat_root, &mut icon_cache);
    if focused_item.is_some() {
        badge_input.augment = m.check.map_or([0, 0], |c| {
            c.equipped_augment_headers[focused_slot as usize]
        });
    }
    for mut badges in &mut badges_q {
        if badges.input != badge_input {
            badges.input = badge_input;
        }
    }

    for (tag, mut text, mut ti, mut color, mut node) in text_q.iter_mut() {
        let (want, want_color, visible) = role_value(
            tag.0,
            &m,
            focused_slot,
            target.on_wares,
            &detail_name,
            &detail_rows,
        );
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if visible {
            write_game_text(&mut text, ti.as_mut(), want);
        }
        if color.0 != want_color {
            color.0 = want_color;
        }
    }

    for (icon, mut node, mut image) in icon_q.iter_mut() {
        if matches!(icon.0, IconSlot::Detail) {
            // The card's slot box stays drawn for an empty slot, with no icon.
            if node.display != Display::Flex {
                node.display = Display::Flex;
            }
            match focused_item
                .filter(|_| !target.on_wares)
                .and_then(|n| icon_cache.ensure(n, &dat_root, &mut images))
            {
                Some(h) => {
                    if image.image != h {
                        image.image = h;
                    }
                    if image.color != Color::WHITE {
                        image.color = Color::WHITE;
                    }
                }
                None => {
                    if image.color != Color::NONE {
                        image.color = Color::NONE;
                    }
                }
            }
            continue;
        }
        if let IconSlot::Chevron | IconSlot::ChevronMark = icon.0 {
            let shown = m
                .chevrons
                .is_some_and(|c| matches!(icon.0, IconSlot::Chevron) || c.second_mark);
            let want = show(shown);
            if node.display != want {
                node.display = want;
            }
            continue;
        }
        let item = match icon.0 {
            IconSlot::Cell(slot) => equipped(slot),
            IconSlot::Linkshell => m
                .check
                .filter(|c| m.chevrons.is_none() && !c.linkshell.is_empty())
                .and_then(|c| {
                    let icon = c.linkshell_icon?;
                    // The item sprite modulates the texture twice. Its neutral alpha is 0x80.
                    let [r, g, b] = icon.rgb.map(|channel| f32::from(channel) * (2.0 / 255.0));
                    image.color = Srgba::rgb(r, g, b).into();
                    Some(icon.item_id)
                }),
            IconSlot::Chevron | IconSlot::ChevronMark | IconSlot::Detail => unreachable!(),
        };
        match item.and_then(|n| icon_cache.ensure(n, &dat_root, &mut images)) {
            Some(h) => {
                if image.image != h {
                    image.image = h;
                }
                if node.display != Display::Flex {
                    node.display = Display::Flex;
                }
            }
            None => {
                if node.display != Display::None {
                    node.display = Display::None;
                }
            }
        }
    }

    for (cell, mut focus, mut cursor) in cell_q.iter_mut() {
        let focused = cell.0 == focused_slot && !target.on_wares;
        if focus.0 != focused {
            focus.0 = focused;
        }
        let want = if focused {
            MenuCellCursor::Framed
        } else {
            MenuCellCursor::Hidden
        };
        if *cursor != want {
            *cursor = want;
        }
    }

    if let Ok(mut wares) = wares_q.single_mut() {
        let mut want = view_wares_button(target.on_wares);
        want.rows[0].enabled = m.wares_lit;
        wares.set_if_neq(want);
    }
}

fn role_value(
    role: CheckRole,
    m: &CheckModel,
    focused_slot: EquipmentIndex,
    on_wares: bool,
    detail_name: &str,
    detail_rows: &[String],
) -> (String, Color, bool) {
    match role {
        CheckRole::Linkshell => match m.check.map(|c| c.linkshell.as_str()).unwrap_or("") {
            ls if ls.is_empty() || m.chevrons.is_some() => (String::new(), theme::TEXT, false),
            ls => (ls.to_owned(), theme::TEXT, true),
        },
        CheckRole::Chevrons => match m.chevrons {
            Some(c) => (format!("x {}", c.chevrons), theme::TEXT, true),
            None => (String::new(), theme::TEXT, false),
        },
        CheckRole::Message => match m.message {
            Some(msg) => (msg.to_string(), theme::TEXT, true),
            None => (String::new(), theme::TEXT, false),
        },
        CheckRole::CellLabel(slot) => {
            let filled = m
                .check
                .and_then(|c| c.equipped.get(slot as usize).copied().flatten())
                .is_some();
            let color = if slot == focused_slot && !on_wares {
                theme::CURSOR
            } else if filled {
                // Retail keeps the label under the icon, dimmed so the icon reads (unverified).
                theme::FAINT
            } else {
                slot_name_style().1 .0
            };
            (slot.abbr().to_string(), color, true)
        }
        CheckRole::DetailName => {
            if detail_name == item_ui::NO_ITEM_PROMPT {
                // An empty slot shows only its box; the reference prints no
                // slot-name placeholder (reference Check item-card frame).
                (String::new(), theme::TITLE, false)
            } else {
                (detail_name.to_string(), theme::TITLE, true)
            }
        }
        CheckRole::DetailRow(i) => match detail_rows.get(i) {
            Some(line) => (line.clone(), theme::TEXT, true),
            None => (String::new(), theme::TEXT, false),
        },
    }
}

/// The job field of a check on a target whose jobs are hidden or not yet
/// received.
pub const UNKNOWN_JOB_RIBBON: &str = "?  ?  ?";

/// `Lv.75 Black Mage / Lv.37 White Mage` — the `Lv.N Job` form is recorded in
/// untracked note vanilla-menu-spec.md
/// ("`/check` on a player → wares + gear"); the ` / Lv.M Sub` half and its
/// spacing are an unverified lead from a private-server client (horizonxi-2023).
pub fn job_ribbon(
    check: Option<&kuluu_snapshot::CheckResult>,
    text: Option<&crate::hud::status_text::StatusText>,
) -> String {
    let job_name = |id: u8| {
        text.and_then(|text| text.job_name(id))
            .or_else(|| ffxi_vocab::job_names::lookup(u16::from(id)))
            .unwrap_or("Adventurer")
    };
    match check {
        Some(c) if c.main_job != 0 => {
            let main = format!("Lv.{} {}", c.main_job_lv, job_name(c.main_job));
            match c.sub_job {
                0 => main,
                sub => format!("{main} / Lv.{} {}", c.sub_job_lv, job_name(sub)),
            }
        }
        // An anonymous target answers with zeroed jobs, and the reference
        // then fills the field with three spaced question marks
        // (docs/social-status-observations.json).
        _ => UNKNOWN_JOB_RIBBON.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_cell_art::BareCell;
    use crate::hud::typography::MenuLabelFace;

    fn target() -> CheckTarget {
        let mut t = CheckTarget::default();
        t.open(1, false);
        t
    }

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<super::CheckView, _>(
            super::spawn_check_view,
        );
    }

    #[test]
    fn every_grid_cell_is_the_shared_cell() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_check_view);
        app.update();
        let world = app.world_mut();
        let mut shared = world.query_filtered::<&CheckCellFrame, With<BareCell>>();
        assert_eq!(shared.iter(world).count(), 16);
    }

    #[test]
    fn an_empty_slot_label_takes_the_shared_slot_name_style() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_check_view);
        app.update();
        let world = app.world_mut();
        let labels: Vec<_> = world
            .query_filtered::<(&CheckText, &TextColor, &TextShadow), With<MenuLabelFace>>()
            .iter(world)
            .filter(|(tag, ..)| matches!(tag.0, CheckRole::CellLabel(_)))
            .map(|(_, color, edge)| (color.0, *edge))
            .collect();
        let (_, color, edge) = slot_name_style();
        assert_eq!(labels, [(color.0, edge); 16]);

        // The update system writes the colour again, so the role keeps it.
        let empty = CheckModel {
            check: None,
            chevrons: None,
            message: None,
            wares_lit: false,
        };
        let (_, drawn, shown) = role_value(
            CheckRole::CellLabel(EquipmentIndex::Head),
            &empty,
            EquipmentIndex::Main,
            false,
            "",
            &[],
        );
        assert_eq!((drawn, shown), (color.0, true));
    }

    #[test]
    fn view_wares_is_sized_from_its_label_and_centred_under_the_grid() {
        assert!(view_wares_button(false).rows[0].centered);
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_check_view);
        app.update();
        let world = app.world_mut();
        let mut wares = world.query_filtered::<(&Node, &ChildOf), With<CheckWaresButton>>();
        let (node, parent) = wares.single(world).unwrap();
        assert_eq!(node.align_self, AlignSelf::Center);
        assert_eq!(node.width, Val::Auto);
        let column = parent.parent();
        let column_node = world.get::<Node>(column).unwrap();
        assert_eq!(
            (column_node.width, column_node.align_self),
            (pt(GRID_WIDTH_PX), AlignSelf::Center)
        );
        // The grid sits in the same column, so it is centred with the pill.
        let mut cells = world.query_filtered::<Entity, With<CheckCellFrame>>();
        let cells: Vec<Entity> = cells.iter(world).collect();
        for cell in cells {
            let line = world.get::<ChildOf>(cell).unwrap().parent();
            let grid = world.get::<ChildOf>(line).unwrap().parent();
            assert_eq!(world.get::<ChildOf>(grid).unwrap().parent(), column);
        }
    }

    #[test]
    fn the_bazaar_comment_is_drawn_white() {
        let m = CheckModel {
            check: None,
            chevrons: None,
            message: Some("Survey goods"),
            wares_lit: true,
        };
        let (_, color, shown) =
            role_value(CheckRole::Message, &m, EquipmentIndex::Main, true, "", &[]);
        assert_eq!((color, shown), (theme::TEXT, true));
    }

    #[test]
    fn a_grid_row_wraps_sideways_and_a_column_stops() {
        let mut t = target();
        t.move_focus(1, 0, false);
        assert_eq!(t.slot, EquipmentIndex::Sub as u8);
        t.move_focus(-1, 0, false);
        assert_eq!(t.slot, EquipmentIndex::Main as u8);
        t.move_focus(-1, 0, false);
        assert_eq!(t.slot, EquipmentIndex::Ammo as u8, "left from the edge");
        t.move_focus(1, 0, false);
        assert_eq!(t.slot, EquipmentIndex::Main as u8, "right from the edge");
        t.move_focus(0, -1, false);
        assert_eq!(t.slot, EquipmentIndex::Main as u8, "up from the top");
    }

    #[test]
    fn wares_is_reachable_below_the_last_row_only_when_enabled() {
        let mut t = target();
        t.slot = EquipmentIndex::Back as u8;
        t.move_focus(0, 1, false);
        assert!(!t.on_wares, "a bazaar-less target has no button");
        assert_eq!(t.slot, EquipmentIndex::Back as u8);

        let mut t = target();
        t.slot = EquipmentIndex::Feet as u8;
        t.move_focus(0, 1, true);
        assert!(t.on_wares);
        t.move_focus(0, 1, true);
        assert!(!t.on_wares);
        assert_eq!(t.slot, EquipmentIndex::Main as u8, "down from the button");
        t.move_focus(0, -1, true);
        assert!(t.on_wares, "up from the top row");
    }

    #[test]
    fn wares_leads_up_to_the_first_slot_of_the_last_row() {
        let mut t = target();
        t.slot = EquipmentIndex::Waist as u8;
        t.move_focus(0, 1, true);
        assert!(t.on_wares);
        t.move_focus(1, 0, true);
        assert!(t.on_wares, "sideways does not leave the button");
        t.move_focus(0, -1, true);
        assert!(!t.on_wares);
        assert_eq!(t.slot, EquipmentIndex::Back as u8);
    }

    #[test]
    fn view_wares_is_live_for_another_player_with_nothing_to_sell() {
        let player = |id, bazaar| {
            let mut entity: kuluu_snapshot::Entity = serde_json::from_value(serde_json::json!({
                "id": id,
                "act_index": 1,
                "kind": "pc",
                "name": null,
                "pos": { "x": 0.0, "y": 0.0, "z": 0.0 },
                "heading": 0,
                "hp_pct": null,
                "bt_target_id": 0,
            }))
            .unwrap();
            entity.char_flags.bazaar = bazaar;
            entity
        };
        let mut npc = player(3, false);
        npc.kind = kuluu_snapshot::EntityKind::Npc;
        let snap = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(4),
            entities: vec![player(1, false), player(2, true), npc, player(4, false)],
            ..default()
        };
        assert_eq!(
            [1, 2, 3, 4].map(|id| wares_focusable(&snap, id)),
            [true, true, false, true]
        );
        assert_eq!(
            [1, 2, 3, 4].map(|id| wares_lit(&snap, id)),
            [true, true, false, false]
        );
        assert_eq!(
            [1, 2, 3, 4].map(|id| has_wares(&snap, id)),
            [false, true, false, false]
        );
    }

    #[test]
    fn a_self_check_opens_on_view_wares_and_lights_it_once_an_item_is_priced() {
        let mut snap = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(4),
            ..default()
        };
        let mut t = CheckTarget::default();
        t.open(4, wares_focusable(&snap, 4));
        assert!(t.on_wares, "the own check opens on View Wares, not on Main");
        assert!(!wares_lit(&snap, 4));
        snap.containers = vec![serde_json::from_value(serde_json::json!({
            "id": 0,
            "capacity": 30,
            "items": [{
                "container": 0,
                "index": 1,
                "item_no": 4096,
                "quantity": 1,
                "bazaar_price": 100,
            }],
        }))
        .unwrap()];
        assert!(wares_lit(&snap, 4));
    }

    #[test]
    fn a_bazaar_target_opens_with_view_wares_already_focused() {
        let mut t = CheckTarget::default();
        t.open(1, true);
        assert!(t.on_wares, "retail parks the cursor on View Wares");
        t.move_focus(0, -1, true);
        assert_eq!(t.slot, EquipmentIndex::Back as u8);
        t.move_focus(0, 1, true);
        assert!(t.on_wares);
        let mut t = CheckTarget::default();
        t.open(1, false);
        assert!(!t.on_wares, "with no bazaar the grid keeps the cursor");
        assert_eq!(t.slot, EquipmentIndex::Main as u8);
    }

    // Scraped LSB job ids (ffxi_vocab::job_names).
    const BLACK_MAGE: u8 = 4;
    const WHITE_MAGE: u8 = 3;

    #[test]
    fn job_ribbon_levels_both_jobs_like_retail() {
        let mut c = kuluu_snapshot::CheckResult {
            target_id: 1,
            equipped: [None; 16],
            main_job: BLACK_MAGE,
            sub_job: WHITE_MAGE,
            main_job_lv: 75,
            sub_job_lv: 37,
            master_lv: 0,
            linkshell: String::new(),
            linkshell_icon: None,
            equipped_augment_headers: [[0, 0]; 16],
            ballista: None,
        };
        assert_eq!(
            job_ribbon(Some(&c), None),
            "Lv.75 Black Mage / Lv.37 White Mage"
        );
        c.sub_job = 0;
        assert_eq!(job_ribbon(Some(&c), None), "Lv.75 Black Mage");
        c.main_job = 18;
        let text = crate::hud::status_text::StatusText {
            jobs: crate::hud::status_text::test_table(&[(18, "Automaton Master")]),
            ..Default::default()
        };
        assert_eq!(job_ribbon(Some(&c), Some(&text)), "Lv.75 Automaton Master");
        assert_eq!(job_ribbon(Some(&c), None), "Lv.75 Puppetmaster");
    }

    #[test]
    fn close_clears_the_target_so_the_window_hides() {
        let mut t = target();
        t.on_wares = true;
        t.close();
        assert!(!t.open);
        assert_eq!(t.target_id, None);
        assert!(!t.on_wares);
    }

    fn ballista_check(team: u16) -> kuluu_snapshot::CheckResult {
        kuluu_snapshot::CheckResult {
            target_id: 1,
            equipped: [None; 16],
            equipped_augment_headers: [[0, 0]; 16],
            main_job: 1,
            sub_job: 0,
            main_job_lv: 75,
            sub_job_lv: 0,
            master_lv: 0,
            linkshell: "Kuluu".into(),
            linkshell_icon: None,
            ballista: Some(kuluu_snapshot::CheckBallista {
                chevrons: 12,
                second_mark: true,
                team,
            }),
        }
    }

    #[test]
    fn chevron_row_replaces_the_linkshell_line_for_two_team_members() {
        let t = target();
        let check = ballista_check(2);
        let m = CheckModel {
            check: Some(&check),
            chevrons: chevron_row(&t, Some(&check), Some(2)),
            message: None,
            wares_lit: false,
        };
        assert_eq!(m.chevrons.map(|c| c.chevrons), Some(12));
        let row = |role| role_value(role, &m, EquipmentIndex::Main, false, "", &[]);
        assert_eq!(row(CheckRole::Chevrons), ("x 12".into(), theme::TEXT, true));
        assert!(!row(CheckRole::Linkshell).2);
        for (own, team) in [(Some(1), 2), (Some(2), 0), (Some(2), 7), (None, 2)] {
            assert_eq!(
                chevron_row(&t, Some(&ballista_check(team)), own),
                None,
                "own {own:?} team {team}"
            );
        }
    }

    #[test]
    fn closing_the_window_drops_the_chevron_row() {
        let mut t = target();
        let check = ballista_check(2);
        assert!(chevron_row(&t, Some(&check), Some(2)).is_some());
        t.close();
        assert_eq!(chevron_row(&t, Some(&check), Some(2)), None);
    }

    #[test]
    fn anonymous_targets_render_the_unknown_job_ribbon() {
        let anon = kuluu_snapshot::CheckResult {
            target_id: 1,
            equipped: [None; 16],
            main_job: 0,
            sub_job: 0,
            main_job_lv: 0,
            sub_job_lv: 0,
            master_lv: 0,
            linkshell: String::new(),
            linkshell_icon: None,
            equipped_augment_headers: [[0, 0]; 16],
            ballista: None,
        };
        assert_eq!(job_ribbon(Some(&anon), None), UNKNOWN_JOB_RIBBON);
        assert_eq!(job_ribbon(None, None), UNKNOWN_JOB_RIBBON);
    }

    /// Draws every line of the item card, as a weapon with a long description
    /// does. A test app has no item DAT to take one from.
    fn describe_at_length(mut texts: Query<(&CheckText, &mut Text, &mut Node)>) {
        for (role, mut text, mut node) in &mut texts {
            if matches!(role.0, CheckRole::DetailName | CheckRole::DetailRow(_)) {
                text.0 = "DMG:120 Delay:504".to_string();
                node.display = Display::Flex;
            }
        }
    }

    /// The whole window is inside the screen up to the scale at which it may
    /// cover the log. At UI Scale 2 only the foot of the item card may leave
    /// the screen.
    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        use crate::hud::left_stack_table::may_cover_from;
        use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};

        let from = may_cover_from("check_view.rs");
        for (window, scale) in cases().filter(|(window, _)| window.y == 720) {
            let mut laid = app(window, scale);
            laid.insert_resource(SceneState::default())
                .insert_resource(InputMode::World)
                .init_resource::<CheckTarget>()
                .init_resource::<ItemDatRoot>()
                .init_resource::<ItemIconCache>()
                .add_plugins(CheckViewPresentationPlugin::new(Startup))
                .add_systems(
                    PostUpdate,
                    describe_at_length.before(bevy::ui::UiSystems::Prepare),
                );
            laid.world_mut()
                .resource_mut::<CheckTarget>()
                .open(1, false);
            settle(&mut laid);
            let case = format!("{window} x{scale}");
            let target = window.as_vec2();
            let card = rects::<With<CheckDetailCard>>(&mut laid)[0];
            let mut upper = rects::<With<CheckCellFrame>>(&mut laid);
            upper.extend(rects::<With<CheckWaresButton>>(&mut laid));
            assert_eq!(upper.len(), EquipmentIndex::ALL.len() + 1, "{case}");
            for part in &upper {
                assert!(
                    part.min.cmpge(Vec2::splat(-0.5)).all() && part.max.cmple(target + 0.5).all(),
                    "{case}: {part:?}"
                );
            }
            assert!(card.min.y < target.y, "{case}: {card:?}");
            if scale < 2.0 {
                assert!(card.max.cmple(target + 0.5).all(), "{case}: {card:?}");
            }
            if scale < from {
                assert_rows_clear(&mut laid, card, &[], 0.0, &case);
            }
        }
    }
}
