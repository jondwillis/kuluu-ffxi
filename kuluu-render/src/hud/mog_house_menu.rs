//! Baseline presentation of the Mog House root menu, from the pinned
//! reference at 1280x720 (artifacts/nameplate-size-20261110/reference-v30-mh,
//! kuluu-next-zdd.28).
//!
//! The reference draws every row at once in a Commands-width column at the
//! lower left, above the chat log, with no title. The help bar names the
//! focused row. Input stays with the dialog input owner; this module reads the
//! snapshot frame and the `InputMode::Dialog` cursor and writes presentation
//! only. Submenus of the Mog House menu keep their generic owners.

use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::Button;

use crate::hud::chat_panel::ChatPanel;
use crate::hud::dialog::{mog_house_menu_frame, DialogChoiceButton, MogHouseMenuOwned};
use crate::hud::style::{self, theme};
use crate::hud_hide::HudHidden;
use crate::input_mode::InputMode;
use crate::snapshot::SceneState;

/// Row slots. The observed root has seven rows; a longer frame is clipped.
pub const MOG_MENU_ROWS: usize = 8;

/// The window spans x 16..128 and y 432..552 with seven rows, and its bottom
/// edge sits three rows above the chat log's top rule (13-enter.png).
const WINDOW_LEFT_PX: f32 = style::space::MARGIN.pt();
const PAD_PX: f32 = 4.0;
const ROW_PITCH_PX: f32 = 16.0;
const CHAT_GAP_PX: f32 = 0.0;

/// Help bar title and line of each observed row (14-down*.png). The Open Mog
/// row has the longer help title.
const ROW_HELP: [(&str, &str, &str); 7] = [
    (
        "Storage",
        "Storage",
        "Check all items in your Mog Safe and other storage systems.",
    ),
    ("Delivery Box", "Delivery Box", "Use the delivery system."),
    ("Change Jobs", "Change Jobs", "Change jobs."),
    ("Gardening", "Gardening", "Grow plants in flowerpots."),
    (
        "Layout",
        "Layout",
        "Rearrange the furniture in your Mog House.",
    ),
    (
        "Open Mog",
        "Open Mog House",
        "Open your Mog House to party and alliance members.",
    ),
    ("Remodel", "Remodel", "Change house style."),
];

/// Rows the reference drew dim for a level 1 character in its own Bastok
/// house. The conditions that enable them are not observed.
const DIM_ROWS: [&str; 3] = ["Layout", "Open Mog", "Remodel"];

/// Help bar content for the focused Mog House menu row: title and line.
#[derive(Resource, Debug, Default, PartialEq)]
pub struct MogHouseMenuHelp(pub Option<(String, String)>);

/// Systems that present the Mog House root menu. Hosts order this set after
/// the system that reconciles `InputMode::Dialog` with the snapshot frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MogHouseMenuPresentationSet;

/// Presents the Mog House root menu for the baseline profile. Without it the
/// generic event frame owners present that frame.
pub struct MogHouseMenuPresentationPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl MogHouseMenuPresentationPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for MogHouseMenuPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MogHouseMenuOwned>()
            .init_resource::<MogHouseMenuHelp>()
            .add_systems(self.spawn_schedule, spawn_mog_house_menu)
            .add_systems(
                Update,
                (update_mog_house_menu, place_mog_house_menu)
                    .chain()
                    .in_set(MogHouseMenuPresentationSet)
                    .before(crate::hud::menu_help_bar::update_menu_help_bar),
            );
    }
}

#[derive(Component)]
pub struct MogHouseMenuWindow;

#[derive(Component)]
pub struct MogHouseMenuRow {
    pub slot: usize,
}

fn window_height(rows: usize) -> f32 {
    2.0 * PAD_PX + rows as f32 * ROW_PITCH_PX
}

pub fn spawn_mog_house_menu(mut commands: Commands) {
    let (mut node, fill, border) = style::window_frame();
    node.position_type = PositionType::Absolute;
    node.left = Val::Px(WINDOW_LEFT_PX);
    node.width = style::space::PANEL_WIDTH.val();
    node.padding = UiRect::all(Val::Px(PAD_PX));
    node.flex_direction = FlexDirection::Column;
    node.display = Display::None;
    commands
        .spawn((
            crate::components::InGameEntity,
            MogHouseMenuWindow,
            crate::hud::chrome::PanelChrome::PLAIN,
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            for slot in 0..MOG_MENU_ROWS {
                window.spawn((
                    MogHouseMenuRow { slot },
                    DialogChoiceButton {
                        choice: slot as u32,
                    },
                    Button,
                    Hovered::default(),
                    Node {
                        height: Val::Px(ROW_PITCH_PX),
                        display: Display::None,
                        ..default()
                    },
                    Text::new(""),
                    TextLayout::no_wrap(),
                    style::text_font(style::text_size::VALUE),
                    TextColor(theme::TEXT),
                ));
            }
        });
}

