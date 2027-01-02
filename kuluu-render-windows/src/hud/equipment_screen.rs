mod captions;
mod cell_plates;
mod compare;
mod memory;
mod ordering;
mod reticle;
mod wardrobe_badges;
pub use compare::EquipmentCompare;
pub use ordering::{EquipmentItemOrder, EquipmentOrderSet};
mod pointer;
use crate::hud::style::{self, pt};
use crate::hud::tinted_text::{add_tinted_text, write_game_text, TintedText};
use crate::hud::window_pane::WindowPane;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::Button;
pub use pointer::EquipmentInputSet;

/// Clear Equipment state before native confirmation can submit a command.
#[derive(bevy::prelude::SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EquipmentResetSet;

/// Prepare row geometry and hit targets after menu activation.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EquipmentListSet;

use crate::hud::chrome::{grid_cell_colors, menu_frame};
use crate::hud::detail_badges::{spawn_title_row, DetailBadges, TitleInset};
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_detail::{CardPage, EquipmentDetailPage, ItemDetailPage};
use crate::hud::item_screen::{
    detail_body_text, detail_card_padding, detail_card_text, spawn_detail_icon, DETAIL_ICON_GAP_PX,
};
use crate::hud::item_ui::{self, text_font, theme, transparent_placeholder};
use crate::hud::status_panel;
use crate::hud::HudCursorArt;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

use kuluu_render_core::equip_slot::EquipmentIndex;

// Equipment-window grid, one group per row (unverified lead: layout from the kuluu-y04 reference screenshot;
// not a tracked observation): weapons / head-neck-ears / body-hands-rings / back-waist-legs-feet.
pub const EQUIP_GRID: [[EquipmentIndex; 4]; 4] = {
    use EquipmentIndex::*;
    [
        [Main, Sub, Range, Ammo],
        [Head, Neck, LeftEar, RightEar],
        [Body, Hands, LeftRing, RightRing],
        [Back, Waist, Legs, Feet],
    ]
};

fn slot_to_cell(slot: EquipmentIndex) -> (usize, usize) {
    for (r, row) in EQUIP_GRID.iter().enumerate() {
        for (c, &s) in row.iter().enumerate() {
            if s == slot {
                return (r, c);
            }
        }
    }
    (0, 0)
}

pub(crate) fn slot_help(slot: EquipmentIndex) -> &'static str {
    use EquipmentIndex::*;
    match slot {
        Main => "Main Weapon (Single-handed, two-handed, and hand-to-hand weapons)",
        Sub => "Sub-weapon (Single-handed weapons, shields, etc.)",
        Range => "Ranged Weapon (Bows, guns, instruments, fishing rods, etc.)",
        Ammo => "Ammunition (Arrows, throwing weapons, fish bait, etc.)",
        Head => "Head (Helms, hats, etc.)",
        Body => "Body (Robes, suits of mail, and other body armor)",
        Hands => "Hands (Gauntlets, gloves, etc.)",
        Legs => "Legs (Trousers, subligaria, etc.)",
        Feet => "Feet (Greaves, boots, and other footwear)",
        Neck => "Neck (Necklaces, collars, etc.)",
        Waist => "Waist (Belts, obi, etc.)",
        LeftEar => "Left Ear (Earrings, etc.)",
        RightEar => "Right Ear (Earrings, etc.)",
        LeftRing => "Left hand ring (Rings, etc.)",
        RightRing => "Right hand ring (Rings, etc.)",
        Back => "Back (Capes, mantles, etc.)",
    }
}

pub(crate) const CANDIDATE_HELP: &str = "Select an item from the inventory and then use the left macro button or the Ctrl key while highlighting another item to compare them.";

/// Move the grid cursor (an internal slot index) by `dx` columns / `dy` rows,
/// wrapping at each edge for a tap and for a held key (docs/charts/ui-menus-cursor-ends.md).
pub fn grid_move(slot: u8, dx: i32, dy: i32) -> u8 {
    let slot = EquipmentIndex::from_index(slot).unwrap_or(EquipmentIndex::Main);
    let (r, c) = slot_to_cell(slot);
    let nr = (r as i32 + dy).rem_euclid(EQUIP_GRID.len() as i32) as usize;
    let nc = (c as i32 + dx).rem_euclid(EQUIP_GRID[0].len() as i32) as usize;
    EQUIP_GRID[nr][nc] as u8
}

/// The slots that take the item, in the grid's reading order. `None` without a record of it.
pub(super) fn fitting_slots(item_no: u16) -> Option<Vec<u8>> {
    let info = ffxi_vocab::equip_info::lookup(item_no)?;
    let slots = EQUIP_GRID.iter().flatten().map(|slot| *slot as u8);
    Some(
        slots
            .filter(|&slot| ffxi_vocab::equip_info::fits_slot(&info, slot))
            .collect(),
    )
}

/// The slots that the grid cursor may stand on while `choice` waits for its slot. A worn item has
/// only its own (docs/charts/ui-menus-equipment-window.md, "The two orders").
pub fn held_item_slots(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    choice: kuluu_render_ui::input_mode::EquipmentItemChoice,
) -> Option<Vec<u8>> {
    let worn = snapshot
        .equipped_refs
        .iter()
        .position(|reference| *reference == Some(choice.reference));
    worn.map(|slot| vec![slot as u8])
        .or_else(|| fitting_slots(choice.item_no))
}

/// Left or Right among `slots`, wrapping. Up and Down (`dx` 0) leave the cursor.
pub fn step_among(slots: &[u8], slot: u8, dx: i32) -> u8 {
    if dx == 0 || slots.is_empty() {
        return slot;
    }
    let at = slots.iter().position(|&s| s == slot).unwrap_or(0);
    slots[(at + slots.len()).saturating_add_signed(dx as isize) % slots.len()]
}

const STORAGE_ROWS: usize = super::list_view::LIST_ROWS;
const STATUS_WIDTH: f32 = 114.0;
const PANE_WIDTH: f32 = 184.0;
const UPPER_HEIGHT: f32 = 190.0;
use crate::hud::combat_readout::{combat_line, load_resist_icons, spawn_resist_rows};
use crate::hud::item_grid::{spawn_item_cell_sized, spawn_stack_count, CellOverlay, CellSize};

/// The title of the identity box, on its top rule.
#[derive(Component)]
struct StatusTitle;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EquipRole {
    StatusName,
    StatusJob,
    StatusSubJob,
    StatusVital(usize),
    StatusILvl,
    StatusAttr(usize),
    StatusCombat,
    Resistance(usize),
    CellLabel(EquipmentIndex),
    CellCount(EquipmentIndex),
    StorageCount(usize),
    DetailName,
    DetailRow(usize),
    StorageTitle,
    StorageBadge,
    StorageRow(usize),
}

/// This screen's item detail badge row.
#[derive(Component)]
pub(crate) struct EquipDetailBadges;

#[derive(Component, Clone, Copy)]
pub(crate) struct EquipText(pub(super) EquipRole);

#[derive(Clone, Copy, PartialEq, Eq)]
enum IconSlot {
    Cell(EquipmentIndex),
    Detail,
    Storage(usize),
}

#[derive(Component, Clone, Copy)]
pub(crate) struct EquipIcon(IconSlot);

#[derive(Component, Clone, Copy)]
pub(crate) struct EquipCellFrame(EquipmentIndex);

#[derive(Component)]
pub(crate) struct EquipScreenRoot;

#[derive(Component)]
pub(crate) struct EquipStorageBox;

#[derive(Component)]
struct EquipGridBox;

#[derive(Component)]
enum EquipStorageFocus {
    Header,
    Row(usize),
}

#[derive(Component)]
struct EquipCellArtRequest {
    slot: Option<EquipmentIndex>,
    origin: Vec2,
}

#[derive(Component)]
struct EquipCellArt {
    slot: Option<EquipmentIndex>,
    normal: Color,
}

#[derive(Component)]
struct EquipCellArtReady;

pub(crate) struct EquipmentUiPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl EquipmentUiPlugin {
    pub(crate) fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for EquipmentUiPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        super::item_screen::add_detail_icon_plates(app);
        memory::install(app);
        pointer::install(app);
        ordering::install(app);
        wardrobe_badges::install(app);
        captions::install(app);
        compare::install(app);
        reticle::install(app);
        super::list_view::add_scroll_grip(app);
        if !app.is_plugin_added::<super::menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(super::menu_cell_art::MenuCellArtPlugin);
        }
        app.init_resource::<EquipmentDetailPage>()
            .add_message::<super::menu::MenuRowActivated>()
            .add_systems(self.spawn_schedule, spawn_equipment_screen)
            .add_systems(
                Update,
                (
                    close_equipment_on_session_boundary
                        .in_set(EquipmentResetSet)
                        .before(super::menu::refresh_dynamic_menu_rows)
                        .before(EquipmentInputSet),
                    prepare_equipment_list
                        .in_set(EquipmentListSet)
                        .after(super::menu::refresh_dynamic_menu_rows),
                    update_equipment_screen
                        .after(EquipmentListSet)
                        .before(super::item_screen::yield_compass_and_clock),
                    update_equipment_box_input,
                    load_resist_icons,
                    (
                        cell_plates::retire,
                        cell_plates::draw_owned,
                        load_grid_cell_art,
                        update_grid_cell_art,
                        cell_plates::tint_owned,
                    )
                        .chain()
                        // The shared cell systems run after this set, so a new
                        // plate is theirs to draw in the same frame.
                        .before(super::menu_list::MenuListSet),
                ),
            );
    }
}

enum ScreenState {
    Closed,
    SlotPicker {
        selected_slot: EquipmentIndex,
    },
    StoragePicker {
        selected_slot: EquipmentIndex,
        storage_cursor: usize,
    },
}

struct StorageItem {
    label: String,
    item_no: u16,
    reference: kuluu_snapshot::EquippedRef,
    count: Option<String>,
    /// Whether the current main job and level can equip the item and the race
    /// can wear it. The race is unchecked without the install's item table.
    equippable: bool,
}

