//! The event head look: the point an event talk or look state aims an actor's head at.
//!
//! Talk start (0x1E, 0x4A, 0x79 sub 0 and 1) aims the talker's head at a point on the listener's
//! skeleton, and 0x79 sub 2 aims it at a point the event gives as two angles. A release (0x7B or
//! event end) returns the head to its usual look-at target. The state comes from
//! [`kuluu_snapshot::EventActorFlags`]; the head turn itself reuses the actor's look-at weight,
//! chase and bend in `ffxi_actor_render`.
//!
//! Static reading of the pinned reference (docs/event-0x7b-148-static-survey-8d0c-w119-20261209.json
//! and docs/event-vm-talk-start-stop-variant-spec-impl-131d-i13-20261208.json): while a talk or look
//! bit is set, the per-actor frame update writes the look point into the model and sets a model bit.
//! The head-pose pass then takes that point in place of the face target. It skips the status-byte
//! and target-type gates, but a LockLookAt task still holds the look off. The positional release
//! test, the weight ramp and the chase apply as for the face target.

use bevy::math::{Quat, Vec3};
use kuluu_snapshot::EventActorFlags;

/// One unit of the 0x79 sub 2 angles: 1/4096 turn. The reference scales both stored words by
/// `±2π/4096` before it adds them to the actor's rotation.
const LOOK_ANGLE_RADIANS_PER_UNIT: f32 = std::f32::consts::TAU / 4096.0;

/// How far ahead of the actor the 0x79 sub 2 look point sits: the reference rotates the vector
/// `(10, 0, 0)` by the actor's rotation plus the two angles.
const LOOK_AT_POINT_DISTANCE: f32 = 10.0;

/// What an actor's event state aims its head at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventLookTarget {
    /// Talk: the listener's skeleton point with index `point`.
    Listener { id: u32, point: usize },
    /// Look toward a point given by angles in 1/4096 turn.
    Angles { pitch: i16, yaw: i16 },
}

/// The event look target `flags` hold, if any. A talk word that is negative as an i16 names no
/// skeleton point; [`EventHeadLook::advance`] then uses the fallback point.
pub(crate) fn event_look_target(flags: &EventActorFlags) -> Option<EventLookTarget> {
    if flags.talking {
        Some(EventLookTarget::Listener {
            id: flags.talk_listener,
            point: usize::from(flags.talk_word),
        })
    } else if flags.looking_at_point {
        Some(EventLookTarget::Angles {
            pitch: flags.look_pitch,
            yaw: flags.look_yaw,
        })
    } else {
        None
    }
}

/// The 0x79 sub 2 look point in the actor's pose space (forward `+X`, up `-Y`).
///
/// The reference turns `(10, 0, 0)` about Z by `-pitch` units, then about Y by `yaw` units, on
/// top of the actor's own rotation. The head pass removes the actor's yaw again, so only the two
/// angles stay. A positive pitch raises the point, since up is `-Y`. Kuluu holds no actor roll
/// or tilt, so it treats both as 0.
pub(crate) fn look_at_point_pose(pitch: i16, yaw: i16) -> Vec3 {
    let tilt = -f32::from(pitch) * LOOK_ANGLE_RADIANS_PER_UNIT;
    let turn = f32::from(yaw) * LOOK_ANGLE_RADIANS_PER_UNIT;
    LOOK_AT_POINT_DISTANCE
        * Vec3::new(
            tilt.cos() * turn.cos(),
            tilt.sin(),
            -tilt.cos() * turn.sin(),
        )
}

/// The world point the event state aims one actor's head at, held across frames.
#[derive(Debug, Clone, Default)]
pub(crate) struct EventHeadLook {
    held: Option<Vec3>,
}

impl EventHeadLook {
    /// This frame's event look point in world space, or `None` to use the usual look-at target.
    ///
    /// `listener_point` is the listener's skeleton point in world space when the listener is
    /// posed. When it is missing during talk, the last point stays: the reference then clears
    /// the talk bits but not the model's look bit, so the head keeps its last target until a
    /// release. `pose_rotation` and `actor_world` place a 0x79 sub 2 point the same way
    /// `look_point_actor_local` takes it back out.
    pub(crate) fn advance(
        &mut self,
        target: Option<EventLookTarget>,
        listener_point: Option<Vec3>,
        pose_rotation: Quat,
        actor_world: Vec3,
    ) -> Option<Vec3> {
        self.held = match target {
            None => None,
            Some(EventLookTarget::Listener { .. }) => listener_point.or(self.held),
            Some(EventLookTarget::Angles { pitch, yaw }) => {
                Some(actor_world + pose_rotation * look_at_point_pose(pitch, yaw))
            }
        };
        self.held
    }

