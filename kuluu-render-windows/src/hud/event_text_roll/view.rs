//! The backdrop and the pooled lines of the roll.

use bevy::prelude::*;
use bevy::text::FontSize;
use ffxi_dat::text_roll::RollLine;
use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHideExempt;

use super::model::{
    backdrop_color, backdrop_percent, indented_left, TextRollRun, DRAWN_LINES, LINE_PITCH,
    SPACE_HEIGHT, SPACE_WIDTH, TEXT_RIGHT,
};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style;
use crate::hud::typography::ProportionalFace;

/// The font size in the 480 high space, inside the line pitch. The capitals of
/// Kuluu's face are then as tall as the reference's.
const TEXT_HEIGHT: f32 = 13.6;

#[derive(Component)]
pub(super) struct TextRollRoot;

#[derive(Component)]
pub(super) struct TextRollBackdrop;

#[derive(Component)]
pub(super) struct TextRollLine(pub(super) usize);

/// Both layers of the roll share the root's one grid cell.
fn layer() -> Node {
    Node {
        grid_row: GridPlacement::start(1),
        grid_column: GridPlacement::start(1),
        ..default()
    }
}

pub(super) fn spawn_text_roll(mut commands: Commands) {
    commands
        .spawn((
            InGameEntity,
            TextRollRoot,
            HudHideExempt,
            HudPlace::at(HudRegion::Window),
            Pickable::IGNORE,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: Display::None,
                grid_template_columns: vec![RepeatedGridTrack::percent(1, 100.0)],
                grid_template_rows: vec![RepeatedGridTrack::percent(1, 100.0)],
                overflow: Overflow::clip(),
                ..default()
            },
            // Every interface window covers the roll.
            ZIndex(style::WINDOW_Z - 3),
        ))
        .with_children(|root| {
            root.spawn((
                TextRollBackdrop,
                Pickable::IGNORE,
                layer(),
                BackgroundColor(Color::NONE),
            ));
            root.spawn((
                Pickable::IGNORE,
                Node {
                    flex_direction: FlexDirection::Column,
                    min_height: Val::ZERO,
                    ..layer()
                },
            ))
            .with_children(|column| {
                for slot in 0..DRAWN_LINES {
                    column.spawn((
                        TextRollLine(slot),
                        Pickable::IGNORE,
                        Node {
                            height: Val::Percent(LINE_PITCH as f32 / SPACE_HEIGHT * 100.0),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        Visibility::Hidden,
                        Text::default(),
                        TextLayout::no_wrap(),
                        style::text_font(FontSize::Vh(TEXT_HEIGHT / SPACE_HEIGHT * 100.0)),
                        ProportionalFace,
                        TextColor(Color::WHITE),
                    ));
                }
            });
        });
}

type Backdrop<'w, 's> = Query<
    'w,
    's,
    (&'static mut Node, &'static mut BackgroundColor),
    (
        With<TextRollBackdrop>,
        Without<TextRollLine>,
        Without<TextRollRoot>,
    ),
>;

pub(super) fn draw_text_roll(
    state: Res<SceneState>,
    run: Res<TextRollRun>,
    mut roots: Query<&mut Node, (With<TextRollRoot>, Without<TextRollLine>)>,
    mut backdrops: Backdrop,
    mut lines: Query<(&TextRollLine, &mut Node, &mut Text, &mut Visibility), Without<TextRollRoot>>,
) {
    let roll = state.snapshot.event_text_roll;
    let display = if roll.is_some() {
        Display::Grid
    } else {
        Display::None
    };
    for mut node in &mut roots {
        if node.display != display {
            node.display = display;
        }
    }
    let Some(roll) = roll else {
        return;
    };
    let [left, top, right, bottom] = backdrop_percent(roll.rect);
    let color = backdrop_color(roll.argb).unwrap_or(Color::NONE);
    for (mut node, mut background) in &mut backdrops {
        node.left = Val::Percent(left);
        node.top = Val::Percent(top);
        node.width = Val::Percent((right - left).max(0.0));
        node.height = Val::Percent((bottom - top).max(0.0));
        background.set_if_neq(BackgroundColor(color));
    }
    let offset = run.offset(roll.seconds);
    for (slot, mut node, mut text, mut visibility) in &mut lines {
        let shown: Option<(&RollLine, u32)> = offset.and_then(|offset| {
            let line = run.lines.get((offset / LINE_PITCH) as usize + slot.0)?;
            Some((line, offset % LINE_PITCH))
        });
        let Some((line, sunk)) = shown else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        node.top = Val::Percent(-(sunk as f32) / SPACE_HEIGHT * 100.0);
        // A right-aligned line ends at its column, the others start at theirs.
        let (align, shift) = if line.right_aligned {
            (AlignSelf::FlexEnd, TEXT_RIGHT - SPACE_WIDTH)
        } else {
            (AlignSelf::FlexStart, indented_left(&line.text))
        };
        node.align_self = align;
        node.left = Val::Percent(shift / SPACE_WIDTH * 100.0);
        let words = line.text.trim_start_matches(' ');
        if text.0 != words {
            text.0 = words.to_owned();
        }
    }
}
