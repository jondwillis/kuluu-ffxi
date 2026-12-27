use std::collections::HashMap;

use crate::actor_visibility::ActorVisibility;
use bevy::ecs::system::SystemParam;
use bevy::light::FogVolume;
use bevy::picking::Pickable;
use bevy::prelude::*;
use ffxi_actor::ground_tilt::{status_box_index, STATUS_BOXES};
use kuluu_snapshot::EntityKind;

use kuluu_render_core::components::{
    CurrRenderPos, IsSelf, LookComp, MorphIn, PrevRenderPos, WorldEntity,
};
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::graphics_settings::GraphicsSettings;
use kuluu_render_core::snapshot::SceneState;

pub use crate::self_facing::{
    self_terrain_facing_system, self_visual_yaw_system, SelfFacingHistory, SelfFacingMode,
    SelfFacingPlugin, SelfTerrainFacingSystems,
};
pub use kuluu_render_core::coords::{ffxi_to_bevy, heading_to_quat, mzb_to_bevy};
pub use kuluu_render_core::nameplate_locator::{NameplateLocator, JOINT_NAMEPLATE_RISE};
pub use kuluu_render_core::target_state::{LastTalkTarget, Target, TrackedEntities};

#[derive(Resource)]
pub struct HitboxAssets {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
}

impl HitboxAssets {
    pub fn new(meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) -> Self {
        Self {
            mesh: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
            material: materials.add(StandardMaterial {
                base_color: Color::NONE,
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            }),
        }
    }
}

#[inline]
pub fn entity_visual_height(kind: EntityKind) -> f32 {
    match kind {
        EntityKind::Pc => 2.0 * (0.35 + 1.9),
        EntityKind::Pet => 2.0 * (0.4 + 0.6),

        EntityKind::Mob => 1.1,
        _ => 2.0 * (0.5 + 1.4),
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct BakedActor {
    pub min_mesh_y: f32,

    pub actor_height: f32,

    /// The skeleton's authored height span (`ffxi_dat::skel::Skeleton::height_span`), when the actor was
    /// built from one that carries it.
    pub skeleton_span: Option<f32>,

    /// The span that replaces [`Self::skeleton_span`] while the actor rides, from
    /// [`crate::riding_camera::sync_riding_camera_span`]. `None` on foot.
    pub riding_span: Option<f32>,
}

/// The pivot height over the actor's feet: from its riding span while it rides, else from its
/// skeleton's span, else from its measured mesh extent when it was built without one.
#[inline]
pub fn third_person_anchor_y(baked: Option<&BakedActor>) -> f32 {
    if let Some(span) = baked.and_then(|b| b.riding_span) {
        return kuluu_render_core::nameplate_locator::riding_anchor_bias_y(span);
    }
    kuluu_render_core::nameplate_locator::anchor_bias_y(
        baked
            .map(|b| b.skeleton_span.unwrap_or(b.actor_height))
            .unwrap_or(kuluu_render_core::nameplate_locator::FALLBACK_ACTOR_HEIGHT),
    )
}

/// Authored standing-camera input. Camera policy applies eye scaling and stance rules.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct StandingCameraLocator {
    /// Scaled rise above the root; absent for unsupported or malformed locators.
    pub rise: Option<f32>,
}

impl StandingCameraLocator {
    pub fn from_skeleton(skeleton: &ffxi_dat::skel::Skeleton, model_scale: f32) -> Self {
        let rise = skeleton
            .reference_at(ffxi_dat::skel::standard_position::STANDING_CAMERA)
            .filter(|reference| reference.index == 0 && !skeleton.joints.is_empty())
            .filter(|reference| {
                reference
                    .position_offset
                    .iter()
                    .all(|value| value.is_finite())
            })
            .filter(|_| model_scale.is_finite() && model_scale > 0.0)
            .map(|reference| -reference.position_offset[1] * model_scale)
            .filter(|rise| rise.is_finite() && *rise > 0.0);
        Self { rise }
    }
}

/// Skeleton reference slot the actor-contact size reads (retail locator 44).
pub const CONTACT_SIZE_LOCATOR: usize = 44;

/// Factor from the xz length of locator 44 to the contact size.
pub const CONTACT_SIZE_FACTOR: f32 = 0.8;

/// An actor's body-contact size: 0.8 times the xz distance from the actor root to its skeleton's
/// locator 44 in the bind pose, scaled with the model. A skeleton may put the locator on a limb joint
/// with no offset, so the joint chain counts (kuluu-next-0cy.39). Two actors block each other
/// when their distance is below the sum of their sizes. Absent for a skeleton without that locator.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactSizeLocator {
    pub size: Option<f32>,
}

impl ContactSizeLocator {
    pub fn from_skeleton(skeleton: &ffxi_dat::skel::Skeleton, model_scale: f32) -> Self {
        let size = Some(model_scale)
            .filter(|scale| scale.is_finite() && *scale > 0.0)
            .and_then(|scale| {
                ffxi_actor::skeleton_instance::reference_bind_position(
                    skeleton,
                    CONTACT_SIZE_LOCATOR,
                    Vec3::splat(scale),
                )
            })
            .map(|p| p.x.hypot(p.z) * CONTACT_SIZE_FACTOR)
            .filter(|size| size.is_finite());
        Self { size }
    }
}

/// The boxes the ground shadow of an actor is sized from. The server status picks one of the
/// skeleton's authored boxes, whatever the pose
/// (docs/monster-model-draws-implement-c399-w66-20261224.json).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct ShadowCaster {
    /// The corners of each status box in the wire entity's space at the model scale; absent
    /// without that authored box.
    boxes: [Option<[Vec3; 8]>; STATUS_BOXES],
    /// A model of at most one triangle casts no shadow.
    pub casts_nothing: bool,
}

impl ShadowCaster {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_skeleton(skeleton: &ffxi_dat::skel::Skeleton, model_scale: f32) -> Self {
        // Authored boxes are in model space, before the quarter turn that the root joint gives a pose.
        let basis = kuluu_render_gfx::skeleton_instance::pc_pivot_rotation();
        let boxes = std::array::from_fn(|index| {
            let b = skeleton.bounding_boxes.get(index)?;
            let corners = box_corners(
                Vec3::new(b.x_min, b.y_min, b.z_min),
                Vec3::new(b.x_max, b.y_max, b.z_max),
            )
            .map(|corner| basis * (corner * model_scale));
            corners.iter().all(|c| c.is_finite()).then_some(corners)
        });
        Self {
            boxes,
            casts_nothing: false,
        }
    }

    /// The same boxes for an owner whose transform maps the model's own space
    /// into the world, as a placed prop's does, where a wire entity's holds the
    /// model below a root turned by the basis.
    pub fn in_model_space(self) -> Self {
        let turn = kuluu_render_core::coords::ffxi_to_bevy_basis().inverse();
        Self {
            boxes: self
                .boxes
                .map(|b| b.map(|corners| corners.map(|corner| turn * corner))),
            ..self
        }
    }

    /// The corners that size the shadow of an actor with this server status.
    pub fn corners(&self, server_status: u8) -> Option<[Vec3; 8]> {
        self.boxes[status_box_index(server_status)]
    }

    pub fn with_triangles(self, triangles: usize) -> Self {
        Self {
            casts_nothing: triangles <= 1,
            ..self
        }
    }
}

/// The eight corners of the box between two opposite ones.
pub fn box_corners(a: Vec3, b: Vec3) -> [Vec3; 8] {
    std::array::from_fn(|i| {
        Vec3::new(
            if i & 1 == 0 { a.x } else { b.x },
            if i & 2 == 0 { a.y } else { b.y },
            if i & 4 == 0 { a.z } else { b.z },
        )
    })
}

/// The wire roots carry these, and no mesh on the root draws them (kuluu-next-ewrp).
#[derive(Resource)]
pub struct EntityMaterials {
    pub pc: Handle<StandardMaterial>,
    pub self_pc: Handle<StandardMaterial>,
    pub npc: Handle<StandardMaterial>,
    pub mob: Handle<StandardMaterial>,
    pub pet: Handle<StandardMaterial>,
    pub other: Handle<StandardMaterial>,

    pub aggro: Handle<StandardMaterial>,

    pub mob_claimed_self: Handle<StandardMaterial>,

    pub mob_claimed_other: Handle<StandardMaterial>,

    /// Fully transparent stand-in for a placeholder orb whose owner must not be
    /// drawn (Flags1.InvisFlag). Shared, so blanking an orb is a handle swap,
    /// not a per-entity asset.
    pub invis_orb: Handle<StandardMaterial>,
}

#[derive(Component)]
pub struct Aggroing;

/// Present once [`setup_world`] has set up the scene that entities spawn into.
#[derive(Resource)]
pub struct EntityMesh;

pub fn should_clear_target(id: Option<u32>, entities: &[kuluu_snapshot::Entity]) -> bool {
    let Some(id) = id else {
        return false;
    };
    match entities.iter().find(|e| e.id == id) {
        None => true,
        Some(e) => !e.is_targetable(),
    }
}

pub fn auto_clear_target_system(
    state: Res<SceneState>,
    mut target: ResMut<Target>,
    mut lock_on: ResMut<kuluu_render_core::lock_on::LockOn>,
) {
    let entities = &state.snapshot.entities;
    // The reference releases the target when the own character is defeated
    // and draws no Target box or lock marker while it is K.O.
    // (kuluu-next-ewrr.1).
    let self_defeated = kuluu_render_core::snapshot::is_dead(&state);
    // `/hidetrust` can hide the actor that is already the target.
    let lost =
        |id| should_clear_target(id, entities) || state.cursor_ignores.hides(id, &state.snapshot);
    if self_defeated || lost(target.id) {
        target.id = None;
    }
    if self_defeated || lost(lock_on.target_id) {
        lock_on.target_id = None;
    }
}

/// Snapshot frames a server retarget waits for its entity to appear. The 0x058
/// (0x058_assist.cpp) reaches the viewer on the event channel while the entity
/// reaches it in the snapshot, so a retarget onto a mob spawning into view can
/// beat its own entity by a frame; expiring keeps a retarget whose entity does
/// not arrive from firing much later.
const RETARGET_ENTITY_WAIT_FRAMES: u8 = 3;

#[derive(Clone, Copy)]
pub struct PendingRetarget {
    id: u32,
    frames_left: u8,
}

/// Applies the server's retarget push (s2c 0x058 ASSIST, reaching us as
/// [`kuluu_snapshot::ViewerEvent::TargetChanged`]). LSB sends it whenever it
/// moves our battle target - `/assist`, engaging, and the
/// auto-target-after-kill scan in `CAttackState::UpdateTarget` - so it is the
/// only channel that can move the target cursor for those.
///
/// A `None` target_id (wire `AssistNo` 0, which LSB emits from
/// `CCharEntity::OnChangeTarget` when the target went away) is left alone:
/// [`auto_clear_target_system`] already drops a target whose entity is gone,
/// and retail's `RecvAssist` behaviour for a zero id is not established.
///
/// A held lock rides along with the target rather than pinning it: xim keeps
/// the lock as a flag over the one target slot (research/xim/src/jsMain/kotlin/
/// xim/poc/game/PlayerTargetSelector.kt isTargetLocked reads
/// `state.targetState.locked` beside `state.targetState.targetId`), so only
/// player targeting input is gated on it
/// ([`kuluu_render_core::lock_on::suppresses_retarget`]) and a server-side target change
/// carries the lock with it.
///
/// The `Target` write deliberately reaches `dispatch_target_change_system` and
/// goes back out as c2s 0x01A ChangeTarget: `battleutils::assistTarget` pushes
/// 0x058 without touching `m_battleTarget`
/// (vendor/server/src/map/utils/battleutils.cpp assistTarget), so that echo is what
/// actually moves the server's battle target for `/assist`
/// (vendor/server/src/map/ai/ai_container.cpp CAIContainer::Internal_ChangeTarget `SetBattleTargetID`).
pub fn apply_server_retarget_system(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    state: Res<SceneState>,
    mut cursor: Local<u64>,
    mut pending: Local<Option<PendingRetarget>>,
    mut target: ResMut<Target>,
    mut lock_on: ResMut<kuluu_render_core::lock_on::LockOn>,
    mut assist_lock: Option<ResMut<kuluu_render_core::lock_on::AssistLockRequest>>,
    real_time: Option<Res<Time<Real>>>,
) {
    let now_secs = real_time.map_or(0.0, |t| t.elapsed_secs());
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    for g in (*cursor).max(first_global)..total {
        if let kuluu_snapshot::ViewerEvent::TargetChanged {
            target_id: Some(id),
        } = events.recent[(g - first_global) as usize]
        {
            *pending = Some(PendingRetarget {
                id,
                frames_left: RETARGET_ENTITY_WAIT_FRAMES,
            });
        }
    }
    *cursor = total;

    let Some(p) = *pending else {
        return;
    };

    let landed = state
        .snapshot
        .entities
        .iter()
        .any(|e| e.id == p.id && e.is_targetable());
    if !landed {
        if state.dirty {
            let frames_left = p.frames_left.saturating_sub(1);
            *pending = (frames_left > 0).then_some(PendingRetarget { frames_left, ..p });
        }
        return;
    }

    *pending = None;
    if target.id != Some(p.id) {
        target.id = Some(p.id);
    }
    // The reference locks on to the target `/assist` takes.
    if assist_lock.as_mut().is_some_and(|r| r.take_live(now_secs)) {
        lock_on.target_id = Some(p.id);
    }
    if lock_on.target_id.is_some() && lock_on.target_id != Some(p.id) {
        lock_on.target_id = Some(p.id);
    }
}

