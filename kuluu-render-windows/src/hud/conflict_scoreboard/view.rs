//! Bevy UI for the scoreboard. Every icon is built from Kuluu-owned shapes.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_snapshot::BallistaBase;

use super::model::{
    percent_fill, second_fill, BallistaView, ConflictHud, ConflictView, Crest, Side,
};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style::{self, space, text_size, theme, Length};

const CREST_WIDTH: Length = Length::points(16.0);
const CREST_HEIGHT: Length = Length::points(19.0);
const MARK: Length = Length::points(5.0);
const BURNER: Length = Length::points(7.0);
const PETRA: Length = Length::points(10.0);
const CREST_EMBLEM: Length = Length::points(9.0);
/// The side of the rasterized Gate Breach star, in texels. The node scales it to [`PETRA`].
const STAR_TEXELS: usize = 64;
const STAR_POINTS: usize = 5;
/// The radius of the star's inner corners over that of its points: a regular five-point star.
const STAR_INNER_RATIO: f32 = 0.382;
/// The coverage samples along each axis of one texel.
const STAR_SAMPLES: usize = 4;
const BASE_BAR_WIDTH: Length = Length::points(60.0);
const BASE_BAR_HEIGHT: Length = Length::points(4.0);
const BASE_ICON: Length = Length::points(12.0);
const BASE_ICON_STROKE: Length = Length::points(2.0);
const COLUMN_GAP: Length = Length::points(4.0);
const ROW_GAP: Length = Length::points(2.0);
/// The indent of the set and Petra rows from the start of the score row.
const INDENT: Length = Length::points(14.0);

/// Marks the scoreboard root and holds what it draws.
#[derive(Component)]
pub struct ConflictScoreboard(pub ConflictHud);

fn team_color(crest: Crest) -> Color {
    let index = match crest {
        Crest::SanDoria => 0,
        Crest::Bastok => 1,
        Crest::Windurst => 2,
        Crest::Wyverns => 3,
        Crest::Griffons => 4,
        Crest::Third => 5,
    };
    theme::CONFLICT_CRESTS[index]
}

/// The player's Conflict HUD, or `None` while the allegiance shows none.
fn wanted(state: &SceneState) -> Option<ConflictHud> {
    let snapshot = &state.snapshot;
    let id = snapshot.self_char_id?;
    let me = snapshot.entities.iter().find(|entity| entity.id == id)?;
    ConflictHud::new(
        me.char_flags.allegiance,
        snapshot.zone_id,
        &snapshot.self_conflict,
        snapshot.ballista_gauges.as_ref(),
    )
}

