//! Kuluu's own nation crests for the top right of the nation stage: the same
//! subjects and field colours as the reference's, built from scalable shapes
//! (docs/character-creation-nation-scene-20261224.json).

use bevy::color::palettes::css;
use bevy::prelude::*;
use kuluu_render::hud::style::space;

/// The crest of the nation with this index; one shows at a time.
#[derive(Component)]
pub(super) struct NationCrest(pub u8);

/// A shape inside a crest, in percent of the crest's side.
struct Shape {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    color: Srgba,
    round: bool,
}

const fn block(left: f32, top: f32, width: f32, height: f32, color: Srgba) -> Shape {
    Shape {
        left,
        top,
        width,
        height,
        color,
        round: false,
    }
}

const fn disc(left: f32, top: f32, size: f32, color: Srgba) -> Shape {
    Shape {
        left,
        top,
        width: size,
        height: size,
        color,
        round: true,
    }
}

/// San d'Oria: a gold crown over two black beasts on red.
const SANDORIA: (Srgba, &[Shape]) = (
    css::FIRE_BRICK,
    &[
        block(34.0, 10.0, 7.0, 16.0, css::GOLD),
        block(46.0, 7.0, 8.0, 19.0, css::GOLD),
        block(59.0, 10.0, 7.0, 16.0, css::GOLD),
        block(34.0, 24.0, 32.0, 8.0, css::GOLD),
        disc(20.0, 40.0, 18.0, css::BLACK),
        block(22.0, 52.0, 18.0, 36.0, css::BLACK),
        disc(62.0, 40.0, 18.0, css::BLACK),
        block(60.0, 52.0, 18.0, 36.0, css::BLACK),
    ],
);

/// Bastok: a blue cogwheel around a tower on a pale field.
const BASTOK: (Srgba, &[Shape]) = (
    css::LIGHT_STEEL_BLUE,
    &[
        block(43.0, 6.0, 14.0, 88.0, css::MIDNIGHT_BLUE),
        block(6.0, 43.0, 88.0, 14.0, css::MIDNIGHT_BLUE),
        disc(16.0, 16.0, 68.0, css::MIDNIGHT_BLUE),
        disc(28.0, 28.0, 44.0, css::LIGHT_STEEL_BLUE),
        block(44.0, 32.0, 12.0, 36.0, css::MIDNIGHT_BLUE),
    ],
);

/// Windurst: a green tree on gold.
const WINDURST: (Srgba, &[Shape]) = (
    css::KHAKI,
    &[
        block(45.0, 40.0, 10.0, 44.0, css::DARK_GREEN),
        block(28.0, 80.0, 44.0, 8.0, css::DARK_GREEN),
        disc(34.0, 8.0, 32.0, css::DARK_GREEN),
        disc(12.0, 26.0, 30.0, css::DARK_GREEN),
        disc(58.0, 26.0, 30.0, css::DARK_GREEN),
    ],
);

/// Spawns the three crests, hiding all but `shown`.
pub(super) fn spawn(parent: &mut ChildSpawnerCommands, shown: u8) {
    let side = space::MARGIN.times(3.0).val();
    for (nation, (field, shapes)) in [SANDORIA, BASTOK, WINDURST].into_iter().enumerate() {
        parent
            .spawn((
                NationCrest(nation as u8),
                Node {
                    display: if usize::from(shown) == nation {
                        Display::Flex
                    } else {
                        Display::None
                    },
                    width: side,
                    height: side,
                    ..default()
                },
                BackgroundColor(field.into()),
                Pickable::IGNORE,
            ))
            .with_children(|crest| {
                for shape in shapes {
                    crest.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Percent(shape.left),
                            top: Val::Percent(shape.top),
                            width: Val::Percent(shape.width),
                            height: Val::Percent(shape.height),
                            border_radius: if shape.round {
                                BorderRadius::MAX
                            } else {
                                BorderRadius::ZERO
                            },
                            ..default()
                        },
                        BackgroundColor(shape.color.into()),
                        Pickable::IGNORE,
                    ));
                }
            });
    }
}
