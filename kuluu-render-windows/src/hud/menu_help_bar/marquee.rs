use crate::hud::style::pt;
use bevy::prelude::*;
use bevy::text::TextLayoutInfo;

use super::{MenuHelpBar, MenuHelpContentSet, MenuHelpHint, MenuHelpTitle};
use crate::hud::style::{self, theme};
use crate::hud::typography::ProportionalFace;

/// Project measured title and hint scrolling before UI layout and clipping.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MenuHelpScrollSet;

/// Which of the bar's two scrolling texts a marquee part belongs to.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Lane {
    Title,
    Hint,
}

#[derive(Component)]
struct Viewport;
#[derive(Component)]
struct Track;
#[derive(Component)]
struct SourceText;
#[derive(Component)]
struct RepeatText;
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
    spawn_lane(parent, Lane::Hint, MenuHelpHint, || {
        (
            style::text_font(style::text_size::HELP),
            ProportionalFace,
            bevy::text::LetterSpacing::Px(style::text_size::PROSE_TRACKING_PX),
            TextColor(theme::TEXT),
        )
    });
}

/// The name box text. The reference draws it proportional and scrolls a title wider than the box,
/// as it does "Customization"
/// (docs/monstrosity-naming-and-faculties-filters-reference-implement-084c-w77-20261224.json).
pub(super) fn spawn_title(parent: &mut ChildSpawnerCommands) {
    spawn_lane(parent, Lane::Title, MenuHelpTitle, || {
        (
            style::text_font(style::text_size::HELP),
            ProportionalFace,
            TextColor(theme::TITLE),
        )
    });
}

