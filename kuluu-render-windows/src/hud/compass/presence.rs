//! The compass's way in and out: over 0.4 s it grows, brightens and unwinds a half turn, and
//! leaves the same way back (docs/charts/hud-animation-timing.md, "Compass hide and show").

use std::f32::consts::PI;

use bevy::prelude::*;

use super::{CompassLabel, CompassRose, DOT_NEUTRAL_TINT};
use crate::hud::chrome::{fade_paint, FadePaint};
use crate::hud::item_screen::set_display;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_ui::byte_space_ui::ByteSpaceUiQuad;

/// One way of the transition: 24 units of a sixtieth of a second.
const TRANSITION_SECS: f32 = 24.0 / ROUTINE_FPS;
const TURN: f32 = PI;
/// Keeps a sum of frame times from ending a transition one frame late.
const ROUNDING_SECS: f32 = 1e-4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Shown,
    Closing,
    Hidden,
    Opening,
}

/// Where the compass is between hidden and shown. A cluster without one appears and leaves
/// at once.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct CompassPresence {
    phase: Phase,
    /// Seconds of the running transition.
    elapsed: f32,
}

impl CompassPresence {
    /// A transition that has started runs to its end, whatever `away` does meanwhile.
    pub(crate) fn step(&mut self, away: bool, dt: f32) {
        let end = match self.phase {
            Phase::Shown | Phase::Hidden => {
                let next = match (self.phase, away) {
                    (Phase::Shown, true) => Phase::Closing,
                    (Phase::Hidden, false) => Phase::Opening,
                    _ => return,
                };
                *self = Self {
                    phase: next,
                    elapsed: 0.0,
                };
                return;
            }
            Phase::Closing => Phase::Hidden,
            Phase::Opening => Phase::Shown,
        };
        self.elapsed += dt;
        if self.elapsed >= TRANSITION_SECS - ROUNDING_SECS {
            *self = Self {
                phase: end,
                elapsed: 0.0,
            };
        }
    }

    /// Leaves without a transition.
    pub(crate) fn cut(&mut self) {
        *self = Self {
            phase: Phase::Hidden,
            elapsed: 0.0,
        };
    }

    /// Keeps a compass that is not on its way out at the start of its way in.
    pub(crate) fn wait_to_open(&mut self) {
        if matches!(self.phase, Phase::Shown | Phase::Opening) {
            *self = Self {
                phase: Phase::Opening,
                elapsed: 0.0,
            };
        }
    }

    pub(crate) fn hidden(self) -> bool {
        self.phase == Phase::Hidden
    }

    /// The compass's size and opacity, from 0 hidden to 1 shown.
    pub(crate) fn level(self) -> f32 {
        let done = (self.elapsed / TRANSITION_SECS).min(1.0);
        match self.phase {
            Phase::Shown => 1.0,
            Phase::Closing => 1.0 - done,
            Phase::Hidden => 0.0,
            Phase::Opening => done,
        }
    }
}

/// Places the cluster. `covered` is whether another surface takes its place: the cluster then
/// leaves the flow at once and draws there until it is `gone`.
pub(crate) fn place(
    node: &mut Mut<Node>,
    visibility: &mut Mut<Visibility>,
    covered: bool,
    gone: bool,
) {
    set_display(node, !(covered && gone));
    let position = if covered {
        PositionType::Absolute
    } else {
        PositionType::Relative
    };
    if node.position_type != position {
        node.position_type = position;
    }
    visibility.set_if_neq(if gone {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    });
}

/// The level that the compass draws at. A compass without a [`CompassPresence`] is shown.
pub(super) fn drawn_level(presence: &Query<&CompassPresence>) -> f32 {
    presence.single().map_or(1.0, |presence| presence.level())
}

/// The camera facing that the compass draws for at `level`: a hidden compass stands a half
/// turn clockwise of its place.
pub(super) fn turned(facing: Vec2, level: f32) -> Vec2 {
    if level >= 1.0 {
        return facing;
    }
    Vec2::from_angle(-TURN * (1.0 - level)).rotate(facing)
}

