use bevy::color::palettes::css;
use bevy::prelude::*;

use super::{tinted, MenuCellArt, FOCUS_TINT};
use crate::hud::{
    exchange_panes::CELL_PX,
    style::{self, theme, Length},
    typography::MenuLabelFace,
};

const FACE_BORDER_PT: f32 = 1.5;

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

    fn caption(self) -> &'static str {
        match self {
            Self::Confirm => "OK",
            Self::Cancel => "Cancel",
            Self::Take => "Take",
            Self::Drop => "Drop",
            Self::Exit => "Exit",
            Self::Return => "Return",
        }
    }

    /// Six-letter captions use a smaller size so their ink stays inside the face.
    fn caption_points(self) -> f32 {
        match self {
            Self::Cancel | Self::Return => 8.0,
            _ => 9.5,
        }
    }

    pub(super) fn draw(self, frame: &mut ChildSpawnerCommands, focused: bool) {
        let caption = self.caption();
        let color = match self {
            Self::Confirm | Self::Take => Color::Srgba(css::SPRING_GREEN),
            Self::Cancel | Self::Drop => Color::Srgba(css::HOT_PINK),
            Self::Exit | Self::Return => Color::Srgba(css::AQUA),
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
            style::text_font(Length::points(self.caption_points())),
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
            border: UiRect::all(Length::points(FACE_BORDER_PT).val()),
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

#[cfg(test)]
mod tests {
    use ab_glyph::{Font as _, FontArc, PxScale, ScaleFont as _};

    use super::*;

    const ALL: [ExchangeButton; 6] = [
        ExchangeButton::Confirm,
        ExchangeButton::Cancel,
        ExchangeButton::Take,
        ExchangeButton::Drop,
        ExchangeButton::Exit,
        ExchangeButton::Return,
    ];

    /// Horizontal ink extent of one line at an em size, as Bevy text sizes it.
    fn ink_width(font: &FontArc, em: f32, text: &str) -> f32 {
        let units_per_em = font.units_per_em().unwrap();
        let scaled = font.as_scaled(PxScale::from(em * font.height_unscaled() / units_per_em));
        let mut pen = 0.0;
        let (mut left, mut right) = (f32::MAX, f32::MIN);
        for ch in text.chars() {
            let glyph = scaled.scaled_glyph(ch);
            let advance = scaled.h_advance(glyph.id);
            let mut placed = glyph;
            placed.position = ab_glyph::point(pen, 0.0);
            if let Some(outline) = font.outline_glyph(placed) {
                let bounds = outline.px_bounds();
                left = left.min(bounds.min.x);
                right = right.max(bounds.max.x);
            }
            pen += advance;
        }
        right - left
    }

    #[test]
    fn every_caption_and_its_outline_fit_inside_the_face_border() {
        let font = FontArc::try_from_slice(crate::hud::typography::MENU_FONT).unwrap();
        let interior = CELL_PX - 2.0 * FACE_BORDER_PT;
        let shadow = style::text_outline().offset.x;
        for button in ALL {
            let width = ink_width(&font, button.caption_points(), button.caption()) + shadow;
            assert!(
                width <= interior,
                "{} needs {width:.1} of {interior:.1}",
                button.caption()
            );
        }
    }
}
