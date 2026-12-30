//! F8, `/targetnpc` and no-target Tab and Enter pick the closest eligible actor ahead of the
//! player: on the body heading, up to 90 degrees to each side inclusive (reference record:
//! `docs/nearest-target-boundary-and-tie-reference-observations-implement-d433-w36-20261225.json`).
//! Visibility and distance follow the observed Bastok Mines trials in kuluu-next-7m8.13.3.
//! In a West Ronfaure trial the reference `/targetnpc` picked a mob ahead over a nearer one
//! beside the player (kuluu-next-f6s0.22.17).

use bevy::prelude::{Camera, GlobalTransform, Quat, Transform, Vec3};
use kuluu_render::coords::server_heading_radians;
use kuluu_render::{ffxi_to_bevy, yaw_for_heading, SceneState};
use kuluu_snapshot::{Entity, EntityKind, SceneSnapshot, Vec3 as WireVec3};

use super::actor_order::ActorOrder;

/// The reference compares the squared distance with 2500 (50 yalms).
const RANGE_SQ: f32 = 50.0 * 50.0;

/// Heights above an actor's feet that stand in for its drawn bounds: an
/// actor counts as drawn when any of them projects inside the view.
const SAMPLE_HEIGHTS: [f32; 5] = [0.0, 0.5, 1.0, 1.5, 2.0];

/// Which actors a nearest-target choice may pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Candidates {
    /// NPCs, objects, mobs and gathering points: `/targetnpc`.
    NonPlayers,
    /// F8: a monster-only pass first, then [`Candidates::NonPlayers`] without
    /// gathering points when no monster qualifies. In East Ronfaure the reference
    /// took a mob 25 yalms away over a Logging Point 1.56 yalms ahead because of
    /// the monster-first pass, while `/targetnpc` and Tab selected the point.
    F8,
    /// Every actor, PCs included: Enter with no target.
    Everyone,
    /// Monsters only: `/targetbnpc`. Each use takes the nearest again; it never
    /// steps to the next monster.
    Enemies,
    /// Other players only: `/targetpc`. With two players in view the reference
    /// picked the nearer one ahead and ignored a candidate behind the player.
    Players,
}

/// The player's position and heading byte.
#[derive(Debug, Clone, Copy)]
pub struct Viewer {
    pub pos: WireVec3,
    pub heading: u8,
    pub self_id: Option<u32>,
}

/// The actor the reference rule picks, or `None` when no actor qualifies.
/// `project` maps a world point to normalized device coordinates, and `depth`
/// gives its distance along the camera view axis. `order` breaks a tie of both
/// distance and depth.
pub fn nearest_target<F>(
    entities: &[Entity],
    order: &ActorOrder,
    viewer: Viewer,
    candidates: Candidates,
    project: F,
    depth: impl Fn(Vec3) -> f32,
) -> Option<u32>
where
    F: Fn(Vec3) -> Option<Vec3>,
{
    let pick = |monsters_only: bool| {
        let rule = PickRule::FirstTarget {
            depth: &depth,
            order,
        };
        nearest_matching(entities, viewer, &project, rule, |e| match candidates {
            Candidates::Everyone => true,
            Candidates::Players => e.kind == EntityKind::Pc,
            Candidates::Enemies => e.kind == EntityKind::Mob,
            Candidates::NonPlayers => e.kind != EntityKind::Pc,
            Candidates::F8 => {
                let kind_ok = if monsters_only {
                    e.kind == EntityKind::Mob
                } else {
                    e.kind != EntityKind::Pc
                };
                kind_ok && !e.is_gathering_point()
            }
        })
    };
    if candidates == Candidates::F8 {
        pick(true).or_else(|| pick(false))
    } else {
        pick(false)
    }
}

/// How [`nearest_matching`] bounds "ahead" and breaks an exact distance tie.
#[derive(Clone, Copy)]
enum PickRule<'a> {
    /// The observed rule of [`nearest_target`]: [`ahead_inclusive`]; on a tie the
    /// smaller view depth wins, then the earlier place in [`ActorOrder`],
    /// whatever the kind.
    FirstTarget {
        depth: &'a dyn Fn(Vec3) -> f32,
        order: &'a ActorOrder,
    },
    /// F9, whose boundary and tie are unobserved: strictly ahead, and the
    /// earliest arrival wins a tie.
    PartyMember,
}

