//! Bevy UI for the scoreboard. Every icon is built from Kuluu-owned shapes.

use bevy::prelude::*;
use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::snapshot::SceneState;

use super::model::{ConflictView, Crest, Side};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style::{self, space, text_size, theme, Length};

const CREST_WIDTH: Length = Length::points(16.0);
const CREST_HEIGHT: Length = Length::points(19.0);
const MARK: Length = Length::points(5.0);
const BURNER: Length = Length::points(10.0);
const PETRA: Length = Length::points(9.0);
const COLUMN_GAP: Length = Length::points(4.0);
const ROW_GAP: Length = Length::points(2.0);
/// The indent of the set and Petra rows from the start of the score row.
const INDENT: Length = Length::points(14.0);

/// Marks the scoreboard root and holds the view it draws.
#[derive(Component)]
pub struct ConflictScoreboard(pub ConflictView);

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

/// The player's scoreboard, or `None` while the allegiance shows none.
fn wanted(state: &SceneState) -> Option<ConflictView> {
    let snapshot = &state.snapshot;
    let id = snapshot.self_char_id?;
    let me = snapshot.entities.iter().find(|entity| entity.id == id)?;
    ConflictView::new(
        me.char_flags.allegiance,
        snapshot.zone_id,
        &snapshot.self_conflict,
    )
}

/// Rebuilds the scoreboard when the drawn values change and removes it when
/// the allegiance stops showing it.
pub(super) fn sync_scoreboard(
    mut commands: Commands,
    state: Option<Res<SceneState>>,
    boards: Query<(Entity, &ConflictScoreboard)>,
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
    spawn_scoreboard(&mut commands, view);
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

fn spawn_scoreboard(commands: &mut Commands, view: ConflictView) {
    commands
        .spawn((
            InGameEntity,
            ConflictScoreboard(view.clone()),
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
                    BorderRadius::ZERO,
                    45.0,
                );
                text(line, &format!("x {}", view.petra_count));
                if view.gate_breach {
                    gate_breach(line);
                }
            });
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
        match crest {
            // A banner: a pole and its cloth.
            Crest::SanDoria => {
                shape(
                    shield,
                    bar,
                    dot,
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
            Crest::Bastok => shape(
                shield,
                dot,
                dot,
                theme::CONFLICT_EMBLEM_INK,
                BorderRadius::ZERO,
                45.0,
            ),
            // A tree: a crown on a trunk.
            Crest::Windurst => {
                shape(
                    shield,
                    dot,
                    dot,
                    theme::CONFLICT_EMBLEM_INK,
                    BorderRadius::MAX,
                    0.0,
                );
                shape(
                    shield,
                    bar,
                    bar,
                    theme::CONFLICT_EMBLEM_INK,
                    BorderRadius::ZERO,
                    0.0,
                );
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

/// A row of burner flames: lit ones bright, the rest dim.
fn burners(line: &mut ChildSpawnerCommands, lit: &[bool]) {
    line.spawn(row(ROW_GAP)).with_children(|cells| {
        for &on in lit {
            // A square with one sharp corner, turned so the point is up.
            shape(
                cells,
                BURNER,
                BURNER,
                if on {
                    theme::CONFLICT_FLAME_LIT
                } else {
                    theme::CONFLICT_FLAME_DARK
                },
                BorderRadius {
                    top_left: Val::ZERO.into(),
                    top_right: Val::Percent(50.0).into(),
                    bottom_right: Val::Percent(50.0).into(),
                    bottom_left: Val::Percent(50.0).into(),
                },
                45.0,
            );
        }
    });
}

/// The Gate Breach mark after the Petra count: two crossed bars.
fn gate_breach(line: &mut ChildSpawnerCommands) {
    line.spawn((
        Node {
            width: PETRA.val(),
            height: PETRA.val(),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|cell| {
        for degrees in [45.0_f32, -45.0] {
            cell.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: PETRA.val(),
                    height: ROW_GAP.val(),
                    ..default()
                },
                BackgroundColor(theme::CONFLICT_GATE_BREACH),
                UiTransform::from_rotation(Rot2::degrees(degrees)),
                Pickable::IGNORE,
            ));
        }
    });
}
