use bevy::prelude::*;

use super::column::ObjectiveColumn;
use super::model;
use crate::hud::chrome;
use crate::hud::style::{self, text_size, theme, Length};
use kuluu_render_core::snapshot::SceneState;

/// Box size measured on the injected reference frames at UI scale 1.0.
const BOX_WIDTH: Length = Length::points(128.0);
const BOX_HEIGHT: Length = Length::points(24.0);
const INSET: Length = Length::points(4.0);
/// The free space right of the time. The macro palette's pointer lies there.
const TIME_INSET: Length = Length::points(14.0);

/// Whether the time-limit box is up, for HUD parts that make room beside it.
/// Only [`super::ObjectiveCountdownPlugin`] publishes it, so it is absent when
/// that member is omitted.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ObjectiveCountdownShown(pub bool);

#[derive(Component)]
pub(super) struct CountdownBox;

#[derive(Component)]
pub(super) struct CountdownText;

/// The local wall clock in Unix milliseconds. The session converts the 0x075
/// end time to this clock on receipt (`ObjectiveCountdown::ends_unix_ms`), so
/// the box must not read the server clock, which can lead or lag it.
pub(super) fn now_unix_ms() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Opens the box at the top of the column while the countdown runs, closes it
/// when the countdown ends, and redraws the time every frame.
pub(super) fn update_countdown(
    mut commands: Commands,
    state: Option<Res<SceneState>>,
    mut shown_flag: ResMut<ObjectiveCountdownShown>,
    columns: Query<Entity, With<ObjectiveColumn>>,
    boxes: Query<Entity, With<CountdownBox>>,
    mut texts: Query<(&mut Text, &mut TextColor), With<CountdownText>>,
) {
    let countdown = state.and_then(|state| state.snapshot.objective.countdown);
    shown_flag.set_if_neq(ObjectiveCountdownShown(countdown.is_some()));
    let Some(countdown) = countdown else {
        for open in &boxes {
            commands.entity(open).despawn();
        }
        return;
    };
    let now = now_unix_ms();
    let text = model::countdown_text(countdown.remaining_secs(now));
    let color = model::countdown_color(&countdown, now);
    if boxes.is_empty() {
        let Ok(column) = columns.single() else {
            return;
        };
        let open = spawn_box(&mut commands, &text, color);
        commands.entity(column).insert_children(0, &[open]);
        return;
    }
    for (mut shown, mut shown_color) in &mut texts {
        if shown.0 != text {
            shown.0.clone_from(&text);
        }
        if shown_color.0 != color {
            shown_color.0 = color;
        }
    }
}

fn spawn_box(commands: &mut Commands, text: &str, color: Color) -> Entity {
    let (mut node, background, border) = chrome::menu_frame();
    node.width = BOX_WIDTH.val();
    node.height = BOX_HEIGHT.val();
    node.flex_direction = FlexDirection::Row;
    node.align_items = AlignItems::Center;
    node.justify_content = JustifyContent::SpaceBetween;
    node.padding = UiRect {
        left: INSET.val(),
        right: TIME_INSET.val(),
        ..default()
    };
    node.row_gap = Val::ZERO;
    commands
        .spawn((CountdownBox, node, background, border, Pickable::IGNORE))
        .with_children(|frame| {
            frame.spawn(hourglass());
            style::spawn_outlined(
                frame,
                Node::default(),
                CountdownText,
                text,
                text_size::NAME,
                color,
            );
        })
        .id()
}

/// Kuluu-owned hourglass: two gold bulbs that meet at a narrow neck, capped
/// above and below.
fn hourglass() -> impl Bundle {
    let cap = || {
        (
            Node {
                width: Length::points(9.0).val(),
                height: Length::points(1.5).val(),
                ..default()
            },
            BackgroundColor(theme::COIN_EDGE),
        )
    };
    let bulb = |radius: BorderRadius| {
        (
            Node {
                width: Length::points(6.0).val(),
                height: Length::points(5.0).val(),
                border_radius: radius,
                ..default()
            },
            BackgroundColor(theme::COIN_FACE),
        )
    };
    let round = Length::points(3.0).val();
    (
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
        children![
            cap(),
            bulb(BorderRadius::bottom(round)),
            bulb(BorderRadius::top(round)),
            cap(),
        ],
    )
}
