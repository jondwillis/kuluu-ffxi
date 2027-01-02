//! Footstep sound effects of actor motion, for the local player and every other actor.
//!
//! Observed baseline (pinned reference 4cb22de, game 30261102_0, baseline profile, silent
//! sound log): a Hume running in Southern San d'Oria requests se101005 about every 350 ms;
//! in West Ronfaure it requests se101006 on grass and se101001 on the dirt path. Engaging
//! requests one se101006 with the weapon draw sound. Nothing plays at rest.
//!
//! Selection is game data. The step's id is the zone DAT `fses` entry named by
//! [`ffxi_dat::footstep::footstep_dat_id`] from the collision terrain under the player and
//! the feet Info material and size bytes. Those three inputs reproduce every observed id.
//! While the zone draws its `rain`, `squl` or `bolt` weather set, the `fser` table stands in
//! for `fses`. A zone that draws `suny` under server rain stays dry
//! (docs/footstep-gaps-paired-survey-b64a-w140-20261228.json). A name the table lacks plays [`FALLBACK_FOOT_SOUND`] (static reading,
//! docs/charts/audio-large-model-footsteps.md; no trial).
//!
//! Timing comes from the motion. The footstep routine of `FFXiMain.dll` (reference recomp
//! `f_100d4bc0`) samples the foot standard joints each frame. A step lands when a foot's
//! height in the actor's y-down pose space goes from below 0.0 to 0.0 or above. The Hume
//! run clip crosses once per foot every 10 motion frames, which gives the observed
//! cadence. The idle and battle-stance clips keep both feet on the ground, so a stopped
//! player is silent. A stance change that lifts a foot steps too.
//!
//! A routine pose change on a standing actor lifts feet as well, and the reference requests
//! nothing for it. A landing therefore steps only while the actor moves or is engaged. A
//! flying actor is the exception: it sounds at each wing beat while it is still.
//!
//! Every actor's motion step, the local player's too, is mixed by the positional law from
//! the camera eye, at a lower base while walking, centred and once
//! (docs/charts/audio-own-footstep-volume.md, static reading, and
//! docs/other-actor-footstep-rule-reference-observations-implement-0e8f-w62-20261224.json).
//! No step starts [`STEP_START_YALMS`] or more from the eye. Another actor more than about
//! a yalm behind the camera in view depth makes none.
//!
//! Event opcode 0x61 with a zero operand stops the whole routine of the event actor: no step
//! sound, footmark or ground effect until a nonzero operand or event end. Event opcode 0xAB
//! case 8 lifts the motion test, so a standing actor steps too; case 7 restores it
//! (docs/charts/npc-event-opcodes-stepped-over.md, static reading).
//!
//! A routine can request a step itself (stage [`ffxi_dat::scheduler::FOOTSTEP_SOUND_OPCODE`],
//! the `dead` routine's body fall). That step serves every actor and reads terrain
//! [`BODY_FALL_TERRAIN`], not the surface under it.
//!
//! Not reproduced: the two earlier fallbacks for a missing name, to material 2 and to the
//! model's own directory.

use std::collections::HashMap;

use bevy::prelude::*;
use ffxi_dat::cib::MovementType;
use ffxi_dat::footstep::{footstep_dat_id, FootstepTables, BODY_FALL_TERRAIN};
use ffxi_dat::scheduler::StageKind;
use ffxi_dat::skel::standard_position;
use ffxi_dat::weather::WeatherTypeId;

use super::{
    SfxEvent, SfxListenerQuery, ATTACHED_VERTICAL_WEIGHT, SOUND_FAR_DEFAULT, SOUND_NEAR_DEFAULT,
};
use crate::scheduler_runtime::body_stage::ForcedSteps;
use crate::scheduler_runtime::SchedulerStageEvent;
use ffxi_actor::actor_state::EngageAnimationState;
use kuluu_render_actors::ffxi_actor_render::FfxiRenderActor;
use kuluu_render_actors::look_resolver;
use kuluu_render_core::components::LookComp;
use kuluu_render_gfx::weather::ZoneWeather;

/// Foot standard joints whose landing the routine tests. The first [`BIPED_FEET`] serve
/// every actor; a Large model adds the other two.
const FEET: [usize; 4] = [
    standard_position::RIGHT_FOOT,
    standard_position::LEFT_FOOT,
    standard_position::LARGE_FOOT_A,
    standard_position::LARGE_FOOT_B,
];
const BIPED_FEET: usize = 2;

/// Volume bases of an actor's motion step on the 127-step index
/// (docs/other-actor-footstep-rule-reference-observations-implement-0e8f-w62-20261224.json).
const RUN_BASE_INDEX: f32 = 127.0;
const WALK_BASE_INDEX: f32 = 101.6;

/// View depth from the camera eye below which the reference does not pose an actor, so it
/// makes no step at any distance (the same record). Negative depth is behind the eye.
const UNPOSED_VIEW_DEPTH: f32 = -1.0;

/// The unweighted distance from the camera eye at which no step starts
/// (docs/charts/audio-own-footstep-volume.md).
const STEP_START_YALMS: f32 = 30.0;

/// Pose-space height of the ground plane. The pose space is y-down, so a raised foot
/// reads below it.
const GROUND_HEIGHT: f32 = 0.0;

