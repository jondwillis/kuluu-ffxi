//! The picture at a row's left end: the face before an emote, the bead before a list name and the
//! orb before a new key item. The art is owned vector shapes: gradients on rounded UI nodes and
//! spans on a point grid.

use bevy::prelude::*;

use super::{set_display, MenuList, MenuListSlot};
use crate::hud::menu_cell_art::MenuCellCursor;
use crate::hud::pixel_shape::{self, Span};
use crate::hud::style::Length;

/// Which picture a row draws. Its place and the label's follow the reference columns at
/// 1280x720.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hud) enum LeadingArt {
    /// The smiling face every Emote List row carries.
    Face,
    /// The bead of a key item category and of an examined key item.
    Bead,
    /// [`Self::Bead`] in a list whose names stand closer to the pointer, as Currencies does.
    CloseBead,
    /// The yellow orb of a key item not yet examined.
    NewOrb,
}

const FACE_SIZE: Length = Length::points(15.0);
pub(in crate::hud) const BEAD_SIZE: Length = Length::points(8.0);
const BEAD_RIM_WIDTH: Length = Length::points(1.0);

/// The face's eyes and mouth, on a [`FACE_SIZE`] grid.
const FACE_INK_SPANS: [Span; 5] = [
    [4.0, 4.0, 2.0, 3.0],
    [9.0, 4.0, 2.0, 3.0],
    [4.0, 9.0, 1.0, 1.0],
    [10.0, 9.0, 1.0, 1.0],
    [5.0, 10.0, 5.0, 1.0],
];
const FACE_INK: Color = Color::srgb_u8(138, 130, 120);
/// The orb's yellow, sampled from the reference Key Items frames.
const NEW_ORB_FILL: Color = Color::srgb_u8(217, 217, 97);
const BEAD_RIM: Color = Color::srgb_u8(24, 20, 8);

impl LeadingArt {
    const fn size(self) -> Length {
        match self {
            Self::Face => FACE_SIZE,
            Self::Bead | Self::CloseBead | Self::NewOrb => BEAD_SIZE,
        }
    }

    /// Room between the label cell's left end and the picture.
    pub(super) const fn left(self) -> Length {
        match self {
            Self::Face => Length::points(11.0),
            Self::Bead | Self::NewOrb => Length::points(16.0),
            Self::CloseBead => Length::points(2.0),
        }
    }

    /// Room between the label cell's left end and the label.
    const fn label_inset(self) -> Length {
        match self {
            Self::Face => Length::points(30.0),
            Self::Bead | Self::NewOrb => Length::points(31.0),
            Self::CloseBead => Length::points(16.0),
        }
    }

    /// Room between the picture and the label.
    fn gap(self) -> Length {
        self.label_inset().plus(-self.left()).plus(-self.size())
    }

    fn fill(self) -> BackgroundGradient {
        match self {
            Self::Face => face_fill(),
            Self::Bead | Self::CloseBead => bead_fill(),
            Self::NewOrb => BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::percent(NEW_ORB_FILL, 0.0),
                ColorStop::percent(NEW_ORB_FILL, 100.0),
            ])),
        }
    }

    fn rim(self) -> (Val, Color) {
        match self {
            Self::Bead | Self::CloseBead => (BEAD_RIM_WIDTH.val(), BEAD_RIM),
            Self::Face | Self::NewOrb => (Val::ZERO, Color::NONE),
        }
    }
}

/// Marks a bead a window places among its own nodes.
#[derive(Component)]
pub(in crate::hud) struct RowBead;

/// The bead drawn on `node`, for a window that places its own row marks.
pub(in crate::hud) fn bead_in(node: Node) -> impl Bundle {
    let (rim_width, rim_color) = LeadingArt::Bead.rim();
    (
        RowBead,
        Node {
            width: BEAD_SIZE.val(),
            height: BEAD_SIZE.val(),
            border: UiRect::all(rim_width),
            border_radius: BorderRadius::MAX,
            ..node
        },
        LeadingArt::Bead.fill(),
        BorderColor::all(rim_color),
    )
}

/// [`bead_in`] a node of a window's own row, placed by `margin`.
pub(in crate::hud) fn bead(margin: UiRect) -> impl Bundle {
    bead_in(Node {
        margin,
        flex_shrink: 0.0,
        ..default()
    })
}

