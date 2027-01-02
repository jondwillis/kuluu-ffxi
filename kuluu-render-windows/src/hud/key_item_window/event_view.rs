//! The examine page of a key item that an event script shows (opcode 0xCC case 0x20).
//!
//! It has the frame, place and text of the page a player reads from the Key Items list. It takes
//! no input: the script closes it, and so does the end of the event.

use bevy::prelude::*;
use kuluu_render_core::cutscene_mode::CutsceneMode;
use kuluu_render_ui::hud_hide::HudHideExempt;

use super::page::{self, KeyItemPage};
use super::PAGE_ROWS;
use crate::hud::chrome;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_list::FRAME_PADDING;

#[derive(Component)]
pub(super) struct EventKeyItemWindow;

pub(super) fn spawn_event_key_item(mut commands: Commands) {
    let (mut node, fill, border) = chrome::menu_frame();
    node.display = Display::None;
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
        .with_children(page::spawn);
}

pub(super) fn update_event_key_item(
    mode: Option<Res<CutsceneMode>>,
    mut windows: Query<(&mut Node, &Children), With<EventKeyItemWindow>>,
    mut pages: Query<&mut KeyItemPage>,
) {
    let shown = mode.and_then(|mode| mode.key_item_view);
    let display = if shown.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for (mut window, children) in &mut windows {
        if window.display != display {
            window.display = display;
        }
        for child in children.iter() {
            if let Ok(mut page) = pages.get_mut(child) {
                page.set_if_neq(KeyItemPage(shown));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_list::{self, probe};

    fn view(app: &mut App) -> (Display, Vec<String>, String) {
        app.update();
        let world = app.world_mut();
        let display = world
            .query_filtered::<&Node, With<EventKeyItemWindow>>()
            .single(world)
            .expect("one window")
            .display;
        let name = world
            .query_filtered::<Entity, With<page::PageName>>()
            .single(world)
            .expect("one name");
        let description = world
            .query_filtered::<&Text, With<page::PageDescription>>()
            .single(world)
            .expect("one description")
            .0
            .clone();
        let rows = probe::shown(app.world(), name);
        let names = rows.into_iter().map(|row| row.label).collect();
        (display, names, description)
    }

    #[test]
    fn the_event_shows_changes_and_closes_the_key_item_page() {
        let entry = ffxi_dat::KeyItemText {
            category: 1,
            section: None,
            name: "weathered Haverton hat".into(),
            plural: String::new(),
            description: vec![String::new(), "A long-brimmed hat.".into()],
        };
        let table = ffxi_dat::KeyItemTextTable::from_entries([(2842, entry)].into());
        let mut app = App::new();
        app.init_resource::<CutsceneMode>()
            .insert_resource(crate::hud::key_item_detail::KeyItemDescriptions(table))
            .add_systems(Startup, spawn_event_key_item)
            .add_systems(
                Update,
                (update_event_key_item, page::draw)
                    .chain()
                    .before(menu_list::MenuListSet),
            );
        probe::add_draw(&mut app);
        assert_eq!(view(&mut app).0, Display::None);
        app.world_mut().resource_mut::<CutsceneMode>().key_item_view = Some(2842);
        let (display, names, description) = view(&mut app);
        assert_eq!(display, Display::Flex);
        assert_eq!(names, ["Weathered Haverton hat"]);
        assert_eq!(description, "\nA long-brimmed hat.");
        app.world_mut().resource_mut::<CutsceneMode>().end();
        assert_eq!(view(&mut app).0, Display::None, "the event end closes it");
    }

    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        use crate::hud::row_budget_probe::{app, assert_fixed, cases};
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            laid.insert_resource(CutsceneMode {
                key_item_view: Some(1),
                ..default()
            })
            .add_systems(Startup, spawn_event_key_item)
            .add_systems(Update, (update_event_key_item, page::draw).chain());
            let case = format!("{window} x{scale}");
            assert_fixed::<EventKeyItemWindow>(&mut laid, window, scale, Some(2.0), &case);
        }
    }
}