/// The equipment-table slot of the feet. Its Info supplies the material and size bytes
/// for a PC; an empty slot resolves to the race's bare-feet model, which has its own Info.
const FEET_SLOT: u8 = 5;

/// The sound of the resource `foot` (`ROM/0/0.DAT`, directory `syst/soun`), the last
/// fallback for a step name.
pub const FALLBACK_FOOT_SOUND: u32 = 12;

/// Applies the landing test to one actor's feet across frames.
#[derive(Debug, Default, Clone)]
pub struct FootContacts {
    previous: [Option<f32>; FEET.len()],
}

impl FootContacts {
    /// Records this frame's foot heights and returns which feet landed. A foot with no
    /// sample in the previous frame cannot land, so a newly spawned or re-entered actor
    /// does not step on its first frame.
    pub fn update(&mut self, heights: [Option<f32>; FEET.len()]) -> [bool; FEET.len()] {
        let mut landed = [false; FEET.len()];
        for (i, height) in heights.into_iter().enumerate() {
            landed[i] = matches!(
                (self.previous[i], height),
                (Some(before), Some(now)) if before < GROUND_HEIGHT && now >= GROUND_HEIGHT
            );
            self.previous[i] = height;
        }
        landed
    }

    pub fn clear(&mut self) {
        self.previous = Default::default();
    }
}

/// The feet Info bytes that name a step's sound variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FootInfo {
    pub material: u8,
    pub size: u8,
}

/// The `weat/<type>` sets under which a step reads the wet table
/// (docs/charts/audio-large-model-footsteps.md). The reference compares these three tags only, so
/// a suffixed set such as `rai1` reads dry (FFXiMain.dll 30261102_0, VA 0x100D4DBB).
const WET_WEATHER_SETS: [WeatherTypeId; 3] = [*b"rain", *b"squl", *b"bolt"];

/// Whether a step reads the wet table. The set the zone draws decides, not the server weather.
fn wet_ground(weather: Option<&ZoneWeather>) -> bool {
    weather
        .and_then(ZoneWeather::active_weather_type)
        .is_some_and(|set| WET_WEATHER_SETS.contains(&set))
}

/// The sound a step on `terrain` (the MZB terrain nibble) requests. Terrain 0, the generic
/// object surface, and the feet Info sentinel compose no name and stay silent.
pub fn footstep_sound(
    tables: &FootstepTables,
    terrain: u8,
    foot: FootInfo,
    wet: bool,
) -> Option<u32> {
    let id = footstep_dat_id(terrain, foot.material, foot.size)?;
    Some(tables.sound_id(&id, wet).unwrap_or(FALLBACK_FOOT_SOUND))
}

/// The current zone DAT's footstep tables. While no zone is loaded there are no footsteps; a
/// zone that ships no tables plays the `foot` fallback for every step.
#[derive(Resource, Default)]
pub struct ZoneFootstepTables {
    file_id: Option<u32>,
    pub tables: FootstepTables,
}

/// The landing state of every actor's feet, in the zone the contacts were sampled in.
#[derive(Resource, Default)]
pub struct ActorFootsteps {
    contacts: HashMap<Entity, FootContacts>,
    zone: Option<u32>,
}

/// The feet Info of each equipped look already read, keyed by race and feet model.
#[derive(Resource, Default)]
pub struct EquippedFootInfo(HashMap<(u8, u16), Option<FootInfo>>);

pub fn load_zone_footstep_tables(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    dats: Res<kuluu_render_gfx::zone_dat::ZoneDats>,
    mut zone: ResMut<ZoneFootstepTables>,
) {
    let current = kuluu_render_core::snapshot::effective_zone_file_id(&scene.snapshot);
    if current == zone.file_id {
        return;
    }
    let std::task::Poll::Ready(dat) = dats.poll(current) else {
        if zone.file_id.is_some() {
            *zone = ZoneFootstepTables::default();
        }
        return;
    };
    let _work = kuluu_render_gfx::zone_dat::MainThreadWork::start("footstep_tables", current);
    zone.file_id = current;
    zone.tables = dat
        .map(|dat| FootstepTables::from_tree(&ffxi_dat::chunk::walk_tree(dat.bytes())))
        .unwrap_or_default();
    info!(
        target: "audio::footstep",
        file_id = ?current,
        entries = zone.tables.dry.len(),
        "zone footstep table loaded"
    );
}

/// The feet Info of one actor: an equipped look names its feet slot model, any other actor
/// its own model DAT. An equipped look that draws a monster model is such another actor.
pub(crate) fn actor_foot_info(
    look: Option<&LookComp>,
    actor: Option<&FfxiRenderActor>,
    dll: Option<&ffxi_dat::main_dll::MainDll>,
    root: Option<&ffxi_dat::archive::DatRoot>,
    equipped: &mut EquippedFootInfo,
) -> Option<FootInfo> {
    let person = look.filter(|look| look_resolver::monster_model_look(look.0).is_none());
    let Some(LookComp(kuluu_snapshot::EntityLook::Equipped { race, feet, .. })) = person else {
        return actor
            .and_then(FfxiRenderActor::primary_footstep)
            .map(|(material, size)| FootInfo { material, size });
    };
    if let Some(info) = equipped.0.get(&(*race, *feet)) {
        return *info;
    }
    let info = equipped_foot_info(dll?, root?, *race, *feet);
    info!(target: "audio::footstep", race, feet, ?info, "equipped foot info");
    equipped.0.insert((*race, *feet), info);
    info
}

