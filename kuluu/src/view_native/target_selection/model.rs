//! Target selection contracts: requests, nearest-key mapping, and the Tab cycle order.
//!
//! The plugin's input and apply systems own the messages and the current-target
//! resource. This module holds the typed requests and the pure cycle policy so
//! another selector can replace the baseline without forking the candidate list.

use bevy::math::Affine3A;
use bevy::prelude::{GlobalTransform, Message, Transform, Vec3};
use kuluu_render::input_mode::SubTargetAction;
use kuluu_render::{Action, InputMode};
use kuluu_snapshot::Entity as WireEntity;

/// Which way a target cycle request walks the shared candidate order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CycleDirection {
    Forward,
    Backward,
}

/// The target a nearest-selection key asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NearestPick {
    /// A row of the own party list, counted from zero: zero is the player.
    PartyRow(usize),
    /// The player, from the F7 key.
    SelfActor,
    /// The nearest on-screen non-player, as F8 and F10 select.
    NearestNpc,
    /// The nearest own-party member ahead of the player in view, as F9 selects.
    NearestPartyMember,
    /// The leader of an allied party window, counted from one: one is F11 and
    /// two is F12.
    AlliedPartyLeader(usize),
    /// Enter with no target: the nearest actor ahead of the player in view.
    Enter,
}

/// What one targeting input asks the target owner to do this frame.
#[derive(Message, Debug, Clone)]
pub enum TargetRequest {
    /// Drop the current target.
    Clear,
    /// Walk the shared Tab candidate order one step.
    Cycle(CycleDirection),
    /// Pick a nearest candidate from a targeting key or Enter.
    Nearest(NearestPick),
    /// Step along the on-screen targets in d-pad direction.
    DpadStep(super::super::dpad_target::TargetStep),
    /// Take the actor with this id. The control surface has already checked it.
    Select(u32),
    /// Open the sub-target confirm step for an action, optionally narrowed.
    SubTargetStart {
        action: SubTargetAction,
        filter: Option<u16>,
        return_to: Box<InputMode>,
    },
}

/// The targeting keys in resolution order when several arrive in one frame.
pub const TARGET_KEYS: [Action; 13] = [
    Action::TargetSelf,
    Action::TargetParty2,
    Action::TargetParty3,
    Action::TargetParty4,
    Action::TargetParty5,
    Action::TargetParty6,
    Action::TargetSelfF7,
    Action::TargetNearestNpc,
    Action::ChordTargetNpc,
    Action::TargetNearestNpcF10,
    Action::TargetNearestPartyMember,
    Action::TargetAlliedPartyLeader,
    Action::TargetSecondAlliedPartyLeader,
];

impl NearestPick {
    /// The pick a targeting key makes, or `None` for any other action.
    pub fn from_action(action: Action) -> Option<Self> {
        match action {
            Action::TargetSelf => Some(Self::PartyRow(0)),
            Action::TargetParty2 => Some(Self::PartyRow(1)),
            Action::TargetParty3 => Some(Self::PartyRow(2)),
            Action::TargetParty4 => Some(Self::PartyRow(3)),
            Action::TargetParty5 => Some(Self::PartyRow(4)),
            Action::TargetParty6 => Some(Self::PartyRow(5)),
            Action::TargetSelfF7 => Some(Self::SelfActor),
            Action::TargetNearestNpc | Action::ChordTargetNpc | Action::TargetNearestNpcF10 => {
                Some(Self::NearestNpc)
            }
            Action::TargetNearestPartyMember => Some(Self::NearestPartyMember),
            Action::TargetAlliedPartyLeader => Some(Self::AlliedPartyLeader(1)),
            Action::TargetSecondAlliedPartyLeader => Some(Self::AlliedPartyLeader(2)),
            _ => None,
        }
    }
}

/// Candidates farther than this from the camera eye, in yalms, are out of a Tab step.
pub(super) const CYCLE_RANGE_YALMS: f32 = 50.0;

