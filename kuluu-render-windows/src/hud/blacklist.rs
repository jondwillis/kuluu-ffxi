//! The Blacklist window (reference `blklist`) and its Options side menu
//! (`blkmain`), from the observed frames in
//! docs/blacklist-mutelist-reference-observations-implement-ad37-w55-20261216.json.
//! An empty list shows one pink line and no cursor. A row opens Options with
//! one row, Delete, and the list panel dims behind it.

use bevy::prelude::*;

use crate::hud::menu::DynamicMenu;
use crate::hud::style::{self, space, text_size, theme};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

pub const EMPTY_TEXT: &str = "No entries in blacklist.";
pub const OPTIONS_TITLE: &str = "Options";
pub const DELETE_LABEL: &str = "Delete";
pub const DELETE_HELP: &str = "Delete from blacklist.";
const EMPTY_COLOR: Color = Color::srgb_u8(255, 160, 200);

/// Help-bar title and hint of a Blacklist level.
pub fn help_for(kind: MenuKind) -> (&'static str, &'static str) {
    match kind {
        MenuKind::BlacklistOptions => ("Blacklist", DELETE_HELP),
        _ => ("Blacklist", ""),
    }
}

#[derive(Component)]
struct BlacklistPanel;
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
        app.init_resource::<DynamicMenu>()
            .add_systems(self.spawn_schedule, spawn_blacklist_panels)
            .add_systems(Update, update_blacklist_panels);
    }
}

fn spawn_blacklist_panels(mut commands: Commands) {
    let (mut node, bg, border) = style::window_frame();
    node.position_type = PositionType::Absolute;
    node.top = space::BELOW_TOP_ROW.val();
    node.left = space::MARGIN.val();
    node.width = Val::Rem(23.0);
    node.min_height = Val::Rem(8.0);
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            BlacklistPanel,
            crate::hud::chrome::PanelChrome::PLAIN,
            node,
            bg,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                BlacklistBody,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Rem(0.2),
                    width: Val::Percent(100.0),
                    ..default()
                },
            ));
        });

    let (mut node, bg, border) = style::window_frame();
    node.position_type = PositionType::Absolute;
    node.top = space::BELOW_TOP_ROW.val();
    node.right = space::MARGIN.val();
    node.min_width = Val::Rem(9.0);
    node.flex_direction = FlexDirection::Column;
    node.row_gap = Val::Rem(0.3);
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            BlacklistOptionsBox,
            crate::hud::chrome::PanelChrome::PLAIN,
            node,
            bg,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                Text::new(OPTIONS_TITLE),
                style::text_font(text_size::BODY.pt()),
                TextColor(theme::TITLE),
            ));
            p.spawn((
                Node {
                    padding: UiRect::horizontal(Val::Rem(0.4)),
                    ..default()
                },
                BackgroundColor(theme::CURSOR_BG),
            ))
            .with_child((
                Text::new(DELETE_LABEL),
                style::text_font(text_size::BODY.pt()),
                TextColor(theme::CURSOR),
            ));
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
    mut panel: Query<&mut Node, PanelFilter>,
    mut options: Query<&mut Node, OptionsFilter>,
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
    if let Ok(mut node) = panel.single_mut() {
        if node.display != want_panel {
            node.display = want_panel;
        }
    }
    let side = matches!(open, Some((MenuKind::BlacklistOptions, _)));
    if let Ok(mut node) = options.single_mut() {
        let want = if side { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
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
    *shown = key.clone();
    let Ok(body) = body.single() else {
        return;
    };
    commands.entity(body).despawn_children();
    let Some((dimmed, cursor, names)) = key else {
        return;
    };
    commands.entity(body).with_children(|p| {
        if names.is_empty() {
            p.spawn((
                Text::new(EMPTY_TEXT),
                style::text_font(text_size::BODY.pt()),
                TextColor(EMPTY_COLOR),
            ));
            return;
        }
        for (i, name) in names.iter().enumerate() {
            let on_cursor = cursor == Some(i);
            let color = if dimmed {
                theme::MUTED
            } else if on_cursor {
                theme::CURSOR
            } else {
                theme::TEXT
            };
            let mut row = p.spawn(Node {
                padding: UiRect::horizontal(Val::Rem(0.4)),
                ..default()
            });
            if on_cursor {
                row.insert(BackgroundColor(theme::CURSOR_BG));
            }
            row.with_child((
                Text::new(name.clone()),
                style::text_font(text_size::SMALL.pt()),
                TextColor(color),
            ));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_side_menu_has_help_text() {
        assert_eq!(help_for(MenuKind::Blacklist).1, "");
        assert_eq!(help_for(MenuKind::BlacklistOptions).1, DELETE_HELP);
    }
}
