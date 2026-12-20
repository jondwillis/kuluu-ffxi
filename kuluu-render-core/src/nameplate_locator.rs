//! Where an actor's nameplate and chase-camera pivot sit, from its skeleton and model class.

use bevy::prelude::*;
use kuluu_snapshot::EntityLook;

/// Skeletons whose nameplate hangs on a joint, not on the above-head reference.
///
/// Observed once, on the Mhaura Laughing Bison sign (NPC DAT 2615, kuluu-next-fk50.110): the
/// reference draws the label just over the Galka head, while the above-head reference (joint 0,
/// 2.6 up) lands on the board centre. Joint 41 is the head-top joint of the Galka chain in the
/// bind pose (2.14 up, behind the board); joint 28, tried before, is a hip-level joint 1.07 up.
/// The general rule is unrecorded.
///
/// Om'yovra (model 1148, NPC DAT 2448, skeleton `ufo `, kuluu-next-w7r7.5): the reference draws
/// the plate about 3 yalms up, on the hanging centre tentacle. The above-head reference there is
/// joint 0 with a zero offset, the ground under the mob. Joint 18 of the centre chain sits 1.68
/// up in the bind pose and the idle pose lifts the chain about 1 yalm. Joint 16 drew the plate
/// about 1.8 yalms too high. Measured from one frame pair, to about 0.5 yalm.
const NAMEPLATE_ANCHOR_JOINTS: &[(&str, usize)] = &[("kan-", 41), ("ufo ", 18)];

/// Rise of a joint-anchored nameplate above its joint, in yalms at model scale 1.
///
/// The paired re-trial (docs/retrial-fk50110-nameplate-anchor-implement-cc5-p18-20261207.json)
/// put the label centre 46 px under the Galka head top, where the reference centre sits about
/// 0.15 Galka heights over it. The gap is about 0.23 Galka heights, about 0.5 yalm.
pub const JOINT_NAMEPLATE_RISE: f32 = 0.5;

fn nameplate_anchor_joint(id: &ffxi_dat::datid::DatId) -> Option<usize> {
    let name = id.as_str();
    NAMEPLATE_ANCHOR_JOINTS
        .iter()
        .find_map(|&(skeleton, joint)| (skeleton == name).then_some(joint))
}

#[derive(Component, Clone, Copy, Debug)]
pub struct NameplateLocator {
    pub offset: Option<Vec3>,
    pub root_attached: bool,
    /// Joint the offset follows. Its sub-model stands off the root and is posed by animation,
    /// so [`track_joint_nameplate_offsets`](kuluu_render_actors::ffxi_actor_render::track_joint_nameplate_offsets)
    /// refreshes the offset from the pose, and the offset turns with the actor's heading. The
    /// above-head reference sits on the root axis and does not.
    pub anchor_joint: Option<usize>,
    pub model_scale: f32,
}

impl NameplateLocator {
    pub fn from_skeleton(skeleton: &ffxi_dat::skel::Skeleton, model_scale: f32) -> Self {
        let scale = Vec3::splat(model_scale);
        let anchor_joint = nameplate_anchor_joint(&skeleton.id);
        let joint_offset = anchor_joint.and_then(|joint| {
            ffxi_actor::skeleton_instance::nameplate_joint_offset(skeleton, joint, scale)
        });
        let offset = joint_offset
            .or_else(|| ffxi_actor::skeleton_instance::nameplate_locator_offset(skeleton, scale))
            .map(|p| Vec3::new(p.x, -p.y, -p.z));
        let offset = match anchor_joint.and(joint_offset) {
            Some(_) => offset.map(|o| o + Vec3::Y * JOINT_NAMEPLATE_RISE * model_scale),
            None => offset,
        };
        Self {
            offset,
            anchor_joint: joint_offset.and(anchor_joint),
            root_attached: skeleton
                .reference_at(ffxi_dat::skel::standard_position::ABOVE_HEAD)
                .is_some_and(|r| r.index == 0),
            model_scale,
        }
    }
}

// research/XIClient/src/XIClient/source/World/Actor/SkeletalMeshActor.cpp::GetElem,
// root-bone chocobo branch. Other mount/chair policies remain separate parity work.
pub const MOUNTED_ANCHOR_RISE: f32 = 1.3;

pub fn nameplate_anchor(
    model: &Transform,
    locator: Option<&NameplateLocator>,
    mounted: bool,
) -> Option<Vec3> {
    let locator = locator?;
    let mut offset = locator.offset?;
    if mounted && locator.root_attached {
        offset.y += MOUNTED_ANCHOR_RISE * locator.model_scale;
    }
    if locator.anchor_joint.is_some() {
        return Some(model.translation + model.rotation * (offset * model.scale));
    }
    Some(model.translation + offset * model.scale)
}

/// Retail's chase-camera pivot-height law (`FFXiMain.dll retail-2026-09`, RVAs
/// `0x1F3A2..0x1F446`): the followed actor's skeleton box (vt+0x3CC, read as
/// `ffxi_dat::skel::Skeleton::height_span`) supplies a vertical span, capped at `2.5` (compare
/// against .rdata 0x329ea0, imm store at 0x1F3CC) when actor predicate vt+0x14C holds (ported as
/// always-on, its identity is [I]); the pivot sits span × `0.6` (.rdata 0x329a30) above the feet.
pub const ANCHOR_MAX_SPAN: f32 = 2.5;
pub const ANCHOR_SPAN_SCALE: f32 = 0.6;

#[inline]
pub fn anchor_bias_y(h_span: f32) -> f32 {
    h_span.min(ANCHOR_MAX_SPAN) * ANCHOR_SPAN_SCALE
}

/// Actor height assumed while an actor has no measured size.
pub const FALLBACK_ACTOR_HEIGHT: f32 = 2.3;

/// Some NPC model classes suppress overhead names and target gauges independently of server flags.
/// The entity can remain visible and targetable.
pub fn model_suppresses_name(look: Option<&EntityLook>) -> bool {
    let Some(
        EntityLook::Standard { modelid }
        | EntityLook::Appearance { modelid }
        | EntityLook::InitializedAppearance { modelid },
    ) = look
    else {
        return false;
    };
    matches!(modelid,
        0x32..=0x3b | 0x974..=0x978 | 0x737..=0x746 | 0x9ba..=0x9be |
        0x3c0..=0x3c9 | 0x32e..=0x331 | 0x979..=0x97d | 0x9bf..=0x9c3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omyovra_skeleton_anchors_its_plate_on_the_centre_tentacle() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(2448) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let dir = ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes);
        let Some(skeleton) = dir.collect_skeletons().into_iter().next() else {
            return;
        };
        let locator = NameplateLocator::from_skeleton(&skeleton, 1.0);
        assert_eq!(locator.anchor_joint, Some(18));
        let offset = locator.offset.expect("joint offset");
        assert!(
            (offset.y - (1.68 + JOINT_NAMEPLATE_RISE)).abs() < 0.1,
            "plate height {}",
            offset.y
        );
    }
}
