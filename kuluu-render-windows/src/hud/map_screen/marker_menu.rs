//! The Markers list's slot menu and page arrows.
//!
//! Both hang off the Markers list panel. The slot menu stands left of the
//! list with its first row level with the cursor slot. The page arrows stand
//! outside the frame at both ends of the first row.

use crate::hud::style::pt;
use bevy::prelude::*;

use super::{
    map_open, panel_width, slot_menu, MapMarker, MapMarkers, MapScreenState, MapSubMode,
    SlotMenuAction, EMPTY_SLOT_MENU, MARKER_SLOT_ROWS,
};
use crate::hud::menu_list::{self, MenuList, MenuListRow};
use crate::hud::style;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;

/// The Markers page arrows: the HUD font's triangles in red.
const PAGE_ARROW_LEFT: &str = "\u{25c4}";
const PAGE_ARROW_RIGHT: &str = "\u{25ba}";
const PAGE_ARROW_SIZE: style::Length = style::Length::points(14.0);
const PAGE_ARROW_COLOR: Color = Color::srgb_u8(204, 40, 28);
/// The slot menu overlaps the Markers list frame up to its pills, as in the
/// reference.
const SLOT_MENU_OVERLAP: style::Length = style::Length::points(10.0);

/// A Markers list page arrow.
#[derive(Component)]
pub struct MapPageArrow;

/// The slot menu beside the Markers list.
#[derive(Component)]
pub struct MapSlotMenuRoot;

/// The slot menu beside the cursor slot, while it is open.
fn slot_menu_list(state: &MapScreenState, slots: &[Option<&MapMarker>]) -> Option<MenuList> {
    if state.mode != MapSubMode::Markers || !state.marker_menu_open {
        return None;
    }
    let placed = slots
        .get(state.marker_slot())
        .copied()
        .flatten()
        .is_some_and(|m| m.world.is_some());
    Some(MenuList {
        rows: slot_menu(placed)
            .iter()
            .map(|(label, action)| MenuListRow {
                enabled: *action != SlotMenuAction::Mark,
                ..MenuListRow::pill(*label)
            })
            .collect(),
        cursor: Some(state.slot_menu_cursor(placed)),
        focused: true,
        ..default()
    })
}

/// The red page arrows at both ends of the Markers list's first row, outside
/// the frame, as the reference draws them on every marker page.
pub(super) fn spawn_page_arrows(panel: &mut ChildSpawnerCommands) {
    for (glyph, left_side) in [(PAGE_ARROW_LEFT, true), (PAGE_ARROW_RIGHT, false)] {
        let mut node = Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            top: crate::hud::chrome::menu_frame().0.padding.top,
            height: menu_list::ROW_HEIGHT.val(),
            align_items: AlignItems::Center,
            ..default()
        };
        if left_side {
            node.right = Val::Percent(100.0);
        } else {
            node.left = Val::Percent(100.0);
        }
        panel.spawn((MapPageArrow, node)).with_children(|holder| {
            style::spawn_outlined(
                holder,
                Node::default(),
                (),
                glyph,
                PAGE_ARROW_SIZE,
                PAGE_ARROW_COLOR,
            );
        });
    }
}

/// The hidden slot menu. It stands left of the Markers list, overlapping its
/// edge, with its first row level with the cursor slot.
pub(super) fn spawn_slot_menu(panel: &mut ChildSpawnerCommands) {
    let (mut node, bg, bd) = crate::hud::chrome::menu_frame();
    node.display = Display::None;
    node.position_type = PositionType::Absolute;
    node.right = Val::Percent(100.0);
    node.margin.right = (-SLOT_MENU_OVERLAP).val();
    node.width = panel_width(1.0);
    panel
        .spawn((MapSlotMenuRoot, MenuList::default(), node, bg, bd))
        .with_children(|col| {
            crate::hud::chrome::spawn_title_row(col, |row| {
                style::spawn_title(row, (), MapSubMode::Markers.title());
            });
            menu_list::spawn_slots(col, EMPTY_SLOT_MENU.len(), |_, _| {});
        });
}

/// Shows the Markers page arrows and the slot menu beside the cursor slot.
pub(in crate::hud) fn update_map_marker_menu(
    mode: Res<InputMode>,
    map_state: Res<MapScreenState>,
    scene_state: Res<SceneState>,
    map_markers: Res<MapMarkers>,
    mut arrows: Query<&mut Node, (With<MapPageArrow>, Without<MapSlotMenuRoot>)>,
    mut menu_q: Query<(&mut Node, &mut MenuList), With<MapSlotMenuRoot>>,
) {
    let markers_open = map_open(&mode) && map_state.mode == MapSubMode::Markers;
    let arrow_display = if markers_open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut arrows {
        if node.display != arrow_display {
            node.display = arrow_display;
        }
    }
    let zone = map_state
        .displayed_zone(scene_state.snapshot.zone_id)
        .unwrap_or(0);
    let want = markers_open
        .then(|| slot_menu_list(&map_state, &map_markers.listed(zone, map_state.event_view)))
        .flatten();
    let frame = crate::hud::chrome::menu_frame().0;
    let px = |v: Val| if let Val::Px(px) = v { px } else { 0.0 };
    for (mut node, mut list) in &mut menu_q {
        // Rows are rem high and the frame's padding and gaps are pixels, so
        // the offset takes one unit in `top` and the other in the margin.
        let row = (map_state.cursor % MARKER_SLOT_ROWS) as f32;
        let top = menu_list::ROW_HEIGHT.times(row).val();
        let margin = pt(row * px(frame.row_gap) - px(frame.border.top));
        if node.top != top {
            node.top = top;
        }
        if node.margin.top != margin {
            node.margin.top = margin;
        }
        menu_list::present_with_min_width(&mut node, &mut list, want.clone(), panel_width(1.0));
    }
}