/// A ridden mount is a second actor standing where its rider stands, so it needs
/// an id of its own in the actor pipeline (which is keyed on world id throughout).
/// LSB unique_no tops out at `(4<<28)|(zone<<12)|targid`
/// (vendor/server/src/map/zone_entities.cpp), so bit 31 is free to mark the
/// derived id and the mapping stays reversible.
pub const MOUNT_ACTOR_ID_BIT: u32 = 0x8000_0000;

pub fn mount_actor_id(rider_id: u32) -> u32 {
    rider_id | MOUNT_ACTOR_ID_BIT
}

/// The rider a [`mount_actor_id`] belongs to, or `None` for an ordinary world id.
pub fn mount_actor_rider(world_id: u32) -> Option<u32> {
    (world_id & MOUNT_ACTOR_ID_BIT != 0).then_some(world_id & !MOUNT_ACTOR_ID_BIT)
}

pub fn setup_world(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut moon_materials: ResMut<Assets<kuluu_render_gfx::moon_material::MoonMaterial>>,
    mut images: ResMut<Assets<Image>>,
    settings: Res<GraphicsSettings>,
) {
    let orb = |c: Color, glow: f32, m: &mut Assets<StandardMaterial>| {
        let l = c.to_linear();
        m.add(StandardMaterial {
            base_color: c,
            emissive: LinearRgba::new(l.red * glow, l.green * glow, l.blue * glow, 1.0),
            unlit: true,
            ..default()
        })
    };
    commands.insert_resource(EntityMaterials {
        pc: orb(Color::srgb(0.40, 0.85, 1.00), 6.0, &mut materials),
        self_pc: orb(Color::srgb(0.20, 1.00, 1.00), 6.0, &mut materials),
        npc: orb(Color::srgb(0.95, 0.85, 0.30), 6.0, &mut materials),
        mob: orb(Color::srgb(0.95, 0.40, 0.40), 6.0, &mut materials),
        pet: orb(Color::srgb(0.40, 0.85, 0.50), 6.0, &mut materials),
        other: orb(Color::srgb(0.60, 0.60, 0.60), 6.0, &mut materials),
        aggro: orb(Color::srgb(1.00, 0.12, 0.12), 9.0, &mut materials),

        mob_claimed_self: orb(Color::srgb(0.96, 0.96, 0.96), 6.0, &mut materials),

        mob_claimed_other: orb(Color::srgb(0.80, 0.18, 0.18), 7.0, &mut materials),

        invis_orb: {
            let mut m = StandardMaterial {
                unlit: true,
                ..default()
            };
            m.base_color = Color::srgba(0.0, 0.0, 0.0, 0.0);
            m.alpha_mode = AlphaMode::Blend;
            materials.add(m)
        },
    });

    commands.insert_resource(EntityMesh);

    commands.insert_resource(HitboxAssets::new(&mut meshes, &mut materials));

    kuluu_render_gfx::sun_moon::spawn_sun_and_moon(
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut moon_materials,
        &settings,
    );

    commands.spawn((
        kuluu_render_core::components::InGameEntity,
        FogVolume {
            fog_color: Color::srgb(0.65, 0.72, 0.82),
            density_factor: 0.06,
            absorption: 0.25,
            scattering: 0.35,

            scattering_asymmetry: 0.7,
            light_tint: Color::srgb(1.0, 0.96, 0.88),
            light_intensity: 1.0,
            // Vertical falloff: ground haze that clears overhead so the sky
            // stays visible (FFXI never fogs the sky dome). See weather.rs.
            density_texture: Some(kuluu_render_gfx::weather::height_fog_density_texture(
                &mut images,
            )),
            ..default()
        },
        Transform::from_xyz(0.0, kuluu_render_gfx::weather::FOG_VOLUME_CENTER_Y, 0.0)
            .with_scale(kuluu_render_gfx::weather::FOG_VOLUME_SCALE),
    ));

    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.85, 0.88, 1.0),
        brightness: 500.0,
        ..default()
    });
}

/// Bundled so [`sync_entities_system`] stays under bevy's 16-param SystemParam
/// ceiling (it was already at it before the floor gate landed).
#[derive(SystemParam)]
pub struct EntitySyncQueries<'w, 's> {
    xform: Query<'w, 's, &'static mut Transform, With<WorldEntity>>,
    mat: Query<
        'w,
        's,
        &'static mut MeshMaterial3d<StandardMaterial>,
        (With<WorldEntity>, Without<MorphIn>),
    >,
    vis: Query<'w, 's, &'static mut Visibility, (With<WorldEntity>, Without<IsSelf>)>,
    self_tagged: Query<'w, 's, Has<IsSelf>, With<WorldEntity>>,
    mounted: Query<'w, 's, Has<kuluu_render_core::components::MountedRider>, With<WorldEntity>>,
    departures: Option<Res<'w, crate::mount_departure::MountDepartures>>,
}

#[derive(SystemParam)]
pub struct ZoneFloorGate<'w> {
    snapshot: Res<'w, SceneState>,
    #[cfg(not(target_arch = "wasm32"))]
    last_auto: Res<'w, kuluu_render_gfx::dat_mzb::LastAutoLoadedZone>,
    #[cfg(not(target_arch = "wasm32"))]
    in_flight: Res<'w, kuluu_render_gfx::dat_mzb::LoadMzbInFlight>,
}

impl ZoneFloorGate<'_> {
    pub fn ready(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return kuluu_render_gfx::dat_mzb::main_zone_floor_ready(
            &self.snapshot.snapshot,
            &self.last_auto,
            &self.in_flight,
        );
        #[cfg(target_arch = "wasm32")]
        true
    }

    fn changed(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return self.last_auto.is_changed() || self.in_flight.is_changed();
        #[cfg(target_arch = "wasm32")]
        self.snapshot.is_changed()
    }
}

/// Spawns, moves and re-skins the wire entities from the snapshot. Self's
/// position is owned by the native fixed-tick prediction, so the wire position
/// is applied only on a zone change or on the relay viewer, which consumes
/// snapshots. The Other kind is not server-moved — doors are static (their
/// open/close is client-side MMB/DAT rotation) and transports play their
/// authored FollowPoints path in pose_transports, which owns the whole
/// transform — so the wire position applies directly, with Y left to its own
/// owner. Nameplate billboards are spawned by
/// update_nameplate_billboards_system's ensure pass, not here.
pub fn sync_entities_system(
    state: Res<SceneState>,
    table: Res<EntityTable>,
    mats: Res<EntityMaterials>,
    mut tracked: ResMut<TrackedEntities>,
    mut prediction: ResMut<crate::combat_stance::EntityPrediction>,
    npc_timing: Option<Res<crate::npc_arrival_timing::NpcArrivalTiming>>,
    mut motion: ResMut<crate::combat_stance::EntityMotion>,
    mut blends: ResMut<crate::combat_stance::AnimationBlends>,
    mut commands: Commands,
    mut queries: EntitySyncQueries,
    floor_gate: ZoneFloorGate,
    mut prev_zone: Local<Option<Option<u32>>>,
) {
    if !state.dirty && !floor_gate.changed() {
        return;
    }

    let snap = &state.snapshot;

    let floor_ready = floor_gate.ready();

    // Keyed on the resolved DAT file id, not zone_id: Mog House entry/exit keeps
    // the city zone_id but teleports the player into a different interior.
    let zone_key = kuluu_render_core::snapshot::effective_zone_file_id(snap);
    let zone_changed = matches!(*prev_zone, Some(p) if p != zone_key);
    *prev_zone = Some(zone_key);

    let mut seen: std::collections::HashSet<u32> =
        std::collections::HashSet::with_capacity(snap.entities.len() + 1);
    let mut hp_by_id: HashMap<u32, Option<u8>> = HashMap::new();

    let self_char_id = table.self_id().unwrap_or(0);
    for wire in &snap.entities {
        seen.insert(wire.id);
        hp_by_id.insert(wire.id, wire.hp_pct);
        let world_pos = ffxi_to_bevy(wire.pos);
        let is_self = table.is_self(wire.id);
        let hidden = table
            .get(wire.id)
            .map_or_else(|| wire.is_invisible(), |record| record.is_invisible());

        if !is_self
            && !npc_timing
                .as_ref()
                .is_some_and(|policy| policy.handles(wire))
            && matches!(
                wire.kind,
                EntityKind::Mob | EntityKind::Pc | EntityKind::Pet | EntityKind::Npc
            )
        {
            let mover = if wire.kind == EntityKind::Pc {
                crate::combat_stance::Mover::Client {
                    mounted: wire.mount.is_some(),
                }
            } else {
                crate::combat_stance::Mover::Server
            };
            prediction.observe_moved_by(
                wire.id,
                world_pos,
                wire.heading,
                wire.speed,
                wire.speed_base,
                mover,
            );
        }

        let mat = if is_self {
            mats.self_pc.clone()
        } else {
            match wire.kind {
                EntityKind::Mob => {
                    pick_mob_material(&mats, wire.claim_id, self_char_id, false).clone()
                }
                _ => pick_material(&mats, wire.kind, false),
            }
        };

        match tracked.by_id.get(&wire.id).copied() {
            Some(existing) => {
                if let Ok(mut t) = queries.xform.get_mut(existing) {
                    if is_self {
                        if zone_changed || cfg!(target_arch = "wasm32") {
                            t.translation = world_pos;
                        }
                    } else if matches!(wire.kind, EntityKind::Other) {
                        t.translation = Vec3::new(world_pos.x, t.translation.y, world_pos.z);
                        t.rotation = heading_to_quat(wire.heading);
                    }
                }
                if let Ok(mut m) = queries.mat.get_mut(existing) {
                    if m.0 != mat {
                        m.0 = mat;
                    }
                }
                // LSB STATUS_TYPE::INVISIBLE hides the model entirely (worms
                // between dive and surface); hiding the root takes the skinned
                // model child and the placeholder orb with it. The nameplate is
                // culled on the same signals by update_nameplate_billboards_system.
                // Self is exempt — the server never sets INVISIBLE on players,
                // and a stray byte must not delete our own model.
                if let Ok(mut v) = queries.vis.get_mut(existing) {
                    let want = if !is_self && hidden {
                        Visibility::Hidden
                    } else {
                        Visibility::default()
                    };
                    if *v != want {
                        *v = want;
                    }
                }
                // The spawn arm can only tag self once the id is known, and the
                // player's own entity routinely arrives before it — every reader
                // of this marker (camera, first-person, the self plate) would
                // then treat the player as somebody else for the whole session.
                if is_self && !queries.self_tagged.get(existing).unwrap_or(false) {
                    commands.entity(existing).insert(IsSelf);
                }
            }
            None => {
                if !floor_ready {
                    continue;
                }
                // The wire root has no mesh: an entity whose model is not shown draws
                // nothing, and its transparent EntityHitbox child (picking.rs) keeps it
                // mouse-pickable.
                let spawn_vis = if !is_self && hidden {
                    Visibility::Hidden
                } else {
                    Visibility::default()
                };
                let mut spawn = commands.spawn((
                    kuluu_render_core::components::InGameEntity,
                    WorldEntity {
                        id: wire.id,
                        act_index: wire.act_index,
                        kind: wire.kind,
                    },
                    Pickable::default(),
                    Transform {
                        translation: world_pos,
                        rotation: heading_to_quat(wire.heading),
                        ..default()
                    },
                    spawn_vis,
                ));
                spawn.insert(MeshMaterial3d(mat));
                if is_self {
                    spawn.insert(IsSelf);
                }
                let bevy_e = spawn.id();
                tracked.by_id.insert(wire.id, bevy_e);

                if !is_self
                    && matches!(
                        wire.kind,
                        EntityKind::Mob | EntityKind::Pc | EntityKind::Pet
                    )
                {
                    let _ = bevy_e;
                }
            }
        }
    }

    // A mount is a second actor standing exactly where its rider stands; the
    // rider's own body is then lifted onto the saddle joint by the actor pose
    // pass. Spawned bare — no orb, no nameplate, not Pickable — because retail
    // gives a mount none of those; it is scenery bolted to the rider. Its
    // transform is pinned later, by `pin_mount_actors_system`.
    for wire in &snap.entities {
        let Some(&rider_e) = tracked.by_id.get(&wire.id) else {
            continue;
        };
        let mounted = queries.mounted.get(rider_e).unwrap_or(false);
        let riding = snap.mount_of(wire).is_some();
        // The rider keeps its mounted anchor height while its dismount routine runs.
        let raised = riding
            || queries
                .departures
                .as_deref()
                .is_some_and(|departures| departures.rider_raised(wire.id));
        if mounted && !raised {
            commands
                .entity(rider_e)
                .remove::<kuluu_render_core::components::MountedRider>();
        } else if raised && !mounted {
            commands
                .entity(rider_e)
                .insert(kuluu_render_core::components::MountedRider);
        }
        // A chocobo that is leaving keeps its actor after the rider stops being mounted.
        let presented =
            crate::mount_departure::presented_mount(queries.departures.as_deref(), snap, wire);
        if presented.is_none() {
            continue;
        }
        let id = mount_actor_id(wire.id);
        seen.insert(id);
        if tracked.by_id.contains_key(&id) {
            continue;
        }
        let rider_tf = queries.xform.get(rider_e).copied().unwrap_or_default();
        let bevy_e = commands
            .spawn((
                kuluu_render_core::components::InGameEntity,
                WorldEntity {
                    id,
                    act_index: wire.act_index,
                    kind: wire.kind,
                },
                rider_tf,
                Visibility::default(),
            ))
            .id();
        tracked.by_id.insert(id, bevy_e);
    }

    // Rod and chair actors have no wire entity; their own modules own their lifetime.
    #[cfg(not(target_arch = "wasm32"))]
    let synthetic = |id: u32| {
        crate::fishing_rod::rod_angler(id).is_some()
            || crate::chair_seat::chair_sitter(id).is_some()
    };
    #[cfg(target_arch = "wasm32")]
    let synthetic = |_: u32| false;
    let stale: Vec<u32> = tracked
        .by_id
        .keys()
        .copied()
        .filter(|id| !seen.contains(id) && !synthetic(*id))
        .collect();
    for id in stale {
        if let Some(bevy_e) = tracked.by_id.remove(&id) {
            commands.entity(bevy_e).try_despawn();
        }

        prediction.by_id.remove(&id);
        motion.by_id.remove(&id);
        blends.by_id.remove(&id);
    }
}