/// The largest screen-key gap a Tab step accepts. An actor farther than this
/// from every neighbour in key units cannot be reached by stepping.
const CYCLE_MAX_KEY_GAP: f32 = 3600.0;

/// The camera a Tab step orders candidates from.
#[derive(Clone, Copy)]
pub struct CycleCamera<'a> {
    /// World to camera view space. The camera looks down -Z, with +X to screen right.
    pub to_view: Affine3A,
    /// The zoom focal length in reference units: 350 by default, 242 to 900 with zoom.
    pub focal: f32,
    /// Whether the reference draws an actor whose feet stand at a world point.
    pub drawn: &'a dyn Fn(Vec3) -> bool,
}

impl<'a> CycleCamera<'a> {
    pub fn new(camera_transform: &Transform, focal: f32, drawn: &'a dyn Fn(Vec3) -> bool) -> Self {
        Self {
            to_view: GlobalTransform::from(*camera_transform).affine().inverse(),
            focal,
            drawn,
        }
    }

    /// The left-to-right screen key of `world`. A depth under one yalm counts
    /// as one. A current target behind the camera keys as if mirrored in front;
    /// the reference ring never contains such an actor, so that case is unobserved.
    pub(super) fn key(&self, world: Vec3) -> f32 {
        let view = self.to_view.transform_point3(world);
        self.focal * view.x / view.z.abs().max(1.0)
    }

    fn in_range(&self, world: Vec3) -> bool {
        self.to_view.transform_point3(world).length() < CYCLE_RANGE_YALMS
    }
}

/// The Tab candidates with their screen keys, in roster order. Every actor kind
/// counts. A candidate must be drawn and within range of the camera eye. The
/// reference draws actors past the right screen edge, so those count too.
fn keyed_candidates(
    entities: &[WireEntity],
    self_id: Option<u32>,
    camera: &CycleCamera,
) -> Vec<(u32, f32)> {
    entities
        .iter()
        .filter(|e| Some(e.id) != self_id && e.is_cycle_candidate())
        .filter_map(|e| {
            let feet = kuluu_render::ffxi_to_bevy(e.pos);
            // The reference's Tab reaches the Mog House exit door from the room
            // centre although it stands behind the default camera, between the
            // Moogle and itself (docs/mog-house-exit-destinations-observations-20261215.json).
            let shown = e.id == kuluu_snapshot::MH_DOOR_NPC_ID || (camera.drawn)(feet);
            (shown && camera.in_range(feet)).then(|| (e.id, camera.key(feet)))
        })
        .collect()
}

/// The candidate one strict key step from `from_key`, skipping `from_id`.
/// The nearest key wins; at an equal key the earlier roster entry wins.
fn key_step(
    candidates: &[(u32, f32)],
    from_id: u32,
    from_key: f32,
    direction: CycleDirection,
) -> Option<(u32, f32)> {
    let mut best: Option<(u32, f32)> = None;
    let mut best_gap = CYCLE_MAX_KEY_GAP;
    for &(id, key) in candidates {
        let gap = match direction {
            CycleDirection::Forward => key - from_key,
            CycleDirection::Backward => from_key - key,
        };
        if id != from_id && gap > 0.0 && gap < best_gap {
            best_gap = gap;
            best = Some((id, key));
        }
    }
    best
}

/// The Tab candidates in left-to-right screen order, for the cycle debug panel.
pub fn tab_cycle_order(
    entities: &[WireEntity],
    self_id: Option<u32>,
    camera: &CycleCamera,
) -> Vec<u32> {
    let mut keyed = keyed_candidates(entities, self_id, camera);
    keyed.sort_by(|a, b| a.1.total_cmp(&b.1));
    keyed.into_iter().map(|(id, _)| id).collect()
}