/// The feet Info of an equipped look, from the model its feet slot resolves to.
fn equipped_foot_info(
    dll: &ffxi_dat::main_dll::MainDll,
    root: &ffxi_dat::archive::DatRoot,
    race: u8,
    feet: u16,
) -> Option<FootInfo> {
    look_resolver::equipment_dat_id(dll, FEET_SLOT, feet, look_resolver::drawn_look_race(race))
        .and_then(|file_id| root.resolve(file_id).ok())
        .and_then(|loc| std::fs::read(loc.path_under(root)).ok())
        .and_then(|bytes| ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes).merged_cib())
        .map(|cib| FootInfo {
            material: cib.footstep_material,
            size: cib.footstep_size,
        })
}

/// Requests the footstep of each routine [`StageKind::FootstepSound`] stage, for any actor.
pub fn emit_routine_footsteps(
    mut events: MessageReader<SchedulerStageEvent>,
    tables: Res<ZoneFootstepTables>,
    dll: Option<Res<crate::scheduler_runtime::ActionMainDll>>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
    q_actor: Query<(&Transform, Option<&LookComp>, Option<&Children>)>,
    q_render: Query<&FfxiRenderActor>,
    weather: Option<Res<ZoneWeather>>,
    mut equipped: ResMut<EquippedFootInfo>,
    mut writer: MessageWriter<SfxEvent>,
) {
    for ev in events.read() {
        if ev.stage.stage.kind != StageKind::FootstepSound {
            continue;
        }
        let Ok((transform, look, children)) = q_actor.get(ev.actor) else {
            continue;
        };
        let render = children
            .into_iter()
            .flat_map(|c| c.iter())
            .find_map(|child| q_render.get(child).ok());
        let info = actor_foot_info(
            look,
            render,
            dll.as_ref().and_then(|d| d.0.as_deref()),
            dat_root.get().map(AsRef::as_ref),
            &mut equipped,
        );
        let wet = wet_ground(weather.as_deref());
        if let Some(se_id) = info
            .filter(|_| tables.file_id.is_some())
            .and_then(|info| footstep_sound(&tables.tables, BODY_FALL_TERRAIN, info, wet))
        {
            writer.write(SfxEvent::at(se_id, transform.translation));
        }
    }
}

/// Whether the actor's motion admits a landing as a step. `idle_steps` is the event flag of 0xAB
/// case 8, or the hold of a 0xBC routine stage.
fn admits_motion_step(
    moving: bool,
    engaged: bool,
    movement_type: MovementType,
    idle_steps: bool,
) -> bool {
    moving || engaged || movement_type == MovementType::Flying || idle_steps
}

/// The heights of an actor's tested feet; None for a joint it does not test or lack.
fn foot_heights(actor: &FfxiRenderActor) -> [Option<f32>; FEET.len()] {
    let tested = if actor.movement_type() == MovementType::Large {
        FEET.len()
    } else {
        BIPED_FEET
    };
    std::array::from_fn(|i| {
        (i < tested)
            .then(|| actor.standard_point(FEET[i]).map(|p| p.y))
            .flatten()
    })
}

/// Whether a step at `position` is near enough to the eye to start. With no camera,
/// every step starts.
fn step_starts(camera: Option<&super::SfxCameraEar>, position: Vec3) -> bool {
    camera.is_none_or(|camera| camera.eye().distance(position) < STEP_START_YALMS)
}

/// An actor's motion step, mixed by the positional law from the camera eye.
fn actor_step(se_id: u32, position: Vec3, running: bool) -> SfxEvent {
    let base = if running {
        RUN_BASE_INDEX
    } else {
        WALK_BASE_INDEX
    };
    let mut step = SfxEvent::at_ranged(
        se_id,
        position,
        SOUND_NEAR_DEFAULT,
        SOUND_FAR_DEFAULT,
        ATTACHED_VERTICAL_WEIGHT,
    );
    step.volume = base / f32::from(super::se_mixer::FULL_INDEX);
    step.actor_step = true;
    step
}