fn spawn_lane<S: Bundle>(
    parent: &mut ChildSpawnerCommands,
    lane: Lane,
    source: impl Component,
    style: impl Fn() -> S,
) {
    let mut source = Some(source);
    parent
        .spawn((
            lane,
            Viewport,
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
                    lane,
                    Track,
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
                            lane,
                            Text::new(text),
                            TextLayout::no_wrap(),
                            style(),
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
                                if let Some(source) = source.take() {
                                    child.insert((source, SourceText));
                                }
                            }
                            1 => {
                                child.insert((RepeatGap, RepeatPart));
                            }
                            _ => {
                                child.insert((RepeatText, RepeatPart));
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
            scroll_lanes
                .in_set(MenuHelpScrollSet)
                .after(bevy::ui::UiSystems::Content)
                .before(bevy::ui::UiSystems::Layout),
        );
}

fn sync_repeat(
    sources: Query<(&Lane, &Text), (With<SourceText>, Without<RepeatText>)>,
    mut repeats: Query<(&Lane, &mut Text), (With<RepeatText>, Without<SourceText>)>,
) {
    for (lane, mut repeat) in &mut repeats {
        let Some((_, source)) = sources.iter().find(|(other, _)| *other == lane) else {
            continue;
        };
        if repeat.0 != source.0 {
            source.0.clone_into(&mut repeat.0);
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn scroll_lanes(
    time: Res<Time<Real>>,
    bar: Query<&Node, (With<MenuHelpBar>, Without<RepeatPart>)>,
    viewports: Query<(&Lane, &ComputedNode, &Node), (With<Viewport>, Without<RepeatPart>)>,
    sources: Query<(&Lane, &Text, &TextLayoutInfo, &ComputedNode), With<SourceText>>,
    gaps: Query<(&Lane, &TextLayoutInfo), With<RepeatGap>>,
    mut tracks: Query<(&Lane, &mut Marquee, &mut UiTransform), With<Track>>,
    mut repeats: Query<(&Lane, &mut Node), (With<RepeatPart>, Without<MenuHelpBar>)>,
) {
    let bar_shown = bar.single().is_ok_and(|bar| bar.display != Display::None);
    for (lane, mut phase, mut transform) in &mut tracks {
        let viewport = viewports.iter().find(|(other, ..)| *other == lane);
        let source = sources.iter().find(|(other, ..)| *other == lane);
        let shown = bar_shown && viewport.is_some_and(|(_, _, node)| node.display != Display::None);
        let (text, width, available, gap_width) = match (source, viewport) {
            (Some((_, text, layout, node)), Some((_, viewport, _))) => (
                text.0.as_str(),
                layout.size.x * node.inverse_scale_factor(),
                viewport.size().x * viewport.inverse_scale_factor(),
                gaps.iter()
                    .find(|(other, _)| *other == lane)
                    .map_or(0.0, |(_, gap)| gap.size.x * node.inverse_scale_factor()),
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
        for (other, mut node) in &mut repeats {
            if other == lane && node.display != display {
                node.display = display;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_hint_takes_the_proportional_list_face() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(spawn_hint);
        });
        app.update();
        let mut texts = app
            .world_mut()
            .query_filtered::<Has<ProportionalFace>, With<Text>>();
        let faces: Vec<bool> = texts.iter(app.world()).collect();
        assert_eq!(faces, [true; 3]);
    }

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
    /// The reference scrolls "Customization" in the name box, and a title that fits stays still
    /// (docs/monstrosity-naming-and-faculties-filters-reference-implement-084c-w77-20261224.json).
    #[test]
    fn a_title_wider_than_the_name_box_scrolls() {
        use kuluu_render_ui::ui_font::list_text_width_px;
        let inner = super::super::TITLE_BOX_W - 2.0 * (1.0 + super::super::TITLE_PAD_X);
        let width = |title: &str| list_text_width_px(title, style::text_size::HELP.pt());
        let scrolls = |title: &str| {
            Marquee::default()
                .advance(title, width(title), inner, 8.0, 0.0, true)
                .1
        };
        assert!(scrolls("Customization"));
        for title in ["Filter", "Font Colors", "Recycling Bin", "Treasure Pool"] {
            assert!(!scrolls(title), "{title}");
        }
    }

    /// The reference scrolled "Refine by Type" in the name box while the Blue Magic Type list was
    /// open (docs/ui-reference-frames-for-open-questions-implement-084c-w302-20261225.json).
    #[test]
    fn the_blue_magic_type_title_scrolls_as_the_reference_reads_it() {
        use kuluu_render_ui::ui_font::list_text_width_px;
        let title = crate::hud::blue_spell_editor::title(true);
        assert_eq!(title, "Refine by Type");
        let inner = super::super::TITLE_BOX_W - 2.0 * (1.0 + super::super::TITLE_PAD_X);
        let width = list_text_width_px(title, style::text_size::HELP.pt());
        assert!(
            Marquee::default()
                .advance(title, width, inner, 8.0, 0.0, true)
                .1
        );
    }

    #[test]
    fn a_mog_safe_title_stays_whole_beside_a_two_digit_count() {
        use kuluu_render_ui::ui_font::list_text_width_px;
        // "11/50" as the Layout list draws it.
        const COUNTER_WIDTH: f32 = 32.0;
        let inner = super::super::TITLE_BOX_W - 2.0 * (1.0 + super::super::TITLE_PAD_X);
        let room = inner - super::super::TITLE_COUNTER_GAP - COUNTER_WIDTH;
        let width = list_text_width_px("Mog Safe", style::text_size::HELP.pt());
        assert!(
            !Marquee::default()
                .advance("Mog Safe", width, room, 8.0, 0.0, true)
                .1
        );
    }

    #[test]
    fn each_lane_scrolls_and_repeats_its_own_text() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|bar| {
                spawn_title(bar);
                spawn_hint(bar);
            });
        })
        .add_systems(Update, sync_repeat);
        app.update();
        let world = app.world_mut();
        let mut title = world.query_filtered::<&mut Text, With<MenuHelpTitle>>();
        title.single_mut(world).unwrap().0 = "Customization".into();
        let mut hint = world.query_filtered::<&mut Text, With<MenuHelpHint>>();
        hint.single_mut(world).unwrap().0 = "Select faculties.".into();
        app.update();
        let world = app.world_mut();
        let mut repeats = world.query_filtered::<(&Lane, &Text), With<RepeatText>>();
        let mut seen: Vec<(Lane, String)> = repeats
            .iter(world)
            .map(|(lane, text)| (*lane, text.0.clone()))
            .collect();
        seen.sort_by_key(|(lane, _)| *lane == Lane::Hint);
        assert_eq!(
            seen,
            [
                (Lane::Title, "Customization".to_string()),
                (Lane::Hint, "Select faculties.".to_string()),
            ]
        );
    }

    #[test]
    fn projection_uses_logical_pixels_and_cleans_up_hidden_and_recreated_views() {
        use std::time::Duration;
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .add_systems(Update, scroll_lanes);
        let bar = app.world_mut().spawn((MenuHelpBar, Node::default())).id();
        app.world_mut().spawn((
            Lane::Hint,
            Viewport,
            Node::default(),
            ComputedNode {
                size: Vec2::new(400.0, 30.0),
                inverse_scale_factor: 0.5,
                ..default()
            },
        ));
        app.world_mut().spawn((
            Lane::Hint,
            SourceText,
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
                Lane::Hint,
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
            .spawn((
                Lane::Hint,
                Track,
                Marquee::default(),
                UiTransform::default(),
            ))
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
            .spawn((
                Lane::Hint,
                Track,
                Marquee::default(),
                UiTransform::default(),
            ))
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
