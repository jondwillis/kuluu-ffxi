//! The anchor values that a routine sets on its actor
//! (docs/charts/effects-stages-and-commands-ignored.md, "Body stages").

use bevy::prelude::*;

use super::{nameplate_anchor, NameplateLocator};

/// The skeleton reference that the target arrow points at, from stage 0x9E. Without it the arrow
/// takes the above-head anchor.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct MarkerPoint {
    pub reference: u8,
    /// The model root that ran the stage. The point ends with that model.
    pub root: Entity,
    /// The posed point relative to the root, in render axes before the root's scale.
    pub offset: Option<Vec3>,
}

/// Raises the name and the target arrow of an actor, from stage 0xB4.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct AnchorLift {
    /// Yalms up, whatever the size of the actor.
    pub rise: f32,
    pub frames_left: f32,
    /// The routine that ran the stage.
    pub routine: u64,
}

impl AnchorLift {
    /// `anchor` raised by the actor's lift, when it has one.
    pub fn raise(lift: Option<&Self>, anchor: Vec3) -> Vec3 {
        anchor + Vec3::Y * lift.map_or(0.0, |lift| lift.rise)
    }
}

/// The point the target arrow hangs over.
pub fn marker_anchor(
    model: &Transform,
    locator: Option<&NameplateLocator>,
    mounted: bool,
    point: Option<&MarkerPoint>,
    lift: Option<&AnchorLift>,
) -> Option<Vec3> {
    let anchor = match point.and_then(|point| point.offset) {
        Some(offset) => model.translation + model.rotation * (offset * model.scale),
        None => nameplate_anchor(model, locator, mounted)?,
    };
    Some(AnchorLift::raise(lift, anchor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marker_takes_its_reference_point_and_the_unscaled_lift() {
        let model = Transform::from_xyz(10.0, 1.0, 0.0).with_scale(Vec3::splat(2.0));
        let point = MarkerPoint {
            reference: 30,
            root: Entity::PLACEHOLDER,
            offset: Some(Vec3::Y * 3.0),
        };
        let lift = AnchorLift {
            rise: 1.5,
            frames_left: 600.0,
            routine: 1,
        };
        let anchor = |point, lift| marker_anchor(&model, None, false, Some(point), lift);
        assert_eq!(anchor(&point, None), Some(Vec3::new(10.0, 7.0, 0.0)));
        assert_eq!(anchor(&point, Some(&lift)), Some(Vec3::new(10.0, 8.5, 0.0)));
        let bare = MarkerPoint {
            offset: None,
            ..point
        };
        assert_eq!(anchor(&bare, Some(&lift)), None, "no point and no locator");
    }
}