/// Requests a footstep for each landing of an actor's feet.
///
/// Two feet landing on one frame make one step, as in the retail routine, which plays a
/// single sound after testing every foot. Reads the pose the actor pass published last
/// frame. Contacts reset on a zone change and while an actor cannot step, so it raises no
/// landing on the first frame it can again. No step plays for a mounted rider (the mount's
/// own motion owns those sounds), a mount, a K.O. actor without [`ForcedSteps`], another
/// actor that is hidden or unposed behind the camera, or an actor whose footstep routine an
/// event stopped.
pub fn emit_motion_footsteps(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    tables: Res<ZoneFootstepTables>,
    geometry: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    dll: Option<Res<crate::scheduler_runtime::ActionMainDll>>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
    listeners: SfxListenerQuery,
    q_actors: Query<(
        Entity,
        &FfxiRenderActor,
        &ChildOf,
        Option<&InheritedVisibility>,
    )>,
    q_owner: Query<(&GlobalTransform, Option<&LookComp>, Has<ForcedSteps>)>,
    weather: Option<Res<ZoneWeather>>,
    mut steps: ResMut<ActorFootsteps>,
    mut equipped: ResMut<EquippedFootInfo>,
    mut writer: MessageWriter<SfxEvent>,
    mut landings: MessageWriter<crate::footmark::FootLanded>,
) {
    let snap = &scene.snapshot;
    let zone = kuluu_render_core::snapshot::effective_zone_file_id(snap);
    if steps.zone != zone {
        steps.zone = zone;
        steps.contacts.clear();
    }
    let entities: HashMap<u32, &kuluu_snapshot::Entity> =
        snap.entities.iter().map(|e| (e.id, e)).collect();
    let self_mounted = snap.status_icons.contains(&super::EFFECT_MOUNTED);
    let camera = listeners.get().camera;
    let mut previous = std::mem::take(&mut steps.contacts);
    for (render_entity, actor, parent, visibility) in &q_actors {
        let Some(entity) = entities.get(&actor.world_id) else {
            continue;
        };
        let Ok((transform, look, forced)) = q_owner.get(parent.parent()) else {
            continue;
        };
        let position = transform.translation();
        let is_self = snap.self_char_id == Some(actor.world_id);
        let cannot_step = (entity.is_dead() && !forced)
            || if is_self {
                self_mounted
            } else {
                entity.mount.is_some()
                    || visibility.is_some_and(|v| !v.get())
                    || camera.is_some_and(|c| c.view_depth(position) < UNPOSED_VIEW_DEPTH)
            };
        if cannot_step {
            continue;
        }
        let mut contacts = previous.remove(&render_entity).unwrap_or_default();
        let event_flags = snap.event_actor_flags_of(actor.world_id);
        if event_flags.op_61_cleared {
            // The stopped routine keeps its last foot heights.
            steps.contacts.insert(render_entity, contacts);
            continue;
        }
        let landed = contacts.update(foot_heights(actor));
        steps.contacts.insert(render_entity, contacts);
        let engaged = actor.inputs.engage_state != EngageAnimationState::NotEngaged;
        if !landed.contains(&true)
            || !admits_motion_step(
                actor.inputs.moving,
                engaged,
                actor.movement_type(),
                event_flags.idle_steps || forced,
            )
        {
            continue;
        }
        let Some(geometry) = geometry.as_deref() else {
            continue;
        };
        let Some(terrain) = geometry.terrain_nearest(position.xz(), position.y) else {
            continue;
        };
        let running = actor.inputs.moving && !actor.inputs.walking;
        let info = actor_foot_info(
            look,
            Some(actor),
            dll.as_ref().and_then(|d| d.0.as_deref()),
            dat_root.get().map(AsRef::as_ref),
            &mut equipped,
        );
        let step = crate::footmark::StepTests {
            eye_yalms: camera.map(|c| c.eye().distance(position)),
            footstep_group: info.map_or(0, |info| info.material),
            directory_loaded: tables.file_id.is_some(),
            flying: actor.movement_type() == MovementType::Flying,
        };
        if step.pass() {
            landings.write(crate::footmark::FootLanded {
                position,
                terrain,
                running,
            });
        }
        let wet = wet_ground(weather.as_deref());
        let Some(se_id) = info
            .filter(|_| tables.file_id.is_some())
            .and_then(|info| footstep_sound(&tables.tables, terrain as u8, info, wet))
        else {
            continue;
        };
        debug!(
            target: "audio::footstep",
            world_id = actor.world_id,
            name = entity.name.as_deref().unwrap_or("-"),
            se_id,
            running,
            moving = actor.inputs.moving,
            x = position.x,
            y = position.y,
            z = position.z,
            eye = ?camera.map(|c| c.eye()),
            view_depth = ?camera.map(|c| c.view_depth(position)),
            "motion step"
        );
        if step_starts(camera.as_ref(), position) {
            writer.write(actor_step(se_id, position, running));
        }
    }
}

/// Baseline footstep sounds of every actor. Added by `system_sound::AudioPlugins`.
pub struct FootstepSoundPlugin;