fn screen_state(mode: &InputMode) -> ScreenState {
    let InputMode::Menu(stack) = mode.menu_presentation() else {
        return ScreenState::Closed;
    };
    match stack
        .levels
        .iter()
        .rev()
        .find(|level| level.kind != MenuKind::EquipmentStorage)
    {
        Some(level) => match level.kind {
            MenuKind::Equipment => ScreenState::SlotPicker {
                selected_slot: EquipmentIndex::from_index(level.cursor as u8)
                    .unwrap_or(EquipmentIndex::Main),
            },
            MenuKind::EquipInventory => ScreenState::StoragePicker {
                selected_slot: stack
                    .levels
                    .iter()
                    .find(|level| level.kind == MenuKind::Equipment)
                    .and_then(|level| EquipmentIndex::from_index(level.cursor as u8))
                    .unwrap_or(EquipmentIndex::Main),
                storage_cursor: level.cursor,
            },
            MenuKind::EquipSlot(slot) => ScreenState::StoragePicker {
                selected_slot: EquipmentIndex::from_index(slot).unwrap_or(EquipmentIndex::Main),
                storage_cursor: level.cursor,
            },
            _ => ScreenState::Closed,
        },
        None => ScreenState::Closed,
    }
}

fn close_equipment_on_session_boundary(state: Res<SceneState>, mut mode: ResMut<InputMode>) {
    if state.snapshot.stage != kuluu_snapshot::Stage::InZone
        && !matches!(screen_state(&mode), ScreenState::Closed)
    {
        *mode = InputMode::World;
    }
}

fn equipment_frame(
    width: f32,
    height: Option<f32>,
) -> (
    Node,
    BackgroundColor,
    (BorderColor, super::chrome::PanelChrome),
) {
    let (mut node, background, border) = menu_frame();
    node.width = pt(width);
    node.flex_shrink = 0.0;
    node.padding = UiRect::all(super::status_sidebar::IDENTITY_PADDING.val());
    node.row_gap = pt(0.0);
    if let Some(height) = height {
        node.height = pt(height);
    }
    (node, background, border)
}

fn spawn_equipment_screen(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = transparent_placeholder(&mut images);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            EquipScreenRoot,
            super::item_screen::CoversCompassClock,
            GlobalZIndex(super::style::WINDOW_Z),
            crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::LeftStack),
            Node {
                max_width: pt(STATUS_WIDTH + PANE_WIDTH * 2.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|root| {
            root.spawn(Node {
                flex_direction: FlexDirection::Column,
                ..default()
            })
            .with_children(|left| {
                left.spawn(equipment_frame(STATUS_WIDTH, Some(UPPER_HEIGHT)))
                    .with_children(|status| {
                        // On the top rule, so the lines below get the whole box.
                        super::chrome::spawn_title_row(status, |row| {
                            style::spawn_title(row, StatusTitle, "Status");
                        });
                        spawn_text(status, EquipRole::StatusName, 11.0, theme::TITLE);
                        spawn_text(status, EquipRole::StatusJob, 10.0, theme::PANEL_HIGHLIGHT);
                        spawn_text(status, EquipRole::StatusSubJob, 10.0, theme::TEXT);
                        spawn_text(status, EquipRole::StatusILvl, 11.0, theme::TEXT);
                        for i in 0..3 {
                            spawn_text(status, EquipRole::StatusVital(i), 11.0, theme::TEXT);
                        }
                        for i in 0..status_panel::PRIMARY_ATTRS.len() {
                            spawn_text(status, EquipRole::StatusAttr(i), 11.0, theme::TEXT);
                        }
                    });
                super::gil_panel::spawn_current_gil(left, STATUS_WIDTH, 56.0);
            });
            root.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                min_width: pt(0.0),
                ..default()
            })
            .with_children(|right| {
                right
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Stretch,
                        ..default()
                    })
                    .with_children(|upper| {
                        upper
                            .spawn((
                                EquipGridBox,
                                WindowPane::EquipmentGrid,
                                equipment_frame(PANE_WIDTH, Some(UPPER_HEIGHT)),
                            ))
                            .with_children(|middle| {
                                middle
                                    .spawn(Node {
                                        flex_direction: FlexDirection::Column,
                                        align_items: AlignItems::Center,
                                        row_gap: pt(2.0),
                                        padding: UiRect {
                                            left: pt(0.0),
                                            right: pt(2.0),
                                            top: pt(6.0),
                                            bottom: pt(2.0),
                                        },
                                        ..default()
                                    })
                                    .with_children(|grid| {
                                        for row in EQUIP_GRID {
                                            grid.spawn(Node {
                                                flex_direction: FlexDirection::Row,
                                                column_gap: pt(2.0),
                                                ..default()
                                            })
                                            .with_children(|line| {
                                                for slot in row {
                                                    spawn_cell(line, slot, placeholder.clone());
                                                }
                                            });
                                        }
                                    });
                                spawn_text(middle, EquipRole::StatusCombat, 11.0, theme::TEXT);
                                spawn_resist_rows(middle, |value, element| {
                                    spawn_text(
                                        value,
                                        EquipRole::Resistance(element),
                                        11.0,
                                        theme::TEXT,
                                    );
                                });
                            });
                        upper
                            .spawn((EquipStorageBox, WindowPane::EquipmentItems, {
                                let (mut node, background, border) =
                                    equipment_frame(PANE_WIDTH, Some(UPPER_HEIGHT));
                                node.flex_shrink = 1.0;
                                node.min_width = pt(0.0);
                                (node, background, border)
                            }))
                            .with_children(|storage| {
                                storage
                                    .spawn((
                                        Button,
                                        Hovered::default(),
                                        EquipmentHeader,
                                        Node {
                                            height: pt(super::list_view::ROW_HEIGHT_PX),
                                            flex_shrink: 0.0,
                                            align_items: AlignItems::Center,
                                            ..default()
                                        },
                                    ))
                                    .with_children(|header| {
                                        header.spawn((
                                            EquipStorageFocus::Header,
                                            super::list_view::compact_row_bar(),
                                        ));
                                        let (compact, slot, mut node, background, border) =
                                            super::list_view::compact_slot_plate();
                                        node.position_type = PositionType::Absolute;
                                        node.left = pt(-1.0);
                                        node.top = pt(-1.0);
                                        header.spawn((
                                            compact,
                                            slot,
                                            node,
                                            background,
                                            border,
                                            EquipStorageFocus::Header,
                                            Visibility::Hidden,
                                        ));
                                        header.spawn((
                                            EquipText(EquipRole::StorageBadge),
                                            Text::new(""),
                                            text_font(10.0),
                                            TextColor(theme::TEXT),
                                            Node {
                                                position_type: PositionType::Absolute,
                                                left: pt(2.0),
                                                top: pt(0.0),
                                                ..default()
                                            },
                                        ));
                                        spawn_text(
                                            header,
                                            EquipRole::StorageTitle,
                                            super::list_view::STORAGE_HEADING_SIZE,
                                            theme::TEXT,
                                        );
                                    });
                                for i in 0..STORAGE_ROWS {
                                    storage
                                        .spawn((
                                            EquipmentRow(i),
                                            EquipmentRowCursor::default(),
                                            Button,
                                            Hovered::default(),
                                            super::list_view::compact_row_node(),
                                        ))
                                        .with_children(|row| {
                                            row.spawn((
                                                EquipStorageFocus::Row(i),
                                                super::list_view::compact_row_bar(),
                                            ));
                                            row.spawn(super::list_view::compact_slot_plate())
                                                .with_children(|slot| {
                                                    let mut node =
                                                        super::list_view::compact_icon_node();
                                                    node.display = Display::None;
                                                    slot.spawn((
                                                        EquipIcon(IconSlot::Storage(i)),
                                                        node,
                                                        ImageNode::new(placeholder.clone()),
                                                    ))
                                                    .with_children(|icon| {
                                                        spawn_stack_count(
                                                            icon,
                                                            (
                                                                EquipText(EquipRole::StorageCount(
                                                                    i,
                                                                )),
                                                                super::item_grid::CompactStackCount,
                                                            ),
                                                            super::list_view::compact_count_node(),
                                                        );
                                                    });
                                                });
                                            row.spawn(super::list_view::row_label_clip())
                                                .with_children(|label| {
                                                    label.spawn((
                                                        EquipText(EquipRole::StorageRow(i)),
                                                        Text::new(""),
                                                        super::list_view::item_text_style(),
                                                        TextColor(theme::LIST_TEXT),
                                                        super::list_view::row_label_layout(),
                                                    ));
                                                });
                                        });
                                }
                                storage
                                    .spawn(Node {
                                        position_type: PositionType::Absolute,
                                        right: pt(0.0),
                                        top: pt(3.0),
                                        bottom: pt(3.0),
                                        width: pt(4.0),
                                        ..default()
                                    })
                                    .with_children(|dock| {
                                        super::list_view::spawn_scrollbar(
                                            dock,
                                            EquipmentScrollTrack,
                                            EquipmentScrollThumb,
                                        )
                                    });
                            });
                    });
                right
                    .spawn({
                        let (mut node, background, border) =
                            equipment_frame(PANE_WIDTH * 2.0, None);
                        node.width = Val::Percent(100.0);
                        node.padding = detail_card_padding();
                        node.min_height = pt(56.0);
                        (node, background, border)
                    })
                    .with_children(|detail| {
                        compare::spawn(detail, placeholder.clone());
                        detail
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::FlexStart,
                                column_gap: pt(DETAIL_ICON_GAP_PX),
                                flex_grow: 1.0,
                                min_width: pt(0.0),
                                ..default()
                            })
                            .with_children(|row| {
                                spawn_detail_icon(
                                    row,
                                    (
                                        EquipIcon(IconSlot::Detail),
                                        ImageNode::new(placeholder.clone()),
                                    ),
                                );
                                row.spawn(Node {
                                    flex_direction: FlexDirection::Column,
                                    flex_grow: 1.0,
                                    flex_basis: pt(0.0),
                                    min_width: pt(0.0),
                                    ..default()
                                })
                                .with_children(|body| {
                                    spawn_title_row(
                                        body,
                                        TitleInset::CARD,
                                        EquipDetailBadges,
                                        |title| {
                                            title.spawn(detail_card_text(EquipText(
                                                EquipRole::DetailName,
                                            )));
                                        },
                                    );
                                    for i in 0..style::DETAIL_ROWS {
                                        body.spawn((
                                            detail_body_text(EquipText(EquipRole::DetailRow(i))),
                                            TintedText::default(),
                                            Node {
                                                display: Display::None,
                                                ..default()
                                            },
                                        ));
                                    }
                                });
                            });
                    });
            });
        });
}