/// LSB `Flags1.InvisFlag` (bit 29): player-invisibility — a GM hiding themselves or an
/// EFFECTFLAG_INVISIBLE status effect. The server sets it for PCs only
/// (vendor/server/src/map/packets/char_update.cpp CCharUpdatePacket::updateWith). Retail keeps such players
/// targetable but draws nothing: no model, no nameplate (the plate gate lives in
/// `update_nameplate_billboards_system`).
///
/// Unlike STATUS_TYPE::INVISIBLE mobs — where sync_entities_system hides the wire root and
/// takes the hitbox child with it (correct there: those entities are untargetable) — an
/// invisible PC's root must stay visible, or its transparent EntityHitbox child stops being
/// mouse-pickable. So this hides the actor root and blanks the placeholder orb instead;
/// targeting is untouched.
///
/// It also publishes each actor's [`ActorVisibility`], the one decision the model, composite
/// colour and nameplate passes read. The own character with the invisible flag is
/// [`ActorVisibility::SelfTranslucent`]: the body stays and draws translucent, the shadow stays
/// and the plate goes. The server's status packet sets that flag for GM hide and for the
/// Invisible effect alike.
///
/// The same hide applies to a player character, the own one included, while the running event
/// withholds it ([`crate::event_other_pcs::EventOtherPcHide`]).
///
/// An actor that the optional actor limit left without a place is hidden, its mount with it.
///
/// The mount of a rider that the running cutscene hides is hidden with it. The
/// mount can spawn after the hide cue, so this pass reads the rider's marker.
///
/// Runs every frame; it owns nodes nothing else writes (the actor root's Visibility is set
/// only at spawn and here), so there is no fight. The
/// orb material restore is owned by sync_entities_system: the same UPDATE_HP delta that
/// clears the bit marks state dirty and resets it to the kind handle. The event hide ends
/// without a snapshot change, so this pass restores the orb of every withheld kind itself.
pub fn apply_invis_flag_system(
    mut commands: Commands,
    table: Res<EntityTable>,
    materials: Res<EntityMaterials>,
    event_pcs: Option<Res<crate::event_other_pcs::EventOtherPcHide>>,
    tracked: Option<Res<TrackedEntities>>,
    cutscene_hidden: Query<(), With<kuluu_render_core::components::CutsceneHidden>>,
    mut q_roots: Query<(
        Entity,
        &WorldEntity,
        Option<&mut MeshMaterial3d<StandardMaterial>>,
        Option<&crate::despawn_sequence::ActorDespawnSequence>,
        Has<Aggroing>,
        Option<&mut ActorVisibility>,
    )>,
    #[cfg(not(target_arch = "wasm32"))] look_absent_roots: Query<
        (),
        Or<(
            With<crate::ffxi_actor_render::LookChangeAbsent>,
            With<crate::held_look_change::HeldLookAbsent>,
        )>,
    >,
    #[cfg(not(target_arch = "wasm32"))] redirected_models: Query<
        (),
        With<crate::look_resolver::RedirectedModel>,
    >,
    #[cfg(not(target_arch = "wasm32"))] model_roots: Query<
        &crate::ffxi_actor_render::FfxiRenderRoot,
    >,
    #[cfg(not(target_arch = "wasm32"))] render_actors: Query<
        &crate::ffxi_actor_render::FfxiRenderActor,
    >,
    #[cfg(not(target_arch = "wasm32"))] mut other_vis: Query<&mut Visibility, Without<WorldEntity>>,
) {
    let self_participant = event_pcs
        .as_deref()
        .is_some_and(|hide| hide.self_participates(&table));
    for (bevy_entity, ent, orb_mat, sequence, aggroing, published) in &mut q_roots {
        #[cfg(not(target_arch = "wasm32"))]
        let look_absent = look_absent_roots.contains(bevy_entity);
        #[cfg(target_arch = "wasm32")]
        let look_absent = false;
        let is_self = table.is_self(ent.id);
        let invis = table.get(ent.id).is_some_and(|r| r.invis_flag());
        let event_hide = crate::event_other_pcs::event_withholds(event_pcs.as_deref(), &table, ent);
        let rider_hidden = mount_actor_rider(ent.id)
            .and_then(|rider| tracked.as_deref()?.by_id.get(&rider))
            .is_some_and(|&rider| cutscene_hidden.contains(rider));
        let over_limit = table
            .get(mount_actor_rider(ent.id).unwrap_or(ent.id))
            .is_some_and(|r| r.over_actor_limit());
        let decision = if look_absent || rider_hidden || over_limit {
            ActorVisibility::Hidden
        } else {
            ActorVisibility::decide(is_self, invis, event_hide, self_participant)
        };
        match published {
            Some(mut current) => {
                if *current != decision {
                    *current = decision;
                }
            }
            None => {
                commands.entity(bevy_entity).try_insert(decision);
            }
        }
        // A dead mob whose body no longer draws also draws no placeholder orb
        // (kuluu-next-w7r7.18: an unresolved model left the orb after the corpse).
        let corpse_gone = sequence.is_some_and(|s| !s.phase.draws_body());
        #[cfg(not(target_arch = "wasm32"))]
        let redirected = redirected_models.contains(bevy_entity);
        #[cfg(not(target_arch = "wasm32"))]
        let bodiless = model_roots
            .get(bevy_entity)
            .ok()
            .and_then(|rr| render_actors.get(rr.0).ok())
            .is_some_and(|actor| {
                actor.bodiless_corpse()
                    || (redirected && sequence.is_some() && actor.lacks_corpse_clip())
            });
        #[cfg(target_arch = "wasm32")]
        let bodiless = false;
        let hide = decision.hides_model() || corpse_gone || bodiless;

        #[cfg(not(target_arch = "wasm32"))]
        if let Ok(rr) = model_roots.get(bevy_entity) {
            if let Ok(mut v) = other_vis.get_mut(rr.0) {
                let want = if hide {
                    Visibility::Hidden
                } else {
                    Visibility::default()
                };
                if *v != want {
                    *v = want;
                }
            }
        }

        if let Some(mut mm) = orb_mat {
            if hide && mm.0 != materials.invis_orb {
                mm.0 = materials.invis_orb.clone();
            } else if !hide && mm.0 == materials.invis_orb {
                mm.0 = if is_self {
                    materials.self_pc.clone()
                } else if aggroing {
                    materials.aggro.clone()
                } else if ent.kind == EntityKind::Mob {
                    let claim = table.get(ent.id).map_or(0, |r| r.entity.claim_id);
                    pick_mob_material(&materials, claim, table.self_id().unwrap_or(0), false)
                        .clone()
                } else {
                    pick_material(&materials, ent.kind, false)
                };
            }
        }
    }
}

pub fn pin_mount_actors_system(
    tracked: Res<TrackedEntities>,
    departures: Option<Res<crate::mount_departure::MountDepartures>>,
    mut q_xform: Query<&mut Transform, With<WorldEntity>>,
) {
    for (&id, &bevy_e) in tracked.by_id.iter() {
        let Some(rider_id) = mount_actor_rider(id) else {
            continue;
        };
        // A leaving chocobo moves on its own; the departure owner writes its transform.
        if departures.as_deref().is_some_and(|d| d.departing(rider_id)) {
            continue;
        }
        let Some(&rider_e) = tracked.by_id.get(&rider_id) else {
            continue;
        };
        let Ok(rider_tf) = q_xform.get(rider_e).copied() else {
            continue;
        };
        if let Ok(mut t) = q_xform.get_mut(bevy_e) {
            *t = rider_tf;
        }
    }
}

pub fn sync_aggro_system(
    mut commands: Commands,
    state: Res<SceneState>,
    table: Res<EntityTable>,
    mats: Res<EntityMaterials>,

    self_q: Query<&Transform, With<IsSelf>>,
    mut q: Query<
        (
            Entity,
            Ref<WorldEntity>,
            &mut Transform,
            &mut MeshMaterial3d<StandardMaterial>,
            Option<&Aggroing>,
        ),
        (Without<IsSelf>, Without<MorphIn>),
    >,
    mut gizmos: Gizmos,
) {
    let snap = &state.snapshot;
    let self_id = snap.diagnostics.sync_in;
    let Some(self_uid) = self_id else { return };

    let self_char_id = table.self_id().unwrap_or(0);

    // Aggro state derives from the snapshot, so the map rebuild + material
    // reconciliation only run on snapshot frames; the gizmo line still draws
    // every frame from the Aggroing marker set by the last reconciliation.
    let dirty = state.dirty;

    let mut claim_by_id: HashMap<u32, u32> = HashMap::new();

    let mut aggroing: HashMap<u32, bool> = HashMap::new();
    if dirty {
        for ent in &snap.entities {
            if ent.bt_target_id as u16 == self_uid
                && matches!(ent.kind, EntityKind::Mob | EntityKind::Pet)
            {
                aggroing.insert(ent.id, true);
            }
            if matches!(ent.kind, EntityKind::Mob) {
                claim_by_id.insert(ent.id, ent.claim_id);
            }
        }
    }

    let self_pos = self_q.single().ok().map(|t| t.translation);

    for (e, w, t, mut m, has_aggro) in q.iter_mut() {
        let has_marker = has_aggro.is_some();
        let should_aggro = if dirty {
            aggroing.get(&w.id).copied().unwrap_or(false)
        } else {
            has_marker
        };
        if dirty {
            match (should_aggro, has_marker) {
                (true, false) => {
                    commands.entity(e).try_insert(Aggroing);
                    m.0 = mats.aggro.clone();
                }
                (true, true) => {
                    if m.0 != mats.aggro {
                        m.0 = mats.aggro.clone();
                    }
                }
                (false, true) => {
                    commands.entity(e).remove::<Aggroing>();

                    let restore = if matches!(w.kind, EntityKind::Mob) {
                        let claim = claim_by_id.get(&w.id).copied().unwrap_or(0);
                        pick_mob_material(&mats, claim, self_char_id, false).clone()
                    } else {
                        pick_material(&mats, w.kind, false)
                    };
                    m.0 = restore;
                }
                (false, false) => {}
            }
        }

        if should_aggro {
            if let Some(sp) = self_pos {
                gizmos.line(sp, t.translation, Color::srgb(1.0, 0.15, 0.15));
            }
        }
    }
}