/// The nearest actor passing `kind_ok` that is in range, ahead of the player and drawn.
fn nearest_matching<F>(
    entities: &[Entity],
    viewer: Viewer,
    project: &F,
    rule: PickRule,
    kind_ok: impl Fn(&Entity) -> bool,
) -> Option<u32>
where
    F: Fn(Vec3) -> Option<Vec3>,
{
    let origin = ffxi_to_bevy(viewer.pos);
    let forward = Quat::from_rotation_y(yaw_for_heading(viewer.heading)) * Vec3::NEG_Z;
    entities
        .iter()
        .enumerate()
        .filter(|(_, e)| Some(e.id) != viewer.self_id && e.is_cycle_candidate())
        .filter(|(_, e)| kind_ok(e))
        .filter_map(|(arrival, e)| {
            let feet = ffxi_to_bevy(e.pos);
            let offset = feet - origin;
            let dist_sq = offset.length_squared();
            let ahead = match rule {
                PickRule::FirstTarget { .. } => ahead_inclusive(viewer, e.pos),
                PickRule::PartyMember => offset.dot(forward) > 0.0,
            };
            if !(dist_sq < RANGE_SQ && ahead && drawn(feet, project)) {
                return None;
            }
            let (view_depth, tie) = match rule {
                PickRule::FirstTarget { depth, order } => (depth(feet), order.rank(e.id)),
                PickRule::PartyMember => (0.0, arrival),
            };
            Some((e.id, dist_sq, view_depth, tie))
        })
        .min_by(|a, b| {
            a.1.total_cmp(&b.1)
                .then(a.2.total_cmp(&b.2))
                .then(a.3.cmp(&b.3))
        })
        .map(|(id, ..)| id)
}

/// Whether `at` lies in the closed half-plane ahead of the player's body heading.
/// At exactly 90 degrees and on the player's own spot, the rounding of the plane's
/// offset to single precision decides, as it does in the reference. The heading
/// is [`server_heading_radians`], which reproduces every exact case of the
/// reference records.
fn ahead_inclusive(viewer: Viewer, at: WireVec3) -> bool {
    let radians = server_heading_radians(viewer.heading);
    let (sin, cos) = (f64::from(radians.sin()), f64::from(radians.cos()));
    // Wire `x` and `y` are the server's two horizontal axes.
    let along = |p: WireVec3| cos * f64::from(p.x) - sin * f64::from(p.y);
    let plane_offset = -along(viewer.pos) as f32;
    along(at) + f64::from(plane_offset) >= 0.0
}

/// The [`nearest_target`] choice for the player in `snapshot`, as seen
/// through the operator camera.
pub fn nearest_in_view(
    state: &SceneState,
    order: &ActorOrder,
    candidates: Candidates,
    camera: &Camera,
    camera_transform: &Transform,
) -> Option<u32> {
    nearest_in_view_where(state, order, candidates, camera, camera_transform, |_| true)
}

/// [`nearest_in_view`] over the actors `allowed` takes, so a refused actor does
/// not stand in front of a farther one.
pub(super) fn nearest_in_view_where(
    state: &SceneState,
    order: &ActorOrder,
    candidates: Candidates,
    camera: &Camera,
    camera_transform: &Transform,
    allowed: impl Fn(u32) -> bool,
) -> Option<u32> {
    let snapshot = &state.snapshot;
    let entities: Vec<Entity> = state
        .cursor_ignores
        .filter(snapshot)
        .iter()
        .filter(|e| allowed(e.id))
        .cloned()
        .collect();
    nearest_target(
        &entities,
        order,
        viewer_in(snapshot),
        candidates,
        camera_projection(camera, camera_transform),
        view_depth(camera_transform),
    )
}

/// The distance of a world point along the view axis of the camera at
/// `camera_transform`.
pub(super) fn view_depth(camera_transform: &Transform) -> impl Fn(Vec3) -> f32 {
    let to_view = GlobalTransform::from(*camera_transform).affine().inverse();
    move |world_pos| -to_view.transform_point3(world_pos).z
}

fn viewer_in(snapshot: &SceneSnapshot) -> Viewer {
    Viewer {
        pos: snapshot.self_pos.pos,
        heading: snapshot.self_pos.heading,
        self_id: snapshot.self_char_id,
    }
}