fn load_grid_cell_art(
    mut commands: Commands,
    selection: Option<Res<HudCursorArt>>,
    atlas: Option<ResMut<kuluu_render_ui::ui_element_atlas::UiElementAtlas>>,
    dat_root: Option<Res<kuluu_render_ui::ui_element_atlas::UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    materials: Option<ResMut<Assets<kuluu_render_ui::ui_element_atlas::UiAdditiveMaterial>>>,
    cells: Query<(Entity, &EquipCellArtRequest), Without<EquipCellArtReady>>,
) {
    if cells.is_empty() || cell_plates::selection(selection) != HudCursorArt::ClientDat {
        return;
    }
    let (Some(mut atlas), Some(dat_root), Some(mut materials)) = (atlas, dat_root, materials)
    else {
        return;
    };
    let Some(quads) = atlas.ensure_element("menu    keytops3", 51, &dat_root, &mut images) else {
        return;
    };
    for (cell, request) in &cells {
        let layers: Vec<_> = quads
            .iter()
            .map(|quad| {
                commands
                    .spawn((
                        EquipCellArt {
                            slot: request.slot,
                            normal: quad.color,
                        },
                        Node {
                            position_type: PositionType::Absolute,
                            left: pt(quad.rect.min.x + request.origin.x),
                            top: pt(quad.rect.min.y + request.origin.y),
                            width: pt(quad.rect.width()),
                            height: pt(quad.rect.height()),
                            ..default()
                        },
                        quad.transform(),
                        MaterialNode(materials.add(
                            kuluu_render_ui::ui_element_atlas::UiAdditiveMaterial::for_quad(quad),
                        )),
                    ))
                    .id()
            })
            .collect();
        commands
            .entity(cell)
            .insert(EquipCellArtReady)
            .insert_children(0, &layers);
    }
}

fn update_grid_cell_art(
    mode: Res<InputMode>,
    materials: Option<ResMut<Assets<kuluu_render_ui::ui_element_atlas::UiAdditiveMaterial>>>,
    cells: Query<(
        &EquipCellArt,
        &MaterialNode<kuluu_render_ui::ui_element_atlas::UiAdditiveMaterial>,
    )>,
) {
    let Some(mut materials) = materials else {
        return;
    };
    let selected = match screen_state(&mode) {
        ScreenState::Closed => return,
        ScreenState::SlotPicker { selected_slot }
        | ScreenState::StoragePicker { selected_slot, .. } => selected_slot,
    };
    for (art, handle) in &cells {
        let Some(mut material) = materials.get_mut(handle.0.id()) else {
            continue;
        };
        let mut color = art.normal.to_srgba();
        if art.slot == Some(selected) {
            color.green *= 40.0 / 65.0;
            color.blue *= 16.0 / 65.0;
        }
        let want = Color::Srgba(color).into();
        if material.color != want {
            material.color = want;
        }
    }
}

fn spawn_text(p: &mut ChildSpawnerCommands, role: EquipRole, size: f32, color: Color) {
    let mut entity = style::spawn_text(p, EquipText(role), size, color);
    if matches!(role, EquipRole::StatusJob | EquipRole::StatusSubJob) {
        entity.insert(super::typography::MenuLabelFace);
    }
    if role == EquipRole::StorageTitle {
        entity.insert(super::list_view::storage_heading_style());
    } else {
        entity.insert(TextLayout::default());
    }
    entity.insert((
        super::status_sidebar::value_line_height(size),
        Node {
            width: if role == EquipRole::StorageTitle {
                Val::Percent(100.0)
            } else {
                Val::Auto
            },
            ..default()
        },
    ));
}

fn spawn_cell(p: &mut ChildSpawnerCommands, slot: EquipmentIndex, placeholder: Handle<Image>) {
    spawn_item_cell_sized(
        p,
        (
            EquipCellFrame(slot),
            Button,
            Hovered::default(),
            EquipCellArtRequest {
                slot: Some(slot),
                origin: Vec2::splat(-1.0),
            },
        ),
        EquipIcon(IconSlot::Cell(slot)),
        EquipText(EquipRole::CellLabel(slot)),
        CellOverlay::Name(slot.abbr()),
        placeholder,
        CellSize {
            frame: 32.0,
            icon: 32.0,
        },
        |cell| {
            spawn_stack_count(
                cell,
                EquipText(EquipRole::CellCount(slot)),
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Percent(3.0),
                    bottom: Val::ZERO,
                    display: Display::None,
                    ..default()
                },
            );
        },
    );
}

