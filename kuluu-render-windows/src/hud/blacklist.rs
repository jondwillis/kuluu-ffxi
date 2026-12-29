//! The Blacklist window (reference `blklist`) and its Options side menu
//! (`blkmain`), from the observed frames in
//! docs/blacklist-mutelist-reference-observations-implement-ad37-w55-20261216.json
//! and docs/social-window-chrome-reference-observations-implement-084c-w95-20261224.json.
//! An empty list shows one pink line and no cursor. A row opens Options with
//! one row, Delete, and the list panel dims behind it. Both boxes are menu
//! windows; the dimmed list takes the unfocused window body and no cursor bar.

use bevy::prelude::*;

use crate::hud::chrome::{self, menu_frame, PanelChrome};
use crate::hud::list_view;
use crate::hud::menu::DynamicMenu;
use crate::hud::menu_list::{self, MenuList, MenuListRow, MenuListSet};
use crate::hud::style::{self, space, text_size, theme, Length};
use crate::hud::typography::CatalogueItalic;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

pub const EMPTY_TEXT: &str = "No entries in blacklist.";
pub const OPTIONS_TITLE: &str = "Options";
pub const DELETE_LABEL: &str = "Delete";
pub const DELETE_HELP: &str = "Delete from blacklist.";
const EMPTY_COLOR: Color = Color::srgb_u8(255, 160, 200);
/// Reference names start 21 points into the pane, one of them its border.
const NAME_INSET: Length = Length::points(20.0);
const NAME_END: Length = Length::points(6.0);
/// The cursor bar starts just under the top and left borders and stops short of
/// the right one.
const PANE_TOP: Length = Length::points(2.0);
const PANE_END: Length = Length::points(6.0);
/// The empty-list line sits lower and further in than a name row.
const EMPTY_INSET: Length = Length::points(34.0);
const EMPTY_DROP: Length = Length::points(26.0);

/// Help-bar title and hint of a Blacklist level.
pub fn help_for(kind: MenuKind) -> (&'static str, &'static str) {
    match kind {
        MenuKind::BlacklistOptions => ("Blacklist", DELETE_HELP),
        _ => ("Blacklist", ""),
    }
}

#[derive(Component)]
pub(super) struct BlacklistPanel;
#[derive(Component)]
struct BlacklistBody;
#[derive(Component)]
struct BlacklistOptionsBox;

/// Draws the Blacklist window and the Options box. Omitting it leaves the
/// window with no presentation.
pub struct BlacklistPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl BlacklistPresentationPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for BlacklistPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.init_resource::<DynamicMenu>()
            .add_systems(self.spawn_schedule, spawn_blacklist_panels)
            .add_systems(Update, update_blacklist_panels.before(MenuListSet));
    }
}

fn spawn_blacklist_panels(mut commands: Commands) {
    let (mut node, bg, chrome) = menu_frame();
    node.position_type = PositionType::Absolute;
    node.top = space::BELOW_TOP_ROW.val();
    node.left = space::MARGIN.val();
    node.width = space::LIST_PANE_WIDTH.val();
    node.min_height = space::LIST_PANE_HEIGHT.val();
    node.display = Display::None;
    node.padding.left = Val::ZERO;
    node.padding.right = PANE_END.val();
    node.padding.top = PANE_TOP.val();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            BlacklistPanel,
            crate::hud::item_screen::CoversCompassClock,
            node,
            bg,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                BlacklistBody,
                Node {
                    flex_direction: FlexDirection::Column,
                    width: Val::Percent(100.0),
                    ..default()
                },
            ));
        });

    let (list, mut node, bg, chrome) = menu_list::frame();
    node.position_type = PositionType::Absolute;
    node.top = space::BELOW_TOP_ROW.val();
    node.right = space::MARGIN.val();
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            BlacklistOptionsBox,
            list,
            node,
            bg,
            chrome,
            GlobalZIndex(style::WINDOW_Z + 1),
        ))
        .with_children(|list| {
            chrome::spawn_title_row(list, |row| style::spawn_title(row, (), OPTIONS_TITLE));
            menu_list::spawn_slots(list, 1, |_, _| {});
        });
}