impl Plugin for FootstepSoundPlugin {
    fn build(&self, app: &mut App) {
        kuluu_render_gfx::zone_dat::require_zone_dats(app);
        app.add_message::<crate::footmark::FootLanded>()
            .add_message::<SchedulerStageEvent>()
            .init_resource::<ZoneFootstepTables>()
            .init_resource::<ActorFootsteps>()
            .init_resource::<EquippedFootInfo>()
            .add_systems(
                Update,
                (
                    load_zone_footstep_tables,
                    emit_motion_footsteps,
                    emit_routine_footsteps,
                )
                    .chain()
                    .run_if(kuluu_render_core::view_camera::in_game)
                    .after(kuluu_render_gfx::zone_dat::ZoneDatSet)
                    .before(super::play_sfx_system),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_load_when_the_zone_dat_lands_late() {
        use kuluu_render_gfx::zone_dat::{app_awaiting_a_dat, land_empty_dat};
        let mut app = app_awaiting_a_dat();
        app.init_resource::<ZoneFootstepTables>()
            .add_systems(Update, load_zone_footstep_tables);
        app.update();
        assert_eq!(app.world().resource::<ZoneFootstepTables>().file_id, None);
        let file_id = land_empty_dat(&mut app);
        let loaded = app.world().resource::<ZoneFootstepTables>().file_id;
        assert_eq!(loaded, Some(file_id));
    }

    #[test]
    fn the_wet_table_follows_the_drawn_weather_set_not_the_server_weather() {
        use kuluu_render_gfx::weather::sample_zone_weather;
        use kuluu_render_gfx::weather_fx::CurrentWeather;
        use kuluu_snapshot::Weather;

        let drawn_wet = |shipped: &[WeatherTypeId], server: Weather| {
            let mut zone_weather = ZoneWeather::default();
            for &set in shipped {
                zone_weather.sets.by_type.insert(set, Default::default());
            }
            let mut app = App::new();
            app.insert_resource(zone_weather)
                .insert_resource(CurrentWeather(Some(server)))
                .init_resource::<kuluu_render_core::vana_time::VanaClock>()
                .add_systems(Update, sample_zone_weather);
            app.update();
            wet_ground(app.world().get_resource::<ZoneWeather>())
        };

        assert!(!drawn_wet(&[*b"suny"], Weather::Rain));
        assert!(drawn_wet(&[*b"suny", *b"rain"], Weather::Rain));
        assert!(!drawn_wet(&[*b"suny", *b"rain"], Weather::Sunshine));
        assert!(!wet_ground(None));
    }

    const HUME_FEET: FootInfo = FootInfo {
        material: 1,
        size: 1,
    };

    fn biped(right: Option<f32>, left: Option<f32>) -> [Option<f32>; FEET.len()] {
        [right, left, None, None]
    }

    #[test]
    fn a_foot_lands_when_it_reaches_the_ground_from_above() {
        const NONE: [bool; 4] = [false; 4];
        let mut c = FootContacts::default();
        assert_eq!(c.update(biped(Some(-0.20), Some(0.01))), NONE);
        assert_eq!(c.update(biped(Some(-0.05), Some(0.02))), NONE);
        assert_eq!(
            c.update(biped(Some(0.0), Some(0.02))),
            [true, false, false, false]
        );
        // Staying planted is not a second step.
        assert_eq!(c.update(biped(Some(0.01), Some(0.02))), NONE);
        assert_eq!(c.update(biped(Some(0.01), Some(-0.30))), NONE);
        assert_eq!(
            c.update(biped(Some(0.01), Some(0.004))),
            [false, true, false, false]
        );
        // A Large model's second pair lands too.
        c.update([None, None, Some(-0.1), Some(-0.1)]);
        assert_eq!(
            c.update([None, None, Some(0.0), Some(-0.1)]),
            [false, false, true, false]
        );
    }

    #[test]
    fn a_planted_idle_and_a_first_sample_never_step() {
        const NONE: [bool; 4] = [false; 4];
        let mut c = FootContacts::default();
        // First frame after spawn: nothing to compare against.
        assert_eq!(c.update(biped(Some(0.01), Some(0.01))), NONE);
        for _ in 0..30 {
            assert_eq!(c.update(biped(Some(0.006), Some(0.009))), NONE);
        }
        c.update(biped(Some(-0.1), Some(-0.1)));
        c.clear();
        assert_eq!(c.update(biped(Some(0.01), Some(0.01))), NONE);
        // A foot with no reference joint never steps.
        assert_eq!(c.update(biped(None, Some(0.01))), NONE);
    }

    #[test]
    fn a_still_actor_steps_only_when_it_flies() {
        let admits = |moving, engaged, kind| admits_motion_step(moving, engaged, kind, false);
        assert!(!admits(false, false, MovementType::Walking));
        assert!(!admits(false, false, MovementType::Large));
        assert!(admits(false, false, MovementType::Flying));
        assert!(admits(true, false, MovementType::Walking));
        assert!(admits(false, true, MovementType::Walking));
    }

    /// Engaging on a standing actor: the stance change lifts a foot and sets it down once, so
    /// it makes one step. The same feet on an unengaged standing actor make none.
    #[test]
    fn a_standing_engage_that_lifts_a_foot_steps_once() {
        let engage_blend = [0.006, -0.04, -0.09, -0.03, 0.007, 0.008];
        let mut c = FootContacts::default();
        let landings = engage_blend
            .into_iter()
            .filter(|&right| c.update(biped(Some(right), Some(0.009))).contains(&true))
            .count();
        assert_eq!(landings, 1);
        assert!(admits_motion_step(
            false,
            true,
            MovementType::Walking,
            false
        ));
        assert!(!admits_motion_step(
            false,
            false,
            MovementType::Walking,
            false
        ));
    }

    // Recorded indices and distances of the reference's Forest Hare steps,
    // docs/other-actor-footstep-rule-reference-observations-implement-0e8f-w62-20261224.json.
    #[test]
    fn another_actors_step_volume_follows_the_recorded_indices() {
        let eye = Transform::from_xyz(0.0, 0.0, 0.0).looking_to(Vec3::X, Vec3::Y);
        let listeners = crate::audio::SfxListeners {
            player: None,
            camera: Some(crate::audio::SfxCameraEar::new(
                &GlobalTransform::from(eye),
                None,
            )),
        };
        let index = |d: f32, running: bool| {
            let step = actor_step(1, Vec3::new(d, 0.0, 0.0), running);
            crate::audio::sfx_mix(&step, &listeners, 1.0).index
        };
        let run = [(9.59, 95), (20.34, 45), (24.59, 25), (28.97, 4)];
        let walk = [(9.77, 76), (19.69, 38), (25.09, 18), (29.15, 3)];
        for (running, cases) in [(true, run), (false, walk)] {
            for (d, want) in cases {
                let got = index(d, running);
                assert!(got.abs_diff(want) <= 1, "d {d} running {running}: {got}");
            }
            assert_eq!(index(30.0, running), 0);
            assert_eq!(index(31.0, running), 0);
        }
        assert_eq!(index(2.0, true), 127);
        assert_eq!(index(2.0, false), 101);
    }

    // The chart's examples: eye offset (horizontal, height) and the index of a source
    // in front at base 127.
    #[test]
    fn a_step_is_measured_from_the_eye_and_stays_centred() {
        let listeners = |eye: Vec3| crate::audio::SfxListeners {
            player: Some(Vec3::ZERO),
            camera: Some(crate::audio::SfxCameraEar::new(
                &GlobalTransform::from(
                    Transform::from_translation(eye).looking_to(Vec3::X, Vec3::Y),
                ),
                None,
            )),
        };
        for (back, height, want) in [(2.0, 0.5, 127), (6.0, 2.0, 101), (12.0, 4.0, 61)] {
            let step = actor_step(1, Vec3::ZERO, true);
            let mix = crate::audio::sfx_mix(&step, &listeners(Vec3::new(-back, height, 0.0)), 1.0);
            assert_eq!(
                (mix.index, mix.pan),
                (want, crate::audio::se_mixer::CENTRE_PAN)
            );
        }
        let aside = actor_step(1, Vec3::new(0.0, 0.0, 4.0), true);
        let mix = crate::audio::sfx_mix(&aside, &listeners(Vec3::new(-6.0, 0.0, 0.0)), 1.0);
        assert_eq!(mix.pan, crate::audio::se_mixer::CENTRE_PAN);
    }

    #[test]
    fn no_step_starts_thirty_yalms_or_more_from_the_eye() {
        let camera = crate::audio::SfxCameraEar::new(&GlobalTransform::IDENTITY, None);
        assert!(step_starts(Some(&camera), Vec3::new(29.9, 0.0, 0.0)));
        assert!(!step_starts(Some(&camera), Vec3::new(30.0, 0.0, 0.0)));
        // Height is not weighted here.
        assert!(step_starts(Some(&camera), Vec3::new(0.0, 29.0, 0.0)));
        assert!(step_starts(None, Vec3::new(99.0, 0.0, 0.0)));
    }

    #[test]
    fn only_an_actor_well_behind_the_camera_is_unposed() {
        let eye = Transform::from_xyz(0.0, 0.0, 0.0).looking_to(Vec3::X, Vec3::Y);
        let camera = crate::audio::SfxCameraEar::new(&GlobalTransform::from(eye), None);
        let gated = |p: Vec3| camera.view_depth(p) < UNPOSED_VIEW_DEPTH;
        assert!(!gated(Vec3::new(5.0, 0.0, 0.0)));
        assert!(!gated(Vec3::new(-0.93, 0.0, 0.0)));
        assert!(gated(Vec3::new(-1.1, 0.0, 0.0)));
        // Far off the view axis is not behind.
        assert!(!gated(Vec3::new(0.5, 0.0, 20.0)));
    }

    fn tables() -> FootstepTables {
        let mut t = FootstepTables::default();
        t.dry.insert(*b"0512", 101005);
        t.dry.insert(*b"0212", 101006);
        t.dry.insert(*b"0112", 101001);
        t.wet.insert(*b"0512", 101014);
        t
    }

    #[test]
    fn the_terrain_and_feet_info_select_the_zone_entry() {
        let t = tables();
        assert_eq!(footstep_sound(&t, 5, HUME_FEET, false), Some(101005));
        assert_eq!(footstep_sound(&t, 2, HUME_FEET, false), Some(101006));
        assert_eq!(footstep_sound(&t, 1, HUME_FEET, false), Some(101001));
    }

    #[test]
    fn the_object_surface_and_feet_without_data_stay_silent() {
        let t = tables();
        assert_eq!(
            footstep_sound(&t, 0, HUME_FEET, false),
            None,
            "object surface"
        );
        let no_data = FootInfo {
            material: ffxi_dat::footstep::FOOTSTEP_NONE,
            size: 1,
        };
        assert_eq!(footstep_sound(&t, 5, no_data, false), None);
    }

    fn footstep_stage() -> ffxi_dat::scheduler::TimedStage {
        use ffxi_dat::scheduler::{SchedulerStage, TimedStage, FOOTSTEP_SOUND_OPCODE};
        TimedStage {
            frame: 0,
            stage: SchedulerStage {
                clock_window: None,
                hand_off_to: None,
                routine_call: 0,
                animation_mode: None,
                hand: None,
                stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                kind: StageKind::FootstepSound,
                raw_type: FOOTSTEP_SOUND_OPCODE,
                delay_frames: 0,
                duration_frames: 0,
                id: [0; 4],
                max_loops: 0,
                transition_in: 0,
                transition_out: 0,
                random_group: None,
                local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                model_transform: None,
                follow_points: None,
                screen_color: None,
                afterimage: None,
                actor_fade: None,
                idle_transition_time: None,
                flinch_blend: None,
                flinch_duration: None,
                knockback: None,
                defend_pose: None,
                model_visibility: None,
                look: None,
                death_motion_file_scope: None,
                actor_rotation: None,
                turn_toward_step_degrees: None,
                overlay: None,
                spell_effect: None,
                light_multiplier: None,
                sound_range: None,
                control_flow: None,
                motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                random_gate_bit: None,
            },
        }
    }

    /// The routine step through its system: the wet table in the three wet weathers, the
    /// dry one otherwise, and the `foot` sound for a name the table lacks.
    #[test]
    fn a_routine_step_follows_the_weather_and_falls_back_to_the_foot_sound() {
        use crate::scheduler_runtime::SchedulerStageEvent;
        use kuluu_render_gfx::weather::sample_zone_weather;
        use kuluu_render_gfx::weather_fx::CurrentWeather;
        use kuluu_snapshot::Weather;
        const RACE: u8 = 1;
        // `0a11`, the body-fall name for these feet.
        const NAME: [u8; 4] = *b"0a11";
        const FEET_INFO: FootInfo = FootInfo {
            material: 1,
            size: 0,
        };
        const DRY: u32 = 115_001;
        const WET: u32 = 115_011;

        #[derive(Resource, Default)]
        struct Heard(Vec<u32>);
        fn hear(mut sounds: MessageReader<SfxEvent>, mut heard: ResMut<Heard>) {
            heard.0.extend(sounds.read().map(|s| s.se_id));
        }

        let mut tables = ZoneFootstepTables {
            file_id: Some(1),
            ..default()
        };
        tables.tables.dry.insert(NAME, DRY);
        tables.tables.wet.insert(NAME, WET);
        let mut equipped = EquippedFootInfo::default();
        equipped.0.insert((RACE, 0), Some(FEET_INFO));
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_message::<SfxEvent>()
            .insert_resource(tables)
            .insert_resource(equipped)
            .init_resource::<kuluu_render_core::dat_root::SharedDatRoot>()
            .init_resource::<CurrentWeather>()
            .init_resource::<kuluu_render_core::vana_time::VanaClock>()
            .init_resource::<Heard>()
            .add_systems(
                Update,
                (sample_zone_weather, emit_routine_footsteps, hear).chain(),
            );
        let mut zone_weather = ZoneWeather::default();
        for set in [*b"suny", *b"rain", *b"squl", *b"bolt"] {
            zone_weather.sets.by_type.insert(set, Default::default());
        }
        app.insert_resource(zone_weather);
        let actor = app
            .world_mut()
            .spawn((
                Transform::default(),
                LookComp(kuluu_snapshot::EntityLook::Equipped {
                    race: RACE,
                    face: 0,
                    head: 0,
                    body: 0,
                    hands: 0,
                    legs: 0,
                    feet: 0,
                    main: 0,
                    sub: 0,
                    ranged: 0,
                }),
            ))
            .id();
        let step = || SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: None,
            stage: footstep_stage(),
            scheduler: *b"dead",
        };
        let heard_in = |app: &mut App, weather: Weather| {
            app.world_mut().resource_mut::<CurrentWeather>().0 = Some(weather);
            app.world_mut().write_message(step());
            app.update();
            std::mem::take(&mut app.world_mut().resource_mut::<Heard>().0)
        };

        for weather in [Weather::Rain, Weather::Squall, Weather::Thunderstorms] {
            assert_eq!(heard_in(&mut app, weather), [WET], "{weather:?}");
        }
        for weather in [Weather::Sunshine, Weather::Thunder, Weather::Snow] {
            assert_eq!(heard_in(&mut app, weather), [DRY], "{weather:?}");
        }
        app.world_mut()
            .resource_mut::<ZoneFootstepTables>()
            .tables
            .wet
            .clear();
        assert_eq!(heard_in(&mut app, Weather::Rain), [FALLBACK_FOOT_SOUND]);
    }

    /// The step sounds and footmark landings of a player whose foot comes down on sand, under
    /// its event flags.
    #[derive(Resource, Default)]
    struct Stepped {
        sounds: usize,
        landings: usize,
    }

    struct StepRig {
        app: App,
        body: Entity,
    }

    impl StepRig {
        const PLAYER: u32 = 7;
        const RACE: u8 = 1;
        const RAISED: f32 = -0.1;
        const PLANTED: f32 = 0.01;

        fn new() -> Self {
            use kuluu_render_gfx::dat_mzb::ground_tests::slab_block;
            use kuluu_render_gfx::dat_mzb::MzbCollisionGeometry;
            fn count(
                mut sounds: MessageReader<SfxEvent>,
                mut landings: MessageReader<crate::footmark::FootLanded>,
                mut stepped: ResMut<Stepped>,
            ) {
                stepped.sounds += sounds.read().count();
                stepped.landings += landings.read().count();
            }

            let mut scene = kuluu_render_core::snapshot::SceneState::default();
            let mut player = super::super::tests::mob_at(0, 0.0);
            player.id = Self::PLAYER;
            player.kind = kuluu_snapshot::EntityKind::Pc;
            scene.snapshot.entities = vec![player];
            let mut block = slab_block(&[(0.0, Vec3::Y)]);
            block.tri_terrain =
                vec![ffxi_dat::mzb::TerrainType::Sand as u8; block.indices.len() / 3];
            let mut equipped = EquippedFootInfo::default();
            equipped.0.insert((Self::RACE, 0), Some(HUME_FEET));
            let mut app = App::new();
            app.add_message::<SfxEvent>()
                .add_message::<crate::footmark::FootLanded>()
                .insert_resource(scene)
                .insert_resource(MzbCollisionGeometry::from_block(block))
                .insert_resource(ZoneFootstepTables {
                    file_id: Some(1),
                    ..default()
                })
                .insert_resource(equipped)
                .init_resource::<kuluu_render_core::dat_root::SharedDatRoot>()
                .init_resource::<ActorFootsteps>()
                .init_resource::<Stepped>()
                .add_systems(Update, (emit_motion_footsteps, count).chain());
            app.world_mut().spawn((
                kuluu_render_core::view_camera::OperatorCamera,
                Camera3d::default(),
                GlobalTransform::from(
                    Transform::from_xyz(0.0, 1.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
                ),
            ));
            let wire = app
                .world_mut()
                .spawn((
                    GlobalTransform::from_xyz(1.0, 0.0, 0.0),
                    LookComp(kuluu_snapshot::EntityLook::Equipped {
                        race: Self::RACE,
                        face: 0,
                        head: 0,
                        body: 0,
                        hands: 0,
                        legs: 0,
                        feet: 0,
                        main: 0,
                        sub: 0,
                        ranged: 0,
                    }),
                ))
                .id();
            let body = app.world_mut().spawn(ChildOf(wire)).id();
            Self { app, body }
        }

        /// Whether a sound and a landing come from one foot that rises and lands.
        fn lands(&mut self, moving: bool, flags: kuluu_snapshot::EventActorFlags) -> (bool, bool) {
            use kuluu_render_actors::ffxi_actor_render::test_support::render_actor_for_test;
            self.app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .event_actor_flags = vec![flags];
            *self.app.world_mut().resource_mut::<Stepped>() = Stepped::default();
            for height in [Self::RAISED, Self::PLANTED] {
                let skeleton = ffxi_dat::skel::Skeleton {
                    id: ffxi_dat::datid::DatId::from_str("test"),
                    joints: vec![ffxi_dat::skel::Joint {
                        rotation: [0.0, 0.0, 0.0, 1.0],
                        translation: [0.0; 3],
                        parent: None,
                    }],
                    references: vec![
                        ffxi_dat::skel::JointReference {
                            index: 0,
                            rotation: [0.0; 3],
                            position_offset: [0.0; 3],
                        };
                        standard_position::LEFT_FOOT + 1
                    ],
                    bounding_boxes: Vec::new(),
                    look_at_limits: Vec::new(),
                };
                let pose = Mat4::from_translation(Vec3::new(0.0, height, 0.0));
                let mut actor = render_actor_for_test(skeleton, vec![pose]);
                actor.world_id = Self::PLAYER;
                actor.inputs.moving = moving;
                self.app.world_mut().entity_mut(self.body).insert(actor);
                self.app.update();
            }
            let stepped = self.app.world().resource::<Stepped>();
            (stepped.sounds > 0, stepped.landings > 0)
        }
    }

    #[test]
    fn every_kind_of_actor_leaves_footmarks() {
        use kuluu_snapshot::{EntityKind, EventActorFlags};
        let mut rig = StepRig::new();
        for kind in [EntityKind::Pc, EntityKind::Npc, EntityKind::Mob] {
            rig.app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .entities[0]
                .kind = kind;
            let flags = EventActorFlags {
                id: StepRig::PLAYER,
                ..default()
            };
            assert_eq!(rig.lands(true, flags), (true, true), "{kind:?}");
        }
    }

    /// 0x61 with operand 0 silences a walking actor and takes its footmarks until event end.
    /// 0xAB case 8 lets a standing actor step, but does not lift a stopped routine.
    #[test]
    fn the_event_flags_stop_the_steps_and_lift_the_motion_test() {
        use kuluu_snapshot::{EventActorFlag, EventActorFlags};
        const STEPS: (bool, bool) = (true, true);
        const NONE: (bool, bool) = (false, false);
        let mut rig = StepRig::new();
        let mut flags = EventActorFlags {
            id: StepRig::PLAYER,
            ..default()
        };
        assert_eq!(rig.lands(true, flags), STEPS);
        assert_eq!(rig.lands(false, flags), NONE);

        flags.assign(EventActorFlag::Op61, false);
        assert_eq!(rig.lands(true, flags), NONE);
        flags.assign(EventActorFlag::IdleSteps, true);
        assert_eq!(rig.lands(false, flags), NONE);

        flags.end_event();
        assert_eq!(rig.lands(true, flags), STEPS);
        assert_eq!(
            rig.lands(false, flags),
            STEPS,
            "event end keeps the 0xAB flag"
        );
        flags.assign(EventActorFlag::IdleSteps, false);
        assert_eq!(rig.lands(false, flags), NONE);
    }

    // Retail-byte guard (skips without an install): the bare Hume feet Info carries the
    // material and size the observed reference ids need.
    #[test]
    fn real_dat_bare_hume_feet_name_the_observed_variant() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Some(dll) = crate::scheduler_runtime::main_dll_for_root(root.root()) else {
            return;
        };
        const HUME_M: u8 = 1;
        let file_id =
            kuluu_render_actors::look_resolver::equipment_dat_id(&dll, FEET_SLOT, 0, HUME_M)
                .unwrap();
        let bytes = std::fs::read(root.resolve(file_id).unwrap().path_under(&root)).unwrap();
        let cib = ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes)
            .merged_cib()
            .expect("bare feet carry an Info chunk");
        assert_eq!((cib.footstep_material, cib.footstep_size), (1, 1));
    }
}
