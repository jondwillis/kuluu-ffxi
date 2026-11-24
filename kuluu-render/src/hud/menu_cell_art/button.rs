use bevy::color::palettes::css;
use bevy::prelude::*;

use super::{tinted, MenuCellArt, FOCUS_TINT};
use crate::hud::{
    exchange_panes::CELL_PX,
    style::{self, theme, Length},
    typography::MenuLabelFace,
};

#[derive(Clone, Copy)]
pub(super) enum ExchangeButton {
    Confirm,
    Cancel,
}

impl ExchangeButton {
    pub(super) fn for_art(art: MenuCellArt) -> Option<Self> {
        match art {
            MenuCellArt::Ok => Some(Self::Confirm),
            MenuCellArt::Cancel => Some(Self::Cancel),
            _ => None,
        }
    }

    pub(super) fn draw(self, frame: &mut ChildSpawnerCommands, focused: bool) {
        let (caption, color) = match self {
            Self::Confirm => ("OK", Color::Srgba(css::SPRING_GREEN)),
            Self::Cancel => ("Cancel", Color::Srgba(css::HOT_PINK)),
        };
        let color = if focused {
            tinted(color, FOCUS_TINT)
        } else {
            color
        };
        frame
            .spawn((
                Node {
                    height: Length::points(12.0).val(),
                    flex_direction: FlexDirection::Column,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    row_gap: Length::points(1.0).val(),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|mark| match self {
                Self::Confirm => {
                    mark.spawn(stroke(3.0, 7.0, color));
                    mark.spawn(stroke(3.0, 3.0, color));
                }
                Self::Cancel => {
                    mark.spawn(stroke(10.0, 2.5, color));
                }
            });
        frame.spawn((
            Text::new(caption),
            MenuLabelFace,
            style::text_font(Length::points(9.5)),
            TextColor(if focused { theme::CURSOR } else { theme::TEXT }),
            TextLayout::no_wrap(),
            style::text_outline(),
            Pickable::IGNORE,
        ));
    }
}

fn stroke(width: f32, height: f32, color: Color) -> impl Bundle {
    (
        Node {
            width: Length::points(width).val(),
            height: Length::points(height).val(),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(color),
        Pickable::IGNORE,
    )
}

pub(super) fn face(focused: bool) -> (Node, BackgroundColor, BorderColor) {
    let base = Color::Srgba(css::SLATE_BLUE).mix(&theme::FRAME_EDGE, 0.45);
    let shade = |target, amount| {
        let color = base.mix(&target, amount);
        if focused {
            tinted(color, FOCUS_TINT)
        } else {
            color
        }
    };
    let size = Length::points(CELL_PX).val();
    (
        Node {
            position_type: PositionType::Absolute,
            width: size,
            height: size,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(Length::points(1.5).val()),
            ..default()
        },
        BackgroundColor(shade(theme::FRAME_BG, 0.30).with_alpha(0.93)),
        BorderColor {
            left: shade(Color::WHITE, 0.45),
            top: shade(Color::WHITE, 0.65),
            right: shade(Color::BLACK, 0.45),
            bottom: shade(Color::BLACK, 0.60),
        },
    )
}
