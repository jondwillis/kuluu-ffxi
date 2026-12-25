//! The lobby's pill buttons, such as the title entries and a box's answers:
//! a filled rounded bar with a pointer at its left edge, orange with gold
//! lettering on the one the cursor is on.

use bevy::prelude::*;
use kuluu_render::hud::style::{space, text_outline, text_size, theme, Length};

use super::question_box::{ANSWER_WIDTH, OK_WIDTH};
use super::text::{proportional, proportional_at};

/// The height of the small lobby pills: a notice's OK and the rows of the
/// "Options" windows. The reference draws their bodies 15 of its 720 rows,
/// lower than its Yes, No and title pills.
pub(crate) const SMALL_PILL_HEIGHT: Length = Length::points(15.0);
/// The width of an "Options" window pill and of a creation stage pill: 88 of
/// the reference's 1280 columns.
pub(crate) const SMALL_PILL_WIDTH: Length = Length::points(88.0);

/// A small pill with its label at the left, as in the "Options" windows and
/// the creation stage rows.
pub(crate) fn small_pill() -> Node {
    Node {
        width: SMALL_PILL_WIDTH.val(),
        height: SMALL_PILL_HEIGHT.val(),
        justify_content: JustifyContent::FlexStart,
        align_items: AlignItems::Center,
        padding: UiRect::left(space::GUTTER.times(2.0).val()),
        border_radius: BorderRadius::MAX,
        ..default()
    }
}

const ANSWER_FILL: Color = theme::PILL_FILL;
const ANSWER_CURSOR_FILL: Color = theme::PILL_CURSOR_FILL;
const POINTER_COLOR: Color = theme::CURSOR;

#[derive(Component)]
pub(crate) struct AnswerRow;

/// The pointer of an [`AnswerRow`], shown on the lit one only.
#[derive(Component)]
pub(crate) struct AnswerPointer;

/// The lettering of an [`AnswerRow`].
#[derive(Component)]
pub(crate) struct AnswerLabel;

/// The line that holds a prompt's answers, at its right.
pub(crate) fn answers() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        justify_content: JustifyContent::FlexEnd,
        column_gap: space::GUTTER.times(3.0).val(),
        ..default()
    }
}

fn fill(lit: bool) -> Color {
    if lit {
        ANSWER_CURSOR_FILL
    } else {
        ANSWER_FILL
    }
}

fn label_color(lit: bool) -> Color {
    if lit {
        theme::PILL_CURSOR_TEXT
    } else {
        theme::TEXT
    }
}

/// The dark shadow under pill lettering, about 2 points as on the reference
/// pills (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json).
pub(super) fn pill_shadow() -> TextShadow {
    TextShadow {
        offset: Vec2::splat(2.0),
        ..text_outline()
    }
}

fn shown(lit: bool) -> Visibility {
    if lit {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// One answer. The caller adds what activates it.
pub(crate) fn spawn<'a>(
    answers: &'a mut ChildSpawnerCommands,
    text: &str,
    lit: bool,
) -> EntityCommands<'a> {
    let pill = Node {
        min_width: ANSWER_WIDTH.val(),
        justify_content: JustifyContent::Center,
        padding: UiRect::axes(space::MARGIN.val(), space::GUTTER.val()),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    spawn_sized(answers, pill, proportional(text), lit)
}

/// The lone OK of a notice.
pub(crate) fn spawn_ok<'a>(
    answers: &'a mut ChildSpawnerCommands,
    text: &str,
    lit: bool,
) -> EntityCommands<'a> {
    let pill = Node {
        min_width: OK_WIDTH.val(),
        height: SMALL_PILL_HEIGHT.val(),
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        padding: UiRect::horizontal(space::MARGIN.val()),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    let lettering = proportional_at(text, text_size::PILL, text_size::LIST_ROW_TRACKING_PX);
    spawn_sized(answers, pill, lettering, lit)
}

/// [`spawn`] with the pill's own size and lettering.
pub(crate) fn spawn_sized<'a>(
    answers: &'a mut ChildSpawnerCommands,
    pill: Node,
    lettering: impl Bundle,
    lit: bool,
) -> EntityCommands<'a> {
    let mut row = answers.spawn((AnswerRow, pill, BackgroundColor(fill(lit))));
    row.with_children(|answer| {
        // The pointer at the answer's left edge, as on the title rows.
        answer.spawn((
            AnswerPointer,
            Node {
                position_type: PositionType::Absolute,
                left: -space::MARGIN.val(),
                width: space::GUTTER.times(5.0).val(),
                height: space::GUTTER.times(3.0).val(),
                align_self: AlignSelf::Center,
                border_radius: BorderRadius::right(Val::Percent(50.0)),
                ..default()
            },
            BackgroundColor(POINTER_COLOR),
            shown(lit),
            Pickable::IGNORE,
        ));
        answer.spawn((lettering, Pickable::IGNORE)).insert((
            AnswerLabel,
            TextColor(label_color(lit)),
            pill_shadow(),
        ));
    });
    row
}

