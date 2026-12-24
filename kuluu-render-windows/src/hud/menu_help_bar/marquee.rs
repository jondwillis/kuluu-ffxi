use crate::hud::style::pt;
use bevy::prelude::*;
use bevy::text::TextLayoutInfo;

use super::{MenuHelpBar, MenuHelpContentSet, MenuHelpHint};
use crate::hud::style::{self, theme};

/// Project measured hint scrolling before UI layout and clipping.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MenuHelpScrollSet;

#[derive(Component)]
pub(super) struct HintViewport;
#[derive(Component)]
struct HintTrack;
#[derive(Component)]
struct RepeatHint;
#[derive(Component)]
struct RepeatGap;
#[derive(Component)]
struct RepeatPart;

#[derive(Component, Default)]
struct Marquee {
    text: String,
    elapsed: f64,
    overflowing: bool,
}

impl Marquee {
    fn advance(
        &mut self,
        text: &str,
        width: f32,
        viewport: f32,
        gap: f32,
        delta: f64,
        shown: bool,
    ) -> (f32, bool) {
        if !shown {
            *self = Self::default();
            return (0.0, false);
        }
        if self.text != text {
            text.clone_into(&mut self.text);
            self.elapsed = 0.0;
            self.overflowing = false;
        }
        if !width.is_finite() || !viewport.is_finite() || viewport <= 0.0 || width <= viewport + 0.5
        {
            self.elapsed = 0.0;
            self.overflowing = false;
            return (0.0, false);
        }
        if self.overflowing {
            self.elapsed += delta.max(0.0);
        } else {
            self.overflowing = true;
        }
        let period = f64::from(width + gap.max(0.0)).max(1.0);
        let distance = ((self.elapsed - 1.0).max(0.0) * 60.0).rem_euclid(period);
        ((distance + 0.000_001).floor() as f32, true)
    }
}

pub(super) fn spawn_hint(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            HintViewport,
            Node {
                flex_grow: 1.0,
                flex_shrink: 1.0,
                flex_basis: pt(0.0),
                min_width: pt(0.0),
                overflow: Overflow::clip_x(),
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|viewport| {
            viewport
                .spawn((
                    HintTrack,
                    Marquee::default(),
                    Node {
                        flex_shrink: 0.0,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                ))
                .with_children(|track| {
                    for (index, text) in ["", "  ", ""].into_iter().enumerate() {
                        let mut child = track.spawn((
                            Text::new(text),
                            TextLayout::no_wrap(),
                            style::text_font(style::text_size::HELP),
                            bevy::text::LetterSpacing::Px(style::text_size::NARROW_TRACKING_PX),
                            TextColor(theme::TEXT),
                            Node {
                                flex_shrink: 0.0,
                                display: if index == 0 {
                                    Display::Flex
                                } else {
                                    Display::None
                                },
                                ..default()
                            },
                        ));
                        match index {
                            0 => {
                                child.insert(MenuHelpHint);
                            }
                            1 => {
                                child.insert((RepeatGap, RepeatPart));
                            }
                            _ => {
                                child.insert((RepeatHint, RepeatPart));
                            }
                        }
                    }
                });
        });
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, sync_repeat.after(MenuHelpContentSet))
        .add_systems(
            PostUpdate,
            scroll_hint
                .in_set(MenuHelpScrollSet)
                .after(bevy::ui::UiSystems::Content)
                .before(bevy::ui::UiSystems::Layout),
        );
}

