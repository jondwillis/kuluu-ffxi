//! Where an actor's nameplate and chase-camera pivot sit, from its skeleton and model class.

use bevy::prelude::*;
use kuluu_snapshot::EntityLook;

mod body_anchor;

pub use body_anchor::{marker_anchor, AnchorLift, MarkerPoint};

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

/// A plate anchored at a joint-relative skeleton reference point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlateReferenceAnchor {
    /// Joint whose animated matrix carries the point.
    pub joint: usize,
    /// The reference's local offset, in DAT axes before scale.
    pub local: Vec3,
    /// Current point relative to the actor root in render axes, refreshed from the pose.
    pub offset: Vec3,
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
    /// The skeleton reference the actor's plate id selects when that is not the above-head
    /// reference. Only the plate text follows it; the target arrow and popups keep
    /// [`offset`](Self::offset).
    pub plate_reference: Option<PlateReferenceAnchor>,
    pub model_scale: f32,
    /// How far a mount's seat moves its rider from the actor root, in the model's own axes; the
    /// name moves along (docs/mount-size-and-seat-rule-implement-084c-w792-20261227.json).
    pub seat_shift: Vec3,
    /// How far a rider's name rises while it rides, in yalms at model scale 1; negative lowers
    /// it. Only the name follows it.
    pub name_rise: f32,
}

impl NameplateLocator {
    pub fn from_skeleton(skeleton: &ffxi_dat::skel::Skeleton, model_scale: f32) -> Self {
        Self::from_skeleton_with_plate_reference(
            skeleton,
            model_scale,
            ffxi_dat::scheduler::DEFAULT_PLATE_REFERENCE,
        )
    }

    /// The locator of an actor whose routine stage 0x9F set plate reference id `plate_reference`.
    /// A joint in the table above keeps its recorded joint anchor.
    pub fn from_skeleton_with_plate_reference(
        skeleton: &ffxi_dat::skel::Skeleton,
        model_scale: f32,
        plate_reference: u8,
    ) -> Self {
        let mut locator = Self::from_skeleton_above_head(skeleton, model_scale);
        if nameplate_anchor_joint(&skeleton.id).is_none()
            && plate_reference != ffxi_dat::scheduler::DEFAULT_PLATE_REFERENCE
        {
            locator.plate_reference =
                Self::reference_anchor(skeleton, model_scale, plate_reference);
        }
        locator
    }

    fn from_skeleton_above_head(skeleton: &ffxi_dat::skel::Skeleton, model_scale: f32) -> Self {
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
            plate_reference: None,
            root_attached: skeleton
                .reference_at(ffxi_dat::skel::standard_position::ABOVE_HEAD)
                .is_some_and(|r| r.index == 0),
            model_scale,
            seat_shift: Vec3::ZERO,
            name_rise: MOUNTED_ANCHOR_RISE,
        }
    }
}

impl NameplateLocator {
    /// Skeleton reference `id` in the bind pose. `None` when the skeleton has no such reference.
    fn reference_anchor(
        skeleton: &ffxi_dat::skel::Skeleton,
        model_scale: f32,
        id: u8,
    ) -> Option<PlateReferenceAnchor> {
        let reference = skeleton.reference_at(usize::from(id))?;
        let bind = ffxi_actor::skeleton_instance::reference_bind_position(
            skeleton,
            usize::from(id),
            Vec3::splat(model_scale),
        )?;
        Some(PlateReferenceAnchor {
            joint: reference.index,
            local: Vec3::from_array(reference.position_offset),
            offset: Vec3::new(bind.x, -bind.y, -bind.z),
        })
    }
}

/// Where the plate text hangs: the actor's plate reference point when its routine set one, else
/// [`nameplate_anchor`].
pub fn plate_anchor(
    model: &Transform,
    locator: Option<&NameplateLocator>,
    mounted: bool,
) -> Option<Vec3> {
    match locator?.plate_reference {
        Some(reference) => {
            Some(model.translation + model.rotation * (reference.offset * model.scale))
        }
        None => name_anchor(model, locator, mounted),
    }
}

/// The above-head anchor of an actor's name. A rider's name rises by its mount's own amount
/// ([`NameplateLocator::name_rise`]).
pub fn name_anchor(
    model: &Transform,
    locator: Option<&NameplateLocator>,
    mounted: bool,
) -> Option<Vec3> {
    let rise = locator?.name_rise;
    raised_anchor(model, locator, mounted.then_some(rise))
}