fn pick_material(m: &EntityMaterials, kind: EntityKind, is_self: bool) -> Handle<StandardMaterial> {
    if is_self {
        return m.self_pc.clone();
    }
    match kind {
        EntityKind::Pc => m.pc.clone(),
        EntityKind::Npc => m.npc.clone(),
        EntityKind::Mob => m.mob.clone(),
        EntityKind::Pet => m.pet.clone(),
        EntityKind::Other => m.other.clone(),
    }
}

pub fn pick_mob_material(
    mats: &EntityMaterials,
    claim_id: u32,
    self_id: u32,
    is_aggro: bool,
) -> &Handle<StandardMaterial> {
    if is_aggro {
        return &mats.aggro;
    }
    if claim_id == 0 {
        return &mats.mob;
    }
    if self_id != 0 && claim_id == self_id {
        &mats.mob_claimed_self
    } else {
        &mats.mob_claimed_other
    }
}

/// Attaches [`PrevRenderPos`] and [`CurrRenderPos`] to the local player entity
/// on the frame it becomes IsSelf, seeded from its current Transform so the
/// very first interpolation lerps between two identical points (no origin
/// warp). Runs every frame; the query filter makes it a no-op once the
/// components exist. Mirrors [`ensure_self_lookcomp_system`].
pub fn ensure_self_render_pos_system(
    q: Query<(Entity, &Transform), (With<IsSelf>, Without<CurrRenderPos>)>,
    mut commands: Commands,
) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    for (e, t) in &q {
        commands
            .entity(e)
            .insert((PrevRenderPos(t.translation), CurrRenderPos(t.translation)));
    }
}

/// Runs every rendered frame in `RunFixedMainLoopSystems::AfterFixedMainLoop`.
/// Lerps the visual Transform between the last two authoritative render
/// positions (produced by `apply_self_prediction_system` at 60Hz) using the
/// fixed-timestep overstep fraction. This decouples the visible character
/// motion from the fixed-tick cadence so the chase camera, which reads
/// Transform every render frame, does not see stair-step Y jitter as the
/// display frame rate races ahead of FixedUpdate.
/// Optional presentation cadence supplied by the active player terrain owner.
#[derive(Resource, Default)]
pub struct SelfMotionCadence {
    pub enabled: bool,
    pub advanced: bool,
    pub elapsed: f32,
    pub period: f32,
    /// Seconds the latest terrain frame covered: one period, or a whole stall after a hitch.
    pub span: f32,
    /// Terrain frames run since the owner started publishing; it counts each advancing tick.
    pub frames: u64,
    /// The latest terrain frames, oldest first. A render frame can close two terrain frames,
    /// and body facing filters each one as the reference does once per frame.
    pub recent: [SelfMotionFrame; 4],
}

/// One terrain frame's resolved position and requested travel, in Bevy X/Z axes.
#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct SelfMotionFrame {
    /// The value of [`SelfMotionCadence::frames`] when this frame closed.
    pub frame: u64,
    pub position: Vec2,
    pub requested: Vec2,
}

impl SelfMotionCadence {
    /// Records the frame that closed on this tick.
    pub fn record(&mut self, position: Vec2, requested: Vec2) {
        self.recent.rotate_left(1);
        self.recent[self.recent.len() - 1] = SelfMotionFrame {
            frame: self.frames,
            position,
            requested,
        };
    }

    /// Frames closed after `since`, oldest first, or `None` when some were not recorded.
    pub(crate) fn frames_since(
        &self,
        since: u64,
    ) -> Option<impl Iterator<Item = &SelfMotionFrame>> {
        let count = self.frames.saturating_sub(since);
        let recorded = self
            .recent
            .iter()
            .filter(move |frame| frame.frame > since && frame.frame <= self.frames);
        (recorded.clone().count() as u64 == count).then_some(recorded)
    }
}

pub fn interpolate_self_transform_system(
    fixed_time: Res<Time<Fixed>>,
    cadence: Option<Res<SelfMotionCadence>>,
    mut q: Query<(&mut Transform, &PrevRenderPos, &CurrRenderPos), With<IsSelf>>,
) {
    let Ok((mut t, prev, curr)) = q.single_mut() else {
        return;
    };
    let alpha = cadence
        .as_ref()
        .filter(|cadence| cadence.enabled)
        .map_or_else(
            || fixed_time.overstep_fraction(),
            |cadence| {
                ((cadence.elapsed + fixed_time.overstep().as_secs_f32()) / cadence.period)
                    .clamp(0.0, 1.0)
            },
        );
    t.translation = prev.0.lerp(curr.0, alpha);
}

#[derive(Resource, Default, Debug, Clone)]
pub struct SelfAppearance {
    pub look: Option<kuluu_snapshot::EntityLook>,
}

pub fn ensure_self_lookcomp_system(
    appearance: Res<SelfAppearance>,
    q_self: Query<(Entity, Option<&LookComp>), With<IsSelf>>,
    mut commands: Commands,
) {
    let Some(look) = appearance.look.as_ref() else {
        return;
    };
    // Seed the self look from the launcher-time appearance ONLY when nothing has
    // set it yet, so the model shows before the server's 0x00A LOGIN / 0x051
    // GRAP_LIST appearance lands. Once a LookComp exists, sync_entity_looks_system
    // (server-driven) owns it — otherwise this would clobber the server look every
    // frame and the self model would never reflect gear changes.
    for (e, current) in q_self.iter() {
        if current.is_none() {
            if let Ok(mut ec) = commands.get_entity(e) {
                ec.insert(LookComp(*look));
            }
        }
    }
}

pub fn sync_entity_looks_system(
    state: Res<SceneState>,
    tracked: Res<TrackedEntities>,
    q_look: Query<&LookComp>,
    mut commands: Commands,
) {
    if !state.dirty {
        return;
    }
    for wire in &state.snapshot.entities {
        let Some(&bevy_e) = tracked.by_id.get(&wire.id) else {
            continue;
        };
        let current = q_look.get(bevy_e).ok();
        // A look the server stops reporting is not a look that changed: clearing
        // the component on None fought ensure_self_lookcomp_system re-seeding it,
        // so dispatch_look_driven_models -- scheduled between the two -- never saw
        // self hold a LookComp and never requested the model.
        match (wire.drawn_look(), current) {
            (Some(new), Some(LookComp(old))) if new == *old => {}
            (Some(new), _) => {
                commands.entity(bevy_e).try_insert(LookComp(new));
            }
            (None, _) => {}
        }
    }
}

