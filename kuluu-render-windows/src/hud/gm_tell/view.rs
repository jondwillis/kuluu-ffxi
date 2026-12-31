use crate::hud::list_hover::ListHover;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::LineHeight;
use bevy::ui_widgets::Button;
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::ui_font::drawable_text;

use super::model::GmTellQueue;
use crate::hud::event_query::{CHAT_GAP_PX, LINE_PX, WINDOW_SIZE};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_cell_art::{spawn_pointer_anchor, MenuCellCursor};
use crate::hud::style::{self, pt, theme};

/// Choices a prompt can carry. The window grows past three rows; the reference
/// layout of more than three choices is unobserved.
const ROW_SLOTS: usize = 8;

#[derive(Component)]
pub struct GmTellWindow;

#[derive(Component)]
pub struct GmTellTitle;

#[derive(Component)]
pub struct GmTellRow {
    pub choice: usize,
}

/// A pointer press on a choice row.
#[derive(Message, Debug, Clone, Copy)]
pub struct GmTellChoiceActivated {
    pub choice: usize,
}

fn line_text() -> impl Bundle {
    (
        Text::new(String::new()),
        style::text_font(style::text_size::BODY.pt()),
        LineHeight::Px(LINE_PX),
        TextColor(theme::TEXT),
        TextLayout::no_wrap(),
    )
}

pub(super) fn spawn_gm_tell_window(mut commands: Commands) {
    let (mut node, fill, chrome) = crate::hud::chrome::menu_frame();
    node.width = pt(WINDOW_SIZE.x);
    node.min_height = pt(WINDOW_SIZE.y);
    node.margin = UiRect::bottom(pt(CHAT_GAP_PX));
    node.padding = UiRect::axes(
        style::space::GUTTER.times(3.0).val(),
        style::space::GUTTER.times(3.0).val(),
    );
    node.flex_direction = FlexDirection::Column;
    node.row_gap = style::space::GUTTER.times(2.0).val();
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            GmTellWindow,
            HudPlace::at(HudRegion::AboveChat),
            node,
            fill,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            window.spawn((GmTellTitle, line_text()));
            for choice in 0..ROW_SLOTS {
                window
                    .spawn((
                        GmTellRow { choice },
                        Button,
                        Hovered::default(),
                        MenuCellCursor::Hidden,
                        Node {
                            height: pt(LINE_PX),
                            margin: UiRect::left(
                                style::space::MARGIN
                                    .plus(style::space::GUTTER.times(3.0))
                                    .val(),
                            ),
                            display: Display::None,
                            ..default()
                        },
                    ))
                    .with_children(|row| {
                        row.spawn(line_text());
                        spawn_pointer_anchor(row);
                    });
            }
        });
}

pub(super) fn update_gm_tell_window(
    queue: Res<GmTellQueue>,
    mode: Res<InputMode>,
    mut windows: Query<&mut Node, (With<GmTellWindow>, Without<GmTellRow>)>,
    mut titles: Query<&mut Text, With<GmTellTitle>>,
    mut rows: Query<(&GmTellRow, &mut Node, &mut MenuCellCursor, &Children)>,
    mut labels: Query<&mut Text, Without<GmTellTitle>>,
) {
    let cursor = match *mode {
        InputMode::GmTell(cursor) => Some(cursor),
        _ => None,
    };
    let open = cursor.and_then(|cursor| queue.front().map(|prompt| (prompt, cursor)));
    let display = if open.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut window in &mut windows {
        if window.display != display {
            window.display = display;
        }
    }
    let title = open.map_or_else(Default::default, |(prompt, _)| drawable_text(&prompt.title));
    for mut text in &mut titles {
        if text.as_str() != title {
            **text = title.to_string();
        }
    }
    for (row, mut node, mut pointer, children) in &mut rows {
        let choice = open.and_then(|(prompt, _)| prompt.choices.get(row.choice));
        let display = if choice.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        pointer.set_if_neq(
            if choice.is_some() && open.is_some_and(|(_, c)| c == row.choice) {
                MenuCellCursor::Side
            } else {
                MenuCellCursor::Hidden
            },
        );
        let label = choice.map_or_else(Default::default, |choice| drawable_text(choice));
        for child in children {
            let Ok(mut text) = labels.get_mut(*child) else {
                continue;
            };
            if text.as_str() != label {
                **text = label.to_string();
            }
        }
    }
}

pub(super) fn gm_tell_pointer_system(
    mut mode: ResMut<InputMode>,
    mut hover: ListHover,
    hovered: Query<(Entity, &Hovered, &GmTellRow)>,
    rows: Query<&GmTellRow>,
    parents: Query<&ChildOf>,
    mut releases: MessageReader<bevy::picking::events::PointerRelease>,
    mut activated: MessageWriter<GmTellChoiceActivated>,
) {
    let pressed = crate::hud::primary_released_rows(&mut releases, &rows, &parents);
    let pointed = hover.take(hovered.iter().map(|(row, over, _)| (row, over.0)));
    let InputMode::GmTell(cursor) = *mode else {
        return;
    };
    if let Some((_, _, row)) = pointed.and_then(|row| hovered.get(row).ok()) {
        if cursor != row.choice {
            *mode = InputMode::GmTell(row.choice);
        }
    }
    for row in pressed {
        activated.write(GmTellChoiceActivated { choice: row.choice });
    }
}