/// The rise of a chair sitter's name, in yalms at model scale 1
/// (docs/mounted-name-rise-static-read-implement-084c-w798-20261227.json).
pub const CHAIR_NAME_RISE: f32 = 0.5;

/// `anchor` raised for a character that its status byte seats on a chair. The reference tests
/// the chair run alone (docs/mounted-name-rise-static-read-implement-084c-w798-20261227.json),
/// so `/sit` raises nothing.
pub fn chair_name_anchor(anchor: Vec3, locator: Option<&NameplateLocator>, animation: u8) -> Vec3 {
    if ffxi_proto::decode::animation::chair_index(animation).is_none() {
        return anchor;
    }
    anchor + Vec3::Y * CHAIR_NAME_RISE * locator.map_or(1.0, |locator| locator.model_scale)
}

/// The rise of a rider's anchor on a chocobo, and of its name on a mount whose rider pose is 0
/// or 6 (docs/mount-size-and-seat-rule-implement-084c-w792-20261227.json). The target arrow and
/// popups use it on every mount.
pub const MOUNTED_ANCHOR_RISE: f32 = 1.3;

pub fn nameplate_anchor(
    model: &Transform,
    locator: Option<&NameplateLocator>,
    mounted: bool,
) -> Option<Vec3> {
    raised_anchor(model, locator, mounted.then_some(MOUNTED_ANCHOR_RISE))
}