/// Rebuilds the scoreboard when the drawn values change and removes it when
/// the allegiance stops showing it.
pub(super) fn sync_scoreboard(
    mut commands: Commands,
    state: Option<Res<SceneState>>,
    boards: Query<(Entity, &ConflictScoreboard)>,
    images: Option<ResMut<Assets<Image>>>,
    mut star: Local<Option<Handle<Image>>>,
) {
    let want = state.as_deref().and_then(wanted);
    let mut current = false;
    for (entity, board) in &boards {
        if !current && want.as_ref() == Some(&board.0) {
            current = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    let Some(view) = want.filter(|_| !current) else {
        return;
    };
    if let Some(mut images) = images {
        star.get_or_insert_with(|| images.add(star_image()));
    }
    spawn_scoreboard(&mut commands, view, star.clone());
}

fn row(gap: Length) -> (Node, Pickable) {
    (
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: gap.val(),
            ..default()
        },
        Pickable::IGNORE,
    )
}

fn indented_row(gap: Length) -> (Node, Pickable) {
    let (mut node, pickable) = row(gap);
    node.margin = UiRect::left(INDENT.val());
    (node, pickable)
}

fn text(parent: &mut ChildSpawnerCommands, value: &str) {
    style::spawn_outlined(
        parent,
        Node::default(),
        (),
        value,
        text_size::VALUE,
        theme::TEXT,
    );
}

fn spawn_scoreboard(commands: &mut Commands, hud: ConflictHud, star: Option<Handle<Image>>) {
    commands
        .spawn((
            InGameEntity,
            ConflictScoreboard(hud.clone()),
            HudPlace::at(HudRegion::StatusIcons).order(HudRegion::CONFLICT_ORDER),
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: ROW_GAP.val(),
                margin: UiRect::right(space::GUTTER.val()),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|board| {
            if let Some(view) = &hud.scoreboard {
                scoreboard_rows(board, view, star.clone());
            }
            if let Some(ballista) = hud.ballista {
                base_rows(board, ballista, star);
            }
        });
}

/// The set number, the score line with its burners and the Petra row.
fn scoreboard_rows(
    board: &mut ChildSpawnerCommands,
    view: &ConflictView,
    star: Option<Handle<Image>>,
) {
    if let Some(set) = view.set {
        board.spawn(indented_row(COLUMN_GAP)).with_children(|line| {
            text(line, &format!("Set {set}"));
        });
    }
    board
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Stretch,
                row_gap: ROW_GAP.val(),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|block| {
            block.spawn(row(COLUMN_GAP)).with_children(|line| {
                marks(line, view.own);
                crest(line, view.own.crest);
                text(line, &view.score_line());
                crest(line, view.other.crest);
                marks(line, view.other);
            });
            if let Some(flammes) = &view.flammes {
                let (mut node, pickable) = row(COLUMN_GAP);
                node.justify_content = JustifyContent::SpaceBetween;
                block.spawn((node, pickable)).with_children(|line| {
                    burners(line, &flammes.own);
                    burners(line, &flammes.other);
                });
            }
        });
    board.spawn(indented_row(COLUMN_GAP)).with_children(|line| {
        shape(
            line,
            PETRA,
            PETRA,
            theme::CONFLICT_PETRA,
            BorderRadius::MAX,
            0.0,
        );
        text(line, &format!("x {}", view.petra_count));
        if let Some(star) = star.filter(|_| view.gate_breach) {
            gate_breach(line, star);
        }
    });
}

/// The blue Base row, the share gauge, the red Base row and the star count.
fn base_rows(board: &mut ChildSpawnerCommands, view: BallistaView, star: Option<Handle<Image>>) {
    board
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: ROW_GAP.val(),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|rows| {
            rows.spawn(row(COLUMN_GAP)).with_children(|line| {
                weapon_icon(line);
                base_bars(line, view.gauges.blue, theme::BALLISTA_BLUE_LABEL);
            });
            rows.spawn(row(COLUMN_GAP)).with_children(|line| {
                weapon_icon(line);
                bar(
                    line,
                    theme::BALLISTA_SHARE_RED,
                    view.blue_share(),
                    theme::BALLISTA_SHARE_BLUE,
                );
                creature_icon(line);
            });
            rows.spawn(row(COLUMN_GAP)).with_children(|line| {
                creature_icon(line);
                base_bars(line, view.gauges.red, theme::BALLISTA_RED_LABEL);
            });
            rows.spawn(row(COLUMN_GAP)).with_children(|line| {
                if let Some(star) = star {
                    gate_breach(line, star);
                }
                text(line, &view.star_line());
            });
        });
}

/// The team label over its two bars.
fn base_bars(line: &mut ChildSpawnerCommands, base: BallistaBase, label: Color) {
    line.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexStart,
            row_gap: ROW_GAP.val(),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|column| {
        style::spawn_outlined(column, Node::default(), (), "Base", text_size::SMALL, label);
        bar(
            column,
            theme::BALLISTA_TRACK,
            percent_fill(base),
            theme::BALLISTA_PERCENT_FILL,
        );
        if let Some(fill) = second_fill(base) {
            bar(
                column,
                theme::BALLISTA_TRACK,
                fill,
                theme::BALLISTA_SECOND_FILL,
            );
        }
    });
}

