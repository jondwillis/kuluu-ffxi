//! The examine page of a key item that an event script shows (opcode 0xCC case 0x20).
//!
//! It has the frame, place and text of the page a player reads from the Key Items list. It takes
//! no input: the script closes it, and so does the end of the event.

use bevy::prelude::*;
use kuluu_render_core::cutscene_mode::CutsceneMode;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHideExempt;
use kuluu_render_ui::input_mode::MenuKind;

use super::{list_labels, KeyItemDescriptions, PAGE_ROWS};
use crate::hud::chrome;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_list::{self, MenuList, MenuListRow, RowText, FRAME_PADDING};
use crate::hud::style;

#[derive(Component)]
pub(super) struct EventKeyItemWindow;

#[derive(Component)]
pub(super) struct EventKeyItemText;

pub(super) fn spawn_event_key_item(mut commands: Commands) {
    let (mut node, fill, border) = chrome::menu_frame();
    node.display = Display::None;
    node.min_width = style::space::PANEL_WIDTH.times(3.25).val();
    node.padding = UiRect::vertical(FRAME_PADDING.val());
    node.min_height = super::window_min_height(PAGE_ROWS);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            EventKeyItemWindow,
            HudHideExempt,
            HudPlace::at(HudRegion::LeftStack),
            node,
            fill,
            border,
            GlobalZIndex(crate::hud::item_ui::WINDOW_Z),
        ))
        .with_children(|window| {
            window
                .spawn((
                    EventKeyItemText,
                    MenuList::default(),
                    RowText::List,
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        ..default()
                    },
                ))
                .with_children(|list| {
                    menu_list::spawn_slots_in(list, RowText::List, PAGE_ROWS, |row, _| {
                        row.entry::<Node>()
                            .and_modify(|mut node| node.height = menu_list::ROW_HEIGHT.val());
                    });
                });
        });
}

pub(super) fn update_event_key_item(
    mode: Option<Res<CutsceneMode>>,
    scene: Res<SceneState>,
    texts: Option<Res<KeyItemDescriptions>>,
    mut windows: Query<&mut Node, With<EventKeyItemWindow>>,
    mut lists: Query<&mut MenuList, With<EventKeyItemText>>,
) {
    let (Ok(mut window), Ok(mut list)) = (windows.single_mut(), lists.single_mut()) else {
        return;
    };
    let shown = mode.and_then(|mode| mode.key_item_view);
    let display = if shown.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if window.display != display {
        window.display = display;
    }
    let rows = shown.map_or_else(Vec::new, |id| {
        list_labels(
            MenuKind::KeyItemDetail { id },
            &scene.snapshot,
            texts.as_deref(),
        )
    });
    list.set_if_neq(MenuList {
        rows: rows.iter().take(PAGE_ROWS).map(MenuListRow::new).collect(),
        ..default()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_list::probe;

    fn view(app: &mut App) -> (Display, Vec<String>) {
        app.update();
        let world = app.world_mut();
        let display = world
            .query_filtered::<&Node, With<EventKeyItemWindow>>()
            .single(world)
            .expect("one window")
            .display;
        let list = world
            .query_filtered::<Entity, With<EventKeyItemText>>()
            .single(world)
            .expect("one list");
        let rows = probe::shown(app.world(), list);
        (display, rows.into_iter().map(|row| row.label).collect())
    }

    #[test]
    fn the_event_shows_changes_and_closes_the_key_item_page() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<CutsceneMode>()
            .add_systems(Startup, spawn_event_key_item)
            .add_systems(Update, update_event_key_item.before(menu_list::MenuListSet));
        probe::add_draw(&mut app);
        assert_eq!(view(&mut app).0, Display::None);
        app.world_mut().resource_mut::<CutsceneMode>().key_item_view = Some(1);
        let (display, rows) = view(&mut app);
        assert_eq!(display, Display::Flex);
        assert_eq!(rows[0], "\u{2022} Zeruhn Report");
        app.world_mut().resource_mut::<CutsceneMode>().end();
        assert_eq!(view(&mut app).0, Display::None, "the event end closes it");
    }

    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        use crate::hud::row_budget_probe::{app, assert_fixed, cases};
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            laid.init_resource::<SceneState>()
                .insert_resource(CutsceneMode {
                    key_item_view: Some(1),
                    ..default()
                })
                .add_systems(Startup, spawn_event_key_item)
                .add_systems(Update, update_event_key_item);
            let case = format!("{window} x{scale}");
            assert_fixed::<EventKeyItemWindow>(&mut laid, window, scale, Some(2.0), &case);
        }
    }
}
