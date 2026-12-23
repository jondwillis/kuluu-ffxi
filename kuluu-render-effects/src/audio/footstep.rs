//! Footstep sound effects for the local player.
//!
//! Observed baseline (pinned reference 4cb22de, game 30261102_0, baseline profile, silent
//! sound log): a Hume running in Southern San d'Oria requests se101005 about every 350 ms;
//! in West Ronfaure it requests se101006 on grass and se101001 on the dirt path. Engaging
//! requests one se101006 with the weapon draw sound. Nothing plays at rest.
//!
//! Selection is game data. The step's id is the zone DAT `fses` entry named by
//! [`ffxi_dat::footstep::footstep_dat_id`] from the collision terrain under the player and
//! the feet Info material and size bytes. Those three inputs reproduce every observed id.
//!
//! Timing comes from the motion. The footstep routine of `FFXiMain.dll` (reference recomp
//! `f_100d4bc0`) samples the foot standard joints each frame. A step lands when a foot's
//! height in the actor's y-down pose space goes from below 0.0 to 0.0 or above. The Hume
//! run clip crosses once per foot every 10 motion frames, which gives the observed
//! cadence. The idle and battle-stance clips keep both feet on the ground, so a stopped
//! player is silent. A stance change that lifts a foot steps too.
//!
//! A routine pose change on a standing actor lifts feet as well, and the reference requests
//! nothing for it. A landing therefore steps only while the actor moves or is engaged; the
//! retail routine tests the motion against the idle motion and some further actor state.
//!
//! A routine can request a step itself (stage [`ffxi_dat::scheduler::FOOTSTEP_SOUND_OPCODE`],
//! the `dead` routine's body fall). That step serves every actor and reads terrain
//! [`BODY_FALL_TERRAIN`], not the surface under it.
//!
//! Not reproduced: the engage step, because Kuluu's idle-to-battle blend slides the foot
//! without lifting it; and the reference volume (-557..-643 mB). Not reproduced and not
//! observed in a trial: the wet `fser` table in rain, squall and thunder; footsteps of
//! the motion footsteps of other actors, which the routine plays within 30 yalms of the
//! camera.

use bevy::prelude::*;
use ffxi_dat::footstep::{footstep_dat_id, FootstepTables, BODY_FALL_TERRAIN};
use ffxi_dat::scheduler::StageKind;
use ffxi_dat::skel::standard_position;

use super::SfxEvent;
use crate::scheduler_runtime::SchedulerStageEvent;
use ffxi_actor::actor_state::EngageAnimationState;
use kuluu_render_actors::ffxi_actor_render::FfxiRenderActor;
use kuluu_render_core::components::{IsSelf, LookComp};

/// Feet whose landing the routine tests. Four-legged models add references 10 and 11;
/// only the biped pair is needed for a PC.
const FEET: [usize; 2] = [standard_position::RIGHT_FOOT, standard_position::LEFT_FOOT];

/// Pose-space height of the ground plane. The pose space is y-down, so a raised foot
/// reads below it.
const GROUND_HEIGHT: f32 = 0.0;

/// The equipment-table slot of the feet. Its Info supplies the material and size bytes
/// for a PC; an empty slot resolves to the race's bare-feet model, which has its own Info.
const FEET_SLOT: u8 = 5;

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

/// The sound a step on `terrain` (the MZB terrain nibble) requests, or `None` when the
/// zone authors no entry. Terrain 0, the generic object surface, and the feet Info
/// sentinel compose no entry and stay silent.
pub fn footstep_sound(tables: &FootstepTables, terrain: u8, foot: FootInfo) -> Option<u32> {
    let id = footstep_dat_id(terrain, foot.material, foot.size)?;
    tables.sound_id(&id, false)
}

/// The current zone DAT's footstep tables. Empty while no zone is loaded or when the zone
/// ships none, which leaves the zone without footsteps.
#[derive(Resource, Default)]
pub struct ZoneFootstepTables {
    file_id: Option<u32>,
    pub tables: FootstepTables,
}

/// The local player's foot Info, keyed by the look it was read for, and the landing state
/// of its feet in the zone the contacts were sampled in.
#[derive(Resource, Default)]
pub struct SelfFootsteps {
    key: Option<(u8, u16)>,
    pub info: Option<FootInfo>,
    contacts: FootContacts,
    zone: Option<u32>,
}