/// Dims the rose and the letters. The dots take the level in their own strength; the clock,
/// the weather icon and the tracking arrow keep full strength until the compass is gone.
pub(in crate::hud) fn fade_compass(
    mut commands: Commands,
    presence: Query<&CompassPresence>,
    mut dimmed: Local<bool>,
    parts: Query<Entity, Or<(With<CompassRose>, With<CompassLabel>)>>,
    children: Query<&Children>,
    mut paints: Query<FadePaint>,
    mut faces: Query<&mut ByteSpaceUiQuad, With<CompassRose>>,
) {
    let level = drawn_level(&presence);
    if level >= 1.0 && !*dimmed {
        return;
    }
    *dimmed = level < 1.0;
    let nodes: Vec<Entity> = parts
        .iter()
        .flat_map(|part| std::iter::once(part).chain(children.iter_descendants(part)))
        .collect();
    fade_paint(&mut commands, nodes, &mut paints, level);
    for mut face in &mut faces {
        let tint = face_tint(level);
        if face.tint_argb != tint {
            face.tint_argb = tint;
        }
    }
}

/// The neutral tint with its alpha byte at `level`.
fn face_tint(level: f32) -> u32 {
    let alpha = ((DOT_NEUTRAL_TINT >> 24) as f32 * level) as u32;
    (alpha << 24) | (DOT_NEUTRAL_TINT & 0x00ff_ffff)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::item_screen::{
        yield_compass_and_clock, CompassClockCluster, CoversCompassClock,
    };
    use kuluu_render_ui::hud_hide::{CompassHides, HudHidden};
    use kuluu_render_ui::input_mode::InputMode;

    const RATES: [f32; 3] = [15.0, 30.0, 60.0];

    #[test]
    fn the_transition_takes_the_same_time_at_every_frame_rate() {
        for rate in RATES {
            let mut presence = CompassPresence::default();
            for away in [true, false] {
                presence.step(away, 1.0 / rate);
                let start = if away { 1.0 } else { 0.0 };
                assert_eq!(presence.level(), start, "{rate} fps");
                let frames = (TRANSITION_SECS * rate).round() as u32;
                for frame in 1..frames {
                    presence.step(away, 1.0 / rate);
                    let done = frame as f32 / rate / TRANSITION_SECS;
                    let want = if away { 1.0 - done } else { done };
                    assert!(
                        (presence.level() - want).abs() < 1e-3,
                        "{rate} fps, frame {frame}"
                    );
                }
                presence.step(away, 1.0 / rate);
                assert_eq!(presence.level(), 1.0 - start, "{rate} fps");
                assert_eq!(presence.hidden(), away, "{rate} fps");
            }
        }
    }

    #[test]
    fn a_started_transition_completes_before_the_next_one() {
        let mut presence = CompassPresence::default();
        presence.step(true, 0.0);
        presence.step(true, 0.1);
        let part = presence.level();
        presence.step(false, 0.1);
        assert!(presence.level() < part, "still closing");
        presence.step(false, TRANSITION_SECS);
        assert!(presence.hidden());
        presence.step(false, 0.1);
        presence.step(false, 0.1);
        assert!(presence.level() > 0.0 && presence.level() < 1.0);
    }

    #[test]
    fn a_cut_leaves_at_once_and_comes_back_with_the_transition() {
        let mut presence = CompassPresence::default();
        presence.cut();
        assert!(presence.hidden());
        assert_eq!(presence.level(), 0.0);
        presence.step(false, 0.1);
        presence.step(false, 0.1);
        assert!((presence.level() - 0.1 / TRANSITION_SECS).abs() < 1e-3);
    }

    #[test]
    fn a_compass_that_waits_opens_from_nothing() {
        let mut presence = CompassPresence::default();
        presence.wait_to_open();
        assert!(!presence.hidden(), "the clock stays");
        assert_eq!(presence.level(), 0.0);
        presence.step(false, 0.1);
        assert!(presence.level() > 0.0);

        presence.cut();
        presence.wait_to_open();
        assert!(presence.hidden());
    }

    #[test]
    fn the_half_turn_unwinds_as_the_compass_opens() {
        let facing = Vec2::NEG_Y;
        assert_eq!(turned(facing, 1.0), facing);
        assert!((turned(facing, 0.0) + facing).length() < 1e-5);
        // Half way out, north has gone a quarter turn clockwise, from the top to the right.
        let north = super::super::radar_offset(turned(facing, 0.5), Vec2::NEG_Y);
        assert!((north - Vec2::X).length() < 1e-5, "{north}");
    }

    #[test]
    fn the_face_tint_dims_only_its_alpha_byte() {
        assert_eq!(face_tint(1.0), DOT_NEUTRAL_TINT);
        assert_eq!(face_tint(0.5), 0x4080_8080);
        assert_eq!(face_tint(0.0), 0x0080_8080);
    }

    /// A cluster with a transition, one cover, and a clock that gives 0.1 s a frame.
    fn moving_cluster() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.insert_resource(InputMode::World)
            .init_resource::<HudHidden>()
            .insert_resource(Time::<()>::default())
            .add_systems(Update, yield_compass_and_clock);
        let world = app.world_mut();
        let cluster = world
            .spawn((
                CompassClockCluster,
                CompassPresence::default(),
                Node::default(),
            ))
            .id();
        let cover = world
            .spawn((
                CoversCompassClock,
                Node {
                    display: Display::None,
                    ..default()
                },
            ))
            .id();
        (app, cluster, cover)
    }

    fn frames(app: &mut App, count: u32) {
        for _ in 0..count {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_millis(100));
            app.update();
        }
    }

    /// Whether the cluster takes layout space, and whether it draws.
    fn placed(app: &App, cluster: Entity) -> (bool, bool) {
        let world = app.world();
        let node = world.get::<Node>(cluster).unwrap();
        let flex = node.display == Display::Flex;
        (
            flex && node.position_type == PositionType::Relative,
            flex && world.get::<Visibility>(cluster) == Some(&Visibility::Inherited),
        )
    }

    #[test]
    fn a_shrinking_cluster_gives_its_place_to_the_cover_at_once() {
        let (mut app, cluster, cover) = moving_cluster();
        frames(&mut app, 1);
        assert_eq!(placed(&app, cluster), (true, true));

        app.world_mut().get_mut::<Node>(cover).unwrap().display = Display::Flex;
        frames(&mut app, 1);
        assert_eq!(placed(&app, cluster), (false, true));
        frames(&mut app, 5);
        assert_eq!(placed(&app, cluster), (false, false));

        app.world_mut().get_mut::<Node>(cover).unwrap().display = Display::None;
        frames(&mut app, 2);
        assert_eq!(placed(&app, cluster), (true, true));
    }

    #[test]
    fn the_compass_returns_only_when_every_reason_has_gone() {
        let (mut app, cluster, cover) = moving_cluster();
        let set = |app: &mut App, event, full_log| {
            *app.world_mut().get_mut::<CompassHides>(cluster).unwrap() =
                CompassHides { event, full_log };
        };
        set(&mut app, true, true);
        app.world_mut().get_mut::<Node>(cover).unwrap().display = Display::Flex;
        frames(&mut app, 6);
        assert_eq!(placed(&app, cluster), (false, false));

        app.world_mut().get_mut::<Node>(cover).unwrap().display = Display::None;
        frames(&mut app, 6);
        assert_eq!(
            placed(&app, cluster),
            (true, false),
            "its place stays empty"
        );
        set(&mut app, false, true);
        frames(&mut app, 6);
        assert_eq!(placed(&app, cluster), (true, false));
        set(&mut app, false, false);
        frames(&mut app, 6);
        assert_eq!(placed(&app, cluster), (true, true));
    }

    #[test]
    fn a_zone_change_cuts_the_compass_and_arrival_opens_it() {
        let (mut app, cluster, _) = moving_cluster();
        frames(&mut app, 1);
        app.world_mut().resource_mut::<HudHidden>().zone_load = true;
        frames(&mut app, 1);
        assert_eq!(placed(&app, cluster), (true, false));
        app.world_mut().resource_mut::<HudHidden>().zone_load = false;
        frames(&mut app, 2);
        let level = app.world().get::<CompassPresence>(cluster).unwrap().level();
        assert!(level > 0.0 && level < 1.0);
    }
}