/// The row text and colour, in the Commands column's cursor style.
fn row_view(label: &str, focused: bool) -> (String, Color) {
    let marker = if focused { ">" } else { " " };
    let color = if DIM_ROWS.contains(&label) {
        theme::MUTED
    } else if focused {
        theme::CURSOR
    } else {
        theme::TEXT
    };
    (format!("{marker}{label}"), color)
}

fn row_help(label: &str) -> (String, String) {
    ROW_HELP
        .iter()
        .find(|(row, _, _)| *row == label)
        .map(|(_, title, line)| (title.to_string(), line.to_string()))
        .unwrap_or_else(|| (label.to_string(), String::new()))
}

fn update_mog_house_menu(
    state: Res<SceneState>,
    mode: Res<InputMode>,
    owned: Res<MogHouseMenuOwned>,
    hud_hidden: Option<Res<HudHidden>>,
    mut help: ResMut<MogHouseMenuHelp>,
    mut windows: Query<&mut Node, (With<MogHouseMenuWindow>, Without<MogHouseMenuRow>)>,
    mut rows: Query<(&MogHouseMenuRow, &mut Node, &mut Text, &mut TextColor)>,
) {
    let snap = &state.snapshot;
    let hidden = hud_hidden.as_deref().is_some_and(HudHidden::any);
    let frame = snap.dialog.as_ref().filter(|dialog| {
        snap.delivery_box.is_none() && mog_house_menu_frame(dialog, Some(&owned), hidden)
    });
    let cursor = match &*mode {
        InputMode::Dialog(cursor) => Some(cursor.cursor as usize),
        _ => None,
    };
    let choices: &[String] = frame.map(|dialog| dialog.choices.as_slice()).unwrap_or(&[]);
    let shown = choices.len().min(MOG_MENU_ROWS);

    for mut window in &mut windows {
        let (display, height) = if frame.is_some() {
            (Display::Flex, Val::Px(window_height(shown)))
        } else {
            (Display::None, window.height)
        };
        if window.display != display {
            window.display = display;
        }
        if window.height != height {
            window.height = height;
        }
    }
    for (row, mut node, mut text, mut color) in &mut rows {
        let label = choices.get(row.slot).filter(|_| row.slot < shown);
        let display = if label.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let (want, want_color) = label
            .map(|label| row_view(label, cursor == Some(row.slot)))
            .unwrap_or_default();
        if text.as_str() != want {
            **text = want;
        }
        if label.is_some() && color.0 != want_color {
            color.0 = want_color;
        }
    }

    let want_help = cursor
        .and_then(|cursor| choices.get(cursor))
        .map(|label| row_help(label));
    if help.0 != want_help {
        help.0 = want_help;
    }
}

/// Keeps the window's bottom edge on the chat log's top edge. It reads the
/// log's last layout, so the window follows a growing log one frame late.
fn place_mog_house_menu(
    panels: Query<
        (&Node, &ComputedNode, &UiGlobalTransform),
        (With<ChatPanel>, Without<MogHouseMenuWindow>),
    >,
    mut windows: Query<&mut Node, With<MogHouseMenuWindow>>,
) {
    let chat_top = panels
        .iter()
        .filter(|(node, _, _)| node.display != Display::None)
        .map(|(_, computed, transform)| {
            (transform.translation.y - computed.size().y / 2.0) * computed.inverse_scale_factor()
        })
        .reduce(f32::min);
    let Some(chat_top) = chat_top else {
        return;
    };
    for mut window in &mut windows {
        let Val::Px(height) = window.height else {
            continue;
        };
        let top = Val::Px((chat_top - CHAT_GAP_PX - height).round());
        if window.top != top {
            window.top = top;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_focused_row_takes_the_cursor_marker_and_dim_rows_stay_dim() {
        assert_eq!(row_view("Storage", true), (">Storage".into(), theme::CURSOR));
        assert_eq!(row_view("Storage", false), (" Storage".into(), theme::TEXT));
        assert_eq!(row_view("Layout", true), (">Layout".into(), theme::MUTED));
    }

    #[test]
    fn the_open_mog_row_has_the_long_help_title() {
        assert_eq!(
            row_help("Open Mog"),
            (
                "Open Mog House".into(),
                "Open your Mog House to party and alliance members.".into()
            )
        );
        assert_eq!(row_help("Unknown"), ("Unknown".into(), String::new()));
    }

    #[test]
    fn seven_rows_give_the_observed_window_height() {
        assert_eq!(window_height(7), 120.0);
    }
}
