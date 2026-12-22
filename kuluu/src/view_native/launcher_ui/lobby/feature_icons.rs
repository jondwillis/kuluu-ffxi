//! The account feature icons at the lower left of the title screen: the Mog
//! Wardrobe 3 to 8 cabinets, each lit or dim from the feature word of the
//! lobby login, then the Secured token when that feature is set. The reference
//! roster draws neither
//! (docs/lobby-masks-paired-observations-survey-131d-w49-20261205.json).

use bevy::prelude::*;
use kuluu_render::hud::style::{space, text_size, theme, Length};

use crate::view_native::launcher_ui::OpenedLobby;

/// Feature bit 0, a token-secured account.
const SECURED_BIT: u32 = 1 << 0;
/// Feature bits 2 to 7, Mog Wardrobe 3 to 8.
const WARDROBE_FIRST_BIT: u32 = 2;
const WARDROBE_COUNT: usize = 6;
const WARDROBE_FIRST_NUMBER: usize = 3;

const DIM_ALPHA: f32 = 0.45;

/// The icons' own unit, a shade larger than the HUD gutter.
const UNIT: Length = space::GUTTER.times(1.75);

/// What the feature word shows: the six cabinets and the Secured token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FeatureIconStates {
    pub secured: bool,
    pub wardrobes: [bool; WARDROBE_COUNT],
}

impl FeatureIconStates {
    pub(super) fn from_features(features: u32) -> Self {
        Self {
            secured: features & SECURED_BIT != 0,
            wardrobes: std::array::from_fn(|i| {
                features & (1 << (WARDROBE_FIRST_BIT + i as u32)) != 0
            }),
        }
    }
}

/// The token of a secured account.
#[derive(Component)]
pub(super) struct SecuredIcon;

/// A Mog Wardrobe cabinet, by its number and whether it is lit.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct WardrobeIcon {
    pub number: usize,
    pub lit: bool,
}

/// Spawns the icon row of the signed-in account. Nothing is drawn before a
/// lobby login.
pub(super) fn spawn_feature_icons(parent: &mut ChildSpawnerCommands, opened: &OpenedLobby) {
    let Some(features) = opened.0.lock().ok().and_then(|slot| {
        slot.handle
            .as_ref()
            .map(|handle| handle.key().excode_server2)
    }) else {
        return;
    };
    let states = FeatureIconStates::from_features(features);
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: space::GUTTER.times(2.0).val(),
                padding: UiRect::axes(space::MARGIN.val(), space::GUTTER.val()),
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|column| {
            column
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: space::GUTTER.times(2.0).val(),
                        margin: UiRect::left(space::MARGIN.times(3.0).val()),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|row| {
                    for (index, lit) in states.wardrobes.into_iter().enumerate() {
                        spawn_cabinet(row, WARDROBE_FIRST_NUMBER + index, lit);
                    }
                });
            if states.secured {
                spawn_secured(column);
            }
        });
}

fn tint(color: Color, lit: bool) -> Color {
    if lit {
        color
    } else {
        color.with_alpha(color.alpha() * DIM_ALPHA)
    }
}

/// A security token and its label.
fn spawn_secured(column: &mut ChildSpawnerCommands) {
    column
        .spawn((
            SecuredIcon,
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: UNIT.times(2.0).val(),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|row| {
            row.spawn((
                Node {
                    width: UNIT.times(16.0).val(),
                    height: UNIT.times(5.0).val(),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::SpaceEvenly,
                    border: UiRect::all(space::PANEL_COLUMN_GAP.val()),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
                BackgroundColor(theme::FRAME_BG),
                BorderColor::all(theme::TEXT),
                Pickable::IGNORE,
            ))
            .with_children(|token| {
                token.spawn((
                    Node {
                        width: UNIT.times(2.5).val(),
                        height: UNIT.times(2.5).val(),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(theme::CURSOR),
                    Pickable::IGNORE,
                ));
                token.spawn((
                    Node {
                        width: UNIT.times(7.0).val(),
                        height: UNIT.times(2.0).val(),
                        ..default()
                    },
                    BackgroundColor(theme::MUTED),
                    Pickable::IGNORE,
                ));
            });
            row.spawn((
                Text::new("Secured"),
                TextFont {
                    font_size: text_size::BODY.into(),
                    ..default()
                },
                TextColor(theme::TEXT),
                Pickable::IGNORE,
            ));
        });
}

fn spawn_cabinet(row: &mut ChildSpawnerCommands, number: usize, lit: bool) {
    let stroke = space::PANEL_COLUMN_GAP;
    let edge = tint(theme::TEXT, lit);
    row.spawn((
        WardrobeIcon { number, lit },
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexEnd,
            column_gap: UNIT.times(0.5).val(),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|icon| {
        icon.spawn((
            Node {
                width: UNIT.times(9.0).val(),
                height: UNIT.times(10.0).val(),
                flex_direction: FlexDirection::Row,
                border: UiRect::all(stroke.val()),
                border_radius: BorderRadius::all(UNIT.val()),
                ..default()
            },
            BackgroundColor(tint(theme::FRAME_BG, lit)),
            BorderColor::all(edge),
            Pickable::IGNORE,
        ))
        .with_children(|cabinet| {
            for door in 0..2 {
                cabinet
                    .spawn((
                        Node {
                            flex_grow: 1.0,
                            flex_basis: Val::ZERO,
                            align_items: AlignItems::Center,
                            justify_content: if door == 0 {
                                JustifyContent::FlexEnd
                            } else {
                                JustifyContent::FlexStart
                            },
                            padding: UiRect::horizontal(UNIT.val()),
                            border: if door == 0 {
                                UiRect::right(stroke.val())
                            } else {
                                UiRect::ZERO
                            },
                            ..default()
                        },
                        BorderColor::all(edge),
                        Pickable::IGNORE,
                    ))
                    .with_children(|half| {
                        half.spawn((
                            Node {
                                width: UNIT.val(),
                                height: UNIT.times(2.0).val(),
                                ..default()
                            },
                            BackgroundColor(tint(theme::CURSOR, lit)),
                            Pickable::IGNORE,
                        ));
                    });
            }
        });
        icon.spawn((
            Text::new(number.to_string()),
            TextFont {
                font_size: text_size::BODY.into(),
                ..default()
            },
            TextColor(edge),
            Pickable::IGNORE,
        ));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_feature_word_picks_the_token_and_the_lit_cabinets() {
        let states = FeatureIconStates::from_features(0x00);
        assert!(!states.secured && states.wardrobes == [false; 6]);
        let states = FeatureIconStates::from_features(0xFC);
        assert!(!states.secured && states.wardrobes == [true; 6]);
        let states = FeatureIconStates::from_features(0x01);
        assert!(states.secured && states.wardrobes == [false; 6]);
        let states = FeatureIconStates::from_features(0x88);
        assert_eq!(states.wardrobes, [false, true, false, false, false, true]);
    }

    #[test]
    fn no_icons_are_drawn_before_a_lobby_login() {
        let mut app = App::new();
        app.init_resource::<OpenedLobby>().add_systems(
            Update,
            |mut commands: Commands, opened: Res<OpenedLobby>| {
                commands
                    .spawn(Node::default())
                    .with_children(|root| spawn_feature_icons(root, &opened));
            },
        );
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&WardrobeIcon>().iter(world).count(), 0);
    }
}