pub fn load_zone_footstep_tables(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
    mut zone: ResMut<ZoneFootstepTables>,
) {
    let Some(root) = dat_root.get() else {
        return;
    };
    let current = kuluu_render_core::snapshot::effective_zone_file_id(&scene.snapshot);
    if current == zone.file_id {
        return;
    }
    zone.file_id = current;
    zone.tables = current
        .and_then(|file_id| root.resolve(file_id).ok())
        .and_then(|loc| std::fs::read(loc.path_under(root)).ok())
        .map(|bytes| FootstepTables::from_tree(&ffxi_dat::chunk::walk_tree(&bytes)))
        .unwrap_or_default();
    info!(
        target: "audio::footstep",
        file_id = ?current,
        entries = zone.tables.dry.len(),
        "zone footstep table loaded"
    );
}

pub fn resolve_self_foot_info(
    q_self: Query<&LookComp, With<IsSelf>>,
    dll: Option<Res<crate::scheduler_runtime::ActionMainDll>>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
    mut foot: ResMut<SelfFootsteps>,
) {
    let Ok(LookComp(kuluu_snapshot::EntityLook::Equipped { race, feet, .. })) = q_self.single()
    else {
        return;
    };
    let key = (*race, *feet);
    if foot.key == Some(key) {
        return;
    }
    let (Some(dll), Some(root)) = (dll.as_ref().and_then(|d| d.0.as_deref()), dat_root.get())
    else {
        return;
    };
    foot.key = Some(key);
    foot.info = equipped_foot_info(dll, root, *race, *feet);
    info!(target: "audio::footstep", race, feet, info = ?foot.info, "self foot info");
}

/// The feet Info of an equipped look, from the model its feet slot resolves to.
fn equipped_foot_info(
    dll: &ffxi_dat::main_dll::MainDll,
    root: &ffxi_dat::archive::DatRoot,
    race: u8,
    feet: u16,
) -> Option<FootInfo> {
    kuluu_render_actors::look_resolver::equipment_dat_id(dll, FEET_SLOT, feet, race)
        .and_then(|file_id| root.resolve(file_id).ok())
        .and_then(|loc| std::fs::read(loc.path_under(root)).ok())
        .and_then(|bytes| ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes).first_cib())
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
    mut writer: MessageWriter<SfxEvent>,
) {
    for ev in events.read() {
        if ev.stage.stage.kind != StageKind::FootstepSound {
            continue;
        }
        let Ok((transform, look, children)) = q_actor.get(ev.actor) else {
            continue;
        };
        let info = match look {
            Some(LookComp(kuluu_snapshot::EntityLook::Equipped { race, feet, .. })) => {
                match (dll.as_ref().and_then(|d| d.0.as_deref()), dat_root.get()) {
                    (Some(dll), Some(root)) => equipped_foot_info(dll, root, *race, *feet),
                    _ => None,
                }
            }
            _ => children
                .into_iter()
                .flat_map(|c| c.iter())
                .find_map(|child| q_render.get(child).ok())
                .and_then(FfxiRenderActor::primary_footstep)
                .map(|(material, size)| FootInfo { material, size }),
        };
        if let Some(se_id) =
            info.and_then(|info| footstep_sound(&tables.tables, BODY_FALL_TERRAIN, info))
        {
            writer.write(SfxEvent::at(se_id, transform.translation));
        }
    }
}

/// Whether the actor's motion admits a landing as a step.
fn admits_motion_step(actor: &FfxiRenderActor) -> bool {
    actor.inputs.moving || actor.inputs.engage_state != EngageAnimationState::NotEngaged
}