/// A white face lit from above, shading to a pale green rim.
fn face_fill() -> BackgroundGradient {
    BackgroundGradient::from(RadialGradient::new(
        UiPosition::new(Vec2::new(-0.1, -0.2), Val::ZERO, Val::ZERO),
        RadialGradientShape::FarthestSide,
        vec![
            ColorStop::percent(Color::WHITE, 0.0),
            ColorStop::percent(Color::srgb_u8(255, 250, 250), 50.0),
            ColorStop::percent(Color::srgb_u8(220, 230, 180), 75.0),
            ColorStop::percent(Color::srgb_u8(166, 195, 143), 92.0),
            ColorStop::percent(Color::srgb_u8(124, 136, 111), 100.0),
        ],
    ))
}

/// An olive upper half over a brown lower half, with a light spot at the upper left.
fn bead_fill() -> BackgroundGradient {
    let halves = LinearGradient::to_bottom(vec![
        ColorStop::percent(Color::srgb_u8(149, 179, 90), 0.0),
        ColorStop::percent(Color::srgb_u8(115, 129, 87), 50.0),
        ColorStop::percent(Color::srgb_u8(182, 163, 107), 50.0),
        ColorStop::percent(Color::srgb_u8(86, 63, 41), 100.0),
    ]);
    let light = RadialGradient::new(
        UiPosition::new(Vec2::new(-0.2, -0.25), Val::ZERO, Val::ZERO),
        RadialGradientShape::FarthestSide,
        vec![
            ColorStop::percent(Color::srgba_u8(207, 236, 174, 255), 0.0),
            ColorStop::percent(Color::srgba_u8(207, 236, 174, 0), 60.0),
        ],
    );
    BackgroundGradient(vec![halves.into(), light.into()])
}

/// The picture node of a row slot, with what it last drew.
#[derive(Component, Default)]
pub(super) struct RowArt(Option<LeadingArt>);

/// Spawns the hidden picture in a label cell, before the label. The cell's left padding places it.
pub(super) fn spawn(cell: &mut ChildSpawnerCommands) {
    cell.spawn((
        RowArt::default(),
        Node {
            display: Display::None,
            flex_shrink: 0.0,
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundGradient::default(),
        BorderColor::all(Color::NONE),
    ));
}

/// Shows each row's picture, or hides it.
pub(super) fn draw(
    mut commands: Commands,
    lists: Query<(&MenuList, &Children), Changed<MenuList>>,
    slots: Query<(&MenuListSlot, &Children)>,
    cells: Query<&Children, With<MenuCellCursor>>,
    mut arts: Query<(
        &mut RowArt,
        &mut Node,
        &mut BackgroundGradient,
        &mut BorderColor,
    )>,
) {
    for (list, list_children) in &lists {
        for row_entity in list_children.iter() {
            let Ok((slot, parts)) = slots.get(row_entity) else {
                continue;
            };
            let want = list.rows.get(slot.0).and_then(|row| row.leading_art);
            for cell in parts.iter().filter_map(|part| cells.get(part).ok()) {
                for part in cell.iter() {
                    let Ok((mut drawn, mut node, mut fill, mut border)) = arts.get_mut(part) else {
                        continue;
                    };
                    set_display(
                        &mut node,
                        if want.is_some() {
                            Display::Flex
                        } else {
                            Display::None
                        },
                    );
                    if drawn.0 == want {
                        continue;
                    }
                    drawn.0 = want;
                    commands.entity(part).despawn_related::<Children>();
                    let Some(art) = want else {
                        continue;
                    };
                    let size = art.size();
                    let (rim_width, rim_color) = art.rim();
                    node.margin = UiRect::right(art.gap().val());
                    node.width = size.val();
                    node.height = size.val();
                    node.border = UiRect::all(rim_width);
                    *fill = art.fill();
                    *border = BorderColor::all(rim_color);
                    if art == LeadingArt::Face {
                        commands.entity(part).with_children(|face| {
                            pixel_shape::spawn_shape(
                                face,
                                size.pt(),
                                size.pt(),
                                &FACE_INK_SPANS,
                                FACE_INK,
                            );
                        });
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_ends_before_its_label_and_the_face_ink_stays_on_the_face() {
        for art in [
            LeadingArt::Face,
            LeadingArt::Bead,
            LeadingArt::CloseBead,
            LeadingArt::NewOrb,
        ] {
            assert!(
                art.left().pt() + art.size().pt() < art.label_inset().pt(),
                "{art:?}"
            );
        }
        for [x, y, w, h] in FACE_INK_SPANS {
            assert!(x + w <= FACE_SIZE.pt() && y + h <= FACE_SIZE.pt());
        }
    }
}