pub fn process_entity_look_changes(q_changed: Query<(&WorldEntity, &LookComp), Changed<LookComp>>) {
    for (we, look) in q_changed.iter() {
        debug!(
            "look changed for entity {} ({:?}): {:?}",
            we.id, we.kind, look.0
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kuluu_snapshot::EntityLook;
    use kuluu_snapshot::Vec3 as WireVec3;

    #[test]
    fn a_shadow_caster_box_stands_on_the_feet_at_the_model_scale() {
        use ffxi_dat::skel::{BoundingBox, Skeleton};
        let mut skeleton = Skeleton {
            id: ffxi_dat::datid::DatId::from_str("test"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        assert_eq!(ShadowCaster::from_skeleton(&skeleton, 1.0).corners(0), None);
        // Model 1505's first box. The reference puts it at x -1.5..1 and z -6..6 at heading 0
        // (docs/actor-ground-shadow-paired-observations-implement-1462-w21-20261222.json).
        let first = BoundingBox {
            y_max: -6.2,
            y_min: 0.0,
            x_max: 6.0,
            x_min: -6.0,
            z_max: 1.5,
            z_min: -1.0,
        };
        let second = BoundingBox {
            x_max: 9.0,
            ..first
        };
        skeleton.bounding_boxes = vec![first, second];
        let caster = ShadowCaster::from_skeleton(&skeleton, 2.0);
        assert!(caster.with_triangles(1).casts_nothing);
        assert!(!caster.with_triangles(64).casts_nothing);
        let corners = caster.corners(0).unwrap();
        let low = corners.into_iter().reduce(Vec3::min).unwrap();
        let high = corners.into_iter().reduce(Vec3::max).unwrap();
        assert!((low - Vec3::new(-3.0, 0.0, -12.0)).length() < 1e-4, "{low}");
        assert!(
            (high - Vec3::new(2.0, 12.4, 12.0)).length() < 1e-4,
            "{high}"
        );
        // The engaged status takes the second box, and a status without a box none.
        let engaged = caster.corners(1).unwrap();
        let low = engaged.into_iter().reduce(Vec3::min).unwrap();
        assert!((low - Vec3::new(-3.0, 0.0, -18.0)).length() < 1e-4, "{low}");
        assert_eq!(caster.corners(2), None);
        assert_eq!(caster.corners(33), caster.corners(0));
    }

    #[test]
    fn contact_size_is_point_eight_of_locator_44_xz_length() {
        use ffxi_dat::skel::{Joint, JointReference, Skeleton};
        let mut skeleton = Skeleton {
            id: ffxi_dat::datid::DatId::from_str("test"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        assert_eq!(ContactSizeLocator::from_skeleton(&skeleton, 1.0).size, None);
        skeleton.joints = vec![Joint {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0; 3],
            parent: None,
        }];
        skeleton.references = vec![
            JointReference {
                index: 0,
                rotation: [0.0; 3],
                position_offset: [3.0, -9.0, 4.0],
            };
            CONTACT_SIZE_LOCATOR + 1
        ];
        let size =
            |skeleton: &Skeleton, scale| ContactSizeLocator::from_skeleton(skeleton, scale).size;
        assert!(
            (size(&skeleton, 1.0).unwrap() - 4.0).abs() < 1e-6,
            "0.8 x hypot(3,4)"
        );
        assert!((size(&skeleton, 0.5).unwrap() - 2.0).abs() < 1e-6);
        assert_eq!(size(&skeleton, 0.0), None);
        skeleton.joints.push(Joint {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [6.0, 1.0, 8.0],
            parent: Some(0),
        });
        skeleton.references[CONTACT_SIZE_LOCATOR] = JointReference {
            index: 1,
            rotation: [0.0; 3],
            position_offset: [0.0; 3],
        };
        assert!(
            (size(&skeleton, 1.0).unwrap() - 8.0).abs() < 1e-5,
            "a zero offset on a limb joint takes the joint's distance"
        );
        skeleton.references[CONTACT_SIZE_LOCATOR].position_offset[0] = f32::NAN;
        assert_eq!(size(&skeleton, 1.0), None);
    }

    /// The seven player skeletons: only Elvaan male puts locator 44 off the root joint.
    #[test]
    fn real_dat_player_contact_sizes_come_from_placed_locator_44() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for (race, file, want) in [
            ("HumeM", ffxi_dat::file_ids::HUME_M_SKELETON_FILE, 0.32),
            ("HumeF", 10248, 0.32),
            ("ElvaanM", 13424, 0.319),
            ("ElvaanF", 16600, 0.32),
            ("Tarutaru", 19776, 0.24),
            ("Mithra", 23176, 0.32),
            ("Galka", 26352, 0.64),
        ] {
            let loc = root.resolve(file).expect(race);
            let bytes = std::fs::read(loc.path_under(&root)).expect(race);
            let dir = ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes);
            let skeleton = dir.collect_skeletons().into_iter().next().expect(race);
            let size = ContactSizeLocator::from_skeleton(&skeleton, 1.0)
                .size
                .expect(race);
            assert!((size - want).abs() < 0.005, "{race} contact size {size}");
        }
    }

    #[test]
    fn standing_camera_locator_preserves_authored_height_and_rejects_unknown_shapes() {
        use ffxi_dat::skel::{Joint, JointReference, Skeleton};
        let mut skeleton = Skeleton {
            id: ffxi_dat::datid::DatId::from_str("test"),
            joints: vec![Joint {
                rotation: [0.0, 0.0, 0.0, 1.0],
                translation: [0.0; 3],
                parent: None,
            }],
            references: vec![
                JointReference {
                    index: 0,
                    rotation: [0.0; 3],
                    position_offset: [0.0, -1.81, 0.0],
                };
                13
            ],
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let read =
            |skeleton: &Skeleton, scale| StandingCameraLocator::from_skeleton(skeleton, scale).rise;
        assert_eq!(read(&skeleton, 1.0), Some(1.81));
        assert_eq!(read(&skeleton, 2.0), Some(3.62));
        for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert_eq!(read(&skeleton, scale), None);
        }
        skeleton.references[12].index = 1;
        assert_eq!(read(&skeleton, 1.0), None);
        skeleton.references[12].index = 0;
        skeleton.references[12].position_offset[1] = f32::NAN;
        assert_eq!(read(&skeleton, 1.0), None);
        skeleton.references.clear();
        assert_eq!(read(&skeleton, 1.0), None);
    }

    #[test]
    fn entity_sync_preserves_first_person_self_visibility() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<EntityTable>()
            .init_resource::<TrackedEntities>()
            .init_resource::<crate::combat_stance::EntityPrediction>()
            .init_resource::<crate::combat_stance::EntityMotion>()
            .init_resource::<crate::combat_stance::AnimationBlends>()
            .insert_resource(EntityMesh)
            .insert_resource(dummy_materials())
            .add_systems(Update, sync_entities_system);
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<kuluu_render_gfx::dat_mzb::LastAutoLoadedZone>()
            .init_resource::<kuluu_render_gfx::dat_mzb::LoadMzbInFlight>();
        let player = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 7,
                    act_index: 0,
                    kind: EntityKind::Pc,
                },
                IsSelf,
                Transform::default(),
                Visibility::Hidden,
            ))
            .id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(7, player);
        app.world_mut()
            .resource_mut::<EntityTable>()
            .set_self_id(Some(7));
        for x in [0.0, 1.0, 2.0] {
            let mut entity = pc_entity(7, false);
            entity.pos.x = x;
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.entities = vec![entity];
            scene.dirty = true;
            app.update();
            assert_eq!(
                app.world().get::<Visibility>(player),
                Some(&Visibility::Hidden)
            );
        }
    }

    #[test]
    fn a_dismounting_rider_keeps_its_anchor_until_the_departure_ends() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<EntityTable>()
            .init_resource::<TrackedEntities>()
            .init_resource::<crate::combat_stance::EntityPrediction>()
            .init_resource::<crate::combat_stance::EntityMotion>()
            .init_resource::<crate::combat_stance::AnimationBlends>()
            .init_resource::<crate::mount_departure::MountDepartures>()
            .insert_resource(EntityMesh)
            .insert_resource(dummy_materials())
            .add_systems(Update, sync_entities_system);
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<kuluu_render_gfx::dat_mzb::LastAutoLoadedZone>()
            .init_resource::<kuluu_render_gfx::dat_mzb::LoadMzbInFlight>();
        let chocobo = kuluu_snapshot::Mount::Chocobo {
            colour: kuluu_snapshot::ChocoboColour::Yellow,
        };
        let publish = |app: &mut App, mount| {
            let mut entity = pc_entity(17, false);
            entity.mount = mount;
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.entities = vec![entity];
            scene.dirty = true;
            app.update();
        };
        let raised = |app: &App| {
            let rider = app.world().resource::<TrackedEntities>().by_id[&17];
            app.world()
                .get::<kuluu_render_core::components::MountedRider>(rider)
                .is_some()
        };
        for _ in 0..2 {
            publish(&mut app, Some(chocobo));
        }
        assert!(raised(&app));

        app.world_mut()
            .resource_mut::<crate::mount_departure::MountDepartures>()
            .begin(17, chocobo);
        publish(&mut app, None);
        assert!(raised(&app), "the dismount routine holds the anchor");

        app.world_mut()
            .resource_mut::<crate::mount_departure::MountDepartures>()
            .cancel(17);
        publish(&mut app, None);
        assert!(!raised(&app), "no departure lowers the anchor at once");
    }

    #[test]
    fn entity_sync_forwards_remote_mount_changes_and_removes_prediction_on_despawn() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<EntityTable>()
            .init_resource::<TrackedEntities>()
            .init_resource::<crate::combat_stance::EntityPrediction>()
            .init_resource::<crate::combat_stance::EntityMotion>()
            .init_resource::<crate::combat_stance::AnimationBlends>()
            .insert_resource(EntityMesh)
            .insert_resource(dummy_materials())
            .add_systems(Update, sync_entities_system);
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<kuluu_render_gfx::dat_mzb::LastAutoLoadedZone>()
            .init_resource::<kuluu_render_gfx::dat_mzb::LoadMzbInFlight>();
        for mount in [
            None,
            Some(kuluu_snapshot::Mount::Other { mount_id: 1 }),
            None,
        ] {
            let mut entity = pc_entity(17, false);
            entity.mount = mount;
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.entities = vec![entity];
            scene.dirty = true;
            app.update();
            assert_eq!(
                app.world()
                    .resource::<crate::combat_stance::EntityPrediction>()
                    .by_id[&17]
                    .mover,
                crate::combat_stance::Mover::Client {
                    mounted: mount.is_some()
                }
            );
        }
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.entities.clear();
        scene.dirty = true;
        app.update();
        assert!(!app
            .world()
            .resource::<crate::combat_stance::EntityPrediction>()
            .by_id
            .contains_key(&17));
    }

    /// An entity whose model has not attached, whether a player, an NPC or a mob, hidden or not,
    /// has no mesh on its wire root, so nothing stands in for the model.
    #[test]
    fn an_entity_without_a_model_draws_no_stand_in() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<EntityTable>()
            .init_resource::<TrackedEntities>()
            .init_resource::<crate::combat_stance::EntityPrediction>()
            .init_resource::<crate::combat_stance::EntityMotion>()
            .init_resource::<crate::combat_stance::AnimationBlends>()
            .insert_resource(EntityMesh)
            .insert_resource(dummy_materials())
            .add_systems(Update, sync_entities_system);
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<kuluu_render_gfx::dat_mzb::LastAutoLoadedZone>()
            .init_resource::<kuluu_render_gfx::dat_mzb::LoadMzbInFlight>();
        let mut npc = pc_entity(18, false);
        npc.kind = EntityKind::Npc;
        let mut mob = entity_with_hp(19, Some(100));
        mob.status = kuluu_snapshot::status_type::INVISIBLE;
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.entities = vec![pc_entity(17, false), npc, mob];
            scene.dirty = true;
        }
        app.update();
        for id in [17, 18, 19] {
            let root = app.world().resource::<TrackedEntities>().by_id[&id];
            assert!(app.world().get::<Mesh3d>(root).is_none(), "entity {id}");
        }
    }

    /// A GM-added mob is listed as `DISAPPEAR` with its pool's look before its spawn record. No
    /// mesh stands in for it in either state, and its removal takes the wire root with whatever
    /// model hangs under it.
    #[test]
    fn a_dynamic_mob_draws_no_stand_in_and_leaves_nothing_on_despawn() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<EntityTable>()
            .init_resource::<TrackedEntities>()
            .init_resource::<crate::combat_stance::EntityPrediction>()
            .init_resource::<crate::combat_stance::EntityMotion>()
            .init_resource::<crate::combat_stance::AnimationBlends>()
            .insert_resource(EntityMesh)
            .insert_resource(dummy_materials())
            .add_systems(Update, sync_entities_system);
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<kuluu_render_gfx::dat_mzb::LastAutoLoadedZone>()
            .init_resource::<kuluu_render_gfx::dat_mzb::LoadMzbInFlight>();
        let mut mob = entity_with_hp(20, Some(100));
        mob.act_index = kuluu_snapshot::DYNAMIC_INDEX_START;
        mob.look = Some(EntityLook::Standard { modelid: 1996 });
        let publish = |app: &mut App, entities: Vec<kuluu_snapshot::Entity>| {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.entities = entities;
            scene.dirty = true;
            app.update();
        };
        for status in [
            kuluu_snapshot::status_type::DISAPPEAR,
            kuluu_snapshot::status_type::UPDATE,
        ] {
            mob.status = status;
            publish(&mut app, vec![mob.clone()]);
            let mut meshes = app.world_mut().query::<&Mesh3d>();
            assert_eq!(meshes.iter(app.world()).count(), 0, "status {status}");
        }
        let root = app.world().resource::<TrackedEntities>().by_id[&20];
        let model = app.world_mut().spawn(ChildOf(root)).id();

        publish(&mut app, Vec::new());
        assert!(app.world().get_entity(root).is_err());
        assert!(app.world().get_entity(model).is_err());
        assert!(!app
            .world()
            .resource::<TrackedEntities>()
            .by_id
            .contains_key(&20));
    }

    #[test]
    fn mount_actor_id_is_reversible_and_disjoint_from_server_ids() {
        // Largest unique_no LSB can build: (4<<28) | (zone<<12) | targid.
        const SERVER_ID_TYPE_SHIFT: u32 = 28;
        const SERVER_ID_ZONE_SHIFT: u32 = 12;
        const SERVER_ID_MAX_TYPE: u32 = 4;
        const SERVER_ID_MAX_ZONE: u32 = 0xFFFF;
        const SERVER_ID_MAX_TARGID: u32 = 0xFFF;
        let max_server_id = (SERVER_ID_MAX_TYPE << SERVER_ID_TYPE_SHIFT)
            | (SERVER_ID_MAX_ZONE << SERVER_ID_ZONE_SHIFT)
            | SERVER_ID_MAX_TARGID;
        assert_eq!(max_server_id & MOUNT_ACTOR_ID_BIT, 0);
        assert_eq!(mount_actor_rider(max_server_id), None);

        for rider in [0x0100_0001u32, 0x1700_0123, max_server_id] {
            let mount = mount_actor_id(rider);
            assert_ne!(mount, rider);
            assert_eq!(mount_actor_rider(mount), Some(rider));
        }
    }

    pub(crate) fn dummy_materials() -> EntityMaterials {
        EntityMaterials {
            pc: Handle::default(),
            self_pc: Handle::default(),
            npc: Handle::default(),
            mob: Handle::default(),
            pet: Handle::default(),
            other: Handle::default(),
            aggro: Handle::default(),
            mob_claimed_self: Handle::default(),
            mob_claimed_other: Handle::default(),
            invis_orb: Handle::default(),
        }
    }

    #[test]
    fn pick_mob_material_unclaimed_uses_default_mob() {
        let mats = dummy_materials();
        let h = pick_mob_material(&mats, 0, 0xCAFE, false);
        assert!(std::ptr::eq(h, &mats.mob), "unclaimed mob → mats.mob");
    }

    #[test]
    fn pick_mob_material_self_claim_uses_white() {
        let mats = dummy_materials();
        let h = pick_mob_material(&mats, 0xCAFE, 0xCAFE, false);
        assert!(std::ptr::eq(h, &mats.mob_claimed_self));
    }

    #[test]
    fn pick_mob_material_other_claim_uses_muted_red() {
        let mats = dummy_materials();
        let h = pick_mob_material(&mats, 0x4242, 0xCAFE, false);
        assert!(
            std::ptr::eq(h, &mats.mob_claimed_other),
            "other player's claim"
        );
        let h_unknown_self = pick_mob_material(&mats, 0x4242, 0, false);
        assert!(
            std::ptr::eq(h_unknown_self, &mats.mob_claimed_other),
            "unknown self_id falls through to other-claim",
        );
    }

    #[test]
    fn pick_mob_material_aggro_overrides_claim() {
        let mats = dummy_materials();
        let h_self = pick_mob_material(&mats, 0xCAFE, 0xCAFE, true);
        assert!(std::ptr::eq(h_self, &mats.aggro), "aggro > self-claim");
        let h_other = pick_mob_material(&mats, 0x4242, 0xCAFE, true);
        assert!(std::ptr::eq(h_other, &mats.aggro), "aggro > other-claim");
        let h_unclaimed = pick_mob_material(&mats, 0, 0xCAFE, true);
        assert!(std::ptr::eq(h_unclaimed, &mats.aggro), "aggro > unclaimed");
    }

    #[test]
    fn auto_clear_keeps_none() {
        assert!(!should_clear_target(None, &[]));
    }

    #[test]
    fn auto_clear_keeps_live_entity() {
        let ents = vec![entity_with_hp(17, Some(75))];
        assert!(!should_clear_target(Some(17), &ents));
    }

    #[test]
    fn auto_clear_drops_when_id_absent() {
        let ents = vec![entity_with_hp(99, Some(50))];
        assert!(should_clear_target(Some(17), &ents));
    }

    #[test]
    fn auto_clear_drops_when_hp_zero() {
        let ents = vec![entity_with_hp(17, Some(0))];
        assert!(should_clear_target(Some(17), &ents));
    }

    #[test]
    fn auto_clear_keeps_when_hp_unknown() {
        let ents = vec![entity_with_hp(17, None)];
        assert!(!should_clear_target(Some(17), &ents));
    }

    #[test]
    fn auto_clear_drops_other_kind() {
        let mut e = entity_with_hp(17, Some(75));
        e.kind = EntityKind::Other;
        assert!(should_clear_target(Some(17), &[e]));
    }

    #[test]
    fn auto_clear_keeps_dead_pc_for_raise() {
        let mut e = entity_with_hp(17, Some(0));
        e.kind = EntityKind::Pc;
        assert!(!should_clear_target(Some(17), &[e]));
    }

    #[test]
    fn auto_clear_drops_hidden_status_mob() {
        let mut e = entity_with_hp(17, Some(75));
        e.status = 2;
        assert!(should_clear_target(Some(17), &[e]));
    }

    // kuluu-2sqm: self's snapshot entity reports look = None on pos-only
    // updates. Clearing LookComp there raced ensure_self_lookcomp_system's
    // re-seed, and dispatch_look_driven_models -- which only acts on entities
    // holding a LookComp -- never requested the model, so the player rendered
    // as the bare placeholder orb for the whole session.
    #[test]
    fn look_going_none_keeps_the_last_known_lookcomp() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .add_systems(Update, sync_entity_looks_system);

        let look = EntityLook::Standard { modelid: 42 };
        let bevy_e = app.world_mut().spawn(LookComp(look)).id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(7, bevy_e);

        let mut wire = entity_with_hp(7, None);
        wire.look = None;
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.entities = vec![wire];
            state.dirty = true;
        }
        app.update();

        assert_eq!(
            app.world().get::<LookComp>(bevy_e).map(|l| l.0),
            Some(look),
            "a look the server stopped reporting must not clear the component"
        );
    }

    #[test]
    fn a_talk_releases_the_target_and_the_next_confirm_reselects_it_once() {
        let mut last = LastTalkTarget::default();
        let mut target = Target { id: Some(8) };
        let mut lock_on = kuluu_render_core::lock_on::LockOn {
            target_id: Some(8),
            ..Default::default()
        };
        last.release_for_talk(8, &mut target, &mut lock_on);
        assert_eq!((target.id, lock_on.target_id), (None, None));
        assert_eq!(last, LastTalkTarget(Some(8)));

        let entities = [pc_entity(8, false)];
        assert_eq!(last.take_reselect(&entities), Some(8));
        assert_eq!(last.take_reselect(&entities), None);
    }

    #[test]
    fn a_talk_target_that_left_or_cannot_be_targeted_is_forgotten() {
        let mut last = LastTalkTarget(Some(8));
        assert_eq!(last.take_reselect(&[pc_entity(9, false)]), None);
        assert_eq!(last, LastTalkTarget(None));

        let mut hidden = pc_entity(8, false);
        hidden.status = kuluu_snapshot::status_type::DISAPPEAR;
        let mut last = LastTalkTarget(Some(8));
        assert_eq!(last.take_reselect(&[hidden]), None);
    }

    pub(crate) fn pc_entity(id: u32, invis: bool) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 0,
            kind: EntityKind::Pc,
            name: None,
            pos: WireVec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: kuluu_snapshot::CharFlags {
                invis,
                ..Default::default()
            },
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    /// Flags1.InvisFlag (bit 29) hides the actor root and blanks the placeholder orb,
    /// but must NOT hide the wire root — its transparent EntityHitbox child is what keeps
    /// an invisible player targetable. Kind-gated: a stray bit on a mob changes nothing.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn invis_flag_hides_actor_root_but_keeps_wire_root_pickable() {
        let mut app = App::new();
        app.init_resource::<EntityTable>();
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Update, apply_invis_flag_system);

        let (pc_handle, invis_handle) = {
            let mut assets = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            (
                assets.add(StandardMaterial::default()),
                assets.add(StandardMaterial::default()),
            )
        };
        app.insert_resource(EntityMaterials {
            pc: pc_handle.clone(),
            invis_orb: invis_handle.clone(),
            ..dummy_materials()
        });

        // Another player's wire root, shaped like scene.rs spawns it: visible root,
        // placeholder orb material, transparent hitbox child with explicit Visible.
        let root = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 7,
                    act_index: 0,
                    kind: EntityKind::Pc,
                },
                Visibility::default(),
                MeshMaterial3d(pc_handle.clone()),
            ))
            .id();
        let hitbox = app
            .world_mut()
            .spawn((Visibility::Visible, ChildOf(root)))
            .id();

        let actor_root = app.world_mut().spawn(Visibility::default()).id();
        app.world_mut()
            .entity_mut(root)
            .insert(crate::ffxi_actor_render::FfxiRenderRoot(actor_root));

        // A mob carrying the same bit must be untouched (LSB sets InvisFlag for PCs only).
        let mob_root = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 8,
                    act_index: 0,
                    kind: EntityKind::Mob,
                },
                Visibility::default(),
            ))
            .id();
        let mob_actor = app.world_mut().spawn(Visibility::default()).id();
        app.world_mut()
            .entity_mut(mob_root)
            .insert(crate::ffxi_actor_render::FfxiRenderRoot(mob_actor));

        {
            let mut table = app.world_mut().resource_mut::<EntityTable>();
            table.upsert(&pc_entity(7, true));
            table.upsert(&kuluu_snapshot::Entity {
                kind: EntityKind::Mob,
                char_flags: kuluu_snapshot::CharFlags {
                    invis: true,
                    ..Default::default()
                },
                ..pc_entity(8, false)
            });
        }

        app.update();

        assert_eq!(
            *app.world().get::<Visibility>(actor_root).unwrap(),
            Visibility::Hidden,
            "InvisFlag PC: the actor root must be hidden"
        );
        assert_eq!(
            *app.world().get::<Visibility>(root).unwrap(),
            Visibility::default(),
            "InvisFlag PC: the wire root stays visible so its hitbox child remains pickable"
        );
        assert_eq!(
            *app.world().get::<Visibility>(hitbox).unwrap(),
            Visibility::Visible,
            "the transparent hitbox must keep its explicit Visible"
        );
        let orb_mat = app
            .world()
            .get::<MeshMaterial3d<StandardMaterial>>(root)
            .unwrap();
        assert_eq!(
            orb_mat.0.id(),
            invis_handle.id(),
            "placeholder orb is blanked to the shared transparent handle"
        );
        assert_eq!(
            *app.world().get::<Visibility>(mob_actor).unwrap(),
            Visibility::default(),
            "a stray InvisFlag bit on a mob must not hide it (PCs only)"
        );

        app.world_mut()
            .resource_mut::<EntityTable>()
            .upsert(&pc_entity(7, false));
        app.update();

        assert_eq!(
            *app.world().get::<Visibility>(actor_root).unwrap(),
            Visibility::default(),
            "flag cleared: the actor root comes back"
        );
    }

    /// The own invisible flag gives the own character the translucent decision, which keeps
    /// its model drawn and withholds its plate; a peer's player-invisibility bit hides the peer.
    /// A despawn and a cleared bit restore the ordinary decision.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn visibility_decision_covers_self_translucent_peer_hidden_and_teardown() {
        use crate::actor_visibility::ActorVisibility;

        let mut app = App::new();
        app.init_resource::<EntityTable>();
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.insert_resource(dummy_materials());
        app.add_systems(Update, apply_invis_flag_system);

        let spawn_actor = |app: &mut App, id: u32| {
            let root = app
                .world_mut()
                .spawn((
                    WorldEntity {
                        id,
                        act_index: 0,
                        kind: EntityKind::Pc,
                    },
                    Visibility::default(),
                ))
                .id();
            let model = app.world_mut().spawn(Visibility::default()).id();
            app.world_mut()
                .entity_mut(root)
                .insert(crate::ffxi_actor_render::FfxiRenderRoot(model));
            (root, model)
        };
        let (own, own_model) = spawn_actor(&mut app, 3);
        let (peer, peer_model) = spawn_actor(&mut app, 7);
        {
            let mut table = app.world_mut().resource_mut::<EntityTable>();
            table.upsert(&pc_entity(3, false));
            table.upsert(&pc_entity(7, false));
            table.set_self_id(Some(3));
        }
        let decision = |app: &App, e: Entity| *app.world().get::<ActorVisibility>(e).unwrap();
        let model_visibility = |app: &App, e: Entity| *app.world().get::<Visibility>(e).unwrap();

        app.update();
        assert_eq!(decision(&app, own), ActorVisibility::Shown);
        assert_eq!(decision(&app, peer), ActorVisibility::Shown);

        {
            let mut table = app.world_mut().resource_mut::<EntityTable>();
            table.upsert(&pc_entity(3, true));
            table.upsert(&pc_entity(7, true));
        }
        app.update();
        assert_eq!(decision(&app, own), ActorVisibility::SelfTranslucent);
        assert_eq!(
            model_visibility(&app, own_model),
            Visibility::default(),
            "the own body stays drawn, translucent"
        );
        assert_eq!(decision(&app, peer), ActorVisibility::Hidden);
        assert_eq!(model_visibility(&app, peer_model), Visibility::Hidden);

        {
            let mut table = app.world_mut().resource_mut::<EntityTable>();
            table.upsert(&pc_entity(3, false));
            table.upsert(&pc_entity(7, false));
        }
        app.update();
        assert_eq!(decision(&app, own), ActorVisibility::Shown, "cleared");
        assert_eq!(decision(&app, peer), ActorVisibility::Shown);
        assert_eq!(model_visibility(&app, peer_model), Visibility::default());

        // Teardown: a despawned actor leaves no decision behind.
        app.world_mut().despawn(peer);
        app.update();
        assert!(app.world().get::<ActorVisibility>(peer).is_none());
    }

    /// While invisible the own character keeps the translucent body, and its plate shows while
    /// the own player takes part in a running event. The event end restores the hidden plate.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn own_invisible_plate_shows_during_an_event_and_hides_after() {
        use crate::actor_visibility::ActorVisibility;
        use crate::event_other_pcs::EventOtherPcHide;

        let mut app = App::new();
        app.init_resource::<EntityTable>();
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.insert_resource(dummy_materials());
        app.add_systems(Update, apply_invis_flag_system);
        let own = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 3,
                    act_index: 0,
                    kind: EntityKind::Pc,
                },
                Visibility::default(),
            ))
            .id();
        {
            let mut table = app.world_mut().resource_mut::<EntityTable>();
            table.upsert(&pc_entity(3, true));
            table.set_self_id(Some(3));
        }
        let decision = |app: &App| *app.world().get::<ActorVisibility>(own).unwrap();

        app.update();
        assert_eq!(decision(&app), ActorVisibility::SelfTranslucent);

        app.insert_resource(EventOtherPcHide::with_mode(0));
        app.update();
        assert_eq!(
            decision(&app),
            ActorVisibility::SelfTranslucent,
            "event open, own actor not admitted"
        );
        app.insert_resource(EventOtherPcHide::with_mode(0).with_participant(3));
        app.update();
        assert_eq!(decision(&app), ActorVisibility::SelfTranslucentNamed);
        assert!(!decision(&app).hides_nameplate() && decision(&app).translucent());

        app.world_mut().resource_mut::<EventOtherPcHide>().clear();
        app.update();
        assert_eq!(decision(&app), ActorVisibility::SelfTranslucent);

        app.insert_resource(EventOtherPcHide::with_mode(0).with_participant(3));
        app.world_mut()
            .resource_mut::<EntityTable>()
            .upsert(&pc_entity(3, false));
        app.update();
        assert_eq!(decision(&app), ActorVisibility::Shown);
    }

    /// A dead mob whose despawn phase no longer draws its body also loses the placeholder orb
    /// that stands in for an unresolved model (kuluu-next-w7r7.18).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_gone_corpse_blanks_its_placeholder_orb() {
        use crate::corpse_fade::{ActorDespawnSequence, DespawnPhase};

        let mut app = App::new();
        app.init_resource::<EntityTable>();
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Update, apply_invis_flag_system);
        let (mob_handle, invis_handle) = {
            let mut assets = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            (
                assets.add(StandardMaterial::default()),
                assets.add(StandardMaterial::default()),
            )
        };
        app.insert_resource(EntityMaterials {
            invis_orb: invis_handle.clone(),
            ..dummy_materials()
        });
        let actor = app.world_mut().spawn(Visibility::default()).id();
        let root = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 5,
                    act_index: 0,
                    kind: EntityKind::Mob,
                },
                Visibility::default(),
                MeshMaterial3d(mob_handle.clone()),
                crate::ffxi_actor_render::FfxiRenderRoot(actor),
                ActorDespawnSequence {
                    elapsed: 1.0,
                    phase: DespawnPhase::Hold,
                },
            ))
            .id();
        let orb = |app: &App| {
            app.world()
                .get::<MeshMaterial3d<StandardMaterial>>(root)
                .unwrap()
                .0
                .id()
        };
        app.update();
        assert_eq!(orb(&app), mob_handle.id(), "a held corpse keeps its orb");
        for phase in [DespawnPhase::Gone, DespawnPhase::Disappeared] {
            app.world_mut()
                .get_mut::<ActorDespawnSequence>(root)
                .unwrap()
                .phase = phase;
            app.update();
            assert_eq!(orb(&app), invis_handle.id(), "{phase:?} blanks the orb");
        }
    }

    /// The local player's event hides another player's actor root and placeholder orb.
    /// The local player and an NPC stay drawn, and the end of the hide restores the orb.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_event_hides_other_pc_actor_roots_until_it_ends() {
        use crate::event_other_pcs::EventOtherPcHide;

        let mut app = App::new();
        app.init_resource::<EntityTable>();
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Update, apply_invis_flag_system);
        let (pc_handle, invis_handle) = {
            let mut assets = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            (
                assets.add(StandardMaterial::default()),
                assets.add(StandardMaterial::default()),
            )
        };
        app.insert_resource(EntityMaterials {
            pc: pc_handle.clone(),
            invis_orb: invis_handle.clone(),
            ..dummy_materials()
        });

        let mut spawn = |id: u32, kind: EntityKind, orb: bool| {
            let actor = app.world_mut().spawn(Visibility::default()).id();
            let mut root = app.world_mut().spawn((
                WorldEntity {
                    id,
                    act_index: 0,
                    kind,
                },
                Visibility::default(),
                crate::ffxi_actor_render::FfxiRenderRoot(actor),
            ));
            if orb {
                root.insert(MeshMaterial3d(pc_handle.clone()));
            }
            (root.id(), actor)
        };
        let (other_root, other_actor) = spawn(8, EntityKind::Pc, true);
        let (_, self_actor) = spawn(7, EntityKind::Pc, false);
        let (_, npc_actor) = spawn(9, EntityKind::Npc, false);
        {
            let mut table = app.world_mut().resource_mut::<EntityTable>();
            table.set_self_id(Some(7));
            for id in [7, 8] {
                table.upsert(&pc_entity(id, false));
            }
            table.upsert(&kuluu_snapshot::Entity {
                kind: EntityKind::Npc,
                ..pc_entity(9, false)
            });
        }
        let vis = |app: &App, e: Entity| *app.world().get::<Visibility>(e).unwrap();
        let orb = |app: &App| {
            app.world()
                .get::<MeshMaterial3d<StandardMaterial>>(other_root)
                .unwrap()
                .0
                .id()
        };

        app.insert_resource(EventOtherPcHide::with_mode(0x2003));
        app.update();
        assert_eq!(vis(&app, other_actor), Visibility::Hidden);
        assert_eq!(orb(&app), invis_handle.id());
        assert_eq!(
            vis(&app, other_root),
            Visibility::default(),
            "still pickable"
        );
        assert_eq!(vis(&app, self_actor), Visibility::default());
        assert_eq!(vis(&app, npc_actor), Visibility::default());

        app.insert_resource(EventOtherPcHide::default());
        app.update();
        assert_eq!(vis(&app, other_actor), Visibility::default());
        assert_eq!(orb(&app), pc_handle.id());
    }

    /// An event that withholds non-participants blanks an NPC's orb, and its
    /// end restores the NPC orb with no snapshot change.
    #[test]
    fn an_event_hide_restores_a_withheld_npc_orb() {
        use crate::event_other_pcs::{EventOtherPcHide, MODE_HIDES_NON_PARTICIPANTS};

        let mut app = App::new();
        app.init_resource::<EntityTable>();
        app.insert_resource(Assets::<StandardMaterial>::default());
        app.add_systems(Update, apply_invis_flag_system);
        let (npc_handle, invis_handle) = {
            let mut assets = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            (
                assets.add(StandardMaterial::default()),
                assets.add(StandardMaterial::default()),
            )
        };
        app.insert_resource(EntityMaterials {
            npc: npc_handle.clone(),
            invis_orb: invis_handle.clone(),
            ..dummy_materials()
        });
        let npc_id = 9;
        let root = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: npc_id,
                    act_index: 0,
                    kind: EntityKind::Npc,
                },
                Visibility::default(),
                MeshMaterial3d(npc_handle.clone()),
            ))
            .id();
        {
            let mut table = app.world_mut().resource_mut::<EntityTable>();
            table.set_self_id(Some(npc_id + 1));
            table.upsert(&kuluu_snapshot::Entity {
                kind: EntityKind::Npc,
                ..pc_entity(npc_id, false)
            });
        }
        let orb = |app: &App| {
            app.world()
                .get::<MeshMaterial3d<StandardMaterial>>(root)
                .unwrap()
                .0
                .id()
        };

        app.insert_resource(EventOtherPcHide::with_mode(MODE_HIDES_NON_PARTICIPANTS));
        app.update();
        assert_eq!(orb(&app), invis_handle.id());

        app.insert_resource(EventOtherPcHide::default());
        app.update();
        assert_eq!(orb(&app), npc_handle.id());
    }

    fn retarget_app() -> App {
        let mut app = App::new();
        app.init_resource::<kuluu_render_core::snapshot::EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<kuluu_render_core::lock_on::LockOn>()
            .init_resource::<kuluu_render_core::lock_on::AssistLockRequest>()
            .add_systems(Update, apply_server_retarget_system);
        app
    }

    /// The reference locks on to the target `/assist` takes: an armed request
    /// turns the lock on when the retarget lands, once.
    #[test]
    fn an_armed_assist_locks_on_to_the_taken_target() {
        let mut app = retarget_app();
        push_snapshot(&mut app, &[22]);
        app.world_mut()
            .resource_mut::<kuluu_render_core::lock_on::AssistLockRequest>()
            .arm(0.0);
        push_event(&mut app, retarget_to(22));
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(22));
        assert_eq!(
            app.world()
                .resource::<kuluu_render_core::lock_on::LockOn>()
                .target_id,
            Some(22)
        );
    }

    /// Engage and auto-target pushes carry no assist request and never lock.
    #[test]
    fn an_unrequested_retarget_does_not_lock() {
        let mut app = retarget_app();
        push_snapshot(&mut app, &[22]);
        push_event(&mut app, retarget_to(22));
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(22));
        assert!(app
            .world()
            .resource::<kuluu_render_core::lock_on::LockOn>()
            .target_id
            .is_none());
    }

    /// An assistee with no battle target draws no push: nothing is locked.
    #[test]
    fn an_assist_without_a_push_locks_nothing() {
        let mut app = retarget_app();
        push_snapshot(&mut app, &[22]);
        app.world_mut()
            .resource_mut::<kuluu_render_core::lock_on::AssistLockRequest>()
            .arm(0.0);
        app.update();
        assert!(app
            .world()
            .resource::<kuluu_render_core::lock_on::LockOn>()
            .target_id
            .is_none());
    }

    /// A fresh authoritative frame carrying `ids`, as ingest would leave it.
    fn push_snapshot(app: &mut App, ids: &[u32]) {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.entities = ids
            .iter()
            .map(|&id| entity_with_hp(id, Some(100)))
            .collect();
        state.dirty = true;
    }

    fn push_event(app: &mut App, ev: kuluu_snapshot::ViewerEvent) {
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(ev);
    }

    fn retarget_to(id: u32) -> kuluu_snapshot::ViewerEvent {
        kuluu_snapshot::ViewerEvent::TargetChanged {
            target_id: Some(id),
        }
    }

    /// The server-pushed retarget (s2c 0x058 ASSIST, 0x058_assist.cpp) is what
    /// makes `/assist` and auto-target-after-kill move the cursor.
    #[test]
    fn server_retarget_moves_the_target() {
        let mut app = retarget_app();
        push_snapshot(&mut app, &[11, 22]);
        app.world_mut().resource_mut::<Target>().id = Some(11);
        push_event(&mut app, retarget_to(22));
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(22));
    }

    /// LSB emits `AssistNo` 0 from `CCharEntity::OnChangeTarget` when the
    /// target went away; dropping the cursor there is not established
    /// behaviour, and `auto_clear_target_system` already handles the entity
    /// actually leaving the scene.
    #[test]
    fn zero_assist_no_leaves_the_target_alone() {
        let mut app = retarget_app();
        push_snapshot(&mut app, &[11]);
        app.world_mut().resource_mut::<Target>().id = Some(11);
        push_event(
            &mut app,
            kuluu_snapshot::ViewerEvent::TargetChanged { target_id: None },
        );
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(11));
    }

    /// The cursor is a global index, so an event the ring already evicted must
    /// not be replayed and a later local retarget must not be undone.
    #[test]
    fn retarget_is_edge_triggered_not_reapplied() {
        let mut app = retarget_app();
        push_snapshot(&mut app, &[22, 33]);
        push_event(&mut app, retarget_to(22));
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(22));

        app.world_mut().resource_mut::<Target>().id = Some(33);
        app.update();
        assert_eq!(
            app.world().resource::<Target>().id,
            Some(33),
            "an already-drained event must not re-fire"
        );
    }

    #[derive(Resource, Default)]
    struct TargetChanges(u32);

    fn count_target_changes(target: Res<Target>, mut changes: ResMut<TargetChanges>) {
        if target.is_changed() {
            changes.0 += 1;
        }
    }

    /// `ResMut` marks the resource changed on any deref, so a repeat 0x058 for
    /// the target we already have must not touch `Target` at all - LSB pushes
    /// one from `CPlayerController::Engage` and one per `CAttackState::
    /// UpdateTarget` auto-target, and every touch costs a c2s ChangeTarget.
    #[test]
    fn a_repeat_retarget_does_not_touch_the_target() {
        let mut app = retarget_app();
        app.init_resource::<TargetChanges>().add_systems(
            Update,
            count_target_changes.after(apply_server_retarget_system),
        );
        push_snapshot(&mut app, &[22]);
        app.world_mut().resource_mut::<Target>().id = Some(22);
        app.update();
        let before = app.world().resource::<TargetChanges>().0;

        push_event(&mut app, retarget_to(22));
        app.update();
        assert_eq!(
            app.world().resource::<TargetChanges>().0,
            before,
            "the same target re-pushed must not tick change detection"
        );
    }

    /// A held lock is a flag over the one target slot in retail's model
    /// (research/xim Actor.kt createFrom), so a server-side target change carries
    /// the lock with it instead of leaving camera and target panel on
    /// different mobs.
    #[test]
    fn a_held_lock_follows_the_server_retarget() {
        let mut app = retarget_app();
        push_snapshot(&mut app, &[11, 22]);
        app.world_mut().resource_mut::<Target>().id = Some(11);
        app.world_mut()
            .resource_mut::<kuluu_render_core::lock_on::LockOn>()
            .target_id = Some(11);
        push_event(&mut app, retarget_to(22));
        app.update();
        assert_eq!(
            app.world()
                .resource::<kuluu_render_core::lock_on::LockOn>()
                .target_id,
            Some(22)
        );
    }

    #[test]
    fn an_unlocked_camera_stays_unlocked_through_a_retarget() {
        let mut app = retarget_app();
        push_snapshot(&mut app, &[22]);
        push_event(&mut app, retarget_to(22));
        app.update();
        assert_eq!(
            app.world()
                .resource::<kuluu_render_core::lock_on::LockOn>()
                .target_id,
            None
        );
    }

    /// The 0x058 (0x058_assist.cpp) rides the event channel while the entity
    /// rides the snapshot, so the retarget can arrive first. Applying it
    /// straight away would hand
    /// `auto_clear_target_system` a target with no entity, which drops it for
    /// good.
    #[test]
    fn a_retarget_waits_for_its_entity_to_arrive() {
        let mut app = retarget_app();
        push_snapshot(&mut app, &[11]);
        app.world_mut().resource_mut::<Target>().id = Some(11);
        push_event(&mut app, retarget_to(22));
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(11));

        push_snapshot(&mut app, &[11, 22]);
        app.update();
        assert_eq!(app.world().resource::<Target>().id, Some(22));
    }

    #[test]
    fn a_retarget_whose_entity_never_arrives_expires() {
        let mut app = retarget_app();
        push_event(&mut app, retarget_to(22));
        for _ in 0..RETARGET_ENTITY_WAIT_FRAMES {
            push_snapshot(&mut app, &[11]);
            app.update();
        }

        push_snapshot(&mut app, &[11, 22]);
        app.update();
        assert_eq!(
            app.world().resource::<Target>().id,
            None,
            "a stale retarget must not fire once its entity finally shows up"
        );
    }

    /// An entity present but not targetable is one `auto_clear_target_system`
    /// would clear right after, so it does not count as arrived.
    #[test]
    fn an_untargetable_entity_does_not_satisfy_a_retarget() {
        let mut app = retarget_app();
        push_event(&mut app, retarget_to(22));
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.entities = vec![entity_with_hp(22, Some(0))];
        state.dirty = true;
        app.update();
        assert_eq!(app.world().resource::<Target>().id, None);
    }

    fn entity_with_hp(id: u32, hp_pct: Option<u8>) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 0,
            kind: EntityKind::Mob,
            name: None,
            pos: WireVec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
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
}