/// Lights the row `on` and clears the others.
pub(crate) fn light(
    on: Entity,
    rows: &mut Query<(Entity, &mut BackgroundColor, &Children), With<AnswerRow>>,
    pointers: &mut Query<&mut Visibility, With<AnswerPointer>>,
    labels: &mut Query<&mut TextColor, With<AnswerLabel>>,
) {
    for (row, color, children) in rows {
        paint(row == on, color, children, pointers, labels);
    }
}

/// Sets one pill's fill, pointer and lettering to `lit`.
pub(crate) fn paint(
    lit: bool,
    mut color: Mut<BackgroundColor>,
    children: &Children,
    pointers: &mut Query<&mut Visibility, With<AnswerPointer>>,
    labels: &mut Query<&mut TextColor, With<AnswerLabel>>,
) {
    color.set_if_neq(BackgroundColor(fill(lit)));
    for &child in children {
        if let Ok(mut visibility) = pointers.get_mut(child) {
            visibility.set_if_neq(shown(lit));
        }
        if let Ok(mut text) = labels.get_mut(child) {
            text.set_if_neq(TextColor(label_color(lit)));
        }
    }
}

/// The fill of every [`AnswerRow`] on a built tree, sorted so that the plain
/// pills come first.
#[cfg(test)]
pub(super) fn pill_fills(world: &mut World) -> Vec<Color> {
    let mut fills: Vec<Color> = world
        .query_filtered::<&BackgroundColor, With<AnswerRow>>()
        .iter(world)
        .map(|fill| fill.0)
        .collect();
    fills.sort_by_key(|fill| *fill != theme::PILL_FILL);
    fills
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render::hud::typography::ProportionalFace;

    fn pill(world: &World, row: Entity) -> (Color, Color) {
        let fill = world.get::<BackgroundColor>(row).unwrap().0;
        let label = world
            .get::<Children>(row)
            .unwrap()
            .iter()
            .find(|child| world.get::<AnswerLabel>(*child).is_some())
            .expect("the answer's label");
        (fill, world.get::<TextColor>(label).unwrap().0)
    }

    /// The reference fills every pill and turns the cursor one orange with
    /// gold lettering
    /// (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json).
    #[test]
    fn every_pill_is_filled_and_the_cursor_one_takes_the_orange() {
        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands.spawn(answers()).with_children(|row| {
                    spawn(row, "Yes", false);
                    spawn(row, "No", true);
                });
            })
            .unwrap();
        world.flush();
        let mut rows: Vec<Entity> = world
            .query_filtered::<Entity, With<AnswerRow>>()
            .iter(&world)
            .collect();
        rows.sort_by_key(|row| pill(&world, *row).0 != theme::PILL_FILL);
        let [plain, lit] = rows[..] else {
            panic!("two pills, got {rows:?}");
        };
        assert_eq!(pill(&world, plain), (theme::PILL_FILL, theme::TEXT));
        assert_eq!(
            pill(&world, lit),
            (theme::PILL_CURSOR_FILL, theme::PILL_CURSOR_TEXT)
        );
        assert_ne!(theme::PILL_FILL, theme::PILL_CURSOR_FILL);

        world
            .run_system_once(
                move |mut rows: Query<
                    (Entity, &mut BackgroundColor, &Children),
                    With<AnswerRow>,
                >,
                      mut pointers: Query<&mut Visibility, With<AnswerPointer>>,
                      mut labels: Query<&mut TextColor, With<AnswerLabel>>| {
                    light(plain, &mut rows, &mut pointers, &mut labels);
                },
            )
            .unwrap();
        assert_eq!(pill(&world, lit), (theme::PILL_FILL, theme::TEXT));
        assert_eq!(
            pill(&world, plain),
            (theme::PILL_CURSOR_FILL, theme::PILL_CURSOR_TEXT)
        );
    }

    /// The reference's notice OK body is 15 of its 720 rows, as its File Slot
    /// pills are (artifacts/implement-084c-w336/registered_ref.png).
    #[test]
    fn a_lone_ok_takes_the_small_pill_height() {
        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands.spawn(answers()).with_children(|row| {
                    spawn_ok(row, "OK", true);
                });
            })
            .unwrap();
        world.flush();
        let heights: Vec<Val> = world
            .query_filtered::<&Node, With<AnswerRow>>()
            .iter(&world)
            .map(|node| node.height)
            .collect();
        assert_eq!(heights, [Length::points(15.0).val()]);
    }

    /// The reference "OK" capitals are 9 of its 720 rows. The pill lettering
    /// size draws them about 9.5 high, and keeps the notice face
    /// (docs/lobby-stage4-kuluu-check-implement-084c-w447-20261225.json).
    #[test]
    fn a_lone_ok_takes_the_pill_lettering_size() {
        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands.spawn(answers()).with_children(|row| {
                    spawn_ok(row, "OK", true);
                });
            })
            .unwrap();
        world.flush();
        let lettering: Vec<(bevy::text::FontSize, bool)> = world
            .query_filtered::<(&TextFont, Has<ProportionalFace>), With<AnswerLabel>>()
            .iter(&world)
            .map(|(font, proportional)| (font.font_size, proportional))
            .collect();
        assert_eq!(lettering, [(Length::points(13.0).into(), true)]);
    }
}