/// A track with its left `filled` part, from 0 to 1, in the fill colour.
fn bar(parent: &mut ChildSpawnerCommands, track: Color, filled: f32, fill: Color) {
    parent
        .spawn((
            Node {
                width: BASE_BAR_WIDTH.val(),
                height: BASE_BAR_HEIGHT.val(),
                border_radius: BorderRadius::MAX,
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(track),
            Pickable::IGNORE,
        ))
        .with_children(|body| {
            body.spawn((
                Node {
                    width: Val::Percent(filled * 100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(fill),
                Pickable::IGNORE,
            ));
        });
}

fn icon(parent: &mut ChildSpawnerCommands, draw: impl FnOnce(&mut ChildSpawnerCommands)) {
    parent
        .spawn((
            Node {
                width: BASE_ICON.val(),
                height: BASE_ICON.val(),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(draw);
}

/// A blade on the diagonal.
fn weapon_icon(line: &mut ChildSpawnerCommands) {
    icon(line, |body| {
        shape(
            body,
            BASE_ICON,
            BASE_ICON_STROKE,
            theme::BALLISTA_ICON,
            BorderRadius::MAX,
            -45.0,
        );
    });
}

/// A horned head: a ring with two points above it.
fn creature_icon(line: &mut ChildSpawnerCommands) {
    icon(line, |body| {
        let horn = BASE_ICON_STROKE.times(2.0);
        shape(
            body,
            BASE_ICON_STROKE,
            horn,
            theme::BALLISTA_ICON,
            BorderRadius::MAX,
            -30.0,
        );
        body.spawn((
            Node {
                width: BASE_ICON_STROKE.times(4.0).val(),
                height: BASE_ICON_STROKE.times(4.0).val(),
                border: UiRect::all(BASE_ICON_STROKE.val()),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BorderColor::all(theme::BALLISTA_ICON),
            Pickable::IGNORE,
        ));
        shape(
            body,
            BASE_ICON_STROKE,
            horn,
            theme::BALLISTA_ICON,
            BorderRadius::MAX,
            30.0,
        );
    });
}

/// One filled box, rotated about its centre.
fn shape(
    parent: &mut ChildSpawnerCommands,
    width: Length,
    height: Length,
    color: Color,
    border_radius: BorderRadius,
    degrees: f32,
) {
    parent.spawn((
        Node {
            width: width.val(),
            height: height.val(),
            border_radius,
            ..default()
        },
        BackgroundColor(color),
        UiTransform::from_rotation(Rot2::degrees(degrees)),
        Pickable::IGNORE,
    ));
}

fn marks(line: &mut ChildSpawnerCommands, side: Side) {
    line.spawn((
        Node {
            flex_direction: FlexDirection::ColumnReverse,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            row_gap: ROW_GAP.val(),
            width: MARK.val(),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|column| {
        for _ in 0..side.marks {
            shape(
                column,
                MARK,
                MARK,
                theme::CONFLICT_MATCH_MARK,
                BorderRadius::ZERO,
                45.0,
            );
        }
    });
}

/// A shield in the team colour with a light emblem that differs by team.
fn crest(line: &mut ChildSpawnerCommands, crest: Crest) {
    let bottom = Val::Percent(50.0);
    line.spawn((
        Node {
            width: CREST_WIDTH.val(),
            height: CREST_HEIGHT.val(),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            row_gap: ROW_GAP.val(),
            border_radius: BorderRadius {
                top_left: space::GUTTER.val().into(),
                top_right: space::GUTTER.val().into(),
                bottom_left: bottom.into(),
                bottom_right: bottom.into(),
            },
            ..default()
        },
        BackgroundColor(team_color(crest)),
        Pickable::IGNORE,
    ))
    .with_children(|shield| {
        let dot = Length::points(7.0);
        let bar = Length::points(2.0);
        let trunk = Length::points(4.0);
        let ink = theme::CONFLICT_EMBLEM_INK;
        match crest {
            // A banner: a rod and the cloth that hangs from it.
            Crest::SanDoria => {
                shape(shield, CREST_EMBLEM, bar, ink, BorderRadius::ZERO, 0.0);
                shape(shield, dot, dot, ink, BorderRadius::ZERO, 0.0);
            }
            Crest::Bastok => shape(shield, dot, dot, ink, BorderRadius::ZERO, 45.0),
            // A tree: a wide crown on a trunk.
            Crest::Windurst => {
                shape(shield, CREST_EMBLEM, dot, ink, BorderRadius::MAX, 0.0);
                shape(shield, bar, trunk, ink, BorderRadius::ZERO, 0.0);
            }
            Crest::Wyverns => {
                shape(
                    shield,
                    dot,
                    bar,
                    theme::CONFLICT_EMBLEM_INK,
                    BorderRadius::ZERO,
                    45.0,
                );
                shape(
                    shield,
                    dot,
                    bar,
                    theme::CONFLICT_EMBLEM_INK,
                    BorderRadius::ZERO,
                    -45.0,
                );
            }
            Crest::Griffons => {
                shape(
                    shield,
                    dot,
                    bar,
                    theme::CONFLICT_EMBLEM_INK,
                    BorderRadius::ZERO,
                    0.0,
                );
                shape(
                    shield,
                    dot,
                    bar,
                    theme::CONFLICT_EMBLEM_INK,
                    BorderRadius::ZERO,
                    0.0,
                );
            }
            Crest::Third => shape(
                shield,
                dot,
                bar,
                theme::CONFLICT_EMBLEM_INK,
                BorderRadius::MAX,
                0.0,
            ),
        }
    });
}

/// A row of burner gems: lit ones bright, the rest dim.
fn burners(line: &mut ChildSpawnerCommands, lit: &[bool]) {
    line.spawn(row(ROW_GAP)).with_children(|cells| {
        for &on in lit {
            let color = if on {
                theme::CONFLICT_FLAME_LIT
            } else {
                theme::CONFLICT_FLAME_DARK
            };
            shape(cells, BURNER, BURNER, color, BorderRadius::MAX, 0.0);
        }
    });
}

/// Whether a point, in half-sides from the centre with y down, is inside the star.
fn in_star(point: Vec2) -> bool {
    let corner = |i: usize| {
        let angle = std::f32::consts::PI * i as f32 / STAR_POINTS as f32;
        let radius = if i.is_multiple_of(2) {
            1.0
        } else {
            STAR_INNER_RATIO
        };
        Vec2::new(angle.sin(), -angle.cos()) * radius
    };
    let corners = STAR_POINTS * 2;
    let mut inside = false;
    for i in 0..corners {
        let (a, b) = (corner(i), corner((i + 1) % corners));
        if (a.y > point.y) != (b.y > point.y)
            && point.x < a.x + (b.x - a.x) * (point.y - a.y) / (b.y - a.y)
        {
            inside = !inside;
        }
    }
    inside
}

/// A white five-point star with antialiased edges, for tinting.
fn star_image() -> Image {
    let mut data = Vec::with_capacity(STAR_TEXELS * STAR_TEXELS * 4);
    let samples = STAR_TEXELS * STAR_SAMPLES;
    let at = |sample: usize| (sample as f32 + 0.5) / samples as f32 * 2.0 - 1.0;
    for y in 0..STAR_TEXELS {
        for x in 0..STAR_TEXELS {
            let hits = (0..STAR_SAMPLES * STAR_SAMPLES)
                .filter(|i| {
                    in_star(Vec2::new(
                        at(x * STAR_SAMPLES + i % STAR_SAMPLES),
                        at(y * STAR_SAMPLES + i / STAR_SAMPLES),
                    ))
                })
                .count();
            let alpha = hits * usize::from(u8::MAX) / (STAR_SAMPLES * STAR_SAMPLES);
            data.extend([u8::MAX, u8::MAX, u8::MAX, alpha as u8]);
        }
    }
    Image::new(
        Extent3d {
            width: STAR_TEXELS as u32,
            height: STAR_TEXELS as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// The Gate Breach mark after the Petra count: a gold five-point star.
fn gate_breach(line: &mut ChildSpawnerCommands, star: Handle<Image>) {
    line.spawn((
        Node {
            width: PETRA.val(),
            height: PETRA.val(),
            ..default()
        },
        ImageNode::new(star).with_color(theme::CONFLICT_GATE_BREACH),
        Pickable::IGNORE,
    ));
}