/// The kind on top and its cursor, when it belongs to the Blacklist.
fn open_level(mode: &InputMode) -> Option<(MenuKind, usize)> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    stack
        .current()
        .filter(|l| matches!(l.kind, MenuKind::Blacklist | MenuKind::BlacklistOptions))
        .map(|l| (l.kind, l.cursor))
}

type PanelFilter = (With<BlacklistPanel>, Without<BlacklistOptionsBox>);
type OptionsFilter = (With<BlacklistOptionsBox>, Without<BlacklistPanel>);

fn update_blacklist_panels(
    mut commands: Commands,
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    mut dynamic: ResMut<DynamicMenu>,
    mut shown: Local<Option<(bool, Option<usize>, Vec<String>)>>,
    mut panel: Query<(Entity, &mut Node), PanelFilter>,
    mut options: Query<(&mut MenuList, &mut Node), OptionsFilter>,
    body: Query<Entity, With<BlacklistBody>>,
) {
    let names: Vec<String> = scene
        .snapshot
        .blacklist
        .iter()
        .map(|e| e.name.clone())
        .collect();
    if dynamic.blacklist_len != names.len() {
        dynamic.blacklist_len = names.len();
    }
    let open = open_level(&mode);
    let want_panel = if open.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if let Ok((_, mut node)) = panel.single_mut() {
        if node.display != want_panel {
            node.display = want_panel;
        }
    }
    let side = matches!(open, Some((MenuKind::BlacklistOptions, _)));
    let want = side.then(|| MenuList {
        question: None,
        rows: vec![MenuListRow::pill(DELETE_LABEL)],
        cursor: Some(0),
        focused: true,
    });
    for (mut list, mut node) in &mut options {
        menu_list::present(&mut node, &mut list, want.clone());
    }
    let key = open.map(|(kind, cursor)| {
        (
            kind == MenuKind::BlacklistOptions,
            names.len().checked_sub(1).map(|last| cursor.min(last)),
            names.clone(),
        )
    });
    if *shown == key {
        return;
    }
    let was_dimmed = shown.as_ref().is_some_and(|(dimmed, ..)| *dimmed);
    *shown = key.clone();
    let dimmed = key.as_ref().is_some_and(|(dimmed, ..)| *dimmed);
    if let (true, Ok((panel, _))) = (dimmed != was_dimmed, panel.single()) {
        commands.entity(panel).insert(if dimmed {
            PanelChrome::MENU_UNFOCUSED
        } else {
            PanelChrome::MENU
        });
    }
    let Ok(body) = body.single() else {
        return;
    };
    commands.entity(body).despawn_children();
    let Some((_, cursor, names)) = key else {
        return;
    };
    commands.entity(body).with_children(|p| {
        if names.is_empty() {
            p.spawn((
                Text::new(EMPTY_TEXT),
                style::text_font(text_size::NAME),
                TextColor(EMPTY_COLOR),
                Node {
                    margin: UiRect::new(EMPTY_INSET.val(), Val::ZERO, EMPTY_DROP.val(), Val::ZERO),
                    ..default()
                },
            ));
            return;
        }
        for (i, name) in names.iter().enumerate() {
            let on_cursor = cursor == Some(i);
            let color = if dimmed {
                theme::MUTED
            } else {
                list_view::row_color(true)
            };
            p.spawn(Node {
                padding: UiRect::new(NAME_INSET.val(), NAME_END.val(), Val::ZERO, Val::ZERO),
                // These rows have the menu pitch, not the icon row's height.
                height: menu_list::ROW_HEIGHT.val(),
                ..list_view::row_node()
            })
            .with_children(|row| {
                if on_cursor && !dimmed {
                    let (bar, node, fill, _) = list_view::name_row_bar();
                    row.spawn((bar, node, fill, Visibility::Inherited));
                }
                row.spawn((
                    CatalogueItalic,
                    Text::new(name.clone()),
                    style::text_font(text_size::VALUE),
                    TextColor(color),
                ));
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;
    use kuluu_snapshot::BlacklistEntryView;

    fn open_app(kinds: &[MenuKind]) -> App {
        let mut stack = MenuStack::root();
        for &kind in kinds {
            stack.push(kind);
        }
        let mut scene = SceneState::default();
        scene.snapshot.blacklist = ["Alpha", "Beta"]
            .into_iter()
            .zip(1..)
            .map(|(name, id)| BlacklistEntryView {
                id,
                name: name.into(),
            })
            .collect();
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .insert_resource(scene)
            .init_resource::<DynamicMenu>()
            .add_systems(Startup, spawn_blacklist_panels)
            .add_systems(Update, update_blacklist_panels);
        app.update();
        app
    }

    fn list_chrome(app: &mut App) -> String {
        let mut panels = app
            .world_mut()
            .query_filtered::<&PanelChrome, With<BlacklistPanel>>();
        format!("{:?}", panels.single(app.world()).unwrap())
    }

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<super::BlacklistPanel, _>(
            super::spawn_blacklist_panels,
        );
    }

    #[test]
    fn the_list_draws_a_menu_window_with_the_shared_cursor_bar() {
        let mut app = open_app(&[MenuKind::Blacklist]);
        assert!(!list_chrome(&mut app).contains("MenuUnfocused"));
        let mut bars = app.world_mut().query::<&list_view::ListRowBar>();
        assert_eq!(bars.iter(app.world()).count(), 1);
    }

    #[test]
    fn the_names_are_italic_and_the_bar_spans_the_pane() {
        let mut app = open_app(&[MenuKind::Blacklist]);
        let mut names = app
            .world_mut()
            .query_filtered::<&Text, With<CatalogueItalic>>();
        let names: Vec<&str> = names.iter(app.world()).map(|t| t.0.as_str()).collect();
        assert_eq!(names, ["Alpha", "Beta"]);
        let mut panels = app
            .world_mut()
            .query_filtered::<&Node, With<BlacklistPanel>>();
        let panel = panels.single(app.world()).unwrap();
        assert_eq!(panel.padding.left, Val::ZERO);
        assert_eq!(panel.padding.right, PANE_END.val());
    }

    #[test]
    fn options_is_a_shared_pill_list_over_the_dimmed_window() {
        let mut app = open_app(&[MenuKind::Blacklist, MenuKind::BlacklistOptions]);
        assert!(list_chrome(&mut app).contains("MenuUnfocused"));
        let mut bars = app.world_mut().query::<&list_view::ListRowBar>();
        assert_eq!(bars.iter(app.world()).count(), 0);
        let mut lists = app.world_mut().query::<&MenuList>();
        let list = lists.single(app.world()).unwrap();
        assert_eq!(list.rows, [MenuListRow::pill(DELETE_LABEL)]);
        assert!(list.focused);
    }

    #[test]
    fn the_list_pane_takes_the_shared_pane_size() {
        let mut app = open_app(&[MenuKind::Blacklist]);
        let mut panels = app
            .world_mut()
            .query_filtered::<&Node, With<BlacklistPanel>>();
        let panel = panels.single(app.world()).unwrap();
        assert_eq!(panel.width, space::LIST_PANE_WIDTH.val());
        assert_eq!(panel.min_height, space::LIST_PANE_HEIGHT.val());
    }

    #[test]
    fn only_the_side_menu_has_help_text() {
        assert_eq!(help_for(MenuKind::Blacklist).1, "");
        assert_eq!(help_for(MenuKind::BlacklistOptions).1, DELETE_HELP);
    }
}