#[allow(clippy::type_complexity)]
fn prepare_equipment_list(
    mut mode: ResMut<InputMode>,
    scene: Res<SceneState>,
    order: Res<EquipmentItemOrder>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    mut dynamic: ResMut<super::menu::DynamicMenu>,
    mut header: Query<
        &mut Node,
        (
            With<EquipmentHeader>,
            Without<EquipmentRow>,
            Without<EquipmentScrollTrack>,
            Without<EquipmentScrollThumb>,
        ),
    >,
    mut rows: Query<
        (&EquipmentRow, &mut Node, &mut EquipmentRowCursor),
        (
            Without<EquipmentHeader>,
            Without<EquipmentScrollTrack>,
            Without<EquipmentScrollThumb>,
        ),
    >,
    mut track: Query<
        &mut Node,
        (
            With<EquipmentScrollTrack>,
            Without<EquipmentScrollThumb>,
            Without<EquipmentHeader>,
            Without<EquipmentRow>,
        ),
    >,
    mut thumb: Query<
        &mut Node,
        (
            With<EquipmentScrollThumb>,
            Without<EquipmentScrollTrack>,
            Without<EquipmentHeader>,
            Without<EquipmentRow>,
        ),
    >,
    drag: Option<ResMut<super::list_view::ScrollGripDrag>>,
    grip: Query<Entity, With<EquipmentScrollThumb>>,
) {
    let active = match screen_state(&mode) {
        ScreenState::Closed => return,
        ScreenState::StoragePicker { .. } => true,
        ScreenState::SlotPicker { .. } => false,
    };
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    if active {
        let slot = stack
            .levels
            .iter()
            .rev()
            .find_map(|level| match level.kind {
                MenuKind::EquipSlot(slot) => Some(Some(slot)),
                MenuKind::EquipInventory => Some(None),
                _ => None,
            })
            .flatten();
        let fresh = super::menu::equipment_item_rows(
            &scene.snapshot,
            stack.equipment_container,
            slot,
            Some(&order),
        );
        if fresh != dynamic.rows {
            dynamic.rows = fresh;
        }
    }
    let table = icon_cache.table(&dat_root);
    let total = equipment_storage_rows(
        &scene.snapshot,
        &dynamic,
        active,
        stack.equipment_container,
        Some(&order),
        table.as_deref(),
    )
    .len()
        + 1;
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let mut changed = stack.reconcile_equipment_items(total);
    // A held scroll grip pages the storage list; its entry count includes the header row.
    if let (Some(mut drag), Ok(grip), Some(cursor)) =
        (drag, grip.single(), stack.held_equipment_items_cursor())
    {
        let from = stack.equipment_viewport.start;
        let page = super::list_view::LIST_ROWS;
        if let Some((start, cursor)) = drag.page_for(grip, from, cursor, total, page) {
            stack.drag_equipment_items(start, cursor);
            changed = true;
        }
    }
    let start = stack.equipment_viewport.start;
    if changed {
        mode.set_changed();
    }
    let shown = start == 0;
    for mut node in &mut header {
        let display = if shown { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    for (row, mut node, mut cursor) in &mut rows {
        let visible = row.0 < STORAGE_ROWS - usize::from(shown);
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let index = start.saturating_sub(1) + row.0 + 1;
        let next = (visible && index < total).then_some(index);
        if cursor.0 != next {
            cursor.0 = next;
        }
    }
    if let (Ok(mut track), Ok(mut thumb)) = (track.single_mut(), thumb.single_mut()) {
        super::list_view::apply_scrollbar(&mut track, &mut thumb, start, total);
    }
}

#[allow(clippy::too_many_arguments)]
/// The grid and the item list take input in turn, and the list is weak while
/// it only previews the grid's slot. The storage selector takes it from both.
fn update_equipment_box_input(
    mode: Res<InputMode>,
    mut boxes: Query<
        (&mut super::chrome::PanelChrome, Has<EquipStorageBox>),
        Or<(With<EquipGridBox>, With<EquipStorageBox>)>,
    >,
) {
    let list_open = match screen_state(&mode) {
        ScreenState::Closed => return,
        ScreenState::SlotPicker { .. } => false,
        ScreenState::StoragePicker { .. } => true,
    };
    let selector_open = matches!(mode.menu_presentation(), InputMode::Menu(stack) if stack.current().is_some_and(|level| level.kind == MenuKind::EquipmentStorage));
    for (mut chrome, is_list) in &mut boxes {
        let has_input = if is_list {
            list_open && !selector_open
        } else {
            !list_open
        };
        super::chrome::set_menu_input(&mut chrome, has_input);
    }
}

fn update_equipment_screen(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    status_text: Option<Res<super::status_text::StatusText>>,
    dynamic: Res<crate::hud::menu::DynamicMenu>,
    order: Res<EquipmentItemOrder>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut detail_page: ResMut<EquipmentDetailPage>,
    mut badges_q: Query<&mut DetailBadges, With<EquipDetailBadges>>,
    mut root_q: Query<
        &mut Node,
        (
            With<EquipScreenRoot>,
            Without<EquipText>,
            Without<EquipIcon>,
            Without<EquipStorageBox>,
        ),
    >,
    mut storage_q: Query<
        &mut Node,
        (
            With<EquipStorageBox>,
            Without<EquipScreenRoot>,
            Without<EquipText>,
            Without<EquipIcon>,
        ),
    >,
    mut text_q: Query<
        (
            &EquipText,
            &mut Text,
            Option<&mut TintedText>,
            &mut TextColor,
            &mut Node,
            &mut TextLayout,
        ),
        (
            Without<EquipScreenRoot>,
            Without<EquipIcon>,
            Without<EquipStorageBox>,
        ),
    >,
    mut icon_q: Query<
        (&EquipIcon, &mut Node, &mut ImageNode),
        (
            Without<EquipScreenRoot>,
            Without<EquipText>,
            Without<EquipStorageBox>,
        ),
    >,
    mut cell_q: Query<(
        &EquipCellFrame,
        &mut BorderColor,
        &mut BackgroundColor,
        Has<EquipCellArtReady>,
    )>,
    mut bar_q: Query<(&EquipStorageFocus, &mut Visibility)>,
) {
    let selector_open = matches!(mode.menu_presentation(), InputMode::Menu(stack) if stack.current().is_some_and(|level| level.kind == MenuKind::EquipmentStorage));
    let bag = match mode.menu_presentation() {
        InputMode::Menu(stack) => stack.equipment_container,
        _ => 0,
    };
    let st = screen_state(&mode);
    let (selected_slot, storage_active, storage_cursor) = match st {
        ScreenState::Closed => {
            detail_page.0.reset();
            if let Ok(mut node) = root_q.single_mut() {
                if node.display != Display::None {
                    node.display = Display::None;
                }
            }
            return;
        }
        ScreenState::SlotPicker { selected_slot } => (selected_slot, false, 0),
        ScreenState::StoragePicker {
            selected_slot,
            storage_cursor,
        } => (selected_slot, true, storage_cursor),
    };

    if let Ok(mut node) = root_q.single_mut() {
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
    }
    if let Ok(mut node) = storage_q.single_mut() {
        let want = Display::Flex;
        if node.display != want {
            node.display = want;
        }
    }

    let snap = &state.snapshot;
    let me = kuluu_render_core::snapshot::resolve_self(&snap.party, snap.self_char_id);

    let equipped = |slot: EquipmentIndex| -> Option<u16> {
        snap.equipped.get(slot as usize).copied().flatten()
    };

    let focused_item: Option<u16> = if selector_open {
        None
    } else if storage_active {
        storage_cursor
            .checked_sub(1)
            .and_then(|cursor| dynamic.rows.get(cursor))
            .and_then(|row| row.action.item_no())
    } else {
        equipped(selected_slot)
    };
    let focused_slot = if selector_open {
        None
    } else if storage_active {
        storage_cursor
            .checked_sub(1)
            .and_then(|cursor| dynamic.rows.get(cursor))
            .and_then(|row| row.action.item_slot())
    } else {
        snap.equipped_refs
            .get(selected_slot as usize)
            .copied()
            .flatten()
            .map(|r| (r.container, r.container_index))
    };

    let (detail_name, card_page) = equipment_detail_card(
        focused_item,
        focused_slot,
        snap,
        &dat_root,
        &mut icon_cache,
        &mut detail_page.0,
    );
    let detail_rows = card_page.rows_with_arrow();
    let badge_input = item_ui::with_slot(
        item_ui::badge_input(focused_item, &dat_root, &mut icon_cache),
        focused_slot,
        snap,
    );
    for mut badges in &mut badges_q {
        if badges.input != badge_input {
            badges.input = badge_input;
        }
    }

    let table = icon_cache.table(&dat_root);
    let storage_rows = equipment_storage_rows(
        snap,
        &dynamic,
        storage_active,
        bag,
        Some(&order),
        table.as_deref(),
    );
    let storage_start = match mode.menu_presentation() {
        InputMode::Menu(stack) => stack.equipment_viewport.start.saturating_sub(1),
        _ => 0,
    };
    let item_cursor = storage_cursor.saturating_sub(1);
    let focused_worn = focused_item.is_some()
        && focused_item_worn(
            snap,
            storage_active,
            selected_slot,
            &storage_rows,
            item_cursor,
        );

    for (focus, mut visibility) in &mut bar_q {
        let active = storage_active
            && !selector_open
            && match focus {
                EquipStorageFocus::Header => storage_cursor == 0,
                EquipStorageFocus::Row(row) => {
                    storage_cursor > 0 && storage_start + row == item_cursor
                }
            };
        *visibility = if active {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }

    let fallback = super::status_text::StatusText::default();
    let summary = super::character_summary::character_summary(
        snap,
        status_text.as_deref().unwrap_or(&fallback),
    );
    for (tag, mut text, mut ti, mut color, mut node, mut layout) in text_q.iter_mut() {
        let (mut want, mut want_color, visible) = role_value(
            tag.0,
            &summary,
            snap,
            me,
            selected_slot,
            focused_worn,
            &detail_name,
            &detail_rows,
            &storage_rows,
            storage_start,
        );
        if let EquipRole::StorageRow(row) = tag.0 {
            if let InputMode::Menu(stack) = mode.menu_presentation() {
                if stack.equipment_pending_item.is_some_and(|pending| {
                    storage_rows.get(storage_start + row).is_some_and(|item| {
                        item.reference == pending.reference && item.item_no == pending.item_no
                    })
                }) {
                    want_color = item_ui::PENDING_EQUIPMENT;
                }
            }
        }
        if tag.0 == EquipRole::StorageBadge {
            want = super::menu::EQUIPMENT_STORAGE_IDS
                .iter()
                .position(|&id| id == bag)
                .filter(|&index| index > 0)
                .map(|index| index.to_string())
                .unwrap_or_default();
        }
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if let EquipRole::DetailRow(i) = tag.0 {
            want_color = lay_detail_row(&card_page, i, &mut node, &mut layout, want_color);
        }
        if visible {
            write_game_text(&mut text, ti.as_mut(), want);
        }
        if color.0 != want_color {
            color.0 = want_color;
        }
    }

    for (icon, mut node, mut image) in icon_q.iter_mut() {
        let item = match icon.0 {
            IconSlot::Cell(slot) => equipped(slot),
            IconSlot::Detail => focused_item,
            IconSlot::Storage(row) => storage_rows
                .get(storage_start + row)
                .map(|item| item.item_no),
        };
        let handle = item.and_then(|n| icon_cache.ensure(n, &dat_root, &mut images));
        match handle {
            Some(h) => {
                if image.image != h {
                    image.image = h;
                }
                if image.color != Color::WHITE {
                    image.color = Color::WHITE;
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

    for (cell, mut border, mut bg, art_ready) in cell_q.iter_mut() {
        let (want_bg, want_border) = cell_look(cell.0 == selected_slot, art_ready);
        if border.left != want_border {
            *border = BorderColor::all(want_border);
        }
        if bg.0 != want_bg {
            bg.0 = want_bg;
        }
    }
}

/// A grid cell's own fill and edge. Both clear once a plate lies under the cell.
fn cell_look(focused: bool, art_ready: bool) -> (Color, Color) {
    if art_ready {
        return (Color::NONE, Color::NONE);
    }
    let (fill, edge) = grid_cell_colors(focused, focused);
    (fill.0, edge.left)
}

/// The focused item's name and the card page shown, with the instance's
/// summary and page lines as the Items card shows them.
fn equipment_detail_card(
    focused_item: Option<u16>,
    focused_slot: Option<(u8, u8)>,
    snap: &kuluu_snapshot::SceneSnapshot,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
    turn: &mut ItemDetailPage,
) -> (String, CardPage) {
    let (mut name, card, _) = item_ui::focus_card(
        focused_item,
        item_ui::ItemInstance::InventoryItem,
        snap,
        dat_root,
        icon_cache,
    );
    if focused_item.is_none() {
        name.clear();
    }
    let instance = focused_slot
        .zip(focused_item)
        .map(|((container, index), item_no)| (container, index, item_no));
    let detail = item_ui::instance_detail(snap, instance, dat_root, icon_cache);
    let page = card.instance_page(turn, instance, style::DETAIL_ROWS, detail);
    (name, page)
}

/// Aligns one card row and returns its colour; `plain` is the colour of a row
/// the card does not mark.
fn lay_detail_row(
    page: &CardPage,
    row: usize,
    node: &mut Mut<Node>,
    layout: &mut Mut<TextLayout>,
    plain: Color,
) -> Color {
    let (linebreak, mut align) = page.row_layout(row);
    if page.right_aligns(row) || page.right_aligned_with_arrow() == Some(row) {
        align = AlignSelf::FlexEnd;
    }
    if node.align_self != align {
        node.align_self = align;
    }
    if layout.linebreak != linebreak {
        layout.linebreak = linebreak;
    }
    page.row_color(row).unwrap_or(plain)
}

#[allow(clippy::too_many_arguments)]
fn role_value(
    role: EquipRole,
    summary: &super::character_summary::CharacterSummary,
    snap: &kuluu_snapshot::SceneSnapshot,
    me: Option<&kuluu_snapshot::PartyMember>,
    selected_slot: EquipmentIndex,
    focused_worn: bool,
    detail_name: &str,
    detail_rows: &[String],
    storage_rows: &[StorageItem],
    storage_start: usize,
) -> (String, Color, bool) {
    let attr = |i: usize| -> Option<u16> {
        snap.stats.as_ref().map(|s| match i {
            0 => s.str_,
            1 => s.dex,
            2 => s.vit,
            3 => s.agi,
            4 => s.int_,
            5 => s.mnd,
            _ => s.chr,
        })
    };
    match role {
        EquipRole::StatusName => (summary.name.clone(), theme::TITLE, true),
        EquipRole::StatusJob => (summary.job.clone(), theme::PANEL_HIGHLIGHT, true),
        EquipRole::StatusSubJob => (
            summary.sub_job.clone(),
            theme::TEXT,
            !summary.sub_job.is_empty(),
        ),
        EquipRole::StatusVital(index) => {
            let value = match (index, me, snap.stats.as_ref()) {
                (0, Some(me), Some(stats)) => format!("HP {:>4}/{:>3}", me.hp, stats.hp_max),
                (1, Some(me), Some(stats)) => format!("MP {:>4}/{:>3}", me.mp, stats.mp_max),
                (2, Some(me), _) => format!("TP {:>5}", me.tp),
                (0, _, _) => "HP    —/  —".to_string(),
                (1, _, _) => "MP    —/  —".to_string(),
                _ => "TP    —".to_string(),
            };
            (value, theme::TEXT, true)
        }
        EquipRole::StatusILvl => (summary.item_level_line(), theme::TEXT, true),
        EquipRole::StatusAttr(i) => {
            let name = status_panel::PRIMARY_ATTRS.get(i).copied().unwrap_or("");
            let s = match (attr(i), snap.stats.as_ref()) {
                (Some(base), Some(st)) => {
                    let bonus = st.bonus.get(i).copied().unwrap_or(0);
                    if bonus != 0 {
                        format!("{name:<4}{base:>4} {bonus:+}")
                    } else {
                        format!("{name:<4}{base:>4}")
                    }
                }
                _ => format!("{name:<4}   —"),
            };
            (s, theme::TEXT, true)
        }
        EquipRole::StatusCombat => {
            let s = match snap.stats.as_ref() {
                Some(st) => combat_line(st.attack, st.defense),
                None => "Attack   — Defense   —".to_string(),
            };
            (s, theme::TEXT, true)
        }
        EquipRole::Resistance(element) => (
            snap.stats.as_ref().map_or_else(
                || "—".to_string(),
                |stats| stats.resist[element].to_string(),
            ),
            theme::TEXT,
            true,
        ),
        EquipRole::CellLabel(slot) => {
            let has_item = snap
                .equipped
                .get(slot as usize)
                .copied()
                .flatten()
                .is_some();
            // Only empty slots show the slot-name label. When an item is equipped
            // its icon fills the cell; keeping the label would sit it beside the
            // icon (row flex) and push the icon off-center.
            let color = if slot == selected_slot {
                theme::EQUIP_CURSOR
            } else {
                theme::TEXT
            };
            (slot.abbr().to_string(), color, !has_item)
        }
        EquipRole::CellCount(slot) => {
            let count = equipped_count(snap, slot);
            (
                count.clone().unwrap_or_default(),
                theme::TEXT,
                count.is_some(),
            )
        }
        EquipRole::StorageCount(i) => {
            let count = storage_rows
                .get(storage_start + i)
                .and_then(|row| row.count.clone());
            (
                count.clone().unwrap_or_default(),
                theme::TEXT,
                count.is_some(),
            )
        }
        EquipRole::DetailName => (
            detail_name.to_string(),
            item_ui::item_name_color(focused_worn, false, false, theme::LIST_TEXT),
            true,
        ),
        EquipRole::DetailRow(i) => match detail_rows.get(i) {
            Some(line) => (line.clone(), theme::LIST_TEXT, true),
            None => (String::new(), theme::TEXT, false),
        },
        EquipRole::StorageBadge => (String::new(), theme::TEXT, true),
        EquipRole::StorageTitle => (
            super::list_view::storage_heading_label(super::equip_set::STORAGE_ROW),
            theme::TEXT,
            true,
        ),
        EquipRole::StorageRow(i) => {
            let list_idx = storage_start + i;
            if storage_rows.is_empty() && i == 0 {
                return (String::new(), theme::MUTED, false);
            }
            match storage_rows.get(list_idx) {
                Some(row) => {
                    let color = item_ui::item_name_color(
                        snap.equipped_refs.contains(&Some(row.reference)),
                        false,
                        !row.equippable,
                        theme::LIST_TEXT,
                    );
                    (row.label.clone(), color, true)
                }
                None => (String::new(), theme::TEXT, false),
            }
        }
    }
}

/// Whether the focused Equipment item is currently worn.
fn focused_item_worn(
    snap: &kuluu_snapshot::SceneSnapshot,
    storage_active: bool,
    selected_slot: EquipmentIndex,
    storage_rows: &[StorageItem],
    item_cursor: usize,
) -> bool {
    if storage_active {
        storage_rows
            .get(item_cursor)
            .is_some_and(|row| snap.equipped_refs.contains(&Some(row.reference)))
    } else {
        snap.equipped_refs
            .get(selected_slot as usize)
            .copied()
            .flatten()
            .is_some()
    }
}

/// Stack count of the item in an equipment slot, from the bag slot it came from., from the bag slot it came from.
fn equipped_count(snap: &kuluu_snapshot::SceneSnapshot, slot: EquipmentIndex) -> Option<String> {
    let reference = snap.equipped_refs.get(slot as usize).copied().flatten()?;
    let item = snap
        .container(reference.container)?
        .items
        .iter()
        .find(|it| it.index == reference.container_index)?;
    super::item_screen::stack_count_label(item.item_no, item.quantity)
}

fn equipment_storage_rows(
    snap: &kuluu_snapshot::SceneSnapshot,
    dynamic: &crate::hud::menu::DynamicMenu,
    storage_active: bool,
    container: u8,
    order: Option<&EquipmentItemOrder>,
    table: Option<&ffxi_dat::item_dat::ItemTable>,
) -> Vec<StorageItem> {
    let preview;
    let rows = if storage_active {
        &dynamic.rows
    } else {
        preview = super::menu::equipment_item_rows(snap, container, None, order);
        &preview
    };
    rows.iter()
        .filter_map(|row| {
            let item_no = row.action.item_no()?;
            let (container, container_index) = row.action.item_slot()?;
            let count = snap
                .container(container)
                .and_then(|bag| bag.items.iter().find(|it| it.index == container_index))
                .and_then(|it| super::item_screen::stack_count_label(item_no, it.quantity));
            let reference = kuluu_snapshot::EquippedRef {
                container,
                container_index,
            };
            let needs = table
                .and_then(|table| table.lookup(item_no))
                .map(|item| super::item_name_tone::EquipNeeds::from_dat(&item));
            Some(StorageItem {
                count,
                label: super::item_meta::ItemDisplayName::list(table, item_no),
                item_no,
                reference,
                equippable: super::menu::equipment_item_open(snap, reference, item_no, needs),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference draws "Storage Options" bold italic and spaced to about 110 px at
    /// 1280x720.
    #[test]
    fn the_storage_header_takes_the_shared_heading_style() {
        use crate::hud::typography::MenuLabelFace;
        use bevy::ecs::system::RunSystemOnce;
        use bevy::text::LetterSpacing;

        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|parent| {
                    spawn_text(parent, EquipRole::StorageTitle, 11.0, theme::TITLE);
                });
            })
            .unwrap();
        world.flush();
        let mut titles = world.query::<(&EquipText, Has<MenuLabelFace>, Option<&LetterSpacing>)>();
        let (_, menu, spacing) = titles.single(&world).unwrap();
        assert!(menu);
        assert_eq!(
            spacing,
            Some(&LetterSpacing::Px(style::text_size::FORM_TRACKING_PX))
        );
    }

    /// The header is white, and its arrow is the full-size triangle.
    #[test]
    fn the_storage_header_is_white_with_a_full_size_arrow() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_equipment_screen);
        app.update();
        let world = app.world_mut();
        let spawned = world
            .query::<(&EquipText, &TextColor)>()
            .iter(world)
            .find(|(text, _)| text.0 == EquipRole::StorageTitle)
            .map(|(_, color)| color.0);
        assert_eq!(spawned, Some(theme::TEXT));

        let summary = super::super::character_summary::character_summary(
            &kuluu_snapshot::SceneSnapshot::default(),
            &super::super::status_text::StatusText::default(),
        );
        let (text, color, _) = role_value(
            EquipRole::StorageTitle,
            &summary,
            &kuluu_snapshot::SceneSnapshot::default(),
            None,
            EquipmentIndex::Main,
            false,
            "",
            &[],
            &[],
            0,
        );
        assert_eq!(text, "Storage Options \u{25B6}");
        assert_eq!(color, theme::TEXT);
    }

    #[test]
    fn a_cell_takes_the_shared_grid_colours_until_a_plate_lies_under_it() {
        for focused in [false, true] {
            let (fill, edge) = grid_cell_colors(focused, focused);
            assert_eq!(cell_look(focused, false), (fill.0, edge.left));
            assert_eq!(cell_look(focused, true), (Color::NONE, Color::NONE));
        }
    }

    #[test]
    fn equipped_color_distinguishes_same_id_instances_across_bags() {
        use kuluu_snapshot::EquippedRef;
        let mut snapshot = kuluu_snapshot::SceneSnapshot::default();
        snapshot.equipped[0] = Some(16534);
        snapshot.equipped_refs[0] = Some(EquippedRef {
            container: 0,
            container_index: 5,
        });
        let rows = [
            StorageItem {
                label: "Onion Sword".into(),
                count: None,
                item_no: 16534,
                reference: EquippedRef {
                    container: 0,
                    container_index: 5,
                },
                equippable: true,
            },
            StorageItem {
                label: "Onion Sword".into(),
                count: None,
                item_no: 16534,
                reference: EquippedRef {
                    container: 8,
                    container_index: 1,
                },
                equippable: true,
            },
        ];
        let color = |snapshot: &kuluu_snapshot::SceneSnapshot, index| {
            let summary =
                crate::hud::character_summary::character_summary(snapshot, &Default::default());
            role_value(
                EquipRole::StorageRow(index),
                &summary,
                snapshot,
                None,
                EquipmentIndex::Main,
                false,
                "",
                &[],
                &rows,
                0,
            )
            .1
        };
        assert_eq!(color(&snapshot, 0), item_ui::EQUIPPED);
        assert_eq!(color(&snapshot, 1), theme::LIST_TEXT);
        snapshot.equipped_refs[0] = Some(rows[1].reference);
        assert_eq!(color(&snapshot, 0), theme::LIST_TEXT);
        assert_eq!(color(&snapshot, 1), item_ui::EQUIPPED);
        snapshot.equipped_refs = [None; 16];
        assert_eq!(color(&snapshot, 0), theme::LIST_TEXT);
        assert_eq!(color(&snapshot, 1), theme::LIST_TEXT);
    }

    #[test]
    fn pending_color_tracks_exact_item_identity_and_clears_without_leaking() {
        use kuluu_render_ui::input_mode::{EquipmentItemChoice, MenuStack};
        use kuluu_snapshot::{ContainerView, EquippedRef};
        let mut app = App::new();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        let reference = EquippedRef {
            container: 0,
            container_index: 2,
        };
        stack.equipment_pending_item = Some(EquipmentItemChoice {
            reference,
            item_no: 13454,
        });
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<super::super::menu::DynamicMenu>()
            .init_resource::<SceneState>()
            .insert_resource(InputMode::Menu(stack))
            .add_plugins(EquipmentUiPlugin::new(Startup));
        let snapshot = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
        snapshot.stage = kuluu_snapshot::Stage::InZone;
        snapshot.containers = vec![ContainerView {
            id: 0,
            capacity: 30,
            items: (1..=3)
                .map(|index| {
                    serde_json::from_value(serde_json::json!({
                        "container":0,"index":index,"quantity":1,"item_no":13454
                    }))
                    .unwrap()
                })
                .collect(),
        }];
        snapshot.equipped[EquipmentIndex::LeftRing as usize] = Some(13454);
        snapshot.equipped_refs[EquipmentIndex::LeftRing as usize] = Some(reference);
        app.update();
        let row_colors = |world: &mut World| {
            let mut values = world
                .query::<(&EquipText, &TextColor)>()
                .iter(world)
                .filter_map(|(role, color)| match role.0 {
                    EquipRole::StorageRow(row) if row < 3 => Some((row, color.0)),
                    _ => None,
                })
                .collect::<Vec<_>>();
            values.sort_by_key(|entry| entry.0);
            values.into_iter().map(|entry| entry.1).collect::<Vec<_>>()
        };
        assert_eq!(
            row_colors(app.world_mut()),
            [
                item_ui::PENDING_EQUIPMENT,
                theme::LIST_TEXT,
                theme::LIST_TEXT
            ]
        );
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.equipment_pending_item.as_mut().unwrap().item_no = 13455;
        }
        app.update();
        assert_eq!(
            row_colors(app.world_mut()),
            [item_ui::EQUIPPED, theme::LIST_TEXT, theme::LIST_TEXT]
        );
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.equipment_pending_item = None;
            stack.push(MenuKind::EquipInventory);
            stack.current_mut().unwrap().cursor = 1;
        }
        app.update();
        assert_eq!(
            row_colors(app.world_mut()),
            [item_ui::EQUIPPED, theme::LIST_TEXT, theme::LIST_TEXT]
        );
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<&Node, With<EquipScreenRoot>>()
                .single(world)
                .unwrap()
                .display,
            Display::None
        );
    }

    #[test]
    fn sidebar_identity_shows_job_lines_and_item_level_like_the_status_sidebar() {
        use kuluu_snapshot::{CharStats, CliStatusJobContext};
        let mut snapshot = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(7),
            stats: Some(CharStats::default()),
            ..Default::default()
        };
        snapshot.party.push(kuluu_snapshot::PartyMember {
            id: 7,
            act_index: 0,
            name: Some("Surveywtor".into()),
            hp: 1439,
            mp: 229,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        });
        snapshot.received_clistatus_jobs = Some(CliStatusJobContext {
            main_job: 17,
            main_level: 99,
            sub_job: 3,
            sub_level: 49,
        });
        let value = |snapshot: &kuluu_snapshot::SceneSnapshot, role| {
            let summary =
                crate::hud::character_summary::character_summary(snapshot, &Default::default());
            role_value(
                role,
                &summary,
                snapshot,
                snapshot.party.first(),
                EquipmentIndex::Main,
                false,
                "",
                &[],
                &[],
                0,
            )
        };
        let (job, job_color, _) = value(&snapshot, EquipRole::StatusJob);
        assert_eq!(job, "Lv99 Corsair");
        assert_eq!(job_color, theme::PANEL_HIGHLIGHT);
        let (sub_job, _, sub_visible) = value(&snapshot, EquipRole::StatusSubJob);
        assert_eq!(sub_job, "Lv49 White Mage");
        assert!(sub_visible);
        let (item_level, _, _) = value(&snapshot, EquipRole::StatusILvl);
        assert_eq!(item_level, "ILv ---/ Su 0");

        snapshot.received_clistatus_jobs = Some(CliStatusJobContext {
            main_job: 3,
            main_level: 99,
            sub_job: 0,
            sub_level: 0,
        });
        snapshot.stats = Some(CharStats {
            item_level: 119,
            su_level: 5,
            ..Default::default()
        });
        let (job, _, _) = value(&snapshot, EquipRole::StatusJob);
        assert_eq!(job, "Lv99 White Mage");
        let (sub_job, _, sub_visible) = value(&snapshot, EquipRole::StatusSubJob);
        assert_eq!(sub_job, "");
        assert!(!sub_visible);
        let (item_level, _, _) = value(&snapshot, EquipRole::StatusILvl);
        assert_eq!(item_level, "ILv 119/ Su 5");
    }

    #[test]
    fn equipment_session_boundaries_discard_selector_focus_before_reentry() {
        use kuluu_render_ui::input_mode::MenuStack;
        use kuluu_snapshot::Stage;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<super::super::menu::DynamicMenu>()
            .init_resource::<SceneState>()
            .init_resource::<InputMode>()
            .add_plugins(EquipmentUiPlugin::new(Startup));
        for stage in [Stage::Disconnected, Stage::Zoning, Stage::Idle] {
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Equipment);
            stack.push(MenuKind::EquipSlot(0));
            stack.push(MenuKind::EquipmentStorage);
            stack.equipment_container = 16;
            stack.equipment_cursor = 3;
            *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
            app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
            app.update();
            app.world_mut().resource_mut::<SceneState>().snapshot.stage = stage;
            app.update();
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::World
            ));
            app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
            app.update();
            let world = app.world_mut();
            assert_eq!(
                world
                    .query_filtered::<&Node, With<EquipScreenRoot>>()
                    .single(world)
                    .unwrap()
                    .display,
                Display::None
            );
            let mut reopened = MenuStack::root();
            reopened.push(MenuKind::Equipment);
            assert_eq!(reopened.equipment_container, 0);
            assert_eq!(reopened.equipment_cursor, 0);
            *world.resource_mut::<InputMode>() = InputMode::Menu(reopened);
            app.update();
        }
        let mut other = MenuStack::root();
        other.push(MenuKind::Status);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(other);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
        app.update();
        assert!(
            matches!(app.world().resource::<InputMode>(), InputMode::Menu(stack) if stack.current().is_some_and(|l|l.kind==MenuKind::Status))
        );
    }

    #[test]
    fn real_dat_grid_art_uses_the_shared_cell_shape_below_item_icons() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
        stack.push(MenuKind::Equipment);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<kuluu_render_ui::ui_element_atlas::UiAdditiveMaterial>>()
            .init_resource::<kuluu_render_ui::ui_element_atlas::UiElementAtlas>()
            .insert_resource(kuluu_render_ui::ui_element_atlas::UiElementDatRoot(Some(
                std::sync::Arc::new(root),
            )))
            .insert_resource(HudCursorArt::ClientDat)
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<super::super::menu::DynamicMenu>()
            .init_resource::<SceneState>()
            .insert_resource(InputMode::Menu(stack))
            .add_plugins(EquipmentUiPlugin::new(Startup));
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = kuluu_snapshot::Stage::InZone;
        app.update();
        app.update();
        let world = app.world_mut();
        let cells = world
            .query_filtered::<&Children, (With<EquipCellArtReady>, With<EquipCellFrame>)>()
            .iter(world)
            .map(|c| c[0])
            .collect::<Vec<_>>();
        assert_eq!(cells.len(), 16);
        for layer in cells {
            let art = world.get::<EquipCellArt>(layer).unwrap();
            let handle = world
                .get::<MaterialNode<kuluu_render_ui::ui_element_atlas::UiAdditiveMaterial>>(layer)
                .unwrap();
            let material = world
                .resource::<Assets<kuluu_render_ui::ui_element_atlas::UiAdditiveMaterial>>()
                .get(handle.0.id())
                .unwrap();
            assert_eq!(material.color.alpha, 1.0);
            let image = world
                .resource::<Assets<Image>>()
                .get(material.texture.id())
                .unwrap();
            assert_eq!(image.size(), UVec2::splat(32));
            assert!(image
                .data
                .as_ref()
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 194));
            if art.slot == Some(EquipmentIndex::Main) {
                assert!(material.color.green < material.color.red);
            } else {
                assert_eq!(material.color.green, material.color.red);
            }
        }
    }

    #[test]
    fn only_the_equipment_box_with_input_keeps_the_full_fill() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<InputMode>()
            .add_systems(Startup, spawn_equipment_screen)
            .add_systems(Update, update_equipment_box_input);
        // Whether the grid and the item list are drawn weak.
        let weak = |app: &mut App, kinds: &[MenuKind]| {
            let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
            for &kind in kinds {
                stack.push(kind);
            }
            app.insert_resource(InputMode::Menu(stack));
            app.update();
            let world = app.world_mut();
            let grid = world
                .query_filtered::<&super::super::chrome::PanelChrome, With<EquipGridBox>>()
                .single(world)
                .expect("the grid box")
                .lacks_input();
            let list = world
                .query_filtered::<&super::super::chrome::PanelChrome, With<EquipStorageBox>>()
                .single(world)
                .expect("the list box")
                .lacks_input();
            (grid, list)
        };
        let grid = [MenuKind::Equipment];
        let list = [MenuKind::Equipment, MenuKind::EquipSlot(0)];
        let selector = [
            MenuKind::Equipment,
            MenuKind::EquipSlot(0),
            MenuKind::EquipmentStorage,
        ];
        assert_eq!(weak(&mut app, &grid), (false, true));
        assert_eq!(weak(&mut app, &list), (true, false));
        assert_eq!(weak(&mut app, &selector), (true, true));
        assert_eq!(weak(&mut app, &grid), (false, true));
    }

    #[test]
    fn equipment_plugin_projects_stats_and_cleans_up_focus() {
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
        stack.push(MenuKind::Equipment);
        let mut state = SceneState::default();
        state.snapshot.stage = kuluu_snapshot::Stage::InZone;
        state.snapshot.stats = Some(kuluu_snapshot::CharStats {
            attack: 14,
            defense: 24,
            resist: [1, -2, 3, -4, 5, -6, 7, -8],
            ..default()
        });
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<super::super::menu::DynamicMenu>()
            .insert_resource(state)
            .insert_resource(InputMode::Menu(stack))
            .add_plugins((
                EquipmentUiPlugin::new(Startup),
                super::super::gil_panel::CurrentGilPlugin,
            ));
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&EquipScreenRoot>().iter(world).count(), 1);
        let mut projected = world.query::<(&EquipText, &Text)>();
        let values = projected
            .iter(world)
            .filter_map(|(tag, text)| {
                if let EquipRole::Resistance(index) = tag.0 {
                    Some((index, text.0.clone()))
                } else {
                    None
                }
            })
            .collect::<std::collections::BTreeMap<_, _>>();
        assert_eq!(
            values.values().map(String::as_str).collect::<Vec<_>>(),
            ["1", "-2", "3", "-4", "5", "-6", "7", "-8"]
        );
        assert!(projected
            .iter(world)
            .any(|(tag, text)| tag.0 == EquipRole::StatusCombat
                && text.0 == "Attack  14 Defense  24"));
        *world.resource_mut::<InputMode>() = InputMode::World;
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<&Node, With<EquipScreenRoot>>()
                .single(world)
                .unwrap()
                .display,
            Display::None
        );
    }

    #[test]
    fn the_equipment_screen_takes_the_place_of_the_compass_and_clock() {
        use crate::hud::item_screen::{yield_compass_and_clock, CompassClockCluster};
        let mut equipment = kuluu_render_ui::input_mode::MenuStack::root();
        equipment.push(MenuKind::Equipment);
        let mut state = SceneState::default();
        state.snapshot.stage = kuluu_snapshot::Stage::InZone;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<super::super::menu::DynamicMenu>()
            .insert_resource(state)
            .insert_resource(InputMode::Menu(
                kuluu_render_ui::input_mode::MenuStack::root(),
            ))
            .add_plugins(EquipmentUiPlugin::new(Startup))
            .add_systems(Update, yield_compass_and_clock);
        let cluster = app
            .world_mut()
            .spawn((CompassClockCluster, Node::default()))
            .id();
        let display = |app: &App| app.world().get::<Node>(cluster).unwrap().display;
        app.update();
        assert_eq!(display(&app), Display::Flex, "Commands alone keeps them");

        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(equipment);
        app.update();
        assert_eq!(display(&app), Display::None);

        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Menu(kuluu_render_ui::input_mode::MenuStack::root());
        app.update();
        assert_eq!(display(&app), Display::Flex, "both return on Escape");
    }

    /// The focused piece is described on the shared item card: the plate, a white name
    /// and proportional text.
    #[test]
    fn the_equipment_card_is_the_item_description_card() {
        use crate::hud::item_screen::card_checks;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_equipment_screen);
        app.update();
        let world = app.world_mut();
        let texts: Vec<(Entity, Color)> = world
            .query::<(Entity, &EquipText, &TextColor)>()
            .iter(world)
            .filter(|(_, tag, _)| matches!(tag.0, EquipRole::DetailName | EquipRole::DetailRow(_)))
            .map(|(entity, _, color)| (entity, color.0))
            .collect();
        assert_eq!(texts.len(), style::DETAIL_ROWS + 1);
        for (text, color) in texts {
            card_checks::assert_card_text(world, text);
            assert_eq!(color, theme::LIST_TEXT);
        }
        let icon = world
            .query::<(Entity, &EquipIcon)>()
            .iter(world)
            .find(|(_, icon)| matches!(icon.0, IconSlot::Detail))
            .map(|(entity, _)| entity)
            .expect("detail icon");
        card_checks::assert_card_plate(world, icon);
        let badges = world
            .query_filtered::<Entity, With<EquipDetailBadges>>()
            .single(world)
            .unwrap();
        let frame = card_checks::card_of(world, badges);
        card_checks::assert_card_insets(world, frame);
    }

    #[test]
    fn the_status_title_takes_no_row_of_the_identity_box() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .add_systems(Startup, spawn_equipment_screen);
        app.update();
        let world = app.world_mut();
        let title = world
            .query_filtered::<Entity, With<StatusTitle>>()
            .single(world)
            .unwrap();
        let mut node = title;
        while world.get::<super::super::chrome::TitleRow>(node).is_none() {
            node = world.get::<ChildOf>(node).expect("in a title row").parent();
        }
        assert_eq!(
            world.get::<Node>(node).unwrap().position_type,
            PositionType::Absolute
        );
        let name = world
            .query::<(Entity, &EquipText)>()
            .iter(world)
            .find(|(_, text)| text.0 == EquipRole::StatusName)
            .map(|(entity, _)| entity)
            .unwrap();
        let identity = world.get::<ChildOf>(name).unwrap().parent();
        let rows = world
            .get::<Children>(identity)
            .unwrap()
            .iter()
            .filter(|child| world.get::<EquipText>(*child).is_some())
            .count();
        assert_eq!(rows, 4 + 3 + status_panel::PRIMARY_ATTRS.len());
    }

    /// A level 21 Warrior keeps the above-level and other-job weapons in the
    /// Main list, greyed (reference observation, kuluu-next-da43).
    #[test]
    fn main_slot_list_keeps_items_the_job_cannot_equip() {
        use kuluu_snapshot::{ContainerView, InventoryItem};
        let item = |index, item_no| InventoryItem {
            container: 0,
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
        let snap = kuluu_snapshot::SceneSnapshot {
            received_clistatus_jobs: Some(kuluu_snapshot::CliStatusJobContext {
                main_job: 1,
                main_level: 21,
                sub_job: 3,
                sub_level: 10,
            }),
            containers: vec![ContainerView {
                id: 0,
                capacity: 30,
                items: vec![
                    item(1, 18924),
                    item(2, 17465),
                    item(3, 16509),
                    item(4, 20505),
                ],
            }],
            ..default()
        };
        let rows = equipment_storage_rows(&snap, &default(), false, 0, None, None);
        let got: Vec<(u16, bool)> = rows.iter().map(|r| (r.item_no, r.equippable)).collect();
        assert_eq!(
            got,
            [
                (16509, true),
                (17465, false),
                (18924, false),
                (20505, false)
            ],
            "without the install's item table the rows stay in id order"
        );
    }

    /// The candidate card of a Bronze Cap whose extdata is `extdata`: its rows
    /// on the first page and after one turn. `None` without the retail install
    /// whose tables the builders read.
    fn candidate_card_rows(extdata: [u8; 12]) -> Option<[Vec<String>; 2]> {
        const BRONZE_CAP: u16 = 12448;
        let root = ffxi_dat::archive::open_retail_test_install()?;
        if root.profile().name() != "retail-2026-11" {
            return None;
        }
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.current_mut().unwrap().cursor = EquipmentIndex::Head as usize;
        let mut state = SceneState::default();
        state.snapshot.stage = kuluu_snapshot::Stage::InZone;
        state.snapshot.equipped[EquipmentIndex::Head as usize] = Some(BRONZE_CAP);
        state.snapshot.equipped_refs[EquipmentIndex::Head as usize] =
            Some(kuluu_snapshot::EquippedRef {
                container: 0,
                container_index: 1,
            });
        state.snapshot.item_augment_headers = vec![kuluu_snapshot::ItemAugmentHeader {
            container: 0,
            slot: 1,
            item: BRONZE_CAP,
            kind: extdata[0],
            sub_kind: extdata[1],
            extdata,
        }];
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .insert_resource(ItemDatRoot(Some(std::sync::Arc::new(root))))
            .init_resource::<ItemIconCache>()
            .init_resource::<super::super::menu::DynamicMenu>()
            .insert_resource(state)
            .insert_resource(InputMode::Menu(stack))
            .add_plugins(EquipmentUiPlugin::new(Startup));
        let rows = |app: &mut App| {
            app.update();
            let world = app.world_mut();
            let mut rows: Vec<(usize, String)> = world
                .query::<(&EquipText, &TintedText, &Node)>()
                .iter(world)
                .filter_map(|(tag, text, node)| match tag.0 {
                    EquipRole::DetailRow(i) if node.display != Display::None => {
                        Some((i, text.0.clone()))
                    }
                    _ => None,
                })
                .collect();
            rows.sort();
            rows.into_iter().map(|(_, row)| row).collect::<Vec<_>>()
        };
        let first = rows(&mut app);
        app.world_mut()
            .resource_mut::<EquipmentDetailPage>()
            .0
            .request_turn();
        let turned = rows(&mut app);
        Some([first, turned])
    }

    #[test]
    fn the_candidate_card_shows_the_instance_summary_and_page() {
        let serial = [0x02, 0x10, 0, 0, 0x64, 0, 0x2A, 0, 0, 0, 0, 0];
        if let Some([first, turned]) = candidate_card_rows(serial) {
            assert_eq!(first.last().unwrap(), "<Bahamut No. 00042>");
            assert_eq!(first, turned, "no page lines, so nothing turns");
        }
        let ranked = [0x03, 0x80, 0, 0, 0xA0, 0x0F, 0xA8, 0x05, 1, 0, 0, 0];
        if let Some([first, turned]) = candidate_card_rows(ranked) {
            let arrow = crate::hud::chat_panel::PROMPT_MARKER;
            assert_eq!(
                first.last().unwrap(),
                &format!("<Type:A/Rank:10[30]/NextRP:10300> {arrow}")
            );
            assert!(turned.contains(&"[1]Chance of double damage +20% ".to_string()));
            assert!(turned.contains(&"[2]\"Store TP\"+10 ".to_string()));
        }
    }

    #[test]
    fn a_card_row_takes_its_alignment_and_colour_from_the_page() {
        fn lay(mut rows: Query<(&EquipText, &mut Node, &mut TextLayout, &mut TextColor)>) {
            let page = CardPage {
                rows: vec![String::new(); 3],
                charge: Some(1),
                charge_color: theme::TIMER,
                summary: Some(2),
                summary_capped: true,
                ..Default::default()
            };
            for (tag, mut node, mut layout, mut color) in &mut rows {
                if let EquipRole::DetailRow(i) = tag.0 {
                    color.0 = lay_detail_row(&page, i, &mut node, &mut layout, theme::TEXT);
                }
            }
        }
        let mut app = App::new();
        app.add_systems(Update, lay);
        let rows: Vec<Entity> = (0..3)
            .map(|i| {
                app.world_mut()
                    .spawn((
                        EquipText(EquipRole::DetailRow(i)),
                        Node::default(),
                        TextLayout::default(),
                        TextColor(theme::TEXT),
                    ))
                    .id()
            })
            .collect();
        app.update();
        let row = |i: usize| {
            let row = app.world().entity(rows[i]);
            (
                row.get::<Node>().unwrap().align_self,
                row.get::<TextLayout>().unwrap().linebreak,
                row.get::<TextColor>().unwrap().0,
            )
        };
        let wrap = bevy::text::LineBreak::WordBoundary;
        let one_line = bevy::text::LineBreak::NoWrap;
        assert_eq!(row(0), (AlignSelf::Auto, wrap, theme::TEXT));
        assert_eq!(row(1), (AlignSelf::FlexEnd, wrap, theme::TIMER));
        assert_eq!(row(2), (AlignSelf::FlexEnd, one_line, theme::RANK_CAP));
    }

    #[test]
    fn a_held_item_walks_its_own_slots_and_a_worn_one_stays() {
        const BRONZE_DAGGER: u16 = 16448;
        let reference = kuluu_snapshot::EquippedRef {
            container: 0,
            container_index: 1,
        };
        let choice = kuluu_render_ui::input_mode::EquipmentItemChoice {
            reference,
            item_no: BRONZE_DAGGER,
        };
        let mut snapshot = kuluu_snapshot::SceneSnapshot::default();
        let slots = held_item_slots(&snapshot, choice).unwrap();
        assert_eq!(slots, [0, 1]);
        assert_eq!(step_among(&slots, 1, 1), 0);
        assert_eq!(step_among(&slots, 0, -1), 1);
        assert_eq!(step_among(&slots, 0, 0), 0, "Up and Down");
        snapshot.equipped_refs[1] = Some(reference);
        let own = held_item_slots(&snapshot, choice).unwrap();
        assert_eq!(own, [1]);
        assert_eq!(step_among(&own, 1, 1), 1);
    }

    #[test]
    fn ammo_slot_and_list_rows_show_stack_counts() {
        use crate::hud::menu::DynamicMenu;
        use kuluu_snapshot::{ContainerView, EquippedRef, InventoryItem};
        let stackable = (1..u16::MAX)
            .find(|&id| {
                ffxi_vocab::equip_info::lookup(id).is_some()
                    && ffxi_vocab::item_names::lookup(id).is_some()
                    && ffxi_vocab::item_flags::stack_size(id) > 1
            })
            .expect("a stackable equipment item");
        let item = |index, item_no, quantity| InventoryItem {
            container: 0,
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
        };
        let mut snap = kuluu_snapshot::SceneSnapshot {
            containers: vec![ContainerView {
                id: 0,
                capacity: 30,
                items: vec![item(1, stackable, 96)],
            }],
            ..default()
        };
        snap.equipped_refs[EquipmentIndex::Ammo as usize] = Some(EquippedRef {
            container: 0,
            container_index: 1,
        });
        assert_eq!(
            equipped_count(&snap, EquipmentIndex::Ammo).as_deref(),
            Some("96")
        );
        assert_eq!(equipped_count(&snap, EquipmentIndex::Main), None);
        let rows = equipment_storage_rows(&snap, &DynamicMenu::default(), false, 0, None, None);
        assert_eq!(rows[0].count.as_deref(), Some("96"));
        snap.containers[0].items[0].quantity = 95;
        assert_eq!(
            equipped_count(&snap, EquipmentIndex::Ammo).as_deref(),
            Some("95")
        );
    }

    #[test]
    fn grid_focus_restores_full_equipment_inventory_after_candidates() {
        use crate::hud::menu::{DynamicMenu, DynamicMenuAction, DynamicMenuRow};
        use kuluu_snapshot::{ContainerView, InventoryItem};
        let item = |index, item_no| InventoryItem {
            container: 0,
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
        let snap = kuluu_snapshot::SceneSnapshot {
            containers: vec![ContainerView {
                id: 0,
                capacity: 30,
                items: vec![
                    item(0, 0),
                    item(1, 12754),
                    item(2, 16535),
                    item(3, 16534),
                    item(4, 4570),
                    item(5, 16448),
                    item(6, 12631),
                ],
            }],
            ..default()
        };
        let dynamic = DynamicMenu {
            rows: vec![DynamicMenuRow {
                label: "Hume M Gloves".into(),
                action: DynamicMenuAction::EquipItem {
                    container: 0,
                    container_index: 1,
                    equip_slot: EquipmentIndex::Hands as u8,
                    item_no: 12754,
                },
            }],
            ..default()
        };
        let ids = |active| {
            equipment_storage_rows(&snap, &dynamic, active, 0, None, None)
                .iter()
                .map(|item| item.item_no)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(false), [16448, 16534, 16535, 12631, 12754]);
        assert_eq!(ids(true), [12754]);
        assert_eq!(ids(false), [16448, 16534, 16535, 12631, 12754]);
    }

    #[test]
    fn grid_covers_all_16_slots_once() {
        let mut seen = [false; 16];
        for row in EQUIP_GRID.iter() {
            for &slot in row.iter() {
                assert!(!seen[slot as usize], "slot {slot:?} appears twice");
                seen[slot as usize] = true;
            }
        }
        assert!(seen.iter().all(|&s| s), "every slot present");
    }

    #[test]
    fn grid_rows_are_retail_groups() {
        use EquipmentIndex::*;
        // Row 0 = weapons (Main/Sub/Ranged/Ammo); column 0 = Main/Head/Body/Back.
        assert_eq!(EQUIP_GRID[0], [Main, Sub, Range, Ammo]);
        assert_eq!(
            [
                EQUIP_GRID[0][0],
                EQUIP_GRID[1][0],
                EQUIP_GRID[2][0],
                EQUIP_GRID[3][0]
            ],
            [Main, Head, Body, Back]
        );
    }

    #[test]
    fn grid_move_steps_and_wraps_at_the_edges() {
        let (main, ammo) = (EquipmentIndex::Main as u8, EquipmentIndex::Ammo as u8);
        let (back, feet) = (EquipmentIndex::Back as u8, EquipmentIndex::Feet as u8);
        assert_eq!(grid_move(main, 1, 0), EquipmentIndex::Sub as u8);
        assert_eq!(grid_move(main, 0, 1), EquipmentIndex::Head as u8);
        assert_eq!(grid_move(main, 0, -1), back, "up from the top row");
        assert_eq!(grid_move(main, -1, 0), ammo, "left from the first column");
        assert_eq!(grid_move(back, 0, 1), main, "down from the bottom row");
        assert_eq!(grid_move(feet, 1, 0), back, "right from the last column");
    }
}

#[derive(Component)]
struct EquipmentHeader;

#[derive(Component)]
struct EquipmentRow(usize);

/// Logical hit index captured with the rendered row; empty slots have no target.
#[derive(Component, Default)]
struct EquipmentRowCursor(Option<usize>);
#[derive(Component)]
struct EquipmentScrollTrack;
#[derive(Component)]
struct EquipmentScrollThumb;

#[cfg(test)]
mod viewport_tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;

    #[test]
    fn equipment_projection_rebuilds_fresh_rows_before_rebasing_or_resolving_hits() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<super::super::menu::DynamicMenu>()
            .init_resource::<SceneState>()
            .init_resource::<InputMode>()
            .add_plugins(EquipmentUiPlugin::new(Startup));
        let snapshot = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
        snapshot.stage = kuluu_snapshot::Stage::InZone;
        snapshot.containers = vec![kuluu_snapshot::ContainerView {
            id: 0,
            capacity: 30,
            items: (1..=20)
                .map(|index| {
                    serde_json::from_value(serde_json::json!({
                        "container":0,"index":index,"quantity":1,
                        "item_no":match index {1=>16448,2=>16534,3=>16535,_=>13454},
                    }))
                    .unwrap()
                })
                .collect(),
        }];
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Equipment);
        stack.push(MenuKind::EquipInventory);
        stack.current_mut().unwrap().cursor = 13;
        stack.equipment_viewport.start = 11;
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        let world = app.world_mut();
        assert_eq!(
            world
                .resource::<super::super::menu::DynamicMenu>()
                .rows
                .len(),
            20
        );
        assert_eq!(
            world
                .query_filtered::<&Node, With<EquipmentHeader>>()
                .single(world)
                .unwrap()
                .display,
            Display::None
        );
        let mapped = world
            .query::<(&EquipmentRow, &EquipmentRowCursor)>()
            .iter(world)
            .map(|(r, c)| (r.0, c.0))
            .collect::<Vec<_>>();
        assert!(mapped.contains(&(0, Some(11))) && mapped.contains(&(9, Some(20))));
        let InputMode::Menu(stack) = &mut *world.resource_mut::<InputMode>() else {
            panic!("menu")
        };
        stack.pop();
        stack.push(MenuKind::EquipSlot(0));
        world
            .resource_mut::<super::super::menu::DynamicMenu>()
            .rows
            .clear();
        app.update();
        let world = app.world_mut();
        let InputMode::Menu(stack) = world.resource::<InputMode>() else {
            panic!("menu")
        };
        assert_eq!(
            (
                stack.current().unwrap().cursor,
                stack.equipment_viewport.start
            ),
            (2, 0)
        );
        assert_eq!(
            world
                .resource::<super::super::menu::DynamicMenu>()
                .rows
                .len(),
            3
        );
        assert_eq!(
            world
                .query_filtered::<&Node, With<EquipmentHeader>>()
                .single(world)
                .unwrap()
                .display,
            Display::Flex
        );
        let InputMode::Menu(stack) = &mut *world.resource_mut::<InputMode>() else {
            panic!("menu")
        };
        stack.pop();
        stack.push(MenuKind::EquipInventory);
        stack.current_mut().unwrap().cursor = 20;
        stack.equipment_viewport.start = 11;
        stack.pop();
        stack.push(MenuKind::EquipInventory);
        world
            .resource_mut::<super::super::menu::DynamicMenu>()
            .rows
            .clear();
        app.update();
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu")
        };
        assert_eq!(
            (
                stack.current().unwrap().cursor,
                stack.equipment_viewport.start
            ),
            (20, 11)
        );
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::hud::row_budget_probe::{app, assert_fixed, cases};
    use kuluu_render_ui::input_mode::MenuStack;

    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            let mut stack = MenuStack::root();
            stack.push(MenuKind::Equipment);
            laid.init_resource::<crate::hud::item_dat_root::ItemDatRoot>()
                .init_resource::<crate::hud::item_dat_root::ItemIconCache>()
                .init_resource::<crate::hud::menu::DynamicMenu>()
                .init_resource::<kuluu_render_core::snapshot::SceneState>()
                .insert_resource(InputMode::Menu(stack))
                .add_plugins(EquipmentUiPlugin::new(Startup));
            laid.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .stage = kuluu_snapshot::Stage::InZone;
            let case = format!("{window} x{scale}");
            assert_fixed::<EquipScreenRoot>(&mut laid, window, scale, Some(2.0), &case);
        }
    }
}