fn sync_repeat(
    source: Query<&Text, (With<MenuHelpHint>, Without<RepeatHint>)>,
    mut repeat: Query<&mut Text, (With<RepeatHint>, Without<MenuHelpHint>)>,
) {
    let Ok(source) = source.single() else { return };
    for mut repeat in &mut repeat {
        if repeat.0 != source.0 {
            source.0.clone_into(&mut repeat.0);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn scroll_hint(
    time: Res<Time<Real>>,
    bar: Query<&Node, (With<MenuHelpBar>, Without<RepeatPart>)>,
    viewport: Query<(&ComputedNode, &Node), (With<HintViewport>, Without<RepeatPart>)>,
    hint: Query<(&Text, &TextLayoutInfo, &ComputedNode), With<MenuHelpHint>>,
    gap: Query<&TextLayoutInfo, With<RepeatGap>>,
    mut track: Query<(&mut Marquee, &mut UiTransform), With<HintTrack>>,
    mut repeats: Query<&mut Node, (With<RepeatPart>, Without<MenuHelpBar>)>,
) {
    let Ok((mut phase, mut transform)) = track.single_mut() else {
        return;
    };
    let shown = bar.single().is_ok_and(|bar| bar.display != Display::None)
        && viewport
            .single()
            .is_ok_and(|(_, node)| node.display != Display::None);
    let (text, width, available, gap_width) = match (hint.single(), viewport.single()) {
        (Ok((text, layout, node)), Ok((viewport, _))) => (
            text.0.as_str(),
            layout.size.x * node.inverse_scale_factor(),
            viewport.size().x * viewport.inverse_scale_factor(),
            gap.single()
                .map_or(0.0, |gap| gap.size.x * node.inverse_scale_factor()),
        ),
        _ => ("", 0.0, 0.0, 0.0),
    };
    // The pause keeps changed text at the origin while its first layout is measured.
    let (offset, repeated) = phase.advance(
        text,
        width,
        available,
        gap_width,
        time.delta_secs_f64(),
        shown,
    );
    let translation = Val2::px(-offset, 0.0);
    if transform.translation != translation {
        transform.translation = translation;
    }
    let display = if repeated {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut repeats {
        if node.display != display {
            node.display = display;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_hint_pauses_then_scrolls_at_the_same_speed_across_frame_rates() {
        for fps in [30, 60, 144] {
            let mut phase = Marquee::default();
            assert_eq!(
                phase.advance("long", 400.0, 200.0, 14.0, 0.0, true),
                (0.0, true)
            );
            for _ in 0..fps {
                assert_eq!(
                    phase
                        .advance("long", 400.0, 200.0, 14.0, 1.0 / f64::from(fps), true)
                        .0,
                    0.0
                );
            }
            for _ in 0..fps * 3 {
                phase.advance("long", 400.0, 200.0, 14.0, 1.0 / f64::from(fps), true);
            }
            assert_eq!(
                phase.advance("long", 400.0, 200.0, 14.0, 0.0, true).0,
                180.0
            );
        }
    }

    #[test]
    fn loop_repeats_with_the_measured_gap_and_no_new_pause() {
        let mut phase = Marquee::default();
        phase.advance("long", 400.0, 200.0, 14.0, 0.0, true);
        assert_eq!(
            phase
                .advance("long", 400.0, 200.0, 14.0, 1.0 + 413.0 / 60.0, true)
                .0,
            413.0
        );
        assert_eq!(
            phase
                .advance("long", 400.0, 200.0, 14.0, 2.0 / 60.0, true)
                .0,
            1.0
        );
    }

    #[test]
    fn changed_hidden_and_fitting_hints_reset_but_identical_content_retains_phase() {
        let mut phase = Marquee::default();
        phase.advance("long", 400.0, 200.0, 14.0, 0.0, true);
        assert_eq!(
            phase.advance("long", 400.0, 200.0, 14.0, 3.0, true).0,
            120.0
        );
        assert_eq!(
            phase.advance("long", 400.0, 200.0, 14.0, 0.5, true).0,
            150.0
        );
        assert_eq!(
            phase.advance("different", 400.0, 200.0, 14.0, 0.5, true).0,
            0.0
        );
        assert_eq!(
            phase.advance("different", 400.0, 200.0, 14.0, 3.0, false),
            (0.0, false)
        );
        assert_eq!(
            phase.advance("different", 400.0, 200.0, 14.0, 3.0, true).0,
            0.0
        );
        assert_eq!(
            phase.advance("different", 400.0, 500.0, 14.0, 3.0, true),
            (0.0, false)
        );
        assert_eq!(
            phase.advance("different", 400.0, 200.0, 14.0, 3.0, true).0,
            0.0
        );
    }
    #[test]
    fn projection_uses_logical_pixels_and_cleans_up_hidden_and_recreated_views() {
        use std::time::Duration;
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .add_systems(Update, scroll_hint);
        let bar = app.world_mut().spawn((MenuHelpBar, Node::default())).id();
        app.world_mut().spawn((
            HintViewport,
            Node::default(),
            ComputedNode {
                size: Vec2::new(400.0, 30.0),
                inverse_scale_factor: 0.5,
                ..default()
            },
        ));
        app.world_mut().spawn((
            MenuHelpHint,
            Text::new("long"),
            TextLayoutInfo {
                size: Vec2::new(800.0, 30.0),
                ..default()
            },
            ComputedNode {
                inverse_scale_factor: 0.5,
                ..default()
            },
        ));
        let gap = app
            .world_mut()
            .spawn((
                RepeatGap,
                RepeatPart,
                Node::default(),
                TextLayoutInfo {
                    size: Vec2::new(28.0, 30.0),
                    ..default()
                },
            ))
            .id();
        let track = app
            .world_mut()
            .spawn((HintTrack, Marquee::default(), UiTransform::default()))
            .id();
        app.update();
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs(3));
        app.update();
        assert_eq!(
            app.world().get::<UiTransform>(track).unwrap().translation,
            Val2::px(-120.0, 0.0)
        );
        assert_eq!(app.world().get::<Node>(gap).unwrap().display, Display::Flex);
        app.world_mut().get_mut::<Node>(bar).unwrap().display = Display::None;
        app.update();
        assert_eq!(
            app.world().get::<UiTransform>(track).unwrap().translation,
            Val2::ZERO
        );
        assert_eq!(app.world().get::<Node>(gap).unwrap().display, Display::None);
        app.world_mut().despawn(track);
        let replacement = app
            .world_mut()
            .spawn((HintTrack, Marquee::default(), UiTransform::default()))
            .id();
        app.world_mut().get_mut::<Node>(bar).unwrap().display = Display::Flex;
        app.update();
        assert_eq!(
            app.world()
                .get::<UiTransform>(replacement)
                .unwrap()
                .translation,
            Val2::ZERO
        );
    }
}