/// One Tab or Shift+Tab step from the current target, following the reference
/// rule in `docs/tab-target-cycle-reference-spec-20261221.md`.
///
/// No cycle list is kept: each press steps from where the current target is
/// on screen now. Forward takes the next actor to the right, backward the next
/// to the left. Past the end the step wraps to the far end of the chain it can
/// reach. With no current target, or no step either way, `first_pick` decides.
pub fn tab_cycle_step(
    entities: &[WireEntity],
    self_id: Option<u32>,
    current: Option<u32>,
    camera: &CycleCamera,
    direction: CycleDirection,
    first_pick: impl FnOnce() -> Option<u32>,
) -> Option<u32> {
    let current = current.and_then(|id| entities.iter().find(|e| e.id == id));
    let Some(current) = current else {
        return first_pick();
    };
    let candidates = keyed_candidates(entities, self_id, camera);
    let start = (
        current.id,
        camera.key(kuluu_render::ffxi_to_bevy(current.pos)),
    );
    if let Some((id, _)) = key_step(&candidates, start.0, start.1, direction) {
        return Some(id);
    }
    let back = match direction {
        CycleDirection::Forward => CycleDirection::Backward,
        CycleDirection::Backward => CycleDirection::Forward,
    };
    let mut reached = None;
    let mut from = start;
    while let Some(next) = key_step(&candidates, from.0, from.1, back) {
        reached = Some(next.0);
        from = next;
    }
    reached.or_else(first_pick)
}

pub(crate) const CYCLE_NDC_X_LIMIT: f32 = 1.1;

pub(crate) const CYCLE_NDC_Y_LIMIT: f32 = 1.6;

pub(crate) const TAB_SAMPLE_HEIGHTS: [f32; 5] = [0.0, 0.5, 1.0, 1.5, 2.0];

#[cfg(test)]
mod tests {
    use bevy::prelude::{Transform, Vec3};
    use kuluu_snapshot::{Entity, EntityKind, Vec3 as WireVec3};

    use super::{tab_cycle_order, tab_cycle_step, CycleCamera, CycleDirection};

    const FOCAL: f32 = 350.0;