fn raised_anchor(
    model: &Transform,
    locator: Option<&NameplateLocator>,
    rise: Option<f32>,
) -> Option<Vec3> {
    let locator = locator?;
    let mut offset = locator.offset?;
    if let Some(rise) = rise.filter(|_| locator.root_attached) {
        offset.y += rise * locator.model_scale;
    }
    if locator.anchor_joint.is_some() {
        return Some(model.translation + model.rotation * (offset * model.scale));
    }
    Some(model.translation + (offset + model.rotation * locator.seat_shift) * model.scale)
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

/// The pivot height of a rider: the same share of its span, without the on-foot cap
/// (docs/chase-pivot-mounted-span-static-read-implement-084c-w661-20261226.json).
#[inline]
pub fn riding_anchor_bias_y(span: f32) -> f32 {
    span * ANCHOR_SPAN_SCALE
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

/// The 16 Luopan models, one for each element and side (files 53145..53160).
/// The reference draws no overhead name over them, for the owner or any other observer,
/// although the server sends no name-hide flag. Targeting is unaffected
/// (docs/luopan-nameplate-reference-observations-20261221.md).
pub fn model_is_luopan(look: Option<&EntityLook>) -> bool {
    matches!(
        look,
        Some(
            EntityLook::Standard { modelid }
                | EntityLook::Appearance { modelid }
                | EntityLook::InitializedAppearance { modelid }
        ) if (0xb22..=0xb31).contains(modelid)
    )
}

/// Whether the model alone withholds another actor's overhead name.
///
/// `server_look` is the look an event replaced, or `None` when the drawn `look`
/// is the server's own. The model class counts from the server's look: an actor
/// that arrived with a nameless model stays nameless in the look and name an
/// event gives it, and one that arrived with an ordinary model is named
/// (docs/event36-nameplate-rule-static-research-implement-084c-w164-20261224.json).
pub fn model_withholds_overhead_name(
    look: Option<&EntityLook>,
    server_look: Option<&EntityLook>,
) -> bool {
    model_suppresses_name(server_look.or(look)) || model_is_luopan(look)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luopan_models_withhold_the_overhead_name_but_not_the_target_gauge() {
        for modelid in 2850..=2865 {
            for look in [
                EntityLook::Standard { modelid },
                EntityLook::Appearance { modelid },
                EntityLook::InitializedAppearance { modelid },
            ] {
                assert!(model_is_luopan(Some(&look)), "{modelid}");
                assert!(
                    model_withholds_overhead_name(Some(&look), None),
                    "{modelid}"
                );
                assert!(!model_suppresses_name(Some(&look)), "{modelid}");
            }
        }
        for modelid in [0, 337, 2849, 2866] {
            let look = EntityLook::Standard { modelid };
            assert!(
                !model_withholds_overhead_name(Some(&look), None),
                "{modelid}"
            );
        }
        assert!(model_withholds_overhead_name(
            Some(&EntityLook::Standard { modelid: 0x32 }),
            None
        ));
        assert!(!model_is_luopan(None));
    }

    /// Event 36 of zone 261 gives the original Ygnas and the alter ego the same
    /// model. The first arrived as model 52, the second as model 2714.
    #[test]
    fn an_event_look_keeps_the_server_model_class_for_the_overhead_name() {
        let standard = |modelid| EntityLook::Standard { modelid };
        let withheld = |look, server| model_withholds_overhead_name(Some(&look), Some(&server));
        assert!(withheld(standard(2706), standard(52)), "the original Ygnas");
        assert!(withheld(standard(2716), standard(52)), "a maid");
        assert!(!withheld(standard(2706), standard(2714)), "the alter ego");
        assert!(
            !withheld(standard(52), standard(2714)),
            "an event's own nameless model does not count"
        );
    }

    #[test]
    fn model_1154_reference_47_is_joint_1_plus_one_and_a_half_up() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(2454) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let dir = ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes);
        let Some(skeleton) = dir.collect_skeletons().into_iter().next() else {
            return;
        };
        let r2 = skeleton.reference_at(2).expect("reference 2");
        assert_eq!((r2.index, r2.position_offset), (0, [0.0; 3]));
        let r47 = skeleton.reference_at(47).expect("reference 47");
        assert_eq!((r47.index, r47.position_offset), (1, [0.0, -1.5, 0.0]));
        let locator = NameplateLocator::from_skeleton_with_plate_reference(&skeleton, 1.0, 47);
        let anchor = locator.plate_reference.expect("reference anchor");
        assert_eq!((anchor.joint, anchor.local), (1, Vec3::new(0.0, -1.5, 0.0)));
        let default = NameplateLocator::from_skeleton(&skeleton, 1.0);
        assert_eq!(default.plate_reference, None);
        assert_eq!(default.offset, locator.offset);
    }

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

    #[test]
    fn only_a_chair_status_raises_a_sitters_name_by_the_riders_scale() {
        use ffxi_proto::decode::animation::{HEALING, NONE, SIT, SITCHAIR_FIRST, SITCHAIR_LAST};
        const SCALE: f32 = 0.5;
        let locator = NameplateLocator {
            offset: None,
            root_attached: true,
            anchor_joint: None,
            plate_reference: None,
            model_scale: SCALE,
            seat_shift: Vec3::ZERO,
            name_rise: MOUNTED_ANCHOR_RISE,
        };
        let anchor = Vec3::new(1.0, 2.0, 3.0);
        let raised = anchor + Vec3::Y * CHAIR_NAME_RISE * SCALE;
        for chair in [SITCHAIR_FIRST, SITCHAIR_LAST] {
            assert_eq!(chair_name_anchor(anchor, Some(&locator), chair), raised);
        }
        for standing in [NONE, SIT, HEALING, SITCHAIR_FIRST - 1, SITCHAIR_LAST + 1] {
            assert_eq!(chair_name_anchor(anchor, Some(&locator), standing), anchor);
        }
    }

    #[test]
    fn only_the_name_takes_the_mounts_own_rise() {
        const ROOT_HEIGHT: f32 = 2.0;
        const SCALE: f32 = 0.5;
        const RISE: f32 = -0.4;
        let locator = NameplateLocator {
            offset: Some(Vec3::Y * ROOT_HEIGHT),
            root_attached: true,
            anchor_joint: None,
            plate_reference: None,
            model_scale: SCALE,
            seat_shift: Vec3::ZERO,
            name_rise: RISE,
        };
        let model = Transform::default();
        let height = |anchor: Option<Vec3>| anchor.unwrap().y;
        for (mounted, name, other) in [
            (false, ROOT_HEIGHT, ROOT_HEIGHT),
            (
                true,
                ROOT_HEIGHT + RISE * SCALE,
                ROOT_HEIGHT + MOUNTED_ANCHOR_RISE * SCALE,
            ),
        ] {
            let anchor = plate_anchor(&model, Some(&locator), mounted);
            assert!((height(anchor) - name).abs() < 1e-6, "mounted={mounted}");
            let anchor = nameplate_anchor(&model, Some(&locator), mounted);
            assert!((height(anchor) - other).abs() < 1e-6, "mounted={mounted}");
        }
    }
}
