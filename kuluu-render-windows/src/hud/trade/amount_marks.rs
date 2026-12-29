//! The text marks of the trade amount counter, laid out over the moneyctr art.

use bevy::prelude::*;
use bevy::text::LineHeight;

use super::*;

const MARK_TEXT: f32 = 12.0;

/// The amount counter's marks as the counter layer's column: the plus line,
/// the amount line, then the minus and cap line. Each mark stands at the place
/// of its box in the moneyctr art, and its line is as tall as the art's step from
/// the unit to the cap.
pub(super) fn spawn_amount_marks(layer: &mut ChildSpawnerCommands) {
    let mark = |s| TradeText(TradeRole::Spinner(s));
    let text = |text: &'static str, node: Node| {
        (
            node,
            Text::new(text),
            style::text_font(MARK_TEXT),
            LineHeight::RelativeToFont((MONEY_CAP.1 - MONEY_UNIT.1) / MARK_TEXT),
            TextColor(theme::TEXT),
            TextLayout::no_wrap(),
        )
    };
    let line = |height: f32| Node {
        height: pt(height),
        flex_shrink: 0.0,
        align_items: AlignItems::FlexStart,
        ..default()
    };
    let (digits_x, digits_y, digits_w, digits_h) = MONEY_DIGITS;
    // The first line ends where the amount line starts.
    layer.spawn(line(digits_y)).with_children(|plus| {
        plus.spawn(text(
            "+",
            Node {
                margin: UiRect::new(pt(MONEY_PLUS.0), Val::ZERO, pt(MONEY_PLUS.1), Val::ZERO),
                ..default()
            },
        ));
    });
    layer.spawn(line(digits_h)).with_children(|amount| {
        amount.spawn((
            mark(SpinnerSlot::All),
            text(
                "",
                Node {
                    width: pt(digits_x - MONEY_ALL.0),
                    margin: UiRect::left(pt(MONEY_ALL.0)),
                    flex_shrink: 0.0,
                    ..default()
                },
            ),
        ));
        amount
            .spawn(Node {
                width: pt(digits_w),
                height: pt(digits_h),
                flex_shrink: 0.0,
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|field| {
                digit_spinner::spawn_row(field, digit_spinner::cells(), mark);
            });
        amount.spawn(text(
            "G",
            Node {
                width: pt(MONEY_ZERO.0 - MONEY_UNIT.0),
                margin: UiRect::left(pt(MONEY_UNIT.0 - digits_x - digits_w)),
                flex_shrink: 0.0,
                ..default()
            },
        ));
        amount.spawn(text("0", Node::default()));
    });
    let below = digits_y + digits_h;
    layer
        .spawn(Node {
            align_items: AlignItems::FlexStart,
            ..default()
        })
        .with_children(|foot| {
            foot.spawn(text(
                "\u{2013}",
                Node {
                    width: pt(MONEY_CAP.0 - MONEY_MINUS.0),
                    margin: UiRect::new(
                        pt(MONEY_MINUS.0),
                        Val::ZERO,
                        pt(MONEY_MINUS.1 - below),
                        Val::ZERO,
                    ),
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
            foot.spawn((
                mark(SpinnerSlot::Cap),
                text(
                    "",
                    Node {
                        margin: UiRect::top(pt(MONEY_CAP.1 - below)),
                        ..default()
                    },
                ),
            ));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The counter layer's marks alone, laid out with the bundled font: each
    /// mark's rectangle in logical points from the layer's corner, then the
    /// digit field's.
    fn laid_out_amount_marks(scale: f32) -> [Rect; 7] {
        use bevy::ui::UiGlobalTransform;
        let mut app = crate::hud::icon_cell::tests::layout_app();
        app.insert_resource(UiScale(scale))
            .add_systems(Startup, |mut commands: Commands| {
                commands
                    .spawn(Node {
                        width: pt(MONEY_FRAME.x),
                        height: pt(MONEY_FRAME.y),
                        flex_direction: FlexDirection::Column,
                        ..default()
                    })
                    .with_children(spawn_amount_marks);
            });
        app.update();
        let world = app.world_mut();
        let mut marks = world.query::<(Entity, &TradeText, &mut Text)>();
        for (_, role, mut text) in marks.iter_mut(world) {
            match role.0 {
                TradeRole::Spinner(SpinnerSlot::All) => text.0 = "All".into(),
                TradeRole::Spinner(SpinnerSlot::Cap) => text.0 = "/10 G".into(),
                _ => {}
            }
        }
        for _ in 0..4 {
            app.update();
        }
        let world = app.world_mut();
        let found: Vec<(String, Entity)> = world
            .query::<(Entity, &Text)>()
            .iter(world)
            .map(|(entity, text)| (text.0.clone(), entity))
            .collect();
        let named = |name: &str| {
            found
                .iter()
                .find(|(text, _)| text == name)
                .unwrap_or_else(|| panic!("no {name} mark"))
                .1
        };
        let digit = world
            .query::<(Entity, &TradeText)>()
            .iter(world)
            .find(|(_, role)| matches!(role.0, TradeRole::Spinner(SpinnerSlot::Cell(_))))
            .expect("a digit cell")
            .0;
        // The digit row sits right-aligned inside the field and is as wide as its digits.
        let row = world.get::<ChildOf>(digit).expect("digit row").parent();
        let field = world.get::<ChildOf>(row).expect("field").parent();
        let rect = |entity: Entity| {
            let computed = world.get::<ComputedNode>(entity).expect("laid out");
            let transform = world.get::<UiGlobalTransform>(entity).expect("laid out");
            Rect::from_center_size(transform.translation / scale, computed.size() / scale)
        };
        let line = world.get::<ChildOf>(named("+")).expect("line").parent();
        let origin = rect(world.get::<ChildOf>(line).expect("layer").parent()).min;
        [
            named("All"),
            named("+"),
            named("\u{2013}"),
            named("G"),
            named("0"),
            named("/10 G"),
            field,
        ]
        .map(|entity| {
            let found = rect(entity);
            Rect::from_corners(found.min - origin, found.max - origin)
        })
    }

    /// The corners the fixed offsets gave at UI Scale 1.
    #[test]
    fn the_amount_marks_keep_their_art_places() {
        let marks = laid_out_amount_marks(1.0);
        let old = [
            MONEY_ALL,
            MONEY_PLUS,
            MONEY_MINUS,
            MONEY_UNIT,
            MONEY_ZERO,
            MONEY_CAP,
            (MONEY_DIGITS.0, MONEY_DIGITS.1),
        ];
        for (mark, (x, y)) in marks.iter().zip(old) {
            assert!(
                mark.min.abs_diff_eq(Vec2::new(x, y), 1.0),
                "{mark:?} was at {x},{y}"
            );
        }
    }

    #[test]
    fn the_amount_marks_hold_at_each_ui_scale() {
        for scale in [1.0, 1.5, 2.0] {
            let marks = laid_out_amount_marks(scale);
            let layer = Rect::from_corners(Vec2::ZERO, MONEY_FRAME);
            for (index, mark) in marks.iter().enumerate() {
                assert!(
                    layer.contains(mark.min) && layer.contains(mark.max),
                    "scale {scale}: {mark:?} outside the layer"
                );
                for other in &marks[index + 1..] {
                    let common = mark.intersect(*other);
                    assert!(
                        common.width() <= 0.5 || common.height() <= 0.5,
                        "scale {scale}: {mark:?} over {other:?}"
                    );
                }
            }
        }
    }
}