    /// An actor `ahead` yalms in front of the camera and `right` yalms to its
    /// right. The camera stands at the origin and looks along wire +y.
    fn actor(id: u32, kind: EntityKind, right: f32, ahead: f32) -> Entity {
        Entity {
            id,
            act_index: 0,
            kind,
            name: None,
            pos: WireVec3 {
                x: right,
                y: ahead,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    fn mob(id: u32, right: f32, ahead: f32) -> Entity {
        actor(id, EntityKind::Mob, right, ahead)
    }

    /// Drawn like the reference: in front of the camera, out to 45 degrees on
    /// the left and to the camera plane on the right.
    fn drawn(p: Vec3) -> bool {
        p.z < 0.0 && -p.x <= -p.z
    }

    fn camera() -> CycleCamera<'static> {
        CycleCamera::new(&Transform::IDENTITY, FOCAL, &drawn)
    }

    fn step(entities: &[Entity], current: Option<u32>, direction: CycleDirection) -> Option<u32> {
        tab_cycle_step(entities, Some(99), current, &camera(), direction, || {
            Some(1000)
        })
    }

    fn walk(entities: &[Entity], start: u32, direction: CycleDirection, n: usize) -> Vec<u32> {
        let mut current = Some(start);
        (0..n)
            .map(|_| {
                current = step(entities, current, direction);
                current.unwrap()
            })
            .collect()
    }

    #[test]
    fn the_camera_looks_along_wire_y_with_wire_x_to_the_right() {
        let cam = camera();
        let right = kuluu_render::ffxi_to_bevy(mob(1, 5.0, 10.0).pos);
        let left = kuluu_render::ffxi_to_bevy(mob(2, -5.0, 10.0).pos);
        assert!((cam.key(right) - FOCAL * 0.5).abs() < 1e-3);
        assert!((cam.key(left) + FOCAL * 0.5).abs() < 1e-3);
    }

    #[test]
    fn tab_steps_left_to_right_and_wraps_to_the_left_end() {
        // Nearest first would give 2, 1, 3; the screen order is 1, 2, 3.
        let entities = vec![mob(2, 4.0, 5.0), mob(1, -6.0, 20.0), mob(3, 9.0, 10.0)];
        assert_eq!(
            walk(&entities, 1, CycleDirection::Forward, 4),
            vec![2, 3, 1, 2]
        );
    }

    #[test]
    fn shift_tab_walks_the_same_order_in_reverse() {
        let entities = vec![mob(2, 4.0, 5.0), mob(1, -6.0, 20.0), mob(3, 9.0, 10.0)];
        assert_eq!(
            walk(&entities, 1, CycleDirection::Backward, 4),
            vec![3, 2, 1, 3]
        );
    }

    /// The three hares of the West Ronfaure trial in
    /// docs/gamepad-dpad-left-right-target-order-observations-implement-3471-w201-20261221.json:
    /// id 62 at 22 degrees left, 60 at 4 degrees left, 61 at 18 degrees right.
    #[test]
    fn tab_orders_by_angle_not_distance_and_wraps_both_ways() {
        let entities = vec![
            mob(61, 2.93, 9.03),
            mob(60, -0.98, 14.01),
            mob(62, -2.02, 5.0),
        ];
        assert_eq!(
            walk(&entities, 62, CycleDirection::Forward, 4),
            vec![60, 61, 62, 60]
        );
        assert_eq!(
            walk(&entities, 62, CycleDirection::Backward, 4),
            vec![61, 60, 62, 61]
        );
    }

    #[test]
    fn every_actor_kind_is_a_candidate_but_not_the_player() {
        let entities = vec![
            actor(1, EntityKind::Pc, -3.0, 10.0),
            actor(2, EntityKind::Npc, -1.0, 10.0),
            actor(3, EntityKind::Mob, 1.0, 10.0),
            actor(4, EntityKind::Pet, 3.0, 10.0),
            actor(99, EntityKind::Pc, 0.0, 10.0),
        ];
        assert_eq!(
            tab_cycle_order(&entities, Some(99), &camera()),
            [1, 2, 3, 4]
        );
    }

    #[test]
    fn an_actor_behind_the_camera_is_out_of_the_ring() {
        let entities = vec![mob(1, -2.0, 10.0), mob(2, 1.0, -10.0), mob(3, 2.0, 10.0)];
        assert_eq!(walk(&entities, 1, CycleDirection::Forward, 2), vec![3, 1]);
    }

    #[test]
    fn the_mog_house_exit_door_is_in_the_ring_from_behind_the_camera() {
        let door = mob(kuluu_snapshot::MH_DOOR_NPC_ID, 1.0, -3.0);
        let entities = vec![mob(1, 0.0, 10.0), door];
        assert_eq!(
            step(&entities, Some(1), CycleDirection::Forward),
            Some(kuluu_snapshot::MH_DOOR_NPC_ID)
        );
    }

    #[test]
    fn only_drawn_actors_are_in_the_ring() {
        // Mob 2 is drawn far to the right; mob 3 is as far left and is not drawn.
        let entities = vec![mob(1, 0.0, 10.0), mob(2, 10.0, 2.0), mob(3, -10.0, 2.0)];
        assert_eq!(tab_cycle_order(&entities, None, &camera()), [1, 2]);
    }

    #[test]
    fn the_range_is_fifty_yalms_from_the_camera_eye() {
        let entities = vec![mob(1, 0.0, 10.0), mob(2, 1.0, 49.0), mob(3, 2.0, 51.0)];
        assert_eq!(tab_cycle_order(&entities, None, &camera()), [1, 2]);
    }

    #[test]
    fn a_key_gap_of_3600_or_more_is_not_stepped() {
        // Just in front of the camera the depth counts as one yalm: key 350 * 11 = 3850.
        let entities = vec![mob(1, 0.0, 10.0), mob(2, 11.0, 0.5)];
        assert_eq!(
            step(&entities, Some(1), CycleDirection::Forward),
            Some(1000)
        );
    }

    #[test]
    fn equal_keys_never_step_to_each_other() {
        let entities = vec![mob(1, 1.0, 10.0), mob(2, 2.0, 20.0)];
        assert_eq!(
            step(&entities, Some(1), CycleDirection::Forward),
            Some(1000)
        );
    }

    /// Port Bastok, player at (52, -223.5) with heading 192, a second PC on
    /// that spot and the Ancestry Moogle 2.5 yalms straight beyond. The camera
    /// behind a server-set heading is turned a little off that line, so the
    /// moogle keys left of the PC and a step reaches both, as in the reference
    /// (`docs/tab-target-collinear-tie-paired-implement-084c-w701-20261226.json`).
    #[test]
    fn an_actor_straight_behind_a_pc_on_the_player_spot_keys_left_of_it() {
        const SELF: u32 = 13;
        const SECOND_PC: u32 = 20;
        const MOOGLE: u32 = 17_744_239;
        const OPOSSUM: u32 = 17_744_184;
        const MOCORHO: u32 = 17_743_941;
        const DIST: f32 = 4.0;
        const PITCH: f32 = 0.359;
        let at = |id, kind, x, y| {
            let mut e = actor(id, kind, x, y);
            e.pos.z = 8.5;
            e
        };
        let entities = vec![
            at(SELF, EntityKind::Pc, 52.0, -223.5),
            at(SECOND_PC, EntityKind::Pc, 52.0, -223.5),
            at(MOOGLE, EntityKind::Npc, 52.0, -221.0),
            at(OPOSSUM, EntityKind::Npc, 42.141, -183.762),
            at(MOCORHO, EntityKind::Npc, 73.079, -183.717),
        ];
        let anchor = kuluu_render::ffxi_to_bevy(entities[0].pos) + Vec3::Y;
        let yaw = kuluu_render::yaw_for_server_heading(192);
        let eye = anchor
            + Vec3::new(yaw.sin(), 0.0, yaw.cos()) * (DIST * PITCH.cos())
            + Vec3::Y * (DIST * PITCH.sin());
        let everywhere = |_: Vec3| true;
        let pose = Transform::from_translation(eye).looking_at(anchor, Vec3::Y);
        let cam = CycleCamera::new(&pose, FOCAL, &everywhere);
        let key = |i: usize| cam.key(kuluu_render::ffxi_to_bevy(entities[i].pos));
        assert!(key(2) < key(1), "moogle {} PC {}", key(2), key(1));
        let forward = |from| {
            tab_cycle_step(
                &entities,
                Some(SELF),
                Some(from),
                &cam,
                CycleDirection::Forward,
                || None,
            )
        };
        assert_eq!(forward(OPOSSUM), Some(MOOGLE));
        assert_eq!(forward(MOOGLE), Some(SECOND_PC));
        assert_eq!(forward(SECOND_PC), Some(MOCORHO));
    }

    #[test]
    fn no_current_target_uses_the_first_press_pick() {
        let entities = vec![mob(1, 0.0, 10.0)];
        assert_eq!(step(&entities, None, CycleDirection::Forward), Some(1000));
        assert_eq!(
            step(&entities, Some(7), CycleDirection::Forward),
            Some(1000)
        );
    }

    #[test]
    fn the_only_candidate_is_reached_by_the_wrap() {
        let entities = vec![mob(1, 0.0, 10.0), mob(2, -3.0, 10.0)];
        assert_eq!(step(&entities, Some(1), CycleDirection::Forward), Some(2));
    }

    #[test]
    fn the_camera_pose_decides_the_order() {
        // Turned to face wire +x, the actor ahead of the old view is on the left.
        let everywhere = |_: Vec3| true;
        let cam = CycleCamera::new(
            &Transform::IDENTITY.looking_to(Vec3::X, Vec3::Y),
            FOCAL,
            &everywhere,
        );
        let entities = vec![mob(1, 10.0, 3.0), mob(2, 10.0, -3.0)];
        assert_eq!(tab_cycle_order(&entities, None, &cam), [1, 2]);
    }
}