#[cfg(test)]
mod lock_on_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use kuluu_render_core::lock_on::LockOn;

    fn targetable_entity(id: u32) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Mob,
            name: None,
            pos: kuluu_snapshot::Vec3::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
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
            name_vis: None,
        }
    }

    #[test]
    fn auto_clear_never_invents_a_camera_lock() {
        let mut scene = kuluu_render_core::snapshot::SceneState::default();
        scene.snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: 42,
            attack_issued: true,
        });
        scene.snapshot.entities = vec![targetable_entity(7), targetable_entity(42)];

        let mut world = World::new();
        world.insert_resource(scene);
        world.insert_resource(Target::default());
        world.insert_resource(LockOn::default());
        world.run_system_once(auto_clear_target_system).unwrap();
        // Lock creation belongs to the client's engage input system;
        // auto-clear only drops a lock
        // whose entity is gone or no longer targetable.
        assert_eq!(world.resource::<LockOn>().target_id, None);

        world.resource_mut::<LockOn>().target_id = Some(7);
        world.run_system_once(auto_clear_target_system).unwrap();
        assert_eq!(world.resource::<LockOn>().target_id, Some(7));
    }

    /// Another party member's kill (HP 0 under their claim) or the despawn
    /// releases the target and the lock, whoever caused the death.
    #[test]
    fn a_target_another_actor_defeats_releases_target_and_lock() {
        const PARTNER: u32 = 2;
        let mut defeated = targetable_entity(42);
        defeated.hp_pct = Some(0);
        defeated.claim_id = PARTNER;
        defeated.bt_target_id = PARTNER;
        for entities in [vec![defeated], Vec::new()] {
            let mut scene = kuluu_render_core::snapshot::SceneState::default();
            scene.snapshot.entities = entities;
            let mut world = World::new();
            world.insert_resource(scene);
            world.insert_resource(Target { id: Some(42) });
            world.insert_resource(LockOn {
                target_id: Some(42),
                ..Default::default()
            });
            world.run_system_once(auto_clear_target_system).unwrap();
            assert_eq!(world.resource::<Target>().id, None);
            assert_eq!(world.resource::<LockOn>().target_id, None);
        }
    }

    /// The own defeat releases the target and the lock (kuluu-next-ewrr.1).
    #[test]
    fn the_own_defeat_releases_target_and_lock() {
        let mut scene = kuluu_render_core::snapshot::SceneState::default();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.party = vec![kuluu_snapshot::PartyMember {
            id: 1,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }];
        scene.snapshot.entities = vec![targetable_entity(42)];
        let mut world = World::new();
        world.insert_resource(scene);
        world.insert_resource(Target { id: Some(42) });
        world.insert_resource(LockOn {
            target_id: Some(42),
            ..Default::default()
        });
        world.run_system_once(auto_clear_target_system).unwrap();
        assert_eq!(world.resource::<Target>().id, None);
        assert_eq!(world.resource::<LockOn>().target_id, None);
    }
}