/// Normalized device coordinates through the reference cull window.
fn camera_projection<'a>(
    camera: &'a Camera,
    camera_transform: &Transform,
) -> impl Fn(Vec3) -> Option<Vec3> + 'a {
    let camera_global = GlobalTransform::from(*camera_transform);
    let to_view = camera_global.affine().inverse();
    move |world_pos| {
        let ndc = camera.world_to_ndc(&camera_global, world_pos);
        reference_cull_window(to_view.transform_point3(world_pos), ndc)
    }
}

/// F9: the nearest own-party member ahead of the player and drawn, among the
/// `party_ids` of the published roster. The reference selected the other
/// member of a party of two and skipped an own-party member behind the player
/// in a three-party alliance (reference observations:
/// `docs/settings-bindings-paired-observations-survey-131d-w293-20261207.json`,
/// `docs/alliance-three-client-paired-observations-20261201.json`). A solo
/// player and a party of three or more are unverified.
pub fn nearest_party_member_in_view(
    snapshot: &SceneSnapshot,
    party_ids: &[u32],
    camera: &Camera,
    camera_transform: &Transform,
) -> Option<u32> {
    nearest_matching(
        &snapshot.entities,
        viewer_in(snapshot),
        &camera_projection(camera, camera_transform),
        PickRule::PartyMember,
        |e| e.kind == EntityKind::Pc && party_ids.contains(&e.id),
    )
}

/// Whether the reference draws an actor whose feet stand at a world point, seen
/// through `camera` at `camera_transform`. Tab steps use the same test as the
/// nearest picks.
pub fn drawn_from<'a>(
    camera: &'a Camera,
    camera_transform: &Transform,
) -> impl Fn(Vec3) -> bool + 'a {
    let project = camera_projection(camera, camera_transform);
    move |feet| drawn(feet, &project)
}

/// The reference keeps drawing actors out to the screen-right side of the camera plane,
/// where a symmetric frustum would cull them (kuluu-next-7m8.13.7; the cull sweeps of
/// kuluu-next-7m8.13.3 measured about +90 degrees right and -45 left). `view` is the point
/// in camera space (looking down -Z, +X right); `ndc` is its normal projection.
fn reference_cull_window(view: Vec3, ndc: Option<Vec3>) -> Option<Vec3> {
    let in_frustum =
        ndc.is_some_and(|n| (0.0..=1.0).contains(&n.z) && n.x.abs() <= 1.0 && n.y.abs() <= 1.0);
    if in_frustum {
        return ndc;
    }
    let right_of_view = view.x > 0.0 && view.z <= 0.0;
    right_of_view.then_some(Vec3::new(1.0, 0.0, 0.5))
}

