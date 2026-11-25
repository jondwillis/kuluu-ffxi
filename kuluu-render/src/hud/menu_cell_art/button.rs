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
    Take,
    Drop,
    Exit,
    Return,
}

impl ExchangeButton {
    pub(super) fn for_art(art: MenuCellArt) -> Option<Self> {
        match art {
            MenuCellArt::Ok | MenuCellArt::OkPlain => Some(Self::Confirm),
            MenuCellArt::Cancel => Some(Self::Cancel),
            MenuCellArt::Take => Some(Self::Take),
            MenuCellArt::Drop => Some(Self::Drop),
            MenuCellArt::Exit => Some(Self::Exit),
            MenuCellArt::Return => Some(Self::Return),
            _ => None,
        }
    }

    pub(super) fn draw(self, frame: &mut ChildSpawnerCommands, focused: bool) {
        let (caption, color) = match self {
            Self::Confirm => ("OK", Color::Srgba(css::SPRING_GREEN)),
            Self::Cancel => ("Cancel", Color::Srgba(css::HOT_PINK)),
            Self::Take => ("Take", Color::Srgba(css::SPRING_GREEN)),
            Self::Drop => ("Drop", Color::Srgba(css::HOT_PINK)),
            Self::Exit => ("Exit", Color::Srgba(css::AQUA)),
            Self::Return => ("Return", Color::Srgba(css::AQUA)),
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
                Self::Confirm | Self::Take => {
                    mark.spawn(stroke(3.0, 7.0, color));
                    mark.spawn(stroke(3.0, 3.0, color));
                }
                Self::Cancel | Self::Drop => {
                    mark.spawn(stroke(10.0, 2.5, color));
                }
                Self::Exit | Self::Return => {
                    mark.spawn((
                        Node {
                            width: Length::points(11.0).val(),
                            height: Length::points(9.0).val(),
                            position_type: PositionType::Relative,
                            ..default()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|arrow| {
                        arrow.spawn(positioned_stroke(2.0, 4.0, 9.0, 3.0, color));
                        arrow.spawn(positioned_stroke(8.0, 0.0, 3.0, 6.0, color));
                        for angle in [-0.65_f32, 0.65] {
                            arrow.spawn((
                                positioned_stroke(
                                    0.0,
                                    if angle < 0.0 { 2.0 } else { 5.0 },
                                    5.0,
                                    3.0,
                                    color,
                                ),
                                UiTransform::from_rotation(Rot2::radians(angle)),
                            ));
                        }
                    });
                }
            });
        frame.spawn((
            Text::new(caption),
            MenuLabelFace,
            style::text_font(Length::points(if matches!(self, Self::Return) {
                8.0
            } else {
                9.5
            })),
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

fn positioned_stroke(left: f32, top: f32, width: f32, height: f32, color: Color) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            left: Length::points(left).val(),
            top: Length::points(top).val(),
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