/// Requests a footstep for each landing of the local player's feet.
///
/// Two feet landing on one frame make one step, as in the retail routine, which plays a
/// single sound after testing every foot. Reads the pose the actor pass published last
/// frame. Contacts reset on a zone change,
/// and no step plays while mounted (the mount's own motion owns those sounds) or K.O.
pub fn emit_self_footsteps(
    scene: Res<kuluu_render_core::snapshot::SceneState>,
    tables: Res<ZoneFootstepTables>,
    geometry: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    q_self: Query<&GlobalTransform, With<IsSelf>>,
    q_actors: Query<&FfxiRenderActor>,
    mut steps: ResMut<SelfFootsteps>,
    mut writer: MessageWriter<SfxEvent>,
    mut landings: MessageWriter<crate::footmark::FootLanded>,
) {
    let snap = &scene.snapshot;
    let zone = kuluu_render_core::snapshot::effective_zone_file_id(snap);
    if steps.zone != zone {
        steps.zone = zone;
        steps.contacts.clear();
    }
    let self_entity = snap
        .self_char_id
        .and_then(|id| snap.entities.iter().find(|e| e.id == id));
    let mounted = snap.status_icons.contains(&super::EFFECT_MOUNTED);
    let actor = self_entity
        .filter(|e| !e.is_dead() && !mounted)
        .and_then(|e| q_actors.iter().find(|a| a.world_id == e.id));
    let Some(actor) = actor else {
        steps.contacts.clear();
        return;
    };
    let landed = steps
        .contacts
        .update(FEET.map(|slot| actor.standard_point(slot).map(|p| p.y)));
    if !landed.contains(&true) || !admits_motion_step(actor) {
        return;
    }
    let (Some(info), Some(geometry), Ok(xf)) = (steps.info, geometry, q_self.single()) else {
        return;
    };
    let pos = xf.translation();
    let Some(terrain) = geometry.terrain_nearest(pos.xz(), pos.y) else {
        return;
    };
    landings.write(crate::footmark::FootLanded {
        position: pos,
        terrain,
    });
    let Some(se_id) = footstep_sound(&tables.tables, terrain as u8, info) else {
        return;
    };
    writer.write(SfxEvent::at(se_id, pos));
}

/// Baseline footstep sounds for the local player. Added by `system_sound::AudioPlugins`.
pub struct FootstepSoundPlugin;

impl Plugin for FootstepSoundPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<crate::footmark::FootLanded>()
            .add_message::<SchedulerStageEvent>()
            .init_resource::<ZoneFootstepTables>()
            .init_resource::<SelfFootsteps>()
            .add_systems(
                Update,
                (
                    load_zone_footstep_tables,
                    resolve_self_foot_info,
                    emit_self_footsteps,
                    emit_routine_footsteps,
                )
                    .chain()
                    .run_if(kuluu_render_core::view_camera::in_game)
                    .before(super::play_sfx_system),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUME_FEET: FootInfo = FootInfo {
        material: 1,
        size: 1,
    };

    #[test]
    fn a_foot_lands_when_it_reaches_the_ground_from_above() {
        let mut c = FootContacts::default();
        assert_eq!(c.update([Some(-0.20), Some(0.01)]), [false, false]);
        assert_eq!(c.update([Some(-0.05), Some(0.02)]), [false, false]);
        assert_eq!(c.update([Some(0.0), Some(0.02)]), [true, false]);
        // Staying planted is not a second step.
        assert_eq!(c.update([Some(0.01), Some(0.02)]), [false, false]);
        assert_eq!(c.update([Some(0.01), Some(-0.30)]), [false, false]);
        assert_eq!(c.update([Some(0.01), Some(0.004)]), [false, true]);
    }

    #[test]
    fn a_planted_idle_and_a_first_sample_never_step() {
        let mut c = FootContacts::default();
        // First frame after spawn: nothing to compare against.
        assert_eq!(c.update([Some(0.01), Some(0.01)]), [false, false]);
        for _ in 0..30 {
            assert_eq!(c.update([Some(0.006), Some(0.009)]), [false, false]);
        }
        c.update([Some(-0.1), Some(-0.1)]);
        c.clear();
        assert_eq!(c.update([Some(0.01), Some(0.01)]), [false, false]);
        // A foot with no reference joint never steps.
        assert_eq!(c.update([None, Some(0.01)]), [false, false]);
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
        assert_eq!(footstep_sound(&t, 5, HUME_FEET), Some(101005));
        assert_eq!(footstep_sound(&t, 2, HUME_FEET), Some(101006));
        assert_eq!(footstep_sound(&t, 1, HUME_FEET), Some(101001));
    }

    #[test]
    fn unauthored_surfaces_and_feet_stay_silent() {
        let t = tables();
        assert_eq!(footstep_sound(&t, 0, HUME_FEET), None, "object surface");
        assert_eq!(footstep_sound(&t, 7, HUME_FEET), None, "no wood entry");
        let no_data = FootInfo {
            material: ffxi_dat::footstep::FOOTSTEP_NONE,
            size: 1,
        };
        assert_eq!(footstep_sound(&t, 5, no_data), None);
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
            .first_cib()
            .expect("bare feet carry an Info chunk");
        assert_eq!((cib.footstep_material, cib.footstep_size), (1, 1));
    }
}