impl MapScreenState {
    /// The slot menu cursor for a slot that holds a placed marker (`placed`)
    /// or an empty slot.
    pub fn slot_menu_cursor(&self, placed: bool) -> usize {
        if placed {
            self.marker_menu_cursor
        } else {
            self.empty_menu_cursor
        }
    }

    /// Mutable form of [`Self::slot_menu_cursor`].
    pub fn slot_menu_cursor_mut(&mut self, placed: bool) -> &mut usize {
        if placed {
            &mut self.marker_menu_cursor
        } else {
            &mut self.empty_menu_cursor
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::map_screen::MARKER_SLOTS;

    fn origin() -> kuluu_snapshot::Vec3 {
        kuluu_snapshot::Vec3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }

    #[test]
    fn the_slot_menu_rows_follow_the_slot_kind_with_mark_dim() {
        let mut state = MapScreenState {
            mode: MapSubMode::Markers,
            cursor: 1,
            marker_menu_open: true,
            marker_menu_cursor: 2,
            ..Default::default()
        };
        let empty = slot_menu_list(&state, &[None; MARKER_SLOTS]).unwrap();
        let labels = |list: &MenuList| {
            list.rows
                .iter()
                .map(|r| (r.label.clone(), r.enabled, r.pill))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels(&empty),
            [
                ("Mark".into(), false, true),
                ("Markers".into(), true, true),
                ("Change Name".into(), true, true),
            ]
        );
        assert_eq!((empty.cursor, empty.focused), (Some(2), true));
        let camp = MapMarker::at(origin(), "Camp");
        let mut slots = [None; MARKER_SLOTS];
        slots[1] = Some(&camp);
        let placed = slot_menu_list(&state, &slots).unwrap();
        assert_eq!(
            labels(&placed),
            [
                ("Check".into(), true, true),
                ("Delete".into(), true, true),
                ("Change Name".into(), true, true),
            ]
        );
        state.marker_menu_open = false;
        assert_eq!(slot_menu_list(&state, &slots), None);
    }

    #[test]
    fn slots_keep_their_own_slot_and_fill_free_slots_in_saved_order() {
        let mut markers = MapMarkers::default();
        markers.by_zone.insert(
            7,
            vec![
                MapMarker::at(origin(), "old0"),
                MapMarker {
                    slot: Some(0),
                    ..MapMarker::at(origin(), "zero")
                },
                MapMarker::at(origin(), "old1"),
            ],
        );
        let labels = |m: &MapMarkers| {
            m.slots(7)
                .iter()
                .map(|s| s.map(|m| m.label.clone()).unwrap_or_default())
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&markers)[..3], ["zero", "old0", "old1"]);
        markers.set_slot(7, 5, Some(MapMarker::at(origin(), "five")));
        markers.set_slot(7, 1, None);
        assert_eq!(labels(&markers)[..6], ["zero", "", "old1", "", "", "five"]);
        assert!(markers.for_zone(7).iter().all(|m| m.slot.is_some()));
    }

    #[test]
    fn the_empty_slot_menu_row_survives_a_close_and_a_new_session_starts_at_the_first() {
        let mut state = MapScreenState {
            mode: MapSubMode::Markers,
            marker_menu_open: true,
            ..Default::default()
        };
        *state.slot_menu_cursor_mut(false) = 2;
        *state.slot_menu_cursor_mut(true) = 1;

        state.reset();

        assert_eq!(
            state.slot_menu_cursor(false),
            2,
            "the empty slot row is kept"
        );
        assert_eq!(
            state.slot_menu_cursor(true),
            0,
            "the placed slot row is cleared"
        );
        assert!(!state.marker_menu_open);
        let fresh = MapScreenState::default();
        assert_eq!(
            (fresh.slot_menu_cursor(false), fresh.slot_menu_cursor(true)),
            (0, 0)
        );
    }

    #[test]
    fn the_placed_slot_menu_keeps_its_own_row_and_both_menus_keep_three_rows() {
        let mut state = MapScreenState::default();
        *state.slot_menu_cursor_mut(false) = 2;
        *state.slot_menu_cursor_mut(true) = 1;

        assert_eq!((state.marker_menu_cursor, state.empty_menu_cursor), (1, 2));
        assert_eq!(crate::hud::map_screen::slot_menu(true).len(), 3);
        assert_eq!(crate::hud::map_screen::slot_menu(false).len(), 3);
    }
}