#[cfg(test)]
mod self_facing_tests {
    use super::*;

    mod reversal;

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_secs_f64(1.0 / 30.0),
            ))
            .init_resource::<SceneState>()
            .init_resource::<crate::combat_stance::SelfMoveIntent>()
            .init_resource::<crate::combat_stance::SelfPublishedFacing>()
            .insert_resource(kuluu_render_core::view_camera::CameraMode::Chase)
            .init_resource::<kuluu_render_core::lock_on::LockOn>()
            .init_resource::<SelfFacingHistory>()
            .add_systems(Update, self_visual_yaw_system);
        let player = app.world_mut().spawn((IsSelf, Transform::default())).id();
        app.update();
        (app, player)
    }

    fn move_left(app: &mut App, player: Entity) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .heading = 192;
        app.world_mut()
            .resource_mut::<crate::combat_stance::SelfMoveIntent>()
            .moving = true;
        for _ in 0..8 {
            app.world_mut()
                .get_mut::<Transform>(player)
                .unwrap()
                .translation
                .z -= 0.17;
            app.update();
        }
        app.world_mut()
            .resource_mut::<crate::combat_stance::SelfMoveIntent>()
            .moving = false;
    }

    /// Head-on push at the Port San d'Oria wall from reference trace ref-rel2 (kuluu-next-0cy.33).
    /// Kuluu's body alternates 19.3408/19.5074, a 5.0 yalm/s step each 1/30 s frame. The reference
    /// steps 0.170 in its 34 ms frame, and after a release on the ejection frame it turns on exactly
    /// 3 frames to pi*(1-0.765625^3); after the penetrating frame it holds.
    /// The Transform here sits at an interpolated midpoint that must not reach facing.
    /// With `paired`, each render frame closes two terrain frames, as a live render phase can.
    fn release_after_head_on_push(back_phase: bool, paired: bool) -> Vec<f32> {
        const STEP: f32 = 5.0 / 30.0;
        let (mut app, player) = app();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1.0 / 60.0),
        ))
        .insert_resource(SelfMotionCadence {
            enabled: true,
            period: 1.0 / 30.0,
            ..default()
        })
        .insert_resource(crate::combat_stance::SelfMoveIntent {
            moving: true,
            travel: Vec2::X * (5.0 / 60.0),
            ..default()
        });
        app.world_mut().entity_mut(player).insert((
            Transform::from_xyz(19.3408, 0.0, 142.0).with_rotation(Quat::from_rotation_y(-1e-3)),
            CurrRenderPos(Vec3::new(19.3408, 0.0, 142.0)),
        ));
        app.update();
        let close = |app: &mut App, x: f32| {
            app.world_mut()
                .get_mut::<CurrRenderPos>(player)
                .unwrap()
                .0
                .x = x;
            let travel = app
                .world()
                .resource::<crate::combat_stance::SelfMoveIntent>()
                .travel;
            let mut cadence = app.world_mut().resource_mut::<SelfMotionCadence>();
            cadence.frames += 1;
            cadence.record(Vec2::new(x, 142.0), travel);
        };
        let render = |app: &mut App| {
            for phase in [0.25, 0.75] {
                app.world_mut()
                    .get_mut::<Transform>(player)
                    .unwrap()
                    .translation
                    .x = 19.3408 + STEP * phase;
                app.update();
            }
            let forward = app.world().get::<Transform>(player).unwrap().rotation * Vec3::X;
            forward.z.atan2(forward.x)
        };
        let pushes = if back_phase { 60 } else { 59 };
        for n in 0..pushes {
            close(&mut app, if n % 2 == 0 { 19.3408 + STEP } else { 19.3408 });
            if !paired || n % 2 == 1 || n + 1 == pushes {
                render(&mut app);
            }
        }
        let rest = if back_phase { 19.3408 } else { 19.3408 + STEP };
        app.insert_resource(crate::combat_stance::SelfMoveIntent::default());
        (0..8)
            .map(|_| {
                close(&mut app, rest);
                render(&mut app)
            })
            .collect()
    }

    #[test]
    fn release_turn_reads_walker_frames_not_the_interpolated_transform() {
        let frames = 3.0 / 30.0 / crate::motion_facing::REFERENCE_FRAME_SECONDS;
        let settled = std::f32::consts::PI * (1.0 - 0.765625_f32.powf(frames));
        for paired in [false, true] {
            let back = release_after_head_on_push(true, paired);
            let turning = back.windows(2).filter(|w| w[1] != w[0]).count() + 1;
            assert_eq!(
                turning, 3,
                "paired {paired} back-phase release yaw {back:?}"
            );
            assert!(
                (back[7] - settled).abs() < 1e-3,
                "paired {paired} back-phase release yaw {back:?}"
            );
            let forward = release_after_head_on_push(false, paired);
            assert!(
                forward.iter().all(|yaw| yaw.abs() < 1e-3),
                "paired {paired} forward-phase release yaw {forward:?}"
            );
        }
    }

    #[test]
    fn packet_facing_follows_the_drawn_body_on_a_slide_and_in_a_corner() {
        let (mut app, player) = app();
        let published = |app: &App| {
            app.world()
                .resource::<crate::combat_stance::SelfPublishedFacing>()
                .0
        };
        assert_eq!(published(&app), None, "a standing body sends its heading");
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .heading = 192;
        app.world_mut()
            .resource_mut::<crate::combat_stance::SelfMoveIntent>()
            .moving = true;
        for _ in 0..60 {
            app.world_mut()
                .get_mut::<Transform>(player)
                .unwrap()
                .translation
                .z -= 0.17;
            app.update();
        }
        assert_eq!(published(&app), Some(192), "a straight run");
        // A slide: travel is requested toward byte 192 while the wall turns the motion to +X.
        app.world_mut()
            .insert_resource(crate::combat_stance::SelfMoveIntent {
                moving: true,
                travel: Vec2::new(0.1, -0.17),
                ..default()
            });
        for _ in 0..60 {
            app.world_mut()
                .get_mut::<Transform>(player)
                .unwrap()
                .translation
                .x += 0.1;
            app.update();
        }
        let slide = published(&app);
        assert!(matches!(slide, Some(0 | 255)), "slide {slide:?}");
        // A corner: the body stops against both walls while the key stays down.
        for _ in 0..60 {
            app.update();
        }
        let requested = crate::combat_stance::facing_byte_for_yaw((-0.17_f32).atan2(0.1));
        assert_eq!(published(&app), Some(requested), "a blocked body");
        // Release, then a turn in place: the movement owner's heading takes the packet back.
        app.world_mut()
            .insert_resource(crate::combat_stance::SelfMoveIntent::default());
        app.update();
        assert_eq!(
            published(&app),
            Some(requested),
            "rest keeps the drawn facing"
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .heading = 64;
        app.update();
        assert_eq!(published(&app), None, "a standing turn");
    }

    #[test]
    fn head_on_wall_push_holds_the_body_toward_the_requested_travel() {
        let (mut app, player) = app();
        app.world_mut()
            .insert_resource(crate::combat_stance::SelfMoveIntent {
                moving: true,
                travel: Vec2::X * 0.17,
                ..default()
            });
        for frame in 0..60 {
            app.world_mut()
                .get_mut::<Transform>(player)
                .unwrap()
                .translation
                .x = if frame % 2 == 0 { 0.17 } else { 0.0 };
            app.update();
            let rotation = app.world().get::<Transform>(player).unwrap().rotation;
            assert!(
                rotation.angle_between(Quat::IDENTITY) < 1e-4,
                "frame {frame}: {rotation:?}"
            );
        }
    }

    #[test]
    fn motion_settles_without_erasing_the_later_standing_turn() {
        let (mut app, player) = app();
        move_left(&mut app, player);
        for _ in 0..120 {
            app.update();
        }
        let stopped = app.world().get::<Transform>(player).unwrap().rotation;
        let gap = stopped.angle_between(heading_to_quat(192));
        assert!(gap > 0.005 && gap < 0.1, "motion stop gap {gap}");
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .heading = 64;
        for _ in 0..120 {
            app.update();
        }
        assert!(
            app.world()
                .get::<Transform>(player)
                .unwrap()
                .rotation
                .angle_between(heading_to_quat(64))
                < 0.001
        );
    }

    #[test]
    fn lock_handoff_and_replacement_actor_discard_motion_history() {
        let (mut app, player) = app();
        move_left(&mut app, player);
        app.world_mut()
            .resource_mut::<kuluu_render_core::lock_on::LockOn>()
            .target_id = Some(7);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .heading = 0;
        for _ in 0..60 {
            app.update();
        }
        assert!(
            app.world()
                .get::<Transform>(player)
                .unwrap()
                .rotation
                .angle_between(Quat::IDENTITY)
                < 0.001
        );
        app.world_mut()
            .resource_mut::<kuluu_render_core::lock_on::LockOn>()
            .target_id = None;
        app.world_mut().despawn(player);
        let replacement = app.world_mut().spawn((IsSelf, Transform::default())).id();
        for _ in 0..60 {
            app.update();
        }
        assert!(
            app.world()
                .get::<Transform>(replacement)
                .unwrap()
                .rotation
                .angle_between(Quat::IDENTITY)
                < 0.001
        );
    }
}