fn drawn<F>(feet: Vec3, project: &F) -> bool
where
    F: Fn(Vec3) -> Option<Vec3>,
{
    SAMPLE_HEIGHTS.iter().any(|h| {
        project(feet + Vec3::Y * h).is_some_and(|ndc| {
            (0.0..=1.0).contains(&ndc.z) && ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The order left by one update per actor, in roster order.
    fn arrived(entities: &[Entity]) -> ActorOrder {
        let mut order = ActorOrder::default();
        for listed in 1..=entities.len() {
            order.update(0, &entities[..listed], None);
        }
        order
    }

    fn pick_by_arrival<F>(
        entities: &[Entity],
        viewer: Viewer,
        candidates: Candidates,
        project: F,
        depth: impl Fn(Vec3) -> f32,
    ) -> Option<u32>
    where
        F: Fn(Vec3) -> Option<Vec3>,
    {
        nearest_target(
            entities,
            &arrived(entities),
            viewer,
            candidates,
            project,
            depth,
        )
    }

    /// An NPC at a recorded Bastok Mines position (LSB x, height, z).
    fn npc(id: u32, x: f32, height: f32, z: f32) -> Entity {
        Entity {
            id,
            act_index: 0,
            kind: EntityKind::Npc,
            name: None,
            pos: WireVec3 { x, y: z, z: height },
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

    /// The recorded Bastok Mines pose where Kuluu once picked Neigepance.
    fn viewer(heading: u8) -> Viewer {
        Viewer {
            pos: WireVec3 {
                x: 49.495,
                y: -102.412,
                z: 0.872,
            },
            heading,
            self_id: Some(1),
        }
    }

    fn flat(_: Vec3) -> f32 {
        0.0
    }

    fn bastok() -> Vec<Entity> {
        vec![
            npc(53, 46.67, 0.87, -102.31),  // Neigepance, 2.8 yalms
            npc(144, 51.71, 0.87, -109.07), // Zopago, 7.0
            npc(170, 54.16, 0.87, -96.06),  // Gerahja, 7.9
            npc(62, 61.97, 0.0, -96.02),    // Faustin, 14.0
        ]
    }

    fn everywhere(_: Vec3) -> Option<Vec3> {
        Some(Vec3::new(0.0, 0.0, 0.5))
    }

    #[test]
    fn the_bug_pose_skips_the_adjacent_npc_behind_the_player() {
        let pick = pick_by_arrival(
            &bastok(),
            viewer(232),
            Candidates::NonPlayers,
            everywhere,
            flat,
        );
        assert_eq!(pick, Some(170), "Gerahja, as the reference picked");
    }

    #[test]
    fn the_pick_follows_the_player_heading() {
        // Recorded picks: rot 128 Neigepance, rot 32 Zopago.
        for (heading, id) in [(128, 53), (32, 144)] {
            let pick = pick_by_arrival(
                &bastok(),
                viewer(heading),
                Candidates::NonPlayers,
                everywhere,
                flat,
            );
            assert_eq!(pick, Some(id), "heading {heading}");
        }
    }

    #[test]
    fn only_drawn_actors_count() {
        // Gerahja and Faustin culled: the reference took a farther NPC.
        let culled = |p: Vec3| (p.x < 53.0).then_some(Vec3::new(0.0, 0.0, 0.5));
        let mut actors = bastok();
        actors.push(npc(141, 51.53, 0.0, -83.94)); // Gregory, 18.6
        let pick = pick_by_arrival(&actors, viewer(232), Candidates::NonPlayers, culled, flat);
        assert_eq!(pick, Some(141));
        let behind_camera = |_: Vec3| Some(Vec3::new(0.0, 0.0, -0.5));
        assert_eq!(
            pick_by_arrival(
                &actors,
                viewer(232),
                Candidates::NonPlayers,
                behind_camera,
                flat
            ),
            None
        );
    }

    #[test]
    fn the_cull_window_reaches_past_the_right_edge_but_not_the_left() {
        let outside = Some(Vec3::new(3.0, 0.0, 0.9));
        let right = reference_cull_window(Vec3::new(20.0, 0.0, -2.0), outside);
        assert!(
            right.is_some_and(|n| n.x.abs() <= 1.0),
            "right of the camera"
        );
        assert_eq!(
            reference_cull_window(Vec3::new(-20.0, 0.0, -2.0), outside),
            None
        );
        assert_eq!(
            reference_cull_window(Vec3::new(20.0, 0.0, 2.0), None),
            None,
            "behind"
        );
    }

    /// With no target, Tab and Enter take the Mog House exit door only ahead of
    /// the player, even when the camera shows it
    /// (docs/mog-house-change-floors-c2s-observations-20261215.json).
    #[test]
    fn the_first_pick_takes_the_mog_house_door_only_when_faced() {
        const BEHIND: u8 = 192;
        const FACING: u8 = 64;
        let door = npc(kuluu_snapshot::MH_DOOR_NPC_ID, 0.0, -1.0, -11.15);
        let pick = |heading| {
            let viewer = Viewer {
                pos: WireVec3::default(),
                heading,
                self_id: Some(1),
            };
            pick_by_arrival(
                std::slice::from_ref(&door),
                viewer,
                Candidates::Everyone,
                everywhere,
                flat,
            )
        };
        assert_eq!(pick(BEHIND), None);
        assert_eq!(pick(FACING), Some(kuluu_snapshot::MH_DOOR_NPC_ID));
    }

    #[test]
    fn f8_skips_pcs_and_enter_counts_them() {
        let mut actors = bastok();
        // A PC 5 yalms straight ahead at heading 232.
        let mut pc = npc(7, 53.72, 0.87, -99.73);
        pc.kind = EntityKind::Pc;
        actors.push(pc);
        assert_eq!(
            pick_by_arrival(
                &actors,
                viewer(232),
                Candidates::NonPlayers,
                everywhere,
                flat
            ),
            Some(170)
        );
        assert_eq!(
            pick_by_arrival(&actors, viewer(232), Candidates::Everyone, everywhere, flat),
            Some(7)
        );
    }

    #[test]
    fn f8_prefers_a_mob_ahead_over_any_npc() {
        // Ahead is (0.845, 0.5365) in LSB x/z at heading 232; left is its perpendicular.
        let ahead = (0.845_f32, 0.5365_f32);
        let left = (-0.5365_f32, 0.845_f32);
        let at = |id: u32, kind: EntityKind, along: f32, side: f32| {
            let mut e = npc(
                id,
                49.495 + ahead.0 * along + left.0 * side,
                0.872,
                -102.412 + ahead.1 * along + left.1 * side,
            );
            e.kind = kind;
            e
        };
        // (mob along/side, npc along/side, expected id): mob 11, NPC 12.
        let cases = [
            ("equal", (6.84, 0.0), (6.84, 0.5), 11),
            ("npc_nearer", (8.34, 0.0), (6.05, 0.5), 11),
            ("mob_nearer", (6.05, 0.0), (8.34, 0.5), 11),
            ("npc_2yd_mob_7yd", (6.88, 0.0), (2.0, 1.0), 11),
            ("npc_front_mob_behind", (-1.79, 0.0), (4.79, 0.0), 12),
            ("mob_front_npc_behind", (4.79, 0.0), (-1.79, 0.0), 11),
        ];
        for (name, mob, npc_pos, want) in cases {
            let actors = [
                at(11, EntityKind::Mob, mob.0, mob.1),
                at(12, EntityKind::Npc, npc_pos.0, npc_pos.1),
            ];
            let pick = pick_by_arrival(&actors, viewer(232), Candidates::F8, everywhere, flat);
            assert_eq!(pick, Some(want), "{name}: F8");
            let single = pick_by_arrival(
                &actors,
                viewer(232),
                Candidates::NonPlayers,
                everywhere,
                flat,
            );
            let nearest = if mob.0 < 0.0 || (npc_pos.0 >= 0.0 && npc_pos.0 < mob.0) {
                12
            } else {
                11
            };
            assert_eq!(
                single,
                Some(nearest),
                "{name}: /targetnpc stays single-pass"
            );
        }
    }

    #[test]
    fn f8_skips_gathering_points_and_targetnpc_takes_them() {
        for name in [
            "Logging Point",
            "Harvesting Point",
            "Mining Point",
            "Excavation Point",
            "Clamming Point",
        ] {
            let mut point = npc(80, 53.72, 0.87, -99.73);
            point.name = Some(name.to_string());
            let mut actors = bastok();
            actors.push(point);
            let pick = |c| pick_by_arrival(&actors, viewer(232), c, everywhere, flat);
            assert_eq!(pick(Candidates::F8), Some(170), "{name}: F8");
            assert_eq!(pick(Candidates::NonPlayers), Some(80), "{name}: /targetnpc");
            assert_eq!(pick(Candidates::Everyone), Some(80), "{name}: Enter");
        }
    }

    #[test]
    fn f8_still_takes_doors_and_other_named_npcs() {
        let mut door = npc(81, 53.72, 0.87, -99.73);
        door.name = Some("Door:House".to_string());
        let mut near = npc(82, 53.0, 0.87, -99.5);
        near.name = Some("Goal Point".to_string());
        let pick = |actors: &[Entity]| {
            pick_by_arrival(actors, viewer(232), Candidates::F8, everywhere, flat)
        };
        assert_eq!(pick(&[door.clone()]), Some(81));
        assert_eq!(pick(&[door, near]), Some(82));
    }

    #[test]
    fn enter_prefers_fulchia_ahead_of_a_closer_player_behind() {
        let mut player = npc(1, 151.0, 0.0, 0.0);
        player.kind = EntityKind::Pc;
        let fulchia = npc(2, 158.52, 0.0, 0.0);
        let viewer = Viewer {
            pos: WireVec3 {
                x: 154.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            self_id: Some(3),
        };
        assert_eq!(
            pick_by_arrival(
                &[player, fulchia],
                viewer,
                Candidates::Everyone,
                everywhere,
                flat
            ),
            Some(2)
        );
    }

    #[test]
    fn mobs_count_and_fifty_yalms_is_out_of_range() {
        let mut mob = npc(9, 49.495 + 49.0, 0.872, -102.412);
        mob.kind = EntityKind::Mob;
        let mut far = npc(10, 49.495 + 50.5, 0.872, -102.412);
        far.kind = EntityKind::Npc;
        let viewer = Viewer {
            heading: 0,
            ..viewer(0)
        };
        assert_eq!(
            pick_by_arrival(
                &[far.clone(), mob],
                viewer,
                Candidates::NonPlayers,
                everywhere,
                flat
            ),
            Some(9)
        );
        assert_eq!(
            pick_by_arrival(&[far], viewer, Candidates::NonPlayers, everywhere, flat),
            None
        );
    }

    /// Two players in view (kuluu-next-1yjl.10.1): the nearer one ahead wins,
    /// a nearer one behind the player is skipped, and NPCs never count.
    #[test]
    fn players_pick_the_nearest_player_ahead_and_skip_one_behind() {
        let pc = |id: u32, x: f32| {
            let mut e = npc(id, x, 0.0, 0.0);
            e.kind = EntityKind::Pc;
            e
        };
        let viewer = Viewer {
            pos: WireVec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            self_id: Some(1),
        };
        let near_npc = npc(7, 1.0, 0.0, 0.0);
        let pick = |actors: &[Entity]| {
            pick_by_arrival(actors, viewer, Candidates::Players, everywhere, flat)
        };
        assert_eq!(pick(&[near_npc.clone(), pc(5, 18.0), pc(6, 4.0)]), Some(6));
        assert_eq!(pick(&[pc(5, 18.0), pc(6, -4.0)]), Some(5));
        assert_eq!(pick(&[near_npc, pc(6, -4.0)]), None);
    }

    /// `/targetbnpc` takes the nearest monster ahead within range and skips other
    /// kinds (docs/targetbnpc-paired-observations-20261221.json).
    #[test]
    fn enemies_pick_the_nearest_monster_ahead() {
        let of = |id: u32, kind: EntityKind, x: f32| {
            let mut e = npc(id, x, 0.0, 0.0);
            e.kind = kind;
            e
        };
        let viewer = Viewer {
            pos: WireVec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            self_id: Some(1),
        };
        let pick = |actors: &[Entity]| {
            pick_by_arrival(actors, viewer, Candidates::Enemies, everywhere, flat)
        };
        let others = [
            of(3, EntityKind::Npc, 1.0),
            of(4, EntityKind::Pc, 1.5),
            of(5, EntityKind::Pet, 2.0),
        ];
        let mut ahead = others.to_vec();
        ahead.extend([of(6, EntityKind::Mob, 12.0), of(7, EntityKind::Mob, 2.5)]);
        assert_eq!(pick(&ahead), Some(7));
        assert_eq!(pick(&[of(7, EntityKind::Mob, -2.5)]), None);
        assert_eq!(
            pick(&[of(7, EntityKind::Mob, -2.5), of(6, EntityKind::Mob, 12.0)]),
            Some(6)
        );
        assert_eq!(pick(&[of(8, EntityKind::Mob, 50.5)]), None);
        assert_eq!(pick(&others), None);
    }

    fn at_spot(x: f32, z: f32, heading: u8) -> Viewer {
        Viewer {
            pos: WireVec3 { x, y: z, z: 0.0 },
            heading,
            self_id: Some(1),
        }
    }

    /// The reference Tab first press skipped a player standing on the viewer's
    /// own spot in this pose.
    #[test]
    fn an_actor_on_the_viewer_spot_is_not_ahead() {
        let mut beside = npc(5, -432.0, 0.0, 368.0);
        beside.kind = EntityKind::Pc;
        // Heading 64 faces the server's -z.
        let ahead = npc(6, -432.0, 0.0, 360.0);
        assert_eq!(
            pick_by_arrival(
                &[beside, ahead],
                at_spot(-432.0, 368.0, 64),
                Candidates::Everyone,
                everywhere,
                flat
            ),
            Some(6)
        );
    }

    #[test]
    fn rounding_decides_an_actor_on_the_viewer_spot() {
        let (x, z) = (158.522, 164.928);
        for (heading, picked) in [(0, Some(5)), (64, None), (128, Some(5)), (192, Some(5))] {
            for candidates in [Candidates::Everyone, Candidates::NonPlayers, Candidates::F8] {
                let pick = pick_by_arrival(
                    &[npc(5, x, 0.0, z)],
                    at_spot(x, z, heading),
                    candidates,
                    everywhere,
                    flat,
                );
                assert_eq!(pick, picked, "heading {heading} {candidates:?}");
            }
        }
    }

    /// Every recorded reference first pick at exactly 90 degrees or on the
    /// viewer's own spot: viewer x and z, heading byte, actor x and z, accepted
    /// (`docs/nearest-target-boundary-and-tie-reference-observations-implement-d433-w36-20261225.json`,
    /// `docs/tab-target-collinear-tie-paired-implement-084c-w701-20261226.json`).
    #[test]
    fn every_recorded_exact_case_matches_the_reference() {
        const FULCHIA: (f32, f32) = (158.522, 164.928);
        const NHP9: (f32, f32) = (-432.0, 368.0);
        const BASTOK: (f32, f32) = (52.0, -223.5);
        const CASES: [((f32, f32), u8, (f32, f32), bool); 8] = [
            (FULCHIA, 0, FULCHIA, true),
            (FULCHIA, 64, FULCHIA, false),
            (FULCHIA, 128, FULCHIA, true),
            (FULCHIA, 192, FULCHIA, true),
            (NHP9, 64, NHP9, false),
            ((2.0, -6.5), 0, (2.0, -7.5), true),
            (BASTOK, 192, BASTOK, false),
            (BASTOK, 192, (52.0, -221.0), true),
        ];
        for ((x, z), heading, (at_x, at_z), accepted) in CASES {
            let at = WireVec3 {
                x: at_x,
                y: at_z,
                z: 0.0,
            };
            assert_eq!(
                ahead_inclusive(at_spot(x, z, heading), at),
                accepted,
                "viewer ({x}, {z}) heading {heading}, actor ({at_x}, {at_z})"
            );
        }
    }

    #[test]
    fn an_exact_equal_depth_tie_takes_the_newest_arrival_whatever_its_kind() {
        let at = |id: u32, kind: EntityKind| {
            let mut e = npc(id, 6.0, 0.0, 0.0);
            e.kind = kind;
            e
        };
        let pick = |actors: &[Entity]| {
            pick_by_arrival(
                actors,
                at_spot(0.0, 0.0, 0),
                Candidates::Everyone,
                everywhere,
                flat,
            )
        };
        let (mob, player, fixture) = (
            at(9, EntityKind::Mob),
            at(5, EntityKind::Pc),
            at(7, EntityKind::Npc),
        );
        assert_eq!(pick(&[mob.clone(), player.clone()]), Some(5));
        assert_eq!(pick(&[player.clone(), mob]), Some(9));
        assert_eq!(pick(&[player.clone(), fixture.clone()]), Some(7));
        assert_eq!(pick(&[fixture, player]), Some(5));
    }

    fn view_camera(player: Vec3, look: Vec3) -> (Camera, Transform) {
        let (camera, _) = party_camera();
        let height = Vec3::Y;
        // Far enough back that an actor 8 yalms to either side is in the frustum.
        let eye = player - look * 12.0 + height;
        let transform = Transform::from_translation(eye).looking_at(player + height, Vec3::Y);
        (camera, transform)
    }

    fn scene_at(viewer: Viewer, entities: Vec<Entity>) -> SceneSnapshot {
        let mut scene = party_scene(entities);
        scene.self_pos.pos = viewer.pos;
        scene.self_pos.heading = viewer.heading;
        scene
    }

    #[test]
    fn the_first_pick_reaches_ninety_degrees_to_each_side() {
        let viewer = at_spot(0.0, 0.0, 0);
        for distance in [3.0_f32, 8.0] {
            for degrees in [85.0_f32, 89.0, 90.0, 91.0, 95.0] {
                for side in [1.0_f32, -1.0] {
                    let (sin, cos) = degrees.to_radians().sin_cos();
                    let along = if degrees == 90.0 { 0.0 } else { distance * cos };
                    let actor = npc(5, along, 0.0, side * distance * sin);
                    let next = npc(6, 12.0, 0.0, 0.0);
                    let accepted = degrees <= 90.0;
                    // The camera along the heading, then turned to the actor's side.
                    let looks = [Vec3::X, Vec3::Z * -side];
                    for candidates in [Candidates::Everyone, Candidates::NonPlayers, Candidates::F8]
                    {
                        let case = format!("{degrees} side {side} at {distance} {candidates:?}");
                        let (camera, transform) = view_camera(Vec3::ZERO, looks[0]);
                        let scene = scene_at(viewer, vec![actor.clone(), next.clone()]);
                        let pick = nearest_in_view(
                            &in_state(&scene),
                            &arrived(&scene.entities),
                            candidates,
                            &camera,
                            &transform,
                        );
                        assert_eq!(pick, Some(if accepted { 5 } else { 6 }), "{case}");
                        let (camera, transform) = view_camera(Vec3::ZERO, looks[1]);
                        let scene = scene_at(viewer, vec![actor.clone()]);
                        let pick = nearest_in_view(
                            &in_state(&scene),
                            &arrived(&scene.entities),
                            candidates,
                            &camera,
                            &transform,
                        );
                        assert_eq!(pick, accepted.then_some(5), "turned, {case}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_range_limit_is_strictly_below_fifty_yalms() {
        let pick = |distance: f32| {
            pick_by_arrival(
                &[npc(5, distance, 0.0, 0.0)],
                at_spot(0.0, 0.0, 0),
                Candidates::Everyone,
                everywhere,
                flat,
            )
        };
        assert_eq!(pick(49.95), Some(5));
        assert_eq!(pick(50.0), None);
        assert_eq!(pick(50.05), None);
    }

    #[test]
    fn an_exact_tie_follows_the_camera_depth() {
        let viewer = at_spot(150.0, 162.0, 0);
        let player = ffxi_to_bevy(viewer.pos);
        let (left, right) = (npc(5, 154.0, 0.0, 164.0), npc(6, 154.0, 0.0, 160.0));
        for actors in [
            vec![left.clone(), right.clone()],
            vec![right.clone(), left.clone()],
        ] {
            let scene = scene_at(viewer, actors);
            // Camera yaw turns the same way as the heading byte.
            for (degrees, id) in [(19.0_f32, 5), (-16.0, 6)] {
                let (sin, cos) = degrees.to_radians().sin_cos();
                let (camera, transform) = view_camera(player, Vec3::new(cos, 0.0, sin));
                let pick = nearest_in_view(
                    &in_state(&scene),
                    &arrived(&scene.entities),
                    Candidates::Everyone,
                    &camera,
                    &transform,
                );
                assert_eq!(pick, Some(id), "camera {degrees}");
            }
        }
    }

    fn in_state(snapshot: &SceneSnapshot) -> SceneState {
        SceneState {
            snapshot: snapshot.clone(),
            ..Default::default()
        }
    }

    fn party_scene(entities: Vec<Entity>) -> SceneSnapshot {
        SceneSnapshot {
            self_char_id: Some(1),
            entities,
            ..Default::default()
        }
    }

    fn party_camera() -> (Camera, Transform) {
        let mut camera = Camera::default();
        camera.computed.clip_from_view = bevy::math::proj::perspective(1.0, 16.0 / 9.0, 0.1, 100.0);
        let transform =
            Transform::from_xyz(-5.0, 1.0, 0.0).looking_at(Vec3::new(10.0, 1.0, 0.0), Vec3::Y);
        (camera, transform)
    }

    #[test]
    fn f9_takes_the_nearest_own_party_member_ahead_in_view() {
        let mut non_party = npc(2, 1.0, 0.0, 0.0);
        non_party.kind = EntityKind::Pc;
        let mut near = npc(3, 4.0, 0.0, 0.0);
        near.kind = EntityKind::Pc;
        let mut far = npc(4, 6.0, 0.0, 0.0);
        far.kind = EntityKind::Pc;
        let mut behind = npc(5, -1.0, 0.0, 0.0);
        behind.kind = EntityKind::Pc;
        let scene = party_scene(vec![non_party, near, far, behind]);
        let (camera, transform) = party_camera();
        // The non-party player is nearer but not in the roster; the member
        // behind the player never qualifies.
        let pick = |party_ids: &[u32]| {
            nearest_party_member_in_view(&scene, party_ids, &camera, &transform)
        };
        assert_eq!(pick(&[1, 3, 4, 5]), Some(3));
        assert_eq!(pick(&[1, 4, 5]), Some(4));
        assert_eq!(pick(&[1]), None, "solo has no party member to pick");
        assert_eq!(pick(&[1, 5]), None, "behind the player");
        assert_eq!(pick(&[1, 6]), None, "no entity for the member");
    }
}
