use bevy::prelude::*;
use ffxi_dat::main_dll::ObjectiveSideLabels;
use kuluu_snapshot::{ObjectiveProgressView, ObjectiveRowView, ObjectiveScoreboardView};

use super::column::{has_progress, ObjectiveColumn};
use super::model;
use crate::hud::gauge::{Gauge, GaugeKind};
use crate::hud::style::{self, text_size, theme, Length};
use kuluu_render_core::snapshot::SceneState;

/// Left column of each row. Scoreboard emblems sit in it; names start after it.
const LEAD: Length = Length::points(16.0);
const EMBLEM: Length = Length::points(11.0);
/// The bar starts this far right of its name and overlaps the name's
/// descenders, as on the reference frames.
const BAR_INDENT: Length = Length::points(8.0);
const BAR_RISE: Length = Length::points(3.0);

use theme::{MARCHLAND_EMBLEM, STRONGHOLD_EMBLEM};

/// The rows or scoreboard below the box, with the view and side names they
/// draw.
#[derive(Component)]
pub(super) struct ProgressBlock(ObjectiveProgressView, Option<ObjectiveSideLabels>);

/// Scoreboard side names read from the installed client, which holds them
/// outside every DAT. Until the client loads, the bars draw unnamed.
#[derive(Resource, Default)]
pub(super) struct ObjectiveSideNames(pub Option<ObjectiveSideLabels>);

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn read_side_names(
    dll: Option<Res<kuluu_render_core::dat_root::ActionMainDll>>,
    mut names: ResMut<ObjectiveSideNames>,
) {
    let Some(dll) = dll.filter(|dll| dll.is_changed()) else {
        return;
    };
    let read = dll.0.as_ref().and_then(|dll| dll.objective_side_labels());
    if names.0 != read {
        names.0 = read;
    }
}

/// Rebuilds the block when the server sends new progress. Progress changes
/// only on a packet, so a rebuild is cheaper than tracking each row.
pub(super) fn update_progress(
    mut commands: Commands,
    state: Option<Res<SceneState>>,
    columns: Query<Entity, With<ObjectiveColumn>>,
    names: Res<ObjectiveSideNames>,
    blocks: Query<(Entity, &ProgressBlock)>,
) {
    let none = ObjectiveProgressView::None;
    let progress = state
        .as_ref()
        .map_or(&none, |state| &state.snapshot.objective.progress);
    let mut current = false;
    for (entity, block) in &blocks {
        if has_progress(progress) && block.0 == *progress && block.1 == names.0 {
            current = true;
        } else {
            commands.entity(entity).despawn();
        }
    }
    if current || !has_progress(progress) {
        return;
    }
    let Ok(column) = columns.single() else {
        return;
    };
    let block = commands
        .spawn((
            ProgressBlock(progress.clone(), names.0.clone()),
            Node {
                flex_direction: FlexDirection::Column,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|block| match progress {
            ObjectiveProgressView::Rows(rows) => {
                for row in rows {
                    spawn_row(block, None, row);
                }
            }
            ObjectiveProgressView::Scoreboard(board) => {
                spawn_scoreboard(block, board, names.0.as_ref())
            }
            ObjectiveProgressView::None => {}
        })
        .id();
    commands.entity(column).add_child(block);
}

fn spawn_scoreboard(
    block: &mut ChildSpawnerCommands,
    board: &ObjectiveScoreboardView,
    names: Option<&ObjectiveSideLabels>,
) {
    block.spawn(lead_row()).with_children(|line| {
        line.spawn(lead_slot()).with_children(|slot| {
            slot.spawn(emblem(MARCHLAND_EMBLEM));
        });
        style::spawn_outlined(
            line,
            Node::default(),
            (),
            &model::score_line(board.marchland_score, board.stronghold_score),
            text_size::VALUE,
            theme::TEXT,
        );
        line.spawn(emblem(STRONGHOLD_EMBLEM)).insert(Node {
            margin: UiRect::left(LEAD.times(0.5).val()),
            ..emblem_node()
        });
    });
    let first = names.map_or("", |names| names.first.as_str());
    let stronghold = names.map_or("", |names| {
        if board.stronghold_override {
            names.second_override.as_str()
        } else {
            names.second.as_str()
        }
    });
    for (label, fill, colors) in [
        (first, board.marchland_fill, MARCHLAND_EMBLEM),
        (stronghold, board.stronghold_fill, STRONGHOLD_EMBLEM),
    ] {
        let row = ObjectiveRowView {
            name: label.to_owned(),
            percent: (u32::from(fill.min(1000)) / 10) as u8,
            bar: true,
        };
        spawn_row(block, Some(colors), &row);
    }
}

fn spawn_row(block: &mut ChildSpawnerCommands, lead: Option<[Color; 2]>, row: &ObjectiveRowView) {
    block.spawn(lead_row()).with_children(|line| {
        line.spawn(lead_slot()).with_children(|slot| {
            if let Some(colors) = lead {
                slot.spawn(emblem(colors));
            }
        });
        line.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|named| {
            style::spawn_outlined(
                named,
                Node::default(),
                (),
                &row.name,
                text_size::VALUE,
                theme::TEXT,
            );
            if row.bar {
                Gauge::new(GaugeKind::Hp, 1.0, f32::from(row.percent))
                    .margin(UiRect {
                        left: BAR_INDENT.val(),
                        top: (-BAR_RISE).val(),
                        ..default()
                    })
                    .spawn(named);
            }
        });
    });
}

fn lead_row() -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
            ..default()
        },
        Pickable::IGNORE,
    )
}

fn lead_slot() -> impl Bundle {
    (
        Node {
            width: LEAD.val(),
            flex_shrink: 0.0,
            padding: UiRect::top(Length::points(1.0).val()),
            ..default()
        },
        Pickable::IGNORE,
    )
}

fn emblem_node() -> Node {
    Node {
        width: EMBLEM.val(),
        height: EMBLEM.val(),
        flex_shrink: 0.0,
        border: UiRect::all(Length::points(1.0).val()),
        border_radius: BorderRadius::MAX,
        ..default()
    }
}

/// Kuluu-owned side emblem: a shaded disc in the side's colour.
fn emblem([light, dark]: [Color; 2]) -> impl Bundle {
    let face = BackgroundGradient::from(RadialGradient::new(
        UiPosition::new(Vec2::new(-0.2, -0.2), Val::ZERO, Val::ZERO),
        RadialGradientShape::FarthestSide,
        vec![
            ColorStop::percent(light, 0.0),
            ColorStop::percent(dark, 100.0),
        ],
    ));
    (
        emblem_node(),
        BorderColor::all(dark),
        face,
        Pickable::IGNORE,
    )
}