    pub(crate) fn reset(&mut self) {
        self.held = None;
    }

    /// The head look pace while this state holds: an event point keeps retail's world-held, slower
    /// chase, so the head trails the listener while the speaker walks.
    pub(crate) fn pace(&self) -> crate::ffxi_actor_render::HeadLookPace {
        if self.held.is_some() {
            crate::ffxi_actor_render::HeadLookPace::Event
        } else {
            crate::ffxi_actor_render::HeadLookPace::Face
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTENER: u32 = 0x0106_6284;

    fn talking(word: u16) -> EventActorFlags {
        let mut flags = EventActorFlags::default();
        flags.assign(
            kuluu_snapshot::EventActorFlag::Talk {
                word,
                listener: LISTENER,
            },
            true,
        );
        flags
    }

    #[test]
    fn talk_aims_at_the_listener_point_the_word_names() {
        assert_eq!(
            event_look_target(&talking(6)),
            Some(EventLookTarget::Listener {
                id: LISTENER,
                point: 6
            })
        );
    }

    #[test]
    fn look_at_point_carries_its_angles_and_release_clears_the_target() {
        let mut flags = talking(6);
        flags.assign(
            kuluu_snapshot::EventActorFlag::LookAtPoint { pitch: 12, yaw: -7 },
            true,
        );
        assert_eq!(
            event_look_target(&flags),
            Some(EventLookTarget::Angles { pitch: 12, yaw: -7 })
        );
        flags.assign(kuluu_snapshot::EventActorFlag::TalkStopped, true);
        assert_eq!(event_look_target(&flags), None);
    }

    /// Zero angles look straight ahead; a quarter turn of yaw (1024 units) turns the point onto
    /// `-Z`, and 1024 units of pitch raise it straight up (`-Y`).
    #[test]
    fn look_at_point_angles_turn_the_ahead_vector() {
        let close = |a: Vec3, b: Vec3| (a - b).length() < 1e-4;
        assert!(close(look_at_point_pose(0, 0), Vec3::X * 10.0));
        assert!(close(look_at_point_pose(0, 1024), Vec3::NEG_Z * 10.0));
        assert!(close(look_at_point_pose(1024, 0), Vec3::NEG_Y * 10.0));
        assert!(close(look_at_point_pose(-1024, 0), Vec3::Y * 10.0));
    }

    /// A 0x79 sub 2 point placed with the pose rotation comes back out unchanged through the
    /// inverse rotation the head look applies.
    #[test]
    fn look_at_point_round_trips_through_the_pose_rotation() {
        let rotation = Quat::from_rotation_y(0.7) * Quat::from_rotation_x(std::f32::consts::PI);
        let actor = Vec3::new(3.0, 1.0, -2.0);
        let mut look = EventHeadLook::default();
        let world = look
            .advance(
                Some(EventLookTarget::Angles {
                    pitch: 100,
                    yaw: 300,
                }),
                None,
                rotation,
                actor,
            )
            .unwrap();
        let local = rotation.inverse() * (world - actor);
        assert!((local - look_at_point_pose(100, 300)).length() < 1e-4);
    }

    /// The talk look follows the listener, keeps the last point while the listener is not posed,
    /// and drops it on release.
    #[test]
    fn talk_look_holds_the_last_listener_point_until_release() {
        let target = Some(EventLookTarget::Listener {
            id: LISTENER,
            point: 6,
        });
        let mut look = EventHeadLook::default();
        let at = |look: &mut EventHeadLook, target, point| {
            look.advance(target, point, Quat::IDENTITY, Vec3::ZERO)
        };
        assert_eq!(at(&mut look, target, None), None);
        let point = Vec3::new(1.0, 2.0, 3.0);
        assert_eq!(at(&mut look, target, Some(point)), Some(point));
        assert_eq!(at(&mut look, target, None), Some(point));
        assert_eq!(at(&mut look, None, Some(point)), None);
        assert_eq!(at(&mut look, target, None), None);
    }

    /// The event pace applies only while an event point is held.
    #[test]
    fn the_event_pace_follows_the_held_point() {
        use crate::ffxi_actor_render::HeadLookPace;
        let mut look = EventHeadLook::default();
        assert_eq!(look.pace(), HeadLookPace::Face);
        let target = Some(EventLookTarget::Listener {
            id: LISTENER,
            point: 6,
        });
        look.advance(target, Some(Vec3::X), Quat::IDENTITY, Vec3::ZERO);
        assert_eq!(look.pace(), HeadLookPace::Event);
        look.advance(None, Some(Vec3::X), Quat::IDENTITY, Vec3::ZERO);
        assert_eq!(look.pace(), HeadLookPace::Face);
    }
}
