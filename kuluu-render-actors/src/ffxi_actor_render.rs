#![cfg(not(target_arch = "wasm32"))]
//! The `research/` and XIM citations in this file record history, not authority.
//! `docs/reference-citation-actors-render-contracts.json` maps the audited ones to evidence or an open question.

mod area_light;
pub mod body_anchor;
mod model_ready;
mod npc;
mod prop;
use model_ready::is_fixture_look;
pub use model_ready::{ModelReadyKept, ModelReadyMarks, ModelReadyStep};
use npc::load_mount_file;
pub use npc::{
    load_initialized_npc, load_npc, load_npc_init_look, load_npc_kept_values,
    load_npc_model_redirect,
};
pub use prop::{
    colour_prop_actors, publish_prop_arrivals, spawn_prop_actors, tick_prop_actors, PropActor,
    PropActorArrives, PropActorColour, PropActorLoad,
};

use crate::actor_visibility::{actor_colour_blend_alpha, linear_blend_alpha};
use crate::routine_timeline::ActorBuildPending;
use std::collections::HashMap;
use std::fs;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, MeshTag, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use bevy::tasks::futures_lite::future;
use bevy::tasks::{AsyncComputeTaskPool, Task};

use crate::event_head_look::{self, EventHeadLook, EventLookTarget};
use crate::look_at_gates::{self as look_at_gates, LockLookAtInterval, LookAtLockTask};
use ffxi_actor::actor_state::{self, ActorAnimInputs, RestKind};
use ffxi_actor::animation::{
    AnimationRoleAdmission, AnimationSnapshot, BonePoseScratch, LoopParams,
    SkeletonAnimationCoordinator, TransitionParams,
};
use ffxi_actor::ground_tilt::{self, GroundTilt, GroundTiltInput};
use ffxi_actor::motion_admission::{MotionAdmission, MotionAdmissionError};
use ffxi_actor::skeleton_instance::{
    pose_world, standard_joint_world_position, MountAttach, PosePolicy, PoseScratch, RootTransform,
};

#[cfg(test)]
use ffxi_actor::skeleton_instance::pose_world_mounted_into;
use ffxi_dat::cib::{Cib, MovementType};
use ffxi_dat::datid::DatId;
use ffxi_dat::fixed_light::{FixedLight, ModelOutline};
use ffxi_dat::resource_dir::ResourceDir;
use ffxi_dat::scheduler::{HandStage, Scheduler, StageKind, WeaponHand};
use ffxi_dat::skel::Skeleton;
use ffxi_dat::skel_anim::{KeyFrameTransform, SkeletonAnimation};
use ffxi_dat::skel_mesh::{MeshBuffer, MeshType, SkelMesh};
use ffxi_dat::texture::{decode_texture, DecodedTexture};
use ffxi_dat::{walk_tree, ChunkKind, ChunkNode, DatRoot};
use kuluu_render_core::config_values::ConfigFieldValues;
use kuluu_render_gfx::outline_pass::blur_effect_on;

use crate::combat_stance;
pub use crate::combat_stance::{infers_walk_gait, WALK_RUN_BOUNDARY};
use crate::dat_vos2::skeleton_file_id_for_race;
use crate::hidden_parts::HiddenParts;
use crate::knockback_shove::{self, KnockbackShove};
use crate::scene::BakedActor;
use crate::skeleton_authority::{Composition, Correction, Look, LookSplit, SkeletonAuthority};
use kuluu_render_core::dat_root::main_dll_for_root;
use kuluu_render_gfx::actor_reflection::{reflection_image, BlockReflection, ReflectionMode};
use kuluu_render_gfx::skinned_ffxi_material::{
    BodyTextures, FadeAlpha, FfxiInstance, FfxiInstanceSlot, FfxiJointMatrices,
    FfxiLightingUniform, FfxiSkinRegistry, FfxiSkinSlot, FfxiSkinnedMaterial,
    FfxiSkinnedMaterialCache, ATTR_COLOR, ATTR_JOINT0, ATTR_JOINT1, ATTR_JOINT_WEIGHT,
    ATTR_NORMAL0, ATTR_NORMAL1, ATTR_POSITION0, ATTR_POSITION1,
};

#[derive(Debug, Clone)]
pub enum ActorSubject {
    Pc {
        race: u8,
        graph_size: u8,
        npc_motion: bool,
        /// Loads the race's mount-pose animation DAT alongside the usual motion
        /// ones, which is where a rider's `chi?` seat and the other mount poses
        /// live (research/xim poc/Model.kt, PcModel.getMountAnimationResource).
        mounted: bool,
        equipment: Vec<u32>,
        /// Body slot, kept apart from `equipment` because its CIB `waist_type`
        /// picks the waist motion DAT (SkeletalMeshActor.cpp SkeletalMeshActor::SetEquipModel collects it
        /// from slot 2 specifically).
        body: Option<u32>,
        main_weapon: Option<u32>,
        sub_weapon: Option<u32>,
        /// The look's sub slot word, when the PC came from one. Identified binary: retail-2026-11 decides dual wield
        /// from the sub slot's model (`f_100d2f60`, docs/reference-citation-actors-render-contracts.json; see
        /// [`load_pc_with_sub_model`]).
        sub_model: Option<u16>,
        /// The look's ranged slot word. A held rod's model id picks the character fishing file.
        ranged_model: Option<u16>,
        /// Ranged slot, kept apart from `equipment` because its Info range byte names the
        /// ranged charge and release routines ([`crate::ranged_motion`]).
        ranged_weapon: Option<u32>,
        /// A model scale percent set by a running event (opcode 0xB6 cases 0x0F and 0x17). It
        /// replaces the size scale from the race CIB; the event takes it from a race and size
        /// table that holds the same percents.
        scale_percent: Option<u16>,
    },

    Npc {
        file_id: u32,
        /// The entity's `Flags1.GraphSize`, which picks one of the model's four
        /// authored CIB scales (research/XIClient/src/XIClient/source/World/
        /// Actor/SkeletalMeshActor.cpp `SkeletalMeshActor::GetCibScaleIndex`).
        graph_size: u8,
        /// A model scale percent set by a running event, as on `Pc`. The reference draws actor
        /// 17846781 of zone 261 event 36 at 0.6 (docs/event36-walk-gait-and-408s-camera-implement-084c-w218-20261224.json).
        scale_percent: Option<u16>,
    },

    /// A separate appearance source with an authored base-model initializer.
    InitializedNpc {
        appearance_file_id: u32,
        graph_size: u8,
        /// As on `Npc`.
        scale_percent: Option<u16>,
    },

    /// A ridden mount whose model is a PC race config rather than an NPC model.
    /// Only the chocobo is built this way — one race per coat colour,
    /// with the body parts coming from the equipment table like a PC's gear.
    /// Unverified lead: a community implementation builds it this way.
    ///
    /// `models` are the model ids of part slots 1 to 5, in slot order: head, body,
    /// tail, legs and feet. A chocobo look carries them in its head to feet words
    /// (docs/chocobo-stall-gear-observations-implement-084c-w42-20261224.json).
    Mount { race: u8, models: [u16; 5] },

    /// A ridden chocobo whose skeleton, clips and body are one model file. `race` is the chocobo
    /// race config with the same skeleton and Info record.
    MountFile { race: u8, file_id: u32 },

    /// Either kind of mount model under a rider, who decides its size.
    Ridden {
        mount: Box<ActorSubject>,
        rider: crate::mount_scale::MountRider,
    },
}

#[derive(Message, Debug, Clone)]
pub struct LoadActorRequest {
    pub entity_id: u32,
    pub subject: ActorSubject,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct FfxiRenderRoot(pub Entity);

/// A complete look became the visible render root of a live actor. Written in the frame of
/// publication, after the root and its parts are spawned. Arrival presentation plugins
/// read it to start their effect before the first rendered frame.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActorLookPublished {
    pub wire_entity: Entity,
    pub actor_root: Entity,
    /// The look replaces one that differs only in the PC seat state (mounted or
    /// on foot). The reference keeps such a rider opaque.
    pub seat_change_only: bool,
    /// The look replaces an NPC look of another model file. State the reference keeps on the
    /// model object ends here.
    pub npc_model_changed: bool,
}

/// Key of the look a wire entity currently shows.
#[derive(Component)]
pub struct PublishedLookKey(ActorPrepKey);

/// Seconds a missing new look is waited for after an in-place model change starts. Past it the
/// actor is shown again without a model change, so a failed load cannot leave it invisible.
pub const LOOK_CHANGE_PUBLISH_TIMEOUT_SECS: f32 = 5.0;

/// An in-place model change on a live wire entity: the old model goes at once and the actor is
/// absent until the new look is resident, which then publishes through [`ActorLookPublished`] so
/// the arrival fade runs. The absent time is the load time: the reference hides the actor one
/// frame for a model it already has loaded and 0.90 s on a first load
/// (docs/world-render-retrial-observations-20261221.json, row1_look_change).
/// A second change during the gap keeps this component. A despawn removes it.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct LookChangeGap {
    waited: f32,
}

impl LookChangeGap {
    /// Advance by `dt` seconds. Returns true when no new look published within the timeout.
    pub fn advance(&mut self, dt: f32) -> bool {
        self.waited += dt;
        self.waited >= LOOK_CHANGE_PUBLISH_TIMEOUT_SECS
    }
}

/// Marks a wire entity whose built actor a pop (s2c 0x05B mode 3 or 6) tore down this frame. The
/// effects layer ends what the old actor's routines started, then removes the marker.
#[derive(Component, Debug, Clone, Copy)]
pub struct PopTeardown;

/// Marks a wire entity between the old and the new model of a [`LookChangeGap`]: no model, no
/// nameplate.
#[derive(Component, Debug, Clone, Copy)]
pub struct LookChangeAbsent;

/// Despawn the old root of a changing actor, which stays without a root until the new look
/// publishes.
pub fn tick_look_change_gap(
    mut commands: Commands,
    time: Res<Time>,
    mut gaps: Query<(Entity, &mut LookChangeGap, Option<&FfxiRenderRoot>)>,
) {
    let dt = time.delta_secs();
    for (wire, mut gap, root) in &mut gaps {
        if gap.advance(dt) {
            commands
                .entity(wire)
                .try_remove::<(LookChangeGap, LookChangeAbsent)>();
            continue;
        }
        let Some(FfxiRenderRoot(old_root)) = root else {
            continue;
        };
        commands.entity(*old_root).try_despawn();
        commands
            .entity(wire)
            .try_remove::<FfxiRenderRoot>()
            .try_insert(LookChangeAbsent);
    }
}

// The skeleton domain ticks at half the routine clock (research/xim poc/ActorManager.kt updateAll);
// every `half_frames()`/`* 0.5` conversion in this module is that same 2:1 bridge.
pub const FRAME_RATE: f32 = kuluu_render_core::frame_clock::ROUTINE_FPS
    / kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR;

/// The blend the client's motion queue runs when a locomotion request retakes a slot. Identified binary:
/// `FFXiMain.dll retail-2026-09` RVA 0xC85F8..0xC8613 stores 16.0. docs/reference-citation-actors-render-contracts.json
/// reads that 16.0 as raw half-frames, so the name's use of it as whole frames is mislabelled.
pub const RETAIL_LOCOMOTION_XFADE_IN: f32 = 16.0;

/// The blend clock every locomotion handover runs on, in whole skeleton frames. It equals the identified
/// binary's 16.0 read as half-frames (docs/reference-citation-actors-render-contracts.json).
/// Downstream consumers (carry-over-blend, hold ramps, matched idle entry) all read this one
/// constant, so the settle stays internally consistent at either length.
pub const LOCOMOTION_XFADE_IN: f32 = RETAIL_LOCOMOTION_XFADE_IN / 2.0;

pub const LOCOMOTION_XFADE_OUT: f32 = 7.5;

/// The death animation byte drops the engaged byte before `hp_pct` reads 0. The reference held
/// `btl0` through that gap on hebi 1151 (docs/synmob-death-clip-implement-e757-w43-20261219.json),
/// so a drawn stance stays until the entity reads dead.
fn engaged_through_death_byte(
    engaged: bool,
    is_self: bool,
    wire_animation: Option<u8>,
    machine: &EngageMachine,
) -> bool {
    engaged
        || (!is_self
            && wire_animation == Some(ffxi_proto::decode::animation::DEATH)
            && matches!(
                machine,
                EngageMachine::Engaged | EngageMachine::Drawing { .. }
            ))
}

/// Whether the local death waits for the action in progress. The reference holds the server's
/// death status until an attack routine reaches its last step, then starts the `dead` routine
/// (hebi 1151: server status at 0.715 s, attack routine end and local death at 3.480 s,
/// docs/synmob-death-routine-trace-implement-e757-w51-20261220.json). Only a wire death waits.
fn actor_death_deferred(wire_dead: bool, is_self: bool, action_in_progress: bool) -> bool {
    wire_dead && !is_self && action_in_progress
}

/// Whether the wire marks an entity dead: [`kuluu_snapshot::Entity::is_dead`], or a player
/// character still carries the defeated status byte after a Raise gave it HP. A monster keeps the drawn stance
/// through that byte until its HP reads 0 ([`engaged_through_death_byte`]). The self entity
/// never receives its own 0x00D, so its death comes from
/// [`kuluu_render_core::snapshot::self_knocked_out`] instead.
fn entity_reads_dead(entity: &kuluu_snapshot::Entity, is_self: bool) -> bool {
    !is_self
        && (entity.is_dead()
            || (entity.kind == kuluu_snapshot::EntityKind::Pc
                && kuluu_render_core::snapshot::defeated_status(entity.animation)))
}

/// [`entity_reads_dead`], held for an actor that already read dead while its status byte stays
/// death ([`kuluu_render_core::snapshot::holds_corpse`]).
fn corpse_reads_dead(entity: &kuluu_snapshot::Entity, is_self: bool, was_dead: bool) -> bool {
    entity_reads_dead(entity, is_self)
        || (!is_self && kuluu_render_core::snapshot::holds_corpse(was_dead, entity.animation))
}

fn special_log_enabled() -> bool {
    tracing::enabled!(target: "special", tracing::Level::DEBUG)
}

/// Tick counter for the gated hold probe below; advanced once per snapshot tick in
/// `tick_live_ffxi_actors` (serial section), read from the parallel pose pass.
static SPECIAL_LOG_TICK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// CLIP_WARN is a tracing::debug! event on target "clip": a selected clip that resolves to
/// nothing in the model DAT gets one line (a frozen mob otherwise announces itself nowhere),
/// visible under RUST_LOG=clip or =debug. KULUU_CLIP_LOG additionally prints CLIP_OK for
/// successful resolutions, which is chatty enough to stay gated.
fn clip_log_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    kuluu_render_core::env_flags::env_flag(&ENABLED, "KULUU_CLIP_LOG")
}

/// KULUU_ANIM_LOG traces one pose step at a time for one actor (the client-controlled one): the
/// selection decision and every active layer's playhead before/after `coordinator.update`. A
/// playhead that lands below its previous value kept its slot and restarted, which is what reads
/// on screen as an animation repeating itself.
static ANIM_TRACE_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn anim_trace_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    kuluu_render_core::env_flags::env_flag(&ENABLED, "KULUU_ANIM_LOG")
}

fn anim_traced(id: u32) -> bool {
    anim_trace_enabled() && ANIM_TRACE_ID.load(std::sync::atomic::Ordering::Relaxed) == id
}

/// `slot:clip:frame` per active layer, `+t` marking a running crossfade.
fn anim_playheads(coordinator: &SkeletonAnimationCoordinator) -> String {
    let mut out = String::new();
    for (slot, animator) in coordinator.animations.iter().enumerate() {
        let Some(ctx) = animator.as_ref().and_then(|a| a.current_animation.as_ref()) else {
            continue;
        };
        let _ = std::fmt::Write::write_fmt(
            &mut out,
            format_args!(
                " {}:{}:{:.2}{}",
                slot,
                ctx.animation.id.as_str(),
                ctx.current_frame,
                if animator.as_ref().is_some_and(|a| a.transition.is_some()) {
                    "+t"
                } else {
                    ""
                }
            ),
        );
    }
    out
}

/// The wire's animation byte, logged whenever it changes (KULUU_ANIM_LOG): which draws and
/// sheathes self is decided by that byte, so a repeat of either needs to say whether the byte
/// moved or kuluu's own reading of it did.
fn log_self_server_status_change(status: u8, drawn: bool) {
    static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0xFFFF_FFFF);
    if !anim_trace_enabled() {
        return;
    }
    let previous = LAST.swap(status as u32, std::sync::atomic::Ordering::Relaxed);
    if previous != status as u32 {
        tracing::info!(
            target: "clip",
            "ANIM_STATUS self_server_status {previous:#04x} -> {status:#04x} drawn={drawn}"
        );
    }
}

/// Once-per-(world_id, clip, reason) dedupe for CLIP_WARN: a miss repeats every frame while the
/// pose is held, and the diagnosis only needs the first sighting per entity per requested clip.
/// The reason stays in the key so two distinct diagnostics on one pair (a not_found that also
/// leaves current_clip untouched) both get their line instead of deduping into one.
static CLIP_WARN_SEEN: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashSet<(u32, String, &'static str)>>,
> = std::sync::OnceLock::new();

/// Returns true when this call printed the line (first sighting of the pair), false when the
/// dedupe set already had it. Callers do not branch on it; tests use it to pin the dedupe key.
fn clip_warn_once(id: u32, name: &str, model: &str, clip: &DatId, reason: &'static str) -> bool {
    let seen = CLIP_WARN_SEEN.get_or_init(Default::default);
    let Ok(mut guard) = seen.lock() else {
        return false;
    };
    if !guard.insert((id, clip.as_str(), reason)) {
        return false;
    }
    tracing::debug!(
        target: "clip",
        "CLIP_WARN id={id:#x} name={} model={} clip={} reason={}",
        name,
        model,
        clip.as_str(),
        reason
    );
    true
}

/// CLIP_WARN reason for a tier whose requested clip resolved to no usable chunk:
/// seq_load_error when the model's DAT walk saw the chunk but parse rejected it,
/// not_found_override_skipped when an override tier (special/fishing) asked for a clip the model
/// does not ship, and not_found otherwise. The reason stays in the dedupe key so two distinct
/// misses on one pair both print.
fn clip_miss(
    id: u32,
    name: &str,
    model: &str,
    clip: &DatId,
    rejected_clips: &[DatId],
    tier: PoseTier,
) {
    let reason = if rejected_clips.iter().any(|r| r.parameterized_match(clip)) {
        "seq_load_error"
    } else if matches!(tier, PoseTier::Special | PoseTier::Fishing) {
        "not_found_override_skipped"
    } else {
        "not_found"
    };
    clip_warn_once(id, name, model, clip, reason);
}

/// CLIP_OK under RUST_LOG=clip=debug: the requested clip actually resolved; one line per
/// transition into current_clip, naming the chunk that won and its frame count.
fn clip_ok(id: u32, asked: &DatId, resolved: &SkeletonAnimation, movement_type: MovementType) {
    if !clip_log_enabled() {
        return;
    }
    tracing::debug!(
        target: "clip",
        "CLIP_OK id={id:#x} clip={} -> {} frames={} move={}",
        asked.as_str(),
        resolved.id.as_str(),
        resolved.num_frames,
        movement_type
    );
}

pub use kuluu_render_core::coords::ffxi_to_bevy_basis;

#[derive(Clone)]
struct NamedTexture {
    name: String,
    /// The chunk is the actor's own environment-reflection texture (chunk name `evev`).
    is_evev: bool,
    texture: DecodedTexture,
}

fn split_actor_textures(
    textures: Vec<NamedTexture>,
    q: kuluu_render_gfx::zone_texture::TextureQuality,
) -> (Vec<String>, Vec<Image>) {
    textures
        .into_iter()
        .map(|nt| {
            let image = if nt.is_evev {
                reflection_image(&nt.texture)
            } else {
                decoded_texture_to_image(nt.texture, q)
            };
            (nt.name, image)
        })
        .unzip()
}

/// The equipment files whose meshes `skel_meshes` holds, and the weapon part each mesh draws.
///
/// A 0x75 stage addresses a part by slot: 0 main hand, 1 off hand, 2 ranged. The equipment
/// list drops slot identity, so the loader records each file's mesh range and
/// [`Self::assign`] names the weapon ranges once the weapon files are known.
#[derive(Debug, Clone, Default)]
pub struct WeaponMeshSlots {
    pub(crate) files: Vec<(u32, std::ops::Range<usize>)>,
    slots: Vec<Option<u8>>,
}

impl WeaponMeshSlots {
    /// Name the meshes of the main, sub and ranged weapon files. Equipment lists the files in
    /// slot order, so each weapon claims the first unclaimed range of its file.
    pub fn assign(&mut self, weapons: [Option<u32>; 3]) {
        let mut claimed = [false; 3];
        self.slots.clear();
        for (file, range) in &self.files {
            let slot = weapons
                .iter()
                .enumerate()
                .position(|(i, w)| !claimed[i] && *w == Some(*file));
            if let Some(slot) = slot {
                claimed[slot] = true;
                if self.slots.len() < range.end {
                    self.slots.resize(range.end, None);
                }
                self.slots[range.clone()].fill(Some(slot as u8));
            }
        }
    }

    /// The weapon slot the mesh at `index` of `skel_meshes` draws.
    pub fn slot_of(&self, index: usize) -> Option<u8> {
        self.slots.get(index).copied().flatten()
    }
}

pub struct LoadedActor {
    pub skeleton: Arc<Skeleton>,

    /// The skeleton reference id the nameplate hangs on: the model's `init` routine sets it with a
    /// [`ffxi_dat::scheduler::StageKind::PlateReference`] stage, else the above-head reference.
    pub plate_reference: u8,

    /// The skeleton's collision spheres, which cloth meshes push their particles out of.
    pub collision_spheres: Vec<ffxi_dat::skel::CollisionSphere>,

    pub skel_meshes: Vec<SkelMesh>,

    textures: Vec<NamedTexture>,

    pub animations: Arc<Vec<SkeletonAnimation>>,

    battle_clips: Arc<Vec<SkeletonAnimation>>,

    routines: Arc<HashMap<DatId, Scheduler>>,

    // Particle generators + their sprite meshes/textures embedded in the actor
    // DAT; auto-run generators (research/xim Actor.kt startAutoRunParticles) start at spawn.
    action_assets: Arc<kuluu_render_gfx::action_assets::ActionAssets>,

    /// Motion chunks present in this model's DAT walk whose parse yielded no usable frames
    /// (zero key frame sets or zero frames). Kept out of `animations`'s usability, not out of
    /// the vec itself: CLIP_WARN must tell "the chunk is there but broken" (seq_load_error)
    /// apart from "the model ships no such clip at all" (not_found).
    rejected_clips: Vec<DatId>,

    /// Named-play routines present in this model's DAT walk whose scheduler parse was rejected;
    /// CLIP_WARN must tell "the routine chunk is there but broken" (seq_load_error) apart from
    /// "the model ships no such routine at all" (not_found). The reason itself lives on
    /// `LoadedActor.rejected_routines`.
    rejected_routines: Vec<ffxi_dat::resource_dir::RejectedRoutine>,

    /// The primary model DAT as `{rom_dir}/{dir}/{file}.DAT` (e.g. ROM/4/109.DAT), for the
    /// CLIP_WARN line's `model=` field.
    model_dat: String,

    /// The rider fields of a mount DAT; `None` for every other model.

    /// The race config of a model built by [`load_mount_race`]; `None` for every other model.
    chocobo_race: Option<u8>,

    /// How each race sits on this model, when it is a mount.
    mount_seats: Option<ffxi_dat::cib::MountSeats>,

    /// The model's Info, merged over every Info chunk of its primary DAT
    /// ([`ResourceDir::merged_cib`]); `None` when the DAT carries none. Mounts are None on
    /// purpose: their Info layout is the `mount` variant, whose +0x0A byte is a pose type, not a
    /// scale (research/xim resource/InfoSection.kt readMountDefinition).
    cib: Option<Cib>,

    /// The waist byte of the body slot's CIB for an equipped look, before the motion-DAT floor.
    /// FFXiMain.dll 30261102_0 keeps the body CIB byte at model +0x881 (VA 0x100D0C48), and
    /// the weapon-skill and Tpc second-file choices read it there. `None` for other looks,
    /// which keep the primary DAT's own CIB byte.
    body_waist: Option<u8>,

    /// The fixed-ambient rule of the primary model DAT's kind 0x5E chunk
    /// ([`ffxi_dat::fixed_light`]). `None` keeps the area lighting.
    fixed_light: Option<FixedLight>,

    /// The outline list of the same chunk, drawn by [`crate::actor_outline`].
    outline: Option<Arc<ModelOutline>>,

    /// Whether the model carries a kind 0x5E chunk, also one that parses as neither of the two
    /// above. Such a model can take the large near-camera fade range
    /// ([`Self::near_camera_fade_range`]). No player or chocobo part DAT of game 30261102_0 has one.
    blur_chunk: bool,

    /// Each equipped weapon's handle joint and the hand bone it re-parents onto while that hand holds it; see
    /// [`weapon_handle_overrides`] and [`WeaponHolds`].
    pub weapon_handles: Vec<WeaponHandle>,

    /// The draw and sheathe this actor plays, named by its main-hand weapon's Info ([`EngageRoutines`]).
    pub engage_routines: EngageRoutines,

    /// The weapon DATs' `!w01`/`!w02`/`!w11`/`!w12` routines ([`kuluu_render_effects::weapon_effect`])
    /// and the equipment DATs' idle routines ([`equipment_idle`]).
    pub weapon_effects: crate::weapon_routines::WeaponEffects,

    /// The Info range byte that names the ranged charge and release routines
    /// ([`crate::ranged_motion`]): the ranged slot model's for a player look, the model's own
    /// for a monster or NPC. `None` for a player look without a ranged model, which reads as
    /// [`crate::ranged_motion::NO_RANGED_MODEL_BYTE`].
    pub ranged_info: Option<u8>,

    /// Which equipped weapon each mesh draws, for the 0x75 part visibility ([`crate::model_slot_visibility`]).
    pub weapon_mesh_slots: WeaponMeshSlots,

    /// The routines and clips an s2c 0x038 name resolves against ([`ServerSearch`]).
    pub server_search: ServerSearch,

    /// An NPC model's swing routine names in DAT order ([`crate::melee_swing::SwingModel`]). Empty for
    /// every other actor, which draws in digit order.
    swing_order: Arc<[DatId]>,

    /// [`FfxiRenderActor::mount_dismount`].
    mount_dismount: Option<Arc<Scheduler>>,
}

/// What an s2c 0x038 scheduler key searches on one actor. The reference reads the actor's motion-file part
/// list, then its skeleton DAT, then system DAT 0. Equipment and fishing DATs are never searched, and the battle
/// DATs sit in the part list only while the actor is engaged. `None` keeps the actor's merged routine table.
#[derive(Clone, Default)]
pub struct ServerSearch {
    /// Skeleton and idle motion routines.
    pub idle: Option<Arc<HashMap<DatId, Scheduler>>>,
    /// `idle` plus the battle DAT routines.
    pub engaged: Option<Arc<HashMap<DatId, Scheduler>>>,
    /// A kind-1 NPC with a player-race look loads the NPC default motion files. They hold no guard or
    /// damage clips, so the reaction clips of the battle set stay out of reach until the NPC engages.
    pub npc_default_motion: bool,
    /// The clips of the PC idle and upper-body motion files. A kind-1 NPC does not load them.
    pc_motion_clips: Vec<DatId>,
}

/// The routines of `dirs` under the first-writer-wins rule of [`derive_animation_sets`].
fn routines_of(dirs: &[&ResourceDir]) -> HashMap<DatId, Scheduler> {
    let mut routines = HashMap::new();
    for dir in dirs {
        for sched in dir.collect_schedulers() {
            routines
                .entry(DatId::from_name(&sched.name))
                .or_insert(sched);
        }
    }
    routines
}

impl ServerSearch {
    /// Swaps the idle motion files for the NPC default pair; the battle DATs keep their routines.
    fn with_npc_motion(self, skeleton: &ResourceDir, motion: &[ResourceDir]) -> Self {
        let battle_only = match (&self.idle, &self.engaged) {
            (Some(idle), Some(engaged)) => engaged
                .iter()
                .filter(|(id, _)| !idle.contains_key(id))
                .map(|(id, sched)| (*id, sched.clone()))
                .collect(),
            _ => HashMap::new(),
        };
        let idle = routines_of(&motion.iter().chain([skeleton]).collect::<Vec<_>>());
        let mut engaged = battle_only;
        for (id, sched) in &idle {
            engaged.entry(*id).or_insert_with(|| sched.clone());
        }
        Self {
            idle: Some(Arc::new(idle)),
            engaged: Some(Arc::new(engaged)),
            npc_default_motion: true,
            pc_motion_clips: self.pc_motion_clips,
        }
    }

    /// The search sets of an actor whose part list holds `motion` after its `skeleton` DAT, with `battle` DATs
    /// joining while engaged.
    fn new(
        skeleton: &ResourceDir,
        motion: &[&ResourceDir],
        battle: &[ResourceDir],
        npc: bool,
    ) -> Self {
        let mut parts: Vec<&ResourceDir> = motion.to_vec();
        parts.push(skeleton);
        let idle = routines_of(&parts);
        let mut with_battle = routines_of(&battle.iter().collect::<Vec<_>>());
        for (id, sched) in &idle {
            with_battle.entry(*id).or_insert_with(|| sched.clone());
        }
        Self {
            idle: Some(Arc::new(idle)),
            engaged: Some(Arc::new(with_battle)),
            npc_default_motion: npc,
            pc_motion_clips: motion.iter().flat_map(|dir| dir.animation_ids()).collect(),
        }
    }
}

/// A parsed motion chunk the pose pass can actually play: at least one key frame set and at
/// least two frames. `skel_anim::parse` reports bad data as an empty SkeletonAnimation, so a
/// zero-frame or joint-less entry in `animations` is a parse rejection, not a clip the model
/// ships.
fn is_usable_clip(anim: &SkeletonAnimation) -> bool {
    !anim.key_frame_sets.is_empty() && anim.num_frames > 0
}

/// Clip/scheduler parsing is the expensive tail of an actor load; deriving it here keeps it on
/// the loader task instead of the render main thread, and the Arcs let consumers share the
/// parsed sets without deep-cloning keyframe data. The fourth and fifth return values list the
/// chunks seen in the DAT walk but rejected by parse, so CLIP_WARN can name a seq_load_error
/// instead of a not_found.
fn derive_animation_sets(
    anim_dirs: &[ResourceDir],
    battle_dirs: &[ResourceDir],
) -> (
    Arc<Vec<SkeletonAnimation>>,
    Arc<Vec<SkeletonAnimation>>,
    Arc<HashMap<DatId, Scheduler>>,
    Vec<DatId>,
    Vec<ffxi_dat::resource_dir::RejectedRoutine>,
) {
    let animations = dedup_clips(anim_dirs.iter());
    let battle_clips = dedup_clips(battle_dirs.iter());
    let rejected_clips: Vec<DatId> = animations
        .iter()
        .chain(battle_clips.iter())
        .filter(|a| !is_usable_clip(a))
        .map(|a| a.id)
        .collect();
    let mut routines: HashMap<DatId, Scheduler> = HashMap::new();
    let mut rejected_routines: Vec<ffxi_dat::resource_dir::RejectedRoutine> = Vec::new();
    for dir in battle_dirs.iter().chain(anim_dirs.iter()) {
        let (scheds, rejected) = dir.collect_schedulers_with_rejections();
        rejected_routines.extend(rejected);
        for sched in scheds {
            routines
                .entry(DatId::from_name(&sched.name))
                .or_insert(sched);
        }
    }
    (
        Arc::new(animations),
        Arc::new(battle_clips),
        Arc::new(routines),
        rejected_clips,
        rejected_routines,
    )
}

/// The swing routine names of `dirs` in DAT order.
fn swing_dat_order<'a>(dirs: impl IntoIterator<Item = &'a ResourceDir>) -> Arc<[DatId]> {
    dirs.into_iter()
        .flat_map(|dir| dir.collect_schedulers())
        .filter(|s| matches!(&s.name[..3], b"ati" | b"bti" | b"cti" | b"dti"))
        .map(|s| DatId::from_name(&s.name))
        .collect()
}

/// The CLIP_WARN `model=` label for a file id: `{rom_dir}/{dir}/{file}.DAT`, the same join as
/// `DatLocation::join_under` without the install root.
fn model_dat_label(root: &DatRoot, file_id: u32) -> String {
    match root.resolve(file_id) {
        Ok(loc) => format!(
            "{}/{}/{}.DAT",
            loc.rom_dir, loc.sub_path.dir, loc.sub_path.file
        ),
        Err(_) => "?".to_string(),
    }
}

// research/xim EffectRoutineInstance.kt searchAssociatedDir — a sound id in a routine
// resolves against every one of the actor's resource dirs. For a PC that is where the whole
// melee sound set lives: `skaz`/`shit` in the equipped weapon's DAT, `atk1..atk4`/`dam1..dam4`
// in the FACE model DAT. Only Sep and Generator chunks are collected; the Img/D3M/MMB decode
// that `parse_action_bytes` also does is the actor loader's expensive tail and is not needed to
// turn a stage id into an se_id (ffxi_dat::action::resolve_stage_to_se). A generator that
// spawns a sound (the face DAT's `vsng`) plays only through its `sound_defs` entry.
fn collect_sound_assets(dirs: &[&[ResourceDir]]) -> kuluu_render_gfx::action_assets::ActionAssets {
    let mut assets = kuluu_render_gfx::action_assets::ActionAssets::default();
    for dir in dirs.iter().flat_map(|d| d.iter()) {
        for c in ffxi_dat::chunk::walk(dir.bytes()).flatten() {
            match ffxi_dat::kind::ChunkKind::from_u8(c.kind) {
                Some(ffxi_dat::kind::ChunkKind::Sep) => {
                    if let Ok(sep) = ffxi_dat::sep::Sep::parse(c.name, c.data) {
                        assets.seps.entry(c.name).or_insert(sep);
                    }
                }
                Some(ffxi_dat::kind::ChunkKind::Generator) => {
                    if let Ok(Some(g)) = ffxi_dat::generator::Generator::parse(c.name, c.data) {
                        assets.generators.entry(c.name).or_insert(g);
                    }
                    if let Ok(Some(d)) = ffxi_dat::particle_gen::SoundGeneratorDef::parse(c.data) {
                        assets.sound_defs.entry(c.name).or_insert(d);
                    }
                }
                _ => {}
            }
        }
    }
    assets
}

// Everything CPU-heavy about turning a LoadedActor into spawnable pieces —
// vertex conversion, mip-chain generation, bind pose — happens here so the
// loader task pays it, not the render main thread.
pub struct PreparedParts {
    texture_names: Vec<String>,
    /// Index in [`Self::texture_names`] of the actor's own environment-reflection texture.
    evev_texture: Option<usize>,

    skel_built: Vec<BuiltGroup>,

    bind_joints: FfxiJointMatrices,

    /// Bind-pose bounds of the assembled actor in bevy space (feet at y≈0),
    /// computed with the same facing/scale as `bind_joints` — i.e. the mesh as
    /// drawn. Feeds camera and hitbox bounds.
    pub bounds: Option<(Vec3, Vec3)>,
}

impl PreparedParts {
    fn triangle_count(&self) -> usize {
        self.skel_built
            .iter()
            .map(|built| {
                let mesh = &built.mesh;
                mesh.indices()
                    .map_or_else(|| mesh.count_vertices(), |indices| indices.len())
                    / 3
            })
            .sum()
    }
}

/// A finished load task's product. The images sit outside [`PreparedActor`]
/// because the spawn path `Arc`-wraps that, and a `Vec` cannot move out of an `Arc`.
struct PreparedLoad {
    actor: PreparedActor,
    images: Vec<Image>,
}

pub struct PreparedActor {
    pub loaded: LoadedActor,
    parts: PreparedParts,

    /// Resolved model scale shared by mesh preparation, posed geometry, and locator metadata.
    /// Mount and rider scaling retain their separate, currently unscaled policy.
    pub scale: f32,
}

/// Builds the static parts from the skeletal meshes only. A D3m (chunk 0x1F) in an actor DAT is
/// drawn only as an element of a particle generator that links it (`ActionAssets`), so a D3m that
/// no running generator links stays undrawn. See docs/actor-d3m-static-parts-observations-20261208.json.
fn prepare_actor_parts(
    loaded: &LoadedActor,
    texture_names: Vec<String>,
    facing_dir: f32,
    scale: f32,
) -> PreparedParts {
    let hidden = HiddenParts::of(&loaded.skel_meshes);
    let joint_count = loaded.skeleton.joints.len();
    let evev_texture = loaded.textures.iter().position(|t| t.is_evev);

    let mut bind_joints = FfxiJointMatrices::default();
    bind_joints.set_from(&pose_world(
        &loaded.skeleton,
        |_| None,
        RootTransform {
            facing_dir,
            tilt: Quat::IDENTITY,
            scale: Vec3::splat(scale),
        },
        &[],
    ));

    let mut skel_built = Vec::new();
    for (mesh_index, skel_mesh) in loaded.skel_meshes.iter().enumerate() {
        for buffer in &skel_mesh.meshes {
            if buffer.vertices.is_empty() || buffer.has_vertex_color || hidden.hides(buffer) {
                continue;
            }
            let reflection = block_reflection(&buffer.render_properties, evev_texture.is_some());
            skel_built.push(BuiltGroup {
                mesh: build_mesh(buffer, joint_count),
                texture_name: buffer.texture_name.clone(),
                tint: kuluu_render_gfx::skinned_ffxi_material::t_factor_tint(
                    buffer.render_properties.t_factor,
                ),
                texture_alpha_test: !reflection.covers_alpha(),
                reflection,
                light_multiplier: buffer.render_properties.ambient_multiplier,
                joint_aabbs: skel_joint_bounds(buffer, joint_count),
                model_slot: loaded.weapon_mesh_slots.slot_of(mesh_index).or_else(|| {
                    crate::model_slot_visibility::prop_slot_of_mesh_name(&skel_mesh.id.as_str())
                }),
                cloth: crate::actor_cloth::ClothTemplate::from_buffer(
                    buffer,
                    joint_count,
                    &loaded.collision_spheres,
                ),
            });
        }
    }

    PreparedParts {
        texture_names,
        evev_texture,
        skel_built,
        bind_joints,
        bounds: loaded.bind_pose_bounds(facing_dir, scale),
    }
}

// Re-sightings are constant while moving (entities flap in/out of the server's
// sight radius), so prepared actors are cached by look + texture quality.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum ActorPrepKey {
    Npc {
        file_id: u32,
        graph_size: u8,
        scale_percent: Option<u16>,
        mipmaps: bool,
        anisotropy: u16,
    },
    InitializedNpc {
        appearance_file_id: u32,
        graph_size: u8,
        scale_percent: Option<u16>,
        mipmaps: bool,
        anisotropy: u16,
    },
    Mount {
        race: u8,
        models: [u16; 5],
        mipmaps: bool,
        anisotropy: u16,
    },
    MountFile {
        race: u8,
        file_id: u32,
        mipmaps: bool,
        anisotropy: u16,
    },
    Ridden {
        mount: Box<ActorPrepKey>,
        rider: crate::mount_scale::MountRider,
    },
    Pc {
        race: u8,
        graph_size: u8,
        npc_motion: bool,
        mounted: bool,
        equipment: Vec<u32>,
        body: Option<u32>,
        main_weapon: Option<u32>,
        sub_weapon: Option<u32>,
        sub_model: Option<u16>,
        ranged_model: Option<u16>,
        ranged_weapon: Option<u32>,
        scale_percent: Option<u16>,
        mipmaps: bool,
        anisotropy: u16,
    },
}

impl ActorPrepKey {
    /// An NPC look that swaps to another model file. Only this change runs the vanish and fade
    /// sequence; a PC appearance edit or a quality change swaps in one step.
    fn is_npc_model_change(&self, other: &Self) -> bool {
        let file = |key: &Self| match key {
            Self::Npc { file_id, .. } => Some(*file_id),
            Self::InitializedNpc {
                appearance_file_id, ..
            } => Some(*appearance_file_id),
            _ => None,
        };
        matches!((file(self), file(other)), (Some(a), Some(b)) if a != b)
    }

    /// Both keys describe one PC appearance and differ only in the seat state.
    /// A mounted look omits the weapon models, which are the last entries of
    /// the equipment list, so one list is a prefix of the other.
    fn differs_only_in_seat(&self, other: &Self) -> bool {
        let (
            Self::Pc {
                race,
                graph_size,
                npc_motion,
                mounted,
                equipment,
                body,
                sub_model,
                scale_percent,
                mipmaps,
                anisotropy,
                main_weapon: _,
                sub_weapon: _,
                ranged_model: _,
                ranged_weapon: _,
            },
            Self::Pc {
                race: other_race,
                graph_size: other_graph_size,
                npc_motion: other_npc_motion,
                mounted: other_mounted,
                equipment: other_equipment,
                body: other_body,
                sub_model: other_sub_model,
                scale_percent: other_scale_percent,
                mipmaps: other_mipmaps,
                anisotropy: other_anisotropy,
                main_weapon: _,
                sub_weapon: _,
                ranged_model: _,
                ranged_weapon: _,
            },
        ) = (self, other)
        else {
            return false;
        };
        let (seated, standing) = if *mounted {
            (equipment, other_equipment)
        } else {
            (other_equipment, equipment)
        };
        mounted != other_mounted
            && standing.starts_with(seated)
            && scale_percent == other_scale_percent
            && (
                race, graph_size, npc_motion, body, sub_model, mipmaps, anisotropy,
            ) == (
                other_race,
                other_graph_size,
                other_npc_motion,
                other_body,
                other_sub_model,
                other_mipmaps,
                other_anisotropy,
            )
    }
}

fn actor_model_scale(subject: &ActorSubject, cib: Option<Cib>) -> f32 {
    if let ActorSubject::Pc {
        scale_percent: Some(percent),
        ..
    }
    | ActorSubject::Npc {
        scale_percent: Some(percent),
        ..
    }
    | ActorSubject::InitializedNpc {
        scale_percent: Some(percent),
        ..
    } = subject
    {
        return f32::from(*percent) / 100.0;
    }
    let graph_size = match subject {
        ActorSubject::Npc { graph_size, .. }
        | ActorSubject::InitializedNpc { graph_size, .. }
        | ActorSubject::Pc { graph_size, .. } => *graph_size,
        ActorSubject::Mount { .. }
        | ActorSubject::MountFile { .. }
        | ActorSubject::Ridden { .. } => return 1.0,
    };
    cib.map_or(1.0, |cib| cib.scale_factor(graph_size))
}

/// The scale of a loaded model: a ridden mount's comes from its rider, any other from its own size.
fn prepared_model_scale(
    root: &DatRoot,
    subject: &ActorSubject,
    cib: Option<Cib>,
    rider: Option<crate::mount_scale::MountRider>,
) -> f32 {
    let Some(rider) = rider else {
        return actor_model_scale(subject, cib);
    };
    let mount = match subject {
        ActorSubject::Mount { race, .. } | ActorSubject::MountFile { race, .. } => {
            race_info(root, *race)
        }
        _ => cib,
    };
    crate::mount_scale::ridden_mount_scale(mount, race_info(root, rider.race), rider.graph_size)
}

/// The scale the race skeleton's CIB authors for a lobby size class (0 S, 1 M,
/// 2 L). 1.0 when the install cannot tell.
pub fn pc_size_scale(root: &DatRoot, race: u8, size: u8) -> f32 {
    race_info(root, race).map_or(1.0, |cib| cib.scale_factor(size))
}

/// The Info record of a race's config DAT, for the playable races and the chocobo races.
pub(crate) fn race_info(root: &DatRoot, race: u8) -> Option<Cib> {
    skeleton_file_id_for_race(main_dll_for_root(root.root()).as_deref(), race)
        .and_then(|file_id| read_dat(root, file_id))
        .and_then(|bytes| ResourceDir::from_bytes(bytes).merged_cib())
}

fn prep_key(
    subject: &ActorSubject,
    q: kuluu_render_gfx::zone_texture::TextureQuality,
) -> ActorPrepKey {
    match subject {
        ActorSubject::Npc {
            file_id,
            graph_size,
            scale_percent,
        } => ActorPrepKey::Npc {
            file_id: *file_id,
            graph_size: *graph_size,
            scale_percent: *scale_percent,
            mipmaps: q.mipmaps,
            anisotropy: q.anisotropy,
        },
        ActorSubject::InitializedNpc {
            appearance_file_id,
            graph_size,
            scale_percent,
        } => ActorPrepKey::InitializedNpc {
            appearance_file_id: *appearance_file_id,
            graph_size: *graph_size,
            scale_percent: *scale_percent,
            mipmaps: q.mipmaps,
            anisotropy: q.anisotropy,
        },
        ActorSubject::Ridden { mount, rider } => ActorPrepKey::Ridden {
            mount: Box::new(prep_key(mount, q)),
            rider: *rider,
        },
        ActorSubject::Mount { race, models } => ActorPrepKey::Mount {
            race: *race,
            models: *models,
            mipmaps: q.mipmaps,
            anisotropy: q.anisotropy,
        },
        ActorSubject::MountFile { race, file_id } => ActorPrepKey::MountFile {
            race: *race,
            file_id: *file_id,
            mipmaps: q.mipmaps,
            anisotropy: q.anisotropy,
        },
        ActorSubject::Pc {
            race,
            graph_size,
            npc_motion,
            mounted,
            equipment,
            body,
            main_weapon,
            sub_weapon,
            sub_model,
            ranged_model,
            ranged_weapon,
            scale_percent,
        } => ActorPrepKey::Pc {
            race: *race,
            graph_size: *graph_size,
            npc_motion: *npc_motion,
            mounted: *mounted,
            equipment: equipment.clone(),
            body: *body,
            main_weapon: *main_weapon,
            sub_weapon: *sub_weapon,
            sub_model: *sub_model,
            ranged_model: *ranged_model,
            ranged_weapon: *ranged_weapon,
            scale_percent: *scale_percent,
            mipmaps: q.mipmaps,
            anisotropy: q.anisotropy,
        },
    }
}

const ACTOR_PREP_CACHE_CAP: usize = 48;
/// Bound idle HD looks without forcing every ordinary look to reload.
const ACTOR_PREP_CACHE_BYTES: usize = 128 * 1024 * 1024;

struct ActorPrepEntry {
    prepared: Arc<PreparedActor>,
    /// Filled on first spawn: every later spawn of this look reuses the same Mesh assets, so
    /// Bevy's batcher can group their draws (same pipeline + material + mesh) instead of
    /// encoding one draw per fresh Mesh handle.
    mesh_handles: Vec<Handle<Mesh>>,
    /// Uploaded once per look at load completion, so N entities sharing a look cost one GPU
    /// texture set and one material rather than N of each.
    image_handles: Vec<Handle<Image>>,
    image_bytes: usize,
}

#[derive(Default)]
struct ActorPrepCache {
    map: HashMap<ActorPrepKey, ActorPrepEntry>,
    order: std::collections::VecDeque<ActorPrepKey>,
}

impl ActorPrepCache {
    fn get_and_promote(
        &mut self,
        key: &ActorPrepKey,
    ) -> Option<(Arc<PreparedActor>, Vec<Handle<Image>>)> {
        let entry = self.map.get(key)?;
        let hit = (Arc::clone(&entry.prepared), entry.image_handles.clone());
        self.order.retain(|k| k != key);
        self.order.push_back(key.clone());
        Some(hit)
    }

    fn insert(
        &mut self,
        key: ActorPrepKey,
        prepared: Arc<PreparedActor>,
        image_handles: Vec<Handle<Image>>,
        image_bytes: usize,
    ) {
        let entry = ActorPrepEntry {
            prepared,
            mesh_handles: Vec::new(),
            image_handles,
            image_bytes,
        };
        if self.map.insert(key.clone(), entry).is_none() {
            self.order.push_back(key);
        }
        while self.map.len() > ACTOR_PREP_CACHE_CAP
            || self
                .map
                .values()
                .map(|entry| entry.image_bytes)
                .sum::<usize>()
                > ACTOR_PREP_CACHE_BYTES
        {
            let Some(evict) = self.order.pop_front() else {
                break;
            };
            self.map.remove(&evict);
        }
    }

    fn mesh_handles(
        &mut self,
        key: &ActorPrepKey,
        meshes: &mut Assets<Mesh>,
    ) -> Option<Vec<Handle<Mesh>>> {
        let entry = self.map.get_mut(key)?;
        if entry.mesh_handles.is_empty() {
            entry.mesh_handles = add_part_meshes(&entry.prepared.parts, meshes);
        }
        Some(entry.mesh_handles.clone())
    }
}

fn add_part_meshes(parts: &PreparedParts, meshes: &mut Assets<Mesh>) -> Vec<Handle<Mesh>> {
    parts
        .skel_built
        .iter()
        .map(|b| meshes.add(b.mesh.clone()))
        .collect()
}

/// The Info range byte of the ranged slot model in DAT `file_id`, when that DAT has an Info chunk.
fn ranged_info_byte(root: &DatRoot, file_id: u32) -> Option<u8> {
    read_dat(root, file_id)
        .map(ResourceDir::from_bytes)
        .and_then(|d| d.merged_cib())
        .map(|c| c.range_type.to_u8())
}

/// Whether the model DAT `file_id` holds the skeleton that [`load_npc`] needs.
pub(crate) fn dat_has_skeleton(root: &DatRoot, file_id: u32) -> bool {
    read_dat(root, file_id).is_some_and(|bytes| first_skeleton(&bytes).is_some())
}

pub(crate) fn read_dat(root: &DatRoot, file_id: u32) -> Option<Vec<u8>> {
    let loc = root.resolve(file_id).ok()?;
    fs::read(loc.path_under(root)).ok()
}

fn dedup_clips<'a>(dirs: impl Iterator<Item = &'a ResourceDir>) -> Vec<SkeletonAnimation> {
    let mut out: Vec<SkeletonAnimation> = Vec::new();
    let mut seen: std::collections::HashSet<DatId> = std::collections::HashSet::new();
    for dir in dirs {
        for anim in dir.collect_animations() {
            if seen.insert(anim.id) {
                out.push(anim);
            }
        }
    }
    out
}

fn full_texture_name(body: &[u8]) -> String {
    body.get(1..0x11)
        .map(|raw| raw.iter().map(|&b| b as char).collect())
        .unwrap_or_default()
}

fn collect_textures(node: &ChunkNode<'_>, out: &mut Vec<NamedTexture>) {
    if ChunkKind::from_u8(node.chunk.kind) == Some(ChunkKind::Img) {
        if let Ok(texture) = decode_texture(node.chunk.data) {
            let name = full_texture_name(node.chunk.data);
            out.push(NamedTexture {
                name,
                texture,
                is_evev: node.chunk.name == *b"evev",
            });
        }
    }
    for child in &node.children {
        collect_textures(child, out);
    }
}

fn first_skeleton(bytes: &[u8]) -> Option<Skeleton> {
    ResourceDir::from_bytes(bytes.to_vec())
        .collect_skeletons()
        .into_iter()
        .next()
}

pub use kuluu_render_core::dat_root::{resolve_actor_root, ActorDatRoot};

/// Ridden-chocobo race configs, one per coat colour, paired with the equipment
/// table row its body parts come from. The race index and equipment row diverge for every non-playable
/// config, so the pairing is data, not arithmetic. Unverified lead: the pairs come from a community
/// implementation, and only one rider race has been paired (docs/reference-citation-actors-render-contracts.json).
const CHOCOBO_RACE_TABLE: [(u8, u8); 5] = [(32, 12), (33, 13), (34, 14), (35, 15), (36, 16)];

/// The body slots a chocobo is assembled from. It has no face row and carries no
/// weapons, so the playable races' 0 and 6..=8 are simply absent from its block
/// of the equipment lookup table.
const MOUNT_BODY_SLOTS: std::ops::RangeInclusive<u8> = 1..=5;

/// The part models of a ridden chocobo, which wears the saddled body (body 0).
pub const RIDDEN_CHOCOBO_MODELS: [u16; 5] = [0; 5];

/// The part file for one chocobo slot. A model id past the slot's bands draws model 0.
pub(crate) fn mount_part_file(
    dll: &ffxi_dat::main_dll::MainDll,
    table_index: u8,
    slot: u8,
    model_id: u16,
) -> Option<u32> {
    let model_id = model_id & crate::look_resolver::EQUIP_SLOT_ID_MODEL_MASK;
    dll.equipment_model_index(table_index, slot, model_id)
        .or_else(|| dll.equipment_model_index(table_index, slot, 0))
}

/// The rented chocobo of an \[S\] zone: one file with the skeleton, clips and Info record of the
/// yellow race config and an armoured body (`FFXiMain.dll 30261102_0` `f_100d2f60`).
pub const PAST_CHOCOBO_FILE_ID: u32 = 0x996C;

pub fn chocobo_race_for_colour(colour: kuluu_snapshot::ChocoboColour) -> u8 {
    use kuluu_snapshot::ChocoboColour as C;
    let index = match colour {
        C::Yellow => 0,
        C::Black => 1,
        C::Blue => 2,
        C::Red => 3,
        C::Green => 4,
    };
    CHOCOBO_RACE_TABLE[index].0
}

/// Whether `race` is one of the chocobo race configs that [`load_mount_race`] loads.
pub(crate) fn is_chocobo_race(race: u8) -> bool {
    mount_equipment_table_index(race).is_some()
}

fn mount_equipment_table_index(race: u8) -> Option<u8> {
    CHOCOBO_RACE_TABLE
        .iter()
        .find_map(|&(r, table)| (r == race).then_some(table))
}

/// Whether the actor's idle clip is `chi?`: a mounted rider, its mount, and any actor drawn from a
/// chocobo race config, such as a trainer's stall bird. Those race DATs ship `chi0` and no `idl?`
/// clip (docs/chocobo-stall-motion-question-implement-084c-w100-20261224.json).
fn idles_on_chocobo_clip(mounted: bool, chocobo_race: Option<u8>) -> bool {
    mounted || chocobo_race.is_some()
}

/// Whether a mounted actor takes the mount clips yet. A rider of a mount other than a chocobo keeps
/// its on-foot clip until the mount's seat names its pose: the reference blends it from `idl` to
/// `5hi0` or `6hi0` with no `chi0` between, in the own view and seen by another player.
/// `mount_is_chocobo` is `None` for an actor that has no mount actor.
fn takes_mount_clip(mounted: bool, mount_is_chocobo: Option<bool>, seated: bool) -> bool {
    mounted && (seated || mount_is_chocobo != Some(false))
}

/// Whether the mount that `world_id` rides is a chocobo, `None` when it rides none. A mount actor
/// rides nothing: its own id already carries the mount bit, so a plain lookup would find itself.
fn ridden_mount_is_chocobo(
    by_id: &HashMap<u32, SnapshotActorState>,
    world_id: u32,
) -> Option<bool> {
    if crate::scene::mount_actor_rider(world_id).is_some() {
        return None;
    }
    by_id
        .get(&crate::scene::mount_actor_id(world_id))
        .map(|mount| mount.mount_is_chocobo)
}

/// A mount built from a PC race config: the skeleton and its `chi?`/run/walk
/// clips come from the race DAT, the body parts from the race's equipment table
/// row at the ids in `models`, one for each of slots 1 to 5. Body 0 carries the
/// saddle and harness and body 1 does not
/// (docs/chocobo-stall-gear-observations-implement-084c-w42-20261224.json).
pub fn load_mount_race(root: &DatRoot, race: u8, models: [u16; 5]) -> Result<LoadedActor, String> {
    kuluu_render_core::perf_probe::note_model_load();
    let dll = main_dll_for_root(root.root())
        .ok_or_else(|| format!("FFXiMain.dll unreadable under {}", root.root().display()))?;
    let table_index = mount_equipment_table_index(race)
        .ok_or_else(|| format!("race {race} is not a mount race config"))?;
    let skel_file_id = u32::from(
        dll.base_race_config_index(race)
            .ok_or_else(|| format!("no race-config table entry for mount race {race}"))?,
    );

    let skel_bytes = read_dat(root, skel_file_id)
        .ok_or_else(|| format!("read mount race dat {skel_file_id}"))?;
    let skeleton = first_skeleton(&skel_bytes)
        .ok_or_else(|| format!("no skeleton in mount race dat {skel_file_id}"))?;

    let mut textures = Vec::new();
    let mut skel_meshes = Vec::new();
    let mut anim_dirs = vec![ResourceDir::from_bytes(skel_bytes.clone())];
    collect_textures(&walk_tree(&skel_bytes), &mut textures);

    let mut unrendered: Vec<u32> = Vec::new();
    for (slot, model_id) in MOUNT_BODY_SLOTS.zip(models) {
        let Some(file_id) = mount_part_file(&dll, table_index, slot, model_id) else {
            continue;
        };
        let Some(bytes) = read_dat(root, file_id) else {
            unrendered.push(file_id);
            continue;
        };
        let meshes = ResourceDir::from_bytes(bytes.clone()).collect_skel_meshes();
        if meshes.is_empty() {
            unrendered.push(file_id);
            continue;
        }
        skel_meshes.extend(meshes);
        collect_textures(&walk_tree(&bytes), &mut textures);
        anim_dirs.push(ResourceDir::from_bytes(bytes));
    }
    if !unrendered.is_empty() {
        warn!("load_mount_race race={race}: body files resolved but unrendered {unrendered:?}");
    }
    if skel_meshes.is_empty() {
        return Err(format!("no body meshes for mount race {race}"));
    }

    let (animations, battle_clips, routines, rejected_clips, rejected_routines) =
        derive_animation_sets(&anim_dirs, &[]);
    Ok(LoadedActor {
        skeleton: Arc::new(skeleton),
        skel_meshes,
        textures,
        animations,
        battle_clips,
        routines,
        action_assets: Arc::new(collect_sound_assets(&[&anim_dirs])),
        rejected_clips,
        rejected_routines,
        model_dat: model_dat_label(root, skel_file_id),
        chocobo_race: Some(race),
        mount_seats: None,
        // The mount's own Info chunk uses the `mount` layout (rotation/poseType at +0x02/+0x0A,
        // research/xim resource/InfoSection.kt readMountDefinition); parsing it with the info
        // layout would misread poseType as a scale byte, so none is read. Its rider camera
        // lift is unset in every chocobo file
        // (docs/chase-pivot-mounted-span-static-read-implement-084c-w661-20261226.json).
        cib: None,
        body_waist: None,
        fixed_light: None,
        outline: None,
        blur_chunk: false,
        weapon_handles: Vec::new(),
        engage_routines: EngageRoutines::default(),
        weapon_effects: Default::default(),
        ranged_info: None,
        swing_order: Default::default(),
        mount_dismount: None,
        server_search: ServerSearch::default(),
        weapon_mesh_slots: Default::default(),
        plate_reference: ffxi_dat::scheduler::DEFAULT_PLATE_REFERENCE,
        collision_spheres: Vec::new(),
    })
}

/// The naked default body: face 0 and model 0 of each clothing slot (1 head
/// .. 5 feet); the weapon slots stay empty.
fn default_pc_equipment(dll: &ffxi_dat::main_dll::MainDll, race: u8) -> Vec<u32> {
    use crate::look_resolver::{equipment_dat_id, face_dat_id};
    let mut out = Vec::new();
    if let Some(f) = face_dat_id(dll, 0, race) {
        out.push(f);
    }

    for slot in 1u8..=5 {
        if let Some(f) = equipment_dat_id(dll, slot, 0, race) {
            out.push(f);
        }
    }
    out
}

// research/XIClient/src/XIClient/source/World/Actor/SkeletalMeshActor.cpp
// SkeletalMeshActor::GetUpperBodyDatIndex and SkeletalMeshActor::GetWaistDatIndex
// — the two companion motion DATs sit at fixed offsets from the race skeleton
// base, indexed by a CIB byte.
const UPPER_BODY_MOTION_OFFSET: u32 = 1;
const WAIST_MOTION_OFFSET: u32 = 2;
/// `SkeletalMeshActor::GetWaistDatIndex` floors waist_type at 1 before using it, so an
/// unequipped or CIB-less body still resolves to the trousers waist rather than colliding with
/// the upper-body DAT.
const WAIST_TYPE_MIN: u8 = 1;

/// One DAT off the race's action-animation base.
/// research/xim poc/Model.kt, PcModel.getMountAnimationResource.
fn action_anim_dat(
    root: &DatRoot,
    dll: Option<&ffxi_dat::main_dll::MainDll>,
    race: u8,
    offset: u16,
) -> Option<Vec<u8>> {
    let base = dll?.base_action_animation_index(race)?;
    read_dat(root, u32::from(base + offset))
}

/// An action animation DAT and, for a body with waist motion, the companion that holds its
/// waist-slot clips. Empty when the file itself does not load.
fn action_anim_dirs(
    root: &DatRoot,
    dll: Option<&ffxi_dat::main_dll::MainDll>,
    race: u8,
    offset: u16,
    body_waist: u8,
) -> Vec<ResourceDir> {
    let Some(main) = action_anim_dat(root, dll, race, offset) else {
        return Vec::new();
    };
    let companion = ffxi_dat::main_dll::action_anim_waist_offset(body_waist)
        .and_then(|waist| action_anim_dat(root, dll, race, offset + waist));
    std::iter::once(main)
        .chain(companion)
        .map(ResourceDir::from_bytes)
        .collect()
}

/// Puts the seat poses (`chi?` for a chocobo, `{n}un?` for the other mounts), their run and walk
/// variants and the dismount routines first in `anim_dirs`. They ship in files off the race's
/// action-animation base. Reference observation: a mounted PC takes its seat clips from these files
/// (docs/mount-dismount-live-observations.json). Unverified: that the set holds them only while the actor rides.
/// Returns the rider's `coff` for a mount other than a chocobo.
///
/// The chocobo file goes first, so its `coff` is the one a rider resolves by name. The model is
/// not keyed on the mount, so every rider carries both files.
fn push_mount_clips(
    root: &DatRoot,
    dll: Option<&ffxi_dat::main_dll::MainDll>,
    race: u8,
    body_waist: u8,
    anim_dirs: &mut Vec<ResourceDir>,
) -> Option<Arc<Scheduler>> {
    use ffxi_dat::main_dll::{ACTION_ANIM_CHOCOBO_OFFSET, ACTION_ANIM_MOUNT_OFFSET};
    let seats = action_anim_dirs(root, dll, race, ACTION_ANIM_MOUNT_OFFSET, body_waist);
    if seats.is_empty() {
        warn!("load_pc race={race}: no mount-pose DAT — rider will not sit");
    }
    let dismount = seats
        .iter()
        .flat_map(ResourceDir::collect_schedulers)
        .find(|routine| routine.name == crate::mount_departure::DEPARTURE_ROUTINE)
        .map(Arc::new);
    anim_dirs.splice(0..0, seats);
    let chocobo = action_anim_dirs(root, dll, race, ACTION_ANIM_CHOCOBO_OFFSET, body_waist);
    if chocobo.is_empty() {
        warn!("load_pc race={race}: no chocobo DAT — rider will not dismount");
    }
    anim_dirs.splice(0..0, chocobo);
    dismount
}

/// Fishing is not a load-time property the way mounting is: any PC in view can start a cast at
/// any time, and an actor is built once, so the fishing DAT rides along for every PC. It is a
/// quarter the size of the race base and carries the `fsh*` routines the pose selector resolves
/// through. The held rod's model id picks which of the two character fishing files.
fn push_fishing_clips(
    root: &DatRoot,
    dll: Option<&ffxi_dat::main_dll::MainDll>,
    race: u8,
    ranged_model: Option<u16>,
    body_waist: u8,
    anim_dirs: &mut Vec<ResourceDir>,
) {
    let rod_index = ranged_model.map_or(0, |word| {
        word & crate::look_resolver::EQUIP_SLOT_ID_MODEL_MASK
    });
    let offset = ffxi_dat::main_dll::fishing_animation_offset(rod_index);
    let dirs = action_anim_dirs(root, dll, race, offset, body_waist);
    if dirs.is_empty() {
        warn!("load_pc race={race}: no fishing DAT — fishing poses unavailable");
    }
    anim_dirs.extend(dirs);
}

/// Any PC can take a chair at any time, so its clips load with every PC.
fn push_chair_clips(
    root: &DatRoot,
    dll: Option<&ffxi_dat::main_dll::MainDll>,
    race: u8,
    body_waist: u8,
    anim_dirs: &mut Vec<ResourceDir>,
) {
    let offset = ffxi_dat::main_dll::ACTION_ANIM_CHAIR_OFFSET;
    let dirs = action_anim_dirs(root, dll, race, offset, body_waist);
    if dirs.is_empty() {
        warn!("load_pc race={race}: no chair DAT — a chair seats no one");
    }
    anim_dirs.extend(dirs);
}

/// One equipped weapon's re-parent: the handle joint its Info standard-joint byte names, and the bone of the hand that
/// holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponHandle {
    pub hand: WeaponHand,
    pub handle: usize,
    pub bone: usize,
}

/// The weapon re-parents retail makes on a PC (`FFXiMain.dll retail-2026-09` RVA 0x2A1C7..0x2A25B): the main weapon's
/// standard joint (Info +0x06, kept at actor +0x87E) onto the right-hand standard position (0x7F), the sub weapon's
/// (actor +0x888) onto the left (0x7E), each resolved in this skeleton's reference table. A held mesh binds to a child
/// of the handle joint, so without the re-parent it rides the hip chain - rotating with every torso step - instead of
/// following the arm. Whether a pair applies on a frame is its hand's hold ([`WeaponHolds`]).
fn weapon_handle_overrides(
    skeleton: &Skeleton,
    main_weapon: Option<&Cib>,
    sub_weapon: Option<&Cib>,
) -> Vec<WeaponHandle> {
    let mut handles: Vec<WeaponHandle> = Vec::new();
    for (weapon, hand, hand_slot) in [
        (
            main_weapon,
            WeaponHand::Main,
            ffxi_dat::skel::standard_position::RIGHT_HAND,
        ),
        (
            sub_weapon,
            WeaponHand::Sub,
            ffxi_dat::skel::standard_position::LEFT_HAND,
        ),
    ] {
        let Some(slot) = weapon.and_then(|c| c.standard_joint).map(usize::from) else {
            continue;
        };
        let (Some(handle), Some(bone)) = (
            skeleton.reference_at(slot),
            skeleton.reference_at(hand_slot),
        ) else {
            continue;
        };
        if handle.index != bone.index
            && !handles
                .iter()
                .any(|h| h.handle == handle.index && h.bone == bone.index)
        {
            handles.push(WeaponHandle {
                hand,
                handle: handle.index,
                bone: bone.index,
            });
        }
    }
    handles
}

/// [`load_pc_with_sub_model`] for a PC built without a look: no sub slot model, so dual wield is read off the sub
/// weapon's own Info.
pub fn load_pc(
    root: &DatRoot,
    race: u8,
    mounted: bool,
    equipment: &[u32],
    body: Option<u32>,
    main_weapon: Option<u32>,
    sub_weapon: Option<u32>,
) -> Result<LoadedActor, String> {
    load_pc_with_sub_model(
        root,
        race,
        mounted,
        equipment,
        body,
        main_weapon,
        sub_weapon,
        None,
        None,
    )
}

/// Whether a PC fights with a weapon in each hand. Retail decides it from the sub slot's model alone (`FFXiMain.dll
/// retail-2026-09` RVA 0xD3CFC..0xD3D2B, a model out of the slot's range reading as model 0 at RVA 0xD3C81..0xD3CAB),
/// by the build-scoped ranges the left-swing reaction already reads ([`ffxi_dat::client_profile::OffhandModelRule`]).
/// Without the sub slot's model, or on an install with no measured rule, the sub weapon's own animation byte stands in
/// (unverified lead: a community implementation does the same).
fn pc_dual_wields(
    root: &DatRoot,
    dll: Option<&ffxi_dat::main_dll::MainDll>,
    race: u8,
    sub_model: Option<u16>,
    sub_animation_type: Option<u8>,
) -> bool {
    let rule = root
        .profile()
        .known
        .and_then(|client| client.offhand_model_rule);
    match (rule, dll, sub_model) {
        (Some(rule), Some(dll), Some(sub_model)) => {
            crate::look_resolver::offhand_model_id(dll, sub_model, race)
                .is_some_and(|model| rule.qualifies(model))
        }
        _ => dll.is_some() && sub_animation_type.is_some_and(|b| b != ffxi_dat::cib::CIB_UNSET),
    }
}

/// Retail loads a PC's weapon blocks and nothing else once its weapon names a battle type (`FFXiMain.dll
/// retail-2026-09` RVA 0xD16C0 loads that type's block, RVA 0xD1970 the two dual-wield blocks). kuluu keeps the
/// race-wide block behind them for families no weapon block authors, but it must not lend a member to a family one
/// does: every member of a family plays as a layer of the same motion, so a borrowed one posed another weapon's limbs
/// under this weapon's.
fn drop_borrowed_family_members(
    clips: Arc<Vec<SkeletonAnimation>>,
    weapon_dirs: &[ResourceDir],
) -> Arc<Vec<SkeletonAnimation>> {
    let family = |id: &DatId| [id.0[0], id.0[1], id.0[2]];
    // The clip names alone, off the chunk headers: the clips themselves were parsed once already.
    let weapon_ids: std::collections::HashSet<DatId> = weapon_dirs
        .iter()
        .flat_map(|dir| ffxi_dat::chunk::walk(dir.bytes()).flatten())
        .filter(|chunk| ChunkKind::from_u8(chunk.kind) == Some(ChunkKind::AnimMo2))
        .map(|chunk| DatId::from_name(&chunk.name))
        .collect();
    let weapon_families: std::collections::HashSet<[u8; 3]> =
        weapon_ids.iter().map(family).collect();
    if clips
        .iter()
        .all(|clip| weapon_ids.contains(&clip.id) || !weapon_families.contains(&family(&clip.id)))
    {
        return clips;
    }
    Arc::new(
        clips
            .iter()
            .filter(|clip| {
                weapon_ids.contains(&clip.id) || !weapon_families.contains(&family(&clip.id))
            })
            .cloned()
            .collect(),
    )
}

/// The routine twin of [`drop_borrowed_family_members`]: a race-wide routine whose three-letter family a weapon
/// block authors is not the actor's. An unarmed Hume male loads battle block 9682 with only `ati0` and `ati1`, so
/// the race block's `ati2` is not a swing the reference can draw.
fn drop_borrowed_family_routines(
    routines: Arc<HashMap<DatId, Scheduler>>,
    weapon_dirs: &[ResourceDir],
    race_dirs: &[ResourceDir],
) -> Arc<HashMap<DatId, Scheduler>> {
    let names = |dirs: &[ResourceDir]| -> std::collections::HashSet<DatId> {
        dirs.iter()
            .flat_map(|dir| dir.collect_schedulers())
            .map(|sched| DatId::from_name(&sched.name))
            .collect()
    };
    retain_weapon_families(routines, &names(weapon_dirs), &names(race_dirs))
}

/// The set arithmetic of [`drop_borrowed_family_routines`] over routine names.
fn retain_weapon_families(
    routines: Arc<HashMap<DatId, Scheduler>>,
    weapon_names: &std::collections::HashSet<DatId>,
    race_names: &std::collections::HashSet<DatId>,
) -> Arc<HashMap<DatId, Scheduler>> {
    let family = |id: &DatId| [id.0[0], id.0[1], id.0[2]];
    let weapon_families: std::collections::HashSet<[u8; 3]> =
        weapon_names.iter().map(family).collect();
    let borrowed = |id: &DatId| {
        race_names.contains(id)
            && !weapon_names.contains(id)
            && weapon_families.contains(&family(id))
    };
    if !routines.keys().any(borrowed) {
        return routines;
    }
    Arc::new(
        routines
            .iter()
            .filter(|(id, _)| !borrowed(id))
            .map(|(id, sched)| (*id, sched.clone()))
            .collect(),
    )
}

/// Append each equipment file's meshes and textures to the PC's model, recording the mesh ranges.
/// Returns the files' idle routines in slot order.
fn load_equipment_meshes(
    root: &DatRoot,
    race: u8,
    equipment: &[u32],
    skel_meshes: &mut Vec<SkelMesh>,
    textures: &mut Vec<NamedTexture>,
    anim_dirs: &mut Vec<ResourceDir>,
    weapon_mesh_slots: &mut WeaponMeshSlots,
) -> Vec<crate::weapon_routines::HandRoutines> {
    let mut idle = Vec::new();
    let mut equip_trace: Vec<(u32, &'static str)> = Vec::new();
    for &file_id in equipment {
        let Some(bytes) = read_dat(root, file_id) else {
            equip_trace.push((file_id, "unreadable"));
            continue;
        };
        let dir = ResourceDir::from_bytes(bytes.clone());
        let meshes = dir.collect_skel_meshes();
        if meshes.is_empty() {
            equip_trace.push((file_id, "0 meshes"));
            continue;
        }
        equip_trace.push((file_id, "ok"));
        let first = skel_meshes.len();
        skel_meshes.extend(meshes);
        weapon_mesh_slots
            .files
            .push((file_id, first..skel_meshes.len()));
        collect_textures(&walk_tree(&bytes), textures);
        idle.extend(crate::weapon_routines::idle_routines(&dir, &bytes));
        anim_dirs.push(ResourceDir::from_bytes(bytes));
    }
    debug!("load_pc race={race}: equipment {equip_trace:?}");
    // A slot that resolved to a file but yielded no mesh renders as a missing
    // body part (e.g. a headless PC when a head model fails to load) — surface it
    // instead of silently dropping at debug level.
    let dropped: Vec<u32> = equip_trace
        .iter()
        .filter(|(_, status)| *status != "ok")
        .map(|&(file_id, _)| file_id)
        .collect();
    if !dropped.is_empty() {
        warn!("load_pc race={race}: equipment files resolved but unrendered {dropped:?}");
    }
    idle
}

/// The waist-slot clips of the waist/cloth blocks: the battle stance's own `btl2` and the swings' waist parts
/// (at02/at12/at22, and al02/al12/al22 for the off hand). Race-wide 9672 carries btl0/btl1 only. Their keyed bones
/// take precedence over lower base layers. The standing guard and parry are `gdi6` and `pyi6` from these blocks:
/// a sword's main block holds only the moving `pym1`.
fn waist_slot_clips(
    root: &DatRoot,
    blocks: combat_stance::BattleMotionBlocks,
) -> Vec<SkeletonAnimation> {
    [blocks.skirt_battle, blocks.skirt_off_hand]
        .into_iter()
        .flatten()
        .filter_map(|file| read_dat(root, file))
        .flat_map(|bytes| ResourceDir::from_bytes(bytes).collect_animations())
        .filter(|clip| {
            clip.id.final_digit() == Some(WAIST_SLOT)
                || (clip.id.final_digit() == Some(STANDING_DEFEND_SLOT)
                    && STANDING_DEFEND.contains(&clip.id.as_str().get(..3).unwrap_or_default()))
        })
        .collect()
}

/// A PC's model and motion sets. `sub_model` is the look's sub slot word, which decides dual wield ([`pc_dual_wields`]).
#[allow(clippy::too_many_arguments)]
pub fn load_pc_with_sub_model(
    root: &DatRoot,
    race: u8,
    mounted: bool,
    equipment: &[u32],
    body: Option<u32>,
    main_weapon: Option<u32>,
    sub_weapon: Option<u32>,
    sub_model: Option<u16>,
    ranged_model: Option<u16>,
) -> Result<LoadedActor, String> {
    // One parsed FFXiMain.dll per install root, shared with every other consumer;
    // `None` (unreadable) degrades to the shipped fallback tables for the
    // skeleton and battle DATs and to no action poses or default body.
    let dll = main_dll_for_root(root.root());
    if dll.is_none() {
        warn!("load_pc race={race}: FFXiMain.dll unreadable; action poses and default gear unavailable");
    }
    let skel_file_id = skeleton_file_id_for_race(dll.as_deref(), race)
        .ok_or_else(|| format!("unsupported race {race}"))?;
    let skel_bytes =
        read_dat(root, skel_file_id).ok_or_else(|| format!("read skel dat {skel_file_id}"))?;
    let skeleton = first_skeleton(&skel_bytes)
        .ok_or_else(|| format!("no skeleton in race dat {skel_file_id}"))?;

    let mut skel_meshes = Vec::new();
    let mut textures = Vec::new();
    let mut anim_dirs = vec![ResourceDir::from_bytes(skel_bytes.clone())];

    // The race skeleton supplies movement metadata and the authored size-class scale table.
    let race_cib;
    {
        let dir = ResourceDir::from_bytes(skel_bytes.clone());
        skel_meshes.extend(dir.collect_skel_meshes());
        collect_textures(&walk_tree(&skel_bytes), &mut textures);
        race_cib = dir.merged_cib();
    }

    // Three motion DATs load around the race base, not one. Identified binary (game 30261102_0,
    // docs/charts/combat-hip-cloth.md): the idle body file is base + 1 + byte 5 of the sub `info`, and
    // the idle hip cloth file is base + 3 (waist type 1) or base + 4 (waist type 2). Upper body here is
    // `base + is_shield + 1` — a shield swaps in a variant with its own joint count. Waist/skirt is
    // `base + max(waist_type, 1) + 2`, which drives the hip-hung cloth joints; without it they hold bind
    // pose through every idle, walk, run, strafe and death.
    //
    // Both selectors come from equipment CIBs and neither is a fixed offset: the
    // sub slot supplies is_shield and the body slot waist_type. Loading a fixed `+3` instead would give
    // every robed mage trouser motion, and because `dedup_clips` is first-writer-wins, loading both
    // candidates would silently keep whichever came first rather than the
    // authored one.
    let cib_byte = |file_id: Option<u32>, pick: fn(&ffxi_dat::cib::Cib) -> u8| {
        file_id
            .and_then(|f| read_dat(root, f))
            .map(ResourceDir::from_bytes)
            .and_then(|d| d.merged_cib())
            .map(|c| pick(&c))
            .unwrap_or(0)
    };
    let is_shield = cib_byte(sub_weapon, |c| c.is_shield);
    let body_waist = cib_byte(body, |c| c.body_armour_waist);
    // The byte is signed, so an unset one is below the minimum.
    let waist_type = if (body_waist as i8) < 1 {
        WAIST_TYPE_MIN
    } else {
        body_waist
    };

    let mut motion_dirs = Vec::new();
    for offset in [
        u32::from(is_shield) + UPPER_BODY_MOTION_OFFSET,
        u32::from(waist_type) + WAIST_MOTION_OFFSET,
    ] {
        if let Some(bytes) = read_dat(root, skel_file_id + offset) {
            motion_dirs.push(ResourceDir::from_bytes(bytes.clone()));
            anim_dirs.push(ResourceDir::from_bytes(bytes));
        }
    }

    let mount_dismount = mounted
        .then(|| push_mount_clips(root, dll.as_deref(), race, body_waist, &mut anim_dirs))
        .flatten();

    push_chair_clips(root, dll.as_deref(), race, body_waist, &mut anim_dirs);

    push_fishing_clips(
        root,
        dll.as_deref(),
        race,
        ranged_model,
        body_waist,
        &mut anim_dirs,
    );

    let resolved_default;
    let equipment = if equipment.is_empty() {
        resolved_default = dll
            .as_deref()
            .map(|dll| default_pc_equipment(dll, race))
            .unwrap_or_default();
        resolved_default.as_slice()
    } else {
        equipment
    };

    let mut weapon_mesh_slots = WeaponMeshSlots::default();
    let idle = load_equipment_meshes(
        root,
        race,
        equipment,
        &mut skel_meshes,
        &mut textures,
        &mut anim_dirs,
        &mut weapon_mesh_slots,
    );

    let weapon_cib = |file: Option<u32>| {
        file.and_then(|f| read_dat(root, f))
            .map(ResourceDir::from_bytes)
            .and_then(|d| d.merged_cib())
    };
    let main_weapon_cib = weapon_cib(main_weapon);
    let sub_weapon_cib = weapon_cib(sub_weapon);
    let weapon_anim_type = main_weapon_cib.map(|c| c.motion_index).unwrap_or(0);
    // The sub weapon's own animation byte picks its off-hand block (Info +0x03 to actor +0x88A only on a dual
    // wielder, `FFXiMain.dll retail-2026-09` RVA 0xD0CB7..0xD0CCB).
    let sub_weapon_anim_type = sub_weapon_cib.map(|c| c.motion_index);
    let dual_wield = pc_dual_wields(root, dll.as_deref(), race, sub_model, sub_weapon_anim_type);
    let weapon_handles =
        weapon_handle_overrides(&skeleton, main_weapon_cib.as_ref(), sub_weapon_cib.as_ref());
    let engage_routines =
        EngageRoutines::for_weapons(main_weapon_cib.as_ref(), sub_weapon_cib.as_ref());
    let weapon_effects = {
        use crate::weapon_routines::{hand_routines, WeaponEffects, WeaponHand};
        let hand = |file: Option<u32>, hand| {
            file.and_then(|f| read_dat(root, f))
                .and_then(|bytes| hand_routines(&bytes, hand))
        };
        WeaponEffects {
            main: hand(main_weapon, WeaponHand::Main),
            sub: hand(sub_weapon, WeaponHand::Sub),
            idle,
        }
    };
    // Identified binary: the files for the weapons in hand (`0x100D16C0`, `0x100D1970`,
    // docs/charts/combat-hip-cloth.md), then the race-wide block kuluu keeps behind them.
    let mut battle_dirs = Vec::new();
    let mut weapon_dir_count = 0;
    let mut waist_battle_clips = Vec::new();
    if let Some(base) = combat_stance::motion_dat_for_race(dll.as_deref(), race) {
        // The weapon pairing's blocks join the body's motion pool: `battle base + main-hand byte`, or with a weapon in
        // each hand the dual-wield main-hand block plus the off-hand block (`FFXiMain.dll retail-2026-09` RVA 0xD1970).
        // The off-hand block authors new members of the main block's families (its stance and swings for the left
        // side) and the off hand's own draw and sheathe routines, which the main block's routines start through
        // hand-routine stages.
        let blocks = combat_stance::BattleMotionBlocks::resolve(
            dll.as_deref(),
            race,
            weapon_anim_type,
            sub_weapon_anim_type,
            dual_wield,
            body_waist,
        );
        waist_battle_clips = blocks
            .map(|blocks| waist_slot_clips(root, blocks))
            .unwrap_or_default();
        if let Some(file) = combat_stance::BattleMotionBlocks::weapon_main_file(
            blocks,
            dual_wield,
            base,
            weapon_anim_type,
        ) {
            if let Some(dir) = read_dat(root, file)
                .map(ResourceDir::from_bytes)
                .filter(|d| {
                    d.collect_animations()
                        .iter()
                        .any(|a| a.id.as_str().starts_with("btl"))
                })
            {
                battle_dirs.push(dir);
            }
        }
        if let Some(dir) = blocks
            .and_then(|blocks| blocks.off_hand)
            .and_then(|file| read_dat(root, file))
            .map(ResourceDir::from_bytes)
        {
            battle_dirs.push(dir);
        }
        weapon_dir_count = battle_dirs.len();

        if let Some(dir) = read_dat(root, base).map(ResourceDir::from_bytes) {
            battle_dirs.push(dir);
        }
    }
    if battle_dirs.is_empty() {
        warn!("load_pc race={race}: no battle dir resolved — stance/swings unavailable");
    }

    if skel_meshes.is_empty() {
        return Err(format!(
            "no skeleton meshes for race {race} equipment {equipment:?}"
        ));
    }

    let (animations, battle_clips, routines, rejected_clips, rejected_routines) =
        derive_animation_sets(&anim_dirs, &battle_dirs);
    let (battle_clips, routines) = if weapon_dir_count == 0 {
        (battle_clips, routines)
    } else {
        let (weapon_dirs, race_dirs) = battle_dirs.split_at(weapon_dir_count);
        (
            drop_borrowed_family_members(battle_clips, weapon_dirs),
            drop_borrowed_family_routines(routines, weapon_dirs, race_dirs),
        )
    };
    let battle_clips = if waist_battle_clips.is_empty() {
        battle_clips
    } else {
        let mut clips = battle_clips.as_ref().clone();
        for clip in waist_battle_clips {
            if !clips.iter().any(|known| known.id == clip.id) {
                clips.push(clip);
            }
        }
        Arc::new(clips)
    };
    Ok(LoadedActor {
        skeleton: Arc::new(skeleton),
        skel_meshes,

        textures,
        animations,
        battle_clips,
        routines,
        action_assets: Arc::new(collect_sound_assets(&[&anim_dirs, &battle_dirs])),
        rejected_clips,
        rejected_routines,
        model_dat: model_dat_label(root, skel_file_id),
        chocobo_race: None,
        mount_seats: None,
        cib: race_cib,
        body_waist: Some(body_waist),
        fixed_light: None,
        outline: None,
        blur_chunk: false,
        weapon_handles,
        engage_routines,
        weapon_effects,
        ranged_info: None,
        weapon_mesh_slots: {
            weapon_mesh_slots.assign([main_weapon, sub_weapon, None]);
            weapon_mesh_slots
        },
        swing_order: swing_dat_order(&battle_dirs),
        mount_dismount,
        server_search: ServerSearch::new(
            &ResourceDir::from_bytes(skel_bytes),
            &motion_dirs.iter().collect::<Vec<_>>(),
            &battle_dirs,
            false,
        ),
        plate_reference: ffxi_dat::scheduler::DEFAULT_PLATE_REFERENCE,
        collision_spheres: Vec::new(),
    })
}

/// Loads the selected motion family while retaining the model's standard action resources.
#[allow(clippy::too_many_arguments)]
pub fn load_pc_with_motion_family(
    root: &DatRoot,
    race: u8,
    mounted: bool,
    equipment: &[u32],
    body: Option<u32>,
    main_weapon: Option<u32>,
    sub_weapon: Option<u32>,
    sub_model: Option<u16>,
    ranged_model: Option<u16>,
    npc_motion: bool,
) -> Result<LoadedActor, String> {
    let mut loaded = load_pc_with_sub_model(
        root,
        race,
        mounted,
        equipment,
        body,
        main_weapon,
        sub_weapon,
        sub_model,
        ranged_model,
    )?;
    if !npc_motion || mounted || !(1..=8).contains(&race) {
        return Ok(loaded);
    }
    let waist = body
        .and_then(|file| read_dat(root, file))
        .map(ResourceDir::from_bytes)
        .and_then(|dir| dir.merged_cib())
        .map_or(1, |info| (info.body_armour_waist as i8).max(1));
    let index = u32::from(race - 1);
    let mut dirs = Vec::new();
    for file in [
        32616 + index,
        if waist == 1 {
            32648 + index
        } else {
            32680 + index
        },
    ] {
        let bytes = read_dat(root, file).ok_or_else(|| format!("missing NPC motion DAT {file}"))?;
        dirs.push(ResourceDir::from_bytes(bytes));
    }
    let mut motions = dedup_clips(dirs.iter());
    let overrides: std::collections::HashSet<_> = motions.iter().map(|clip| clip.id).collect();
    let pc_only = &loaded.server_search.pc_motion_clips;
    motions.extend(
        loaded
            .animations
            .iter()
            .filter(|clip| !overrides.contains(&clip.id) && !pc_only.contains(&clip.id))
            .cloned(),
    );
    loaded.animations = Arc::new(motions);
    let dll = main_dll_for_root(root.root());
    if let Some(skeleton) = skeleton_file_id_for_race(dll.as_deref(), race)
        .and_then(|file| read_dat(root, file))
        .map(ResourceDir::from_bytes)
    {
        loaded.server_search = loaded.server_search.with_npc_motion(&skeleton, &dirs);
    }
    Ok(loaded)
}

struct BuiltGroup {
    mesh: Mesh,
    texture_name: String,
    // D3M children carry no RenderProperties record and use neutral modulation.
    tint: Vec4,
    texture_alpha_test: bool,
    reflection: BlockReflection,
    light_multiplier: f32,

    joint_aabbs: Arc<[JointLocalAabb]>,
    /// The model slot whose prop this mesh draws ([`crate::model_slot_visibility`]).
    model_slot: Option<u8>,
    cloth: Option<Arc<crate::actor_cloth::ClothTemplate>>,
}

/// A block with a custom selector and an actor `evev` texture, or any non-zero spec_enabled,
/// adds a reflection.
fn block_reflection(
    properties: &ffxi_dat::skel_mesh::RenderProperties,
    actor_has_evev: bool,
) -> BlockReflection {
    BlockReflection::select(
        properties.flag2 != 0 || properties.flag3 != 0,
        actor_has_evev,
        properties.specular_highlight_enabled,
        properties.specular_highlight_power,
    )
}

fn clamp_joint(idx: u16, joint_count: usize) -> u32 {
    let i = idx as usize;
    if i < joint_count {
        i as u32
    } else {
        0
    }
}

// Influences below JOINT_WEIGHT_EPS are skipped (the weight-pre-scaled p0/p1
// cannot be divided by ~0); a skipped term shifts the skinned position by at
// most EPS * the actor's extent, which ACTOR_AABB_MARGIN absorbs.
const JOINT_WEIGHT_EPS: f32 = 1e-4;
const ACTOR_AABB_MARGIN: f32 = 0.05;

#[derive(Clone, Copy, Debug)]
pub(crate) struct JointLocalAabb {
    joint: u32,
    min: Vec3,
    max: Vec3,
}

#[derive(Default)]
struct JointBoundsAccum(HashMap<u32, (Vec3, Vec3)>);

impl JointBoundsAccum {
    fn add(&mut self, joint: u32, p: Vec3) {
        let e = self
            .0
            .entry(joint)
            .or_insert((Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)));
        e.0 = e.0.min(p);
        e.1 = e.1.max(p);
    }

    fn finish(self) -> Arc<[JointLocalAabb]> {
        let mut boxes: Vec<JointLocalAabb> = self
            .0
            .into_iter()
            .map(|(joint, (min, max))| JointLocalAabb { joint, min, max })
            .collect();
        boxes.sort_by_key(|b| b.joint);
        boxes.into()
    }
}

// Re-expresses bevy_mesh-0.19.0/src/skinning.rs:120-171 (SkinnedMeshBounds::
// from_mesh) for the FFXI dual-influence stream: p0/p1 are joint-local
// positions pre-scaled by their weight (skinned_ffxi.wesl header), so the
// weight divides back out to recover the unweighted point each joint box must
// bound. The skinned position is a convex combination of the two
// joint-transformed points, so the union of transformed boxes bounds every pose.
fn skel_joint_bounds(buffer: &MeshBuffer, joint_count: usize) -> Arc<[JointLocalAabb]> {
    let mut accum = JointBoundsAccum::default();
    for v in &buffer.vertices {
        let w0 = v.joint0_weight;
        let w1 = 1.0 - w0;
        if w0 > JOINT_WEIGHT_EPS {
            accum.add(
                clamp_joint(v.joint_index0, joint_count),
                Vec3::from(v.p0) / w0,
            );
        }
        if w1 > JOINT_WEIGHT_EPS {
            accum.add(
                clamp_joint(v.joint_index1, joint_count),
                Vec3::from(v.p1) / w1,
            );
        }
    }
    accum.finish()
}

fn entity_aabb_from_joints(
    joints: &FfxiJointMatrices,
    joint_aabbs: &[JointLocalAabb],
) -> Option<Aabb> {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let mut any = false;
    for b in joint_aabbs {
        let Some(m) = joints.matrices.get(b.joint as usize) else {
            continue;
        };
        let center = m.transform_point3((b.min + b.max) * 0.5);
        let half = (b.max - b.min) * 0.5;
        let extent = m.x_axis.truncate().abs() * half.x
            + m.y_axis.truncate().abs() * half.y
            + m.z_axis.truncate().abs() * half.z;
        lo = lo.min(center - extent);
        hi = hi.max(center + extent);
        any = true;
    }
    let margin = Vec3::splat(ACTOR_AABB_MARGIN);
    any.then(|| Aabb::from_min_max(lo - margin, hi + margin))
}

// research/XIClient Rendering/Direct3D8Manager.cpp Direct3D8Manager::InitializeRenderStateBlocks — the skeletal vertex colour reaches
// fixed-function T&L as D3DMCS_COLOR1 exactly as the zone MMB one does, so it takes the same
// D3DCOLOR byte/255 scale (pinned against `mmb::VERTEX_COLOR_DIVISOR` below:
// `ffxi_zone_material::AMBIENT_FLOOR` is chosen for both paths at once and only holds while
// terrain and actors decode alike). Unlike MMB there is no MODULATE4X alpha op on this path, so
// alpha takes the plain divisor rather than MMB's half-scale one.
const ACTOR_VERTEX_COLOR_DIVISOR: f32 = u8::MAX as f32;
const ACTOR_VERTEX_ALPHA_DIVISOR: f32 = ACTOR_VERTEX_COLOR_DIVISOR;

fn build_mesh(buffer: &MeshBuffer, joint_count: usize) -> Mesh {
    let n = buffer.vertices.len();

    let mut position0 = Vec::with_capacity(n);
    let mut position1 = Vec::with_capacity(n);
    let mut normal0 = Vec::with_capacity(n);
    let mut normal1 = Vec::with_capacity(n);
    let mut uvs = Vec::with_capacity(n);
    let mut weight = Vec::with_capacity(n);
    let mut joint0 = Vec::with_capacity(n);
    let mut joint1 = Vec::with_capacity(n);
    let mut color = Vec::with_capacity(n);

    for v in &buffer.vertices {
        position0.push(v.p0);
        position1.push(v.p1);
        normal0.push(v.n0);
        normal1.push(v.n1);
        uvs.push([v.u, v.v]);

        weight.push(v.joint0_weight);
        joint0.push(clamp_joint(v.joint_index0, joint_count));
        joint1.push(clamp_joint(v.joint_index1, joint_count));
        color.push([
            v.color[0] as f32 / ACTOR_VERTEX_COLOR_DIVISOR,
            v.color[1] as f32 / ACTOR_VERTEX_COLOR_DIVISOR,
            v.color[2] as f32 / ACTOR_VERTEX_COLOR_DIVISOR,
            v.color[3] as f32 / ACTOR_VERTEX_ALPHA_DIVISOR,
        ]);
    }

    let topology = match buffer.mesh_type {
        MeshType::Strip => PrimitiveTopology::TriangleStrip,
        MeshType::Mesh => PrimitiveTopology::TriangleList,
    };

    let mut mesh = Mesh::new(topology, RenderAssetUsages::default());
    mesh.insert_attribute(ATTR_POSITION0, position0);
    mesh.insert_attribute(ATTR_POSITION1, position1);
    mesh.insert_attribute(ATTR_NORMAL0, normal0);
    mesh.insert_attribute(ATTR_NORMAL1, normal1);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(ATTR_JOINT_WEIGHT, weight);
    mesh.insert_attribute(ATTR_JOINT0, VertexAttributeValues::Uint32(joint0));
    mesh.insert_attribute(ATTR_JOINT1, VertexAttributeValues::Uint32(joint1));
    mesh.insert_attribute(ATTR_COLOR, color);
    mesh.insert_indices(Indices::U32((0..n as u32).collect()));
    mesh
}

struct TextureKey {
    name_space: String,
    local_name: String,
}

impl TextureKey {
    fn from_full(name: &str) -> Self {
        let trim = |s: &str| s.trim_end_matches(['\0', ' ']).to_string();
        if name.len() >= 16 {
            TextureKey {
                name_space: trim(&name[0..8]),
                local_name: trim(&name[8..16]),
            }
        } else {
            TextureKey {
                name_space: String::new(),
                local_name: trim(name),
            }
        }
    }

    fn full_key(&self) -> String {
        format!("{}/{}", self.name_space, self.local_name)
    }
}

fn is_blank_texture(name: &str) -> bool {
    name.trim_matches(['\0', ' ']).is_empty()
}

/// The actor's base motion slot as the reference keeps it. The reference draws a model's body
/// only while that slot holds a motion. A request whose clip the model lacks leaves the slot as
/// it was, so a body that has played any clip stays drawn. A mob that spawns engaged and ships no
/// `btl?` clip never fills the slot, and only its effects show
/// (docs/monster-motionless-body-observations-20261220.json). A live model change builds a new,
/// empty slot, even on an engaged mob whose old body was drawn
/// (docs/motionless-body-model-change-observations-20261221.json).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum MotionSlot {
    /// No selection has run yet.
    #[default]
    Unrequested,
    /// Every selection so far named a clip the model lacks.
    Empty,
    /// A selection has resolved to a clip.
    Filled,
}

impl MotionSlot {
    /// The slot after one selection that did or did not resolve to a clip.
    pub(crate) fn after_selection(self, resolved: bool) -> Self {
        match (self, resolved) {
            (_, true) | (Self::Filled, false) => Self::Filled,
            _ => Self::Empty,
        }
    }
}

/// A clip name as a motion tag, without the wildcard slot and padding.
fn motion_tag(id: &DatId) -> String {
    id.as_str().trim_end_matches(['?', ' ', '\0']).to_string()
}

#[derive(Component)]
pub struct FfxiRenderActor {
    pub skeleton: Arc<Skeleton>,

    animations: Arc<Vec<SkeletonAnimation>>,

    battle_clips: Arc<Vec<SkeletonAnimation>>,

    routines: Arc<HashMap<DatId, Scheduler>>,
    server_search: ServerSearch,
    swing_order: Arc<[DatId]>,
    mount_dismount: Option<Arc<Scheduler>>,
    action_assets: Arc<kuluu_render_gfx::action_assets::ActionAssets>,
    rejected_clips: Vec<DatId>,
    rejected_routines: Vec<ffxi_dat::resource_dir::RejectedRoutine>,
    model_dat: String,
    chocobo_race: Option<u8>,

    /// How each race sits on this model, when it is a mount.
    mount_seats: Option<ffxi_dat::cib::MountSeats>,

    /// The name rise of a rider that a mount other than a chocobo holds at its seat.
    seat_name_rise: Option<f32>,

    /// The factor on the clip rate of a ridden mount ([`crate::mount_scale::ridden_clip_rate`]);
    /// 1 for every other actor.
    mount_clip_rate: f32,
    coordinator: SkeletonAnimationCoordinator,
    motion_roles_started: bool,
    motion_admission: Result<MotionAdmission, MotionAdmissionError>,
    prepared_motion: Option<crate::actor_motion::PreparedActorMotion>,
    prepared_publication: Option<crate::actor_motion::MotionPublication>,
    prepared_error: Option<crate::actor_motion::PreparedMotionError>,
    /// Set when the baseline producer cannot admit this model's motion resources. The actor then
    /// keeps its last pose: legacy composition never stands in for the selected producer.
    baseline_rejection: Option<MotionAdmissionError>,
    /// The producer the app selected, applied before each pose pass.
    motion_producer: crate::actor_pose::MotionProducer,
    baseline_motion: baseline_motion::BaselineMotion,
    skin_slot: u32,
    instance_slots: Vec<u32>,
    /// Config Animation Frame Rate schedule: whether this frame's pose is published.
    pub pose_schedule: crate::pose_update_gate::ActorPoseSchedule,

    pub inputs: ActorAnimInputs,

    presentation_playback: Option<f32>,

    pub world_id: u32,

    pub facing_dir: f32,

    pub scale: f32,

    /// The floor under the root and the eased alignment to it ([`root_transform`]).
    ground: GroundFollow,

    event_rotation: Quat,

    /// The model's Cib Info movement byte (Unset when the DAT carries no CIB). Gates whether
    /// the wire AnimationSpeed stride scale applies to locomotion clip playback.
    movement_type: MovementType,

    /// The model's Cib Info waist byte (0 when the DAT carries no CIB): which of a Tpc motion
    /// package's two tag-2 containers the renderer loads.
    body_armour_waist: u8,

    /// The footstep material and size bytes of the primary model DAT's Cib Info. An equipped
    /// look names its feet slot model's Info instead.
    primary_footstep: Option<(u8, u8)>,

    /// The model's Cib Info carries waist byte 0. The reference then drops the waist role of every
    /// named motion; an absent or unset (0xFF) byte leaves the role open.
    waist_role_closed: bool,

    current_clip: Option<(DatId, bool)>,

    /// The base motion slot since the model loaded. The body is drawn only once a selection has
    /// resolved to a clip ([`MotionSlot`]).
    pub(crate) motion_slot: MotionSlot,

    /// Counts the locomotion (idle, walk, run) motion starts. The weapon slot restore reads it
    /// ([`crate::model_slot_visibility`]).
    pub(crate) locomotion_starts: u32,

    /// The registered clip per slot, `(id, battle set)`: when the selection key changes, only
    /// slots whose clip actually changed re-register; an unchanged slot keeps its frame, the
    /// same-clip re-request no-op of research/xim SkeletonAnimator.kt setNextAnimation.
    registered_slots: [Option<(DatId, bool)>; 8],

    /// Idle-family requests the coordinator declined (its handover gate is per-animator), so they can
    /// be re-issued until one lands. Without this a declined request stays recorded in
    /// `registered_slots` and is never asked again.
    pending_idle_registrations: [Option<(DatId, bool)>; 8],

    rest_phase: RestPlayback,

    /// The passes a held sit-down or stand-up still waits for its emote motion to start
    /// ([`Self::follow_emote_motion`]).
    emote_before_sit_change: Option<u8>,

    /// The next Motion stage is an emote's.
    emote_motion_due: bool,

    death_phase: actor_state::DeathPhase,

    /// The idle a dead actor holds ([`actor_state::corpse_idle`]). The `dead` routine's final
    /// Motion stage sets it, and any later routine motion clears it. On a model with no `dead`
    /// routine, the pose pass writes the living idle here on every living frame, so a death
    /// keeps the last one.
    corpse_hold: Option<DatId>,

    /// The held Motion stage with no loop limit came from an event cue's routine. Only such a
    /// hold ends at an event boundary ([`Self::release_unlimited_motion`]).
    event_hold: bool,
    /// Set while the action is a Motion stage an event cue started.
    event_motion: Option<EventMotion>,
    /// An event routine asked the actor to keep the last frame of its one-shot motions
    /// ([`Self::keep_event_motion_ends`]).
    keeps_motion_ends: bool,
    /// The actor drives the event camera ([`Self::set_drives_event_camera`]).
    drives_camera: bool,
    /// The blend, in routine units, that a stage 0x28 asks the next idle selection of the
    /// prepared queue to use ([`Self::transition_to_idle`]).
    idle_blend: Option<f32>,

    /// The `dead` routine's final Motion stage has played on a living actor, so the actor keeps
    /// [`Self::corpse_hold`] as a dead one does. Cleared with the hold.
    routine_corpse: bool,

    /// A living frame has posed this actor. An actor built while its status is dead never sets it,
    /// so it has no alive-to-dead transition and no `dead` routine.
    seen_alive: bool,

    /// The actor was built dead and its family has no corpse clip, so it has no motion layer
    /// and draws no body. Its nameplate stays.
    bodiless_corpse: bool,

    /// The actor is not a PC, so its stance can close the waist role of a routine's Motion stage
    /// (see [`baseline_motion::waist_gated_selection`]). Set by the routine dispatcher.
    routine_stance_gates_waist: bool,

    /// The server reports the actor dead but an action still plays, so the local death waits for
    /// the action to end (see [`actor_death_deferred`]). Set by the pose pass before selection.
    death_deferred: bool,

    /// The clip slot of the action that ended while the death was deferred, kept until the
    /// actor reads dead ([`step_selection_state`]).
    deferred_action_slot: Option<usize>,

    /// The ended action keeps its last frame on a dead actor whose model has no corpse clip, so
    /// it no longer defers the death.
    death_holds_action: bool,

    /// Whether the `dead` routine reaches a SpellEffect stage in each displayed mode, filled when
    /// first asked ([`crate::routine_timeline::routine_plays_spell_effect`]).
    dead_effect_by_mode: [Option<bool>; 4],

    /// Whether the `dead` routine reaches a Motion stage in each displayed mode, filled when
    /// first asked ([`crate::routine_timeline::routine_plays_motion`]).
    dead_motion_by_mode: [Option<bool>; 4],

    engage: EngageMachine,
    /// Which of the running draw's or sheathe's motions the pose has used up.
    engage_overlay_progress: motion_selection::EngageOverlayProgress,
    /// A turn toward the target that a draw interrupts.
    turn_into_draw: TurnIntoDraw,
    /// The heading is far enough off this frame for the turn routine to play. The prediction writes it before the
    /// pose pass takes it ([`Self::set_turn_due`]).
    turn_due: bool,
    /// Whether a snapshot's engage state has reached this actor ([`settle_first_engage`]).
    engage_observed: bool,

    /// The applied status of a seen actor
    /// ([`crate::self_battle_status::ActorStatusGate`]).
    observed_battle: crate::self_battle_status::ActorStatusGate,
    /// The model battle routine that this frame's change of the applied status owes, and whether
    /// the change is a death ([`applied_battle_routine`]).
    battle_routine_due: Option<([u8; 4], bool)>,

    knockback: Option<KnockbackPlayback>,

    action: Option<ActionPlayback>,
    /// The locomotion pick last seen that the model can play. A turn routine's clip ends when
    /// the next one differs.
    base_pick: Option<DatId>,
    base_replay: base_replay::BaseReplay,
    event_idle: Option<DatId>,
    /// The event end gave an event motion back and no pose pass has picked the gait clip since.
    event_hand_back: bool,
    action_clips: Vec<SkeletonAnimation>,

    head_look: HeadLook,
    /// The point an event talk or look state aims the head at (`crate::event_head_look`).
    event_head_look: EventHeadLook,

    /// Locked on and moving this frame (self only): the walker aimed the body at the target, so a side step's
    /// look-at turns each record from the bone it carries ([`Correction::Held`]).
    pub locked_on: bool,

    /// The final say over this actor's bones each pose pass ([`crate::skeleton_authority`]).
    skeleton_authority: SkeletonAuthority,

    /// What the motion-name chooser read last frame, and the straight frames a side-step flip still owes
    /// ([`actor_state::SideStepFlipLatch`]).
    side_step_latch: actor_state::SideStepFlipLatch,

    /// The entity's wire animation byte this frame. Identified binary: `FFXiMain.dll retail-2026-09` reads it
    /// for both look-at gates and for the bend's record count (crate::look_at_gates).
    wire_animation: u8,

    /// The countdown to this actor's next blink ([`eye_blink`]).
    blink: BlinkTimer,
    /// Which of the actor's two idle names it plays now ([`idle_pick`]).
    idle_pick: IdlePick,
    mouth: MouthTalk,
    /// The motion tag the mouth clip is looked up by.
    mouth_tag: [u8; 4],

    /// The motion-id families this actor's routines have switched it to (`StageKind::AnimationMode`;
    /// research/xim EffectRoutineInstance.kt handleAdjustAnimationModeRoutine keeps these per model, and
    /// `Actor.kt getAnimationModeVariant` resolves every later lookup as `<variant><family>?` with the
    /// unmarked id kept as fallback). Weapon anchors are only keyed by their family's clips, so this is
    /// what puts a drawn weapon on its authored motion group.
    anim_modes: ActorAnimModes,

    /// This actor's live `0x89` LockLookAt tasks, ticked against the routine clocks each frame.
    look_at_tasks: Vec<LookAtLockTask>,

    /// Retail's per-actor visibility/status WORD (`FFXiMain.dll retail-2026-09`: zeroed in the actor
    /// constructor at RVA 0x81C3A; a whole-word test gates the look-point lowering at RVA 0xD5C7A).
    /// The bits come from systems kuluu does not run — staggered visibility/occlusion (setters at
    /// RVA 0xCC6AE, RVA 0xCD032, RVA 0xCBDBC; cleared by the draw-list sweep at RVA 0x82D5E),
    /// class-swap re-init (RVA 0xC5D60) and event state machines — so an actor holds retail's
    /// constructor default of zero unless a kuluu system that models one of those lands.
    look_at_visibility_word: u16,

    pub last_clip: Option<DatId>,
    pub last_frame: f32,

    world_pose: Vec<Mat4>,
    pose_work: PoseScratch,
    pose_policy: PosePolicy,

    /// This frame's record per joint, rebuilt from the live layers each tick: a joint no active clip
    /// keys holds nothing and composes from its own bind data (research/xim
    /// resource/SkeletonInstance.kt updateCurrentJointTransform). Kept on the actor only so the record
    /// buffer is not reallocated per frame.
    pose_scratch: BonePoseScratch,

    /// This actor's equipped weapons' re-parents; empty unless the model loaded with a weapon naming a handle. Each
    /// applies while its hand holds the weapon ([`weapon_handle_overrides`], [`WeaponHolds`]).
    weapon_handles: Vec<WeaponHandle>,

    /// Which hands hold their weapon this frame, and what the running draw or sheathe still owes them.
    weapon_holds: WeaponHolds,

    /// The draw and sheathe this actor plays ([`EngageRoutines`]).
    engage_routines: EngageRoutines,

    weapon_effects: crate::weapon_routines::WeaponEffects,

    /// The Info range byte ([`LoadedActor::ranged_info`]).
    ranged_info: Option<u8>,

    point_light_selection: Option<ActorPointLightSelection>,

    area_light: area_light::EasedAreaLight,
    last_ground: area_light::LastGround,

    /// Toward the point light that beats the area's directional light, for the ground shadow.
    shadow_point_light: Option<Vec3>,
    shadow_lamp: Option<usize>,

    /// The model's fixed-ambient rule ([`LoadedActor::fixed_light`]), applied by
    /// [`update_ffxi_render_actor_lighting`] and [`update_ffxi_actor_point_lights`].
    fixed_light: Option<FixedLight>,

    /// The model's outline list ([`LoadedActor::outline`]).
    outline: Option<Arc<ModelOutline>>,
}

/// The floor alignment of one actor root ([`ffxi_actor::ground_tilt`]), in the reference's guest
/// axes.
#[derive(Debug, Clone, Copy, Default)]
struct GroundFollow {
    /// None while the actor is held or has no floor sample; it then stands upright.
    floor_normal: Option<Vec3>,
    /// The heading of the untilted root.
    yaw: f32,
    tilt: GroundTilt,
}

/// The root both pose composers apply: the heading, the floor alignment under it, and the model
/// scale.
fn root_transform(actor: &mut FfxiRenderActor, elapsed_frames: f32) -> RootTransform {
    let aligns = actor.aligns_to_ground();
    let tilt = match actor.ground.floor_normal.filter(|_| aligns) {
        Some(floor_normal) => actor.ground.tilt.advance(GroundTiltInput {
            floor_normal,
            yaw: actor.ground.yaw,
            scale: actor.scale,
            ratio: ground_tilt::status_box(&actor.skeleton.bounding_boxes, actor.wire_animation)
                .and_then(ground_tilt::box_ratio),
            dt_seconds: elapsed_frames / FRAME_RATE,
        }),
        None => Quat::IDENTITY,
    };
    RootTransform {
        facing_dir: actor.facing_dir,
        tilt: tilt * actor.event_rotation,
        scale: Vec3::splat(actor.scale),
    }
}

/// A role profile is fixed once any motion or pose execution begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleAdmissionChangeError {
    pub current: AnimationRoleAdmission,
    pub requested: AnimationRoleAdmission,
}

impl FfxiRenderActor {
    /// Toward the point light that lights this actor more than the area's directional light does.
    pub fn shadow_point_light(&self) -> Option<Vec3> {
        self.shadow_point_light
    }

    /// The index in `ActiveSceneLights` of the lamp behind [`Self::shadow_point_light`].
    pub fn shadow_lamp(&self) -> Option<usize> {
        self.shadow_lamp
    }

    /// The main-hand weapon's Info byte 0x03 this model loaded with, None with no main-hand weapon.
    pub fn main_weapon_motion_index(&self) -> Option<u8> {
        self.engage_routines.main_motion_index
    }

    /// The Info range byte ([`LoadedActor::ranged_info`]).
    pub fn ranged_range_byte(&self) -> Option<u8> {
        self.ranged_info
    }

    /// The turn an event's 0xD8 gives the model, under its heading and floor tilt.
    pub fn event_rotation(&self) -> Quat {
        self.event_rotation
    }

    pub fn set_event_rotation(&mut self, rotation: Quat) {
        self.event_rotation = rotation;
    }

    /// Whether the root follows the floor at the actor's current server status.
    pub fn aligns_to_ground(&self) -> bool {
        ground_tilt::aligns_to_ground(self.movement_type, self.wire_animation)
    }

    /// The normal of the floor triangle under the root, in Bevy axes; None stands the actor
    /// upright (a held actor, or no floor found yet). A normal that
    /// [`ground_tilt::accepts_floor_normal`] refuses changes nothing.
    pub fn set_floor_normal(&mut self, normal: Option<Vec3>) {
        if normal.is_none_or(ground_tilt::accepts_floor_normal) {
            self.ground.floor_normal = normal.map(|normal| ffxi_to_bevy_basis().inverse() * normal);
        }
    }

    #[cfg(test)]
    pub(crate) fn floor_normal_for_test(&self) -> Option<Vec3> {
        self.ground.floor_normal
    }

    /// Selects roles before the first pose pass. Late changes preserve all motion state and return an error.
    pub fn configure_role_admission(
        &mut self,
        requested: AnimationRoleAdmission,
    ) -> Result<(), RoleAdmissionChangeError> {
        let current = self.coordinator.role_admission();
        if requested == current {
            return Ok(());
        }
        if self.motion_roles_started
            || self.coordinator.occupied_slots() != 0
            || self.registered_slots.iter().any(Option::is_some)
            || self.pending_idle_registrations.iter().any(Option::is_some)
        {
            return Err(RoleAdmissionChangeError { current, requested });
        }
        self.coordinator = SkeletonAnimationCoordinator::with_role_admission(requested);
        Ok(())
    }

    pub fn role_admission(&self) -> AnimationRoleAdmission {
        self.coordinator.role_admission()
    }

    /// Transfers pose execution to explicit resolved requests and discards legacy motion state.
    /// The caller supplies requests and a shared clock; native clip selection is bypassed while active.
    pub fn enable_prepared_motion(&mut self) -> Result<(), MotionAdmissionError> {
        if self.prepared_motion.is_none() {
            let admission = self.motion_admission.clone()?;
            self.clear_motion_owner();
            self.prepared_motion = Some(crate::actor_motion::PreparedActorMotion::new(admission));
        }
        Ok(())
    }

    pub fn prepared_motions(&self) -> Option<&ffxi_actor::motion_queue::MotionQueue> {
        self.prepared_motion.as_ref().map(|state| &state.queue)
    }

    pub fn prepared_motions_mut(&mut self) -> Option<&mut ffxi_actor::motion_queue::MotionQueue> {
        self.prepared_motion.as_mut().map(|state| &mut state.queue)
    }

    /// Routes only while prepared motion owns this actor; inactive actors receive no queue writes.
    /// Submit before pose preparation. Resource acquisition and policy selection remain caller-owned.
    pub fn request_prepared_motion(
        &mut self,
        request: &ffxi_actor::named_motion::NamedMotionRequest,
        sources: &ffxi_actor::named_motion::NamedMotionSources<'_>,
        policy: ffxi_actor::named_motion::NamedMotionPolicy,
    ) -> Option<ffxi_actor::named_motion::NamedMotionOutcome> {
        let state = self.prepared_motion.as_mut()?;
        Some(ffxi_actor::named_motion::route_named_motion(
            &mut state.queue,
            request,
            sources,
            policy,
        ))
    }

    pub fn set_prepared_motion_clock_allowed(&mut self, allowed: bool) {
        if let Some(state) = self.prepared_motion.as_mut() {
            state.clocks_allowed = allowed;
        }
    }

    pub fn prepared_frame(&self) -> Option<&ffxi_actor::motion_frame::MotionFrame> {
        self.prepared_motion.as_ref().map(|state| &state.frame)
    }

    pub fn prepared_motion_error(&self) -> Option<&crate::actor_motion::PreparedMotionError> {
        self.prepared_error.as_ref()
    }

    /// Returns ownership to native selection; resolved requests and their clip references are released.
    pub fn disable_prepared_motion(&mut self) {
        self.baseline_rejection = None;
        if self.prepared_motion.take().is_some() {
            self.clear_motion_owner();
        }
    }

    /// Applies the app's producer selection before this actor's pose pass. Baseline hands an
    /// unowned actor to the prepared queue once; native selection leaves an explicit owner alone.
    fn apply_motion_producer(&mut self, producer: crate::actor_pose::MotionProducer) {
        self.motion_producer = producer;
        if producer != crate::actor_pose::MotionProducer::Baseline
            || self.prepared_motion.is_some()
            || self.baseline_rejection.is_some()
        {
            return;
        }
        if let Err(error) = self.enable_prepared_motion() {
            tracing::warn!(
                world_id = self.world_id,
                model = %self.model_dat,
                ?error,
                "baseline motion cannot admit this model; its pose stays unchanged"
            );
            self.clear_motion_owner();
            self.baseline_rejection = Some(error);
        }
    }

    pub fn baseline_rejection(&self) -> Option<&MotionAdmissionError> {
        self.baseline_rejection.as_ref()
    }

    fn clear_motion_owner(&mut self) {
        self.presentation_playback = None;
        self.coordinator.clear();
        self.pose_scratch.clear();
        self.skeleton_authority.reset();
        self.current_clip = None;
        self.registered_slots = [None; 8];
        self.pending_idle_registrations = [None; 8];
        self.prepared_publication = None;
        self.prepared_error = None;
        self.baseline_motion = Default::default();
        self.last_clip = None;
        self.last_frame = 0.0;
        self.action = None;
        self.base_pick = None;
        self.action_clips.clear();
        self.event_idle = None;
        self.rest_phase = RestPlayback::Inactive;
        self.emote_before_sit_change = None;
        self.emote_motion_due = false;
        self.death_phase = actor_state::DeathPhase::Unobserved;
        self.corpse_hold = None;
        self.routine_corpse = false;
        self.death_deferred = false;
        self.deferred_action_slot = None;
        self.death_holds_action = false;
        self.engage = EngageMachine::NotEngaged;
        self.turn_into_draw = TurnIntoDraw::default();
        self.turn_due = false;
        self.engage_observed = false;
        self.weapon_holds = WeaponHolds::default();
        self.head_look.reset();
        self.event_head_look.reset();
        self.side_step_latch = actor_state::SideStepFlipLatch::default();
    }

    /// Changes skeletal composition without restarting clip clocks or changing entity transforms.
    /// Carried look and handover records are discarded because they belong to the previous policy.
    pub fn set_pose_policy(&mut self, policy: PosePolicy) {
        if self.pose_policy != policy {
            self.pose_policy = policy;
            self.skeleton_authority.reset();
            self.pose_scratch.clear();
        }
    }

    pub fn pose_policy(&self) -> PosePolicy {
        self.pose_policy
    }

    pub fn skin_slot(&self) -> u32 {
        self.skin_slot
    }

    /// Applies one animation-mode stage fired by this actor's routines: its motion ids resolve against
    /// that variant family from here on.
    pub fn set_animation_mode(&mut self, slot: ffxi_dat::scheduler::AnimModeSlot, variant: u8) {
        self.anim_modes.set(slot, variant);
    }

    /// The families this actor's routines have switched it to.
    pub fn anim_modes(&self) -> ActorAnimModes {
        self.anim_modes
    }

    pub(crate) fn pose_graph_error(&self) -> Option<ffxi_actor::skeleton_instance::PoseGraphError> {
        self.pose_work.last_error()
    }

    pub fn world_pose(&self) -> &[Mat4] {
        &self.world_pose
    }

    /// The posed point of skeleton reference `slot`, in the space [`Self::world_pose`] lives in; None when the
    /// skeleton has no such reference.
    pub fn standard_point(&self, slot: usize) -> Option<Vec3> {
        standard_joint_world_position(&self.world_pose, &self.skeleton, slot)
    }

    /// The clip id the pose pass currently has selected (None before its first run).
    pub fn current_clip_id(&self) -> Option<&DatId> {
        self.current_clip.as_ref().map(|(id, _)| id)
    }

    /// [`actor_state::motion_name_table`] for this actor, as motion tags: the clip name without
    /// its wildcard slot.
    pub fn motion_name_tags(&self) -> [String; 10] {
        actor_state::motion_name_table(&self.inputs).map(|id| motion_tag(&id))
    }

    /// The tag of the motion the pose pass draws: the action clip while one holds the pose, else
    /// the base clip. None before the first pose pass.
    pub fn drawn_motion_tag(&self) -> Option<String> {
        self.active_action_clip()
            .or_else(|| self.current_clip_id())
            .map(motion_tag)
    }

    /// The footstep material and size bytes of the primary model DAT, if it carries an Info.
    pub fn primary_footstep(&self) -> Option<(u8, u8)> {
        self.primary_footstep
    }

    /// Whether this is a chocobo of a mount race config ([`load_mount_race`]), for which no Info
    /// is read.
    pub fn is_chocobo(&self) -> bool {
        self.chocobo_race.is_some()
    }

    /// The Cib Info movement byte this model was loaded with (Unset when the DAT carries no
    /// CIB); gates the wire stride scale on locomotion clip playback.
    pub fn movement_type(&self) -> MovementType {
        self.movement_type
    }

    /// The Cib Info waist byte this model was loaded with: the body slot's for an equipped
    /// look, else the primary DAT's (0 when it carries no CIB). It picks which of a Tpc motion
    /// package's two tag-2 containers, or of a weapon skill's two second files, loads.
    pub fn body_armour_waist(&self) -> u8 {
        self.body_armour_waist
    }

    /// The completion motion's clip while `action` is held - what a routine's Motion stage (or
    /// the flinch consumer) just started. None when no completion motion owns the pose.
    pub fn active_action_clip(&self) -> Option<&DatId> {
        self.action.as_ref().map(|a| &a.clip_id)
    }

    /// Drop the completion motion a cutscene cast started so the pose falls back to idle on the
    /// next frame. A cutscene's cast pose (the gate guard's Signet arm-raise) is owned by the
    /// event, not by combat: when the event ends, the pose must not outlive it. The pose pass
    /// re-selects idle from the cleared `action` on its next run.
    pub fn clear_cutscene_action(&mut self) {
        self.event_idle = None;
        self.action = None;
        self.action_clips.clear();
        self.coordinator.clear();
        self.current_clip = None;
        self.event_hand_back = false;
    }

    /// The event end gives a finished or held event motion back and keeps its layers. The next pose
    /// pass picks the gait clip afresh and blends it over them, in step with the outgoing clip
    /// (docs/charts/movement-actor-first-pose.md#event-end-hand-back).
    pub fn hand_back_event_action(&mut self) {
        self.event_hand_back |= self.action.is_some() || self.event_idle.is_some();
        self.event_idle = None;
        self.action = None;
        self.action_clips.clear();
        self.current_clip = None;
    }

    /// Names the routine that started the action in flight, which is the key a stop cue uses.
    pub fn tag_action_routine(&mut self, routine: [u8; 4]) {
        if let Some(action) = self.action.as_mut() {
            action.routine = Some(routine);
        }
    }

    /// Ends the motion that a routine of `names` started, after something stopped that routine.
    /// The next pose pass hands its layers to the base pick, as after a motion that ran out.
    /// Returns whether a motion was released.
    pub fn release_routine_motion(&mut self, names: &[[u8; 4]]) -> bool {
        let Some(action) = self
            .action
            .as_mut()
            .filter(|a| a.routine.is_some_and(|routine| names.contains(&routine)))
        else {
            return false;
        };
        action.end_now();
        true
    }

    /// 0x5E and 0x6B with a key: `key` names the idle motion until the event ends, and the motion
    /// in flight ends, whichever routine started it
    /// (docs/event36-idle-return-paired-survey-b64a-w134-20261228.json).
    pub fn set_event_idle_motion(&mut self, key: [u8; 4]) {
        let idle = idle_motion_family(key);
        self.event_idle = Some(idle);
        self.event_motion = None;
        let Some(action) = self.action.as_mut() else {
            return;
        };
        // A counted motion of the idle's own name has to be asked for again, or its last frame
        // stays.
        let asks_again = action.clip_id == idle && !action.looping;
        action.end_now();
        if asks_again {
            self.baseline_motion.requested = None;
            self.current_clip = None;
        }
    }

    /// The event end gives the actor back its own idle motion
    /// (FFXiMain.dll retail-2026-09 RVA 0xAE3F0).
    pub fn release_event_idle(&mut self) {
        if self.event_idle.take().is_some() {
            self.event_hand_back = true;
        }
    }

    /// Releases the pose for a stop cue on `key` (`None` stops every routine). The pose of a
    /// routine under another key stays: the camera routines that event 10188 stops on the
    /// player of zone 243 leave the `sha0` kneel.
    pub fn stop_cutscene_action(&mut self, key: Option<[u8; 4]>) {
        let other_routine = key
            .zip(self.action.and_then(|a| a.routine))
            .is_some_and(|(key, routine)| key != routine);
        if !other_routine {
            self.clear_cutscene_action();
        }
    }

    /// A scheduler Motion stage's action is in flight on this model.
    pub fn has_action(&self) -> bool {
        self.action.is_some()
    }

    /// The outline list of the model, when its DAT carries one.
    pub fn outline(&self) -> Option<&ModelOutline> {
        self.outline.as_deref()
    }

    pub fn instance_slots(&self) -> &[u32] {
        &self.instance_slots
    }

    /// The lamps of the last point-light selection, as indices into
    /// [`kuluu_render_gfx::zone_point_lights::ActiveSceneLights`].
    pub fn point_light_candidates(&self) -> &[u32] {
        self.point_light_selection
            .as_ref()
            .map_or(&[], |selection| &selection.indices)
    }

    /// The `lc??` or `ls??` routine an equipment-motion stage (opcode 0x76 or 0x77, selection
    /// `mode`) names for this model's ranged Info byte, `None` when it names nothing.
    pub fn equipment_motion_routine(&self, opcode: u8, mode: u32) -> Option<DatId> {
        crate::ranged_motion::equipment_motion_routine(
            opcode,
            mode,
            crate::ranged_motion::range_byte(self.ranged_info),
        )
    }

    /// The `lc??` or `ls??` routine that this model's `routine` names through its
    /// equipment-motion stage, `None` when it has no such stage or names nothing.
    pub fn equipment_routine_of(&self, routine: DatId) -> Option<DatId> {
        match crate::ranged_motion::resolve_equipment_routine(
            &self.routines,
            routine,
            self.ranged_info,
        ) {
            crate::ranged_motion::EquipmentRoutine::Named(named) => Some(named),
            _ => None,
        }
    }

    // pub (not pub(crate)): the AnimationTest box reads an actor's own routine table to merge it
    // into its lookups.
    pub fn weapon_effects(&self) -> &crate::weapon_routines::WeaponEffects {
        &self.weapon_effects
    }

    /// Whether the model has ever finished a pose pass. The reference sets this once a motion
    /// fills the base slot and never clears it; until then bone-attached points are the feet.
    pub fn pose_evaluated(&self) -> bool {
        self.motion_slot == MotionSlot::Filled
    }

    /// Fill the slot for travel that ended before this body was built, when the model ships a
    /// straight gait clip that the travel would have played.
    pub(crate) fn fill_slot_from_travel(&mut self) {
        let has_gait = self.animations.iter().any(|clip| {
            matches!(clip.id.as_str().get(..3), Some("wlk" | "run")) && is_usable_clip(clip)
        });
        if has_gait {
            self.motion_slot = MotionSlot::Filled;
        }
    }

    /// The actor's server status this frame: its wire animation byte.
    pub fn server_status(&self) -> u8 {
        self.wire_animation
    }

    /// Whether the body is left undrawn because no motion has played on it yet.
    pub fn body_without_motion(&self) -> bool {
        self.motion_slot == MotionSlot::Empty
    }

    /// Whether the weapons are out: from the draw's first frame until the sheathe begins.
    pub fn weapons_drawn(&self) -> bool {
        matches!(
            self.engage,
            EngageMachine::Drawing { .. } | EngageMachine::Engaged
        )
    }

    /// Whether the draw motion has finished and the weapons are out.
    pub fn weapons_fully_drawn(&self) -> bool {
        matches!(self.engage, EngageMachine::Engaged)
    }

    /// Tells the engage machine whether the actor stands and is due a turn toward its heading this frame.
    pub(crate) fn set_turn_due(&mut self, due: bool) {
        self.turn_due = due;
    }

    /// Whether the draw holds the drawn yaw in a frame of `elapsed_frames`: from the frame the draw starts on, which
    /// follows the prediction in the same update, until the draw ends or stops.
    pub(crate) fn draw_holds_yaw(&self, elapsed_frames: f32) -> bool {
        match self.turn_into_draw {
            TurnIntoDraw::Straight => false,
            TurnIntoDraw::Leading { remaining } => {
                TurnIntoDraw::lead_after(remaining, elapsed_frames).is_none()
            }
            TurnIntoDraw::Drawing => matches!(self.engage, EngageMachine::Drawing { .. }),
        }
    }

    /// Whether an engage now would draw a weapon, so a due turn leads into that draw.
    pub(crate) fn would_draw(&self) -> bool {
        self.engage == EngageMachine::NotEngaged
            && engage_window(
                &engage_timeline(
                    self.engage_routines.draw,
                    &self.routines,
                    self.engage_routines,
                ),
                &self.battle_clips,
                &self.animations,
            ) > 0.0
    }

    /// Whether a turn leads into the draw or waits for it to end.
    pub(crate) fn turns_into_draw(&self) -> bool {
        self.turn_into_draw != TurnIntoDraw::Straight
    }

    /// Whether a corpse of this model has no `cor?` clip to hold, so a rebuild at death draws
    /// no body.
    pub fn lacks_corpse_clip(&self) -> bool {
        let mut inputs = self.inputs;
        inputs.dead = true;
        inputs.owner_is_none = true;
        inputs.corpse_hold = None;
        inputs.ships_death_routine = true;
        !actor_state::corpse_idle(&inputs)
            .unwrap_or_default()
            .iter()
            .any(|id| {
                self.animations
                    .iter()
                    .chain(self.battle_clips.iter())
                    .any(|clip| clip.id.parameterized_match(id))
            })
    }

    /// Whether the actor was built dead and has no corpse clip to hold, so no body draws.
    pub fn bodiless_corpse(&self) -> bool {
        self.bodiless_corpse
    }

    pub fn routines(&self) -> &HashMap<DatId, Scheduler> {
        &self.routines
    }

    /// The `coff` of a rider for a mount other than a chocobo. [`Self::routines`] holds the one
    /// for a chocobo.
    pub fn mount_dismount(&self) -> Option<&Scheduler> {
        self.mount_dismount.as_deref()
    }

    pub fn swing_model(&self) -> crate::melee_swing::SwingModel<'_> {
        crate::melee_swing::SwingModel {
            routines: Some(&self.routines),
            dat_order: &self.swing_order,
        }
    }

    /// The routines an s2c 0x038 key searches: the skeleton and motion files, plus the battle files
    /// while the actor is engaged ([`ServerSearch`]).
    pub fn server_routines(&self) -> &HashMap<DatId, Scheduler> {
        let search = &self.server_search;
        let set = if self.weapons_drawn() {
            &search.engaged
        } else {
            &search.idle
        };
        set.as_deref().unwrap_or(&self.routines)
    }

    /// The battle clips a reaction (guard, flinch) resolves against. A kind-1 NPC with a player-race
    /// look has none of them until it engages.
    fn reaction_battle_clips(&self) -> &[SkeletonAnimation] {
        if self.server_search.npc_default_motion && !self.weapons_drawn() {
            &[]
        } else {
            &self.battle_clips
        }
    }

    // The SEP/generator tier a sound stage resolves against when the running routine's own DAT
    // does not hold it: a PC's grunt SEPs ship in the FACE model DAT and the weapon's swing
    // whoosh in the equipped weapon's DAT (research/xim EffectRoutineInstance.kt searchAssociatedDir
    // searchAssociatedDir over `actor.getAllAnimationDirectories()`).
    pub fn action_assets(&self) -> &kuluu_render_gfx::action_assets::ActionAssets {
        &self.action_assets
    }

    /// A shared handle to the actor's own DAT assets, for a model routine that keeps them after
    /// the root changes.
    pub fn action_assets_arc(&self) -> Arc<kuluu_render_gfx::action_assets::ActionAssets> {
        Arc::clone(&self.action_assets)
    }

    /// The draw and sheathe sound stages this actor's engage machine reached since the last call.
    pub fn take_due_engage_sounds(&mut self) -> Vec<ffxi_dat::scheduler::TimedStage> {
        self.weapon_holds.take_due_sounds()
    }

    /// Whether [`Self::take_due_engage_sounds`] has anything to return.
    pub fn has_due_engage_sounds(&self) -> bool {
        !self.weapon_holds.sounds_due.is_empty()
    }

    pub fn cast_posing(&self) -> bool {
        self.action.is_some_and(|a| a.cast_pose)
    }

    /// Ends the local player's cast pose when the player moves. The server's interrupt arrives
    /// later and ends the cast's effects
    /// (docs/cast-effect-interrupt-census-implement-b978-w65-20261223.json `rule`).
    ///
    /// The Casting Time gauge does not own this pose. Its state reaches the renderer after the
    /// cast start does, and the gauge of a short cast ends before the finish.
    fn end_cast_pose_on_move(&mut self) {
        if self.cast_posing() {
            self.action = None;
            self.action_clips.clear();
        }
    }

    /// The weapon is mid draw or mid sheathe: retail holds the player in
    /// place for the transition. Unverified: hold a movement key through a draw and a sheathe
    /// in the reference and read the position.
    pub fn engage_transition_in_progress(&self) -> bool {
        matches!(
            self.engage,
            EngageMachine::Drawing { .. } | EngageMachine::Sheathing { .. }
        )
    }

    /// A draw, a sheathe, kneeling or rising from a kneel is under way. A server emote starts no
    /// motion on its performer then (docs/charts/emote-blocking-states.md).
    pub fn changes_pose(&self) -> bool {
        self.engage_transition_in_progress()
            || matches!(
                self.rest_phase,
                RestPlayback::Starting { kind, .. } | RestPlayback::Stopping { kind, .. }
                    if kind != RestKind::Sit
            )
    }

    /// Sitting down on the ground or standing up from it is under way. A server emote waits for
    /// the change to end (docs/charts/emote-blocking-states.md).
    pub fn sits_down_or_stands_up(&self) -> bool {
        matches!(
            self.rest_phase,
            RestPlayback::Starting {
                kind: RestKind::Sit,
                ..
            } | RestPlayback::Stopping {
                kind: RestKind::Sit,
                ..
            }
        )
    }

    /// Ends the drawn emote motion when the actor is about to sit down or stand up, and counts
    /// down a held change that no emote motion came for. The pass that ends the motion also
    /// clears its `action_id`.
    fn step_emote_motion(&mut self, action_id: &mut Option<DatId>) {
        let sit_wanted = self.inputs.rest == RestKind::Sit;
        let sit_held = matches!(
            self.rest_phase,
            RestPlayback::Starting {
                kind: RestKind::Sit,
                ..
            } | RestPlayback::Looping {
                kind: RestKind::Sit
            }
        );
        let Some(action) = self.action.as_mut().filter(|a| a.ends_on_sit_change) else {
            self.emote_before_sit_change = self
                .emote_before_sit_change
                .and_then(|passes| passes.checked_sub(1));
            return;
        };
        if action.drawn && sit_wanted != sit_held {
            self.action = None;
            self.action_clips.clear();
            *action_id = None;
            self.emote_before_sit_change = None;
        } else {
            action.drawn = true;
        }
    }

    /// The status this actor still holds when `status` is about to sit it down or stand it up.
    /// An emote that arrives with that change is answered in the posture before it.
    pub fn status_before_sit_change(&self, status: u8) -> Option<u8> {
        use ffxi_proto::decode::animation::{NONE, SIT};
        matches!((self.wire_animation, status), (NONE, SIT) | (SIT, NONE))
            .then_some(self.wire_animation)
    }

    /// Marks the next Motion stage as an emote's: a sit-down or stand-up that follows it ends
    /// it. With `change_is_pending`, the change also waits until the motion has been drawn.
    pub fn follow_emote_motion(&mut self, change_is_pending: bool) {
        self.emote_motion_due = true;
        if change_is_pending {
            self.action = None;
            self.action_clips.clear();
            self.emote_before_sit_change = Some(EMOTE_BEFORE_SIT_CHANGE_PASSES);
        }
    }

    /// Starts a knockback on this actor: `shove` moves it, and the knock-down clip holds until the
    /// timer of the shove runs out ([`Self::advance_knockback`]). The status decides whether the
    /// actor moves and whether the clips play. It deliberately consults neither the pose-idle nor
    /// the scheduler lock a flinch checks: a knockback lands over a swing, a cast pose or the
    /// draw. `rear` picks the `bb0?`/`bb1?` clips of a source behind the actor
    /// (docs/flare-lantern-target-clip-specs-implement-8d80-w6-20261223.json).
    pub fn begin_knockback(&mut self, shove: KnockbackShove, rear: bool) {
        if !knockback_shove::status_moves(self.wire_animation) {
            return;
        }
        self.knockback = Some(KnockbackPlayback {
            shove,
            rear,
            stand_up_started: false,
        });
        self.play_knockback_clip(if rear {
            KNOCKBACK_BACK_DOWN
        } else {
            KNOCKBACK_DOWN
        });
    }

    fn play_knockback_clip(&mut self, clip: KnockbackClip) {
        if !knockback_shove::status_plays_clips(self.wire_animation) {
            // No stand-up will replace a held knock-down, and a death waits for it.
            if self
                .action
                .is_some_and(|a| a.clip_id.starts_with("bf0") || a.clip_id.starts_with("bb0"))
            {
                self.action = None;
                self.action_clips.clear();
            }
            return;
        }
        self.begin_natural_motion(
            DatId::from_str(clip.name),
            CompletionMotion {
                local_clips: &[],
                duration_frames: 0.0,
                max_loops: clip.max_loops,
                transition_in: KNOCKBACK_BLEND_IN,
                transition_out: clip.blend_out,

                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        self.hold_unlimited(clip.max_loops == 0, false);
    }

    /// Advances the knockback by `elapsed_frames` routine frames and returns this
    /// step's shove in FFXI wire space. The stand-up clip starts in the step in which the timer of
    /// the shove runs out, while the actor still slides
    /// (docs/charts/effects-stages-and-commands-ignored.md, "Length of a knock-down").
    /// `position` is the actor's live wire position. `None` when no shove runs.
    pub fn advance_knockback(
        &mut self,
        position: Option<Vec3>,
        elapsed_frames: f32,
    ) -> Option<Vec3> {
        let mut kb = self.knockback?;
        let moved = kb.shove.step(position, elapsed_frames);
        let ended = !kb.shove.active();
        if !kb.stand_up_started && (kb.shove.timer_ran_out() || ended) {
            kb.stand_up_started = true;
            self.play_knockback_clip(if kb.rear {
                KNOCKBACK_BACK_STAND_UP
            } else {
                KNOCKBACK_STAND_UP
            });
        }
        self.knockback = (!ended).then_some(kb);
        Some(moved)
    }

    /// The shove is still moving, which is what locks movement: the reference
    /// raises its lock counter at shove start and lowers it at shove end
    /// (docs/knockback-event-door-trigger-map-static-research-20261202.md,
    /// dwfc.7.7).
    pub fn knockback_active(&self) -> bool {
        self.knockback.is_some()
    }

    /// Cross-crate test seam: kuluu's movement-gate tests cannot reach the
    /// private engage field, so they drive it through here (Drawing or Engaged).
    pub fn set_engage_for_test(&mut self, drawing: bool) {
        self.engage = if drawing {
            EngageMachine::Drawing { remaining: 10.0 }
        } else {
            EngageMachine::Engaged
        };
    }

    /// Whether a reaction clip that replaces the whole pose may start: every legacy slot holds a
    /// low-priority clip, or the baseline provider holds an idle selection. A rejected baseline
    /// actor never admits one. A queued reaction does not ask ([`Self::request_reaction`]).
    /// Legacy provenance: research/xim EffectRoutineInterpolatedEffects.kt `currentlyIdle`.
    pub fn is_pose_idle(&self) -> bool {
        if self.baseline_rejection.is_some() {
            return false;
        }
        if self.prepared_motion.is_some() {
            return self.baseline_pose_idle();
        }
        self.coordinator.animations.iter().flatten().all(|a| {
            a.current_animation
                .as_ref()
                .is_some_and(|c| c.loop_params.low_priority)
        })
    }

    /// The flinch clip of the native motion producer, which only the enhanced profile uses:
    /// dfm? for PCs, dfi? otherwise (XIM's `model is PcModel` test), falling back to the other
    /// family when only one ships. None when the model carries neither. The baseline producer
    /// picks by movement and authored side ([`Self::request_reaction`]).
    pub fn flinch_clip(&self, pc: bool) -> Option<DatId> {
        self.reaction_clip(if pc { ["dfm", "dfi"] } else { ["dfi", "dfm"] })
    }

    /// The guard or parry pose a defend-pose stage plays. FFXiMain.dll retail-2026-09 picks `gdm?`/`pym?` for a PC
    /// model and `gdi?`/`pyi?` otherwise (RVA 0xCDEA1..0xCDEB6 and 0xCDF31..0xCDF46). The fallback to the other
    /// family matches [`Self::flinch_clip`]. None when the model carries neither.
    pub fn defend_clip(
        &self,
        motion: ffxi_dat::scheduler::DefendMotion,
        pc: bool,
    ) -> Option<DatId> {
        use ffxi_dat::scheduler::DefendMotion;
        let [pc_family, other] = match motion {
            DefendMotion::Guard => ["gdm", "gdi"],
            DefendMotion::Parry => ["pym", "pyi"],
        };
        let order = if pc {
            [pc_family, other]
        } else {
            [other, pc_family]
        };
        self.reaction_clip(order)
    }

    fn reaction_clip(&self, order: [&str; 2]) -> Option<DatId> {
        let ships = |prefix: &str| {
            self.animations
                .iter()
                .chain(self.reaction_battle_clips().iter())
                .any(|a| a.id.starts_with(prefix))
        };
        order
            .into_iter()
            .find(|prefix| ships(prefix))
            .map(|prefix| DatId::from_str(&format!("{prefix}?")))
    }

    /// Starts a Motion stage of a routine no event cue started. One loop of the clip fits the stage
    /// duration, as in every routine kind
    /// (docs/ranged-attack-motion-observations.json `stage_rate`). A loop count of 0 repeats the
    /// clip without limit in every routine kind; the hold ends when another motion replaces it
    /// (docs/motion-loop-zero-observations-20261221.json).
    pub fn begin_completion_motion(&mut self, clip_id: DatId, motion: CompletionMotion) {
        let unlimited = motion.max_loops == 0;
        self.start_completion_motion(clip_id, motion, MotionTiming::FittedLoop);
        self.hold_unlimited(unlimited, false);
    }

    /// Plays a clip that no Motion stage paces: a knockback or a flinch, whose duration is a hold
    /// or a blend time. The clip keeps its natural length.
    pub fn begin_natural_motion(&mut self, clip_id: DatId, motion: CompletionMotion) {
        self.start_completion_motion(clip_id, motion, MotionTiming::NaturalLength);
    }

    fn hold_unlimited(&mut self, unlimited: bool, from_event: bool) {
        if let Some(action) = self.action.as_mut().filter(|_| unlimited) {
            action.looping = true;
            action.num_loops = None;
            action.remaining = f32::INFINITY;
            self.event_hold = from_event;
        }
    }

    /// Starts a Motion stage of a turn routine (`@tl0`, `@tr0`). The clip holds only while the
    /// base pick stays the same: the next walk, run or stance pick the model can play replaces it
    /// (docs/turn-routine-base-pick-20261221.json). An unchanged pick replaces it too, once the
    /// newest clip of a body role plays out ([`base_replay::BaseReplay`]). One loop of the clip
    /// fits the stage duration: `wlk?` plays at rate 1.5 and `idl?` at 0.467
    /// (docs/base-pick-replay-implement-1462-w91-20261223.json).
    ///
    /// A weapon draw that starts later takes the pose from it, and a stage that starts while the draw runs takes only
    /// slot 0 from the draw
    /// (docs/engage-draw-during-turn-paired-observation-implement-084c-w295-20261225.json).
    pub fn begin_turn_motion(&mut self, clip_id: DatId, motion: CompletionMotion) {
        let unlimited = motion.max_loops == 0;
        self.start_completion_motion(clip_id, motion, MotionTiming::FittedLoop);
        self.hold_unlimited(unlimited, false);
        if let Some(action) = self.action.as_mut() {
            action.yields_to_pick = true;
            action.turn = true;
        }
    }

    /// Starts a Motion stage of a melee swing routine. It plays to its end unless the base pick
    /// changes after the actor's animation lock lapses, which replaces it
    /// (docs/race-standing-swing-release-implement-1462-w65-20261222.json), or a new status brings
    /// its own pose: the sheathe after a killing swing starts before the swing's clip has played out
    /// (docs/kill-swing-sheathe-kneel-implement-2d89-20261229.json).
    pub fn begin_swing_motion(&mut self, clip_id: DatId, motion: CompletionMotion) {
        self.begin_completion_motion(clip_id, motion);
        if let Some(action) = self.action.as_mut() {
            action.yields_to_pick = true;
            action.yields_to_status = true;
        }
    }

    /// Starts a Motion stage that no later stage of its routine ends. A clip with no loop limit
    /// stays until another motion replaces it, the base pick changes, the server status byte
    /// changes, the actor dies or it starts another action. A death does not wait for it.
    pub fn begin_unended_motion(&mut self, clip_id: DatId, motion: CompletionMotion) {
        let status = self.wire_animation;
        self.begin_completion_motion(clip_id, motion);
        if let Some(action) = self.action.as_mut() {
            action.yields_to_pick = true;
            action.holds_through_replay = true;
            action.yields_to_status = true;
            action.unended_from = Some(status);
        }
    }

    /// Drops the clip of [`Self::begin_unended_motion`] when the actor starts another action.
    fn drop_unended_motion(&mut self) {
        if self.action.is_some_and(|a| a.unended_from.is_some()) {
            self.action = None;
            self.action_clips.clear();
        }
    }

    /// Whether a death waits for the action in progress to end.
    fn death_waits_on_action(&self) -> bool {
        self.action.is_some_and(|a| a.unended_from.is_none()) && !self.death_holds_action
    }

    /// Starts a Motion stage of a spell finish. It plays to its end unless the actor takes a new
    /// status first: the draw, the sheathe, the sit or the rest then replaces it. The reference
    /// starts the rest clip of a self Cure 28 frames into the first of the two loops of `mw20`
    /// (docs/cure-finish-busy-hold-implement-2d89-w236-20261229.json).
    pub fn begin_spell_finish_motion(&mut self, clip_id: DatId, motion: CompletionMotion) {
        self.begin_completion_motion(clip_id, motion);
        if let Some(action) = self.action.as_mut() {
            action.yields_to_status = true;
        }
    }

    /// Starts a Motion stage of the work routine ([`actor_state::WORK_ROUTINE`]). One loop fits the
    /// stage duration, and the last frame stays until the next stage or a changed base pick
    /// replaces it: the reference plays no idle between two strokes
    /// (docs/guild-npc-work-animation-paired-implement-d433-w225-20261227.json).
    pub fn begin_work_motion(&mut self, clip_id: DatId, motion: CompletionMotion) {
        self.begin_fitted_motion(clip_id, motion);
        self.hold_event_motion_end();
        // The held last frame keeps the previous stroke selected, so an equal clip needs a new
        // request to play again.
        self.baseline_motion.requested = None;
        self.current_clip = None;
    }

    /// Lets the clip of a work routine that was stopped end with its own last frame.
    pub fn release_work_motion(&mut self) {
        let works = self
            .action
            .is_some_and(|action| action.routine == Some(actor_state::WORK_ROUTINE));
        if let Some(event) = self.event_motion.as_mut().filter(|_| works) {
            event.holds_end = false;
        }
    }

    /// Starts the final Motion stage of the `dead` routine. A dead actor keeps this clip as its
    /// idle after the stage ends, until another routine motion replaces it
    /// ([`actor_state::corpse_idle`]).
    pub fn begin_corpse_motion(&mut self, clip_id: DatId, motion: CompletionMotion) {
        let unlimited = motion.max_loops == 0;
        self.start_completion_motion(clip_id, motion, MotionTiming::FittedLoop);
        self.hold_unlimited(unlimited, false);
        self.corpse_hold = Some(clip_id);
        self.routine_corpse = true;
    }

    /// Whether the actor's stance may close the waist role of routine Motion stages: true for
    /// every actor kind but a PC, which keeps all three roles.
    pub fn set_routine_stance_gates_waist(&mut self, gates: bool) {
        self.routine_stance_gates_waist = gates;
    }

    /// Starts a Motion stage of a routine an event cue started. A loop count of 0 repeats the
    /// clip without limit and the stage does not wait for it; the hold ends when another motion
    /// replaces it or [`Self::release_unlimited_motion`] ends it. Other counts play as
    /// [`Self::begin_completion_motion`] does
    /// (docs/waypoint-activation-scheduler-observations-20261129.json rule 3).
    /// A base pick that changes while it plays replaces it, held or not
    /// (docs/event36-gesture-handover-static-implement-084c-w189-20261224.json).
    pub fn begin_event_motion(&mut self, clip_id: DatId, motion: CompletionMotion) {
        let unlimited = motion.max_loops == 0;
        self.start_completion_motion(clip_id, motion, MotionTiming::FittedLoop);
        self.hold_unlimited(unlimited, true);
        self.event_motion = Some(EventMotion::default());
        if let Some(action) = self.action.as_mut() {
            action.yields_to_pick = true;
        }
    }

    /// Marks the event motion that just started as followed by another Motion stage of its
    /// routine, so its last frame stays until that stage plays.
    pub fn expect_next_event_motion(&mut self) {
        if let Some(event) = self.event_motion.as_mut() {
            event.precedes_motion = true;
        }
    }

    /// Keeps the last frame of the one-shot event motion that just started until another motion
    /// or a changed base pick replaces it, or [`Self::release_event_motion_end`] ends the hold
    /// (docs/event36-input-schedule-and-end-hold-implement-084c-w205-20261224.json).
    pub fn hold_event_motion_end(&mut self) {
        self.event_motion.get_or_insert_default().holds_end = true;
        if let Some(action) = self.action.as_mut() {
            action.yields_to_pick = true;
        }
    }

    /// Makes the actor keep the last frame of every later one-shot event motion, until
    /// [`Self::release_event_motion_end`]. The request outlives the routine that made it: the
    /// player of zone 261 event 36 holds its wave emote for 7.9 s after `slo0` and `slo1` asked,
    /// though the emote's own routine does not
    /// (docs/event36-player-clips-cause-implement-084c-w247-20261225.json).
    pub fn keep_event_motion_ends(&mut self) {
        self.keeps_motion_ends = true;
    }

    /// Whether [`Self::keep_event_motion_ends`] is in force.
    pub fn keeps_event_motion_ends(&self) -> bool {
        self.keeps_motion_ends
    }

    /// Tells the actor whether it drives the event camera. While it does, no idle, walk or run
    /// starts on it: the clip that plays goes on, and a finished event gesture keeps its last frame
    /// until a routine starts another clip. The held gesture is a reference observation (actor
    /// 17846796 of zone 261 event 36). That a walk or run does not start either is read from
    /// FFXiMain.dll 30261102_0, VA 0x100C7241, and not observed
    /// (docs/event36-gesture-gap-and-late-start-cause-implement-084c-w396-20261225.json).
    pub fn set_drives_event_camera(&mut self, drives: bool) {
        self.drives_camera = drives;
    }

    /// Whether the actor drives the event camera.
    pub fn drives_event_camera(&self) -> bool {
        self.drives_camera
    }

    /// Lets a one-shot event motion end with its clip. A routine that starts on the actor does not
    /// ask for this: actor 17846787 of zone 261 event 36 keeps aa70 while `sjon` starts.
    pub fn release_event_motion_end(&mut self) {
        self.keeps_motion_ends = false;
        if let Some(event) = self.event_motion.as_mut() {
            event.holds_end = false;
        }
    }

    /// Ends a motion held without a loop limit that an event cue started. A hold of another
    /// routine kind stays. The next pose pass releases it to idle through the same handover as
    /// a motion that ran out. Returns whether a hold was released.
    pub fn release_unlimited_motion(&mut self) -> bool {
        match self.action.as_mut() {
            Some(action) if action.unlimited() && self.event_hold => {
                action.remaining = 0.0;
                true
            }
            _ => false,
        }
    }

    /// Ends a Motion hold without a loop limit whichever routine started it. A routine that ends
    /// its own work pose (the crafter's `frst` under `stcr`) leaves nothing to replace the hold.
    /// Returns whether a hold was released.
    pub fn release_held_motion(&mut self) -> bool {
        match self.action.as_mut() {
            Some(action) if action.unlimited() => {
                action.remaining = 0.0;
                true
            }
            _ => false,
        }
    }

    /// Stage 0x28 (TransitionToIdle): the action ends now, and idle blends in over `time`
    /// routine units while the current clip keeps advancing under the blend. The Hatchling
    /// Shield finish routine carries time 20
    /// (docs/transport-portal-event-cause-specs-implement-8d80-w13-20261223.json).
    pub fn transition_to_idle(&mut self, time: f32) {
        let Some(action) = self.action.as_mut() else {
            return;
        };
        let time = time.max(0.0);
        action.end_now();
        let clip = action.clip_id;
        self.idle_blend = Some(time);
        self.coordinator.set_transition_out(
            clip,
            time / kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR,
        );
    }

    /// Releases the preparation pose of an item use whose finish has no motion to replace it.
    pub fn release_item_preparation(&mut self) {
        if self.action.is_some_and(|a| a.item_preparation) {
            self.action = None;
            self.action_clips.clear();
        }
    }

    /// Releases the cast pose of a caster whose spell finish has no motion to replace it. The
    /// pose of a later cast stays.
    pub fn release_finished_cast(&mut self) {
        if self
            .action
            .is_some_and(|a| a.cast_pose && a.remaining <= CAST_FINISH_WAIT_FRAMES)
        {
            self.action = None;
            self.action_clips.clear();
        }
    }

    /// Ends a held start pose on an action that starts no pose of its own.
    ///
    /// A spell or item finish names an effect DAT, and that DAT's routine starts the finish clip
    /// after this event. The held clip stays until then, so no idle clip starts between them
    /// (docs/play-clip-sequences-paired-implement-084c-w316-20261224.json `cast_remote_player`,
    /// docs/transport-portal-event-cause-specs-implement-8d80-w13-20261223.json).
    /// [`Self::release_finished_cast`] and [`Self::release_item_preparation`] end the pose when
    /// the routine plays no clip.
    fn finish_held_action(&mut self, action_kind: u8, action_id: u32, animation: Option<u16>) {
        let Some(action) = self.action.as_mut().filter(|a| a.held()) else {
            return;
        };
        match action_kind {
            ffxi_proto::melee::CATEGORY_ITEM_FINISH
                if action.item_preparation && animation.is_some() => {}
            ffxi_proto::melee::CATEGORY_MAGIC_FINISH
                if action.cast_pose
                    && ffxi_vocab::action_anim::spell_file_id(action_id, animation).is_some() =>
            {
                action.remaining = action.remaining.min(CAST_FINISH_WAIT_FRAMES);
            }
            _ => self.action = None,
        }
    }

    /// Whether a Motion stage holds this model's pose without a loop limit.
    pub fn holds_unlimited_motion(&self) -> bool {
        self.action.is_some_and(|a| a.unlimited())
    }

    /// Whether the event motion that plays keeps its last frame.
    pub fn holds_event_motion_end(&self) -> bool {
        self.event_motion.is_some_and(|event| event.holds_end)
    }

    /// Whether an event cue's Motion stage holds this model's pose without a loop limit.
    pub fn holds_event_motion(&self) -> bool {
        self.event_hold && self.holds_unlimited_motion()
    }

    /// Starts an item routine's Motion stage on its authored clock.
    ///
    /// The rate is the primary clip's declared span times two over the stage duration.
    /// Every layer plays one loop at that rate; the clip's natural length does not extend it.
    /// The contract is the original wildcard Motion handler for item routines
    /// (docs/item-use-blocking-observations.json `item_motion_contract`).
    /// A non-positive duration or an unresolved clip keeps natural playback.
    ///
    /// A base pick that changes while it plays replaces it: a user the finish stopped mid-run
    /// takes idle when the animation lock lapses
    /// (docs/motion-standup-turn-ready-paired-implement-084c-w422-20261225.json
    /// `item_use_move_during_ready_pose`). The replay of an unchanged pick does not.
    pub fn begin_item_motion(&mut self, clip_id: DatId, motion: CompletionMotion) {
        self.start_completion_motion(clip_id, motion, MotionTiming::AuthoredDuration);
        if let Some(action) = self.action.as_mut() {
            action.yields_to_pick = true;
            action.holds_through_replay = true;
        }
    }

    /// Plays the `jmp` clips once at their natural length.
    pub fn begin_jump(&mut self) {
        self.start_completion_motion(
            DatId::from_str("jmp?"),
            CompletionMotion {
                local_clips: &[],
                duration_frames: 0.0,
                max_loops: 1,
                transition_in: HalfFrames::ZERO,
                transition_out: HalfFrames::ZERO,
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
            MotionTiming::NaturalLength,
        );
    }

    /// Plays the current action `speed` times faster: its clips at that multiple of their rate,
    /// over that fraction of its remaining time. The Motion stage of a routine running at
    /// [`crate::routine_timeline::ActiveScheduler::at_speed`] and the body of a swing in a
    /// multi-swing round ([`dispatch_action_overlay`]) take their speed this way.
    pub fn speed_up_action(&mut self, speed: f32) {
        if speed == 1.0 || speed <= 0.0 {
            return;
        }
        if let Some(action) = self.action.as_mut() {
            action.authored_rate = Some(action.authored_rate.unwrap_or(1.0) * speed);
            action.remaining /= speed;
            for later in action.chain.iter_mut().flatten() {
                later.start /= speed;
                later.stage.duration /= speed;
                later.speed *= speed;
            }
        }
    }

    /// Starts a Motion stage that fits one loop of its primary clip into the stage duration.
    ///
    /// The rate is [`fitted_loop_rate`] of the primary clip, and every layer shares it. Each
    /// loop of the primary clip therefore lasts the stage duration. The reference plays its
    /// fishing and emote routines this way. A non-positive duration or an unresolved clip
    /// keeps natural playback.
    pub fn begin_fitted_motion(&mut self, clip_id: DatId, motion: CompletionMotion) {
        self.start_completion_motion(clip_id, motion, MotionTiming::FittedLoop);
    }

    /// The id and local clips that a Motion stage for `clip_id` shares with a stage of the same
    /// family that started on this frame, before any pose pass. Such stages are layers of one
    /// motion (`wz10` the body, `wz11` six extra bones): each registers its own clips when it
    /// fires, so the later one does not replace the earlier.
    fn same_frame_layers(&self, clip_id: DatId) -> Option<(DatId, Vec<SkeletonAnimation>)> {
        let held = self.action.filter(|a| a.elapsed == 0.0)?.clip_id;
        let family = held.0[..3] == clip_id.0[..3]
            && held != clip_id
            && clip_id.final_digit().is_some()
            && (held.final_digit().is_some() || held.is_parameterized());
        family.then(|| {
            let [a, b, c, _] = clip_id.0;
            let earlier = self
                .action_clips
                .iter()
                .filter(|clip| !clip.id.parameterized_match(&clip_id))
                .cloned()
                .collect();
            (DatId::from_name(&[a, b, c, b'?']), earlier)
        })
    }

    fn start_completion_motion(
        &mut self,
        clip_id: DatId,
        motion: CompletionMotion,
        timing: MotionTiming,
    ) {
        // A new motion replaces whatever the `dead` routine left on the actor.
        self.corpse_hold = None;
        self.routine_corpse = false;
        self.event_hold = false;
        self.event_motion = None;
        self.idle_blend = None;
        // research/xim EffectRoutineInterpolatedEffects.kt SkeletonAnimationInstance animationDirs — a skill's body motion is
        // resolved against `listOf(localDir) + actor.getAllAnimationDirectories()`: the
        // skill DAT's own clips first, then the caster's. Stash the matching local clips so
        // select_pose_clips_layered finds them ahead of the actor's own pose set.
        let layers = self.same_frame_layers(clip_id);
        self.action_clips = motion
            .local_clips
            .iter()
            .filter(|a| a.id.parameterized_match(&clip_id))
            .cloned()
            .collect();
        let clip_id = match layers {
            Some((family, earlier)) => {
                self.action_clips.extend(earlier);
                family
            }
            None => clip_id,
        };

        let len = rest_clip_len_frames(&self.action_clips, clip_id)
            .max(rest_clip_len_frames(&self.battle_clips, clip_id))
            .max(rest_clip_len_frames(&self.animations, clip_id));
        let range_len = self
            .primary_motion_clip(clip_id)
            .and_then(|primary| {
                ffxi_actor::animation::clip_range_bounds(primary, motion.clip_range)
            })
            .map(|(start, end)| end - start);
        // Identified binary (game 30261102_0, docs/charts/world-render-motion-stage.md): a stage pass count of 0
        // repeats the clip until another motion replaces it; N plays N passes, then a body-layer clip holds
        // its last frame. The countdown therefore covers every loop, or the cleared action leaves
        // the pinned end frame behind (the cast's mw2? hold, released when the sequence ends).
        let num_loops = (motion.max_loops != 0).then_some(motion.max_loops as u32);
        let loops = num_loops.unwrap_or(1) as f32;
        // The stage duration is on the routine clock; the pose pass runs on the skeleton clock.
        let authored_frames = motion.duration_frames * 0.5;
        let authored_rate = match timing {
            MotionTiming::AuthoredDuration if authored_frames > 0.0 => {
                self.primary_motion_clip(clip_id).map(|primary| {
                    let declared_span = if range_len.is_some() {
                        primary.length_in_frames()
                    } else {
                        primary.num_frames.max(1) as f32 / primary.key_frame_duration
                    };
                    declared_span / authored_frames
                })
            }
            MotionTiming::FittedLoop => self
                .primary_motion_clip(clip_id)
                .and_then(|primary| fitted_loop_rate(primary, motion.duration_frames)),
            _ => None,
        };
        // Every layer plays one loop at the shared rate before the overlay releases. A layer
        // longer than the primary clip therefore outlasts the authored duration. The contract
        // leaves terminal sampling open; the recorded arm-return envelopes support this release.
        let play_len = range_len.unwrap_or(len);
        let floor = if range_len.is_some() {
            0.0
        } else {
            authored_frames
        };
        let remaining = match authored_rate {
            Some(rate) => (play_len / rate).max(floor) * loops,
            None => (play_len * loops).max(floor),
        };
        self.action = Some(ActionPlayback {
            clip_id,
            clip_range: motion.clip_range,
            looping: num_loops.is_some(),
            remaining: remaining.max(1.0),
            num_loops,
            transition_in: motion.transition_in.whole_frames(),
            transition_out: motion.transition_out.whole_frames(),
            cast_pose: false,
            settle: None,
            authored_rate,
            item_preparation: false,
            chain: [None; 2],
            elapsed: 0.0,
            yields_to_pick: false,
            holds_through_replay: false,
            yields_to_status: false,
            turn: false,
            unended_from: None,
            ends_on_sit_change: std::mem::take(&mut self.emote_motion_due),
            drawn: false,
            routine: None,
        });
    }

    /// Whether this model or `local_clips` holds a clip for `clip_id`.
    pub fn ships_motion_clip(&self, clip_id: DatId, local_clips: &[SkeletonAnimation]) -> bool {
        local_clips
            .iter()
            .chain(self.animations.iter())
            .chain(self.battle_clips.iter())
            .any(|clip| clip.id.parameterized_match(&clip_id))
    }

    /// The clip whose declared span sets an item Motion stage's playback rate.
    ///
    /// The contract names one resolved animation per stage. Kuluu takes the lowest layer of
    /// the first source holding the clip: the stage DAT's own clips, then the actor's pose
    /// set, then its battle set. For Hume male `mi3?` that is `mi30`. The original selection
    /// is unverified. With `mi31` as primary, the arm would return at the stage end, about
    /// 0.2 s before the recorded Potion and Apple Pie envelopes; with `mi30` it falls inside.
    fn primary_motion_clip(&self, clip_id: DatId) -> Option<&SkeletonAnimation> {
        [
            &self.action_clips[..],
            &self.animations[..],
            &self.battle_clips[..],
        ]
        .into_iter()
        .find_map(|source| {
            source
                .iter()
                .filter(|a| a.id.parameterized_match(&clip_id))
                .min_by_key(|a| a.id.final_digit().unwrap_or(0))
        })
    }
}

/// The play rate that fits one loop of `clip` into a Motion stage of `stage_duration` routine
/// units, or `None` for a non-positive duration.
///
/// The rate is the clip length, `(num_frames - 1) / key_frame_duration` skeleton frames, over
/// half the stage duration. Reference motion traces show this rate for fishing stages
/// (docs/fishing-idle-nudge-fsh7-9-paired-survey-131d-w499-20261209.json `motion_rates`) and
/// for Hume male emote stages (docs/emote-motion-routine-observations-20261215-implement-e684-w37.json
/// `paired_check`): `/doubt` plays the 76-frame `pok?` in a 110-unit stage at 1.3818.
pub fn fitted_loop_rate(clip: &SkeletonAnimation, stage_duration: f32) -> Option<f32> {
    let stage_frames = stage_duration * 0.5;
    (stage_frames > 0.0).then(|| clip.length_in_frames() / stage_frames)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MotionTiming {
    /// One loop lasts the clip's natural length. The stage duration is only a floor.
    NaturalLength,
    /// The primary clip's declared span fits the stage duration, and other layers share its rate.
    AuthoredDuration,
    /// One loop of the primary clip fits the stage duration, and other layers share its rate.
    FittedLoop,
}

/// The draw and sheathe routines, `in n` and `out n`, where n is the main-hand weapon's Info byte 0x04
/// ([`Cib::motion_option`]). Retail stores that byte on the actor when the main-hand model loads (`FFXiMain.dll
/// retail-2026-09` RVA 0xD0C76, Info +0x04 to actor +0x87C) and builds both ids from it, a negative byte reading as 0
/// (RVA 0xD2ED0 for `in `, RVA 0xD2EF0 for `out`). No main-hand weapon leaves the byte at 0. The sub weapon's Info byte
/// 0x04 is stored beside it (RVA 0xD0C9C, to actor +0x87F): a hand-routine stage builds each hand's own routine from its
/// hand's byte ([`HandStage::routine_name`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EngageRoutines {
    draw: DatId,
    sheathe: DatId,
    main_option: u8,
    sub_option: u8,
    /// The main-hand weapon's Info byte 0x03 ([`Cib::motion_index`]), None with no main-hand weapon. /hurray picks
    /// its routine from it ([`ffxi_vocab::emote_anim::hurray_routine`]).
    main_motion_index: Option<u8>,
}

impl EngageRoutines {
    /// The pair a main-hand Info byte 0x04 names.
    pub fn for_motion_option(motion_option: u8) -> Self {
        let number = b'0' + (motion_option as i8).max(0) as u8;
        Self {
            draw: DatId::from_name(&[b'i', b'n', b' ', number]),
            sheathe: DatId::from_name(&[b'o', b'u', b't', number]),
            main_option: motion_option,
            sub_option: 0,
            main_motion_index: None,
        }
    }

    /// The pair the equipped main-hand weapon's Info names.
    pub fn for_main_weapon(main_weapon: Option<&Cib>) -> Self {
        Self {
            main_motion_index: main_weapon.map(|info| info.motion_index),
            ..Self::for_motion_option(main_weapon.map_or(0, |info| info.motion_option))
        }
    }

    /// The pair the main-hand weapon's Info names, keeping the sub weapon's Info byte 0x04 for its hand's routines.
    pub fn for_weapons(main_weapon: Option<&Cib>, sub_weapon: Option<&Cib>) -> Self {
        Self {
            sub_option: sub_weapon.map_or(0, |info| info.motion_option),
            ..Self::for_main_weapon(main_weapon)
        }
    }

    /// The routine a hand-routine stage starts on this actor.
    fn hand_routine(self, stage: HandStage) -> DatId {
        DatId::from_name(&stage.routine_name(self.main_option, self.sub_option))
    }
}

impl Default for EngageRoutines {
    fn default() -> Self {
        Self::for_motion_option(0)
    }
}

/// What a draw or sheathe routine does over its run, read off its own stages and those of every routine it starts on
/// this actor: a linked routine, or each hand's own routine through a hand-routine stage. Times are skeleton frames from
/// the routine's start: a stage's fire frame on the routine clock over
/// [`kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR`].
#[derive(Clone, Debug, Default, PartialEq)]
struct EngageTimeline {
    /// The Motion stages it runs, by start time. One starting later takes the slots it shares with an earlier one.
    motions: Vec<(f32, StageMotion)>,
    /// The hold changes its stages make, by time: (frame, hand, holds).
    holds: Vec<(f32, WeaponHand, bool)>,
    /// The busy stages it runs ([`StageKind::BusyFor`]), by start: (start, end).
    busy: Vec<(f32, f32)>,
    /// The sound stages it runs, by time. The draw and sheathe sounds are here: `in n` and `out n` start `sinr` and
    /// `sotr`, which ship in the main-hand weapon's DAT with one sound stage each.
    sounds: Vec<(f32, ffxi_dat::scheduler::TimedStage)>,
}

impl EngageTimeline {
    /// When the engage machine steps again after the routine starts: the end of the busy stages that keep the actor
    /// busy from the routine's first frame, one picking up where another ends, or 0 when none starts on it.
    fn busy_until(&self) -> f32 {
        let mut until = 0.0_f32;
        for &(start, end) in &self.busy {
            if start > until {
                break;
            }
            until = until.max(end);
        }
        until
    }
}

/// How far down a routine's starts are followed: each hand's routine is one level below the draw, a sound routine it
/// links one more. Deeper than this is a cycle.
const ENGAGE_ROUTINE_DEPTH: usize = 4;

fn engage_timeline(
    routine: DatId,
    routines: &HashMap<DatId, Scheduler>,
    engage_routines: EngageRoutines,
) -> EngageTimeline {
    fn walk(
        name: DatId,
        start: u32,
        depth: usize,
        routines: &HashMap<DatId, Scheduler>,
        engage_routines: EngageRoutines,
        out: &mut EngageTimeline,
    ) {
        if depth > ENGAGE_ROUTINE_DEPTH {
            return;
        }
        let Some(sched) = routines.get(&name) else {
            return;
        };
        let frames = |routine_frame: u32| {
            routine_frame as f32 / kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR
        };
        for t in &sched.stages {
            // A random block's members are alternatives, one picked per run, not stages that all fire (identified
            // binary: handler 0x1005D7D9, docs/reference-citation-formats-scheduler-contracts.json).
            if t.stage.random_group.is_some() {
                continue;
            }
            let at = start + t.frame;
            match (t.stage.kind, t.stage.hand) {
                (StageKind::Motion, _) => {
                    out.motions.push((frames(at), StageMotion::new(&t.stage)))
                }
                (StageKind::WeaponHoldFor, Some(hand)) => {
                    out.holds.push((frames(at), hand.hand, true));
                    let end = at + t.stage.duration_u32();
                    out.holds.push((frames(end), hand.hand, false));
                }
                (StageKind::WeaponHold, Some(hand)) => {
                    out.holds.push((frames(at), hand.hand, true))
                }
                (StageKind::WeaponRelease, Some(hand)) => {
                    out.holds.push((frames(at), hand.hand, false))
                }
                (StageKind::BusyFor, _) => out
                    .busy
                    .push((frames(at), frames(at + t.stage.duration_u32()))),
                (
                    StageKind::SoundOnCaster
                    | StageKind::SoundOnTarget
                    | StageKind::SoundNonPositional,
                    _,
                ) => out.sounds.push((frames(at), *t)),
                (StageKind::HandRoutine, Some(hand)) => walk(
                    engage_routines.hand_routine(hand),
                    at,
                    depth + 1,
                    routines,
                    engage_routines,
                    out,
                ),
                (StageKind::SubRoutine | StageKind::BlockingSubRoutine, _) => walk(
                    DatId::from_name(&t.stage.id),
                    at,
                    depth + 1,
                    routines,
                    engage_routines,
                    out,
                ),
                _ => {}
            }
        }
    }

    let mut out = EngageTimeline::default();
    walk(routine, 0, 0, routines, engage_routines, &mut out);
    out.motions.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.holds.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.busy.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.sounds.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// How long a draw or sheathe owns the pose: until its last motion clip has played out, each clip as long as this
/// actor's sets hold it (the battle set's copy, the base set's only when the battle set has none).
fn engage_window(
    timeline: &EngageTimeline,
    battle_clips: &[SkeletonAnimation],
    animations: &[SkeletonAnimation],
) -> f32 {
    timeline
        .motions
        .iter()
        .map(|&(start, motion)| {
            let battle = rest_clip_len_frames(battle_clips, motion.clip);
            start
                + if battle > 0.0 {
                    battle
                } else {
                    rest_clip_len_frames(animations, motion.clip)
                }
        })
        .fold(0.0, f32::max)
}

/// Which hands hold their weapon, kept the way the client keeps it (`FFXiMain.dll retail-2026-09`). The skeleton puts
/// a hand's weapon on the hand only while that hand holds it (RVA 0x2A153..0x2A1C1 reads the flags through PC actor
/// vtable slot bytes 0x320 and 0x328): while either hand's routine override is up, each hand follows its own override;
/// otherwise both follow the engaged flag. The engage machine drops that flag as it starts the sheathe (RVA
/// 0x8B98C..0x8B9A6) and raises it on its first update after it starts the draw (RVA 0x8B789..0x8B794), but it does not
/// step at all while the actor's busy count is up (RVA 0x8B49B..0x8B4C1), and a busy stage ([`StageKind::BusyFor`]) at
/// the draw's start holds that count up. So the flag rises as the busy stages running from the draw's start end
/// ([`EngageTimeline::busy_until`]), and until then the weapon stands where the draw's clips carry it out of its sheath.
/// The overrides move only on routine stages ([`StageKind::WeaponHoldFor`], [`StageKind::WeaponHold`],
/// [`StageKind::WeaponRelease`]) and keep their value until a stage moves them again or the actor resets, which clears
/// the flag and both overrides (RVA 0xC5DA2..0xC5DD8).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeaponHolds {
    /// The per-hand routine override, actor +0x83E (main) / +0x83F (sub).
    overrides: [bool; 2],
    /// The engaged flag, actor +0x83C.
    engaged: bool,
    /// Whether the routine started last is the draw: the side of the engage machine the actor is on.
    drawn: bool,
    /// When the running draw raises the engaged flag, on its clock ([`EngageTimeline::busy_until`]).
    engaged_at: Option<f32>,
    /// Override changes the running draw or sheathe still owes, by routine time, and that routine's clock.
    pending: Vec<(f32, WeaponHand, bool)>,
    clock: f32,
    /// Sound stages the running draw or sheathe has not reached yet, by routine time.
    sounds_pending: Vec<(f32, ffxi_dat::scheduler::TimedStage)>,
    /// Sound stages the routine clock has passed, waiting for the audio side to take them
    /// ([`Self::take_due_sounds`]).
    sounds_due: Vec<ffxi_dat::scheduler::TimedStage>,
}

impl WeaponHolds {
    /// The state a draw with this timeline ends in, with none of its stages left to run.
    fn drawn(timeline: EngageTimeline) -> Self {
        let mut out = Self {
            drawn: true,
            engaged: true,
            ..Self::default()
        };
        for (_, hand, held) in timeline.holds {
            out.overrides[hand.index()] = held;
        }
        out
    }

    /// A draw (`drawn`) or a sheathe has started with this routine's timeline: whatever the routine before it still
    /// owed lands at once, the engaged flag drops, and the new routine's hold changes and, for a draw, the flag's rise
    /// run on its own clock from its first frame. Sounds the replaced routine had not reached do not play: the
    /// reference behaviour for a draw cut short by a sheathe is not observed.
    fn start(&mut self, drawn: bool, timeline: EngageTimeline) {
        for (_, hand, held) in self.pending.drain(..) {
            self.overrides[hand.index()] = held;
        }
        self.drawn = drawn;
        self.engaged = false;
        self.engaged_at = drawn.then(|| timeline.busy_until());
        self.pending = timeline.holds;
        self.sounds_pending = timeline.sounds;
        // Bounded when nothing takes them (no audio plugin): only the running routine's stages wait.
        self.sounds_due.clear();
        self.clock = 0.0;
        self.advance(0.0);
    }

    fn advance(&mut self, frames: f32) {
        self.clock += frames;
        let clock = self.clock;
        if self.engaged_at.is_some_and(|at| at <= clock) {
            self.engaged = true;
            self.engaged_at = None;
        }
        let due = self
            .pending
            .iter()
            .take_while(|(at, ..)| *at <= clock)
            .count();
        for (_, hand, held) in self.pending.drain(..due) {
            self.overrides[hand.index()] = held;
        }
        let due = self
            .sounds_pending
            .iter()
            .take_while(|(at, _)| *at <= clock)
            .count();
        self.sounds_due
            .extend(self.sounds_pending.drain(..due).map(|(_, stage)| stage));
    }

    /// The draw or sheathe sound stages reached since the last call, in routine order.
    pub(crate) fn take_due_sounds(&mut self) -> Vec<ffxi_dat::scheduler::TimedStage> {
        std::mem::take(&mut self.sounds_due)
    }

    /// Whether `hand` holds its weapon now.
    pub fn holds(&self, hand: WeaponHand) -> bool {
        if self.overrides.iter().any(|&held| held) {
            self.overrides[hand.index()]
        } else {
            self.engaged
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum EngageMachine {
    NotEngaged,

    Drawing { remaining: f32 },
    Engaged,

    Sheathing { remaining: f32 },
}

/// Skeleton frames from a heading change to the draw it leads into, 0.1 s
/// (docs/engage-draw-during-turn-paired-observation-implement-084c-w295-20261225.json).
const TURN_LEAD_FRAMES: f32 = 3.0;

/// How a standing monster's turn toward its target runs into its weapon draw. The turn starts first, the draw follows
/// after [`TURN_LEAD_FRAMES`], and the drawn yaw waits where it is until the draw ends. A turn below the turn routine's
/// dead zone, or one that starts after the draw, leads into nothing; the reference is not observed there.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum TurnIntoDraw {
    /// No turn led into the draw, or no draw runs.
    #[default]
    Straight,
    /// The turn has started and the draw has not.
    Leading { remaining: f32 },
    /// The draw that followed the turn runs.
    Drawing,
}

impl TurnIntoDraw {
    /// The lead left after a frame, `None` when the draw starts on it. The start takes the nearest frame, so rounding
    /// in the frame time does not add one.
    fn lead_after(remaining: f32, elapsed_frames: f32) -> Option<f32> {
        let left = remaining - elapsed_frames;
        (left > elapsed_frames * 0.5).then_some(left)
    }

    /// The next state, stepped before the engage machine. `turn_due` counts only on an actor whose model has a draw to
    /// play.
    fn step(
        self,
        machine: EngageMachine,
        want_engaged: bool,
        turn_due: bool,
        elapsed_frames: f32,
    ) -> Self {
        if !want_engaged {
            return Self::Straight;
        }
        match (self, machine) {
            (Self::Straight, EngageMachine::NotEngaged) if turn_due => Self::Leading {
                remaining: TURN_LEAD_FRAMES,
            },
            (Self::Leading { remaining }, EngageMachine::NotEngaged) => {
                Self::lead_after(remaining, elapsed_frames)
                    .map_or(Self::Drawing, |remaining| Self::Leading { remaining })
            }
            (Self::Drawing, EngageMachine::Drawing { .. }) => Self::Drawing,
            _ => Self::Straight,
        }
    }
}

/// One clip of a knockback (docs/charts/effects-stages-and-commands-ignored.md, "Length of a
/// knock-down").
#[derive(Clone, Copy)]
struct KnockbackClip {
    name: &'static str,
    /// 0 holds the clip until another motion replaces it.
    max_loops: u16,
    blend_out: HalfFrames,
}

/// Every knockback clip blends in over 12 routine frames.
const KNOCKBACK_BLEND_IN: HalfFrames = HalfFrames::from_dat(12);

const fn knock_down(name: &'static str) -> KnockbackClip {
    KnockbackClip {
        name,
        max_loops: 0,
        blend_out: HalfFrames::from_dat(12),
    }
}

const fn stand_up(name: &'static str) -> KnockbackClip {
    KnockbackClip {
        name,
        max_loops: 1,
        blend_out: HalfFrames::from_dat(24),
    }
}

const KNOCKBACK_DOWN: KnockbackClip = knock_down("bf0?");
const KNOCKBACK_STAND_UP: KnockbackClip = stand_up("bf1?");
const KNOCKBACK_BACK_DOWN: KnockbackClip = knock_down("bb0?");
const KNOCKBACK_BACK_STAND_UP: KnockbackClip = stand_up("bb1?");

/// The running knockback of an actor.
#[derive(Clone, Copy, Debug, PartialEq)]
struct KnockbackPlayback {
    shove: KnockbackShove,
    /// The source was behind the actor when the knockback began.
    rear: bool,
    stand_up_started: bool,
}

/// The self actor's knockback as the walker sees it: the shove accumulated
/// since the walker last took it (FFXI x/y yalms) and whether the shove still locks
/// movement. A shove never turns the self actor.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Default)]
pub struct SelfKnockback {
    pub pending: Vec2,
    pub active: bool,
}

/// DAT transition fields are authored in half-frames: a stored value V plays as V/2 whole frames.
/// research/xim EffectRoutineInterpolatedEffects.kt divides the parsed u16 by 2 before handing it
/// to the skeleton domain, which ticks at half the routine clock (FRAME_RATE above).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HalfFrames(u16);

impl HalfFrames {
    pub const ZERO: Self = Self(0);

    /// A DAT-parsed transition field is already in this unit.
    pub const fn from_dat(v: u16) -> Self {
        Self(v)
    }

    /// A flinch transition derived from its stage's animationDuration in whole frames. XIM plays
    /// each side for duration/2 (EffectRoutineInterpolatedEffects.kt FlinchAnimationInstance), and
    /// V half-frames play as V/2, so the stored value is the total itself.
    pub fn from_flinch_total(total_whole_frames: f32) -> Self {
        Self((total_whole_frames.max(0.0)) as u16)
    }

    /// Whole-frame count this value plays as.
    pub const fn whole_frames(self) -> f32 {
        self.0 as f32 * 0.5
    }

    /// The value in routine units of 1/60 s, which the prepared motion queue counts in.
    pub const fn routine_units(self) -> f32 {
        self.0 as f32
    }
}

pub struct CompletionMotion<'a> {
    pub local_clips: &'a [SkeletonAnimation],
    pub duration_frames: f32,
    pub max_loops: u16,
    pub transition_in: HalfFrames,
    pub transition_out: HalfFrames,
    /// Which slice of the clip the Motion stage plays.
    pub clip_range: ffxi_dat::scheduler::MotionClipRange,
}

fn half_frames(v: u16) -> f32 {
    v as f32 * 0.5
}

/// How an event cue's Motion stage ends.
#[derive(Clone, Copy, Debug, Default)]
struct EventMotion {
    /// A later Motion stage of the same routine follows it.
    precedes_motion: bool,
    /// The routine keeps the last frame ([`FfxiRenderActor::hold_event_motion_end`]).
    holds_end: bool,
}

impl EventMotion {
    /// The longest time, in skeleton frames, that the last frame of the clip is held after the
    /// countdown. The routine clock starts its next stage up to 0.12 s after the clip runs out.
    fn end_hold_frames(self) -> f32 {
        if self.precedes_motion {
            8.0
        } else {
            4.0
        }
    }
}

#[derive(Clone, Copy)]
struct ActionPlayback {
    clip_id: DatId,

    clip_range: ffxi_dat::scheduler::MotionClipRange,

    looping: bool,

    remaining: f32,

    num_loops: Option<u32>,
    transition_in: f32,
    transition_out: f32,

    cast_pose: bool,

    /// The stage this playback hands off to when `clip_id` runs out, held until the action
    /// resolves (see [`settle_motion_stage`]). `None` releases the overlay to idle instead.
    settle: Option<StageMotion>,

    /// Clip frames per skeleton frame for an item Motion stage or a sped-up swing
    /// ([`FfxiRenderActor::speed_up_action`]), shared by every layer.
    /// `None` plays each clip at its natural rate.
    authored_rate: Option<f32>,

    /// True for an item preparation (category 9 start). Movement ends it before the server's
    /// interruption arrives; see [`advance_actor_pose`].
    item_preparation: bool,

    /// The Motion stages of a swing routine after its first, played in order. Each starts when its
    /// own `start` skeleton frames of the action have run, and replaces the clip before it.
    chain: [Option<ChainedClip>; 2],

    /// Skeleton frames this action has run, which `chain` starts are measured on.
    elapsed: f32,

    /// Whether a changed base pick ends this playback ([`FfxiRenderActor::begin_turn_motion`],
    /// [`FfxiRenderActor::begin_swing_motion`], [`FfxiRenderActor::begin_item_motion`]).
    yields_to_pick: bool,

    /// The unchanged base pick's replay leaves this playback alone; only a changed pick ends it
    /// ([`FfxiRenderActor::begin_item_motion`]).
    holds_through_replay: bool,

    /// Whether the pose of a newly applied status ends this playback
    /// ([`FfxiRenderActor::begin_spell_finish_motion`], [`FfxiRenderActor::begin_swing_motion`]).
    yields_to_status: bool,

    /// Whether a turn routine started this playback ([`FfxiRenderActor::begin_turn_motion`]).
    turn: bool,

    /// The server status byte when a motion with no routine end started
    /// ([`FfxiRenderActor::begin_unended_motion`]). `None` for every other playback.
    unended_from: Option<u8>,

    /// An emote motion, which a sit-down or stand-up ends once it has been drawn.
    ends_on_sit_change: bool,
    drawn: bool,

    /// The running routine whose Motion stage started this playback
    /// ([`FfxiRenderActor::tag_action_routine`]). `None` when no routine did.
    routine: Option<[u8; 4]>,
}

/// One later Motion stage of a routine that plays several clips in a row.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ChainedClip {
    start: f32,
    /// The clip is fitted to the stage's duration ([`fitted_loop_rate`]).
    stage: StageMotion,
    /// The speed of the round this swing belongs to, as for [`FfxiRenderActor::speed_up_action`].
    speed: f32,
}

/// The later Motion stages of a swing routine, for [`ActionPlayback::chain`]. A model whose
/// swing routine authors a clip each for the first, second and back part of the swing (surveyor
/// `atf?`, `ats?`, `atb?`: the reference plays each once, in order) plays all of them. Stages of a
/// random block are alternatives and are left out, as are stages that repeat the clip before
/// them. A routine has at most two later stages in the models surveyed; extra ones are dropped.
fn routine_motion_chain(
    routines: &HashMap<DatId, Scheduler>,
    routine: DatId,
    clip_id: DatId,
) -> [Option<ChainedClip>; 2] {
    let mut chain = [None; 2];
    let Some(sched) = routines.get(&routine) else {
        return chain;
    };
    let mut previous = clip_id;
    let mut slots = chain.iter_mut();
    for t in sched
        .stages
        .iter()
        .filter(|t| t.stage.kind == StageKind::Motion && t.stage.random_group.is_none())
        .skip(1)
    {
        let stage = StageMotion::new(&t.stage);
        if stage.clip == previous {
            continue;
        }
        let Some(slot) = slots.next() else { break };
        *slot = Some(ChainedClip {
            start: t.frame as f32 / kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR,
            stage,
            speed: 1.0,
        });
        previous = stage.clip;
    }
    chain
}

/// The rate that fits one pass of `clip` into a `stage_duration` routine-frame stage, or `None`
/// for a stage with no duration or a model without the clip.
fn fitted_clip_rate(
    battle_clips: &[SkeletonAnimation],
    animations: &[SkeletonAnimation],
    clip: DatId,
    stage_duration: f32,
) -> Option<f32> {
    battle_clips
        .iter()
        .chain(animations)
        .find(|a| a.id.parameterized_match(&clip))
        .and_then(|a| fitted_loop_rate(a, stage_duration))
}

/// The later swing stages, the countdown and the play rate of an action routine whose first
/// Motion stage is `stage`. Each stage of a swing is fitted to its duration, as every other stage
/// is ([`stage_pacing`]). An item preparation keeps its natural pace.
fn action_pacing(
    actor: &FfxiRenderActor,
    action_kind: u8,
    routine: DatId,
    stage: &StageMotion,
    looping: bool,
) -> ([Option<ChainedClip>; 2], f32, Option<f32>) {
    let clip_id = stage.clip;
    let len = rest_clip_len_frames(&actor.battle_clips, clip_id)
        .max(rest_clip_len_frames(&actor.animations, clip_id));
    let remaining = if looping {
        CAST_TIMEOUT_FRAMES
    } else {
        len.max(1.0)
    };
    match action_kind {
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK if !looping => {
            let (remaining, rate) = stage_pacing(
                &actor.battle_clips,
                &actor.animations,
                stage,
                false,
                remaining,
            );
            let chain = match rate {
                Some(_) => routine_motion_chain(&actor.routines, routine, clip_id),
                None => [None; 2],
            };
            (chain, remaining, rate)
        }
        ffxi_proto::melee::CATEGORY_BASIC_ATTACK | ffxi_proto::melee::CATEGORY_ITEM_START => {
            ([None; 2], remaining, None)
        }
        _ => {
            let (remaining, rate) = stage_pacing(
                &actor.battle_clips,
                &actor.animations,
                stage,
                looping,
                remaining,
            );
            ([None; 2], remaining, rate)
        }
    }
}

/// The countdown and play rate of an action routine's Motion stage: one loop of its clip fits the
/// stage duration, as the reference plays it
/// (docs/ranged-attack-motion-observations.json `stage_rate`). A stage with no duration, or a
/// model without the clip, keeps the natural pace and `natural_remaining`. A looping pose keeps
/// `natural_remaining` too: it is a timeout.
fn stage_pacing(
    battle_clips: &[SkeletonAnimation],
    animations: &[SkeletonAnimation],
    stage: &StageMotion,
    looping: bool,
    natural_remaining: f32,
) -> (f32, Option<f32>) {
    let rate = fitted_clip_rate(battle_clips, animations, stage.clip, stage.duration);
    let remaining = match rate {
        Some(_) if !looping => (stage.duration * 0.5).max(1.0),
        _ => natural_remaining,
    };
    (remaining, rate)
}

impl ActionPlayback {
    /// Hands the pose to a later stage of the routine, which blends over its own times.
    fn take_stage(&mut self, stage: StageMotion) {
        self.clip_id = stage.clip;
        self.transition_in = stage.blend.incoming.whole_frames();
        self.transition_out = stage.blend.outgoing.whole_frames();
    }

    /// Whether this playback outlives its own clip and so needs the action's resolution or
    /// interrupt to end it. A wind-up with a settled stage still pending counts: it is one
    /// frame away from the hold.
    fn held(&self) -> bool {
        self.looping || self.settle.is_some()
    }

    /// A Motion stage with a loop count of 0 (`hold_unlimited`): no
    /// countdown ends it.
    fn unlimited(&self) -> bool {
        self.remaining.is_infinite()
    }

    /// Ends the motion in place, so that the next pose pass hands its layers to the base pick.
    fn end_now(&mut self) {
        self.remaining = 0.0;
        self.looping = false;
        self.num_loops = None;
        self.settle = None;
        self.chain = [None; 2];
    }
}

/// The passes an emote motion has to start in: its routine's Motion stage runs on the frame it is
/// queued or the next one, and a routine with no motion for the model never does.
const EMOTE_BEFORE_SIT_CHANGE_PASSES: u8 = 3;

#[derive(Clone, Copy, PartialEq)]
enum RestPlayback {
    Inactive,

    Starting {
        kind: RestKind,
        remaining: f32,
    },

    Looping {
        kind: RestKind,
    },

    Stopping {
        kind: RestKind,
        remaining: f32,
    },

    /// The stand-up clip has ended and keeps the pose until the movement it released starts.
    Stood {
        kind: RestKind,
    },
}

impl RestPlayback {
    /// Whether an actor in this phase that wants `desired` starts to kneel or to sit.
    fn sits_down_for(self, desired: RestKind) -> bool {
        matches!(desired, RestKind::Sit | RestKind::Heal)
            && match self {
                Self::Starting { kind, .. } | Self::Looping { kind } => kind != desired,
                Self::Inactive | Self::Stopping { .. } | Self::Stood { .. } => true,
            }
    }
}

impl LoadedActor {
    /// Rebuilds admission from every loaded part, before visibility or occlusion filtering.
    pub fn motion_admission(&self) -> Result<MotionAdmission, MotionAdmissionError> {
        MotionAdmission::from_resources(&self.skeleton, &self.skel_meshes)
    }

    /// The model's Info, merged over every Info chunk of its primary DAT (None for mounts and
    /// any DAT without an Info section).
    pub fn cib(&self) -> Option<&Cib> {
        self.cib.as_ref()
    }

    /// The near-camera fade range of this model drawn at `scale`.
    pub fn near_camera_fade_range(
        &self,
        scale: f32,
    ) -> crate::near_camera_fade::NearCameraFadeRange {
        crate::near_camera_fade::NearCameraFadeRange::for_model(
            self.blur_chunk,
            crate::scene::ContactSizeLocator::from_skeleton(&self.skeleton, scale),
        )
    }

    fn all_animations(&self) -> Arc<Vec<SkeletonAnimation>> {
        Arc::clone(&self.animations)
    }

    pub fn all_battle_clips(&self) -> Arc<Vec<SkeletonAnimation>> {
        Arc::clone(&self.battle_clips)
    }

    /// The actor's own-DAT routine table. Public for the offline harnesses (the rabbit
    /// tester verifies a model actually ships `bti0` before asserting on its limb clip).
    pub fn all_routines(&self) -> Arc<HashMap<DatId, Scheduler>> {
        Arc::clone(&self.routines)
    }

    pub fn bind_pose_bounds(&self, facing_dir: f32, scale: f32) -> Option<(Vec3, Vec3)> {
        let pose = pose_world(
            &self.skeleton,
            |_| None,
            RootTransform {
                facing_dir,
                tilt: Quat::IDENTITY,
                scale: Vec3::splat(scale),
            },
            &[],
        );
        let basis = ffxi_to_bevy_basis();
        let joint_count = self.skeleton.joints.len();
        let hidden = HiddenParts::of(&self.skel_meshes);

        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        let mut any = false;
        for skel_mesh in &self.skel_meshes {
            for buffer in &skel_mesh.meshes {
                if buffer.vertices.is_empty() || hidden.hides(buffer) {
                    continue;
                }
                for v in &buffer.vertices {
                    let w = v.joint0_weight;
                    let j0 = clamp_joint(v.joint_index0, joint_count) as usize;
                    let j1 = clamp_joint(v.joint_index1, joint_count) as usize;
                    let m0 = pose.get(j0).copied().unwrap_or(Mat4::IDENTITY);
                    let m1 = pose.get(j1).copied().unwrap_or(Mat4::IDENTITY);
                    let p = m0 * Vec4::new(v.p0[0], v.p0[1], v.p0[2], w)
                        + m1 * Vec4::new(v.p1[0], v.p1[1], v.p1[2], 1.0 - w);
                    let wp = basis * p.truncate();
                    lo = lo.min(wp);
                    hi = hi.max(wp);
                    any = true;
                }
            }
        }
        any.then_some((lo, hi))
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_loaded_actor(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<FfxiSkinnedMaterial>,
    material_cache: &mut FfxiSkinnedMaterialCache,
    registry: &mut FfxiSkinRegistry,
    images: &mut Assets<Image>,
    loaded: &LoadedActor,
    world_pos: Vec3,
    facing_dir: f32,
    scale: f32,
    q: kuluu_render_gfx::zone_texture::TextureQuality,
) -> Entity {
    let (texture_names, cpu_images) = split_actor_textures(loaded.textures.clone(), q);
    let parts = prepare_actor_parts(loaded, texture_names, facing_dir, scale);
    let mesh_handles = add_part_meshes(&parts, meshes);
    let image_handles: Vec<Handle<Image>> =
        cpu_images.into_iter().map(|img| images.add(img)).collect();
    let skin_slot = registry.alloc_skin();
    registry.skin_mut(skin_slot).joints = parts.bind_joints.clone();

    let actor_root = commands
        .spawn((
            Transform {
                translation: world_pos,
                rotation: ffxi_to_bevy_basis(),
                scale: Vec3::ONE,
            },
            GlobalTransform::default(),
            Visibility::default(),
            FfxiSkinSlot(skin_slot),
        ))
        .id();

    let instance_slots = build_actor_children(
        commands,
        &mesh_handles,
        &image_handles,
        materials,
        material_cache,
        registry,
        &parts,
        actor_root,
        skin_slot,
    );

    commands.entity(actor_root).insert(make_render_actor(
        loaded,
        skin_slot,
        instance_slots,
        0,
        facing_dir,
        scale,
    ));
    insert_auto_run_effects(commands, actor_root, loaded);

    actor_root
}

// research/xim Actor.kt createFrom — auto-run generators start at model-ready.
fn insert_auto_run_effects(commands: &mut Commands, actor_root: Entity, loaded: &LoadedActor) {
    if has_auto_run_effects(&loaded.action_assets) {
        commands
            .entity(actor_root)
            .insert(kuluu_render_gfx::action_assets::ActorAutoRunEffects {
                assets: Arc::clone(&loaded.action_assets),
            });
    }
}

fn has_auto_run_effects(assets: &kuluu_render_gfx::action_assets::ActionAssets) -> bool {
    assets.particle_defs.values().any(|d| d.auto_run)
        || assets.distortion_defs.values().any(|d| d.auto_run)
        || assets.sound_defs.values().any(|d| d.auto_run)
}

#[derive(Component)]
pub struct FfxiActorMeshChild;

#[derive(Component)]
pub struct ActorMeshJointBounds {
    skin_slot: u32,
    joint_aabbs: Arc<[JointLocalAabb]>,
}

#[allow(clippy::too_many_arguments)]
fn build_actor_children(
    commands: &mut Commands,
    mesh_handles: &[Handle<Mesh>],
    image_handles: &[Handle<Image>],
    materials: &mut Assets<FfxiSkinnedMaterial>,
    material_cache: &mut FfxiSkinnedMaterialCache,
    registry: &mut FfxiSkinRegistry,
    parts: &PreparedParts,
    actor_root: Entity,
    skin_slot: u32,
) -> Vec<u32> {
    let mut by_full: std::collections::HashMap<String, Handle<Image>> =
        std::collections::HashMap::with_capacity(image_handles.len());
    let mut by_local: std::collections::HashMap<String, Handle<Image>> =
        std::collections::HashMap::with_capacity(image_handles.len());
    let mut by_trimmed: std::collections::HashMap<String, Handle<Image>> =
        std::collections::HashMap::with_capacity(image_handles.len());
    for (name, handle) in parts.texture_names.iter().zip(image_handles) {
        let trimmed = name.trim_end_matches(['\0', ' ']).to_string();
        if !trimmed.is_empty() {
            by_trimmed.entry(trimmed).or_insert(handle.clone());
        }
        let key = TextureKey::from_full(name);
        if key.local_name.is_empty() {
            continue;
        }
        by_full.entry(key.full_key()).or_insert(handle.clone());
        by_local.entry(key.local_name).or_insert(handle.clone());
    }
    let resolve_texture = |name: &str| -> Option<Handle<Image>> {
        let key = TextureKey::from_full(name);
        by_full
            .get(&key.full_key())
            .or_else(|| by_local.get(&key.local_name))
            .or_else(|| by_trimmed.get(name.trim_end_matches(['\0', ' '])))
            .cloned()
    };

    let mut instance_slots = Vec::new();

    for (built, mesh_handle) in parts.skel_built.iter().zip(mesh_handles) {
        let untextured = is_blank_texture(&built.texture_name);
        let tex_handle = if untextured {
            None
        } else {
            resolve_texture(&built.texture_name)
        };
        let has_texture = if tex_handle.is_some() { 1.0 } else { 0.0 };

        let reflection_texture = match built.reflection.mode {
            ReflectionMode::None => None,
            ReflectionMode::Cube => material_cache.highlight().cloned(),
            ReflectionMode::SphereMap => parts
                .evev_texture
                .and_then(|index| image_handles.get(index).cloned()),
        };
        let reflection = if reflection_texture.is_some() {
            built.reflection
        } else {
            BlockReflection::default()
        };
        let mat = material_cache.get_for_phase(
            BodyTextures {
                base: tex_handle,
                reflection: reflection_texture,
            },
            false,
            materials,
        );
        let instance_slot = registry.alloc_instance(FfxiInstance {
            flags: Vec4::new(has_texture, 0.0, 0.0, 0.0),
            tint: built.tint,
            skin_slot,
            reveal: 1.0,
            opacity: 1.0,
            texture_alpha_test: if built.texture_alpha_test { 1.0 } else { 0.0 },
            ambient_from_material: 1.0,
            composite_gain: 0.0,
            light_multiplier: built.light_multiplier,
            reflection_mode: reflection.mode.shader_value(),
            reflection_strength: reflection.strength,
            ..default()
        });
        instance_slots.push(instance_slot);

        let child = commands
            .spawn((
                Mesh3d(mesh_handle.clone()),
                MeshMaterial3d(mat),
                MeshTag::new(instance_slot),
                FfxiInstanceSlot(instance_slot),
                Transform::default(),
                FfxiActorMeshChild,
                ChildOf(actor_root),
            ))
            .id();
        if let Some(slot) = built.model_slot {
            commands
                .entity(child)
                .insert(crate::model_slot_visibility::ActorModelSlot(slot));
        }
        if let Some(cloth) = &built.cloth {
            commands
                .entity(child)
                .insert(crate::actor_cloth::ActorCloth::new(
                    Arc::clone(cloth),
                    skin_slot,
                ));
        }
        if let Some(aabb) = entity_aabb_from_joints(&parts.bind_joints, &built.joint_aabbs) {
            commands.entity(child).insert((
                aabb,
                ActorMeshJointBounds {
                    skin_slot,
                    joint_aabbs: Arc::clone(&built.joint_aabbs),
                },
                NoAutoAabb,
            ));
        }
    }

    instance_slots
}

// Cost/benefit tuning, not a derived value: at 50m (50° vFOV) a character's
// ground shadow is a foreshortened ~20px smudge, but its submeshes still cost
// full draw-call encode in every shadow cascade — a populated Jeuno at Ultra
// measured 33fps from exactly that (kuluu-06jb). The hysteresis band keeps
// actors at the boundary from thrashing archetype moves every frame.
const CHARACTER_SHADOW_CAST_MAX_DISTANCE: f32 = 50.0;
const CHARACTER_SHADOW_CAST_HYSTERESIS: f32 = 5.0;

fn shadow_cast_wanted(cast_enabled: bool, currently_blocked: bool, dist_to_camera: f32) -> bool {
    if !cast_enabled {
        return false;
    }
    let threshold = if currently_blocked {
        CHARACTER_SHADOW_CAST_MAX_DISTANCE - CHARACTER_SHADOW_CAST_HYSTERESIS
    } else {
        CHARACTER_SHADOW_CAST_MAX_DISTANCE + CHARACTER_SHADOW_CAST_HYSTERESIS
    };
    dist_to_camera < threshold
}

// Runs every frame: the camera moves, so an actor's cast/no-cast state can flip
// without any settings change. Commands are only issued on state flips.
pub fn apply_character_shadow_cast(
    levers: kuluu_render_gfx::graphics::enhanced::GraphicsLevers,
    mut commands: Commands,
    q_cam: Query<&GlobalTransform, With<kuluu_render_core::view_camera::OperatorCamera>>,
    q_all: Query<
        (Entity, &GlobalTransform, Has<bevy::light::NotShadowCaster>),
        With<FfxiActorMeshChild>,
    >,
) {
    let cam_pos = q_cam.iter().next().map(|t| t.translation());
    let cast_enabled = levers.actors_cast_shadows();
    for (e, tf, blocked) in &q_all {
        let want_cast = cam_pos.is_some_and(|cam| {
            shadow_cast_wanted(cast_enabled, blocked, tf.translation().distance(cam))
        });
        if want_cast == blocked {
            let mut ec = commands.entity(e);
            if want_cast {
                ec.remove::<bevy::light::NotShadowCaster>();
            } else {
                ec.insert(bevy::light::NotShadowCaster);
            }
        }
    }
}

// Mirrors bevy_camera-0.19.0/src/visibility/mod.rs:594-625
// (update_skinned_mesh_bounds), which cannot see the MeshTag/storage-buffer
// skinning path; registered in VisibilitySystems::CalculateBounds so
// CheckVisibility frustum-culls posed actors instead of drawing every submesh.
pub fn update_actor_mesh_aabbs(
    registry: Res<FfxiSkinRegistry>,
    mut q: Query<(&mut Aabb, &ActorMeshJointBounds)>,
) {
    q.par_iter_mut().for_each(|(mut aabb, bounds)| {
        if let Some(next) =
            entity_aabb_from_joints(&registry.skin(bounds.skin_slot).joints, &bounds.joint_aabbs)
        {
            *aabb = next;
        }
    });
}

/// `pub` so the offline harnesses (and the rabbit tester's integration test) can build a render
/// actor straight from a LoadedActor without the mesh/material pipeline.
pub fn make_render_actor(
    loaded: &LoadedActor,
    skin_slot: u32,
    instance_slots: Vec<u32>,
    world_id: u32,
    facing_dir: f32,
    scale: f32,
) -> FfxiRenderActor {
    let mut pose_work = PoseScratch::default();
    // Seed graph failure status before stopped or unadvanced actors can publish meshes.
    let _ = ffxi_actor::skeleton_instance::pose_world_into(
        &mut Vec::new(),
        &mut pose_work,
        &loaded.skeleton,
        |_| None,
        RootTransform::identity(),
        &[],
    );
    FfxiRenderActor {
        skeleton: loaded.skeleton.clone(),
        animations: loaded.all_animations(),
        battle_clips: loaded.all_battle_clips(),
        routines: loaded.all_routines(),
        swing_order: Arc::clone(&loaded.swing_order),
        mount_dismount: loaded.mount_dismount.clone(),
        server_search: loaded.server_search.clone(),
        action_assets: Arc::clone(&loaded.action_assets),
        rejected_clips: loaded.rejected_clips.clone(),
        rejected_routines: loaded.rejected_routines.clone(),
        model_dat: loaded.model_dat.clone(),
        chocobo_race: loaded.chocobo_race,
        mount_seats: loaded.mount_seats,
        seat_name_rise: None,
        mount_clip_rate: crate::mount_scale::ridden_clip_rate(
            world_id,
            loaded.mount_seats.is_some(),
            loaded.cib,
        ),
        coordinator: SkeletonAnimationCoordinator::new(),
        motion_roles_started: false,
        motion_admission: loaded.motion_admission(),
        prepared_motion: None,
        prepared_publication: None,
        prepared_error: None,
        baseline_rejection: None,
        motion_producer: crate::actor_pose::MotionProducer::Native,
        baseline_motion: Default::default(),
        skin_slot,
        instance_slots,
        pose_schedule: Default::default(),
        inputs: ActorAnimInputs::default(),
        presentation_playback: None,
        world_id,
        facing_dir,
        scale,
        ground: GroundFollow::default(),
        event_rotation: Quat::IDENTITY,
        movement_type: loaded
            .cib
            .map(|c| c.movement_type)
            .unwrap_or(MovementType::Unset),
        body_armour_waist: loaded
            .body_waist
            .or(loaded.cib.map(|c| c.body_armour_waist))
            .unwrap_or(0),
        waist_role_closed: loaded
            .body_waist
            .or(loaded.cib.map(|c| c.body_armour_waist))
            == Some(0),
        primary_footstep: loaded.cib.map(|c| (c.footstep_material, c.footstep_size)),
        current_clip: None,
        motion_slot: MotionSlot::Unrequested,
        locomotion_starts: 0,
        registered_slots: [None; 8],
        pending_idle_registrations: [None; 8],
        rest_phase: RestPlayback::Inactive,
        emote_before_sit_change: None,
        emote_motion_due: false,
        death_phase: actor_state::DeathPhase::Unobserved,
        corpse_hold: None,
        event_hold: false,
        event_motion: None,
        keeps_motion_ends: false,
        drives_camera: false,
        idle_blend: None,
        routine_corpse: false,
        seen_alive: false,
        bodiless_corpse: false,
        routine_stance_gates_waist: false,
        death_deferred: false,
        deferred_action_slot: None,
        death_holds_action: false,
        dead_motion_by_mode: [None; 4],
        dead_effect_by_mode: [None; 4],
        engage: EngageMachine::NotEngaged,
        engage_overlay_progress: Default::default(),
        turn_into_draw: Default::default(),
        turn_due: false,
        engage_observed: false,
        observed_battle: Default::default(),
        battle_routine_due: None,
        knockback: None,
        action: None,
        base_pick: None,
        base_replay: Default::default(),
        event_idle: None,
        event_hand_back: false,
        action_clips: Vec::new(),
        head_look: HeadLook::of_new_model(),
        event_head_look: EventHeadLook::default(),
        locked_on: false,
        skeleton_authority: SkeletonAuthority::of(&loaded.skeleton),
        side_step_latch: actor_state::SideStepFlipLatch::default(),
        wire_animation: ffxi_proto::decode::animation::NONE,
        blink: BlinkTimer::new(world_id),
        idle_pick: IdlePick::new(world_id),
        mouth: MouthTalk::default(),
        mouth_tag: mouth_talk::DEFAULT_MOUTH_TAG,
        anim_modes: ActorAnimModes::default(),
        look_at_tasks: Vec::new(),
        look_at_visibility_word: 0,
        last_clip: None,
        last_frame: 0.0,
        world_pose: Vec::new(),
        pose_work,
        pose_policy: PosePolicy::ACTOR_BASELINE,
        pose_scratch: BonePoseScratch::new(),
        weapon_handles: loaded.weapon_handles.clone(),
        weapon_holds: WeaponHolds::default(),
        engage_routines: loaded.engage_routines,
        weapon_effects: loaded.weapon_effects.clone(),
        ranged_info: loaded.ranged_info,
        point_light_selection: None,
        area_light: Default::default(),
        last_ground: Default::default(),
        shadow_point_light: None,
        shadow_lamp: None,
        fixed_light: loaded.fixed_light,
        outline: loaded.outline.clone(),
    }
}

/// A LoadedActor with no model data behind it: the given skeleton and empty
/// clip/routine sets. The test constructors share it.
fn empty_loaded_actor(skeleton: Skeleton, cib: Option<Cib>) -> LoadedActor {
    LoadedActor {
        skeleton: Arc::new(skeleton),
        skel_meshes: Vec::new(),
        textures: Vec::new(),
        animations: Arc::default(),
        battle_clips: Arc::default(),
        routines: Arc::default(),
        action_assets: Arc::default(),
        rejected_clips: Vec::new(),
        rejected_routines: Vec::new(),
        model_dat: String::new(),
        chocobo_race: None,
        mount_seats: None,
        cib,
        body_waist: None,
        fixed_light: None,
        outline: None,
        blur_chunk: false,
        weapon_handles: Vec::new(),
        engage_routines: EngageRoutines::default(),
        weapon_effects: Default::default(),
        ranged_info: None,
        swing_order: Default::default(),
        mount_dismount: None,
        server_search: ServerSearch::default(),
        weapon_mesh_slots: Default::default(),
        plate_reference: ffxi_dat::scheduler::DEFAULT_PLATE_REFERENCE,
        collision_spheres: Vec::new(),
    }
}

/// The four animation-mode families a routine can switch (`ffxi_dat::scheduler::AnimModeSlot`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ActorAnimModes {
    battle: u8,
    idle: u8,
    walking: u8,
    running: u8,
}

impl ActorAnimModes {
    /// Applies one `AnimationMode` stage to the slot it names.
    pub fn set(&mut self, slot: ffxi_dat::scheduler::AnimModeSlot, variant: u8) {
        match slot {
            ffxi_dat::scheduler::AnimModeSlot::Battle => self.battle = variant,
            ffxi_dat::scheduler::AnimModeSlot::Idle => self.idle = variant,
            ffxi_dat::scheduler::AnimModeSlot::Walking => self.walking = variant,
            ffxi_dat::scheduler::AnimModeSlot::Running => self.running = variant,
        }
    }

    pub fn idle(&self) -> u8 {
        self.idle
    }
}

/// A no-model render actor with a chosen world id: cross-crate test seams
/// (kuluu's movement-gate tests) spawn one and read its engage state.
pub fn render_actor_stub(world_id: u32) -> FfxiRenderActor {
    let skeleton = Skeleton {
        id: DatId::from_str("test"),
        joints: Vec::new(),
        references: Vec::new(),
        bounding_boxes: Vec::new(),
        look_at_limits: Vec::new(),
    };
    make_render_actor(
        &empty_loaded_actor(skeleton, None),
        0,
        Vec::new(),
        world_id,
        0.0,
        1.0,
    )
}

/// A render actor with no model behind it, whose parts own `instance_slots`.
#[cfg(test)]
pub(crate) fn render_actor_with_outline_for_test(
    instance_slots: Vec<u32>,
    outline: Option<ModelOutline>,
) -> FfxiRenderActor {
    let skeleton = Skeleton {
        id: DatId::from_str("0000"),
        joints: Vec::new(),
        references: Vec::new(),
        bounding_boxes: Vec::new(),
        look_at_limits: Vec::new(),
    };
    let loaded = LoadedActor {
        outline: outline.map(Arc::new),
        ..empty_loaded_actor(skeleton, None)
    };
    make_render_actor(&loaded, 0, instance_slots, 0, 0.0, 1.0)
}

/// A render actor with no model behind it, carrying an explicit Cib Info movement byte, for the
/// remote-grounding test that gates on MovementType and needs nothing else.
#[cfg(test)]
pub(crate) fn render_actor_with_movement_for_test(
    skeleton: Skeleton,
    world_pose: Vec<Mat4>,
    movement_type: MovementType,
) -> FfxiRenderActor {
    let cib = Cib {
        movement_type,
        ..Cib::parse(*b"cib0", &[0u8; ffxi_dat::cib::CIB_LEN]).unwrap()
    };
    let loaded = empty_loaded_actor(skeleton, Some(cib));
    FfxiRenderActor {
        world_pose,
        ..make_render_actor(&loaded, 0, Vec::new(), 0, 0.0, 1.0)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_live_actor(
    commands: &mut Commands,
    mesh_handles: &[Handle<Mesh>],
    image_handles: &[Handle<Image>],
    materials: &mut Assets<FfxiSkinnedMaterial>,
    material_cache: &mut FfxiSkinnedMaterialCache,
    registry: &mut FfxiSkinRegistry,
    prepared: &PreparedActor,
    wire_entity: Entity,
    world_id: u32,
    scale: f32,
) -> Entity {
    commands.entity(wire_entity).insert((
        crate::scene::NameplateLocator::from_skeleton_with_plate_reference(
            &prepared.loaded.skeleton,
            scale,
            prepared.loaded.plate_reference,
        ),
        crate::scene::StandingCameraLocator::from_skeleton(&prepared.loaded.skeleton, scale),
        crate::scene::ContactSizeLocator::from_skeleton(&prepared.loaded.skeleton, scale),
        prepared.loaded.near_camera_fade_range(scale),
        crate::scene::ShadowCaster::from_skeleton(&prepared.loaded.skeleton, scale)
            .with_triangles(prepared.parts.triangle_count()),
    ));
    let facing_dir = 0.0;

    let skin_slot = registry.alloc_skin();
    registry.skin_mut(skin_slot).joints = prepared.parts.bind_joints.clone();

    let actor_root = commands
        .spawn((
            Transform {
                translation: Vec3::ZERO,
                rotation: ffxi_to_bevy_basis(),
                scale: Vec3::ONE,
            },
            GlobalTransform::default(),
            Visibility::default(),
            FfxiSkinSlot(skin_slot),
            ChildOf(wire_entity),
        ))
        .id();

    let instance_slots = build_actor_children(
        commands,
        mesh_handles,
        image_handles,
        materials,
        material_cache,
        registry,
        &prepared.parts,
        actor_root,
        skin_slot,
    );

    commands.entity(actor_root).insert(make_render_actor(
        &prepared.loaded,
        skin_slot,
        instance_slots,
        world_id,
        facing_dir,
        scale,
    ));
    insert_auto_run_effects(commands, actor_root, &prepared.loaded);

    actor_root
}

/// Moves the nameplate of a joint-anchored actor with its posed joint.
///
/// The Mhaura sign's Galka stands off the root only in the animated pose, so the bind offset
/// [`NameplateLocator::from_skeleton`] starts with lands on the board axis.
pub fn track_joint_nameplate_offsets(
    mut locators: Query<(&mut crate::scene::NameplateLocator, &FfxiRenderRoot)>,
    actors: Query<&FfxiRenderActor>,
) {
    for (mut locator, root) in &mut locators {
        let Ok(actor) = actors.get(root.0) else {
            continue;
        };
        let seat_shift = actor
            .world_pose()
            .first()
            .filter(|_| actor.seat_name_rise.is_some())
            .map_or(Vec3::ZERO, |root| {
                Vec3::new(root.w_axis.x, -root.w_axis.y, -root.w_axis.z)
            });
        if seat_shift.is_finite() && locator.seat_shift != seat_shift {
            locator.seat_shift = seat_shift;
        }
        let name_rise = actor
            .seat_name_rise
            .unwrap_or(kuluu_render_core::nameplate_locator::MOUNTED_ANCHOR_RISE);
        if locator.name_rise != name_rise {
            locator.name_rise = name_rise;
        }
        if let Some(mut reference) = locator.plate_reference {
            if let Some(pose) = actor.world_pose().get(reference.joint) {
                let p = pose.transform_point3(reference.local);
                let offset = Vec3::new(p.x, -p.y, -p.z);
                if offset.is_finite() && reference.offset != offset {
                    reference.offset = offset;
                    locator.plate_reference = Some(reference);
                }
            }
        }
        let Some(joint) = locator.anchor_joint else {
            continue;
        };
        let Some(pose) = actor.world_pose().get(joint) else {
            continue;
        };
        let p = pose.w_axis.truncate();
        let offset = Vec3::new(p.x, -p.y, -p.z)
            + Vec3::Y * crate::scene::JOINT_NAMEPLATE_RISE * locator.model_scale;
        if offset.is_finite() && locator.offset != Some(offset) {
            locator.offset = Some(offset);
        }
    }
}

/// Rebuilds an actor texture through the zone path's mip/anisotropic builder. Alpha is left
/// at the stored DAT scale (the zone alpha remap does not apply to actors; the skinned shader
/// applies the stage gains), so only filtering changes, following the GUI Texture Filtering setting like the zone/MMB paths.
/// Nothing reads actor texels back on the CPU, and a Texture Filtering change reloads the look
/// through `ActorPrepKey` rather than patching the asset, so the main-world copy is dropped at
/// upload (`RenderAssetUsages::RENDER_WORLD`).
///
/// The reference draws every skinned actor mesh with clamp addressing on both axes
/// (docs/actor-texture-clamp-and-weather-layers-implement-1462-w89-20261223.json). Mirrored
/// head halves put their midline at `u = 0`, so repeat addressing filters in the opposite
/// atlas column and draws a bright seam down the face.
fn decoded_texture_to_image(
    t: DecodedTexture,
    q: kuluu_render_gfx::zone_texture::TextureQuality,
) -> Image {
    let cutout = kuluu_render_gfx::zone_texture::has_cutout_alpha(&t);
    let mut img = kuluu_render_gfx::zone_texture::image_with_mips(
        t.stored_rgba(),
        t.width,
        t.height,
        q,
        cutout,
    );
    img.sampler = ImageSampler::Descriptor(actor_sampler_descriptor(q.anisotropy));
    img.asset_usage = RenderAssetUsages::RENDER_WORLD;
    img
}

fn actor_sampler_descriptor(anisotropy: u16) -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        address_mode_w: ImageAddressMode::ClampToEdge,
        ..kuluu_render_gfx::zone_texture::sampler_descriptor(anisotropy)
    }
}

/// Pose one actor outside the live snapshot path, for the offline render
/// harnesses. `mount` is what `tick_live_ffxi_actors` derives from the mount
/// actor's own pose; passing it here keeps the seat maths in one place.
pub fn advance_actor_pose_standalone(
    actor: &mut FfxiRenderActor,
    elapsed_frames: f32,
    mount: Option<MountAttach>,
) {
    advance_actor_pose(
        actor,
        elapsed_frames,
        crate::look_at_gates::LookState::IdleNoTarget,
        None,
        mount,
        false,
        None,
    );
}

/// Register this pose owner in `ActorMotionSystems::Pose` when using ordered motion providers.
pub fn tick_ffxi_render_actors(
    context: crate::actor_pose::ActorPoseContext,
    registry: ResMut<FfxiSkinRegistry>,
    actors: Query<&mut FfxiRenderActor>,
) {
    tick_untracked_actors(context, registry, actors);
}

/// Poses the actors of `q_actors` outside the live snapshot path.
fn tick_untracked_actors<F: bevy::ecs::query::QueryFilter>(
    context: crate::actor_pose::ActorPoseContext,
    mut registry: ResMut<FfxiSkinRegistry>,
    mut q_actors: Query<&mut FfxiRenderActor, F>,
) {
    let elapsed_frames = context.time.delta_secs() * FRAME_RATE;
    let policy = context.policy();
    let role_admission = context.role_admission();
    let producer = context.producer();
    let publication = context.publication();
    q_actors.par_iter_mut().for_each(|mut actor| {
        if let Err(error) = actor.configure_role_admission(role_admission) {
            tracing::error!(
                ?error,
                world_id = actor.world_id,
                "motion role profile is immutable; replace the actor to change it"
            );
            return;
        }
        actor.set_pose_policy(policy);
        actor.apply_motion_producer(producer);
        actor.prepared_publication = publication;
        advance_actor_pose(
            &mut actor,
            elapsed_frames,
            crate::look_at_gates::LookState::IdleNoTarget,
            None,
            None,
            false,
            None,
        );
    });
    for actor in &q_actors {
        publish_actor_pose(&mut registry, actor);
    }
}

fn publish_actor_pose(registry: &mut FfxiSkinRegistry, actor: &FfxiRenderActor) {
    if actor.pose_graph_error().is_some() {
        registry.set_skin_joints(
            actor.skin_slot,
            &[Mat4::IDENTITY; kuluu_render_gfx::skinned_ffxi_material::MAX_JOINTS],
        );
    } else {
        registry.set_skin_joints(actor.skin_slot, &actor.world_pose);
    }
}

/// Direct resolution of a requested clip id against the available sets: overlay first, then
/// primary, deduped by exact chunk id. No fallback here; an empty result is information (the
/// model ships no usable chunk for this parameterized id), and the caller decides what to do
/// with it.
fn pose_clip_matches<'a>(
    primary: &'a [SkeletonAnimation],
    overlay: impl Iterator<Item = &'a SkeletonAnimation> + Clone,
    id: DatId,
) -> Vec<&'a SkeletonAnimation> {
    let mut seen: std::collections::HashSet<DatId> = std::collections::HashSet::new();
    overlay
        .clone()
        .chain(primary.iter())
        .filter(|a| a.id.parameterized_match(&id) && seen.insert(a.id))
        .collect()
}

fn rest_clip_len_frames(animations: &[SkeletonAnimation], id: DatId) -> f32 {
    animations
        .iter()
        .filter(|a| a.id.parameterized_match(&id))
        .map(|a| a.length_in_frames())
        .fold(0.0_f32, f32::max)
}

/// Advances the rest state machine one frame. Only the middle (Loop) phase loops; In/Out are
/// one-shots that hold their last frame (looping them replays the kneel from frame 0 as the
/// character finishes standing up).
///
/// `await_move` keeps the stand-up pose after its end while a held movement key has not moved the
/// actor yet, so no idle starts between the stand-up and the run
/// (docs/motion-standup-turn-ready-paired-implement-084c-w422-20261225.json
/// `stand_up_by_movement_key`).
fn advance_rest_phase(
    phase: &mut RestPlayback,
    desired: RestKind,
    routines: &HashMap<DatId, Scheduler>,
    animations: &[SkeletonAnimation],
    elapsed_frames: f32,
    await_move: bool,
) -> Option<DatId> {
    use actor_state::RestPhase;

    let begin_in = |phase: &mut RestPlayback, kind: RestKind| {
        let id = actor_state::rest_animation_id_phase(kind, RestPhase::In).unwrap();
        *phase = RestPlayback::Starting {
            kind,
            remaining: rest_window(routines, animations, id),
        };
        Some(id)
    };

    let begin_out = |phase: &mut RestPlayback, kind: RestKind| {
        let id = actor_state::rest_animation_id_phase(kind, RestPhase::Out).unwrap();
        *phase = RestPlayback::Stopping {
            kind,
            remaining: rest_window(routines, animations, id),
        };
        Some(id)
    };

    match *phase {
        RestPlayback::Inactive => {
            if desired == RestKind::None {
                None
            } else {
                begin_in(phase, desired)
            }
        }
        RestPlayback::Starting { kind, remaining } => {
            if desired == RestKind::None {
                begin_out(phase, kind)
            } else if desired != kind {
                begin_in(phase, desired)
            } else {
                let remaining = remaining - elapsed_frames;
                if remaining <= 0.0 {
                    *phase = RestPlayback::Looping { kind };
                    actor_state::rest_animation_id_phase(kind, RestPhase::Loop)
                } else {
                    *phase = RestPlayback::Starting { kind, remaining };
                    actor_state::rest_animation_id_phase(kind, RestPhase::In)
                }
            }
        }
        RestPlayback::Looping { kind } => {
            if desired == RestKind::None {
                begin_out(phase, kind)
            } else if desired != kind {
                begin_in(phase, desired)
            } else {
                actor_state::rest_animation_id_phase(kind, RestPhase::Loop)
            }
        }
        RestPlayback::Stopping { kind, remaining } => {
            if desired == kind {
                begin_in(phase, kind)
            } else {
                let remaining = remaining - elapsed_frames;
                if remaining > 0.0 {
                    *phase = RestPlayback::Stopping { kind, remaining };
                    actor_state::rest_animation_id_phase(kind, RestPhase::Out)
                } else if await_move {
                    *phase = RestPlayback::Stood { kind };
                    actor_state::rest_animation_id_phase(kind, RestPhase::Out)
                } else {
                    *phase = RestPlayback::Inactive;
                    None
                }
            }
        }
        RestPlayback::Stood { kind } => {
            if desired != RestKind::None {
                begin_in(phase, desired)
            } else if await_move {
                actor_state::rest_animation_id_phase(kind, RestPhase::Out)
            } else {
                *phase = RestPlayback::Inactive;
                None
            }
        }
    }
}

/// Why a requested routine yielded no motion clip. Each case gets its own CLIP_WARN reason so
/// the miss names itself instead of degrading to locomotion silently.
#[derive(Debug)]
enum RoutineMiss {
    /// No scheduler chunk with this name in the model's sets. Identified binary: a lookup that finds no routine
    /// starts nothing (docs/charts/effects-routine-on-unloaded-actor.md).
    NotFound,
    /// A chunk with this name was seen in the DAT walk but its parse was rejected; the parse
    /// reason itself lives on `LoadedActor.rejected_routines`.
    SeqLoadError,
    /// The routine parsed fine but carries no Motion stage.
    NoMotionStage,
}

/// `last_stage` picks which Motion stage the caller wants. Every `fsh<n>` routine carries two
/// (a wind-up and the pose it settles into; `fsh0` = `fh0?` cast then `fh1?` wait, `fsh1` =
/// `fh8?` set-the-hook then `fh2?` fight). A phase the client holds for an indefinite time has to
/// loop the settled stage; looping the wind-up instead replays the cast over and over.
fn routine_motion_lookup(
    routines: &HashMap<DatId, Scheduler>,
    rejected_routines: &[ffxi_dat::resource_dir::RejectedRoutine],
    routine: DatId,
    last_stage: bool,
) -> Result<Option<DatId>, RoutineMiss> {
    let Some(sched) = routines.get(&routine) else {
        return Err(if rejected_routines.iter().any(|r| r.name == routine.0) {
            RoutineMiss::SeqLoadError
        } else {
            RoutineMiss::NotFound
        });
    };
    let motion = if last_stage {
        sched
            .stages
            .iter()
            .rev()
            .find(|t| t.stage.kind == StageKind::Motion)
    } else {
        sched
            .stages
            .iter()
            .find(|t| t.stage.kind == StageKind::Motion)
    };
    match motion {
        Some(t) => Ok(Some(DatId::from_name(&t.stage.id))),
        None => Err(RoutineMiss::NoMotionStage),
    }
}

/// Whether `routine` names no Motion stage after its first one, so its lead motion is the pose
/// it ends in. A routine this model does not ship counts as ending on its lead motion.
fn routine_ends_on_lead_motion(routines: &HashMap<DatId, Scheduler>, routine: DatId) -> bool {
    routines.get(&routine).is_none_or(|sched| {
        let mut motions = sched
            .stages
            .iter()
            .filter(|t| t.stage.kind == StageKind::Motion)
            .map(|t| t.stage.id);
        let lead = motions.next();
        motions.all(|id| Some(id) == lead)
    })
}

/// Whether `clip` is named by a Motion stage of one of the fishing routines `fsh0` to `fsh9`.
fn is_fishing_routine_motion(routines: &HashMap<DatId, Scheduler>, clip: DatId) -> bool {
    (b'0'..=b'9').any(|digit| {
        routines
            .get(&DatId::from_name(&[b'f', b's', b'h', digit]))
            .is_some_and(|sched| {
                sched.stages.iter().any(|t| {
                    t.stage.kind == StageKind::Motion && DatId::from_name(&t.stage.id) == clip
                })
            })
    })
}

fn routine_motion_clip(
    routines: &HashMap<DatId, Scheduler>,
    rejected_routines: &[ffxi_dat::resource_dir::RejectedRoutine],
    routine: DatId,
) -> Option<DatId> {
    routine_motion_lookup(routines, rejected_routines, routine, false)
        .ok()
        .flatten()
}

/// CLIP_WARN for a requested routine that yielded no motion clip; the routine name stands in
/// for the clip field because there is no motion clip to name. As with `clip_miss`, the reason
/// stays in the dedupe key so two distinct misses on one pair both print.
fn routine_motion_miss(id: u32, name: &str, model: &str, routine: DatId, miss: &RoutineMiss) {
    let reason = match miss {
        RoutineMiss::NotFound => "routine_not_found",
        RoutineMiss::SeqLoadError => "routine_seq_load_error",
        RoutineMiss::NoMotionStage => "routine_no_motion_stage",
    };
    clip_warn_once(id, name, model, &routine, reason);
}

/// The `ded?` collapse clip and the routine-authored frames it plays for
/// before swapping to the held `cor?` corpse pose. Both are Motion stages of the
/// `dead` routine (`dat-routine-stages 7072 dead`: `ded?` dur=116 half-frames at
/// frame 0, `cor?` at frame 116), and the duration is per race - 68..156
/// half-frames across the seven PC skeletons - so it is read from the routine, not assumed.
fn death_collapse_clip(routines: &HashMap<DatId, Scheduler>) -> Option<(DatId, f32)> {
    let sched = routines.get(&actor_state::death_routine_id())?;
    let mut motions = sched
        .stages
        .iter()
        .filter(|t| t.stage.kind == StageKind::Motion);
    let collapse = motions.next()?;
    // SAFETY: a routine with a single Motion stage has no corpse pose to fall through to, so
    // the `?` turns it into no-collapse (None) rather than holding `ded?` forever.
    motions.next()?;
    Some((
        DatId::from_name(&collapse.stage.id),
        half_frames(collapse.stage.duration_u16()),
    ))
}

pub use ffxi_vocab::magic::CATEGORY_MAGIC_START as MAGIC_START_CATEGORY;

// The routine a ranged finish runs. It names the weapon's `ls??` shot through its
// equipment-motion stage (crate::ranged_motion).
const RANGED_FINISH_ROUTINE: &str = "shlg";

// vendor/server/src/map/enums/four_cc.h FourCC - SkillUse/ItemUse/RangedStart carry the
// routine's FourCC in BATTLE2 cmd_arg ("cate"/"cait"/"calg"); "sp??" is that category's
// interrupt. A payload that is not such a FourCC falls back to the category's hard-coded
// default (unverified against the reference). Category 8 keeps its spell-table suffix path for unknown payloads.
pub fn action_routine(
    action_kind: u8,
    cmd_arg: u32,
    cast_suffix: Option<&str>,
    animation: Option<u16>,
) -> Option<(DatId, bool)> {
    let fourcc = ffxi_vocab::magic::magic_start_routine(cmd_arg);
    Some(match action_kind {
        // BATTLE2's per-result `animation` picks the limb routine
        // (vendor/server/src/map/attack.h AttackAnimation): RightAttack→ati0 / LeftAttack→bti0 /
        // RightKick→cti0 / LeftKick→dti0. Absent or out-of-range values fall back to ati0, the
        // only swing every armed race base is known to carry.
        1 => (
            animation
                .and_then(ffxi_proto::melee::AttackAnimation::from_wire)
                .and_then(crate::melee_swing::swing_routine)
                .map(|name| DatId::from_name(&name))
                .unwrap_or_else(|| DatId::from_str("ati0")),
            false,
        ),

        7 | 9 | 10 | 12 => match fourcc.as_ref().filter(|m| !m.interrupt) {
            // A valid "ca??" start keeps its category's looping semantics
            // (vendor/server/src/map/enums/four_cc.h): the generic `cast`/`calg` loops its single
            // Motion stage until resolution, while `cate`/`cait` are authored as a wind-up plus a
            // settled stage and hold the second one instead (see `settle_motion_stage`).
            Some(m) => (DatId::from_name(&m.id), matches!(action_kind, 10 | 12)),
            None => match action_kind {
                7 => (DatId::from_str("cate"), false),
                9 => (DatId::from_str("cait"), false),
                10 => (DatId::from_str("cast"), true),
                _ => (DatId::from_str("calg"), true),
            },
        },

        MAGIC_START_CATEGORY => {
            let id = cast_suffix
                .map(|s| DatId::from_str(&format!("ca{s}")))
                .unwrap_or_else(|| DatId::from_str("cast"));
            (id, true)
        }

        ffxi_proto::melee::CATEGORY_RANGED_FINISH => {
            (DatId::from_str(RANGED_FINISH_ROUTINE), false)
        }

        _ => return None,
    })
}

/// The goals under which the reactor moves the player itself, so the self
/// pose reads the wire motion rather than the keys. The same set
/// the client's `snapshot_drives_movement` gates the movement
/// dispatch on: an engage goal never moves the player (`Reactor::handle_command`
/// forwards `Move` untouched while engaged), so its pose stays key-driven.
fn self_pose_follows_reactor(goal: Option<&kuluu_snapshot::ReactorGoal>) -> bool {
    matches!(
        goal,
        Some(
            kuluu_snapshot::ReactorGoal::Following { .. }
                | kuluu_snapshot::ReactorGoal::Pathing { .. }
                | kuluu_snapshot::ReactorGoal::Banking { .. }
        )
    )
}

/// The body's motion slots, legs, upper body and waist: retail's request walks these three when it drops
/// played-out one-shots (`FFXiMain.dll retail-2026-09` RVA 0xCDD10).
const BODY_SLOTS: usize = 3;

/// The waist's motion slot: the last digit of a waist clip's id (`run2`, `btl2`).
const WAIST_SLOT: u32 = 2;
/// The slot of the standing guard and parry clips in the waist/cloth blocks.
const STANDING_DEFEND_SLOT: u32 = 6;
const STANDING_DEFEND: [&str; 2] = ["gdi", "pyi"];

/// Let go of the slots a new selection names no clip for. A body slot left out keeps playing what it had:
/// retail adds the requested motion only to the slots that motion has a clip in (`FFXiMain.dll retail-2026-09`
/// RVA 0xCD540), and drops a played-out one-shot from a body slot left out only when the request covers slot 0
/// (RVA 0xCDCC5..0xCDD13, the one-shot test at RVA 0x1B360 taken before the request). A side step that ships
/// only an upper-body clip therefore leaves the legs and skirt on their own motion instead of on bind. An idle
/// selection lets go of every slot it leaves out: the battle idle ships no waist clip, so a waist kept from the
/// run would go on running under an actor standing still. Slots past the body are cleared.
fn release_uncovered_slots(
    coordinator: &mut SkeletonAnimationCoordinator,
    registered_slots: &mut [Option<(DatId, bool)>; 8],
    new_mask: u8,
    idle: bool,
) {
    let covers = |slot: usize| new_mask & (1 << slot) != 0;
    for (slot, reg) in registered_slots.iter_mut().enumerate() {
        let release = !covers(slot)
            && (idle
                || slot >= BODY_SLOTS
                || (covers(0) && coordinator.holds_finished_one_shot(slot)));
        if release {
            coordinator.clear_slot(slot);
            *reg = None;
        }
    }
}

/// Whether a selection can leave `slot` alone: it already holds this clip (id and set), still playing, so the
/// clip keeps its frame instead of restarting. Unverified lead for the anti-restart rule this stands in for:
/// a community implementation re-requests the movement clips on every update frame at low priority and keeps a
/// request for the current animation; no site in the identified binary was traced
/// (docs/reference-citation-actors-render-contracts.json). kuluu's selection pass clones its
/// clips, so object identity cannot carry that rule; the (id, set) tuple per slot is the equivalent. A
/// one-shot that has played out is asked for again.
fn slot_keeps_clip(
    coordinator: &SkeletonAnimationCoordinator,
    registered_slots: &[Option<(DatId, bool)>; 8],
    slot: usize,
    book: (DatId, bool),
) -> bool {
    coordinator.admitted_slot(book.0) == Some(slot)
        && registered_slots[slot] == Some(book)
        && !coordinator.holds_finished_one_shot(slot)
}

/// Re-issue the idle-family requests a slot declined, until each lands. The handover gate is
/// per-animator, so an overlay that has not finished its pass refuses the low-priority request and only
/// becomes eligible once it has pinned its last pose — one frame later than the selection that asked.
fn retry_idle_registrations(
    coordinator: &mut SkeletonAnimationCoordinator,
    animations: &[SkeletonAnimation],
    battle_clips: &[SkeletonAnimation],
    registered_slots: &mut [Option<(DatId, bool)>; 8],
    pending: &mut [Option<(DatId, bool)>; 8],
) {
    if std::env::var("KULUU_NO_RETRY").is_ok() {
        return;
    }
    for (slot, request) in pending.iter_mut().enumerate() {
        let Some(book) = *request else {
            continue;
        };
        if coordinator.admitted_slot(book.0) != Some(slot) {
            *request = None;
            continue;
        }
        let live = coordinator.animations[slot]
            .as_ref()
            .and_then(|a| a.current_animation.as_ref())
            .map(|c| c.animation.id);
        if live == Some(book.0) {
            registered_slots[slot] = Some(book);
            *request = None;
            continue;
        }
        let pool: &[SkeletonAnimation] = if book.1 { battle_clips } else { animations };
        let Some(clip) = pool.iter().find(|c| c.id == book.0).cloned() else {
            *request = None;
            continue;
        };
        if coordinator.register_idle_animation(clip, true) {
            registered_slots[slot] = Some(book);
            *request = None;
        }
    }
}

/// The draw/sheathe window runs until the draw or sheathe routine's ([`EngageRoutines`]) last
/// motion clip has played out, the routines it starts included ([`engage_window`]): each clip
/// the battle set's copy, or the base set's only when the battle set has none
/// (`select_pose_clips_layered` overlays the battle set first). Not the max of the two:
/// `rest_clip_len_frames` matches the `?` wild across every variant in a set, and the base PC
/// set holds draw clips for weapons not in hand.
fn advance_engage(
    machine: &mut EngageMachine,
    want_engaged: bool,
    engage_routines: EngageRoutines,
    routines: &HashMap<DatId, Scheduler>,
    battle_clips: &[SkeletonAnimation],
    animations: &[SkeletonAnimation],
    elapsed_frames: f32,
) -> actor_state::EngageAnimationState {
    use actor_state::EngageAnimationState as S;

    // A routine the model does not ship, or whose parse was rejected, is not in `routines` and plays nothing.
    let transition_len = |routine: DatId| -> f32 {
        engage_window(
            &engage_timeline(routine, routines, engage_routines),
            battle_clips,
            animations,
        )
    };

    match *machine {
        EngageMachine::NotEngaged => {
            if !want_engaged {
                return S::NotEngaged;
            }
            let len = transition_len(engage_routines.draw);
            if len > 0.0 {
                *machine = EngageMachine::Drawing { remaining: len };
                S::Engaging
            } else {
                *machine = EngageMachine::Engaged;
                S::Engaged
            }
        }
        EngageMachine::Drawing { remaining } => {
            if !want_engaged {
                let len = transition_len(engage_routines.sheathe);
                if len > 0.0 {
                    *machine = EngageMachine::Sheathing { remaining: len };
                    return S::Disengaging;
                }
                *machine = EngageMachine::NotEngaged;
                return S::NotEngaged;
            }
            let remaining = remaining - elapsed_frames;
            if remaining <= 0.0 {
                *machine = EngageMachine::Engaged;
                S::Engaged
            } else {
                *machine = EngageMachine::Drawing { remaining };
                S::Engaging
            }
        }
        EngageMachine::Engaged => {
            if want_engaged {
                return S::Engaged;
            }
            let len = transition_len(engage_routines.sheathe);
            if len > 0.0 {
                *machine = EngageMachine::Sheathing { remaining: len };
                S::Disengaging
            } else {
                *machine = EngageMachine::NotEngaged;
                S::NotEngaged
            }
        }
        EngageMachine::Sheathing { remaining } => {
            if want_engaged {
                let len = transition_len(engage_routines.draw);
                if len > 0.0 {
                    *machine = EngageMachine::Drawing { remaining: len };
                    return S::Engaging;
                }
                *machine = EngageMachine::Engaged;
                return S::Engaged;
            }
            let remaining = remaining - elapsed_frames;
            if remaining <= 0.0 {
                *machine = EngageMachine::NotEngaged;
                S::NotEngaged
            } else {
                *machine = EngageMachine::Sheathing { remaining };
                S::Disengaging
            }
        }
    }
}

/// Applies the first engage state a non-player actor is seen with at once: one first displayed already engaged holds
/// its weapons out and plays no draw clip and no draw sound, also after it returns to view range or the zone changes.
/// Later changes draw and sheathe. Player characters are not observed
/// (docs/monster-ready-pose-and-draw-paired-observations-implement-c399-w67-20261224.json).
fn settle_first_engage(actor: &mut FfxiRenderActor, engaged: bool) {
    if std::mem::replace(&mut actor.engage_observed, true) {
        return;
    }
    if engaged && actor.engage == EngageMachine::NotEngaged {
        actor.engage = EngageMachine::Engaged;
        actor.weapon_holds = WeaponHolds::drawn(engage_timeline(
            actor.engage_routines.draw,
            &actor.routines,
            actor.engage_routines,
        ));
    }
}

/// The engaged state the engage machine steps with: false while a turn leads into the draw ([`TurnIntoDraw`]).
fn engaged_after_turn(
    actor: &mut FfxiRenderActor,
    want_engaged: bool,
    knocked_out: bool,
    elapsed_frames: f32,
) -> bool {
    let turn_due = std::mem::take(&mut actor.turn_due) && want_engaged && actor.would_draw();
    actor.turn_into_draw = actor.turn_into_draw.step(
        actor.engage,
        want_engaged && !knocked_out,
        turn_due,
        elapsed_frames,
    );
    want_engaged && !matches!(actor.turn_into_draw, TurnIntoDraw::Leading { .. })
}

/// Steps the actor's engage machine, which a K.O. stops. A player that falls with its weapons
/// drawn keeps them in hand on the ground and plays no sheathe; a revive puts them back without
/// one (reference, sword in hand: kuluu-next-txo02). An unarmed one plays no sheathe either.
fn step_engage(
    actor: &mut FfxiRenderActor,
    want_engaged: bool,
    dead: bool,
    elapsed_frames: f32,
) -> actor_state::EngageAnimationState {
    let was_dead = actor.inputs.dead;
    if !actor.weapon_handles.is_empty() && actor.weapons_drawn() {
        if dead {
            actor.engage = EngageMachine::Engaged;
            return actor_state::EngageAnimationState::Engaged;
        }
        if was_dead && !want_engaged {
            actor.engage = EngageMachine::NotEngaged;
            actor.weapon_holds = WeaponHolds::default();
        }
    } else if dead {
        actor.engage = EngageMachine::NotEngaged;
        return actor_state::EngageAnimationState::NotEngaged;
    }
    advance_engage(
        &mut actor.engage,
        want_engaged,
        actor.engage_routines,
        &actor.routines,
        &actor.battle_clips,
        &actor.animations,
        elapsed_frames,
    )
}

/// The precedence tier that owns a frame's pose selection, walked in declaration order (death
/// collapse > action > engage overlay > fishing > special > rest > locomotion). A tier claims the
/// pose only when its clip resolves to at least one usable chunk in this model's sets; a
/// requested clip the model does not ship warns once and falls through to the next tier instead
/// of pinning current_clip. That is what keeps an entity whose named routine the model does not
/// ship out of the special override: its clip fails to resolve, so selection drops to locomotion
/// and the walk/idle clip loops normally rather than registering as a one-shot that holds its
/// end frame. No per-mob or pool gating decides this; only what the DAT resolves does. CLIP_WARN
/// names the tier so a miss on an override (special/fishing asking for a clip the model does not
/// ship) is distinguishable from a miss on the base tiers.
#[derive(Clone, Copy, PartialEq, Debug)]
enum PoseTier {
    Death,
    Action,
    EngageOverlay,
    Fishing,
    Special,
    Rest,
    Locomotion,
}

/// Clears the action/engage state and re-poses with `animation_locked = false` (the action was
/// just cleared, so no lock can be in effect). The death phase is reset after the re-pose, whose
/// default (alive) inputs would otherwise read as having watched this actor alive, so a KO'd zone-in
/// resumes on the held corpse frame. Unverified: that the client plays `ded?` only for a death it saw
/// (docs/charts/world-render-bee-clips.md infers it).
fn reset_actor_pose_state(actor: &mut FfxiRenderActor, elapsed_frames: f32, name: Option<&str>) {
    actor.inputs = ActorAnimInputs::default();
    actor.presentation_playback = None;
    actor.rest_phase = RestPlayback::Inactive;

    actor.action = None;
    actor.base_pick = None;
    actor.engage = EngageMachine::NotEngaged;
    actor.turn_into_draw = TurnIntoDraw::default();
    actor.turn_due = false;
    actor.engage_observed = false;
    actor.observed_battle = Default::default();
    actor.battle_routine_due = None;
    actor.weapon_holds = WeaponHolds::default();
    actor.knockback = None;
    actor.look_at_tasks.clear();
    actor.event_head_look.reset();
    actor.wire_animation = ffxi_proto::decode::animation::NONE;
    actor.ground.tilt = GroundTilt::default();
    actor.coordinator.clear();
    if let Some(prepared) = actor.prepared_motion.as_mut() {
        prepared.reset();
    }
    // The reset queue holds no baseline node, so the next pass asks again.
    actor.baseline_motion = Default::default();
    actor.prepared_error = None;
    // A carried record belongs to the clip that wrote it, so a reset drops them with the layers: the
    // next pose pass starts from the bind pose again. What the bones were still owed goes with them.
    actor.pose_scratch.clear();
    actor.skeleton_authority.reset();
    actor.current_clip = None;
    actor.registered_slots = [None; 8];
    actor.pending_idle_registrations = [None; 8];
    actor.event_hand_back = false;
    actor.side_step_latch = actor_state::SideStepFlipLatch::default();
    advance_actor_pose(
        actor,
        elapsed_frames,
        crate::look_at_gates::LookState::IdleNoTarget,
        None,
        None,
        false,
        name,
    );
    actor.death_phase = actor_state::DeathPhase::Unobserved;
    actor.corpse_hold = None;
    actor.routine_corpse = false;
    actor.death_deferred = false;
    actor.deferred_action_slot = None;
    actor.death_holds_action = false;
}

/// The clip family of an idle motion name: its last digit picks a layer, not a motion.
fn idle_motion_family(key: [u8; 4]) -> DatId {
    let [a, b, c, d] = key;
    DatId::from_name(&[a, b, c, if d.is_ascii_digit() { b'?' } else { d }])
}

/// The standing pose (`idl?`) from the actor's own sets, the pose that faces the target when a crossfade turns
/// toward it.
const STANDING_POSE: &str = "idl?";

/// Whether this request brings in a side step (`mvl` / `mvr`), the crossfade that turns toward the target
/// under lock.
fn brings_in_side_step(next: DatId) -> bool {
    let id = next.as_str();
    id.starts_with("mvl") || id.starts_with("mvr")
}

/// Runs inside the parallel per-actor pass: it touches only the actor's own fields, leaving the
/// pose in `world_pose` for the serial registry copy.
fn advance_actor_pose(
    actor: &mut FfxiRenderActor,
    elapsed_frames: f32,
    // Whether this frame aims at all — decided from the current state, never from what the last frame
    // was doing (`look_at_gates::LookState`).
    look_state: crate::look_at_gates::LookState,
    // One frame of look-at (`LookAtInput`); its rotation is the only orientation that enters
    // `look_point_actor_local`, and no pitch or slope does.
    look: Option<LookAtInput>,
    mount: Option<MountAttach>,
    animation_locked: bool,
    name: Option<&str>,
) {
    actor.motion_roles_started = true;
    if actor.prepared_motion.is_some() {
        if actor.motion_producer == crate::actor_pose::MotionProducer::Baseline {
            request_baseline_motion(actor, elapsed_frames, animation_locked, name);
            advance_blink(actor, elapsed_frames);
            advance_mouth(actor, elapsed_frames);
        }
        advance_prepared_actor_pose(actor, elapsed_frames, look_state, look, mount);
        return;
    }
    if actor.baseline_rejection.is_some() {
        return;
    }
    if actor.presentation_playback.is_none() {
        actor.coordinator.reset_playback_rates();
    }
    let selection = select_motion(actor, elapsed_frames, animation_locked, name);
    step_weapon_holds(actor, elapsed_frames);
    advance_native_layers(actor, &selection, elapsed_frames, animation_locked, name);
    compose_native_pose(actor, &selection, elapsed_frames, look_state, look, mount);
}

/// Registers a selection change into the coordinator and advances its layers one frame.
fn advance_native_layers(
    actor: &mut FfxiRenderActor,
    selection: &MotionSelection,
    elapsed_frames: f32,
    animation_locked: bool,
    name: Option<&str>,
) {
    let FfxiRenderActor {
        animations,
        battle_clips,
        coordinator,
        inputs,
        presentation_playback,
        current_clip,
        locomotion_starts,
        registered_slots,
        pending_idle_registrations,
        engage,
        action,
        action_clips,
        locked_on,
        last_clip,
        last_frame,
        model_dat,
        event_hand_back,
        mount_clip_rate,
        ..
    } = actor;
    let animations: &[SkeletonAnimation] = animations;
    let battle_clips: &[SkeletonAnimation] = battle_clips;
    let role_admission = coordinator.role_admission();
    let matches = selection.clips(ClipSets {
        animations,
        battle_clips,
        action_clips,
        role_admission,
    });
    let &MotionSelection {
        id: selected_id,
        is_idle,
        tier: selected_tier,
        use_battle,
        action_just_ended,
        special_clip_id,
        holds_gait,
        holds_base_pick,
        ..
    } = selection;
    // With nothing to register, the layers only advance.
    let matches = if holds_base_pick { Vec::new() } else { matches };

    if matches.is_empty() && !holds_base_pick {
        clip_warn_once(
            actor.world_id,
            name.unwrap_or("-"),
            model_dat,
            &selected_id,
            "no_match_kept_previous",
        );
    }

    // Gated special-pose diagnostics (ffxi-actor/src/actor_state.rs SpecialPose): log every
    // pose-selection change that touches the active routine's clip or happens while a special
    // state is up. Catches a silent fall-through (the model ships no usable chunk for the named
    // routine) and a higher-priority override releasing the one-shot before INVISIBLE arrives.
    if special_log_enabled() && !matches.is_empty() {
        let changed = *current_clip != Some((selected_id, use_battle));
        if changed {
            let touches_special = inputs.special.active_routine.is_some()
                || special_clip_id.is_some_and(|sc| {
                    selected_id.parameterized_match(&sc)
                        || current_clip.is_some_and(|(id, _)| id.parameterized_match(&sc))
                });
            if touches_special {
                tracing::info!(
                    target: "special",
                    id = actor.world_id,
                    ?inputs.special,
                    selected = %selected_id.as_str(),
                    use_battle,
                    matches_count = matches.len(),
                    "pose-select"
                );
            }
        }
    }

    // The coordinator cursor resets only when the selected clip actually changes (wlk<->run,
    // moving<->idle, or a tier/clip-set change such as casual->battle on engage). A new POS update
    // within the same gait is not a clip change: re-registering here would restart the walk clip
    // from frame 0 on every packet (the stop-and-go stutter of B). The chase model keeps `moving`
    // up across a late update via its hold-until grace window (combat_stance.rs PredictSample), so
    // an unchanged gait does not reach this branch. There is no per-frame or per-update
    // re-registration path for an unchanged locomotion clip: coordinator.update below advances
    // the cursor monotonically instead.
    // The drop-uncovered rule ([`release_uncovered_slots`]) rides every request. Unverified: that the client
    // requests continuously, so a kuluu pose-pass frame counts as one too. Registration stays inside the
    // selection-change gate below (re-registering an unchanged
    // gait would restart its clip), but the release must be evaluated every frame: evaluating it only on the
    // change frame gave a retiring actor exactly one drop chance, and if that fired before a body-slot one-shot
    // had played out, the finished pose was kept forever. AnimationLock-pinned poses skip the pass — they hold
    // their end frame until the lock lapses (buried/emerged dig), unverified as the client's mechanism.
    let mut new_mask = 0u8;
    for clip in &matches {
        let slot = role_admission
            .animation_slot(clip.id)
            .expect("admitted clip");
        new_mask |= 1 << slot;
    }
    if !matches.is_empty() && !animation_locked {
        release_uncovered_slots(coordinator, registered_slots, new_mask, is_idle);
    }

    if !matches.is_empty() && *current_clip != Some((selected_id, use_battle)) {
        if let Some(resolved) = matches.iter().find(|a| is_usable_clip(a)) {
            clip_ok(actor.world_id, &selected_id, resolved, actor.movement_type);
        }
        let previous = *current_clip;
        if anim_traced(actor.world_id) {
            tracing::info!(
                target: "clip",
                "ANIM_SEL id={:#x} name={} {} -> {} tier={:?} battle={} engage={:?} clips=[{}]",
                actor.world_id,
                name.unwrap_or("-"),
                previous.map_or("-".to_string(), |(id, b)| format!("{}/b{b}", id.as_str())),
                selected_id.as_str(),
                selected_tier,
                use_battle,
                engage,
                matches
                    .iter()
                    .map(|c| c.id.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        *current_clip = Some((selected_id, use_battle));
        if matches!(selected_tier, PoseTier::Locomotion) {
            *locomotion_starts = locomotion_starts.wrapping_add(1);
        }
        // Any outstanding low-priority request belongs to the selection that made it.
        for pending in pending_idle_registrations.iter_mut() {
            *pending = None;
        }

        if let Some(rate) =
            live_retarget_rate(*presentation_playback, event_hand_back, selected_tier)
        {
            let layers = NativeLayers {
                coordinator: &mut *coordinator,
                registered_slots: &mut *registered_slots,
                pending_idle_registrations: &mut *pending_idle_registrations,
                animations,
                battle_clips,
                role_admission,
            };
            register_presentation_locomotion(layers, &matches, is_idle, rate);
        } else if is_idle {
            let layers = NativeLayers {
                coordinator: &mut *coordinator,
                registered_slots: &mut *registered_slots,
                pending_idle_registrations: &mut *pending_idle_registrations,
                animations,
                battle_clips,
                role_admission,
            };
            register_idle_layers(layers, &matches, action_just_ended);
        } else {
            let layers = NativeLayers {
                coordinator: &mut *coordinator,
                registered_slots: &mut *registered_slots,
                pending_idle_registrations: &mut *pending_idle_registrations,
                animations,
                battle_clips,
                role_admission,
            };
            register_selected_layers(
                layers,
                selection,
                &matches,
                *action,
                inputs.travel(),
                *locked_on,
            );
        }
    }

    retry_idle_registrations(
        coordinator,
        animations,
        battle_clips,
        registered_slots,
        pending_idle_registrations,
    );

    trace_stale_layers(
        actor.world_id,
        coordinator,
        registered_slots,
        pending_idle_registrations,
    );

    if !holds_base_pick {
        *last_clip = matches
            .iter()
            .max_by_key(|a| {
                ffxi_actor::channel_sampling::admitted_joints(
                    a,
                    a.id.final_digit().unwrap_or(0) as usize,
                )
                .count()
            })
            .map(|a| a.id);
    }

    let mount_rate = if matches!(selected_tier, PoseTier::Locomotion) {
        *mount_clip_rate
    } else {
        1.0
    };

    // The locomotion rate (ffxi-actor/src/actor_state.rs playback_rate) scales walk/run clip playback
    // relative to the authored rate. Identified binary: the client rates these clips from the actor's speed
    // over its base speed (docs/charts/movement-own-gait-speed.md). Idle and override tiers play
    // at their authored pace, so only a winning non-idle locomotion tier takes the scale.
    let frame_step = if let Some(rate) = presentation_playback.as_ref().filter(|_| !holds_gait) {
        for clip in &matches {
            coordinator.set_current_playback_rate(
                clip.id,
                if matches!(selected_tier, PoseTier::Locomotion) && !is_idle {
                    *rate
                } else {
                    1.0
                },
            );
        }
        elapsed_frames * mount_rate
    } else if matches!(selected_tier, PoseTier::Locomotion) && !is_idle {
        elapsed_frames * inputs.playback_rate * mount_rate
    } else {
        elapsed_frames * mount_rate
    };
    let trace = anim_traced(actor.world_id);
    let before = trace.then(|| anim_playheads(coordinator));

    coordinator.update(frame_step);

    if trace {
        tracing::info!(
            target: "clip",
            "ANIM_TRACE id={:#x} sel={} battle={} tier={:?} engage={:?} step={frame_step:.2} |{}| -> |{}|",
            actor.world_id,
            selected_id.as_str(),
            use_battle,
            selected_tier,
            engage,
            before.as_deref().unwrap_or(""),
            anim_playheads(coordinator),
        );
    }

    *last_frame = coordinator
        .animations
        .iter()
        .flatten()
        .filter_map(|a| a.current_animation.as_ref().map(|c| c.current_frame))
        .next_back()
        .unwrap_or(0.0);

    // Gated hold probe: while a special state is up (ffxi-actor/src/actor_state.rs SpecialPose),
    // sample the pinned frame every 30 ticks so a released one-shot shows up as last_frame
    // drifting back toward 0. `done` reports whether the routine's motion clip has played to its
    // end frame; pinning (num_loops = 1) keeps it on that frame until the wire state settles.
    // Unverified: that the client does not hide a model on clip completion. kuluu treats any drift here
    // as a bug, not something a visibility flag papers over.
    if special_log_enabled()
        && inputs.special.active_routine.is_some()
        && SPECIAL_LOG_TICK
            .load(std::sync::atomic::Ordering::Relaxed)
            .is_multiple_of(30)
    {
        let done = special_clip_id.is_some_and(|id| {
            coordinator.animations.iter().flatten().any(|a| {
                a.current_animation
                    .as_ref()
                    .is_some_and(|c| c.animation.id.parameterized_match(&id) && c.is_done_looping())
            })
        });
        tracing::info!(
            target: "special",
            id = actor.world_id,
            ?inputs.special,
            selected = %selected_id.as_str(),
            last_frame,
            done,
            transitioning = coordinator.is_transitioning(),
            "hold-probe"
        );
    }
}

/// Samples the coordinator's layers and composes, aims and settles the native pose.
fn compose_native_pose(
    actor: &mut FfxiRenderActor,
    selection: &MotionSelection,
    elapsed_frames: f32,
    look_state: crate::look_at_gates::LookState,
    look: Option<LookAtInput>,
    mount: Option<MountAttach>,
) {
    let root = root_transform(actor, elapsed_frames);
    let FfxiRenderActor {
        skeleton,
        coordinator,
        inputs,
        registered_slots,
        head_look,
        event_head_look,
        locked_on,
        skeleton_authority,
        wire_animation,
        world_pose,
        pose_work,
        pose_policy,
        pose_scratch,
        weapon_handles,
        weapon_holds,
        ..
    } = actor;
    let &MotionSelection {
        id: selected_id,
        tier: selected_tier,
        ..
    } = selection;

    // Sample into per-bone records before composing: every record is rebuilt from the live layers this
    // frame and a bone no layer keys falls back to its bind data. Unverified lead: a community
    // implementation composes this way; only the blocked-bone case was observed
    // (docs/skeletal-unclaimed-consumption-observations.json). A held weapon therefore
    // does not need a carried record - it needs the handle re-parent below.
    coordinator.sample_pose(skeleton.joints.len(), pose_scratch);

    // Identified binary (`FFXiMain.dll retail-2026-09` RVA 0x2A1C7..0x2A25B): each equipped weapon's handle
    // joint re-parents onto the bone its hand standard position names while that hand holds it
    // ([`weapon_handle_overrides`], [`WeaponHolds`]): from the end of the draw's
    // busy stages to the sheathe's start, unless the running routines' hold stages say otherwise for a hand.
    // The override drops that joint's own authored transform: measured on Hume M, a strafe clip puts handle joints
    // 3/4/9 between 150 and 178 degrees away from the battle stance, so a held mesh left riding its chain
    // swings across the body on every direction change.
    let handle_overrides: Vec<(usize, usize)> = weapon_handles
        .iter()
        .filter(|weapon| weapon_holds.holds(weapon.hand))
        .map(|weapon| (weapon.handle, weapon.bone))
        .collect();

    // Keyed on the clip that is actually playing, not on the travel direction: a side-step clip (the DAT's own `mvl` /
    // `mvr` motions) turns the body off the walker's aim, and locked on, the authority turns each look-at record from
    // the bone it carries while one plays.
    let side_step =
        matches!(selected_tier, PoseTier::Locomotion) && inputs.moving && !inputs.walking && {
            let selected = selected_id.as_str();
            selected.starts_with("mvl") || selected.starts_with("mvr")
        };

    // The clips' pose, as the coordinator wrote it this frame.
    let composition = Composition {
        policy: *pose_policy,
        root,
        parent_overrides: &handle_overrides,
        mount,
    };
    if composition
        .pose_into(world_pose, pose_work, skeleton, |joint| {
            pose_scratch.get(joint)
        })
        .is_err()
    {
        skeleton_authority.reset();
        return;
    }

    // Retail removes the actor's yaw from a posed point and nothing else (`FFXiMain.dll retail-2026-09` RVA
    // 0xD5CDA..0xD5D25 — [`look_point_actor_local`]). kuluu composes `world_pose` with the entity transform, so that
    // same rotation is what takes the yaw out here; taking it from anywhere else leaves heading inside the look vector
    // and trades side for elevation. `FfxiRenderActor::facing_dir` stays 0 on purpose — baking a second heading onto
    // the pose would rotate the body twice.
    let target_pose = look.map(|input| {
        look_point_actor_local(
            input.pose_rotation,
            input.actor_world,
            input.target_attach_world,
        )
    });
    // The state decides whether this frame aims at all; the release test is positional ([`look_at_release`])
    // and only applies once it does.
    let aiming = look_state == crate::look_at_gates::LookState::Aiming
        && target_pose.is_some_and(|p| !look_at_release(p));
    let pace = event_head_look.pace();
    // The unbent pose's neck: the pivot an event look turns about.
    let neck = ffxi_actor::look_bend::attach_frame(
        world_pose,
        skeleton,
        ffxi_dat::skel::standard_position::NECK,
    )
    .map(|neck| neck.origin);
    head_look.advance(
        aiming,
        target_pose,
        elapsed_frames,
        pace,
        look.map(|input| (input.pose_rotation, input.actor_world)),
        neck.unwrap_or_default(),
    );
    // The chased point is already in the space `world_pose` lives in (yaw removed once at the boundary above), so it
    // reaches the bend untouched and every authored limit opens along this actor's own nose. Locked on a side step the
    // correction runs even under a status that holds the look-at off: the walker keeps the target dead ahead of the
    // root, so with nothing else aiming the point is that target at neck height.
    let bend_point = if head_look.weight > 0.0 {
        Some(head_look.chased_pose)
    } else {
        neck.map(|neck| neck + POSE_FORWARD * HEAD_LOOK_NEUTRAL_AHEAD)
    };
    skeleton_authority.settle(
        world_pose,
        pose_work,
        skeleton,
        pose_scratch,
        coordinator,
        composition,
        bend_point.map(|point| Look {
            point,
            weight: head_look.weight,
            pace: head_look.weight_per_frame(pace),
            records: look_at_gates::look_at_bend_records(*wire_animation),
            anchor_drop: look_at_gates::look_at_anchor_y_drop(*wire_animation),
            split: pace.split(),
        }),
        if *locked_on && side_step {
            Correction::Held
        } else {
            Correction::Free
        },
        elapsed_frames,
    );

    if let Some(detail) = bone_log_detail() {
        bone_trace_frame(
            detail,
            actor.world_id,
            selected_id,
            registered_slots,
            coordinator,
            skeleton_authority,
            skeleton,
            world_pose,
        );
    }
}

fn advance_prepared_actor_pose(
    actor: &mut FfxiRenderActor,
    elapsed_frames: f32,
    look_state: crate::look_at_gates::LookState,
    look: Option<LookAtInput>,
    mount: Option<MountAttach>,
) {
    let root = root_transform(actor, elapsed_frames);
    let prepared = actor
        .prepared_motion
        .as_mut()
        .expect("selected prepared owner");
    let error = prepared.prepare(actor.prepared_publication).err();
    if error != actor.prepared_error {
        if let Some(error) = &error {
            tracing::warn!(
                world_id = actor.world_id,
                ?error,
                "prepared motion input unavailable"
            );
        }
        actor.prepared_error = error;
    }
    let last = (0..7).find_map(|role| {
        prepared
            .queue
            .nodes(ffxi_actor::motion_queue::MotionRole::try_from(role).unwrap())
            .last()
    });
    actor.last_clip = last.map(|node| node.clip);
    actor.last_frame = last.map_or(0.0, |node| node.key_clock);
    // Under the baseline producer the selection names the pose; the queue's last node does not.
    if actor.motion_producer != crate::actor_pose::MotionProducer::Baseline {
        actor.current_clip = last.map(|node| (node.clip, false));
    }
    let handles: Vec<_> = actor
        .weapon_handles
        .iter()
        .filter(|weapon| actor.weapon_holds.holds(weapon.hand))
        .map(|weapon| (weapon.handle, weapon.bone))
        .collect();
    let composition = Composition {
        policy: actor.pose_policy,
        root,
        parent_overrides: &handles,
        mount,
    };
    if composition
        .pose_into(
            &mut actor.world_pose,
            &mut actor.pose_work,
            &actor.skeleton,
            |bone| prepared.frame.record(bone),
        )
        .is_err()
    {
        actor.skeleton_authority.reset();
        return;
    }
    let target_pose = look.map(|input| {
        look_point_actor_local(
            input.pose_rotation,
            input.actor_world,
            input.target_attach_world,
        )
    });
    let aiming = look_state == crate::look_at_gates::LookState::Aiming
        && target_pose.is_some_and(|point| !look_at_release(point));
    let pace = actor.event_head_look.pace();
    let neck = ffxi_actor::look_bend::attach_frame(
        &actor.world_pose,
        &actor.skeleton,
        ffxi_dat::skel::standard_position::NECK,
    )
    .map(|neck| neck.origin);
    actor.head_look.advance(
        aiming,
        target_pose,
        elapsed_frames,
        pace,
        look.map(|input| (input.pose_rotation, input.actor_world)),
        neck.unwrap_or_default(),
    );
    let bend_point = if actor.head_look.weight > 0.0 {
        Some(actor.head_look.chased_pose)
    } else {
        neck.map(|neck| neck + POSE_FORWARD * HEAD_LOOK_NEUTRAL_AHEAD)
    };
    let side_step = actor.inputs.moving
        && !actor.inputs.walking
        && actor
            .last_clip
            .is_some_and(|id| id.as_str().starts_with("mvl") || id.as_str().starts_with("mvr"));
    actor.skeleton_authority.settle_prepared(
        &mut actor.world_pose,
        &mut actor.pose_work,
        &actor.skeleton,
        &prepared.frame,
        composition,
        bend_point.map(|point| Look {
            point,
            weight: actor.head_look.weight,
            pace: actor.head_look.weight_per_frame(pace),
            records: look_at_gates::look_at_bend_records(actor.wire_animation),
            anchor_drop: look_at_gates::look_at_anchor_y_drop(actor.wire_animation),
            split: pace.split(),
        }),
        if actor.locked_on && side_step {
            Correction::Held
        } else {
            Correction::Free
        },
        elapsed_frames,
    );
}

/// The locomotion layer a stop freezes in `slot`, when one is playing there.
fn settling_locomotion(
    coordinator: &SkeletonAnimationCoordinator,
    slot: usize,
) -> Option<&ffxi_actor::animation::SkeletonAnimationContext> {
    coordinator.animations[slot]
        .as_ref()
        .and_then(|a| a.current_animation.as_ref())
        .filter(|c| {
            let id = c.animation.id.as_str();
            id.starts_with("mv") || id.starts_with("run") || id.starts_with("wlk")
        })
}

/// Chooses a shared idle start by comparing only bones the idle layers can initially claim.
/// Candidate frames minimize summed rotation differences from the frozen outgoing records.
/// Layers enter on one shared frame so their motion stays synchronized.
/// No comparable claims leaves the ordinary idle handoff unchanged.
fn matched_idle_start(
    layers: &[(
        &ffxi_actor::animation::SkeletonAnimationContext,
        &SkeletonAnimation,
    )],
) -> Option<f32> {
    let compared: Vec<(&SkeletonAnimation, Vec<(u32, KeyFrameTransform)>)> = layers
        .iter()
        .filter(|(_, idle)| idle.length_in_frames() >= 1.0)
        .map(|(outgoing, idle)| {
            let poses: Vec<(u32, KeyFrameTransform)> = idle
                .key_frame_sets
                .keys()
                .filter(|&&joint| {
                    ffxi_actor::channel_sampling::initially_admits(
                        idle,
                        joint,
                        idle.id.final_digit().unwrap_or(0) as usize,
                    )
                })
                .filter_map(|j| Some((*j, outgoing.get_joint_transform(*j as usize)?)))
                .collect();
            (*idle, poses)
        })
        .filter(|(_, poses)| !poses.is_empty())
        .collect();
    let frames = compared
        .iter()
        .map(|(idle, _)| idle.length_in_frames().floor() as u32)
        .max()?;
    let mut best: Option<(f32, f32)> = None; // (total angle from the frozen poses, frame)
    for frame in 0..frames {
        let mut total = 0.0_f32;
        for (idle, outgoing_poses) in &compared {
            let at = (frame as f32).rem_euclid(idle.length_in_frames());
            for (joint, from) in outgoing_poses {
                let Some(to) = idle.get_joint_transform(*joint, at) else {
                    continue;
                };
                // Shortest rotation between the two authored quaternions, per joint.
                let dot: f32 = from
                    .rotation
                    .iter()
                    .zip(&to.rotation)
                    .map(|(a, b)| a * b)
                    .sum();
                total += (2.0 * dot.abs().clamp(0.0, 1.0).acos()).to_degrees();
            }
        }
        if best.is_none_or(|(best_total, _)| total < best_total) {
            best = Some((total, frame as f32));
        }
    }
    best.map(|(_, frame)| frame)
}

/// `KULUU_BONE_LOG` — a play-test probe for "which bone ended up where": one line per posed frame
/// listing every joint's position in the actor-local pose space (the space `world_pose` lives in, so
/// facing is already out of it), plus axes and `keyed_by` provenance for the joints named in the env
/// value (`KULUU_BONE_LOG=87,126,127`), or for every joint with `KULUU_BONE_LOG=all`. A joint no
/// active clip keys appears in no `keyed_by` list.
fn bone_log_detail() -> Option<&'static [usize]> {
    static SPEC: std::sync::OnceLock<Option<Vec<usize>>> = std::sync::OnceLock::new();
    let spec = SPEC.get_or_init(|| {
        std::env::var("KULUU_BONE_LOG").ok().map(|v| {
            if v.trim() == "all" {
                return vec![BONE_LOG_ALL];
            }
            v.split([',', ' '])
                .filter_map(|s| s.trim().parse().ok())
                .collect()
        })
    });
    spec.as_deref()
}

/// One frame's bone trace: positions of the whole skeleton, then axes/keying for the named joints with what the
/// skeleton authority did to each (the law in force, the slot that wrote it, the correction's turn on it and what it
/// is still owed).
fn bone_trace_frame(
    detail: &[usize],
    world_id: u32,
    selected: DatId,
    registered_slots: &[Option<(DatId, bool)>; 8],
    coordinator: &SkeletonAnimationCoordinator,
    authority: &SkeletonAuthority,
    skeleton: &ffxi_dat::skel::Skeleton,
    world_pose: &[Mat4],
) {
    let mut joints = String::new();
    for (index, m) in world_pose.iter().enumerate() {
        let t = m.w_axis;
        let _ = std::fmt::Write::write_fmt(
            &mut joints,
            format_args!("{index}:({:.3},{:.3},{:.3}) ", t.x, t.y, t.z),
        );
    }
    let mut slots = String::new();
    for (slot, anim) in registered_slots.iter().enumerate() {
        if let Some((id, battle)) = anim {
            let _ = std::fmt::Write::write_fmt(
                &mut slots,
                format_args!("{slot}:{}/{} ", id.as_str(), battle),
            );
        }
    }
    // The standard references name themselves once so a joint index in the log can be read without
    // opening the DAT (`ffxi-dat/src/skel.rs` `standard_position`).
    let mut refs = String::new();
    for slot in [
        ffxi_dat::skel::standard_position::NECK,
        ffxi_dat::skel::standard_position::CHEST,
        ffxi_dat::skel::standard_position::LEFT_HAND,
        ffxi_dat::skel::standard_position::RIGHT_HAND,
    ] {
        if let Some(r) = skeleton.reference_at(slot) {
            let _ = std::fmt::Write::write_fmt(&mut refs, format_args!("{slot}:j{} ", r.index));
        }
    }
    tracing::debug!(
        target: "bone",
        "BONE id={:#x} sel={} slots=[{}] refs=[{}] {joints}",
        world_id,
        selected.as_str(),
        slots.trim_end(),
        refs.trim_end(),
    );

    let expanded;
    let detail: &[usize] = if detail.contains(&BONE_LOG_ALL) {
        expanded = (0..world_pose.len()).collect::<Vec<_>>();
        &expanded
    } else {
        detail
    };
    for &joint in detail {
        let Some(m) = world_pose.get(joint) else {
            continue;
        };
        let mut keyed_by = String::new();
        for animator in coordinator.animations.iter().flatten() {
            let Some(ctx) = animator.current_animation.as_ref() else {
                continue;
            };
            if ctx.get_joint_transform(joint).is_some() {
                let _ = std::fmt::Write::write_fmt(
                    &mut keyed_by,
                    format_args!("{} ", ctx.animation.id.as_str()),
                );
            }
        }
        let t = m.w_axis;
        // The axes read in `POSE_FORWARD` pose space: +X forward, -Y up.
        let (col0, col1, col2) = (m.x_axis, m.y_axis, m.z_axis);
        tracing::debug!(
            target: "bone",
            "BONE_DET id={:#x} j={} bind_t=({:.3},{:.3},{:.3}) pose_t=({:.3},{:.3},{:.3}) fwd=({:.2},{:.2},{:.2}) up=({:.2},{:.2},{:.2}) side=({:.2},{:.2},{:.2}) keyed_by=[{}] {}",
            world_id,
            joint,
            skeleton.joints[joint].translation[0],
            skeleton.joints[joint].translation[1],
            skeleton.joints[joint].translation[2],
            t.x, t.y, t.z,
            col0.x, col0.y, col0.z,
            -col1.x, -col1.y, -col1.z,
            col2.x, col2.y, col2.z,
            keyed_by.trim_end(),
            authority.describe(joint),
        );
    }
}

/// One frame of what the look-at law consumes: the rotation skinning composes this actor's `world_pose` with,
/// the actor's world position, and the target's attach-3 point in world space. Only these enter
/// [`look_point_actor_local`].
#[derive(Clone, Copy)]
pub(crate) struct LookAtInput {
    pub pose_rotation: Quat,
    pub actor_world: Vec3,
    pub target_attach_world: Vec3,
}

// RootTransform.scale already places posed joints in scaled actor space.
pub(crate) fn look_point_actor_local(
    pose_rotation: Quat,
    actor_world: Vec3,
    target_attach_world: Vec3,
) -> Vec3 {
    let offset = target_attach_world - actor_world;
    pose_rotation.inverse() * offset
}

/// Pose space, measured from the real skeletons (`examples/zz-head-axis`, all races): every humanoid
/// stands with up `-Y` and faces `+X`. kuluu keeps the chased look point in this space; the client keeps it
/// in world space ([`HeadLookPace`]).
const POSE_FORWARD: Vec3 = ffxi_actor::look_bend::POSE_FORWARD;

/// `KULUU_BONE_LOG=all`: one entry standing for every joint of each posed skeleton.
const BONE_LOG_ALL: usize = usize::MAX;

/// Release is positional, never angular: horizontal distance at or under 0.3
/// (`FFXiMain.dll retail-2026-09 RVA 0xD5DED`, `.rdata` `0x32B15C`).
const LOOK_RELEASE_HORIZON: f32 = 0.3;
/// ... or a forward component past half a unit behind the shoulder line (`FFXiMain.dll
/// retail-2026-09 RVA 0xD5DBF`, `-0.5f` from `.rdata`).
const LOOK_RELEASE_FORWARD: f32 = -0.5;
/// The blend weight opens and closes at ±0.04 per frame in retail (`FFXiMain.dll retail-2026-09`: the immediate
/// `0x3d23d70a` written at RVA 0xD5D33). A second arm replaces it with a percent: when the gate call
/// `0x87060` passes and `[vt+0x144]()` returns non-zero (RVA 0xD5D44..0xD5D70), the step becomes
/// `[vt+0x144]() × .rdata 0x10329A18 (= 0.01) × .rdata 0x1032a85c (= 0.04)`; `vt+0x144` is the getter at
/// RVA 0x84B80 = `[actor+0x70] → [+0xE0]`, which defaults to **100** when there is no such object, so the arm
/// reproduces the same 0.04 by default. Event opcode 0x59 writes that percent ([`HeadLook::rate`]). kuluu opens and closes
/// it half again as fast, the same playtest call as [`HEAD_LOOK_CHASE_FRACTION`]: retail's 25 frames left the head
/// trailing every turn.
const HEAD_LOOK_WEIGHT_PER_FRAME: f32 = 1.5 * 0.04;
/// A face look point chases the target by this share of what is left per tick. Retail chases 1/32 (`FFXiMain.dll
/// retail-2026-09`: the bend at RVA 0x2AC60 pushes `0x3d000000` at RVA 0x2AD71); kuluu turns the head half again
/// as fast, a playtest call that retail's share leaves the head trailing its target.
const HEAD_LOOK_CHASE_FRACTION: f32 = 1.5 / 32.0;
/// The client's weight step and chase share (identified binary, see [`HEAD_LOOK_WEIGHT_PER_FRAME`] and
/// [`HEAD_LOOK_CHASE_FRACTION`]), which an event look keeps ([`HeadLookPace::Event`]).
const RETAIL_HEAD_LOOK_WEIGHT_PER_FRAME: f32 = 0.04;
const RETAIL_HEAD_LOOK_CHASE_FRACTION: f32 = 1.0 / 32.0;
/// At weight 0 the look point resets to straight ahead on a 20-unit point (`FFXiMain.dll
/// retail-2026-09` default block at `.rdata`).
const HEAD_LOOK_NEUTRAL_AHEAD: f32 = 20.0;

/// How a [`HeadLook`] opens and chases this frame.
///
/// Retail keeps the chased point (`model+0xB0..B8`) in world space for every target. While the weight is
/// at or under 0 each update resets it to the default ahead point placed at the actor (RVA 0xD5E5B..0xD5ED6),
/// and the bend stores it back in world space after each chase step. So when the actor walks or turns,
/// the point stays put and the head trails until the chase closes the gap. Paired zone 102 event 205
/// shows that trail: Carbuncle's head stays lowered and off the listener for about 2 s while it walks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeadLookPace {
    /// A face target: the point moves with the actor in pose space, at the playtest pace.
    Face,
    /// An event talk or look target (`crate::event_head_look`): the point is held in world space, opens
    /// at the client's rate (identified binary, docs/charts/npc-event-opcodes-stepped-over.md) and turns about
    /// the neck ([`chase_about_neck`]), and the neck takes the look before the chest does (reference
    /// observation, docs/event-look-bend-split-observations-implement-d433-w134-20261226.json).
    Event,
}

impl HeadLookPace {
    fn weight_per_frame(self) -> f32 {
        match self {
            Self::Face => HEAD_LOOK_WEIGHT_PER_FRAME,
            Self::Event => RETAIL_HEAD_LOOK_WEIGHT_PER_FRAME,
        }
    }

    fn split(self) -> LookSplit {
        match self {
            Self::Face => LookSplit::ChestFirst,
            Self::Event => LookSplit::NeckFirst,
        }
    }
}

/// An event look's chase (`FFXiMain.dll retail-2026-09` RVA 0x2AD6D..0x2ADB1): the direction from the neck
/// to the point closes on the direction to the target by 1/32 per routine frame, two of which pass in a
/// 30 FPS frame, and the point keeps its distance, so it never passes near the head. The look's weight
/// steps once in that time. A part frame takes a part step, so the frame rate does not change the speed.
fn chase_about_neck(neck: Vec3, point: Vec3, target: Vec3, routine_frames: f32) -> Vec3 {
    let offset = point - neck;
    let (Some(mut direction), Some(toward)) =
        (offset.try_normalize(), (target - neck).try_normalize())
    else {
        return point;
    };
    let mut left = routine_frames;
    while left > 0.0 {
        let share = if left >= 1.0 {
            RETAIL_HEAD_LOOK_CHASE_FRACTION
        } else {
            1.0 - (1.0 - RETAIL_HEAD_LOOK_CHASE_FRACTION).powf(left)
        };
        direction = direction
            .lerp(toward, share)
            .try_normalize()
            .unwrap_or(direction);
        left -= 1.0;
    }
    neck + direction * offset.length()
}

/// The actor frame a pose-space point is expressed in: the look input's pose rotation and the actor's
/// world position, the same pair [`look_point_actor_local`] takes.
type PoseFrame = (Quat, Vec3);

/// The two-stage settle: [`HeadLook::weight`] opens the gate, [`HeadLook::chased_pose`] moves the
/// point the client keeps at `model+0xB0..B8` (identified binary, see [`HeadLookPace`]).
#[derive(Debug, Clone)]
struct HeadLook {
    weight: f32,
    chased_pose: Vec3,
    /// The frame `chased_pose` was last expressed in. [`HeadLookPace::Event`] re-expresses the point in
    /// the new frame so that it keeps its world position.
    anchor: Option<PoseFrame>,
    /// No pose pass has run on this model yet.
    new_model: bool,
    /// The share of the pace at which an event opens and closes the look
    /// ([`kuluu_snapshot::EventActorFlags::head_look_rate`]).
    rate: f32,
}

impl Default for HeadLook {
    fn default() -> Self {
        Self {
            weight: 0.0,
            chased_pose: POSE_FORWARD * HEAD_LOOK_NEUTRAL_AHEAD,
            anchor: None,
            new_model: false,
            rate: 1.0,
        }
    }
}

/// The weight of a model instance that an event look has not opened yet: the look shows only after 25
/// frames of chase (docs/event-look-bend-split-observations-implement-d433-w134-20261226.json).
const NEW_MODEL_EVENT_WEIGHT: f32 = -1.0;

impl HeadLook {
    /// The look of a model that was just built.
    fn of_new_model() -> Self {
        Self {
            new_model: true,
            ..Self::default()
        }
    }

    /// Drops the look. A model not posed yet stays new: a model is admitted to its motion owner, which
    /// resets the look, before its first pose pass.
    fn reset(&mut self) {
        *self = Self {
            new_model: self.new_model,
            ..Self::default()
        };
    }

    fn weight_per_frame(&self, pace: HeadLookPace) -> f32 {
        pace.weight_per_frame() * self.rate
    }

    /// Call while the actor's event state holds a look, before [`HeadLook::advance`]. A model built
    /// under it (opcode 0x95 builds one) starts closed below 0, its point 20 yalms along +X from the
    /// world origin, as on the reference. A model posed before keeps its look.
    fn hold_for_event(&mut self) {
        if std::mem::take(&mut self.new_model) {
            self.weight = NEW_MODEL_EVENT_WEIGHT;
            // The identity frame makes the neutral point a world point.
            self.anchor = Some((Quat::IDENTITY, Vec3::ZERO));
        }
    }

    fn advance(
        &mut self,
        aiming: bool,
        target_pose: Option<Vec3>,
        elapsed_frames: f32,
        pace: HeadLookPace,
        frame: Option<PoseFrame>,
        neck: Vec3,
    ) {
        self.new_model = false;
        match pace {
            HeadLookPace::Event => {
                if let (Some((was_rotation, was_world)), Some((rotation, world))) =
                    (self.anchor, frame)
                {
                    let held_world = was_world + was_rotation * self.chased_pose;
                    self.chased_pose = look_point_actor_local(rotation, world, held_world);
                }
                // Without a frame this update the old anchor still places the held point.
                self.anchor = frame.or(self.anchor);
            }
            HeadLookPace::Face => self.anchor = frame,
        }
        let step = self.weight_per_frame(pace) * elapsed_frames;
        self.weight = if aiming {
            (self.weight + step).min(1.0)
        } else {
            // A weight still below 0 stays there.
            (self.weight - step).max(self.weight.min(0.0))
        };
        if let Some(target) = target_pose {
            match pace {
                HeadLookPace::Face => {
                    self.chased_pose += (target - self.chased_pose) * HEAD_LOOK_CHASE_FRACTION;
                }
                HeadLookPace::Event => {
                    self.chased_pose = chase_about_neck(
                        neck,
                        self.chased_pose,
                        target,
                        elapsed_frames * kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR,
                    );
                }
            }
        }
        if self.weight == 0.0 {
            self.chased_pose = POSE_FORWARD * HEAD_LOOK_NEUTRAL_AHEAD;
        }
    }
}

/// A target whose visibility WORD is not clear gets its look-at point dropped this much (`FFXiMain.dll
/// retail-2026-09 RVA 0xD5C84` subtracts the `1.2f` at `.rdata` RVA 0x32A404 from the attach-point Y).
const LOOK_POINT_LOWER_Y: f32 = 1.2;

/// Retail's look point for a target: attach point 3 in world space, lowered when that actor's
/// visibility WORD has any bit set (`FFXiMain.dll retail-2026-09` whole-word test at RVA 0xD5C7A).
fn target_look_point(neck_world: Vec3, look_at_visibility_word: u16) -> Vec3 {
    if look_at_visibility_word == 0 {
        neck_world
    } else {
        neck_world - Vec3::Y * LOOK_POINT_LOWER_Y
    }
}

/// The client's release test, on the look point in actor-local space (forward `+X`): inside the horizon,
/// or behind the shoulder line (identified binary, see [`LOOK_RELEASE_HORIZON`] and
/// [`LOOK_RELEASE_FORWARD`]).
fn look_at_release(look_point_pose: Vec3) -> bool {
    let horizontal = Vec2::new(look_point_pose.x, look_point_pose.z).length();
    horizontal <= LOOK_RELEASE_HORIZON || look_point_pose.x <= LOOK_RELEASE_FORWARD
}

#[cfg(test)]
mod ground_tilt_tests;

#[cfg(test)]
mod shadow_cast_scope_tests {
    use super::*;

    const MAX: f32 = CHARACTER_SHADOW_CAST_MAX_DISTANCE;
    const HYST: f32 = CHARACTER_SHADOW_CAST_HYSTERESIS;

    #[test]
    fn disabled_never_casts() {
        assert!(!shadow_cast_wanted(false, false, 0.0));
        assert!(!shadow_cast_wanted(false, true, 0.0));
    }

    #[test]
    fn near_casts_far_does_not() {
        assert!(shadow_cast_wanted(true, true, MAX - HYST - 1.0));
        assert!(!shadow_cast_wanted(true, false, MAX + HYST + 1.0));
    }

    #[test]
    fn hysteresis_band_preserves_current_state() {
        let in_band = MAX;
        assert!(shadow_cast_wanted(true, false, in_band));
        assert!(!shadow_cast_wanted(true, true, in_band));
    }

    #[test]
    fn lamp_shadows_make_actors_casters_and_the_reference_does_not() {
        use kuluu_render_core::graphics_settings::{
            DynamicLights, EnhancedGraphicsOwners, GraphicsSettings,
        };
        let mut app = App::new();
        app.insert_resource(EnhancedGraphicsOwners::all())
            .init_resource::<GraphicsSettings>()
            .add_systems(Update, apply_character_shadow_cast);
        app.world_mut().spawn((
            kuluu_render_core::view_camera::OperatorCamera,
            GlobalTransform::default(),
        ));
        let mesh = app
            .world_mut()
            .spawn((FfxiActorMeshChild, GlobalTransform::default()))
            .id();
        let blocked = |app: &mut App| {
            app.update();
            app.world()
                .get::<bevy::light::NotShadowCaster>(mesh)
                .is_some()
        };
        assert!(blocked(&mut app), "Reference");
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .dynamic_lights = DynamicLights::Enhanced;
        assert!(!blocked(&mut app), "lamp shadows, both casting rows off");
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .dynamic_lights = DynamicLights::Vanilla;
        assert!(blocked(&mut app));
    }
}

#[cfg(test)]
mod actor_reveal_tests {
    use super::*;

    #[test]
    fn cancelling_enhanced_reveal_preserves_cutscene_opacity() {
        let mut app = App::new();
        app.init_resource::<FfxiSkinRegistry>()
            .add_observer(finish_actor_reveal);
        let slot = app
            .world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_instance(FfxiInstance {
                reveal: 0.25,
                opacity: 0.25,
                ..default()
            });
        let skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let mut actor = render_actor_for_test(skeleton, Vec::new());
        actor.instance_slots.push(slot);
        let root = app.world_mut().spawn(actor).id();
        let wire = app
            .world_mut()
            .spawn(kuluu_render_core::components::MorphIn {
                elapsed: 0.1,
                actor_root: root,
            })
            .id();
        app.world_mut()
            .entity_mut(wire)
            .remove::<kuluu_render_core::components::MorphIn>();
        app.world_mut().flush();
        let mut registry = app.world_mut().resource_mut::<FfxiSkinRegistry>();
        assert_eq!(registry.instance_mut(slot).reveal, 1.0);
        assert_eq!(registry.instance_mut(slot).opacity, 0.25);
    }
}

#[cfg(test)]
mod cutscene_transpar_tests {
    use super::*;

    fn transpar_app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .add_systems(Update, tick_cutscene_transpar);
        app
    }

    fn advance(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(secs));
        app.update();
    }

    fn opacity(app: &App, wire: Entity) -> f32 {
        app.world()
            .get::<CutsceneOpacity>(wire)
            .expect("event opacity")
            .0
    }

    /// A first fade starts opaque, interpolates to the end value, keeps that
    /// value as the entity's event opacity, and removes its driver.
    #[test]
    fn the_transpar_fade_drives_the_event_opacity_and_releases() {
        let mut app = transpar_app();
        let wire = app.world_mut().spawn(CutsceneTranspar::new(0.4, 2.0)).id();

        advance(&mut app, 0.5);
        assert!((opacity(&app, wire) - 0.85).abs() < 1e-5);
        assert!(app.world().get::<CutsceneTranspar>(wire).is_some());

        for _ in 0..4 {
            advance(&mut app, 0.5);
        }
        assert!((opacity(&app, wire) - 0.4).abs() < 1e-5);
        assert!(
            app.world().get::<CutsceneTranspar>(wire).is_none(),
            "the fade must remove itself on completion"
        );
    }

    /// A routine that hid the actor leaves its alpha to a later event fade, and keeps its tint.
    #[test]
    fn an_event_fade_takes_over_the_alpha_of_a_routine_colour() {
        use crate::routine_colour::RoutineActorColour;
        let mut app = transpar_app();
        let hidden = [64, 128, 128, 0];
        let wire = app
            .world_mut()
            .spawn((
                RoutineActorColour::starting(hidden.map(f32::from), hidden, 0, false),
                CutsceneTranspar::new(1.0, 1.0),
            ))
            .id();

        advance(&mut app, 0.5);
        assert!((opacity(&app, wire) - 0.5).abs() < 1e-5);
        advance(&mut app, 0.5);
        assert_eq!(opacity(&app, wire), 1.0);
        let colour = app.world().get::<RoutineActorColour>(wire).unwrap();
        assert_eq!(colour.current(), [64.0, 128.0, 128.0, 128.0]);
    }

    /// A second fade starts from the opacity the first one left, so the
    /// Ancestry Moogle "Display edits" row fades a translucent actor back up.
    #[test]
    fn a_later_fade_starts_from_the_current_event_opacity() {
        let mut app = transpar_app();
        let wire = app
            .world_mut()
            .spawn((CutsceneOpacity(0.375), CutsceneTranspar::new(1.0, 1.0)))
            .id();

        advance(&mut app, 0.5);
        assert!((opacity(&app, wire) - 0.6875).abs() < 1e-5);
    }
}

#[cfg(test)]
mod look_at_visibility_word_tests {
    use super::*;

    #[test]
    fn an_actor_with_clear_visibility_flags_is_looked_at_at_its_neck() {
        let neck = Vec3::new(1.0, 2.5, -3.0);
        assert_eq!(target_look_point(neck, 0), neck);
    }

    #[test]
    fn any_visibility_flag_bit_lowers_the_look_point_by_1_2() {
        let neck = Vec3::new(1.0, 2.5, -3.0);
        for word in [0x1u16, 0x8000, i16::MIN as u16] {
            let lowered = target_look_point(neck, word);
            assert_eq!(lowered.y, neck.y - LOOK_POINT_LOWER_Y);
            assert_eq!(
                Vec3::new(lowered.x, 2.5, lowered.z),
                Vec3::new(1.0, 2.5, -3.0)
            );
        }
    }
}

#[cfg(test)]
mod head_look_tests {
    use super::*;

    /// The bend space is this actor's nose frame: the point is a world offset with that frame's rotation taken out
    /// once, so turning an actor together with its target changes nothing about what the law sees — and a target
    /// straight ahead stays on +X whatever way the body points.
    #[test]
    fn turning_the_actor_and_its_target_together_changes_nothing() {
        let actor_world = Vec3::new(7.0, 1.0, -3.0);
        for quarter_turns in 0..4 {
            let pose_rotation =
                Quat::from_rotation_y(quarter_turns as f32 * std::f32::consts::FRAC_PI_2);
            // Ahead of a nose-`+X` actor and slightly above the anchor: yaw-only in the nose frame.
            let in_pose_space = Vec3::new(4.0, -0.5, 0.0);
            let target_attach_world = actor_world + pose_rotation * in_pose_space;
            let local = look_point_actor_local(pose_rotation, actor_world, target_attach_world);
            assert!(
                (local - in_pose_space).length() < 1e-4,
                "quarter turn {quarter_turns}: expected {in_pose_space}, got {local}"
            );
        }
    }

    /// The helper's law: a world offset un-rotated by exactly the rotation that frame composed with.
    #[test]
    fn the_look_point_unrotates_by_exactly_the_frames_pose_rotation() {
        let actor_world = Vec3::new(7.0, 1.0, -3.0);
        let facing = std::f32::consts::FRAC_PI_2;
        let pose_rotation = Quat::from_rotation_y(facing);
        // A target one unit along world +Z from the actor.
        let local = look_point_actor_local(pose_rotation, actor_world, actor_world + Vec3::Z);
        assert!(
            (local.length() - 1.0).abs() < 1e-5,
            "rotation-only offset: {local}"
        );
        // Ry(-90deg) . +Z = -X: the target sits behind the nose once that yaw is removed.
        assert!(local.x < -0.99 && local.z.abs() < 1e-5, "{local}");
    }

    #[test]
    fn a_level_target_stays_level_with_scaled_posed_joints() {
        use ffxi_actor::look_bend::{attach_frame, BendFrame};
        use ffxi_actor::skeleton_instance::{pose_world, RootTransform};
        use ffxi_dat::skel::{standard_position, Joint, JointReference};

        const NECK_HEIGHT: f32 = -1.5;
        const TARGET_DISTANCE: f32 = 4.0;
        const EPSILON: f32 = 0.0001;
        let skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: vec![
                Joint {
                    rotation: Quat::IDENTITY.to_array(),
                    translation: Vec3::ZERO.to_array(),
                    parent: None,
                },
                Joint {
                    rotation: Quat::IDENTITY.to_array(),
                    translation: [0.0, NECK_HEIGHT, 0.0],
                    parent: Some(0),
                },
            ],
            references: vec![
                JointReference {
                    index: 1,
                    rotation: [0.0; 3],
                    position_offset: [0.0; 3]
                };
                standard_position::NECK + 1
            ],
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let actor_world = Vec3::new(7.0, 1.0, -3.0);
        let pose_rotation = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        for scale in [0.5, 0.85, 1.0, 2.0] {
            let pose = pose_world(
                &skeleton,
                |_| None,
                RootTransform {
                    scale: Vec3::splat(scale),
                    ..RootTransform::identity()
                },
                &[],
            );
            let neck = attach_frame(&pose, &skeleton, standard_position::NECK).unwrap();
            let expected = neck.origin + POSE_FORWARD * TARGET_DISTANCE;
            let target_world = actor_world + pose_rotation * expected;
            let actual = look_point_actor_local(pose_rotation, actor_world, target_world);
            let bend = BendFrame::new(&pose, &skeleton, actual, POSE_FORWARD, 0.0).unwrap();
            assert!(
                (bend.look - POSE_FORWARD * TARGET_DISTANCE).length() < EPSILON,
                "scale {scale}: {bend:?}"
            );
        }
    }

    #[test]
    fn live_look_gates_use_the_self_status_channel() {
        use ffxi_proto::decode::animation;
        use kuluu_render_core::test_support::SELF_ID;
        const REMOTE_ID: u32 = 12;
        bevy::tasks::ComputeTaskPool::get_or_init(Default::default);
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<combat_stance::EntityMotion>()
            .init_resource::<combat_stance::RestStance>()
            .init_resource::<combat_stance::WalkMode>()
            .init_resource::<combat_stance::SelfMoveIntent>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<crate::scene::Target>()
            .init_resource::<crate::scene::TrackedEntities>()
            .add_systems(Update, tick_live_ffxi_actors);
        let wire = |id| kuluu_snapshot::Entity {
            id,
            act_index: id as u16,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: None,
            pos: Default::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: animation::NONE,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        };
        let self_actor = app
            .world_mut()
            .spawn((
                render_actor_stub(SELF_ID),
                GlobalTransform::default(),
                Visibility::Inherited,
            ))
            .id();
        let remote_actor = app
            .world_mut()
            .spawn((
                render_actor_stub(REMOTE_ID),
                GlobalTransform::default(),
                Visibility::Inherited,
            ))
            .id();
        {
            let snapshot = &mut app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot;
            snapshot.self_char_id = Some(SELF_ID);
            snapshot.entities = vec![wire(SELF_ID), wire(REMOTE_ID)];
        }
        for status in [
            animation::ATTACK,
            animation::HEALING,
            animation::FISHING_START,
            animation::SIT,
            animation::CHOCOBO,
            animation::MOUNT,
        ] {
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .self_server_status = status;
            app.update();
            assert_eq!(
                app.world()
                    .get::<FfxiRenderActor>(self_actor)
                    .unwrap()
                    .wire_animation,
                status
            );
            assert_eq!(
                app.world()
                    .get::<FfxiRenderActor>(remote_actor)
                    .unwrap()
                    .wire_animation,
                animation::NONE
            );
        }
    }

    #[test]
    fn release_is_positional_not_angular() {
        // Inside the horizon (0.3) or past half a unit behind the shoulder line (-0.5 on +X):
        // both release, and neither test looks at an angle.
        assert!(look_at_release(Vec3::new(0.2, 0.0, 0.1)));
        assert!(look_at_release(Vec3::new(-0.6, 0.4, 0.9)));
        // A level target far off to the side is still held: no angle enters this test.
        assert!(!look_at_release(Vec3::new(1.0, 0.6, -2.0)));
        assert!(!look_at_release(Vec3::new(2.4, -1.2, 1.9)));
    }

    #[test]
    fn weight_opens_over_about_17_frames_and_closes_the_same_way() {
        let target = Vec3::new(4.0, 0.0, 0.0);
        let mut head = HeadLook::default();
        let mut open_frames = 0;
        while head.weight < 1.0 {
            head.advance(
                true,
                Some(target),
                1.0,
                HeadLookPace::Face,
                None,
                Vec3::ZERO,
            );
            open_frames += 1;
            assert!(open_frames < 60, "weight stuck at {}", head.weight);
        }
        let mut close_frames = 0;
        while head.weight > 0.0 {
            head.advance(false, None, 1.0, HeadLookPace::Face, None, Vec3::ZERO);
            close_frames += 1;
            assert!(close_frames < 60, "weight stuck at {}", head.weight);
        }
        // ±1 frame of the 17 that 0.06/frame implies, half again as fast as the client's 25 (see [`HEAD_LOOK_WEIGHT_PER_FRAME`]).
        assert!((16..=18).contains(&open_frames), "opened in {open_frames}");
        assert!(
            (16..=18).contains(&close_frames),
            "closed in {close_frames}"
        );
    }

    #[test]
    fn the_look_point_chases_a_third_of_what_is_left_each_tick() {
        let target = Vec3::new(4.0, 0.0, 0.0);
        let mut head = HeadLook::default();
        let start = head.chased_pose;
        head.advance(
            true,
            Some(target),
            1.0,
            HeadLookPace::Face,
            None,
            Vec3::ZERO,
        );
        let expected_gap = (target - start) * HEAD_LOOK_CHASE_FRACTION;
        assert!(
            (head.chased_pose - (start + expected_gap)).length() < 1e-5,
            "first chase step: {:?}",
            head.chased_pose
        );
        // ... and it converges on the target rather than snapping to it.
        for _ in 0..300 {
            head.advance(
                true,
                Some(target),
                1.0,
                HeadLookPace::Face,
                None,
                Vec3::ZERO,
            );
        }
        assert!(
            (head.chased_pose - target).length() < 0.01,
            "did not settle: {:?}",
            head.chased_pose
        );
    }

    #[test]
    fn a_released_look_point_resets_to_straight_ahead() {
        let mut head = HeadLook::default();
        for _ in 0..200 {
            head.advance(
                true,
                Some(Vec3::new(4.0, 0.3, 1.0)),
                1.0,
                HeadLookPace::Face,
                None,
                Vec3::ZERO,
            );
        }
        assert!(head.chased_pose.distance(Vec3::new(4.0, 0.3, 1.0)) < 0.05);
        for _ in 0..60 {
            head.advance(false, None, 1.0, HeadLookPace::Face, None, Vec3::ZERO);
        }
        assert_eq!(head.weight, 0.0);
        assert_eq!(
            head.chased_pose,
            POSE_FORWARD * HEAD_LOOK_NEUTRAL_AHEAD,
            "retail resets the point to its straight-ahead default at weight 0"
        );
    }

    /// An event look opens at the client's 0.04 per frame (25 frames, identified binary:
    /// [`HEAD_LOOK_WEIGHT_PER_FRAME`]) and closes 1/32 of the gap between
    /// the two directions twice per frame, at the point's own distance.
    #[test]
    fn an_event_look_opens_and_chases_at_retail_rates() {
        let target = Vec3::new(0.0, 0.0, 4.0);
        let mut head = HeadLook::default();
        let distance = head.chased_pose.length();
        head.advance(
            true,
            Some(target),
            1.0,
            HeadLookPace::Event,
            None,
            Vec3::ZERO,
        );
        assert!((head.weight - 0.04).abs() < 1e-6, "weight {}", head.weight);
        let once = Vec3::new(31.0, 0.0, 1.0).normalize();
        let twice = (once * 31.0 + Vec3::Z).normalize();
        assert!((head.chased_pose - twice * distance).length() < 1e-4);
        let mut open_frames = 1;
        while head.weight < 1.0 {
            head.advance(
                true,
                Some(target),
                1.0,
                HeadLookPace::Event,
                None,
                Vec3::ZERO,
            );
            open_frames += 1;
            assert!(open_frames < 60, "weight stuck at {}", head.weight);
        }
        assert!((24..=26).contains(&open_frames), "opened in {open_frames}");
    }

    /// 0x59 case 3 with 200 percent, as zone 53 event 300 runs it, opens the look in half the frames.
    #[test]
    fn an_event_rate_scales_the_opening_of_the_look() {
        let mut flags = kuluu_snapshot::EventActorFlags::default();
        flags.assign(
            kuluu_snapshot::EventActorFlag::HeadLookRate { percent: 200 },
            true,
        );
        let weight_after_ten = |rate| {
            let mut head = HeadLook {
                rate,
                ..HeadLook::default()
            };
            for _ in 0..10 {
                head.advance(
                    true,
                    Some(Vec3::new(4.0, 0.0, 0.0)),
                    1.0,
                    HeadLookPace::Event,
                    None,
                    Vec3::ZERO,
                );
            }
            head.weight
        };
        assert!((weight_after_ten(flags.head_look_rate()) - 0.8).abs() < 1e-5);
        flags.end_event();
        assert!((weight_after_ten(flags.head_look_rate()) - 0.4).abs() < 1e-5);
    }

    /// An event look holds its chased point in world space: when the actor walks, the point stays where
    /// it was, so the head trails a still target until the chase closes the gap. A face look keeps the
    /// point in pose space, so the same walk moves the point with the actor.
    #[test]
    fn an_event_look_point_stays_in_world_space_while_the_actor_walks() {
        let rotation = Quat::from_rotation_y(0.4);
        let start_world = Vec3::new(2.0, 0.0, 5.0);
        let walked_world = start_world + rotation * Vec3::new(-1.5, 0.0, 0.0);
        let mut event = HeadLook {
            weight: 1.0,
            chased_pose: Vec3::new(4.0, -1.0, 0.5),
            ..HeadLook::default()
        };
        let mut face = event.clone();
        let held_world = start_world + rotation * event.chased_pose;
        for (head, pace) in [
            (&mut event, HeadLookPace::Event),
            (&mut face, HeadLookPace::Face),
        ] {
            head.advance(
                true,
                None,
                1.0,
                pace,
                Some((rotation, start_world)),
                Vec3::ZERO,
            );
            head.advance(
                true,
                None,
                1.0,
                pace,
                Some((rotation, walked_world)),
                Vec3::ZERO,
            );
        }
        let event_world = walked_world + rotation * event.chased_pose;
        assert!(
            (event_world - held_world).length() < 1e-4,
            "event point moved to {event_world}, held {held_world}"
        );
        assert!((face.chased_pose - Vec3::new(4.0, -1.0, 0.5)).length() < 1e-5);
    }

    /// The reference's chased point after a model rebuild, in its own world axes, against the number of
    /// weight steps taken by then (zone 252 event 189, actor 58;
    /// docs/event-look-bend-gate-observations-implement-d433-w131-20261226.json).
    #[test]
    fn an_event_look_chases_as_fast_as_the_recorded_point() {
        let neck = Vec3::new(-26.294, -0.954, -8.396);
        let target = Vec3::new(-25.027, -1.028, -9.045);
        for (updates, recorded) in [
            (9, Vec3::new(20.55, -1.48, -12.91)),
            (24, Vec3::new(18.19, -2.83, -23.64)),
            (38, Vec3::new(16.57, -3.35, -27.68)),
        ] {
            let mut head = HeadLook {
                chased_pose: Vec3::new(HEAD_LOOK_NEUTRAL_AHEAD, 0.0, 0.0),
                weight: NEW_MODEL_EVENT_WEIGHT,
                ..HeadLook::default()
            };
            for _ in 0..updates {
                head.advance(true, Some(target), 1.0, HeadLookPace::Event, None, neck);
            }
            let off = (head.chased_pose - neck)
                .angle_between(recorded - neck)
                .to_degrees();
            assert!(off < 1.5, "{off} deg off after {updates} updates");
        }
    }

    /// Where a neck stands in pose space, for the event chase.
    const NECK_AT: Vec3 = Vec3::new(0.0, -1.5, 0.0);

    fn aimed_at(yaw_deg: f32, distance: f32) -> Vec3 {
        let yaw = yaw_deg.to_radians();
        NECK_AT + Vec3::new(yaw.cos(), 0.0, yaw.sin()) * distance
    }

    fn event_chase(yaw_deg: f32, target: Vec3, frames_per_update: f32, updates: usize) -> Vec3 {
        let mut head = HeadLook {
            weight: 1.0,
            chased_pose: aimed_at(yaw_deg, HEAD_LOOK_NEUTRAL_AHEAD),
            ..HeadLook::default()
        };
        for _ in 0..updates {
            head.advance(
                true,
                Some(target),
                frames_per_update,
                HeadLookPace::Event,
                None,
                NECK_AT,
            );
        }
        head.chased_pose
    }

    /// The body has turned half round, so the point an event look still holds is behind it, and the
    /// listener stands 1.4 yalms ahead. The point sweeps about the neck at its own distance. It does
    /// not run through the head, which would hold the aim behind and then swing it.
    #[test]
    fn an_event_look_sweeps_about_the_neck_after_a_body_turn() {
        let start_yaw = 170.0;
        let target = aimed_at(0.0, 1.4);
        let mut left = start_yaw;
        for updates in 1..=600 {
            let offset = event_chase(start_yaw, target, 1.0, updates) - NECK_AT;
            assert!(
                (offset.length() - HEAD_LOOK_NEUTRAL_AHEAD).abs() < 1e-2,
                "distance {} after {updates}",
                offset.length()
            );
            assert!(
                offset.y.abs() < 1e-3,
                "pitched off the sweep after {updates}: {offset}"
            );
            let now = offset.z.atan2(offset.x).to_degrees();
            assert!(now >= -0.1 && now <= left + 1e-3, "{now} after {left}");
            left = now;
            if updates == 60 {
                assert!(left < 135.0, "{left} deg left after 2 s");
            }
        }
        assert!(left < 1.0, "{left} deg left after 20 s");
    }

    /// One second of an event chase ends in the same place at 15, 30 and 60 FPS.
    #[test]
    fn an_event_look_turns_at_the_same_speed_at_any_frame_rate() {
        let target = aimed_at(0.0, 1.4);
        let yaw_after_a_second = |fps: usize| {
            let offset = event_chase(120.0, target, FRAME_RATE / fps as f32, fps) - NECK_AT;
            offset.z.atan2(offset.x).to_degrees()
        };
        let paced = yaw_after_a_second(30);
        for fps in [15, 60] {
            let other = yaw_after_a_second(fps);
            assert!(
                (other - paced).abs() < 1.0,
                "{other} at {fps} FPS, {paced} at 30"
            );
        }
        assert!(paced < 70.0, "{paced} deg left of 120");
    }

    /// A model built under an event look, as 0x95 builds one, shows no bend for its first 25 frames while
    /// its point chases from the world point. A model posed before opens from 0.
    #[test]
    fn a_model_built_under_an_event_look_opens_after_25_frames() {
        let frame = Some((Quat::IDENTITY, Vec3::new(-26.0, 0.0, 8.0)));
        let target = Some(Vec3::new(1.0, -1.5, 0.5));
        let mut built = HeadLook::of_new_model();
        built.hold_for_event();
        for _ in 0..24 {
            built.advance(true, target, 1.0, HeadLookPace::Event, frame, NECK_AT);
            assert!(built.weight < 0.0, "weight {}", built.weight);
        }
        for _ in 0..2 {
            built.advance(true, target, 1.0, HeadLookPace::Event, frame, NECK_AT);
        }
        assert!(built.weight > 0.0, "weight {}", built.weight);

        let mut admitted = HeadLook::of_new_model();
        admitted.reset();
        admitted.hold_for_event();
        assert_eq!(admitted.weight, NEW_MODEL_EVENT_WEIGHT);

        let mut posed = HeadLook::of_new_model();
        posed.advance(false, None, 1.0, HeadLookPace::Face, None, NECK_AT);
        posed.hold_for_event();
        posed.advance(true, target, 1.0, HeadLookPace::Event, frame, NECK_AT);
        assert!(
            (posed.weight - 0.04).abs() < 1e-6,
            "weight {}",
            posed.weight
        );
    }

    /// A turn without a pose frame keeps the old anchor, so the held point is not lost.
    #[test]
    fn an_event_look_keeps_its_anchor_through_a_frame_without_input() {
        let start = (Quat::IDENTITY, Vec3::ZERO);
        let turned = (
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            Vec3::ZERO,
        );
        let mut head = HeadLook {
            weight: 1.0,
            chased_pose: Vec3::new(4.0, 0.0, 0.0),
            ..HeadLook::default()
        };
        head.advance(
            true,
            None,
            1.0,
            HeadLookPace::Event,
            Some(start),
            Vec3::ZERO,
        );
        head.advance(true, None, 1.0, HeadLookPace::Event, None, Vec3::ZERO);
        head.advance(
            true,
            None,
            1.0,
            HeadLookPace::Event,
            Some(turned),
            Vec3::ZERO,
        );
        let expected = look_point_actor_local(turned.0, turned.1, Vec3::new(4.0, 0.0, 0.0));
        assert!(
            (head.chased_pose - expected).length() < 1e-4,
            "{}",
            head.chased_pose
        );
    }
}

// Bounds per-frame asset-add + entity-spawn cost when several loads finish at
// once (zone-in floods); the rest stay queued and drain on subsequent frames.
const ACTOR_SPAWNS_PER_FRAME: usize = 2;
/// HD images are indivisible; an oversized image gets a frame to itself.
const ACTOR_UPLOAD_BYTES_PER_FRAME: usize = 8 * 1024 * 1024;
/// Backpressure bounds decoded images waiting behind the upload budget.
const ACTOR_LOAD_PIPELINE_CAP: usize = 2;

struct ActorUpload {
    entity_id: u32,
    key: Option<ActorPrepKey>,
    prepared: Arc<PreparedActor>,
    pending: std::collections::VecDeque<Image>,
    handles: Vec<Handle<Image>>,
    bytes: usize,
}

fn upload_actor_images(
    upload: &mut ActorUpload,
    images: &mut Assets<Image>,
    used: &mut usize,
) -> bool {
    while let Some(image) = upload.pending.front() {
        let bytes = kuluu_render_gfx::gpu_assets::image_bytes(image);
        if *used > 0 && used.saturating_add(bytes) > ACTOR_UPLOAD_BYTES_PER_FRAME {
            return false;
        }
        let image = upload.pending.pop_front().unwrap();
        upload.handles.push(images.add(image));
        *used += bytes;
        upload.bytes += bytes;
    }
    true
}

#[derive(Resource, Default)]
pub struct ActorLoadInFlight {
    queued: std::collections::VecDeque<LoadActorRequest>,
    owners: HashMap<u32, Entity>,
    uploads: std::collections::VecDeque<ActorUpload>,
    tasks: HashMap<u32, Task<Result<PreparedLoad, String>>>,
    keys: HashMap<u32, ActorPrepKey>,
    ready: std::collections::VecDeque<PendingActorSpawn>,
    cache: ActorPrepCache,
}

struct PendingActorSpawn {
    entity_id: u32,
    key: Option<ActorPrepKey>,
    prepared: Arc<PreparedActor>,
    images: Vec<Handle<Image>>,
    meshes: Option<Vec<Handle<Mesh>>>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ActorLoadDiagnosticCounts {
    pub queued: usize,
    pub preparing: usize,
    pub uploading: usize,
    pub awaiting_gpu: usize,
}

impl ActorLoadInFlight {
    pub fn diagnostic_counts(&self) -> ActorLoadDiagnosticCounts {
        ActorLoadDiagnosticCounts {
            queued: self.queued.len(),
            preparing: self.tasks.len(),
            uploading: self.uploads.len(),
            awaiting_gpu: self.ready.len(),
        }
    }

    fn retire_stale(&mut self, tracked: &crate::scene::TrackedEntities) {
        let stale: Vec<_> = self
            .owners
            .iter()
            .filter(|&(id, owner)| tracked.by_id.get(id) != Some(owner))
            .map(|(&id, _)| id)
            .collect();
        for id in stale {
            self.cancel(id);
            self.owners.remove(&id);
        }
    }

    pub(crate) fn cancel(&mut self, entity_id: u32) {
        self.queued.retain(|req| req.entity_id != entity_id);
        self.tasks.remove(&entity_id);
        self.keys.remove(&entity_id);
        self.uploads.retain(|upload| upload.entity_id != entity_id);
        self.ready.retain(|pending| pending.entity_id != entity_id);
    }
}

/// Actor half of the zone DAT load chain, plus the body fade on loaded actors.
/// `DatOverlayPlugin` configures the [`ZoneLoadSet`](kuluu_render_core::schedule_sets::ZoneLoadSet)
/// chain that orders it against zone loads.
pub struct ActorLoadPlugin;

impl Plugin for ActorLoadPlugin {
    fn build(&self, app: &mut App) {
        use kuluu_render_core::schedule_sets::{ActorBodyFadeSet, ZoneLoadSet};
        app.add_message::<crate::dat_vos2::LoadVos2Request>()
            .add_message::<LoadActorRequest>()
            .add_message::<ActorLookPublished>()
            .init_resource::<ActorLoadInFlight>()
            .add_plugins((
                crate::actor_cloth::ActorClothPlugin,
                crate::actor_highlight::ActorHighlightPlugin,
                crate::held_look_change::HeldLookChangePlugin,
            ))
            .configure_sets(
                Update,
                ActorBodyFadeSet.after(kuluu_render_core::view_camera::self_body_fade_system),
            )
            // A publication that changes the model ends the old colour task in the same update.
            .configure_sets(
                Update,
                crate::routine_colour::RoutineColourSystems.after(poll_load_actor_tasks),
            )
            .add_systems(
                Update,
                (
                    crate::look_resolver::dispatch_look_driven_models.in_set(ZoneLoadSet::Looks),
                    crate::cutscene_actor_state::release_withheld_actors
                        .before(crate::look_resolver::dispatch_look_driven_models)
                        .before(kick_load_actor_tasks),
                    (
                        kick_load_actor_tasks,
                        tick_look_change_gap,
                        crate::unbuilt_travel::track_unbuilt_travel,
                        poll_load_actor_tasks,
                        mark_actor_builds,
                    )
                        .chain()
                        .in_set(ZoneLoadSet::Actors),
                    (tick_cutscene_transpar, apply_self_body_fade)
                        .chain()
                        .in_set(ActorBodyFadeSet)
                        .after(crate::near_camera_fade::NearCameraFadeSet)
                        .after(poll_load_actor_tasks),
                ),
            );
    }
}

/// Keeps [`ActorBuildPending`] on each wire entity that has a model build in flight. It runs
/// after the publish, so the marker leaves no earlier than the new model arrives.
fn mark_actor_builds(
    mut commands: Commands,
    tracked: Res<crate::scene::TrackedEntities>,
    in_flight: Res<ActorLoadInFlight>,
    marked: Query<(), With<ActorBuildPending>>,
) {
    for (&id, &wire) in &tracked.by_id {
        match (in_flight.is_building(id), marked.contains(wire)) {
            (true, false) => {
                commands.entity(wire).try_insert(ActorBuildPending);
            }
            (false, true) => {
                commands.entity(wire).try_remove::<ActorBuildPending>();
            }
            _ => {}
        }
    }
}

pub fn kick_load_actor_tasks(
    mut commands: Commands,
    mut events: MessageReader<LoadActorRequest>,
    tracked: Res<crate::scene::TrackedEntities>,
    settings: kuluu_render_gfx::graphics::enhanced::GraphicsLevers,
    mut in_flight: ResMut<ActorLoadInFlight>,
    actor_root: Res<ActorDatRoot>,
    state: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    positions: Query<&Transform, With<kuluu_render_core::components::WorldEntity>>,
    published_keys: Query<&PublishedLookKey>,
    gaps: Query<(), With<LookChangeGap>>,
) {
    let quality = settings.texture_quality();
    in_flight.retire_stale(&tracked);
    let new_requests = !events.is_empty();
    for req in events.read() {
        let Some(&owner) = tracked.by_id.get(&req.entity_id) else {
            continue;
        };
        if !gaps.contains(owner)
            && published_keys
                .get(owner)
                .is_ok_and(|before| prep_key(&req.subject, quality).is_npc_model_change(&before.0))
        {
            commands.entity(owner).try_insert(LookChangeGap::default());
        }
        commands.entity(owner).remove::<Mesh3d>();
        in_flight.cancel(req.entity_id);
        in_flight.owners.insert(req.entity_id, owner);
        in_flight.queued.push_back(req.clone());
    }
    if new_requests {
        let self_id = state.as_ref().and_then(|state| state.snapshot.self_char_id);
        let origin = self_id
            .and_then(|id| tracked.by_id.get(&id))
            .and_then(|owner| positions.get(*owner).ok())
            .map(|tf| tf.translation);
        let distance = |id: u32| {
            tracked
                .by_id
                .get(&id)
                .and_then(|owner| positions.get(*owner).ok())
                .zip(origin)
                .map_or(f32::MAX, |(tf, origin)| {
                    tf.translation.distance_squared(origin)
                })
        };
        in_flight.queued.make_contiguous().sort_by(|a, b| {
            (Some(b.entity_id) == self_id)
                .cmp(&(Some(a.entity_id) == self_id))
                .then_with(|| distance(a.entity_id).total_cmp(&distance(b.entity_id)))
                .then_with(|| a.entity_id.cmp(&b.entity_id))
        });
    }
    let queued_count = in_flight.queued.len();
    for _ in 0..queued_count {
        let req = in_flight.queued.pop_front().unwrap();
        let key = prep_key(&req.subject, quality);
        if let Some((prepared, image_handles)) = in_flight.cache.get_and_promote(&key) {
            in_flight.ready.push_back(PendingActorSpawn {
                entity_id: req.entity_id,
                key: Some(key),
                prepared,
                images: image_handles,
                meshes: None,
            });
            continue;
        }
        if in_flight.tasks.len() + in_flight.uploads.len() >= ACTOR_LOAD_PIPELINE_CAP
            || in_flight.keys.values().any(|active| active == &key)
            || in_flight
                .uploads
                .iter()
                .any(|upload| upload.key.as_ref() == Some(&key))
        {
            in_flight.queued.push_back(req);
            continue;
        }
        let subject = req.subject.clone();
        let root_arc = actor_root.0.clone();
        let task = AsyncComputeTaskPool::get().spawn(async move {
            let root = resolve_actor_root(root_arc)?;
            let (subject, rider) = match subject {
                ActorSubject::Ridden { mount, rider } => (*mount, Some(rider)),
                other => (other, None),
            };
            let scale_subject = subject.clone();
            let mut loaded = match subject {
                ActorSubject::Ridden { .. } => Err("a mount cannot ride a mount".to_string()),
                ActorSubject::Mount { race, models } => load_mount_race(&root, race, models),
                ActorSubject::MountFile { race, file_id } => load_mount_file(&root, race, file_id),
                ActorSubject::Npc { file_id, .. } => load_npc(&root, file_id),
                ActorSubject::InitializedNpc {
                    appearance_file_id, ..
                } => load_initialized_npc(&root, appearance_file_id),
                ActorSubject::Pc {
                    race,
                    mounted,
                    equipment,
                    body,
                    main_weapon,
                    sub_weapon,
                    sub_model,
                    ranged_model,
                    npc_motion,
                    ranged_weapon,
                    ..
                } => load_pc_with_motion_family(
                    &root,
                    race,
                    mounted,
                    &equipment,
                    body,
                    main_weapon,
                    sub_weapon,
                    sub_model,
                    ranged_model,
                    npc_motion && !mounted,
                )
                .map(|mut loaded| {
                    loaded.ranged_info = ranged_weapon.and_then(|f| ranged_info_byte(&root, f));
                    loaded
                        .weapon_mesh_slots
                        .assign([main_weapon, sub_weapon, ranged_weapon]);
                    loaded
                }),
            }?;
            let scale = prepared_model_scale(&root, &scale_subject, loaded.cib, rider);
            // The parts read which texture is the environment one, so they come before the take.
            let mut parts = prepare_actor_parts(&loaded, Vec::new(), 0.0, scale);
            let (texture_names, images) =
                split_actor_textures(std::mem::take(&mut loaded.textures), quality);
            parts.texture_names = texture_names;
            Ok(PreparedLoad {
                actor: PreparedActor {
                    loaded,
                    parts,
                    scale,
                },
                images,
            })
        });
        // Newest look wins: replacing the entry drops any stale in-flight load.
        in_flight.tasks.insert(req.entity_id, task);
        in_flight.keys.insert(req.entity_id, key);
        in_flight
            .ready
            .retain(|pending| pending.entity_id != req.entity_id);
    }
}

pub fn poll_load_actor_tasks(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FfxiSkinnedMaterial>>,
    mut material_cache: ResMut<FfxiSkinnedMaterialCache>,
    mut registry: ResMut<FfxiSkinRegistry>,
    mut images: ResMut<Assets<Image>>,
    tracked: Res<crate::scene::TrackedEntities>,
    entity_mesh: Option<Res<crate::scene::EntityMesh>>,
    mut in_flight: ResMut<ActorLoadInFlight>,
    q_existing: Query<&FfxiRenderRoot>,
    q_published_key: Query<&PublishedLookKey>,
    (q_travel, builds_held): (
        Query<&crate::unbuilt_travel::UnbuiltTravel>,
        Query<(), With<crate::held_look_change::HeldLookBuild>>,
    ),
    q_world: Query<&kuluu_render_core::components::WorldEntity>,
    gpu_assets: Option<Res<kuluu_render_gfx::gpu_assets::GpuAssetResidency>>,
    withheld: crate::actor_visibility::WithheldActors,
    mut published: MessageWriter<ActorLookPublished>,
) {
    in_flight.retire_stale(&tracked);
    if in_flight.tasks.is_empty() && in_flight.ready.is_empty() && in_flight.uploads.is_empty() {
        return;
    }
    // EntityMesh only exists once a scene is loaded; park finished tasks until then.
    let Some(_) = entity_mesh else {
        return;
    };
    let mut completed: Vec<(u32, Result<PreparedLoad, String>)> = Vec::new();
    in_flight.tasks.retain(
        |entity_id, task| match future::block_on(future::poll_once(task)) {
            Some(res) => {
                completed.push((*entity_id, res));
                false
            }
            None => true,
        },
    );
    for (entity_id, prepared) in completed {
        let key = in_flight.keys.remove(&entity_id);
        match prepared {
            Ok(PreparedLoad {
                actor,
                images: cpu_images,
            }) => {
                in_flight.uploads.push_back(ActorUpload {
                    entity_id,
                    key,
                    prepared: Arc::new(actor),
                    pending: cpu_images.into(),
                    handles: Vec::new(),
                    bytes: 0,
                });
            }
            Err(e) => {
                warn!("ffxi actor load failed (entity {entity_id}): {e}");
                if let Some(&wire) = tracked.by_id.get(&entity_id) {
                    commands.entity(wire).try_remove::<(
                        LookChangeGap,
                        LookChangeAbsent,
                        crate::held_look_change::HeldLookAbsent,
                    )>();
                }
            }
        }
    }
    let mut uploaded_bytes = 0;
    while let Some(upload) = in_flight.uploads.front_mut() {
        if !upload_actor_images(upload, &mut images, &mut uploaded_bytes) {
            break;
        }
        let upload = in_flight.uploads.pop_front().unwrap();
        if let Some(key) = &upload.key {
            in_flight.cache.insert(
                key.clone(),
                Arc::clone(&upload.prepared),
                upload.handles.clone(),
                upload.bytes,
            );
        }
        in_flight.ready.push_back(PendingActorSpawn {
            entity_id: upload.entity_id,
            key: upload.key,
            prepared: upload.prepared,
            images: upload.handles,
            meshes: None,
        });
    }
    if uploaded_bytes > 0 {
        tracing::debug!(target: "actor_upload", bytes = uploaded_bytes, queued = in_flight.queued.len(), uploading = in_flight.uploads.len(), ready = in_flight.ready.len(), "actor textures published");
    }
    let ready_count = in_flight.ready.len();
    let mut spawned = 0;
    let mut prepared_looks = 0;
    for _ in 0..ready_count {
        if spawned >= ACTOR_SPAWNS_PER_FRAME {
            break;
        }

        let Some(mut pending) = in_flight.ready.pop_front() else {
            break;
        };
        if pending.meshes.is_none() {
            if prepared_looks >= ACTOR_SPAWNS_PER_FRAME {
                in_flight.ready.push_back(pending);
                continue;
            }
            prepared_looks += 1;
        }
        let mesh_handles = pending.meshes.get_or_insert_with(|| {
            pending
                .key
                .as_ref()
                .and_then(|k| in_flight.cache.mesh_handles(k, &mut meshes))
                .unwrap_or_else(|| add_part_meshes(&pending.prepared.parts, &mut meshes))
        });
        // Publish the complete look only after every part and image is resident.
        // Until then, an existing render root continues to own the visible look.
        let build_held = tracked
            .by_id
            .get(&pending.entity_id)
            .is_some_and(|&wire| builds_held.contains(wire));
        if build_held
            || gpu_assets.as_ref().is_some_and(|gpu| {
                !gpu.images_ready(&pending.images) || !gpu.meshes_ready(mesh_handles)
            })
        {
            in_flight.ready.push_back(pending);
            continue;
        }
        let PendingActorSpawn {
            entity_id,
            key,
            prepared,
            images: image_handles,
            meshes: Some(mesh_handles),
        } = pending
        else {
            unreachable!("pending look has published mesh handles");
        };
        spawned += 1;
        // The wire entity may have despawned (or been re-tracked) while the load
        // ran; resolve it fresh and drop the result if it is gone.
        let Some(&wire_entity) = tracked.by_id.get(&entity_id) else {
            continue;
        };
        commands
            .entity(wire_entity)
            .try_remove::<(LookChangeGap, LookChangeAbsent)>();

        if let Ok(FfxiRenderRoot(old_root)) = q_existing.get(wire_entity) {
            commands.entity(*old_root).try_despawn();
        }

        let root = spawn_live_actor(
            &mut commands,
            &mesh_handles,
            &image_handles,
            &mut materials,
            &mut material_cache,
            &mut registry,
            &prepared,
            wire_entity,
            entity_id,
            prepared.scale,
        );
        if q_world
            .get(wire_entity)
            .is_ok_and(|world| withheld.hides_model(world))
        {
            commands.entity(root).insert(Visibility::Hidden);
        }

        if q_travel.get(wire_entity).is_ok_and(|travel| travel.moved) {
            crate::unbuilt_travel::credit_travel(&mut commands, root);
        }
        commands
            .entity(wire_entity)
            .try_remove::<crate::unbuilt_travel::UnbuiltTravel>();
        commands.entity(wire_entity).remove::<Mesh3d>();
        commands
            .entity(wire_entity)
            .try_insert(FfxiRenderRoot(root));
        let seat_change_only = key.as_ref().is_some_and(|key| {
            q_published_key
                .get(wire_entity)
                .is_ok_and(|before| key.differs_only_in_seat(&before.0))
        });
        let npc_model_changed = key.as_ref().is_some_and(|key| {
            q_published_key
                .get(wire_entity)
                .is_ok_and(|before| key.is_npc_model_change(&before.0))
        });
        match key.clone() {
            Some(key) => commands
                .entity(wire_entity)
                .try_insert(PublishedLookKey(key)),
            None => commands
                .entity(wire_entity)
                .try_remove::<PublishedLookKey>(),
        };
        published.write(ActorLookPublished {
            wire_entity,
            actor_root: root,
            seat_change_only,
            npc_model_changed,
        });

        // Animated mob extents need their own camera/picking policy (BakedActor, scene.rs);
        // locator metadata is independent. A player drawn as a model file (costume, monster
        // form) still reads the active model, so its camera anchor follows it. Any other actor
        // drops the measured extents of a replaced body.
        let model_file = matches!(
            key.as_ref(),
            Some(ActorPrepKey::Npc { .. } | ActorPrepKey::InitializedNpc { .. })
        );
        let player = crate::scene::mount_actor_rider(entity_id).is_none()
            && q_world
                .get(wire_entity)
                .is_ok_and(|world| world.kind == kuluu_snapshot::EntityKind::Pc);
        if crate::scene::mount_actor_rider(entity_id).is_some() {
            let lift = prepared
                .loaded
                .cib
                .as_ref()
                .map_or(0.0, Cib::rider_camera_lift);
            commands
                .entity(wire_entity)
                .insert(crate::riding_camera::RiderCameraLift(lift));
        } else if let Some(span) = prepared.loaded.skeleton.riding_height_span() {
            commands
                .entity(wire_entity)
                .insert(crate::riding_camera::RidingBoxSpan(span));
        } else {
            commands
                .entity(wire_entity)
                .try_remove::<crate::riding_camera::RidingBoxSpan>();
        }
        match prepared.parts.bounds {
            Some((lo, hi)) if !model_file || player => {
                commands.entity(wire_entity).insert(BakedActor {
                    min_mesh_y: lo.y,
                    actor_height: (hi.y - lo.y).max(0.1),
                    skeleton_span: prepared.loaded.skeleton.height_span(),
                    riding_span: None,
                });
            }
            _ if model_file => {
                commands.entity(wire_entity).try_remove::<BakedActor>();
            }
            _ => {}
        }
    }
}

/// The opacity a running event set on a wire entity with 0x6C TRANSPAR
/// (ffxi-event/src/cue.rs Transpar). [`apply_self_body_fade`] multiplies it into
/// every part, so it also covers a model that reloads while it is set.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CutsceneOpacity(pub f32);

/// The blend alphas of an actor at `near_factor` from the camera eye.
fn near_fade_blend_alpha(near_factor: f32) -> FadeAlpha {
    actor_colour_blend_alpha(near_factor)
}

impl CutsceneOpacity {
    /// The blend alphas that draw this event opacity. The stored-byte alpha infers the gain of
    /// an actor colour alpha: the one recorded event opacity, 0.375, fits display alpha 0.43
    /// (docs/near-camera-fade-blend-model-implement-084c-w232-20261224.json). The linear-light
    /// alpha takes no gain.
    pub fn fade_alpha(self) -> FadeAlpha {
        let opacity = self.0.clamp(0.0, 1.0);
        FadeAlpha {
            stored_bytes: actor_colour_blend_alpha(opacity).stored_bytes,
            linear_light: linear_blend_alpha(opacity),
        }
    }

    /// Whether the event hides the whole body.
    pub fn hides_body(self) -> bool {
        self.0 <= 0.0
    }

    /// The display alpha of [`Self::fade_alpha`].
    pub fn blend_alpha(self) -> f32 {
        self.fade_alpha().stored_bytes
    }
}

/// A 0x6C TRANSPAR fade running on a wire entity: drives its
/// [`CutsceneOpacity`] to `end` over `total_secs`. The fade starts from the entity's current
/// event opacity, or from the alpha that a routine colour stage left, and takes that alpha over.
/// Removed on completion.
#[derive(Component)]
pub struct CutsceneTranspar {
    pub end: f32,
    pub total_secs: f32,
    pub elapsed: f32,
    start: Option<f32>,
}

impl CutsceneTranspar {
    pub fn new(end: f32, total_secs: f32) -> Self {
        Self {
            end,
            total_secs,
            elapsed: 0.0,
            start: None,
        }
    }
}

/// Drives the 0x6C TRANSPAR fades queued by a running cutscene:
/// ffxi-event/src/cue.rs Transpar.
pub fn tick_cutscene_transpar(
    time: Res<Time>,
    mut commands: Commands,
    mut q_fade: Query<(
        Entity,
        &mut CutsceneTranspar,
        Option<&CutsceneOpacity>,
        Option<&mut crate::routine_colour::RoutineActorColour>,
    )>,
) {
    for (wire_entity, mut fade, current, routine) in &mut q_fade {
        let start = *fade.start.get_or_insert_with(|| {
            let routine_alpha = routine.map_or(1.0, |mut colour| colour.hand_over_alpha());
            current.map_or(routine_alpha, |opacity| opacity.0)
        });
        fade.elapsed += time.delta_secs();
        let progress = (fade.elapsed / fade.total_secs).clamp(0.0, 1.0);
        let opacity = start + (fade.end - start) * progress;
        let mut entity = commands.entity(wire_entity);
        entity.insert(CutsceneOpacity(opacity));
        if progress >= 1.0 {
            entity.remove::<CutsceneTranspar>();
        }
    }
}

/// Draws the self body, its ridden mount and any actor near the camera eye at a partial opacity.
/// The self body and mount follow the camera's [`kuluu_render_core::view_camera::SelfBodyFade`]; every actor also
/// multiplies its [`crate::near_camera_fade::NearCameraFade`] and its event [`CutsceneOpacity`].
/// [`crate::event_full_alpha::EventFullAlpha`] overrides the event opacity.
/// Parts blend while the opacity is partial and return to the alpha-tested materials once it is
/// opaque. A partial fade draws each part after a depth-only sibling, so the far side of the body
/// stays hidden behind the near side.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn apply_self_body_fade(
    mut commands: Commands,
    fade: Res<kuluu_render_core::view_camera::SelfBodyFade>,
    mut applied: Local<HashMap<Entity, f32>>,
    q_actors: Query<(
        &FfxiRenderRoot,
        Option<&kuluu_render_core::components::WorldEntity>,
        Option<&crate::near_camera_fade::NearCameraFade>,
        Option<&CutsceneOpacity>,
        Has<crate::event_full_alpha::EventFullAlpha>,
        Has<kuluu_render_core::components::IsSelf>,
    )>,
    q_children: Query<&Children>,
    mut q_parts: Query<
        (
            &FfxiInstanceSlot,
            &Mesh3d,
            &mut MeshMaterial3d<FfxiSkinnedMaterial>,
            Option<&bevy::camera::visibility::RenderLayers>,
            Has<crate::actor_arrival::WholeActorFadePart>,
            Has<crate::actor_arrival::SelfFadeComposite>,
        ),
        With<FfxiActorMeshChild>,
    >,
    q_depth: Query<(), With<crate::actor_arrival::SelfFadeDepth>>,
    mut registry: ResMut<FfxiSkinRegistry>,
    mut material_cache: ResMut<FfxiSkinnedMaterialCache>,
    mut materials: ResMut<Assets<FfxiSkinnedMaterial>>,
) {
    let self_id = q_actors
        .iter()
        .find_map(|(_, world, _, _, _, is_self)| world.filter(|_| is_self).map(|world| world.id));
    applied.retain(|root, _| q_children.contains(*root));
    for (root, world, near, event, full, is_self) in &q_actors {
        let event = event.filter(|_| !full);
        let rides_self = !is_self
            && world
                .and_then(|world| crate::scene::mount_actor_rider(world.id))
                .is_some_and(|rider| Some(rider) == self_id);
        let camera = if is_self || rides_self {
            fade.opacity
        } else {
            1.0
        };
        let alpha = FadeAlpha::same(camera)
            * near.map_or(FadeAlpha::OPAQUE, |near| near_fade_blend_alpha(near.0))
            * event.map_or(FadeAlpha::OPAQUE, |event| event.fade_alpha());
        // The linear-light alpha is below 1 whenever either alpha is, so it decides the phase.
        let opacity = alpha.linear_light;
        // Opaque parts already match their spawn state, so only the frame that ends a fade writes.
        let last = applied.get(&root.0).copied().unwrap_or(1.0);
        if opacity >= 1.0 && last >= 1.0 {
            continue;
        }
        if opacity >= 1.0 {
            applied.remove(&root.0);
        } else {
            applied.insert(root.0, opacity);
        }
        let fading = opacity < 1.0;
        let Ok(children) = q_children.get(root.0) else {
            continue;
        };
        for &child in children {
            let Ok((slot, mesh, mut material, layers, composited, self_composite)) =
                q_parts.get_mut(child)
            else {
                continue;
            };
            registry.set_instance_opacity(slot.0, alpha);
            let Some(current) = materials.get(&material.0) else {
                continue;
            };
            let textures = BodyTextures::of(current);
            // An arrival composite keeps the part blended; its end restores the phase.
            if current.fading != (fading || composited) {
                material.0 = material_cache.get_for_phase(
                    textures.clone(),
                    fading || composited,
                    &mut materials,
                );
            }
            let partial = fading && opacity > 0.0;
            if partial && !self_composite && !composited {
                let depth = material_cache.get_depth_only(textures, &mut materials);
                crate::actor_arrival::begin_self_fade_composite(
                    &mut commands,
                    child,
                    root.0,
                    mesh.0.clone(),
                    depth,
                    slot.0,
                    layers,
                );
            } else if !partial && self_composite {
                let siblings = q_children
                    .get(child)
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|&sibling| q_depth.contains(sibling));
                crate::actor_arrival::end_self_fade_composite(
                    &mut commands,
                    child,
                    composited,
                    siblings,
                );
            }
        }
    }
}

#[cfg(test)]
mod self_body_fade_tests {
    use super::*;
    use bevy::asset::{AssetApp, AssetPlugin};

    #[test]
    fn a_partial_fade_blends_the_self_body_and_an_opaque_one_restores_it() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<FfxiSkinnedMaterial>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<FfxiSkinnedMaterialCache>()
            .init_resource::<kuluu_render_core::view_camera::SelfBodyFade>()
            .add_systems(Update, apply_self_body_fade);
        let world = app.world_mut();
        let opaque = world.resource_scope(|world, mut cache: Mut<FfxiSkinnedMaterialCache>| {
            cache.get_or_create(
                None,
                &mut world.resource_mut::<Assets<FfxiSkinnedMaterial>>(),
            )
        });
        let part = |world: &mut World, root: Entity| {
            let slot = world
                .resource_mut::<FfxiSkinRegistry>()
                .alloc_instance(FfxiInstance {
                    opacity: 1.0,
                    ..Default::default()
                });
            let entity = world
                .spawn((
                    FfxiInstanceSlot(slot),
                    Mesh3d::default(),
                    MeshMaterial3d(opaque.clone()),
                    FfxiActorMeshChild,
                    ChildOf(root),
                ))
                .id();
            (slot, entity)
        };
        let self_root = world.spawn_empty().id();
        let other_root = world.spawn_empty().id();
        let mount_root = world.spawn_empty().id();
        let other_mount_root = world.spawn_empty().id();
        let world_entity = |id| kuluu_render_core::components::WorldEntity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Pc,
        };
        world.spawn((
            kuluu_render_core::components::IsSelf,
            world_entity(7),
            FfxiRenderRoot(self_root),
        ));
        world.spawn(FfxiRenderRoot(other_root));
        world.spawn((
            world_entity(crate::scene::mount_actor_id(7)),
            FfxiRenderRoot(mount_root),
        ));
        world.spawn((
            world_entity(crate::scene::mount_actor_id(8)),
            FfxiRenderRoot(other_mount_root),
        ));
        let (self_slot, self_part) = part(world, self_root);
        let (other_slot, other_part) = part(world, other_root);
        let (mount_slot, mount_part) = part(world, mount_root);
        let (other_mount_slot, other_mount_part) = part(world, other_mount_root);
        let state = |app: &App, slot: u32, entity: Entity| {
            let world = app.world();
            let handle = &world
                .get::<MeshMaterial3d<FfxiSkinnedMaterial>>(entity)
                .unwrap()
                .0;
            let fading = world
                .resource::<Assets<FfxiSkinnedMaterial>>()
                .get(handle)
                .unwrap()
                .fading;
            (
                world.resource::<FfxiSkinRegistry>().instance_opacity(slot),
                fading,
            )
        };

        app.world_mut()
            .resource_mut::<kuluu_render_core::view_camera::SelfBodyFade>()
            .opacity = 0.5;
        app.update();
        assert_eq!(state(&app, self_slot, self_part), (0.5, true));
        assert_eq!(state(&app, other_slot, other_part), (1.0, false));
        assert_eq!(state(&app, mount_slot, mount_part), (0.5, true));
        let depth_siblings = |app: &mut App| {
            app.world_mut()
                .query_filtered::<&ChildOf, With<crate::actor_arrival::SelfFadeDepth>>()
                .iter(app.world())
                .map(|parent| parent.parent())
                .collect::<Vec<_>>()
        };
        let mut siblings = depth_siblings(&mut app);
        siblings.sort();
        let mut fading_parts = vec![self_part, mount_part];
        fading_parts.sort();
        assert_eq!(siblings, fading_parts);
        assert_eq!(
            state(&app, other_mount_slot, other_mount_part),
            (1.0, false)
        );

        app.world_mut()
            .resource_mut::<kuluu_render_core::view_camera::SelfBodyFade>()
            .opacity = 1.0;
        app.update();
        assert_eq!(state(&app, self_slot, self_part), (1.0, false));
        assert_eq!(state(&app, mount_slot, mount_part), (1.0, false));
        assert!(depth_siblings(&mut app).is_empty());
        assert_eq!(
            app.world()
                .get::<MeshMaterial3d<FfxiSkinnedMaterial>>(self_part)
                .unwrap()
                .0,
            opaque
        );
    }

    #[test]
    fn the_near_camera_factor_multiplies_the_self_fade_and_fades_other_actors() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<FfxiSkinnedMaterial>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<FfxiSkinnedMaterialCache>()
            .init_resource::<kuluu_render_core::view_camera::SelfBodyFade>()
            .add_systems(Update, apply_self_body_fade);
        let world = app.world_mut();
        let opaque = world.resource_scope(|world, mut cache: Mut<FfxiSkinnedMaterialCache>| {
            cache.get_or_create(
                None,
                &mut world.resource_mut::<Assets<FfxiSkinnedMaterial>>(),
            )
        });
        let actor = |world: &mut World, is_self: bool, near: f32| {
            let root = world.spawn_empty().id();
            let slot = world
                .resource_mut::<FfxiSkinRegistry>()
                .alloc_instance(FfxiInstance {
                    opacity: 1.0,
                    ..Default::default()
                });
            world.spawn((
                Mesh3d::default(),
                MeshMaterial3d(opaque.clone()),
                FfxiInstanceSlot(slot),
                FfxiActorMeshChild,
                ChildOf(root),
            ));
            let mut wire = world.spawn((
                FfxiRenderRoot(root),
                crate::near_camera_fade::NearCameraFade(near),
            ));
            if is_self {
                wire.insert(kuluu_render_core::components::IsSelf);
            }
            (slot, wire.id())
        };
        let (self_slot, _) = actor(world, true, 0.5);
        let (npc_slot, _) = actor(world, false, 0.25);
        let (far_slot, _) = actor(world, false, 1.0);
        let (event_slot, event_wire) = actor(world, false, 1.0);
        world.entity_mut(event_wire).insert(CutsceneOpacity(0.375));
        let (edge_slot, edge_wire) = actor(world, false, 1.0);
        world.entity_mut(edge_wire).insert(CutsceneOpacity(0.9));
        let (held_slot, held_wire) = actor(world, false, 1.0);
        world.entity_mut(held_wire).insert((
            CutsceneOpacity(0.0),
            crate::event_full_alpha::EventFullAlpha,
        ));
        world
            .resource_mut::<kuluu_render_core::view_camera::SelfBodyFade>()
            .opacity = 0.5;
        app.update();
        let registry = app.world().resource::<FfxiSkinRegistry>();
        assert_eq!(
            registry.instance_opacity(self_slot),
            0.5 * near_fade_blend_alpha(0.5).stored_bytes
        );
        assert_eq!(
            registry.instance_opacity(npc_slot),
            near_fade_blend_alpha(0.25).stored_bytes
        );
        assert_eq!(
            near_fade_blend_alpha(0.85),
            FadeAlpha::OPAQUE,
            "opaque below factor 1"
        );
        // The camera fade has no exponent; the near and event fades keep theirs.
        for (slot, linear_light) in [
            (self_slot, 0.5 * 0.765),
            (npc_slot, 0.516),
            (event_slot, 0.572),
            (edge_slot, 0.942),
            (far_slot, 1.0),
        ] {
            let got = registry.instance(slot).linear_opacity;
            assert!((got - linear_light).abs() < 0.001, "{slot}: {got}");
        }
        assert_eq!(registry.instance_opacity(edge_slot), 1.0);
        assert_eq!(registry.instance_opacity(far_slot), 1.0);
        assert_eq!(
            registry.instance_opacity(held_slot),
            1.0,
            "0xA4 keeps the body over a 0x6C fade to 0"
        );
        assert!(
            (registry.instance_opacity(event_slot) - 0.469).abs() < 1e-3,
            "a 0x6C event opacity draws through the same blended path at its display alpha"
        );
        // Only a fading part may enter the byte-space path; a far actor keeps its opaque draw.
        let slots = [self_slot, npc_slot, event_slot, far_slot];
        let mut parts = app
            .world_mut()
            .query::<(&FfxiInstanceSlot, &MeshMaterial3d<FfxiSkinnedMaterial>)>();
        let world = app.world();
        let materials = world.resource::<Assets<FfxiSkinnedMaterial>>();
        let mut eligible = [false; 4];
        for (slot, material) in parts.iter(world) {
            if let Some(at) = slots.iter().position(|wanted| *wanted == slot.0) {
                eligible[at] = materials.get(&material.0).unwrap().byte_space_eligible();
                assert_eq!(material.0 != opaque, eligible[at]);
            }
        }
        assert_eq!(eligible, [true, true, true, false]);
        let mut parts = app
            .world_mut()
            .query::<(&FfxiInstanceSlot, &MeshMaterial3d<FfxiSkinnedMaterial>)>();
        let world = app.world();
        let materials = world.resource::<Assets<FfxiSkinnedMaterial>>();
        let edge = parts.iter(world).find(|(slot, _)| slot.0 == edge_slot);
        assert!(
            materials.get(&edge.unwrap().1 .0).unwrap().fading,
            "an event opacity that only linear light shows still blends"
        );
    }
}

// Presentation tuning for the optional enhanced reveal. It is not a reference timing.
const MORPH_DURATION: f32 = 32.0 / 60.0;

pub fn tick_morph_in(
    time: Res<Time>,
    mut commands: Commands,
    mut q_morph: Query<(Entity, &mut kuluu_render_core::components::MorphIn)>,
    q_actor: Query<&FfxiRenderActor>,
    mut registry: ResMut<FfxiSkinRegistry>,
) {
    for (wire_entity, mut morph) in &mut q_morph {
        morph.elapsed += time.delta_secs();
        let progress = (morph.elapsed / MORPH_DURATION).clamp(0.0, 1.0);
        if let Ok(actor) = q_actor.get(morph.actor_root) {
            for &slot in actor.instance_slots() {
                registry.set_instance_reveal(slot, progress);
            }
        }
        if progress >= 1.0 {
            commands
                .entity(wire_entity)
                .remove::<kuluu_render_core::components::MorphIn>();
        }
    }
}

pub fn finish_actor_reveal(
    trigger: On<Discard<kuluu_render_core::components::MorphIn>>,
    q: Query<&kuluu_render_core::components::MorphIn>,
    actors: Query<&FfxiRenderActor>,
    mut registry: ResMut<FfxiSkinRegistry>,
) {
    let Ok(morph) = q.get(trigger.event().event_target()) else {
        return;
    };
    if let Ok(actor) = actors.get(morph.actor_root) {
        for &slot in actor.instance_slots() {
            registry.set_instance_reveal(slot, 1.0);
        }
    }
}

// Map an observed entity's broadcast animation byte (server_status / ANIMATIONTYPE)
// to its persistent rest pose. `/heal`, `/sit` and `/sitchair` ride the same animation
// channel the server uses for engage and fishing. vendor/server/data/enums/animation.yaml.
fn observed_rest_kind(animation: u8) -> ffxi_actor::actor_state::RestKind {
    use ffxi_actor::actor_state::RestKind;
    use ffxi_proto::decode::animation;
    match animation {
        animation::HEALING => RestKind::Heal,
        animation::SIT => RestKind::Sit,
        // A crafter kneels under its work effect; the reference runs the model's `res0` kneel.
        animation::SYNTH => RestKind::Kneel,
        _ if animation::chair_index(animation).is_some() => RestKind::Chair,
        _ => RestKind::None,
    }
}

/// Standard-joint index of the seat a rider of `race` occupies on a mount. Mount
/// skeletons carry one per playable race because each sits differently; the block
/// starts at 48 and is indexed by the look race less one.
/// research/xim resource/SkeletonInstance.kt, applyMountAttachTransform.
fn saddle_joint_index(race: u8) -> Option<usize> {
    const SADDLE_JOINT_BASE: usize = 48;
    const PLAYABLE_RACES: u8 = 8;
    (1..=PLAYABLE_RACES)
        .contains(&race)
        .then(|| SADDLE_JOINT_BASE + usize::from(race - 1))
}

/// How a rider sits on a mount that holds it.
#[derive(Clone, Copy)]
struct RiderSeat {
    attach: MountAttach,
    /// The digit on the rider's clip names.
    pose: u8,
    name_rise: f32,
}

/// Where the rider's seat point rests on the mount it is riding, in the
/// mount's skeleton space. Both actors share a world transform, so the mount's
/// own pose needs no reframing to be read as the rider's.
///
/// A chocobo pins nothing. The rider's own mounted clip carries the hip to the
/// saddle, and the reference draws it there for each race and gait: the hip
/// height equals the race scale times the bind chain plus the clip translation
/// (docs/chocobo-rider-seat-observations-implement-084c-w761-20261226.json).
pub fn mount_seat_local(
    mount_pose: &[Mat4],
    mount_skeleton: &Skeleton,
    rider_race: u8,
    chocobo: bool,
) -> Option<Vec3> {
    if chocobo {
        return None;
    }
    let joint = saddle_joint_index(rider_race)?;
    standard_joint_world_position(mount_pose, mount_skeleton, joint)
}

// Clone only (not Copy): `name` is a String.
#[derive(Clone)]
pub struct SnapshotActorState {
    name: Option<String>,
    /// The entity's wire animation byte (`enum ANIMATIONTYPE`,
    /// vendor/server/data/enums/animation.yaml). A mount actor has no entry of its own and carries its
    /// rider's byte.
    animation: u8,
    // Head-look: facetarget is a targid (act_index), so resolve it to the world_id
    // the position maps are keyed by. Distinct from bt_target_id (the combat-claim
    // UniqueNo), which only turns the head mid-combat and lives in a different
    // id-space — see vendor/server char_update.cpp Flags0.facetarget.
    face_target: u16,
    /// The record's own model variant 2; a PC record authors none.
    motion_variant_two: bool,
    /// Every entity but a player starts its model's battle routines.
    battle_routines: bool,
    // Engaged combat stance is the server's animation byte (ANIMATION_ATTACK),
    // set on every entity at engage and broadcast in the General block — see LSB
    // CBattleEntity::OnEngage, vendor/server/src/map/entities/battle_entity.h. The
    // reactor goal only *predicts* self-engage for snappy feedback before the
    // server echoes, and only some UIs set it, so it can't be the source of truth.
    engaged: bool,
    dead: bool,
    /// The status is `DISAPPEAR`: the reference holds no actor, so no motion fills its slot.
    disappeared: bool,
    // The server broadcasts the fsh* and /heal//sit states in the entity's
    // animation byte (server_status), the same channel as engage. Self takes
    // its rest pose from RestStance and its fishing pose from
    // crate::fishing_rod::angler_phase, so these are consulted only for observed entities.
    fishing_phase: Option<u8>,
    rest: ffxi_actor::actor_state::RestKind,
    /// Set on a mount actor and on the rider sitting on it. Both play `chi?`:
    /// the mount its carrying pose, the rider the matching seat
    /// (research/xim poc/Actor.kt, Actor.getIdleAnimationId).
    mount_or_chocobo: bool,
    /// A mount actor stands where its rider stands and moves when the rider
    /// moves, so its gait is read from the rider's motion, not its own — it has
    /// no entry of its own in the position stream.
    motion_from: Option<u32>,
    /// Look race of the rider, on a mount actor's entry. Every mount skeleton
    /// carries one saddle joint per playable race, because each sits differently.
    rider_race: u8,
    /// Set on a mount actor's entry when it is a ridden chocobo, whose rider is
    /// seated by their animation rather than pinned to a saddle joint.
    mount_is_chocobo: bool,
    /// Set on a mount actor's entry for a mount other than a chocobo.
    mount_id: Option<u8>,
    /// Special-pose wire state (raw animationsub, hidden flag, last-triggered routine),
    /// advanced from the entity's status/animationsub transitions by
    /// [`ffxi_actor::actor_state::next_special_pose`]. Drives the named-routine clip override in
    /// [`advance_actor_pose`]; models without that routine get plain locomotion.
    special: ffxi_actor::actor_state::SpecialPose,
    /// The 0x0E speed/animationSpeed bytes for entities whose motion is wire-driven (the chase
    /// model's Mob/Pc/Pet/Npc); `None` on the transform-delta fallback path. Gait rule:
    /// run = speed > speed_base (LSB UpdateSpeed multiplies `speed` only). Mount entries carry
    /// their rider's values because a mount actor has no motion of its own.
    wire_gait: Option<(u8, u8)>,
    /// A PC's animationSpeed byte, the base its seen ground speed is measured against when choosing
    /// its locomotion clip and rate (`crate::actor_motion::observed_motion_speed`). `None` for other kinds.
    pc_speed_base: Option<u8>,
    /// [`crate::actor_motion::monster_form_walk_limit`].
    pc_walk_limit: Option<f32>,
    /// This entity's half of the look-at gate chain: whether its stamped record Type makes it aimable
    /// at all (`crate::look_at_gates::look_at_target_record_allows`). Identified binary: the client stamps
    /// that byte at `ent+0xEE` from the 0x0E `look.size` (`FFXiMain.dll retail-2026-09` RVA 0x9C916), and
    /// doors, lifts and ships are never look-at targets.
    /// Read when an *observer* resolves its look point, so a door in the way of a head turn releases
    /// the aim instead of bending towards it.
    look_at_target_record_allowed: bool,
}

impl SnapshotActorState {
    /// The entry of a rod actor: no wire record, no motion of its own, and its angler's phase.
    fn fishing_rod(fishing_phase: Option<u8>) -> Self {
        Self {
            name: None,
            animation: ffxi_proto::decode::animation::NONE,
            face_target: 0,
            motion_variant_two: false,
            battle_routines: false,
            engaged: false,
            dead: false,
            disappeared: false,
            fishing_phase,
            rest: ffxi_actor::actor_state::RestKind::None,
            mount_or_chocobo: false,
            motion_from: None,
            rider_race: 0,
            mount_is_chocobo: false,
            mount_id: None,
            special: ffxi_actor::actor_state::SpecialPose::default(),
            wire_gait: None,
            pc_speed_base: None,
            pc_walk_limit: None,
            look_at_target_record_allowed: false,
        }
    }
}

/// Per-entity lookups derived from `SceneState.snapshot.entities`, rebuilt only
/// when the snapshot resource actually changes (its dirty flag bypasses change
/// detection on empty poll frames, so `is_changed` is truthful).
#[derive(Default)]
pub struct LiveSnapshotIndex {
    by_id: HashMap<u32, SnapshotActorState>,
    id_by_targid: HashMap<u16, u32>,
}

/// Per-frame scratch maps rebuilt every tick by [`tick_live_ffxi_actors`]. Grouped into one
/// `Local` so the system stays within Bevy's 16-parameter fn-item arity limit. `pub` like
/// [`LiveSnapshotIndex`]: the modules that schedule this system with `.before()`/`.after()` read
/// the Local parameter type, so it is visible to them. The two `prev_` fields are cross-snapshot
/// memory, not per-frame scratch: they persist across frames and are pruned only on despawn.
#[derive(Default)]
pub struct FrameScratch {
    /// Each rendered actor's attach point 3 in world space — the look-at target (FFXiMain.dll
    /// retail-2026-09 RVA 0xD5C86 reads `[target_vt + 0x1C4](3)`).
    neck_look_point: HashMap<u32, Vec3>,
    /// Each talking actor's listener point in world space, keyed by the talker's id
    /// (`crate::event_head_look`).
    event_listener_point: HashMap<u32, Vec3>,
    mount_attach: HashMap<u32, RiderSeat>,
    /// The entity hp_pct last observed per entity id. A 0 -> >0 transition on the next snapshot
    /// is a Raise and clears that entity's Defeated latch (DeadFromAction).
    prev_dead: HashMap<u32, bool>,
    /// Self's deadness as of the last snapshot (party row / homepoint timer channel; self's own
    /// entity hp_pct only updates when CHAR_PC carries UPDATE_HP). A true -> false transition is
    /// a Raise of self.
    prev_self_dead: Option<bool>,
    /// This pass's live entity ids and raised set, cleared at the top of each changed-snapshot
    /// pass instead of allocated per frame (the neck_look_point/mount_attach pattern below).
    live_ids: std::collections::HashSet<u32>,
    raised: std::collections::HashSet<u32>,
    /// Routines queued this frame onto entities that had no ActiveSchedulers yet; flushed after
    /// the special-pose loop so same-batch queues merge instead of overwriting. The system sits
    /// at Bevy's 16-parameter limit, so this rides in FrameScratch rather than as a Local.
    pending_routine_inserts:
        std::collections::HashMap<Entity, Vec<crate::routine_timeline::ActiveScheduler>>,
    /// Special-pose and load routines triggered before their actor's model loaded, in trigger
    /// order. Cross-frame memory like `prev_dead`: each runs once when its actor appears and is
    /// dropped when its entity leaves the tracked set.
    waiting_routines: Vec<(u32, [u8; 4])>,
    /// Received pops that have not started yet. Cross-frame memory like `waiting_routines`, but
    /// each actor holds one.
    pops: pop_routine::PopRequests,
    /// Engaged actors that died and whose `bton` has not started yet. Cross-frame memory: see
    /// [`take_due_death_routines`].
    dying_routines: Vec<u32>,
    /// The animation byte last observed per non-PC entity, for [`settled_state_routine`].
    prev_animation: HashMap<u32, u8>,
    /// The status gate of each seen entity, which outlives its actor. A status that changes while
    /// a model loads is applied when the model is ready, as in the reference (30261102_0, VA
    /// 0x1008EB65). Pruned to the live ids.
    status_gates: HashMap<u32, crate::self_battle_status::ActorStatusGate>,
    /// The actor root each entity's model-ready step last ran on. Cross-frame memory like
    /// `special_mem`, pruned to the same live ids and cleared while the entity is hidden. See
    /// [`rebuilt_root_inits`] and [`model_ready_routines`].
    init_roots: HashMap<u32, Entity>,
    /// The entities that own an actor, for the arrival routine. Cross-frame memory, pruned to the
    /// live ids.
    actors_built: special_spawn::ActorsBuilt,
}

/// The `init` routines owed to actor roots that were rebuilt after their load routine ran.
///
/// A model re-dispatch for a tracked entity (`look_resolver::dispatch_look_driven_models`)
/// despawns its actor root and spawns another one, even when the model id is unchanged. The
/// reference repeats its model-ready step on every model build
/// (docs/actor-128-high-bits-static-survey-8d0c-w118-20261209.json), so each rebuilt root owes
/// one `init`. `init` sets the model's mesh slots and can stop the auto-run generators the new
/// root restarts (an indrik's idle `ids0` stops its aura).
///
/// The pose routine of the current animation sub follows `init`, in the order
/// [`ffxi_actor::actor_state::next_special_pose`] uses on resurface. `init` sets the model's
/// plain mesh slots, so a posed model (an opened mimic) needs the pose routine after it.
///
/// `actors` lists the visible actors, as (world id, root). An entity with no recorded root gets
/// its first `init` from the special-pose trigger instead.
/// `pending` is true for an entity whose `init` already waits or runs this frame. A world id
/// listed twice is skipped until the old root is gone.
fn rebuilt_root_inits(
    init_roots: &HashMap<u32, Entity>,
    actors: impl IntoIterator<Item = (u32, Entity)>,
    pending: impl Fn(u32) -> bool,
    animation_sub: impl Fn(u32) -> u8,
) -> Vec<(u32, [u8; 4])> {
    let mut roots: HashMap<u32, Option<Entity>> = HashMap::new();
    for (world_id, root) in actors {
        roots
            .entry(world_id)
            .and_modify(|seen| *seen = None)
            .or_insert(Some(root));
    }
    let mut owed: Vec<u32> = roots
        .into_iter()
        .filter_map(|(world_id, root)| {
            let root = root?;
            let last = init_roots.get(&world_id)?;
            (*last != root && !pending(world_id)).then_some(world_id)
        })
        .collect();
    owed.sort_unstable();
    owed.into_iter()
        .flat_map(|world_id| {
            let pose = ffxi_actor::actor_state::special_routine(animation_sub(world_id));
            std::iter::once(LOAD_ROUTINE)
                .chain(pose)
                .map(move |routine| (world_id, routine))
        })
        .collect()
}

const LOAD_ROUTINE: [u8; 4] = *b"init";

/// The routine an actor already in animation byte [`SETTLED_STATE_ANIMATION`] plays after
/// `init`: the model's arrival in that state.
const SETTLED_STATE_ROUTINE: [u8; 4] = *b"inte";
const SETTLED_STATE_ANIMATION: u8 = 0x22;
const FISHING_REPLAY_ANIMATIONS: [u8; 3] = [6, 0x32, 0x38];

/// What the reference runs on the first frame a built model is ready, by the actor's record
/// kind and animation byte (docs/actor-128-high-bits-static-survey-8d0c-w118-20261209.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InitialMotion {
    Load,
    LoadThenSettled,
    /// A seated actor runs no `init`. The pose pass holds its chair pose.
    Seated,
    /// A fishing actor replays its status motion, which the pose pass holds, and runs no `init`.
    FishingReplay,
    /// Doors, lifts and ships run no initial motion.
    Fixture,
}

impl InitialMotion {
    fn routines(self) -> &'static [[u8; 4]] {
        match self {
            Self::Load => &[LOAD_ROUTINE],
            Self::LoadThenSettled => &[LOAD_ROUTINE, SETTLED_STATE_ROUTINE],
            Self::Seated | Self::FishingReplay | Self::Fixture => &[],
        }
    }
}

fn initial_motion(fixture: bool, animation: u8) -> InitialMotion {
    if fixture {
        InitialMotion::Fixture
    } else if animation == SETTLED_STATE_ANIMATION {
        InitialMotion::LoadThenSettled
    } else if ffxi_proto::decode::animation::chair_index(animation).is_some() {
        InitialMotion::Seated
    } else if FISHING_REPLAY_ANIMATIONS.contains(&animation) {
        InitialMotion::FishingReplay
    } else {
        InitialMotion::Load
    }
}

/// Whether the model's arrival in the settled state starts a motion that one of its clips can play.
fn arrival_plays_a_motion(
    routines: &HashMap<DatId, Scheduler>,
    animations: &[SkeletonAnimation],
) -> bool {
    let lookup = crate::routine_timeline::RoutineLookup::new().with_actor(routines);
    crate::routine_timeline::ActiveScheduler::from_routine(&lookup, &SETTLED_STATE_ROUTINE)
        .is_some_and(|arrival| {
            arrival
                .stages
                .iter()
                .filter(|t| t.stage.kind == ffxi_dat::scheduler::StageKind::Motion)
                .any(|t| {
                    let clip = DatId::from_name(&t.stage.id);
                    animations
                        .iter()
                        .any(|a| a.id.parameterized_match(&clip) && is_usable_clip(a))
                })
        })
}

/// The animation byte the model-ready step reads. The own character's is its server status,
/// since its scene entity reads 0 while it sits. `entity` is the byte of any other actor.
fn model_ready_animation(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    world_id: u32,
    entity: Option<u8>,
) -> u8 {
    if snapshot.self_char_id == Some(world_id) {
        snapshot.self_server_status
    } else {
        entity.unwrap_or(ffxi_proto::decode::animation::NONE)
    }
}

/// Replaces each `init` that is the first on its actor root, the model-ready step, with the
/// routines of that actor's [`InitialMotion`], records the root and passes it to `on_ready`. A
/// later `init` on the same root is a special-pose change and stays as it is.
fn model_ready_routines(
    init_roots: &mut HashMap<u32, Entity>,
    ready: Vec<(u32, [u8; 4])>,
    root_of: impl Fn(u32) -> Option<Entity>,
    motion_of: impl Fn(u32) -> InitialMotion,
    mut on_ready: impl FnMut(Entity),
) -> Vec<(u32, [u8; 4])> {
    let mut routines = Vec::with_capacity(ready.len());
    for (world_id, routine) in ready {
        let built = (routine == LOAD_ROUTINE)
            .then(|| root_of(world_id))
            .flatten()
            .filter(|&root| init_roots.insert(world_id, root) != Some(root));
        if let Some(root) = built {
            on_ready(root);
            routines.extend(
                motion_of(world_id)
                    .routines()
                    .iter()
                    .map(|&initial| (world_id, initial)),
            );
        } else {
            routines.push((world_id, routine));
        }
    }
    routines
}

const ENGAGE_ROUTINE: [u8; 4] = *b"ntob";
const DISENGAGE_ROUTINE: [u8; 4] = *b"bton";
const BATTLE_TRANSITION_ROUTINES: [[u8; 4]; 2] = [ENGAGE_ROUTINE, DISENGAGE_ROUTINE];

/// The routine that takes a model into the state of [`SETTLED_STATE_ANIMATION`]: a chest opens or
/// fades out.
const ENTER_SETTLED_STATE_ROUTINE: [u8; 4] = *b"ntoe";
/// The routine that takes a model out of that state.
const LEAVE_SETTLED_STATE_ROUTINE: [u8; 4] = *b"eton";
/// Animation byte 7 ends the settled state too. What the byte means is not identified.
const UNIDENTIFIED_LEAVE_ANIMATION: u8 = 7;

/// The timeline a model routine runs as. The engage and disengage routines also name a clip
/// (`ina?`, `in0?`, `ot0?`), which the reference plays. `inte`, `ntoe` and `eton` keep their
/// motion too, since the pose pass holds no pose for their state. The other model routines only
/// drive effects here:
/// their pose comes from the special-pose state. So does the pose of a `bton` started by a
/// death (`at_death`): which pose wins there is not observed.
/// docs/actor-battle-transition-motion-implement-b978-w29-20261222.json
fn model_routine_timeline(
    lookup: &crate::routine_timeline::RoutineLookup,
    routine: &[u8; 4],
    at_death: bool,
) -> Option<crate::routine_timeline::ActiveScheduler> {
    let settled_state = [
        SETTLED_STATE_ROUTINE,
        ENTER_SETTLED_STATE_ROUTINE,
        LEAVE_SETTLED_STATE_ROUTINE,
    ]
    .contains(routine);
    if settled_state || (!at_death && BATTLE_TRANSITION_ROUTINES.contains(routine)) {
        crate::routine_timeline::ActiveScheduler::from_routine(lookup, routine)
    } else {
        crate::routine_timeline::ActiveScheduler::effects_only(lookup, routine)
    }
}

/// Where a model routine resolves: the model's own routines, and for the arrival routine the
/// global system DAT's after them. The reference (30261102_0) looks `spop` up in that order, and
/// its global `spop` draws a model that has none (docs/avatar-summon-arrival-spec-20261221.md).
fn model_routine_lookup<'a>(
    routines: &'a HashMap<DatId, Scheduler>,
    routine: &[u8; 4],
    global: Option<&'a [Scheduler]>,
) -> crate::routine_timeline::RoutineLookup<'a> {
    let lookup = crate::routine_timeline::RoutineLookup::new().with_actor(routines);
    match global.filter(|_| *routine == ffxi_actor::actor_state::SPECIAL_SPAWN_ROUTINE) {
        Some(global) => lookup.with_dat(global),
        None => lookup,
    }
}

/// The model routine a monster or NPC actor starts when its animation byte changes to attack, or
/// from attack to another status. The reference (30261102_0) starts `ntob` on any change to attack,
/// also from the resting byte (docs/paired-measurements-implement-084c-w652-20261226.json), and
/// `bton` when an actor in a battle state leaves the attack status, from the model DAT: a totem's
/// `bton` lights its eyes again, also as it dies. A first observation and every other change
/// start nothing.
/// docs/actor-battle-transition-routines-implement-b978-w22-20261222.json
/// docs/atomos-douz-stone-cause-specs-implement-8d80-w5-20261223.json
fn battle_transition_routine(previous: Option<u8>, current: u8) -> Option<[u8; 4]> {
    use ffxi_proto::decode::animation::ATTACK;
    match (previous?, current) {
        (ATTACK, ATTACK) => None,
        (_, ATTACK) => Some(ENGAGE_ROUTINE),
        (ATTACK, _) => Some(DISENGAGE_ROUTINE),
        _ => None,
    }
}

/// The battle routine owed when an actor's applied status goes from `before` to `applied`, and
/// whether that change is a death. The reference (30261102_0) starts `ntob` and `bton` inside the
/// status change that waits for the actor's busy count, so both start with the applied status, not
/// the received one (docs/charts/world-render-monster-engaged-motion.md).
fn applied_battle_routine(before: Option<u8>, applied: Option<u8>) -> Option<([u8; 4], bool)> {
    let applied = applied?;
    battle_transition_routine(before, applied)
        .map(|routine| (routine, applied == ffxi_proto::decode::animation::DEATH))
}

/// Queues a model routine on the entity, resolved against the model it comes from.
fn start_model_routine(
    commands: &mut Commands,
    wire_e: Entity,
    actor_root: Entity,
    actor: &FfxiRenderActor,
    global: Option<&[Scheduler]>,
    routine: &[u8; 4],
    at_death: bool,
) -> bool {
    crate::routine_timeline::end_routines(commands, wire_e, routines_ended_by(routine));
    let lookup = model_routine_lookup(actor.routines(), routine, global);
    let Some(active) = model_routine_timeline(&lookup, routine, at_death) else {
        return false;
    };
    // Insert-or-push like the other dispatchers (scheduler_runtime.rs enqueue_routine): a
    // pop-up `init` alongside a still-running dig `ini1` (or vice versa) runs concurrently (unverified
    // against the reference); each carries the StopRoutine that stops the other, so the overlap resolves
    // through StopRoutine. The push path leaves the first writer's ActionAssets/ActionTarget
    // alone.
    // The model routine resolves its generators and sounds against the model DAT it came
    // from. The wire entity's ActionAssets keeps its first writer, so a rebuilt look would
    // otherwise resolve the new model's `init` in the old model's directory.
    crate::routine_timeline::enqueue_routine(
        commands,
        wire_e,
        active
            .with_target(Some(wire_e))
            .with_assets(actor.action_assets_arc())
            .with_model_root(actor_root),
    );
    commands
        .entity(wire_e)
        .try_insert_if_new(actor.action_assets().clone())
        .try_insert_if_new(crate::routine_timeline::ActionTarget(None));
    true
}

/// The model routine a built actor starts when its animation byte enters or leaves
/// [`SETTLED_STATE_ANIMATION`]. Only an idle actor enters it with a routine, and only the listed
/// bytes leave it with one: a change to attack or death runs that state's own routine instead.
/// `previous` is `None` for an actor whose model was not built before this change, which takes the
/// model-ready step ([`InitialMotion::LoadThenSettled`]) alone.
/// docs/settled-state-transition-reading-implement-084c-w643-20261226.json
fn settled_state_routine(previous: Option<u8>, current: u8) -> Option<[u8; 4]> {
    use ffxi_proto::decode::animation::{CHOCOBO, EVENT, HEALING, MOUNT, NONE};
    match (previous?, current) {
        (NONE, SETTLED_STATE_ANIMATION) => Some(ENTER_SETTLED_STATE_ROUTINE),
        (
            SETTLED_STATE_ANIMATION,
            NONE | EVENT | CHOCOBO | UNIDENTIFIED_LEAVE_ANIMATION | HEALING | MOUNT,
        ) => Some(LEAVE_SETTLED_STATE_ROUTINE),
        _ => None,
    }
}

/// The running model routines that `routine` ends before it starts.
fn routines_ended_by(routine: &[u8; 4]) -> &'static [[u8; 4]] {
    match *routine {
        ENTER_SETTLED_STATE_ROUTINE => &[SETTLED_STATE_ROUTINE, LEAVE_SETTLED_STATE_ROUTINE],
        LEAVE_SETTLED_STATE_ROUTINE => &[SETTLED_STATE_ROUTINE, ENTER_SETTLED_STATE_ROUTINE],
        _ => &[],
    }
}

/// Takes the deaths whose `bton` starts now out of `dying`. It waits for the actor's model and
/// for the local death, which [`actor_death_deferred`] holds while an action runs. A death that
/// no longer applies, by a raise or a despawn, is dropped.
fn take_due_death_routines(
    dying: &mut Vec<u32>,
    still_dead: impl Fn(u32) -> bool,
    due: impl Fn(u32) -> bool,
) -> Vec<u32> {
    dying.retain(|&world_id| still_dead(world_id));
    let (ready, held) = std::mem::take(dying)
        .into_iter()
        .partition(|&world_id| due(world_id));
    *dying = held;
    ready
}

/// Moves the routines whose actor model is resident out of `waiting`, in trigger order. Newly
/// triggered routines join the queue behind the ones already waiting. A routine whose entity is
/// no longer tracked is dropped, so a despawned entity never runs a stale `init`.
fn take_ready_routines(
    waiting: &mut Vec<(u32, [u8; 4])>,
    triggered: impl IntoIterator<Item = (u32, [u8; 4])>,
    tracked: impl Fn(u32) -> bool,
    model_loaded: impl Fn(u32) -> bool,
) -> Vec<(u32, [u8; 4])> {
    waiting.extend(triggered);
    waiting.retain(|&(world_id, _)| tracked(world_id));
    let (ready, still_waiting) = std::mem::take(waiting)
        .into_iter()
        .partition(|&(world_id, _)| model_loaded(world_id));
    *waiting = still_waiting;
    ready
}

/// Status effects that freeze the character's animations, so a swing in
/// progress can't be sheathed: the server's `HasPreventActionEffect` set
/// (vendor/server/src/map/status_effect_container.cpp) — sleep, sleep II,
/// petrify, lullaby, charm, charm II, penalty, stun, terror. Icon id equals
/// effect id (LSB assigns icon == effect id). While one is on self the weapon
/// holds drawn even if the target dies; it sheathes once the effect lapses.
const ANIMATION_LOCK_EFFECTS: &[u16] = &[2, 7, 10, 14, 17, 19, 28, 159, 193];

/// Whether any of self's status icons is an animation-locking effect.
fn has_animation_lock_effect(icons: &[u16]) -> bool {
    icons
        .iter()
        .any(|icon| ANIMATION_LOCK_EFFECTS.contains(icon))
}

/// Whether self's weapon is drawn: the server's own ATTACK byte AND (an active
/// main target OR an animation-locked status). The weapon does not go out with
/// no target to swing at; an animation-locked character is the exception, holding
/// the weapon until the effect lapses.
fn weapon_drawn(self_server_status: u8, has_active_target: bool, animation_locked: bool) -> bool {
    self_server_status == ffxi_proto::decode::animation::ATTACK
        && (has_active_target || animation_locked)
}

/// Runs after `scene::apply_invis_flag_system`: that system resets every skinned
/// model root's Visibility from the invis flag each frame, and this one must
/// win that write for entities the server has hidden via status INVISIBLE
/// (buried mobs).
pub fn tick_live_ffxi_actors(
    context: crate::actor_pose::ActorPoseContext,
    state: Res<kuluu_render_core::snapshot::SceneState>,
    motion: Res<combat_stance::EntityMotion>,
    mut rest: ResMut<combat_stance::RestStance>,
    walk_mode: Res<combat_stance::WalkMode>,
    self_move: Res<combat_stance::SelfMoveIntent>,
    mut registry: ResMut<FfxiSkinRegistry>,
    target: Res<crate::scene::Target>,
    tracked: Res<crate::scene::TrackedEntities>,
    // Model-root Visibility is written here only for entities with an active special state;
    // every other entity's root stays owned by scene.rs apply_invis_flag_system (invis-flag
    // PCs). The fourth slot is the Defeated latch: a killing result starts the death path on
    // this frame instead of waiting for the next entity hp_pct; a raise clears it.
    mut q_actors: Query<(
        Entity,
        &mut FfxiRenderActor,
        &GlobalTransform,
        &mut Visibility,
        Option<&crate::defeat_latch::DeadFromAction>,
    )>,
    mut commands: Commands,

    mut prev_zone: Local<Option<Option<u16>>>,
    mut index: Local<LiveSnapshotIndex>,
    mut frame_scratch: Local<FrameScratch>,
    // Last-observed special-pose wire state per entity (ffxi-actor/src/actor_state.rs
    // SpecialPose). Persists across frames (a `Local`), so the transition can advance from the
    // last snapshot's state; rebuilt entries read their prior state here rather than resetting
    // to plain on every change.
    mut special_mem: Local<HashMap<u32, ffxi_actor::actor_state::SpecialPose>>,
    // The entity-level routine vecs (scheduler_runtime.rs ActiveSchedulers): the special-pose
    // routine firing below and the AnimationLock set built before the parallel pass both read
    // through this one query. Sixteen parameters (Bevy's fn-item arity limit); new state goes
    // into FrameScratch, not here.
    mut q_scheds: Query<&mut crate::routine_timeline::ActiveSchedulers>,
) {
    use ffxi_actor::actor_state::RestKind;
    let time = &context.time;
    let policy = context.policy();
    let role_admission = context.role_admission();
    let producer = context.producer();
    let publication = context.publication();
    let pose_gate = context.pose_gate();

    frame_scratch.pending_routine_inserts.clear();
    let elapsed_frames = time.delta_secs() * FRAME_RATE;
    let self_id = state.snapshot.self_char_id;

    // Hoisted above the snapshot-change block so a raise transition can be detected there;
    // the pose pass below reads the same value. The death admission in
    // scheduler_runtime/death.rs reads the same predicate for the self's `dead` routine.
    let self_dead = kuluu_render_core::snapshot::self_knocked_out(&state.snapshot);

    // Special-pose effect routines queued by this frame's wire-state transitions (the sub ->
    // routine table is ffxi-actor/src/actor_state.rs special_routine). Unverified lead for the client: a sub
    // change on a live actor plays table[sub] on the model
    // (a worm's `ini1` = Motion sp1? + dirt generators + sound); a hidden -> visible transition
    // is an actor create and runs the load routine `init` (a worm's pop-up: Motion sp0?
    // + dirt generators + sound). We keep one hidden actor instead of destroying/rebuilding it,
    // so both fire on the same entity. Motion stages are suppressed when flattened; the routine
    // motion clips stay owned by the pose pass, so only VFX/sound come from the routine. A
    // sub-clear arriving mid-routine does nothing (the routine finishes), so there is
    // no early-cancel path here.
    let mut special_routines: Vec<(u32, [u8; 4])> = Vec::new();

    if state.is_changed() {
        use ffxi_actor::actor_state::{next_special_pose, SpecialPose, SPECIAL_SPAWN_ROUTINE};

        index.by_id.clear();
        index.id_by_targid.clear();
        frame_scratch.live_ids.clear();
        // World ids whose entity hp_pct just went 0 -> >0 on this snapshot (a Raise):
        // scheduler_runtime.rs DeadFromAction - the wire owns death state again, so their
        // Defeated latch is cleared below.
        frame_scratch.raised.clear();
        let mut dead_now = std::collections::HashSet::<u32>::new();
        for e in &state.snapshot.entities {
            frame_scratch.live_ids.insert(e.id);
            let is_self = self_id == Some(e.id);
            let was_dead = frame_scratch.prev_dead.get(&e.id).copied();
            let reads_dead = corpse_reads_dead(e, is_self, was_dead == Some(true));
            frame_scratch.prev_dead.insert(e.id, reads_dead);
            if was_dead == Some(true) && !reads_dead {
                frame_scratch.raised.insert(e.id);
            }
            if reads_dead {
                dead_now.insert(e.id);
            }
            let mounted = state.snapshot.mount_of(e).is_some();
            // Advance the special-pose wire state from last frame to this snapshot's
            // status/animationsub (ffxi-actor/src/actor_state.rs next_special_pose). A no-op
            // (stays plain) for entities with no sub and a visible status, so it is safe to run
            // for all of them.
            // Absent from last frame's snapshot = no live actor (destroyed on view-range
            // exit or not yet constructed): model it as hidden so the first visible observation
            // takes the resurface path and runs 'init'. Unverified: that leaving and re-entering view is a
            // destroy/create that replays the load routine on the client.
            let prev = special_mem.get(&e.id).copied().unwrap_or(SpecialPose {
                hidden: true,
                ..Default::default()
            });
            let step = next_special_pose(&prev, e.status, e.name_vis, e.animationsub);
            if let Some(routine) = step.triggered {
                special_routines.push((e.id, routine));
            }
            if let Some(routine) = step.follow_up {
                special_routines.push((e.id, routine));
            }
            let has_actor = !step.pose.hidden && !context.without_actor(e.id);
            if !has_actor {
                frame_scratch
                    .waiting_routines
                    .retain(|&waiting| waiting != (e.id, SPECIAL_SPAWN_ROUTINE));
            }
            if let Some(routine) =
                frame_scratch
                    .actors_built
                    .observe(e.id, has_actor, e.char_flags.special_spawn)
            {
                special_routines.push((e.id, routine));
            }
            if !is_self {
                frame_scratch.status_gates.entry(e.id).or_insert_with(|| {
                    crate::self_battle_status::ActorStatusGate::first_seen(e.animation)
                });
            }
            if e.kind != kuluu_snapshot::EntityKind::Pc {
                let previous = frame_scratch.prev_animation.insert(e.id, e.animation);
                let built_before = previous
                    .filter(|_| frame_scratch.init_roots.contains_key(&e.id) && !step.pose.hidden);
                if let Some(routine) = settled_state_routine(built_before, e.animation) {
                    special_routines.push((e.id, routine));
                }
            }
            // A trigger changes the pose (ffxi-actor/src/actor_state.rs SpecialPoseStep), so a
            // changed-and-interesting state is the whole log condition: plain visible entities
            // with no sub do not appear here.
            if special_log_enabled()
                && step.pose != prev
                && (prev.active_routine.is_some()
                    || step.pose.active_routine.is_some()
                    || step.pose.hidden)
            {
                tracing::info!(
                    target: "special",
                    id = e.id,
                    ?prev,
                    new = ?step.pose,
                    triggered = ?step.triggered,
                    status = e.status,
                    sub = e.animationsub,
                    "fsm"
                );
            }
            // The reference holds no actor for a hidden entity, so it builds one again.
            if step.pose.hidden {
                if let Some(root) = frame_scratch.init_roots.remove(&e.id) {
                    commands.entity(root).try_remove::<ModelReadyStep>();
                }
            }
            special_mem.insert(e.id, step.pose);
            index.by_id.insert(
                e.id,
                SnapshotActorState {
                    name: e.name.clone(),
                    animation: e.animation,
                    face_target: e.face_target,
                    motion_variant_two: e.kind != kuluu_snapshot::EntityKind::Pc
                        && e.char_flags.motion_variant_two,
                    battle_routines: e.kind != kuluu_snapshot::EntityKind::Pc,
                    engaged: e.animation == ffxi_proto::decode::animation::ATTACK,
                    dead: reads_dead,
                    disappeared: e.status == kuluu_snapshot::status_type::DISAPPEAR,
                    fishing_phase: ffxi_proto::decode::animation::fishing_phase(e.animation),
                    rest: observed_rest_kind(e.animation),
                    mount_or_chocobo: mounted,
                    motion_from: None,
                    rider_race: 0,
                    mount_is_chocobo: false,
                    mount_id: None,
                    special: step.pose,
                    // LSB sends a PC speed 50 over base 50 whether it walks or runs (the walk
                    // toggle rides the 0x00D RunMode bit), so only server-paced kinds read their
                    // gait from the speed bytes; PCs keep the measured-speed fallback.
                    wire_gait: matches!(
                        e.kind,
                        kuluu_snapshot::EntityKind::Mob
                            | kuluu_snapshot::EntityKind::Pet
                            | kuluu_snapshot::EntityKind::Npc
                    )
                    .then(|| (e.speed, e.speed_base)),
                    pc_speed_base: (e.kind == kuluu_snapshot::EntityKind::Pc)
                        .then_some(e.speed_base),
                    pc_walk_limit: crate::actor_motion::monster_form_walk_limit(e),
                    look_at_target_record_allowed: look_at_gates::look_at_target_record_allows(
                        e.drawn_look().as_ref(),
                    ),
                },
            );
            index.id_by_targid.insert(e.act_index, e.id);

            // A chocobo that is leaving keeps its entry after its rider's `mounted` clears.
            let presented_mount = crate::mount_departure::presented_mount(
                context.departures.as_deref(),
                &state.snapshot,
                e,
            );
            if let Some(presented_mount) = presented_mount {
                index.by_id.insert(
                    crate::scene::mount_actor_id(e.id),
                    SnapshotActorState {
                        name: None,
                        animation: e.animation,
                        face_target: 0,
                        motion_variant_two: false,
                        battle_routines: false,
                        engaged: false,
                        dead: false,
                        disappeared: false,
                        fishing_phase: None,
                        rest: ffxi_actor::actor_state::RestKind::None,
                        mount_or_chocobo: true,
                        motion_from: Some(e.id),
                        rider_race: match e.look {
                            Some(kuluu_snapshot::EntityLook::Equipped { race, .. }) => race,
                            _ => 0,
                        },
                        mount_is_chocobo: presented_mount.is_chocobo(),
                        mount_id: match presented_mount {
                            kuluu_snapshot::Mount::Other { mount_id } => Some(mount_id),
                            _ => None,
                        },
                        special: ffxi_actor::actor_state::SpecialPose::default(),
                        wire_gait: None,
                        pc_speed_base: None,
                        pc_walk_limit: None,
                        // A mount actor mirrors its rider's entity look. Unverified: that the client has no separate record for
                        // a mount (the rider is the entity). It inherits the
                        // rider's verdict rather than inventing one.
                        look_at_target_record_allowed: look_at_gates::look_at_target_record_allows(
                            e.drawn_look().as_ref(),
                        ),
                    },
                );
            }
        }
        // A rod actor has no wire entity. It holds its angler's fishing phase so the rod's own
        // `fsh?` routine clips stay posed after the queued routine ends (crate::fishing_rod).
        if let Some(fishing) = context.fishing.as_deref() {
            for angler_id in fishing.anglers() {
                index.by_id.insert(
                    crate::fishing_rod::rod_actor_id(angler_id),
                    SnapshotActorState::fishing_rod(fishing.rod_phase(angler_id)),
                );
            }
        }
        // Self's raise arrives through the party row / homepoint timer channel instead of an
        // entity hp_pct (snapshot.rs resolve_self; see self_dead above): a true -> false
        // transition of self-deadness.
        if let Some(sid) = self_id {
            if frame_scratch.prev_self_dead == Some(true) && !self_dead {
                frame_scratch.raised.insert(sid);
            }
        }
        frame_scratch.prev_self_dead = Some(self_dead);

        // Latch the death path on entities whose hp_pct is 0 on this snapshot: consumers of
        // scheduler_runtime.rs DeadFromAction beyond the pose pass (remote grounding) read the
        // latch, and a kill that did not arrive as a BATTLE2 Defeated result has no other
        // signal. Mount actors carry synthetic ids disjoint from server ids, so they do not
        // match dead_now.
        if !dead_now.is_empty() {
            for (entity, actor, _, _, latch) in q_actors.iter() {
                if latch.is_none()
                    && dead_now.contains(&actor.world_id)
                    && !context.death_held(actor.world_id)
                {
                    commands
                        .entity(entity)
                        .insert(crate::defeat_latch::DeadFromAction::default());
                }
            }
        }

        // Clear the Defeated latch on raised entities (scheduler_runtime.rs DeadFromAction).
        // Commands apply at end of system, so this frame's pose pass still sees the latch for
        // one more frame; from the next frame the wire's hp_pct owns death state again.
        if !frame_scratch.raised.is_empty() {
            for (entity, actor, _, _, latch) in q_actors.iter() {
                if latch.is_some() && frame_scratch.raised.contains(&actor.world_id) {
                    commands
                        .entity(entity)
                        .remove::<crate::defeat_latch::DeadFromAction>();
                }
            }
        }

        // Drop states for entities that despawned so the cache stays bounded. SAFETY: field
        // borrows go through a materialized &mut (the mount_attach_scratch pattern below) -
        // split borrows do not propagate through Bevy's Local deref when one side is captured by
        // a closure.
        let frame_scratch = &mut *frame_scratch;
        let live_ids = &frame_scratch.live_ids;
        special_mem.retain(|id, _| live_ids.contains(id));
        frame_scratch
            .init_roots
            .retain(|id, _| live_ids.contains(id));
        frame_scratch
            .status_gates
            .retain(|id, _| live_ids.contains(id));
        frame_scratch.actors_built.keep_only(live_ids);
    }

    // Fire the queued routines on their wire entities (scheduler_runtime.rs ActiveScheduler):
    // it carries a world-space Transform (the particle/sound origin) and is what the
    // stage-dispatch systems read `(Transform, Option<ActionAssets>)` off. The actor's own
    // ActionAssets hold this DAT's SEPs and dirt generators, so they ride along for resolution.
    // A routine triggered before its model loaded waits for it. The reference builds the actor
    // with its model and runs `init` then, and `init` can start the condition routine that
    // stops the model's auto-run generators.
    let mut ready_routines = take_ready_routines(
        &mut frame_scratch.waiting_routines,
        special_routines,
        |world_id| tracked.by_id.contains_key(&world_id),
        |world_id| {
            q_actors
                .iter()
                .any(|(_, a, _, _, _)| a.world_id == world_id)
        },
    );
    let rebuilt = rebuilt_root_inits(
        &frame_scratch.init_roots,
        q_actors
            .iter()
            .filter(|(_, a, _, _, _)| {
                special_mem
                    .get(&a.world_id)
                    .is_some_and(|pose| !pose.hidden)
            })
            .map(|(root, a, _, _, _)| (a.world_id, root)),
        |world_id| {
            let owes_init =
                |&(id, routine): &(u32, [u8; 4])| id == world_id && routine == LOAD_ROUTINE;
            ready_routines.iter().any(owes_init)
                || frame_scratch.waiting_routines.iter().any(owes_init)
        },
        |world_id| special_mem.get(&world_id).map_or(0, |pose| pose.sub),
    );
    // `init` runs ahead of the other routines of the same build, as at a first appearance.
    ready_routines.splice(0..0, rebuilt);
    if let Some(events) = context.events.as_deref() {
        frame_scratch.pops.observe(events, time.delta_secs());
    }
    let due_pops = frame_scratch.pops.take_due(
        |world_id| tracked.by_id.contains_key(&world_id),
        |world_id| {
            special_mem.get(&world_id).is_some_and(|pose| !pose.hidden)
                && q_actors
                    .iter()
                    .any(|(_, a, _, _, _)| a.world_id == world_id)
        },
    );
    for pop in due_pops {
        let sub = special_mem.get_mut(&pop.0).map_or(0, |pose| {
            pop_routine::rebuild_history(pose);
            pose.sub
        });
        // The reference frees the built actor before it builds the next one, so the old
        // actor's routines and the elements they started end here, ahead of the new `init`.
        if let Some(&wire_e) = tracked.by_id.get(&pop.0) {
            if let Ok(mut scheds) = q_scheds.get_mut(wire_e) {
                scheds.routines.clear();
            }
            commands.entity(wire_e).try_insert(PopTeardown);
        }
        // The pop is a new build, so its equipment starts the idle routine again.
        if let Some((root, ..)) = q_actors.iter().find(|(_, a, ..)| a.world_id == pop.0) {
            commands
                .entity(root)
                .try_remove::<equipment_idle::EquipmentIdle>();
        }
        pop_routine::start_pop(&mut ready_routines, pop, sub);
    }
    let ready_routines = model_ready_routines(
        &mut frame_scratch.init_roots,
        ready_routines,
        |world_id| {
            q_actors
                .iter()
                .find(|(_, a, _, _, _)| a.world_id == world_id)
                .map(|(root, ..)| root)
        },
        |world_id| {
            let fixture = state
                .snapshot
                .entities
                .iter()
                .any(|e| e.id == world_id && is_fixture_look(e.drawn_look().as_ref()));
            let entity = index.by_id.get(&world_id).map(|s| s.animation);
            initial_motion(
                fixture,
                model_ready_animation(&state.snapshot, world_id, entity),
            )
        },
        |root| {
            commands.entity(root).try_insert(ModelReadyStep);
        },
    );
    let death_routines = take_due_death_routines(
        &mut frame_scratch.dying_routines,
        |world_id| {
            tracked.by_id.contains_key(&world_id)
                && index
                    .by_id
                    .get(&world_id)
                    .is_some_and(|s| s.animation == ffxi_proto::decode::animation::DEATH)
        },
        |world_id| {
            let wire_dead = index.by_id.get(&world_id).is_some_and(|s| s.dead);
            q_actors.iter().any(|(_, a, ..)| {
                a.world_id == world_id
                    && !context.death_held(world_id)
                    && !actor_death_deferred(
                        wire_dead,
                        self_id == Some(world_id),
                        a.death_waits_on_action(),
                    )
            })
        },
    );
    let ready_routines = ready_routines
        .into_iter()
        .map(|(world_id, routine)| (world_id, routine, false))
        .chain(
            death_routines
                .into_iter()
                .map(|world_id| (world_id, DISENGAGE_ROUTINE, true)),
        );
    for (world_id, routine, at_death) in ready_routines {
        let Some(&wire_e) = tracked.by_id.get(&world_id) else {
            continue;
        };
        let Some((actor_root, actor, _, _, _)) = q_actors
            .iter()
            .find(|(_, a, _, _, _)| a.world_id == world_id)
        else {
            continue;
        };
        let started = start_model_routine(
            &mut commands,
            wire_e,
            actor_root,
            actor,
            context
                .global_effects
                .as_ref()
                .map(|global| global.schedulers.as_slice()),
            &routine,
            at_death,
        );
        // The reference builds a spawn-flagged non-PC model transparent; the arrival burst's
        // caster fade stages then fade it in. With no `spop` to run, the model stays visible.
        if started
            && routine == ffxi_actor::actor_state::SPECIAL_SPAWN_ROUTINE
            && state
                .snapshot
                .entities
                .iter()
                .any(|e| e.id == world_id && e.kind != kuluu_snapshot::EntityKind::Pc)
        {
            commands
                .entity(wire_e)
                .try_insert(crate::routine_colour::RoutineActorColour::transparent());
        }
    }
    crate::routine_timeline::flush_active_scheduler_inserts(
        &mut frame_scratch.pending_routine_inserts,
        &mut q_scheds,
        &mut commands,
    );

    if special_log_enabled() {
        SPECIAL_LOG_TICK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let index: &LiveSnapshotIndex = &index;
    // SAFETY: split borrows of the scratch fields - each `.field` access through the Local's
    // DerefMut would take its own whole-value mutable borrow, so materialize one plain `&mut`
    // first and borrow disjoint fields from it.
    let frame_scratch = &mut *frame_scratch;
    let neck_look_scratch = &mut frame_scratch.neck_look_point;
    let mount_attach_scratch = &mut frame_scratch.mount_attach;

    // The look-at point is the target's own attach 3 off its posed skeleton, which also puts it at
    // rendered (grounded) height: wire Y for a pathing NPC is a flat reference and diverges from the
    // model after snap_entities_to_mzb_floor_system.
    neck_look_scratch.clear();
    for (_, a, gt, _, _) in &q_actors {
        let Some(neck) = standard_joint_world_position(
            &a.world_pose,
            &a.skeleton,
            ffxi_dat::skel::standard_position::NECK,
        ) else {
            continue;
        };
        neck_look_scratch.insert(
            a.world_id,
            target_look_point(
                gt.to_matrix().transform_point3(neck),
                a.look_at_visibility_word,
            ),
        );
    }
    let look_point_by_id: &HashMap<u32, Vec3> = neck_look_scratch;

    // A talker looks at the skeleton point its talk word names on the listener. When that point is
    // missing, Kuluu takes the listener's look-at point (an assumption: the reference's fallback is
    // a position it adjusts in Y, which Kuluu has not recorded).
    let event_listener_scratch = &mut frame_scratch.event_listener_point;
    event_listener_scratch.clear();
    for flags in &state.snapshot.event_actor_flags {
        let Some(EventLookTarget::Listener { id, point }) =
            event_head_look::event_look_target(flags)
        else {
            continue;
        };
        let Some((_, listener, gt, _, _)) = q_actors.iter().find(|(_, a, ..)| a.world_id == id)
        else {
            continue;
        };
        let listener_point =
            standard_joint_world_position(&listener.world_pose, &listener.skeleton, point)
                .map(|local| gt.to_matrix().transform_point3(local))
                .or_else(|| look_point_by_id.get(&id).copied());
        if let Some(listener_point) = listener_point {
            event_listener_scratch.insert(flags.id, listener_point);
        }
    }
    let event_listener_point_by_id: &HashMap<u32, Vec3> = event_listener_scratch;

    // Where each rider's body has to be pinned, for the mounts that pin one.
    // Read off the mount actor's posed skeleton, which shares the rider's root
    // transform exactly (scene.rs pins the mount entity to the rider's), so the
    // joint needs no reframing. Taken from the pose the mount held last frame —
    // the two actors are posed in the same pass and a frame of lag on a seat is
    // not visible.
    mount_attach_scratch.clear();
    for (_, a, _, _, _) in &q_actors {
        let Some(rider_id) = crate::scene::mount_actor_rider(a.world_id) else {
            continue;
        };
        let Some(mount_state) = index.by_id.get(&a.world_id) else {
            continue;
        };
        // A rider that has dismounted is no longer held on the seat of a mount that is leaving.
        if !index
            .by_id
            .get(&rider_id)
            .is_some_and(|rider| rider.mount_or_chocobo)
        {
            continue;
        }
        if let Some(seat) = mount_seat_local(
            &a.world_pose,
            &a.skeleton,
            mount_state.rider_race,
            mount_state.mount_is_chocobo,
        ) {
            let pose = a
                .mount_seats
                .map_or(0, |seats| seats.pose(mount_state.rider_race));
            mount_attach_scratch.insert(
                rider_id,
                RiderSeat {
                    attach: MountAttach {
                        seat,
                        turn: a
                            .mount_seats
                            .map_or(0.0, |seats| seats.turn(mount_state.rider_race)),
                    },
                    pose,
                    name_rise: crate::mount_scale::name_rise(
                        mount_state.mount_id,
                        mount_state.rider_race,
                        pose,
                    ),
                },
            );
        }
    }
    let mount_attach_by_rider: &HashMap<u32, RiderSeat> = mount_attach_scratch;

    // World ids that a running routine currently holds an AnimationLock on, their own or as its target
    // (routine_timeline.rs is_locked_now, locked_targets_now): while locked the pose pass does not release the routine's Motion clip - a
    // one-shot pins its end frame in the coordinator, so this is what holds buried/emerged poses
    // until the lock lapses. Built serially before the parallel pass; the set is read-only
    // inside it.
    let locked_targets: std::collections::HashSet<Entity> = q_scheds
        .iter()
        .flat_map(|s| s.locked_targets_now())
        .collect();
    let animation_locked: std::collections::HashSet<u32> = tracked
        .by_id
        .iter()
        .filter(|(_id, e)| {
            locked_targets.contains(*e) || q_scheds.get(**e).is_ok_and(|s| s.is_locked_now())
        })
        .map(|(id, _)| *id)
        .collect();

    // World ids whose running routine holds the eye blink (scheduler stage 0xB5). Read from the live
    // routines each frame, so the hold ends with its stage, its routine or its actor.
    let blink_held_by_routine: std::collections::HashSet<u32> = tracked
        .by_id
        .iter()
        .filter(|(_id, e)| q_scheds.get(**e).is_ok_and(|s| s.holds_blink_now()))
        .map(|(id, _)| *id)
        .collect();

    // The 0x89 LockLookAt intervals each entity's running routines currently cover, keyed by world id and
    // read at the routine clock; the parallel pass below turns them into per-actor suppression tasks.
    let mut lock_look_at_intervals: HashMap<u32, Vec<LockLookAtInterval>> = HashMap::new();
    for (id, entry) in tracked.by_id.iter() {
        let Ok(scheds) = q_scheds.get(*entry) else {
            continue;
        };
        let intervals = scheds.lock_look_at_intervals_now();
        if !intervals.is_empty() {
            lock_look_at_intervals.insert(*id, intervals);
        }
    }

    // World ids whose Defeated latch is up but the `dead` routine's fall-over Motion has not
    // fired yet (scheduler_runtime.rs dead_fall_over_pending): hold idle across that gap instead
    // of flashing cor?. Same serial-build/read-in-parallel pattern as animation_locked.
    let dead_fall_pending: std::collections::HashSet<u32> = tracked
        .by_id
        .iter()
        .filter(|(_id, e)| q_scheds.get(**e).is_ok_and(|s| s.dead_fall_over_pending()))
        .map(|(id, _)| *id)
        .collect();

    // Self's combat stance is the server's own animation byte: the draw starts
    // once 0x037 reports ATTACK ([`crate::self_battle_status::reported_status`]), and a disengage (the
    // 0x058 clear or a 0x037) puts it back to NONE. The reactor goal only predicts
    // on send, so it can't be the source of truth: a "wait longer" rejection
    // must not draw the weapon. The byte is additionally gated on an active
    // main target: the weapon is never out with no target to swing at, so a
    // target that dies (auto_clear drops it) sheathes the weapon even if the
    // server's ATTACK byte lags the corpse. The one exception is an
    // animation-locked status (sleep/petrify/lullaby/charm/penalty/stun/terror
    // — the server's HasPreventActionEffect set, status_effect_container.cpp):
    // such a character is frozen mid-swing, so the weapon stays drawn until the
    // effect lapses and the lock clears, then sheathes on the next frame.
    // With the battle status resource, the byte is the applied status
    // (crate::self_battle_status): an idle status waits until no action routine
    // names self. The engage machine does not step while such a routine runs, so
    // the weapon stays drawn after a killing blow drops the target, and the
    // sheathe starts on the frame the music selector sees the battle end.
    let self_animation_locked = has_animation_lock_effect(&state.snapshot.status_icons);
    let self_server_engaged = match context.battle_status.as_deref() {
        Some(battle) => weapon_drawn(
            if battle.draw_engaged() {
                ffxi_proto::decode::animation::ATTACK
            } else {
                ffxi_proto::decode::animation::NONE
            },
            target.id.is_some() || battle.busy(),
            self_animation_locked,
        ),
        None => weapon_drawn(
            crate::self_battle_status::reported_status(
                state.snapshot.self_server_status,
                state.snapshot.received_self_server_status,
            ),
            target.id.is_some(),
            self_animation_locked,
        ),
    };
    log_self_server_status_change(state.snapshot.self_server_status, self_server_engaged);
    let self_reactor_driven = self_pose_follows_reactor(state.snapshot.current_goal.as_ref());

    let zone = state.snapshot.zone_id;
    let zone_changed = matches!(*prev_zone, Some(p) if p != zone);
    *prev_zone = Some(zone);

    // RestStance holds the sit and the heal rest of the server status; the kneel and the chair
    // come from the status byte here.
    let self_rest_kind = match rest.kind {
        combat_stance::RestKind::None
            if state.snapshot.self_server_status == ffxi_proto::decode::animation::SYNTH =>
        {
            RestKind::Kneel
        }
        combat_stance::RestKind::None
            if ffxi_proto::decode::animation::chair_index(state.snapshot.self_server_status)
                .is_some() =>
        {
            RestKind::Chair
        }
        combat_stance::RestKind::None => RestKind::None,
        combat_stance::RestKind::Sit => RestKind::Sit,
        combat_stance::RestKind::Heal => RestKind::Heal,
    };
    // Self uses the same phase source as its rod: the server's fishing byte, then the local
    // machine until the server confirms the cast.
    let self_fishing_phase = self_id
        .and_then(|id| state.snapshot.entities.iter().find(|e| e.id == id))
        .and_then(|e| crate::fishing_rod::angler_phase(&state.snapshot, e))
        .or_else(|| crate::fishing_rod::predicted_phase(&state.snapshot));
    let self_walking = self_move.walking(walk_mode.walking);
    let self_stand_up_into_move = rest.move_waiting;
    // The input-driven player's clip and rate follow its packet speed (actor_motion::self_motion_speed).
    // Scripted walks and mounts keep their own gait owners.
    let self_locomotion = (self_move.scripted_speed.is_none()
        && state.snapshot.self_mount.is_none())
    .then(|| {
        let position = state.snapshot.self_pos;
        crate::actor_motion::locomotion_for_motion_speed(crate::actor_motion::self_motion_speed(
            position.speed,
            position.speed_base,
            self_walking,
        ))
    });
    let self_target_id = target.id;
    let (self_move_forward, self_move_strafe, self_move_moving, self_move_locked) = (
        self_move.forward,
        self_move.strafe,
        self_move.moving,
        self_move.locked,
    );

    // The routines that hold each tracked actor busy, read before the parallel pass.
    let routine_busy = crate::self_battle_status::busy_counts(
        tracked
            .by_id
            .values()
            .filter_map(|e| q_scheds.get(*e).ok().map(|scheds| (*e, scheds))),
    );
    let observed_busy: HashMap<u32, usize> = tracked
        .by_id
        .iter()
        .filter_map(|(id, e)| routine_busy.get(e).map(|count| (*id, *count)))
        .collect();
    let dt = time.delta_secs();

    let status_gates = &frame_scratch.status_gates;
    let motion = &*motion;
    q_actors.par_iter_mut().for_each(
        |(_entity, mut actor, actor_global, mut vis, dead_from_action)| {
            let world_id = actor.world_id;
            if world_id == 0 {
                return;
            }

            if let Err(error) = actor.configure_role_admission(role_admission) {
                tracing::error!(?error, world_id = actor.world_id, "motion role profile is immutable; replace the actor to change it");
                return;
            }
            actor.set_pose_policy(policy);
            actor.apply_motion_producer(producer);
            actor.prepared_publication = publication;
            let is_self = Some(world_id) == self_id;
            if zone_changed {
                actor.pose_schedule = Default::default();
            }
            if is_self && anim_trace_enabled() {
                ANIM_TRACE_ID.store(world_id, std::sync::atomic::Ordering::Relaxed);
            }
            let snap = index.by_id.get(&world_id);
            let pose_identity = crate::npc_presentation_motion::ActorMotionIdentity {
                world_id,
                incarnation: _entity.to_bits(),
            };
            let pose_frames = actor.prepared_motion.is_none()
                .then(|| motion.presentations.pose_frames(pose_identity))
                .flatten();

            if zone_changed || (!is_self && snap.is_none()) {
                reset_actor_pose_state(
                    &mut actor,
                    if pose_frames.is_some() {
                        0.0
                    } else {
                        elapsed_frames
                    },
                    snap.and_then(|s| s.name.as_deref()),
                );
                if snap.is_none() || pose_frames.is_none() {
                    return;
                }
            }

            // A mount actor has no motion of its own: it is pinned to its rider's
            // transform, so its gait must come from whatever drives the rider.
            let motion_id = snap.and_then(|s| s.motion_from).unwrap_or(world_id);
            let drives_from_self_input = Some(motion_id) == self_id;
            // The local player and the actors it controls update every frame.
            actor
                .pose_schedule
                .decide(pose_gate, is_self || drives_from_self_input);
            let sample = motion.sample(motion_id).unwrap_or_default();

            if !zone_changed {
                actor.observed_battle =
                    actor.observed_battle.or_carried(status_gates.get(&world_id));
            }
            let applied_before = actor.observed_battle.applied();
            let observed_status = snap.and_then(|seen| {
                crate::self_battle_status::step_seen_status(
                    &mut actor.observed_battle,
                    is_self,
                    seen.motion_from,
                    seen.animation,
                    observed_busy.get(&world_id).copied().unwrap_or(0),
                    seen.dead,
                    dt,
                )
            });
            if snap.is_some_and(|seen| seen.battle_routines) {
                actor.battle_routine_due = applied_battle_routine(applied_before, observed_status);
            }
            let engaged = if is_self {
                self_server_engaged
            } else if let Some(status) = observed_status {
                status == ffxi_proto::decode::animation::ATTACK
            } else {
                snap.map(|s| s.engaged).unwrap_or(false)
            };
            let engaged = engaged_through_death_byte(
                engaged,
                is_self,
                snap.map(|s| s.animation),
                &actor.engage,
            );
            // An event poses its actors by the status that its script writes, not by the server's.
            let engaged = context
                .cutscene
                .as_ref()
                .filter(|_| !is_self)
                .and_then(|cutscene| cutscene.event_engaged(world_id))
                .unwrap_or(engaged);
            // A Defeated result latches the death path on this frame (see `defeat_latch`); the 0x0E hp_pct
            // takes over from there. While the `dead` routine is queued but its
            // fall-over has not started, hold idle instead of flashing cor? for the gap frame;
            // once ded? owns the pose via the completion motion, dead may be true again.
            let wire_dead = snap.map(|s| s.dead).unwrap_or(false);
            actor.death_deferred =
                actor_death_deferred(
                    wire_dead,
                    is_self,
                    actor.death_waits_on_action(),
                );
            let death_held = context.death_held(world_id);
            let dead = ((is_self && self_dead)
                || (wire_dead && !actor.death_deferred)
                || (dead_from_action.is_some()
                    && !(is_self && state.snapshot.event_ko_deferred)))
                && !(dead_from_action.is_some() && dead_fall_pending.contains(&world_id))
                && !death_held;

            let rest_kind = if is_self {
                self_rest_kind
            } else {
                observed_status
                    .map(observed_rest_kind)
                    .or_else(|| snap.map(|s| s.rest))
                    .unwrap_or(RestKind::None)
            };

            let (forward_vel, strafe_vel) = if drives_from_self_input {
                if self_reactor_driven {
                    (0.0, 0.0)
                } else {
                    (self_move_forward, self_move_strafe)
                }
            } else {
                // The reference classifies travel only for an actor that keeps its face on a locked
                // target, and sets that for the local player alone. Other engaged players, monsters
                // and NPCs keep the forward gait
                // (docs/chase-travel-pick-and-respawn-swing-implement-1462-w78-20261223.json,
                // docs/remote-engaged-player-strafe-paired-implement-1462-w80-20261223.json).
                (0.0, 0.0)
            };

            // Published presentation owns gait; other actors retain their input and wire policies.
            let presentation = actor.prepared_motion.is_none().then(|| {
                motion.presentations.get(crate::npc_presentation_motion::ActorMotionIdentity {
                    world_id: motion_id,
                    incarnation: _entity.to_bits(),
                })
            }).flatten().copied();
            let walk_limit = snap.and_then(|s| s.pc_walk_limit);
            // A server-paced actor that keeps its own placement, a relayed player and a relayed
            // rider's mount take only the gait from the speed filter. Flying and sliding bodies
            // keep the wire-byte pick.
            let filtered_gait = (!drives_from_self_input
                && !matches!(actor.movement_type, MovementType::Flying | MovementType::Sliding))
            .then(|| {
                if motion_id == world_id {
                    motion.presentations.gait(crate::npc_presentation_motion::ActorMotionIdentity {
                        world_id,
                        incarnation: _entity.to_bits(),
                    })
                } else {
                    motion.presentations.gait_of(motion_id)
                }
            })
            .flatten()
            .map(|sample| sample.limited(walk_limit));
            // Input-driven self picks walk or run from its packet speed and plays the clip at its rate
            // (actor_motion::locomotion_for_motion_speed). A seen PC takes the same from the speed
            // filter, and from its motion speed where no filter frame exists yet.
            // An event's 0x91 animation speed replaces every other speed base of its actor. An actor
            // that the event moves without one takes its base speed byte, never its current one.
            let speed_base = if is_self {
                state.snapshot.self_pos.speed_base
            } else {
                snap.and_then(|s| s.pc_speed_base.or(s.wire_gait.map(|(_, base)| base)))
                    .unwrap_or(0)
            };
            let event_locomotion = context
                .cutscene
                .as_ref()
                .and_then(|cutscene| {
                    cutscene.animation_speed(world_id).or_else(|| {
                        crate::actor_motion::default_event_animation_speed(
                            cutscene.is_touched(world_id),
                            drives_from_self_input,
                            speed_base,
                        )
                    })
                })
                .map(|animation_speed| {
                    crate::actor_motion::locomotion_for_motion_speed(
                        crate::actor_motion::event_motion_speed(sample.speed, animation_speed),
                    )
                });
            let too_slow_to_walk = event_locomotion.is_some()
                && !drives_from_self_input
                && !crate::actor_motion::event_move_walks(sample.speed);
            let speed_locomotion = if drives_from_self_input {
                self_locomotion.filter(|_| !self_reactor_driven)
            } else if snap.is_some_and(|s| s.wire_gait.is_none() && !s.mount_or_chocobo)
                && !matches!(actor.movement_type, MovementType::Flying | MovementType::Sliding)
            {
                snap.and_then(|s| s.pc_speed_base)
                    .and_then(|base| crate::actor_motion::observed_motion_speed(sample.speed, base))
                    .map(|seen| walk_limit.map_or(seen, |limit| seen.min(limit)))
                    .map(crate::actor_motion::locomotion_for_motion_speed)
            } else {
                None
            };
            let walking = if let Some((gait, _)) =
                event_locomotion.filter(|_| motion.is_moving(motion_id))
            {
                gait == crate::npc_presentation_motion::LocomotionGait::Walk
            } else if let Some(presentation) = presentation.or(filtered_gait) {
                presentation.gait == crate::npc_presentation_motion::LocomotionGait::Walk
            } else if drives_from_self_input {
                match speed_locomotion {
                    Some((gait, _)) => gait == crate::npc_presentation_motion::LocomotionGait::Walk,
                    None => self_walking,
                }
            } else if let Some((speed, speed_base)) = snap.and_then(|s| s.wire_gait) {
                actor_state::wire_walking(speed, speed_base)
            } else if let Some((gait, _)) = speed_locomotion.filter(|_| motion.is_moving(motion_id)) {
                gait == crate::npc_presentation_motion::LocomotionGait::Walk
            } else {
                infers_walk_gait(sample.speed)
            };

            let fishing_phase = if is_self {
                self_fishing_phase
            } else {
                snap.and_then(|s| s.fishing_phase)
            };

            // Special-pose wire state. Self does not carry one (its root belongs to scene.rs
            // apply_invis_flag_system); observed entities carry the state advanced in the
            // snapshot index above.
            let special = if is_self {
                ffxi_actor::actor_state::SpecialPose::default()
            } else {
                snap.map(|s| s.special).unwrap_or_default()
            };

            let engage_state = {
                let actor: &mut FfxiRenderActor = &mut actor;
                let was_sheathing = matches!(actor.engage, EngageMachine::Sheathing { .. });
                // `dead` waits for the fall to start; the K.O. stops the machine before that.
                let knocked_out = !death_held && (dead || wire_dead || (is_self && self_dead));
                if !is_self && snap.is_some_and(|s| s.pc_speed_base.is_none()) {
                    settle_first_engage(actor, engaged && !knocked_out);
                }
                let engaged = engaged_after_turn(actor, engaged, knocked_out, elapsed_frames);
                let state = step_engage(actor, engaged, knocked_out, elapsed_frames);
                // Timing evidence: the sheathe starts on the frame the applied battle status falls.
                if is_self
                    && !was_sheathing
                    && matches!(actor.engage, EngageMachine::Sheathing { .. })
                {
                    tracing::info!(target: "self_battle_status", world_id, "self sheathe started");
                }
                state
            };

            let selected_moving = if drives_from_self_input && !self_reactor_driven {
                self_move_moving
            } else if let Some(filtered) = filtered_gait {
                filtered.gait != crate::npc_presentation_motion::LocomotionGait::Idle
            } else {
                motion.is_moving(motion_id)
            };
            let moving_flag = selected_moving && !too_slow_to_walk;
            // Published rates use nominal animation frames; the sampler applies each DAT key rate.
            // Actors without that provider retain their existing wire-base playback policy.
            let playback_rate = if let Some((_, rate)) = event_locomotion.filter(|_| moving_flag) {
                rate
            } else if let Some(presentation) = presentation.or(filtered_gait) {
                presentation.playback_rate
            } else if let Some((_, rate)) = speed_locomotion.filter(|_| moving_flag) {
                rate
            } else if moving_flag {
                snap.and_then(|s| s.wire_gait)
                    .map_or(1.0, |(_, speed_base)| match actor.movement_type {
                        MovementType::Flying | MovementType::Sliding => 1.0,
                        MovementType::Walking
                        | MovementType::Large
                        | MovementType::Unset
                        | MovementType::Unknown(_) => {
                            kuluu_snapshot::speed::anim_rate_scale(speed_base)
                        }
                    })
            } else {
                1.0
            };

            actor.presentation_playback = presentation.map(|value| value.playback_rate);
            actor.facing_dir = 0.0;
            let heading = ffxi_to_bevy_basis().inverse() * actor_global.rotation() * Vec3::Z;
            actor.ground.yaw = heading.x.atan2(heading.z);
            actor.locked_on = drives_from_self_input && !self_reactor_driven && self_move_locked;
            let modes = actor.anim_modes;
            // An event variant replaces the record's own, which only a non-PC record authors.
            let event_variant = context
                .cutscene
                .as_ref()
                .and_then(|cutscene| cutscene.event_model_variant(world_id));
            let special = special.with_event_variant(event_variant);
            let variant_two = event_variant.map_or_else(
                || snap.is_some_and(|s| s.motion_variant_two),
                |variant| variant == 2,
            );
            actor.inputs = ActorAnimInputs {
                variant_two,
                moving: moving_flag,
                walking,
                playback_rate,
                forward_vel,
                strafe_vel,
                heading_rate: sample.heading_rate,
                engage_state,
                dead,
                rest: rest_kind,
                stand_up_into_move: is_self && self_stand_up_into_move,
                fishing_phase,
                special,
                mount_or_chocobo: idles_on_chocobo_clip(
                    takes_mount_clip(
                        snap.is_some_and(|s| s.mount_or_chocobo),
                        ridden_mount_is_chocobo(&index.by_id, world_id),
                        mount_attach_by_rider.contains_key(&world_id),
                    ),
                    actor.chocobo_race,
                ),
                mount_pose: mount_attach_by_rider
                    .get(&world_id)
                    .map_or(0, |seat| seat.pose),
                battle_mode: modes.battle,
                idle_mode: modes.idle,
                walking_mode: modes.walking,
                running_mode: modes.running,
                ..Default::default()
            };
            actor.wire_animation = if drives_from_self_input {
                state.snapshot.self_server_status
            } else {
                snap.map_or(ffxi_proto::decode::animation::NONE, |s| s.animation)
            };
            let wire_animation = actor.wire_animation;
            let second_idle = actor
                .idle_pick
                .advance(elapsed_frames, wire_animation);
            actor.inputs.second_idle = second_idle;

            // Identified binary: nothing aims until both look-at gates pass. The wire status byte alone can drop the
            // target, and a live 0x89 LockLookAt task does the same from an action (crate::look_at_gates).
            let wire_animation = actor.wire_animation;
            let look_at_suppression = look_at_gates::advance_look_at_suppression(
                &mut actor.look_at_tasks,
                lock_look_at_intervals
                    .get(&world_id)
                    .map_or(&[][..], Vec::as_slice),
                Vec2::new(actor_global.translation().x, actor_global.translation().z),
                wire_animation,
            );
            // An event talk or look point replaces the face target. Only a LockLookAt task holds it
            // off; the status byte and the target's record Type do not (crate::event_head_look).
            let event_flags = state
                .snapshot
                .event_actor_flags
                .iter()
                .find(|flags| flags.id == world_id);
            actor
                .blink
                .set_held(event_flags.is_some_and(|flags| flags.blink_held));
            actor
                .blink
                .set_routine_held(blink_held_by_routine.contains(&world_id));
            let event_look = actor.event_head_look.advance(
                event_flags.and_then(event_head_look::event_look_target),
                event_listener_point_by_id.get(&world_id).copied(),
                actor_global.rotation(),
                actor_global.translation(),
            );
            // Asked of the event state, not of `event_look`: a new model can be posed before the
            // listener's point is known.
            if event_flags
                .and_then(event_head_look::event_look_target)
                .is_some()
            {
                actor.head_look.hold_for_event();
            }
            actor.head_look.rate =
                event_flags.map_or(1.0, kuluu_snapshot::EventActorFlags::head_look_rate);
            let look_gates_open = if event_look.is_some() {
                !look_at_suppression.locked
            } else {
                !look_at_suppression.any()
            };

            let look_target_id = if is_self {
                self_target_id
            } else {
                snap.map(|s| s.face_target)
                    .filter(|&t| t != 0)
                    .and_then(|targid| index.id_by_targid.get(&targid).copied())
            };
            // The target's own record Type is the second half of the client's gate chain (identified binary,
            // look_at_gates::look_at_target_type_allowed): a door, lift or
            // ship releases the aim exactly like a status gate miss does (it does not abort the pass -
            // the weight still ramps down), so it filters here rather than suppressing the whole actor.
            let look = look_gates_open
                .then(|| {
                    event_look
                        .or_else(|| {
                            look_target_id
                                .filter(|&tid| tid != world_id)
                                .filter(|&tid| {
                                    index.by_id.get(&tid).is_some_and(|target_state| {
                                        target_state.look_at_target_record_allowed
                                    })
                                })
                                .and_then(|tid| look_point_by_id.get(&tid).copied())
                        })
                        // The look bend's yaw removal must use the orientation the renderer composes this actor's pose with;
                        // that is this transform, not `FfxiRenderActor::facing_dir`.
                        .map(|target_world| LookAtInput {
                            pose_rotation: actor_global.rotation(),
                            actor_world: actor_global.translation(),
                            target_attach_world: target_world,
                        })
                })
                .flatten();
            // Which of the client's three look-at states this frame is ([`look_at_gates::LookState`]), decided from
            // the current state alone:
            // no resolved point ⇒ IdleNoTarget (the actor's own animation states keep their bones), gates
            // closed ⇒ Suppressed, otherwise Aiming.
            let look_state = look_at_gates::look_state_of(look_gates_open, look.is_some());

            if is_self && moving_flag {
                actor.end_cast_pose_on_move();
            }

            let mount_attach = mount_attach_by_rider
                .get(&world_id)
                .map(|seat| seat.attach);
            actor.seat_name_rise = mount_attach_by_rider
                .get(&world_id)
                .map(|seat| seat.name_rise);

            // Owned pose time comes only from published gameplay frames, including every catchup step.
            // An empty owned buffer holds pose; unrelated actors retain the host clock.
            if let Some(frames) = pose_frames {
                for frame in frames {
                    actor.presentation_playback = Some(frame.presentation.playback_rate);
                    actor.inputs.moving = frame.motion.moving;
                    actor.inputs.walking = frame.presentation.gait
                        == crate::npc_presentation_motion::LocomotionGait::Walk;
                    actor.inputs.playback_rate = frame.presentation.playback_rate;
                    actor.inputs.heading_rate = frame.motion.heading_rate;
                    advance_actor_pose(
                        &mut actor,
                        frame.elapsed_frames,
                        look_state,
                        look,
                        mount_attach,
                        animation_locked.contains(&world_id),
                        snap.and_then(|s| s.name.as_deref()),
                    );
                }
                if !frames.is_empty() {
                    tracing::trace!(target: "motion", "NPC_POSE id={:#x} steps={} elapsed={:.6} host={:.6} frame={:.6}",
                        world_id, frames.len(), frames.iter().map(|frame| frame.elapsed_frames).sum::<f32>(), elapsed_frames, actor.last_frame);
                }
            } else {
                advance_actor_pose(
                    &mut actor,
                    elapsed_frames,
                    look_state,
                    look,
                    mount_attach,
                    animation_locked.contains(&world_id),
                    snap.and_then(|s| s.name.as_deref()),
                );
            }

            if snap.is_some_and(|s| s.disappeared) {
                actor.motion_slot = MotionSlot::Unrequested;
            }

            // Special-pose visibility: status INVISIBLE hides the model root outright. Unverified: the client
            // destroys the actor on that byte; we keep one hidden actor instead. Nothing else
            // writes here: a completed one-shot holds its end frame pinned in the coordinator. Unverified: that
            // the client does not hide on clip completion and a worm's buried dig pose is occluded
            // by terrain. Every other root belongs to scene.rs
            // apply_invis_flag_system, which resets it each frame.
            if special.hidden {
                *vis = Visibility::Hidden;
            }
        },
    );

    for (actor_root, mut actor, _, _, _) in &mut q_actors {
        // Read before writing, so an actor that owes nothing is not marked changed.
        let Some((routine, at_death)) = actor.battle_routine_due else {
            continue;
        };
        actor.battle_routine_due = None;
        if at_death {
            frame_scratch.dying_routines.push(actor.world_id);
        } else if let Some(&wire_e) = tracked.by_id.get(&actor.world_id) {
            start_model_routine(
                &mut commands,
                wire_e,
                actor_root,
                &actor,
                context
                    .global_effects
                    .as_ref()
                    .map(|global| global.schedulers.as_slice()),
                &routine,
                false,
            );
        }
    }

    for (_, actor, _, _, _) in &q_actors {
        if actor.observed_battle.applied().is_some() {
            if let Some(gate) = frame_scratch.status_gates.get_mut(&actor.world_id) {
                *gate = actor.observed_battle;
            }
        }
        if actor.pose_schedule.holds() {
            continue;
        }
        publish_actor_pose(&mut registry, actor);
    }

    if let Some(self_id) = self_id {
        if let Some((_, actor, _, _, _)) = q_actors
            .iter()
            .find(|(_, a, _, _, _)| a.world_id == self_id)
        {
            rest.observe_exit_clip(matches!(actor.rest_phase, RestPlayback::Stopping { .. }));
        }
    }
}

const CAST_TIMEOUT_FRAMES: f32 = 60.0 * FRAME_RATE;

/// How long a cast pose waits for the finish routine's clip after the finish event. The clip
/// follows in one frame when the spell's effect DAT is loaded. This Kuluu limit only ends the
/// pose of a caster whose clip never starts.
const CAST_FINISH_WAIT_FRAMES: f32 = 3.0 * FRAME_RATE;

// The cast-motion clip keys on the spell DAT's magicType, which splits enfeebling across white/black —
// unlike the LSB magic skill. Unverified lead: no suffix table was found in the identified binary
// (docs/format-audit-static-answers-implement-2d89-w153-20261228.json), and this is the fallback for a
// packet without a routine FourCC. Fall back to the skill-derived suffix when the DAT is absent.
#[derive(Default, Resource)]
pub struct SpellSuffixCache {
    loaded: bool,
    table: Option<ffxi_dat::spell_info::SpellTable>,
}

impl SpellSuffixCache {
    pub fn suffix(&mut self, root: Option<&DatRoot>, spell_id: u32) -> Option<&'static str> {
        if !self.loaded {
            self.loaded = true;
            self.table = root.map(ffxi_dat::spell_info::SpellTable::open_from_root);
        }
        self.table
            .as_ref()
            .and_then(|t| t.lookup(spell_id as u16))
            .and_then(|s| s.magic_type.cast_suffix())
            .or_else(|| ffxi_vocab::magic::cast_suffix(spell_id))
    }
}

pub fn dispatch_action_overlay(
    events: Res<kuluu_render_core::snapshot::EventLog>,
    motion: Res<crate::combat_stance::EntityMotion>,
    mut melee_travel: ResMut<crate::melee_swing::MeleeTravel>,
    mut q_actors: Query<&mut FfxiRenderActor>,
    q_running: Query<(
        &kuluu_render_core::components::WorldEntity,
        &crate::routine_timeline::ActiveSchedulers,
    )>,
    mut last_seen: Local<u64>,
    mut spell_suffix: ResMut<SpellSuffixCache>,
    actor_root: Res<ActorDatRoot>,
    follow_ups: Option<Res<crate::melee_swing::follow_up_swing::FollowUpSwings>>,
    item_use: Option<Res<crate::item_use_presentation::ItemUsePresentation>>,
    self_status: Option<Res<crate::self_battle_status::SelfBattleStatus>>,
) {
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    if new_count == 0 {
        return;
    }
    for (event_index, ev) in events.recent_with_index().rev().take(new_count).rev() {
        let kuluu_snapshot::ViewerEvent::ActionStarted {
            actor_id,
            action_id,
            action_kind,
            animation,
            target_id,
            ..
        } = *ev
        else {
            continue;
        };
        if !crate::item_use_presentation::ItemUsePresentation::admits(
            item_use.as_deref(),
            action_kind,
        ) {
            continue;
        }
        let Some(mut actor) = q_actors.iter_mut().find(|a| a.world_id == actor_id) else {
            continue;
        };
        if action_kind == ffxi_proto::melee::CATEGORY_BASIC_ATTACK
            && melee_travel.dropped_for_event(event_index, || {
                self_status
                    .as_ref()
                    .is_some_and(|status| status.drops_swing(actor_id))
            })
        {
            continue;
        }
        actor.drop_unended_motion();

        // An interrupt arrives on any start category carrying a "sp*" FourCC
        // (vendor/server/src/map/action/interrupts.cpp MagicInterrupt); treating it as a start would
        // re-arm the looping pose for CAST_TIMEOUT_FRAMES instead of dropping it.
        let start = matches!(action_kind, 7 | 9 | 10 | 12 | MAGIC_START_CATEGORY)
            .then(|| ffxi_vocab::magic::magic_start_routine(action_id))
            .flatten();
        // An interrupted aim re-issues the ranged-start category carrying the
        // SkillInterrupt animation id (vendor/server/src/map/action/interrupts.cpp
        // RangedInterrupt); matching the animation drops the aim even for a
        // payload whose FourCC is not the "sp??" marker the check above keys on.
        let ranged_interrupt = action_kind == ffxi_proto::melee::CATEGORY_RANGED_START
            && animation == Some(ffxi_proto::melee::RANGED_INTERRUPT_ANIMATION);
        if start.is_some_and(|m| m.interrupt) || ranged_interrupt {
            // Only a pose that outlives its own clip needs dropping; a one-shot has already
            // finished by the time an interrupt could matter (interrupts.cpp MagicInterrupt).
            if actor.action.is_some_and(|a| a.held()) {
                actor.action = None;
            }
            continue;
        }
        let cast_routine_id = start.map(|m| DatId::from_name(&m.id));
        let cast_suffix = match (action_kind == MAGIC_START_CATEGORY, cast_routine_id) {
            (true, None) => spell_suffix.suffix(actor_root.0.as_deref(), action_id),
            _ => None,
        };
        // A FourCC start keeps its category's looping semantics
        // (vendor/server/src/map/enums/four_cc.h): the generic `cast`/`calg` loops its one Motion
        // stage until resolution, while `cate`/`cait` wind up and settle.
        let fourcc_looping = matches!(action_kind, 10 | 12);
        let is_start = matches!(action_kind, 7 | 9 | 10 | 12 | MAGIC_START_CATEGORY);
        match cast_routine_id
            .map(|id| (id, action_kind == MAGIC_START_CATEGORY || fourcc_looping))
            .or_else(|| action_routine(action_kind, action_id, cast_suffix, animation))
        {
            None => {
                actor.finish_held_action(action_kind, action_id, animation);
            }
            Some((mut routine, mut looping)) => {
                // `calg` and `shlg` author no motion of their own: they name the `lc??` aim or the
                // `ls??` shot from the ranged model's Info byte (crate::ranged_motion). The song
                // cast `caso` carries the same stage in song mode and names the instrument's `lc??`.
                if matches!(
                    action_kind,
                    ffxi_proto::melee::CATEGORY_RANGED_START
                        | ffxi_proto::melee::CATEGORY_RANGED_FINISH
                        | MAGIC_START_CATEGORY
                ) {
                    use crate::ranged_motion::{resolve_equipment_routine, EquipmentRoutine};
                    match resolve_equipment_routine(&actor.routines, routine, actor.ranged_info) {
                        EquipmentRoutine::NotEquipment => {}
                        // The aim and the instrument songs wind up and then hold their second
                        // stage (`settle` below); the shot plays once. The voice song has one
                        // stage, which loops until the release
                        // (docs/stage49-checks-implement-d433-w330-20261228.json).
                        EquipmentRoutine::Named(named) => {
                            routine = named;
                            looping = action_kind == MAGIC_START_CATEGORY
                                && first_motion_stage(&actor.routines, named).is_some_and(
                                    |stage| {
                                        settle_motion_stage(&actor.routines, named, stage.clip)
                                            .is_none()
                                    },
                                );
                        }
                        EquipmentRoutine::Unresolved => {
                            if actor.action.is_some_and(|a| a.held()) {
                                actor.action = None;
                            }
                            continue;
                        }
                    }
                }
                // A travelling attacker's swing has its own authored pose (`atf0/atl0/atr0/atb0`,
                // research/xim Actor.kt onAttackMainHand), so this pass takes that clip rather than the
                // standing limb one whenever the model carries it: the scheduler arm has already armed
                // that swing's sounds and damage for the same event, and a standing body under them is
                // the bug.
                if action_kind == ffxi_proto::melee::CATEGORY_BASIC_ATTACK {
                    // No swing body: the running finish motion keeps the actor.
                    if melee_travel.swingless_for_event(event_index, || {
                        crate::melee_swing::draws_standing_swing(&actor.routines)
                            && q_running
                                .iter()
                                .any(|(w, s)| w.id == actor_id && s.blocks_standing_swing())
                    }) {
                        continue;
                    }
                    let travel = crate::melee_swing::melee_travel_for_event(
                        &mut melee_travel,
                        &motion,
                        event_index,
                        actor_id,
                        target_id,
                    );
                    // One answer for both consumers: this is the same `swing_routine_for` call the scheduler
                    // arm made for this event — same limb/travel/bearing/seed (`event_index`, stamped by the log so it
                    // does not depend on how many entries either reader drained). A live RNG here would put one
                    // swing's sounds and damage over another swing's body. The fallbacks are inside it:
                    // travelling routine the model lacks → forward one → limb routine; limb missing (no bti0/cti0/dti0 Motion
                    // clip, vendor/server/src/map/attack.h AttackAnimation) → `ati0`, which an unresolved lookup
                    // below still turns into the same silent skip it always was.
                    if let Some(anim) =
                        animation.and_then(ffxi_proto::melee::AttackAnimation::from_wire)
                    {
                        routine = DatId::from_name(&melee_travel.swing_for_event(
                            event_index,
                            actor_id,
                            |last_swing| {
                                crate::melee_swing::swing_routine_for(
                                    crate::melee_swing::Swing {
                                        animation: anim,
                                        travel,
                                        sector: crate::melee_swing::swing_sector(
                                            &motion, actor_id, target_id,
                                        ),
                                        seed: event_index,
                                        last_swing,
                                    },
                                    actor.swing_model(),
                                    &|name: [u8; 4]| {
                                        routine_motion_clip(
                                            &actor.routines,
                                            &actor.rejected_routines,
                                            DatId::from_name(&name),
                                        )
                                        .is_some()
                                    },
                                )
                            },
                        ));
                        looping = false;
                    }
                }
                let stage = match first_motion_stage(&actor.routines, routine) {
                    Some(stage) => stage,
                    // A mob DAT may lack the spell school's cast routine (cawh & co);
                    // the generic `cast` is the race-base fallback the start pose still
                    // reads.
                    None if action_kind == MAGIC_START_CATEGORY
                        && routine != DatId::from_str("cast") =>
                    {
                        match first_motion_stage(&actor.routines, DatId::from_str("cast")) {
                            Some(stage) => stage,
                            None => {
                                tracing::debug!(
                                    target: "combat",
                                    actor_id,
                                    ?routine,
                                    "no cast clip on this model; start pose skipped"
                                );
                                continue;
                            }
                        }
                    }
                    // A monster skill's wind-up loops the linked clip until the finish or an
                    // interrupt drops it
                    // (docs/monster-ready-pose-and-draw-paired-observations-implement-c399-w67-20261224.json).
                    None if action_kind == ffxi_proto::melee::CATEGORY_SKILL_START
                        && start.is_some() =>
                    {
                        match linked_motion_stage(&actor.routines, routine) {
                            Some(stage) => {
                                looping = true;
                                stage
                            }
                            None => {
                                tracing::debug!(
                                    target: "combat",
                                    actor_id,
                                    ?routine,
                                    "no linked motion clip on this model; wind-up pose skipped"
                                );
                                continue;
                            }
                        }
                    }
                    None => {
                        tracing::debug!(
                            target: "combat",
                            actor_id,
                            action_kind,
                            ?routine,
                            "no motion clip for this action; pose skipped"
                        );
                        continue;
                    }
                };
                let clip_id = stage.clip;

                let (chain, remaining, authored_rate) =
                    action_pacing(&actor, action_kind, routine, &stage, looping);
                // Only a start (vendor/server/src/map/enums/four_cc.h) holds a pose past its
                // wind-up; a swing or a completion motion is over when its clip is.
                let settle = (is_start && !looping)
                    .then(|| settle_motion_stage(&actor.routines, routine, clip_id))
                    .flatten();
                actor.action = Some(ActionPlayback {
                    clip_id,
                    looping,
                    remaining,
                    // A pose that does not loop plays one pass, so the queue knows when it has
                    // played out. The base pick after it then takes its transition-out, and the
                    // upper-body slot that only a travelling swing fills is emptied.
                    num_loops: (!looping).then_some(1),
                    transition_in: stage.blend.incoming.whole_frames(),
                    transition_out: stage.blend.outgoing.whole_frames(),
                    cast_pose: action_kind == MAGIC_START_CATEGORY,
                    settle,
                    authored_rate,
                    item_preparation: action_kind == ffxi_proto::melee::CATEGORY_ITEM_START,
                    chain,
                    elapsed: 0.0,
                    yields_to_pick: false,
                    holds_through_replay: false,
                    // The sheathe after a killing swing starts before the swing's clip has played
                    // out (docs/kill-swing-sheathe-kneel-implement-2d89-20261229.json).
                    yields_to_status: action_kind == ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                    turn: false,
                    unended_from: None,
                    ends_on_sit_change: false,
                    drawn: false,
                    routine: None,

                    clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                });
                // The swing body keeps the pace of its routine, which the melee dispatch speeds
                // up for a round of several swings.
                if action_kind == ffxi_proto::melee::CATEGORY_BASIC_ATTACK {
                    let multi_swing = follow_ups
                        .as_ref()
                        .is_some_and(|f| f.in_multi_swing_round(actor_id, event_index));
                    actor.speed_up_action(crate::melee_swing::follow_up_swing::round_swing_speed(
                        multi_swing,
                    ));
                }
            }
        }
    }
}

pub fn update_ffxi_render_actor_lighting(
    settings: kuluu_render_gfx::graphics::enhanced::GraphicsLevers,
    ambient: Res<GlobalAmbientLight>,
    zone_lighting: Res<kuluu_render_gfx::weather::ZoneDirectionalLighting>,
    q_sun: Query<
        (&DirectionalLight, &GlobalTransform),
        (
            With<kuluu_render_gfx::sun_moon::IsSun>,
            Without<kuluu_render_gfx::sun_moon::IsMoon>,
        ),
    >,
    q_moon: Query<
        (&DirectionalLight, &GlobalTransform),
        (
            With<kuluu_render_gfx::sun_moon::IsMoon>,
            Without<kuluu_render_gfx::sun_moon::IsSun>,
        ),
    >,
    (mut q_actors, parts, event_fields): (
        Query<(&mut FfxiRenderActor, &GlobalTransform, Option<&ChildOf>)>,
        Query<(&FfxiInstanceSlot, &ViewVisibility)>,
        Query<&kuluu_render_core::components::EventActorFields>,
    ),
    time: Res<Time>,
    (collision, mut ground_memo): (
        Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>,
        Local<kuluu_render_gfx::dat_mzb::GroundLightingMemo>,
    ),
    (weather, scene_light): (
        Res<kuluu_render_gfx::weather::ZoneWeather>,
        Res<kuluu_render_gfx::sun_moon::SceneLight>,
    ),
    clock: Res<kuluu_render_core::vana_time::VanaClock>,
    mut registry: ResMut<FfxiSkinRegistry>,
    graphics: Option<Res<kuluu_render_core::graphics_settings::GraphicsSettings>>,
    clipping: Option<Res<kuluu_render_gfx::dat_mzb::ClippingPlane>>,
    config: Option<Res<ConfigFieldValues>>,
) {
    const AMBIENT_REF_LUX: f32 = 1000.0;
    const DIR_REF_LUX: f32 = 12000.0;

    const COLOR_BIAS: Vec3 = Vec3::new(1.4, 1.36, 1.45);
    const AMBIENT_BIAS_BELOW: f32 = 0.5;
    const AMBIENT_FLOOR: f32 = 0.12;

    // research/xim EnvironmentSection.kt getModelLightingParams,168: actors are lit by the model block's
    // entity ambient. When the zone ships 0x2F records, use that authored ambient
    // directly — the data already carries the day/night level and a ~2.4:1 sun:ambient
    // ratio, so scaling it by GlobalAmbientLight (amb_k) and the dark-fallback
    // COLOR_BIAS only lifted the shadow side and flattened the model's form.
    let mut amb_rgb = if zone_lighting.valid {
        zone_lighting.ambient_entity
    } else {
        let amb = ambient.color.to_linear();
        let amb_k = (ambient.brightness / AMBIENT_REF_LUX).clamp(0.0, 1.5);
        let mut a = Vec3::new(amb.red, amb.green, amb.blue) * amb_k;
        if a.max_element() < AMBIENT_BIAS_BELOW {
            a *= COLOR_BIAS;
        }
        a
    };
    amb_rgb = amb_rgb.max(Vec3::splat(AMBIENT_FLOOR));
    let ambient_v = amb_rgb.extend(1.0);

    let extract = |opt: Option<(&DirectionalLight, &GlobalTransform)>| -> (Vec4, Vec4) {
        match opt {
            Some((dl, gt)) if dl.illuminance > 0.0 => {
                let f = gt.forward();
                let c = dl.color.to_linear();
                let k = (dl.illuminance / DIR_REF_LUX).clamp(0.0, 1.0);
                (
                    Vec4::new(f.x, f.y, f.z, 0.0),
                    Vec4::new(c.red, c.green, c.blue, k),
                )
            }
            _ => (Vec4::ZERO, Vec4::ZERO),
        }
    };
    // research/xim EnvironmentSection.kt getLightingParams lights: actors take a single
    // model light (sun_moon::SceneLight), so dir0 carries it and dir1 is
    // unused. The procedural sun/moon DirectionalLights remain the fallback when the
    // zone ships no 0x2F records.
    let (dir0_dir, dir0_color, dir1_dir, dir1_color) = if zone_lighting.valid {
        let (md, mc) = if zone_lighting.model_dir != Vec3::ZERO && zone_lighting.model_k > 0.0 {
            let f = (-zone_lighting.model_dir).normalize_or_zero();
            let c = zone_lighting.model_color;
            (
                Vec4::new(f.x, f.y, f.z, 0.0),
                Vec4::new(c.x, c.y, c.z, zone_lighting.model_k),
            )
        } else {
            (Vec4::ZERO, Vec4::ZERO)
        };
        (md, mc, Vec4::ZERO, Vec4::ZERO)
    } else {
        let (d0d, d0c) = extract(q_sun.single().ok());
        let (d1d, d1c) = extract(q_moon.single().ok());
        (d0d, d0c, d1d, d1c)
    };

    let realistic = if settings.realistic_shading() {
        1.0
    } else {
        0.0
    };

    let receive = if settings.actors_receive_shadows() {
        1.0
    } else {
        0.0
    };

    let lighting = FfxiLightingUniform {
        ambient: ambient_v,
        dir0_dir,
        dir0_color,
        dir1_dir,
        dir1_color,

        point_pos: [Vec4::ZERO; kuluu_render_gfx::skinned_ffxi_material::MAX_POINT_LIGHTS],
        point_color: [Vec4::ZERO; kuluu_render_gfx::skinned_ffxi_material::MAX_POINT_LIGHTS],
        point_atten: [Vec4::ZERO; kuluu_render_gfx::skinned_ffxi_material::MAX_POINT_LIGHTS],
        time_params: Vec4::ZERO,
        fog_range: Vec4::ZERO,
        fog_color: Vec4::ZERO,
    };

    const MINUTES_PER_HOUR: f32 = 60.0;
    let minutes =
        (kuluu_render_gfx::sun_moon::vana_sky_from_clock(&clock).hour * MINUTES_PER_HOUR) as u32;
    // Actors fog through the entity range of the area they stand in, not the terrain range.
    let settings_scale = graphics.map_or(1.0, |g| g.draw_distance_scale);
    let clipping = clipping.as_deref().copied().unwrap_or_default();
    let entity_fog = |record: &ffxi_dat::weather::WeatherRecord| {
        let fog_scale = settings_scale * clipping.in_zone(Some(record)).actors;
        kuluu_render_gfx::weather::fog_range(
            record,
            kuluu_render_gfx::weather::FogClass::Entity,
            fog_scale,
        )
        .uniform()
    };
    let zone_fog = weather
        .area_current
        .or(weather.current)
        .map_or(Vec4::ZERO, |record| entity_fog(&record));
    let fixed_light_on = blur_effect_on(config.as_deref());
    let elapsed_frames = time.delta_secs() * FRAME_RATE;
    // `PostUpdate` writes the visibility, so here it tells what the last frame drew.
    let drawn_slots: std::collections::HashSet<u32> = parts
        .iter()
        .filter(|(_, visibility)| visibility.get())
        .map(|(slot, _)| slot.0)
        .collect();
    for (mut actor, transform, wire) in &mut q_actors {
        let mut lighting = lighting.clone();
        lighting.fog_range = zone_fog;
        let found = ground_memo.lighting_at(&collision, transform.translation());
        let ground = actor.last_ground.resolve(collision.source_file_id(), found);
        let event = wire.and_then(|wire| event_fields.get(wire.parent()).ok());
        if let Some(record) = actor
            .last_ground
            .light_area(ground, event)
            .and_then(|area| weather.sample_for_area(area, minutes))
        {
            lighting.fog_range = entity_fog(&record);
            let (ambient, direction, color) =
                kuluu_render_gfx::sun_moon::actor_area_lighting(&record, &scene_light);
            lighting.ambient = ambient;
            lighting.dir0_dir = direction;
            lighting.dir0_color = color;
            lighting.dir1_dir = Vec4::ZERO;
            lighting.dir1_color = Vec4::ZERO;
        }
        let drawn = actor
            .instance_slots
            .iter()
            .any(|slot| drawn_slots.contains(slot));
        actor.area_light.apply(&mut lighting, drawn, elapsed_frames);
        if let Some(fixed) = actor.fixed_light.filter(|_| fixed_light_on) {
            apply_fixed_light(&mut lighting, fixed);
        }
        registry.set_skin_lighting(actor.skin_slot, &lighting);
        for &slot in &actor.instance_slots {
            registry.set_instance_lighting_flags(slot, realistic, receive);
        }
    }
}

/// A model with a kind 0x5E chunk draws with a fixed grey ambient in place of the area ambient,
/// and with no directional light unless the chunk keeps the lights
/// (docs/actor-fixed-ambient-0x5e-implement-f3aa-w4-20261214.json). [`blur_effect_on`] gates it. Fog is unchanged.
fn apply_fixed_light(lighting: &mut FfxiLightingUniform, fixed: FixedLight) {
    lighting.ambient = Vec3::splat(ffxi_dat::fixed_light::FIXED_AMBIENT).extend(1.0);
    if !fixed.keeps_lights {
        lighting.dir0_color = Vec4::ZERO;
        lighting.dir1_color = Vec4::ZERO;
    }
}

// Re-picking nearest-N scans and sorts every scene light per actor; nearest-N
// membership cannot visibly shift under sub-quarter-metre movement (light
// ranges are metres), so re-selection is gated on this displacement.
const POINT_LIGHT_RESELECT_EPSILON: f32 = 0.25;

// The nearest-N *selection* for an actor, cached across frames; the packed
// arrays are still refreshed from the live lights every frame so per-light
// flicker/night modulation keeps animating. `positions` pins the selection to
// the light set it was computed against: any positional drift or reorder of a
// selected slot (zone reload, /lights emitters) forces a re-pick.
struct ActorPointLightSelection {
    eval_pos: Vec3,
    ground: Option<kuluu_render_gfx::dat_mzb::GroundLighting>,
    count: usize,
    lights_len: usize,
    indices: Vec<u32>,
    positions: Vec<Vec3>,
}

impl ActorPointLightSelection {
    fn valid_for(
        &self,
        pos: Vec3,
        ground: Option<kuluu_render_gfx::dat_mzb::GroundLighting>,
        count: usize,
        lights: &[kuluu_render_gfx::zone_point_lights::ZonePointLight],
    ) -> bool {
        self.ground == ground
            && self.count == count
            && self.lights_len == lights.len()
            && self.eval_pos.distance_squared(pos)
                <= POINT_LIGHT_RESELECT_EPSILON * POINT_LIGHT_RESELECT_EPSILON
            && self
                .indices
                .iter()
                .zip(&self.positions)
                .all(|(&i, &p)| lights.get(i as usize).map(|l| l.world_pos) == Some(p))
    }
}

/// The strength at which the reference ranks the area's directional light among the point lights
/// (docs/actor-ground-shadow-paired-observations-implement-1462-w21-20261222.json).
const AREA_LIGHT_STRENGTH: f32 = 0.001;

pub fn update_ffxi_actor_point_lights(
    active: Res<kuluu_render_gfx::zone_point_lights::ActiveSceneLights>,
    settings: kuluu_render_gfx::graphics::enhanced::GraphicsLevers,
    collision: Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>,
    mut ground_memo: Local<kuluu_render_gfx::dat_mzb::GroundLightingMemo>,
    mut q_actors: Query<(&mut FfxiRenderActor, &GlobalTransform)>,
    mut registry: ResMut<FfxiSkinRegistry>,
    config: Option<Res<ConfigFieldValues>>,
) {
    if active.lights.is_empty() {
        for (mut actor, _) in &mut q_actors {
            if actor.shadow_point_light.is_some() {
                actor.shadow_point_light = None;
                actor.shadow_lamp = None;
            }
        }
        return;
    }
    // The baseline takes an actor's lamps from the floor only
    // (docs/charts/world-render-actor-light-and-shadow.md, "Rule: actor draw").
    let count = if settings.point_shadows() {
        ffxi_dat::mzb::LIGHT_REFERENCE_COUNT
    } else {
        0
    };
    let fixed_light_on = blur_effect_on(config.as_deref());
    for (mut actor, gt) in &mut q_actors {
        actor.shadow_point_light = None;
        actor.shadow_lamp = None;
        if fixed_light_on && actor.fixed_light.is_some_and(|fixed| !fixed.keeps_lights) {
            continue;
        }
        let pos = gt.translation();
        let found = ground_memo.lighting_at(&collision, pos);
        let ground = actor.last_ground.resolve(collision.source_file_id(), found);
        let cached_valid = actor
            .point_light_selection
            .as_ref()
            .is_some_and(|sel| sel.valid_for(pos, ground, count, &active.lights))
            && !collision.is_changed();
        if !cached_valid {
            let indices = match ground {
                Some(ground) => kuluu_render_gfx::zone_point_lights::authored_point_light_indices(
                    &active.lights,
                    &ground.lights,
                ),
                None => kuluu_render_gfx::zone_point_lights::nearest_point_light_indices(
                    pos,
                    &active.lights,
                    count,
                ),
            };
            let positions = indices
                .iter()
                .map(|&i| active.lights[i as usize].world_pos)
                .collect();
            actor.point_light_selection = Some(ActorPointLightSelection {
                eval_pos: pos,
                ground,
                count,
                lights_len: active.lights.len(),
                indices,
                positions,
            });
        }
        let Some(sel) = actor.point_light_selection.as_ref() else {
            continue;
        };
        let shadow_point_light = kuluu_render_gfx::zone_point_lights::strongest_point_light(
            pos,
            &active.lights,
            &sel.indices,
        )
        .filter(|best| best.strength >= AREA_LIGHT_STRENGTH)
        .filter(|best| {
            sel.ground.is_none_or(|ground| {
                kuluu_render_gfx::zone_point_lights::floor_lamp_lays_shadow(
                    &ground.lights,
                    best.light.light_id,
                )
            })
        });
        let shadow_lamp = shadow_point_light.and_then(|best| {
            active
                .lights
                .iter()
                .position(|light| std::ptr::eq(light, best.light))
        });
        let shadow_point_light = shadow_point_light.map(|best| best.direction);
        let (point_pos, point_color, point_atten) = if settings.point_shadows() {
            kuluu_render_gfx::zone_point_lights::point_light_arrays_for(
                &active.lights,
                &sel.indices,
            )
        } else {
            kuluu_render_gfx::zone_point_lights::actor_directional_point_light(
                pos,
                &active.lights,
                &sel.indices,
            )
        };

        registry.set_skin_point_lights(actor.skin_slot, point_pos, point_color, point_atten);
        actor.shadow_point_light = shadow_point_light;
        actor.shadow_lamp = shadow_lamp;
    }
}

pub fn add_tick_system(app: &mut App) {
    app.add_systems(
        Update,
        tick_ffxi_render_actors.in_set(crate::actor_motion::ActorMotionSystems::Pose),
    );
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoseState {
    Idle,
    Walk,
    Run,
    StrafeLeft,
    StrafeRight,
    Back,
    Sit,
    Kneel,
    Heal,
    Dead,
}

impl PoseState {
    pub fn label(self) -> &'static str {
        match self {
            PoseState::Idle => "idle",
            PoseState::Walk => "walk",
            PoseState::Run => "run",
            PoseState::StrafeLeft => "strafeL",
            PoseState::StrafeRight => "strafeR",
            PoseState::Back => "back",
            PoseState::Sit => "sit",
            PoseState::Kneel => "kneel",
            PoseState::Heal => "heal",
            PoseState::Dead => "dead",
        }
    }

    pub fn from_name(s: &str) -> Option<PoseState> {
        Some(match s {
            "idle" => PoseState::Idle,
            "walk" => PoseState::Walk,
            "run" => PoseState::Run,
            "strafeL" | "strafel" => PoseState::StrafeLeft,
            "strafeR" | "strafer" => PoseState::StrafeRight,
            "back" => PoseState::Back,
            "sit" => PoseState::Sit,
            "kneel" => PoseState::Kneel,
            "heal" => PoseState::Heal,
            "dead" => PoseState::Dead,
            _ => return None,
        })
    }
}

pub fn inputs_for_pose(state: PoseState, engaged: bool) -> ActorAnimInputs {
    use ffxi_actor::actor_state::{EngageAnimationState, RestKind};

    let mut inputs = ActorAnimInputs {
        engage_state: if engaged {
            EngageAnimationState::Engaged
        } else {
            EngageAnimationState::NotEngaged
        },
        ..Default::default()
    };

    match state {
        PoseState::Idle => {}
        PoseState::Walk => {
            inputs.moving = true;
            inputs.walking = true;
        }
        PoseState::Run => {
            inputs.moving = true;
            inputs.forward_vel = 1.0;
        }
        PoseState::StrafeLeft => {
            inputs.moving = true;

            inputs.forward_vel = -0.5;
            inputs.strafe_vel = -1.0;
        }
        PoseState::StrafeRight => {
            inputs.moving = true;
            inputs.forward_vel = 0.0;
            inputs.strafe_vel = 1.0;
        }
        PoseState::Back => {
            inputs.moving = true;
            inputs.forward_vel = -1.0;
        }
        PoseState::Sit => inputs.rest = RestKind::Sit,
        PoseState::Kneel => inputs.rest = RestKind::Kneel,
        PoseState::Heal => inputs.rest = RestKind::Heal,
        PoseState::Dead => inputs.dead = true,
    }

    inputs
}

#[cfg(test)]
mod actor_texture_tests {
    use super::*;
    use ffxi_dat::texture::TexFormat;

    #[test]
    fn conflux_reflection_coverage_stays_local_to_each_mesh_section() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut loaded = load_npc(&root, crate::look_resolver::npc_dat_id(2321))
            .expect("installed Conflux model");
        let original = prepare_actor_parts(&loaded, Vec::new(), 0.0, 1.0);
        assert!(!original.skel_built.is_empty());
        assert!(original
            .skel_built
            .iter()
            .all(|part| !part.texture_alpha_test));

        let mut section = loaded.skel_meshes[0].meshes[0].clone();
        let mut sections = vec![section.clone()];
        section.render_properties.specular_highlight_enabled = false;
        sections.push(section.clone());
        section.render_properties.specular_highlight_enabled = true;
        section.render_properties.flag2 = 1;
        sections.push(section);
        loaded.skel_meshes.truncate(1);
        loaded.skel_meshes[0].meshes = sections;
        let parts = prepare_actor_parts(&loaded, Vec::new(), 0.0, 1.0);

        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mesh_handles = add_part_meshes(&parts, &mut meshes);
        let mut materials = Assets::<FfxiSkinnedMaterial>::default();
        let mut cache = FfxiSkinnedMaterialCache::default();
        let mut registry = FfxiSkinRegistry::default();
        let skin_slot = registry.alloc_skin();
        let mut state = bevy::ecs::system::SystemState::<Commands>::new(&mut world);
        let mut commands = state.get_mut(&mut world).expect("commands");
        let actor_root = commands.spawn_empty().id();
        let slots = build_actor_children(
            &mut commands,
            &mesh_handles,
            &[],
            &mut materials,
            &mut cache,
            &mut registry,
            &parts,
            actor_root,
            skin_slot,
        );
        state.apply(&mut world);

        let policy: Vec<_> = slots
            .iter()
            .map(|&slot| {
                let instance = registry.instance_mut(slot);
                assert_eq!(
                    instance.opacity, 1.0,
                    "baseline reflection must preserve opaque arrival"
                );
                instance.texture_alpha_test
            })
            .collect();
        assert_eq!(policy, [0.0, 1.0, 0.0]);
        assert_eq!(
            cache.len(),
            1,
            "baseline sections share one opaque material"
        );
    }

    fn reflection_props(
        spec_enabled_nonzero: bool,
        flag2: u8,
    ) -> ffxi_dat::skel_mesh::RenderProperties {
        ffxi_dat::skel_mesh::RenderProperties {
            specular_highlight_enabled: spec_enabled_nonzero,
            flag2,
            ..Default::default()
        }
    }

    #[test]
    fn non_unit_spec_enabled_selects_default_reflection_and_covers_alpha() {
        assert!(block_reflection(&reflection_props(true, 0), false).covers_alpha());
        assert!(!block_reflection(&reflection_props(false, 0), false).covers_alpha());
    }

    #[test]
    fn custom_selector_covers_alpha_only_with_actor_evev() {
        assert!(block_reflection(&reflection_props(false, 1), true).covers_alpha());
        assert!(!block_reflection(&reflection_props(false, 1), false).covers_alpha());
        assert!(block_reflection(&reflection_props(true, 1), false).covers_alpha());
    }

    /// Spawns the parts of `loaded` as the load task and the publish step do, and returns the
    /// draw record and material of each part.
    fn spawned_reflections(
        mut loaded: LoadedActor,
        highlight: Option<Handle<Image>>,
    ) -> (Vec<Handle<Image>>, Vec<(FfxiInstance, FfxiSkinnedMaterial)>) {
        let mut parts = prepare_actor_parts(&loaded, Vec::new(), 0.0, 1.0);
        let (names, cpu_images) = split_actor_textures(
            std::mem::take(&mut loaded.textures),
            kuluu_render_gfx::zone_texture::TextureQuality::default(),
        );
        parts.texture_names = names;
        let mut images = Assets::<Image>::default();
        let handles: Vec<_> = cpu_images.into_iter().map(|i| images.add(i)).collect();
        let mut meshes = Assets::<Mesh>::default();
        let mesh_handles = add_part_meshes(&parts, &mut meshes);
        let mut materials = Assets::<FfxiSkinnedMaterial>::default();
        let mut cache = FfxiSkinnedMaterialCache::default();
        if let Some(highlight) = highlight {
            cache.set_highlight(highlight);
        }
        let mut registry = FfxiSkinRegistry::default();
        let skin_slot = registry.alloc_skin();
        let mut world = World::new();
        let mut state: bevy::ecs::system::SystemState<Commands> =
            bevy::ecs::system::SystemState::new(&mut world);
        let mut commands = state.get_mut(&mut world).expect("commands param");
        let root = commands.spawn_empty().id();
        build_actor_children(
            &mut commands,
            &mesh_handles,
            &handles,
            &mut materials,
            &mut cache,
            &mut registry,
            &parts,
            root,
            skin_slot,
        );
        state.apply(&mut world);
        let mut q = world.query::<(&FfxiInstanceSlot, &MeshMaterial3d<FfxiSkinnedMaterial>)>();
        let mut drawn: Vec<_> = q.iter(&world).collect();
        drawn.sort_by_key(|(slot, _)| slot.0);
        let drawn = drawn
            .into_iter()
            .map(|(slot, material)| {
                (
                    registry.instance(slot.0).clone(),
                    materials.get(&material.0).expect("part material").clone(),
                )
            })
            .collect();
        (handles, drawn)
    }

    fn reflecting_actor(
        properties: Vec<ffxi_dat::skel_mesh::RenderProperties>,
        with_evev: bool,
    ) -> LoadedActor {
        let mut textures = vec![NamedTexture {
            name: "tim     body    ".to_string(),
            is_evev: false,
            texture: tex(2, 2),
        }];
        if with_evev {
            textures.push(NamedTexture {
                name: "tim     shine   ".to_string(),
                is_evev: true,
                texture: tex(2, 2),
            });
        }
        let mut loaded = synth_loaded(textures);
        loaded.skel_meshes = vec![SkelMesh {
            id: DatId::from_str("hh_m"),
            meshes: properties
                .into_iter()
                .map(|render_properties| MeshBuffer {
                    mesh_type: MeshType::Mesh,
                    texture_name: "tim     body    ".to_string(),
                    render_properties,
                    has_vertex_color: false,
                    vertices: vec![
                        ffxi_dat::skel_mesh::SkinVertex {
                            p0: [0.0; 3],
                            p1: [0.0; 3],
                            n0: [0.0, 0.0, 1.0],
                            n1: [0.0; 3],
                            u: 0.0,
                            v: 0.0,
                            joint0_weight: 1.0,
                            joint1_weight: 0.0,
                            joint_index0: 0,
                            joint_index1: 0,
                            color: ffxi_dat::skel_mesh::MATERIAL_DIFFUSE_COLOR,
                        };
                        3
                    ],
                    cloth: None,
                })
                .collect(),
            occlude_type: 0,
            motion_membership: None,
        }];
        loaded
    }

    #[test]
    fn untextured_triangles_make_no_part() {
        let blocks = vec![reflection_props(false, 0); 2];
        let mut loaded = reflecting_actor(blocks, false);
        loaded.skel_meshes[0].meshes[1].has_vertex_color = true;
        let parts = prepare_actor_parts(&loaded, Vec::new(), 0.0, 1.0);
        assert_eq!(parts.skel_built.len(), 1);
    }

    #[test]
    fn a_crown_block_looks_up_the_actors_own_texture() {
        let crown = ffxi_dat::skel_mesh::RenderProperties {
            specular_highlight_power: 146.0,
            ..reflection_props(false, 1)
        };
        let loaded = reflecting_actor(vec![reflection_props(false, 0), crown], true);
        let (handles, drawn) = spawned_reflections(loaded, None);
        let [(plain, plain_material), (crown, crown_material)] = &drawn[..] else {
            panic!("two parts, got {}", drawn.len());
        };
        assert_eq!(plain.reflection_mode, 0.0);
        assert_eq!(plain.texture_alpha_test, 1.0);
        assert_eq!(plain_material.reflection_texture, None);
        assert_eq!(
            crown.reflection_mode,
            ReflectionMode::SphereMap.shader_value()
        );
        assert_eq!(crown.reflection_strength, 2.0 * 73.0 / 255.0);
        assert_eq!(crown.texture_alpha_test, 0.0);
        assert_eq!(
            crown_material.reflection_texture.as_ref(),
            Some(&handles[1])
        );
        assert_eq!(
            crown_material.base_color_texture.as_ref(),
            Some(&handles[0])
        );
    }

    #[test]
    fn a_spec_block_looks_up_the_shared_highlight() {
        let mail = ffxi_dat::skel_mesh::RenderProperties {
            specular_highlight_power: 64.0,
            ..reflection_props(true, 0)
        };
        let highlight = Assets::<Image>::default().add(Image::default());
        let (_, drawn) = spawned_reflections(
            reflecting_actor(vec![mail.clone()], false),
            Some(highlight.clone()),
        );
        assert_eq!(
            drawn[0].0.reflection_mode,
            ReflectionMode::Cube.shader_value()
        );
        assert_eq!(drawn[0].1.reflection_texture, Some(highlight));

        let (_, drawn) = spawned_reflections(reflecting_actor(vec![mail], false), None);
        assert_eq!(drawn[0].0.reflection_mode, 0.0);
        assert_eq!(drawn[0].0.texture_alpha_test, 0.0);
    }

    fn tex(width: u32, height: u32) -> DecodedTexture {
        DecodedTexture {
            width,
            height,
            format_tag: TexFormat::Bgra32,
            alpha_scale: ffxi_dat::texture::AlphaScale::Stored,
            rgba: vec![0xFF; (width as usize) * (height as usize) * 4],
        }
    }

    fn synth_loaded(textures: Vec<NamedTexture>) -> LoadedActor {
        LoadedActor {
            skeleton: Arc::new(Skeleton {
                id: DatId::from_str("0000"),
                joints: Vec::new(),
                references: Vec::new(),
                bounding_boxes: Vec::new(),
                look_at_limits: Vec::new(),
            }),
            skel_meshes: Vec::new(),
            textures,
            animations: Arc::new(Vec::new()),
            battle_clips: Arc::new(Vec::new()),
            routines: Arc::new(HashMap::new()),
            action_assets: Arc::new(kuluu_render_gfx::action_assets::ActionAssets::default()),
            rejected_clips: Vec::new(),
            rejected_routines: Vec::new(),
            model_dat: "test.DAT".to_string(),
            chocobo_race: None,
            mount_seats: None,
            cib: None,
            body_waist: None,
            fixed_light: None,
            outline: None,
            blur_chunk: false,
            weapon_handles: Vec::new(),
            engage_routines: EngageRoutines::default(),
            weapon_effects: Default::default(),
            ranged_info: None,
            swing_order: Default::default(),
            mount_dismount: None,
            server_search: ServerSearch::default(),
            weapon_mesh_slots: Default::default(),
            plate_reference: ffxi_dat::scheduler::DEFAULT_PLATE_REFERENCE,
            collision_spheres: Vec::new(),
        }
    }

    #[test]
    fn actor_images_clamp_on_both_axes() {
        let img = decoded_texture_to_image(
            tex(2, 2),
            kuluu_render_gfx::zone_texture::TextureQuality::default(),
        );
        let ImageSampler::Descriptor(sampler) = img.sampler else {
            panic!("actor images carry their own sampler");
        };
        assert!(matches!(
            (sampler.address_mode_u, sampler.address_mode_v),
            (ImageAddressMode::ClampToEdge, ImageAddressMode::ClampToEdge)
        ));
    }

    #[test]
    fn actor_images_are_render_world_only() {
        let img = decoded_texture_to_image(
            tex(2, 2),
            kuluu_render_gfx::zone_texture::TextureQuality::default(),
        );
        assert_eq!(
            img.asset_usage,
            RenderAssetUsages::RENDER_WORLD,
            "actor texels are never read back on the CPU, so the main-world copy \
             must be dropped at upload"
        );
        assert_eq!(img.data.as_ref().expect("texels").len(), 16);
    }

    #[test]
    fn actor_palettized_and_dxt3_texels_share_one_alpha_at_equal_stored_alpha() {
        let q = kuluu_render_gfx::zone_texture::TextureQuality::default();
        let alpha = |t| decoded_texture_to_image(t, q).data.expect("texels")[3];
        for stored in [0x40, 0x80, 0xC0, 0xFF] {
            let dxt3 = DecodedTexture {
                width: 1,
                height: 1,
                format_tag: TexFormat::Dxt3,
                alpha_scale: ffxi_dat::texture::AlphaScale::Stored,
                rgba: vec![1, 2, 3, stored],
            };
            let palettized = DecodedTexture::palettized(1, 1, vec![1, 2, 3, stored]);
            assert_eq!(alpha(dxt3), alpha(palettized), "stored alpha {stored:#04x}");
        }
    }

    #[test]
    fn prepared_actor_retains_no_decoded_texture_bytes() {
        let mut loaded = synth_loaded(vec![NamedTexture {
            name: "nsxxxxxxtexture1".to_string(),
            is_evev: false,
            texture: tex(2, 2),
        }]);
        let (names, images) = split_actor_textures(
            std::mem::take(&mut loaded.textures),
            kuluu_render_gfx::zone_texture::TextureQuality::default(),
        );
        let parts = prepare_actor_parts(&loaded, names, 0.0, 1.0);

        assert!(
            loaded.textures.is_empty(),
            "the cached PreparedActor must not keep decoded rgba alive"
        );
        assert_eq!(parts.texture_names, vec!["nsxxxxxxtexture1".to_string()]);
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].data.as_ref().expect("texels").len(), 16);
    }

    #[test]
    fn texture_names_and_images_stay_index_aligned() {
        let (names, images) = split_actor_textures(
            vec![
                NamedTexture {
                    name: "first".to_string(),
                    is_evev: false,
                    texture: tex(2, 2),
                },
                NamedTexture {
                    name: "second".to_string(),
                    is_evev: false,
                    texture: tex(4, 1),
                },
            ],
            kuluu_render_gfx::zone_texture::TextureQuality::default(),
        );
        assert_eq!(names, vec!["first".to_string(), "second".to_string()]);
        assert_eq!((images[0].width(), images[0].height()), (2, 2));
        assert_eq!(
            (images[1].width(), images[1].height()),
            (4, 1),
            "build_actor_children zips names against handles and zip truncates \
             silently, so a drift here renders the wrong texture, not an error"
        );
    }

    #[test]
    fn pc_size_selects_authored_scale_and_separates_cached_appearances() {
        let pc = |graph_size, mounted| ActorSubject::Pc {
            race: 8,
            graph_size,
            npc_motion: false,
            mounted,
            equipment: Vec::new(),
            body: None,
            main_weapon: None,
            sub_weapon: None,
            sub_model: None,
            ranged_model: None,
            ranged_weapon: None,
            scale_percent: None,
        };
        let mut bytes = [0xff; ffxi_dat::cib::CIB_LEN];
        bytes[0x0a..0x0e].copy_from_slice(&[92, 96, 100, 1]);
        let cib = Cib::parse(*b"info", &bytes).unwrap();
        let quality = kuluu_render_gfx::zone_texture::TextureQuality::default();
        for (size, expected) in [(0, 0.92), (1, 0.96), (2, 1.0)] {
            let subject = pc(size, false);
            assert!((actor_model_scale(&subject, Some(cib)) - expected).abs() < 1e-6);
            assert_eq!(actor_model_scale(&subject, None), 1.0);
            assert!((actor_model_scale(&pc(size, true), Some(cib)) - expected).abs() < 1e-6);
            for other in 0..=2 {
                assert_eq!(
                    prep_key(&subject, quality) == prep_key(&pc(other, false), quality),
                    size == other
                );
            }
        }
        let event_sized = |mounted| {
            let mut subject = pc(0, mounted);
            if let ActorSubject::Pc { scale_percent, .. } = &mut subject {
                *scale_percent = Some(87);
            }
            subject
        };
        assert!((actor_model_scale(&event_sized(false), Some(cib)) - 0.87).abs() < 1e-6);
        assert!((actor_model_scale(&event_sized(true), Some(cib)) - 0.87).abs() < 1e-6);
        assert!(
            prep_key(&event_sized(false), quality) != prep_key(&pc(0, false), quality),
            "an event scale is a separate prepared appearance"
        );
        for sized in [
            ActorSubject::Npc {
                file_id: 1,
                graph_size: 0,
                scale_percent: Some(60),
            },
            ActorSubject::InitializedNpc {
                appearance_file_id: 1,
                graph_size: 0,
                scale_percent: Some(60),
            },
        ] {
            assert!((actor_model_scale(&sized, Some(cib)) - 0.6).abs() < 1e-6);
        }
        assert_eq!(
            actor_model_scale(
                &ActorSubject::Mount {
                    race: 1,
                    models: RIDDEN_CHOCOBO_MODELS
                },
                Some(cib)
            ),
            1.0
        );
        assert!(
            (actor_model_scale(
                &ActorSubject::Npc {
                    file_id: 1,
                    graph_size: 0,
                    scale_percent: None,
                },
                Some(cib)
            ) - 0.92)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn same_look_spawns_share_one_image_upload() {
        const TEXTURE_NAME: &str = "nsxxxxxxtexture1";

        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mut images = Assets::<Image>::default();
        let mut materials = Assets::<FfxiSkinnedMaterial>::default();
        let mut material_cache = FfxiSkinnedMaterialCache::default();
        let mut registry = FfxiSkinRegistry::default();

        let parts = PreparedParts {
            texture_names: vec![TEXTURE_NAME.to_string()],
            evev_texture: None,
            skel_built: vec![BuiltGroup {
                mesh: Mesh::new(
                    PrimitiveTopology::TriangleList,
                    RenderAssetUsages::default(),
                ),
                texture_name: TEXTURE_NAME.to_string(),
                tint: Vec4::ONE,
                texture_alpha_test: true,
                reflection: BlockReflection::default(),
                light_multiplier: 1.6,
                joint_aabbs: Vec::new().into(),
                model_slot: None,
                cloth: None,
            }],
            bind_joints: FfxiJointMatrices::default(),
            bounds: None,
        };
        let prepared = Arc::new(PreparedActor {
            loaded: synth_loaded(Vec::new()),
            parts,
            scale: 1.0,
        });

        let handle = images.add(decoded_texture_to_image(
            tex(2, 2),
            kuluu_render_gfx::zone_texture::TextureQuality::default(),
        ));
        let mut cache = ActorPrepCache::default();
        let key = ActorPrepKey::Npc {
            file_id: 1,
            graph_size: 0,
            scale_percent: None,
            mipmaps: false,
            anisotropy: 1,
        };
        cache.insert(key.clone(), prepared, vec![handle], 0);
        assert_eq!(images.len(), 1);

        let mut spawned_handles = Vec::new();
        for _ in 0..2 {
            let (hit, image_handles) = cache.get_and_promote(&key).expect("cached entry");
            let mesh_handles = cache.mesh_handles(&key, &mut meshes).expect("cached entry");
            let skin_slot = registry.alloc_skin();
            let mut state: bevy::ecs::system::SystemState<Commands> =
                bevy::ecs::system::SystemState::new(&mut world);
            let mut commands = state.get_mut(&mut world).expect("commands param");
            let root = commands.spawn_empty().id();
            build_actor_children(
                &mut commands,
                &mesh_handles,
                &image_handles,
                &mut materials,
                &mut material_cache,
                &mut registry,
                &hit.parts,
                root,
                skin_slot,
            );
            state.apply(&mut world);
            spawned_handles.push(image_handles);
        }

        for slot in 0..2 {
            assert_eq!(registry.instance_mut(slot).light_multiplier, 1.6);
            assert_eq!(
                registry.instance_mut(slot).ambient_from_material,
                1.0,
                "a colourless skeletal part lights its ambient at the material's 1.0"
            );
        }
        assert_eq!(
            images.len(),
            1,
            "a second spawn of the same look must not add a new Image asset"
        );
        let ids: Vec<Vec<AssetId<Image>>> = spawned_handles
            .iter()
            .map(|hs| hs.iter().map(Handle::id).collect())
            .collect();
        assert_eq!(ids[0], ids[1], "both spawns must share one texture upload");
        assert_eq!(
            material_cache.len(),
            1,
            "FfxiSkinnedMaterialCache keys on AssetId<Image>, so one look must \
             collapse to one material across spawns"
        );
    }
}

#[cfg(test)]
mod mesh_dedup_tests {
    use super::*;
    use bevy::pbr::Material;

    fn arrival_app(enhanced: bool) -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<FfxiSkinnedMaterial>>()
            .init_resource::<FfxiSkinnedMaterialCache>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<ActorLoadInFlight>()
            .init_resource::<crate::scene::TrackedEntities>()
            .insert_resource(kuluu_render_core::graphics_settings::GraphicsSettings {
                enhanced_actor_arrival: enhanced,
                ..default()
            })
            .insert_resource(crate::scene::EntityMesh)
            .add_message::<ActorLookPublished>()
            .add_systems(Update, poll_load_actor_tasks);
        let wire = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(1, wire);
        app.world_mut()
            .resource_mut::<ActorLoadInFlight>()
            .ready
            .push_back(PendingActorSpawn {
                entity_id: 1,
                key: None,
                prepared: synth_prepared(2),
                images: Vec::new(),
                meshes: None,
            });
        (app, wire)
    }

    /// Whether the model that loads in one frame for an actor spawns hidden.
    fn loads_hidden(invis: bool) -> bool {
        let (mut app, wire) = arrival_app(false);
        app.init_resource::<kuluu_render_core::entity_table::EntityTable>();
        let pc = crate::scene::tests::pc_entity(1, invis);
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&pc);
        app.world_mut()
            .entity_mut(wire)
            .insert(kuluu_render_core::components::WorldEntity {
                id: 1,
                act_index: 1,
                kind: kuluu_snapshot::EntityKind::Pc,
            });
        app.update();
        let root = app.world().get::<FfxiRenderRoot>(wire).unwrap().0;
        *app.world().get::<Visibility>(root).unwrap() == Visibility::Hidden
    }

    #[test]
    fn a_model_that_loads_for_a_hidden_player_spawns_hidden() {
        assert!(loads_hidden(true));
        assert!(!loads_hidden(false));
    }

    #[test]
    fn a_held_look_build_delays_the_publication() {
        let (mut app, wire) = arrival_app(false);
        app.world_mut()
            .entity_mut(wire)
            .insert(crate::held_look_change::HeldLookBuild::default());
        app.update();
        assert!(app.world().get::<FfxiRenderRoot>(wire).is_none());
        app.world_mut()
            .entity_mut(wire)
            .remove::<crate::held_look_change::HeldLookBuild>();
        app.update();
        assert!(app.world().get::<FfxiRenderRoot>(wire).is_some());
    }

    #[test]
    fn a_costume_and_its_removal_keep_one_model_and_its_extents() {
        const GEAR_HEIGHT: f32 = 2.0;
        const COSTUME_HEIGHT: f32 = 0.5;
        const COSTUME_FILE: u32 = 1;
        let costume_key = ActorPrepKey::Npc {
            file_id: COSTUME_FILE,
            graph_size: 0,
            scale_percent: None,
            mipmaps: true,
            anisotropy: 1,
        };
        let (mut app, wire) = arrival_app(false);
        app.world_mut()
            .resource_mut::<ActorLoadInFlight>()
            .ready
            .clear();
        app.world_mut()
            .entity_mut(wire)
            .insert(kuluu_render_core::components::WorldEntity {
                id: 1,
                act_index: 1,
                kind: kuluu_snapshot::EntityKind::Pc,
            });
        for (key, height) in [
            (None, GEAR_HEIGHT),
            (Some(costume_key), COSTUME_HEIGHT),
            (None, GEAR_HEIGHT),
        ] {
            let mut prepared = synth_prepared(2);
            Arc::get_mut(&mut prepared).unwrap().parts.bounds =
                Some((Vec3::ZERO, Vec3::new(1.0, height, 1.0)));
            app.world_mut()
                .resource_mut::<ActorLoadInFlight>()
                .ready
                .push_back(PendingActorSpawn {
                    entity_id: 1,
                    key,
                    prepared,
                    images: Vec::new(),
                    meshes: None,
                });
            app.update();
            let mut actors = app.world_mut().query::<&FfxiRenderActor>();
            assert_eq!(actors.iter(app.world()).count(), 1);
            assert_eq!(
                app.world().get::<BakedActor>(wire).unwrap().actor_height,
                height
            );
        }
    }

    #[test]
    fn a_publication_of_another_npc_model_file_is_marked() {
        let npc = |file_id| ActorPrepKey::Npc {
            file_id,
            graph_size: 0,
            scale_percent: None,
            mipmaps: true,
            anisotropy: 1,
        };
        let (mut app, _wire) = arrival_app(false);
        app.world_mut()
            .resource_mut::<ActorLoadInFlight>()
            .ready
            .clear();
        for (file_id, changed) in [(1, false), (1, false), (2, true)] {
            app.world_mut()
                .resource_mut::<ActorLoadInFlight>()
                .ready
                .push_back(PendingActorSpawn {
                    entity_id: 1,
                    key: Some(npc(file_id)),
                    prepared: synth_prepared(2),
                    images: Vec::new(),
                    meshes: None,
                });
            app.update();
            let published: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<ActorLookPublished>>()
                .drain()
                .map(|look| look.npc_model_changed)
                .collect();
            assert_eq!(published, [changed], "model file {file_id}");
        }
    }

    #[test]
    fn publication_spawns_opaque_parts_and_announces_the_look() {
        let (mut app, wire) = arrival_app(false);
        app.update();
        let root = app.world().get::<FfxiRenderRoot>(wire).unwrap().0;
        let published: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<ActorLookPublished>>()
            .drain()
            .collect();
        assert_eq!(
            published,
            [ActorLookPublished {
                wire_entity: wire,
                actor_root: root,
                seat_change_only: false,
                npc_model_changed: false,
            }]
        );
        let actor = app.world().get::<FfxiRenderActor>(root).unwrap();
        assert_eq!(actor.instance_slots().len(), 2);
        let slots = actor.instance_slots().to_vec();
        let mut registry = app.world_mut().resource_mut::<FfxiSkinRegistry>();
        for slot in slots {
            let instance = registry.instance_mut(slot);
            assert_eq!(instance.opacity, 1.0);
            assert_eq!(instance.reveal, 1.0);
            assert_eq!(instance.composite_gain, 0.0);
        }
        let children = app.world().get::<Children>(root).unwrap();
        assert_eq!(children.len(), 2);
        let materials = app.world().resource::<Assets<FfxiSkinnedMaterial>>();
        for child in children {
            let handle = app
                .world()
                .get::<MeshMaterial3d<FfxiSkinnedMaterial>>(*child)
                .unwrap();
            assert!(matches!(
                materials.get(&handle.0).unwrap().alpha_mode(),
                AlphaMode::Mask(_)
            ));
        }
        assert!(app
            .world()
            .get::<kuluu_render_core::components::MorphIn>(wire)
            .is_none());
    }

    #[test]
    fn each_arrival_profile_starts_one_owner_in_the_publication_frame() {
        for enhanced in [false, true] {
            let (mut app, wire) = arrival_app(enhanced);
            app.init_resource::<Time>()
                .add_plugins(crate::actor_arrival::ActorArrivalPlugins);
            app.update();
            let root = app.world().get::<FfxiRenderRoot>(wire).unwrap().0;
            let morph = app
                .world()
                .get::<kuluu_render_core::components::MorphIn>(wire)
                .is_some();
            let fade = app
                .world()
                .get::<crate::actor_arrival::WholeActorFade>(wire)
                .is_some();
            assert_eq!((morph, fade), (enhanced, !enhanced));
            let slots = app
                .world()
                .get::<FfxiRenderActor>(root)
                .unwrap()
                .instance_slots()
                .to_vec();
            let mut registry = app.world_mut().resource_mut::<FfxiSkinRegistry>();
            for slot in slots {
                let instance = registry.instance_mut(slot);
                if enhanced {
                    assert_eq!((instance.reveal, instance.composite_gain), (0.0, 0.0));
                } else {
                    assert_eq!(
                        (instance.reveal, instance.composite_gain),
                        (1.0, crate::actor_arrival::composite_gain(8))
                    );
                }
            }
        }
    }

    #[test]
    fn pending_gpu_meshes_preserve_the_previous_complete_look() {
        let (mut app, wire) = arrival_app(false);
        let previous = app.world_mut().spawn_empty().id();
        app.world_mut()
            .entity_mut(wire)
            .insert(FfxiRenderRoot(previous));
        app.init_resource::<kuluu_render_gfx::gpu_assets::GpuAssetResidency>();
        app.update();
        assert_eq!(app.world().get::<FfxiRenderRoot>(wire).unwrap().0, previous);
        assert!(app.world().get_entity(previous).is_ok());
        let pending = &app.world().resource::<ActorLoadInFlight>().ready[0];
        assert_eq!(pending.meshes.as_ref().unwrap().len(), 2);
        let mut children = app.world_mut().query::<&FfxiActorMeshChild>();
        assert_eq!(children.iter(app.world()).count(), 0);
        app.world_mut()
            .resource_mut::<ActorLoadInFlight>()
            .cancel(1);
        app.update();
        assert_eq!(app.world().get::<FfxiRenderRoot>(wire).unwrap().0, previous);
        assert!(app.world().resource::<ActorLoadInFlight>().ready.is_empty());
    }

    #[test]
    fn recycled_wire_ids_cannot_publish_an_old_pending_look() {
        let (mut app, old_wire) = arrival_app(false);
        app.add_message::<LoadActorRequest>()
            .init_resource::<ActorDatRoot>()
            .add_systems(PreUpdate, kick_load_actor_tasks);
        app.world_mut()
            .resource_mut::<ActorLoadInFlight>()
            .owners
            .insert(1, old_wire);
        app.world_mut().despawn(old_wire);
        let new_wire = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(1, new_wire);
        app.update();
        assert!(app.world().get::<FfxiRenderRoot>(new_wire).is_none());
        assert!(app.world().resource::<ActorLoadInFlight>().ready.is_empty());
    }

    #[test]
    fn newest_initialized_look_cancels_earlier_cached_completion() {
        let (mut app, _) = arrival_app(false);
        app.add_message::<LoadActorRequest>()
            .init_resource::<ActorDatRoot>()
            .init_resource::<kuluu_render_gfx::gpu_assets::GpuAssetResidency>()
            .add_systems(PreUpdate, kick_load_actor_tasks);
        let settings = app
            .world()
            .resource::<kuluu_render_core::graphics_settings::GraphicsSettings>();
        let filtering = kuluu_render_gfx::graphics::enhanced::EnhancedGraphicsOwners::of(
            app.world().get_resource(),
        )
        .texture_filtering(settings);
        let quality = kuluu_render_gfx::zone_texture::TextureQuality {
            mipmaps: filtering.mipmaps(),
            anisotropy: filtering.anisotropy(),
        };
        for appearance_file_id in [52272, 52273] {
            let subject = ActorSubject::InitializedNpc {
                appearance_file_id,
                graph_size: 0,
                scale_percent: None,
            };
            app.world_mut()
                .resource_mut::<ActorLoadInFlight>()
                .cache
                .insert(
                    prep_key(&subject, quality),
                    synth_prepared(2),
                    Vec::new(),
                    0,
                );
            app.world_mut().write_message(LoadActorRequest {
                entity_id: 1,
                subject,
            });
        }
        app.update();
        let in_flight = app.world().resource::<ActorLoadInFlight>();
        assert_eq!(in_flight.ready.len(), 1);
        assert!(matches!(
            in_flight.ready[0].key,
            Some(ActorPrepKey::InitializedNpc {
                appearance_file_id: 52273,
                ..
            })
        ));
    }

    #[test]
    fn retired_actor_cannot_publish_without_a_dispatch_tick() {
        let (mut app, wire) = arrival_app(false);
        app.world_mut()
            .resource_mut::<ActorLoadInFlight>()
            .owners
            .insert(1, wire);
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .clear();
        app.update();
        let in_flight = app.world().resource::<ActorLoadInFlight>();
        assert!(in_flight.ready.is_empty());
        assert!(in_flight.owners.is_empty());
        assert!(app.world().get::<FfxiRenderRoot>(wire).is_none());
    }

    #[test]
    fn failed_preparation_keeps_the_existing_complete_look() {
        let (mut app, wire) = arrival_app(false);
        let old_root = app.world_mut().spawn_empty().id();
        app.world_mut()
            .entity_mut(wire)
            .insert(FfxiRenderRoot(old_root));
        let pool = AsyncComputeTaskPool::get_or_init(Default::default);
        let task = pool.spawn(async { Err("required model asset missing".to_string()) });
        {
            let mut pending = app.world_mut().resource_mut::<ActorLoadInFlight>();
            pending.ready.clear();
            pending.tasks.insert(1, task);
        }
        for _ in 0..600 {
            app.update();
            if app.world().resource::<ActorLoadInFlight>().tasks.is_empty() {
                assert_eq!(app.world().get::<FfxiRenderRoot>(wire).unwrap().0, old_root);
                assert!(app.world().get_entity(old_root).is_ok());
                assert!(app.world().resource::<ActorLoadInFlight>().ready.is_empty());
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("failed preparation did not complete");
    }

    fn synth_prepared(n_parts: usize) -> Arc<PreparedActor> {
        let skeleton = Skeleton {
            id: DatId::from_str("0000"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let loaded = LoadedActor {
            weapon_handles: Vec::new(),
            skeleton: Arc::new(skeleton),
            skel_meshes: Vec::new(),
            textures: Vec::new(),
            animations: Arc::new(Vec::new()),
            battle_clips: Arc::new(Vec::new()),
            routines: Arc::new(HashMap::new()),
            action_assets: Arc::new(kuluu_render_gfx::action_assets::ActionAssets::default()),
            rejected_clips: Vec::new(),
            rejected_routines: Vec::new(),
            model_dat: "test.DAT".to_string(),
            chocobo_race: None,
            mount_seats: None,
            cib: None,
            body_waist: None,
            fixed_light: None,
            outline: None,
            blur_chunk: false,
            engage_routines: EngageRoutines::default(),
            weapon_effects: Default::default(),
            ranged_info: None,
            swing_order: Default::default(),
            mount_dismount: None,
            server_search: ServerSearch::default(),
            weapon_mesh_slots: Default::default(),
            plate_reference: ffxi_dat::scheduler::DEFAULT_PLATE_REFERENCE,
            collision_spheres: Vec::new(),
        };
        let skel_built = (0..n_parts)
            .map(|_| BuiltGroup {
                mesh: Mesh::new(
                    PrimitiveTopology::TriangleList,
                    RenderAssetUsages::default(),
                ),
                texture_name: String::new(),
                tint: Vec4::ONE,
                texture_alpha_test: true,
                reflection: BlockReflection::default(),
                light_multiplier: 1.0,
                joint_aabbs: Vec::new().into(),
                model_slot: None,
                cloth: None,
            })
            .collect();
        Arc::new(PreparedActor {
            loaded,
            parts: PreparedParts {
                texture_names: Vec::new(),
                evev_texture: None,
                skel_built,
                bind_joints: FfxiJointMatrices::default(),
                bounds: None,
            },
            scale: 1.0,
        })
    }

    fn npc_key(file_id: u32) -> ActorPrepKey {
        ActorPrepKey::Npc {
            file_id,
            graph_size: 0,
            scale_percent: None,
            mipmaps: false,
            anisotropy: 1,
        }
    }

    fn upload(width: u32, count: usize) -> ActorUpload {
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
        ActorUpload {
            entity_id: 1,
            key: Some(npc_key(1)),
            prepared: synth_prepared(0),
            pending: (0..count)
                .map(|_| {
                    Image::new_uninit(
                        Extent3d {
                            width,
                            height: width,
                            depth_or_array_layers: 1,
                        },
                        TextureDimension::D2,
                        TextureFormat::Rgba8UnormSrgb,
                        RenderAssetUsages::RENDER_WORLD,
                    )
                })
                .collect(),
            handles: Vec::new(),
            bytes: 0,
        }
    }

    #[test]
    fn texture_budget_spans_looks_and_oversized_images_make_progress() {
        let mut images = Assets::default();
        let mut used = 0;
        let mut first = upload(1024, 3);
        assert!(!upload_actor_images(&mut first, &mut images, &mut used));
        assert_eq!(used, ACTOR_UPLOAD_BYTES_PER_FRAME);
        assert_eq!(first.handles.len(), 2);
        used = 0;
        assert!(upload_actor_images(&mut first, &mut images, &mut used));
        let mut oversized = upload(2048, 2);
        assert!(!upload_actor_images(&mut oversized, &mut images, &mut used));
        assert!(oversized.handles.is_empty());
        used = 0;
        assert!(!upload_actor_images(&mut oversized, &mut images, &mut used));
        assert_eq!(oversized.handles.len(), 1);
        assert!(used > ACTOR_UPLOAD_BYTES_PER_FRAME);
        used = 0;
        assert!(upload_actor_images(&mut oversized, &mut images, &mut used));
    }

    #[test]
    fn cache_evicts_by_texture_bytes_and_promotes_recent_looks() {
        let mut cache = ActorPrepCache::default();
        let half = ACTOR_PREP_CACHE_BYTES / 2;
        for id in [1, 2] {
            cache.insert(npc_key(id), synth_prepared(0), Vec::new(), half);
        }
        cache.get_and_promote(&npc_key(1)).unwrap();
        cache.insert(npc_key(3), synth_prepared(0), Vec::new(), half);
        assert!(cache.map.contains_key(&npc_key(1)));
        assert!(!cache.map.contains_key(&npc_key(2)));
        assert_eq!(cache.map.len(), 2);
        cache.insert(
            npc_key(4),
            synth_prepared(0),
            Vec::new(),
            ACTOR_PREP_CACHE_BYTES + 1,
        );
        assert!(cache.map.is_empty());
    }

    #[test]
    fn cancelling_a_look_drops_every_pending_stage() {
        let mut in_flight = ActorLoadInFlight::default();
        in_flight.queued.push_back(LoadActorRequest {
            entity_id: 1,
            subject: ActorSubject::Npc {
                file_id: 1,
                graph_size: 0,
                scale_percent: None,
            },
        });
        in_flight.keys.insert(1, npc_key(1));
        in_flight.uploads.push_back(upload(1, 1));
        in_flight.ready.push_back(PendingActorSpawn {
            entity_id: 1,
            key: Some(npc_key(1)),
            prepared: synth_prepared(0),
            images: Vec::new(),
            meshes: Some(Vec::new()),
        });
        in_flight.cancel(1);
        assert!(
            in_flight.queued.is_empty()
                && in_flight.keys.is_empty()
                && in_flight.uploads.is_empty()
                && in_flight.ready.is_empty()
        );
    }

    #[test]
    fn cached_look_reuses_the_same_mesh_handles() {
        let mut meshes = Assets::<Mesh>::default();
        let mut cache = ActorPrepCache::default();
        let key = npc_key(1);
        cache.insert(key.clone(), synth_prepared(2), Vec::new(), 0);

        let first = cache.mesh_handles(&key, &mut meshes).expect("cached entry");
        let second = cache.mesh_handles(&key, &mut meshes).expect("cached entry");
        assert_eq!(first, second, "same look must reuse the same Mesh assets");
        assert_eq!(first.len(), 2);
        assert_eq!(
            meshes.iter().count(),
            2,
            "a re-spawn must not add new Mesh assets"
        );

        assert!(
            cache.mesh_handles(&npc_key(2), &mut meshes).is_none(),
            "an uncached look builds fresh handles at the call site"
        );
    }
}

#[cfg(test)]
mod pose_resolution_tests {

    use super::*;
    use ffxi_actor::actor_state::ActorAnimInputs;

    fn axis_disp(a: &Mat4, b: &Mat4) -> f32 {
        let one = |ua: Vec3, ub: Vec3| ua.dot(ub).clamp(-1.0, 1.0).acos().to_degrees();
        (one(a.x_axis.truncate(), b.x_axis.truncate())
            + one(a.y_axis.truncate(), b.y_axis.truncate())
            + one(a.z_axis.truncate(), b.z_axis.truncate()))
            / 3.0
    }

    #[test]
    fn axis_disp_pairs_each_axis_with_its_own() {
        const IDENTITY_TOLERANCE_DEG: f32 = 1e-6;
        const QUARTER_TURN_TOLERANCE_DEG: f32 = 1e-3;
        let identity = axis_disp(&Mat4::IDENTITY, &Mat4::IDENTITY);
        assert!(
            identity <= IDENTITY_TOLERANCE_DEG,
            "identity measured {identity} deg"
        );
        let quarter_turn_about_x = Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let two_axes_at_right_angles = std::f32::consts::FRAC_PI_2.to_degrees() * 2.0 / 3.0;
        let measured = axis_disp(&Mat4::IDENTITY, &quarter_turn_about_x);
        assert!(
            (measured - two_axes_at_right_angles).abs() < QUARTER_TURN_TOLERANCE_DEG,
            "expected {two_axes_at_right_angles} deg, measured {measured}"
        );
    }

    fn resolved_clip_ids(actor: &LoadedActor, inputs: &ActorAnimInputs) -> Vec<String> {
        let animations = actor.all_animations();
        let battle = actor.all_battle_clips();

        let overlay: &[SkeletonAnimation] = if inputs.engage_state.is_battle_idle() {
            &battle
        } else {
            &[]
        };
        let selected_id = match actor_state::rest_animation_id(inputs.rest) {
            Some(rest_id) => rest_id,
            None => actor_state::selected_animation(inputs, inputs.travel()).id,
        };
        // The live path's layered resolution: the requested id first, then the idle family
        // (ffxi-actor/src/actor_state.rs idle_animation_id).
        let resolved = pose_clip_matches(&animations, overlay.iter(), selected_id);
        let clips = if resolved.is_empty() {
            pose_clip_matches(&animations, overlay.iter(), DatId::from_str("idl?"))
        } else {
            resolved
        };
        let mut ids: Vec<String> = clips.iter().map(|a| a.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        ids
    }

    #[test]
    fn loaded_admission_uses_all_parts_without_render_geometry() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut loaded = load_npc(&root, 1572).expect("load bee candidate model");
        assert_eq!(loaded.motion_admission().unwrap().allowed(), vec![true; 30]);
        for part in &mut loaded.skel_meshes {
            part.meshes.clear();
        }
        loaded.animations = Arc::new(Vec::new());
        assert_eq!(loaded.motion_admission().unwrap().allowed(), vec![true; 30]);
        loaded.skel_meshes[0].motion_membership = None;
        assert!(matches!(
            loaded.motion_admission(),
            Err(MotionAdmissionError::UnsupportedResource { resource: 0, .. })
        ));
    }

    /// The Hume male katana block lists `ati5` before `ati4`, so an actor with no previous swing
    /// swings `ati5` first.
    #[test]
    fn a_weapon_block_that_lists_ati5_first_swings_ati5_first() {
        use crate::melee_swing::{swing_routine_for, Swing, SwingModel};
        const HUME_M_KATANA_BLOCK: u32 = 40822;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dir = ResourceDir::from_bytes(read_dat(&root, HUME_M_KATANA_BLOCK).expect("block"));
        let order = swing_dat_order([&dir]);
        assert_eq!(&*order, &[DatId(*b"ati5"), DatId(*b"ati4")]);
        for seed in 0..8 {
            let pick = swing_routine_for(
                Swing {
                    animation: ffxi_proto::melee::AttackAnimation::RightAttack,
                    travel: ffxi_actor::actor_state::Direction::None,
                    sector: 0,
                    seed,
                    last_swing: None,
                },
                SwingModel {
                    routines: None,
                    dat_order: &order,
                },
                &|name| order.contains(&DatId(name)),
            );
            assert_eq!(pick.routine, *b"ati5");
        }
    }

    fn load_hume_m() -> Option<LoadedActor> {
        let root = ffxi_dat::archive::open_test_install()?;

        Some(load_pc(&root, 1, false, &[], None, None, None).expect("load Hume M"))
    }

    #[test]
    fn a_pc_plays_its_face_dat_voice_generator_through_a_sound_def() {
        let Some(loaded) = load_hume_m() else { return };
        let assets = &loaded.action_assets;
        let def = assets
            .sound_defs
            .get(b"vsng")
            .expect("the face DAT's vsng generator has a sound def");
        assert_eq!(
            assets.seps.get(&def.sep_id).map(|sep| sep.se_id),
            Some(21005)
        );
    }

    const MITHRA: u8 = 7;

    fn load_mithra() -> Option<LoadedActor> {
        let root = ffxi_dat::archive::open_test_install()?;

        Some(load_pc(&root, MITHRA, false, &[], None, None, None).expect("load Mithra"))
    }

    const HUME_M: u8 = 1;
    /// The main-hand slot's model id for the dagger whose mesh binds every vertex to joint 10.
    const DAGGER_MODEL: u16 = 2;
    /// The Info standard-joint byte measured on that model (`ffxi_dat::cib::Cib::standard_joint`).
    const DAGGER_HANDLE_REFERENCE: usize = 0x74;

    /// Hume M with the dagger equipped, plus the single skeleton joint that dagger's own mesh binds
    /// every vertex to (read out of the model DAT, not assumed).
    fn load_hume_m_with_dagger() -> Option<(LoadedActor, usize)> {
        let root = ffxi_dat::archive::open_test_install()?;
        let dll = main_dll_for_root(root.root())?;
        let dagger = crate::look_resolver::equipment_dat_id(&dll, 6, DAGGER_MODEL, HUME_M)?;
        let mut bound: Vec<usize> = ResourceDir::from_bytes(read_dat(&root, dagger)?)
            .collect_skel_meshes()
            .iter()
            .flat_map(|m| m.meshes.iter())
            .flat_map(|b| b.vertices.iter().map(|v| v.joint_index0 as usize))
            .collect();
        bound.sort_unstable();
        bound.dedup();
        let [anchor] = bound.as_slice() else {
            return None;
        };
        let loaded = load_pc(&root, HUME_M, false, &[dagger], None, Some(dagger), None).ok()?;
        Some((loaded, *anchor))
    }

    /// Step the engage machine to Engaged and hold it there (`in 0`'s own length plus slack).
    fn advance_engaged(actor: &mut FfxiRenderActor, frames: usize) {
        actor.inputs = inputs_for_pose(PoseState::Idle, true);
        for _ in 0..frames {
            advance_engage(
                &mut actor.engage,
                true,
                actor.engage_routines,
                &actor.routines,
                &actor.battle_clips,
                &actor.animations,
                1.0,
            );
            advance_actor_pose_standalone(actor, 1.0, None);
        }
    }

    /// A held weapon's handle joint re-parents onto the hand (identified binary, see
    /// [`weapon_handle_overrides`]), and its own authored transform is dropped. Pins which joint the law moves
    /// for a dagger - from the model's
    /// Info byte through this skeleton's reference table - and that it lands exactly on the hand frame.
    #[test]
    fn an_engaged_pc_holds_its_weapon_on_the_hand_not_on_its_own_chain() {
        let Some((loaded, anchor)) = load_hume_m_with_dagger() else {
            return;
        };
        let handle = loaded
            .skeleton
            .reference_at(DAGGER_HANDLE_REFERENCE)
            .expect("dagger handle reference")
            .index;
        let hand = loaded
            .skeleton
            .reference_at(ffxi_dat::skel::standard_position::RIGHT_HAND)
            .expect("right hand reference")
            .index;
        assert_ne!(anchor, handle);
        assert_eq!(loaded.skeleton.joints[anchor].parent, Some(handle));

        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        assert_eq!(
            actor.weapon_handles,
            vec![WeaponHandle {
                hand: WeaponHand::Main,
                handle,
                bone: hand,
            }]
        );

        for _ in 0..4 {
            actor.inputs = inputs_for_pose(PoseState::Idle, false);
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        let free = actor.world_pose();
        assert!(
            (free[handle].w_axis.truncate() - free[hand].w_axis.truncate()).length() > 0.5,
            "unengaged the handle joint rides its own chain; if it already sits on the hand the \n\
             engaged assertion below proves nothing"
        );

        advance_engaged(&mut actor, 45);
        assert!(matches!(actor.engage, EngageMachine::Engaged));
        let posed = actor.world_pose();
        let off = (posed[handle].w_axis.truncate() - posed[hand].w_axis.truncate()).length();
        assert!(
            off < 1e-5,
            "engaged: handle {handle} is {off:.5} from hand {hand}"
        );
        let axes = [
            (posed[handle].x_axis.dot(posed[hand].x_axis), "x"),
            (posed[handle].y_axis.dot(posed[hand].y_axis), "y"),
            (posed[handle].z_axis.dot(posed[hand].z_axis), "z"),
        ];
        for (dot, name) in axes {
            assert!(
                dot > 0.9999,
                "engaged: handle {handle} {name}-axis is {dot:.4} off hand {hand}"
            );
        }
    }

    /// The weapon must stay put while the strafe clips change hands underneath it. Their authored keys are
    /// 150-178 degrees apart on the handle joints, so any mesh still riding that chain sweeps across the
    /// body the frame a strafe direction flips (research/xim poc/ActorManager.kt needsInBetweenFrame).
    #[test]
    fn a_held_weapon_never_leaves_the_hand_across_a_strafe_direction_change() {
        let Some((loaded, anchor)) = load_hume_m_with_dagger() else {
            return;
        };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        let WeaponHandle {
            handle, bone: hand, ..
        } = actor.weapon_handles[0];
        advance_engaged(&mut actor, 45);

        let mut settled_gap: Option<f32> = None;
        let mut phase = PoseState::StrafeLeft;
        for frame in 0..60 {
            if frame % 15 == 0 {
                phase = if matches!(phase, PoseState::StrafeLeft) {
                    PoseState::StrafeRight
                } else {
                    PoseState::StrafeLeft
                };
            }
            actor.inputs = inputs_for_pose(phase, true);
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            let posed = actor.world_pose();
            let handle_off =
                (posed[handle].w_axis.truncate() - posed[hand].w_axis.truncate()).length();
            assert!(
                handle_off < 1e-5,
                "frame {frame}: handle {handle} drifted {:.5} off hand {hand}",
                handle_off
            );
            let gap = (posed[anchor].w_axis.truncate() - posed[hand].w_axis.truncate()).length();
            match settled_gap {
                Some(want) => assert!(
                    (gap - want).abs() < 1e-4,
                    "frame {frame}: mesh anchor {anchor} is {gap:.5} from the hand, was {want:.5}"
                ),
                None if frame >= 8 => settled_gap = Some(gap),
                _ => {}
            }
        }
        assert!(settled_gap.is_some(), "the script never settled a strafe");
    }

    /// Why the re-parent has to discard the handle joint's own keys: measured separations between the
    /// battle stance and each strafe clip on Hume M's handle joints.
    #[test]
    fn the_strafe_clips_put_the_weapon_handle_joints_half_a_turn_from_the_stance() {
        let Some(loaded) = load_hume_m() else { return };
        let battle = loaded.all_battle_clips();
        let clips = loaded
            .animations
            .iter()
            .chain(battle.iter())
            .collect::<Vec<_>>();
        let keys_of = |id: &str| {
            clips
                .iter()
                .find(|c| c.id.as_str() == id)
                .map(|c| c.key_frame_sets.clone())
        };
        let stance = keys_of("btl1").expect("battle stance clip");
        for strafe in ["mvl1", "mvr1"] {
            let strafe_keys = keys_of(strafe).expect("strafe clip");
            for handle in [loaded
                .skeleton
                .reference_at(DAGGER_HANDLE_REFERENCE)
                .expect("dagger handle")
                .index as u32]
            {
                let (a, b) = (
                    stance.get(&handle).map(|f| &f[0]),
                    strafe_keys.get(&handle).map(|f| &f[0]),
                );
                let (Some(a), Some(b)) = (a, b) else { continue };
                let dot = (a.rotation[0] * b.rotation[0]
                    + a.rotation[1] * b.rotation[1]
                    + a.rotation[2] * b.rotation[2]
                    + a.rotation[3] * b.rotation[3])
                    .abs()
                    .clamp(0.0, 1.0);
                let sep = 2.0 * dot.acos() * (180.0 / std::f32::consts::PI);
                assert!(
                    sep > 150.0,
                    "{strafe} puts handle joint {handle} only {sep:.1} deg from the battle stance"
                );
            }
        }
    }

    /// Shipped locomotion clips split the skeleton between their own slot digits: `xxx0` writes the
    /// lower-body set, its `xxx1` sibling the rest, and no bone appears in both — so per-bone layer
    /// ownership keeps legs and arms apart without any authored mask to configure.
    #[test]
    fn shipped_locomotion_clips_partition_their_keyed_joints_by_slot_digit() {
        let Some(loaded) = load_hume_m() else { return };
        let base = &loaded.animations[..];
        for family in ["idl", "wlk", "run"] {
            let lower = keyed_joints(base, &format!("{family}0"));
            let upper = keyed_joints(base, &format!("{family}1"));
            assert!(
                lower.len() >= 10 && upper.len() >= 40,
                "{family}: lower={lower:?} upper={upper:?}"
            );
            let shared: Vec<usize> = lower
                .iter()
                .copied()
                .filter(|j| upper.contains(j))
                .collect();
            assert!(shared.is_empty(), "{family} digits both write {shared:?}");
        }
    }

    /// A weapon-draw or sheathe clip carries its own copy of the standing lower body, so switching to it
    /// does not leave those bones on whatever locomotion layer was sampled last.
    /// Role-zero idle records remain available even when their quaternion channels carry markers.
    #[test]
    fn draw_and_sheathe_author_their_own_lower_body() {
        let Some(loaded) = load_hume_m() else { return };
        let battle = loaded.all_battle_clips();
        let standing = keyed_joints(&battle[..], "btl0");
        assert!(standing.len() >= 10, "{standing:?}");
        for id in ["ind0", "otd0"] {
            assert_eq!(keyed_joints(&battle[..], id), standing, "{id} vs btl0");
        }
        let idle = keyed_joints(&loaded.animations[..], "idl0");
        assert!(idle.iter().all(|j| standing.contains(j)), "{idle:?}");
        assert!(!idle.is_empty(), "idle retains its role-zero records");
    }

    fn keyed_joints(clips: &[SkeletonAnimation], id: &str) -> Vec<usize> {
        let mut keys: Vec<usize> = clips
            .iter()
            .filter(|c| c.id.as_str() == id)
            .flat_map(|c| {
                ffxi_actor::channel_sampling::admitted_joints(
                    c,
                    c.id.final_digit().unwrap_or(0) as usize,
                )
                .map(|joint| joint as usize)
            })
            .collect();
        keys.sort();
        keys.dedup();
        keys
    }

    #[test]
    fn live_idle_keeps_animating_with_nonselector_flags() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::ComputeTaskPool::get_or_init(Default::default);
        let mut results = Vec::new();
        // vendor/server/data/zones/valkurm_dunes/mobs.yaml Damselfly
        // render.animation_sub 8, east_ronfaure/mobs.yaml Wild_Sheep 16,
        // Forest_Hare carries no animation_sub key (0).
        for (name, file_id, animationsub) in [
            ("Damselfly", 1748, 8),
            ("Sheep", 1640, 16),
            ("Hare", 1568, 0),
            ("Damselfly without a dedicated sp1 clip", 1748, 1),
        ] {
            let loaded = load_npc(&root, file_id).expect("installed retail NPC DAT");
            if animationsub == 1 {
                // sub=1 names the ini1 routine (ffxi-actor/src/actor_state.rs special_routine);
                // on burrowing models its dig motion clip is sp1?, and this model ships no such
                // clip, so the override falls through to idle.
                let dig = DatId::from_str("sp1?");
                assert!(!loaded
                    .all_animations()
                    .iter()
                    .any(|clip| clip.id.parameterized_match(&dig)));
            }
            let idle_duration = loaded
                .all_animations()
                .iter()
                .filter(|clip| clip.id.parameterized_match(&DatId::from_str("idl?")))
                .map(SkeletonAnimation::length_in_frames)
                .fold(0.0f32, f32::max);
            assert!(idle_duration > 0.0, "{name} must have idle clips");
            let mut app = App::new();
            app.init_resource::<Time>()
                .init_resource::<kuluu_render_core::snapshot::SceneState>()
                .init_resource::<combat_stance::EntityMotion>()
                .init_resource::<combat_stance::RestStance>()
                .init_resource::<combat_stance::WalkMode>()
                .init_resource::<combat_stance::SelfMoveIntent>()
                .init_resource::<FfxiSkinRegistry>()
                .init_resource::<crate::scene::Target>()
                .init_resource::<crate::scene::TrackedEntities>()
                .add_systems(Update, tick_live_ffxi_actors);
            let skin = app
                .world_mut()
                .resource_mut::<FfxiSkinRegistry>()
                .alloc_skin();
            let actor_entity = app
                .world_mut()
                .spawn((
                    make_render_actor(&loaded, skin, Vec::new(), 1, 0.0, 1.0),
                    GlobalTransform::default(),
                    Visibility::Inherited,
                ))
                .id();
            let snapshot = &mut app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot;
            snapshot.zone_id = Some(103);
            snapshot.entities.push(kuluu_snapshot::Entity {
                id: 1,
                act_index: 1,
                kind: kuluu_snapshot::EntityKind::Mob,
                name: Some(name.into()),
                pos: kuluu_snapshot::Vec3 {
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                },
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
                animationsub: animationsub | 4,
                mount: None,
                status: 1,
                char_flags: Default::default(),
                monstrosity: false,
                monster_name: None,
                costume: None,
                name_vis: None,
            });
            let tick = |app: &mut App| {
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(std::time::Duration::from_secs_f32(1.0 / FRAME_RATE));
                app.update();
            };
            tick(&mut app);
            app.world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .entities[0]
                .animationsub = animationsub;
            for _ in 0..(idle_duration.ceil() as usize * 2 + 1) {
                tick(&mut app);
            }
            let pose = app
                .world()
                .get::<FfxiRenderActor>(actor_entity)
                .unwrap()
                .world_pose()
                .to_vec();
            let mut moved = false;
            for _ in 0..(idle_duration.ceil() as usize + 1) {
                tick(&mut app);
                let actor = app.world().get::<FfxiRenderActor>(actor_entity).unwrap();
                moved |= pose
                    .iter()
                    .zip(actor.world_pose())
                    .any(|(a, b)| !a.abs_diff_eq(*b, 1e-5));
            }
            let actor = app.world().get::<FfxiRenderActor>(actor_entity).unwrap();
            // sub=1 keeps the ini1 override active (the model ships no clip for it); every other
            // sub here settles to plain locomotion. The wire slot is what holds a special pose
            // between packets (ffxi-actor/src/actor_state.rs SpecialPose slot_held); the load
            // routine's lock alone lapses on its own, so a non-selector sub must leave the slot
            // clear for the model to keep idle-animating.
            let healthy = moved && (animationsub == 1 || !actor.inputs.special.slot_held);
            results.push((
                healthy,
                format!(
                    "{name}: moved={moved}, special={:?}, selected={:?}, resolved={:?}, frame={}",
                    actor.inputs.special, actor.current_clip, actor.last_clip, actor.last_frame
                ),
            ));
        }
        assert!(
            results.iter().all(|(moved, _)| *moved),
            "{}",
            results
                .iter()
                .map(|(_, detail)| detail.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    #[test]
    fn worm_dig_keeps_its_dedicated_one_shot() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        // Installed ROM/5/64.DAT, the tunnel worm reference (look_resolver.rs npc_dat_id).
        let loaded =
            load_npc(&root, crate::look_resolver::npc_dat_id(0x01a8)).expect("installed worm DAT");
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        // sub=1 names the ini1 routine (ffxi-actor/src/actor_state.rs special_routine); its
        // first Motion stage is the dig clip (the clip comes from the routine record, not a
        // hard-coded mapping). The wire slot is what holds the pose here: the standalone path
        // has no schedulers, so no lock is in effect and only the slot keeps the override
        // selected.
        let dig = routine_motion_clip(
            &actor.routines,
            &actor.rejected_routines,
            DatId::from_name(b"ini1"),
        )
        .expect("worm ini1 routine carries a motion stage");
        assert!(
            dig.parameterized_match(&DatId::from_str("sp1?")),
            "worm dig clip is sp1?"
        );
        let duration = actor
            .animations
            .iter()
            .filter(|clip| clip.id.parameterized_match(&dig))
            .map(SkeletonAnimation::length_in_frames)
            .fold(0.0f32, f32::max);
        assert!(duration > 0.0, "worm has dedicated dig clips");
        actor.inputs.special.active_routine = Some(*b"ini1");
        actor.inputs.special.slot_held = true;
        for _ in 0..(duration.ceil() as usize * 2 + 1) {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert!(actor
            .last_clip
            .is_some_and(|id| id.parameterized_match(&dig)));
        let buried_pose = actor.world_pose().to_vec();
        // The one-shot holds its end frame (ffxi-actor/src/animation.rs
        // SkeletonAnimationCoordinator): no further advance moves the pose.
        advance_actor_pose_standalone(&mut actor, duration, None);
        assert_eq!(actor.world_pose(), buried_pose);
    }

    #[test]
    fn nameplate_locators_match_installed_retail_dat_measurements() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        // Nameplate offsets are the ABOVE_HEAD skeleton reference (index 2,
        // ffxi-dat/src/skel.rs standard_position), measured from the installed DATs
        // (identical on horizonxi-2023 and retail-2026-09).
        let models = [
            (
                "Tarutaru",
                load_pc(&root, 5, false, &[], None, None, None).unwrap(),
                1.3,
            ),
            (
                "Galka",
                load_pc(&root, 8, false, &[], None, None, None).unwrap(),
                2.6,
            ),
            ("Damselfly", load_npc(&root, 1748).unwrap(), 3.5),
        ];
        for (name, loaded, expected_y) in models {
            let locator = crate::scene::NameplateLocator::from_skeleton(&loaded.skeleton, 1.0);
            let expected = Vec3::Y * expected_y;
            assert!(
                (locator.offset.unwrap() - expected).length() < 1e-5,
                "{name}"
            );
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            for frame in [0.0, 8.0, 16.0] {
                advance_actor_pose_standalone(&mut actor, frame, None);
                let current =
                    crate::scene::NameplateLocator::from_skeleton(&actor.skeleton, actor.scale);
                assert_eq!(current.offset, locator.offset, "{name} at {frame}");
            }
        }
    }

    /// Zone 261 event 36: the event moves 17846780 and 17846785 at 4.0 yalms per second in the
    /// Flying model 2702 and the Sliding model 277, on the server's base speed byte of 50. The
    /// reference plays run0 at rate 1.0, whatever the current speed byte says
    /// (docs/event36-walk-gait-and-408s-camera-implement-084c-w218-20261224.json).
    #[test]
    fn an_event_moved_actor_of_any_movement_type_runs_at_its_ground_speed() {
        bevy::tasks::ComputeTaskPool::get_or_init(Default::default);
        for movement_type in [
            MovementType::Walking,
            MovementType::Flying,
            MovementType::Sliding,
        ] {
            let mut app = App::new();
            app.init_resource::<Time>()
                .init_resource::<kuluu_render_core::snapshot::SceneState>()
                .init_resource::<combat_stance::EntityMotion>()
                .init_resource::<combat_stance::RestStance>()
                .init_resource::<combat_stance::WalkMode>()
                .init_resource::<combat_stance::SelfMoveIntent>()
                .init_resource::<crate::cutscene_actor_state::CutsceneActorState>()
                .init_resource::<FfxiSkinRegistry>()
                .init_resource::<crate::scene::Target>()
                .init_resource::<crate::scene::TrackedEntities>()
                .add_systems(Update, tick_live_ffxi_actors);
            app.world_mut()
                .resource_mut::<FfxiSkinRegistry>()
                .alloc_skin();
            app.world_mut()
                .resource_mut::<crate::cutscene_actor_state::CutsceneActorState>()
                .touch(1);
            app.world_mut()
                .resource_mut::<combat_stance::EntityMotion>()
                .by_id
                .insert(
                    1,
                    combat_stance::MotionSample {
                        speed: 4.0,
                        moving: true,
                        ..Default::default()
                    },
                );
            let snapshot = &mut app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot;
            snapshot.zone_id = Some(261);
            snapshot.entities.push(kuluu_snapshot::Entity {
                id: 1,
                act_index: 1,
                kind: kuluu_snapshot::EntityKind::Npc,
                name: None,
                pos: Default::default(),
                heading: 0,
                hp_pct: Some(100),
                bt_target_id: 0,
                face_target: 0,
                position_update: None,
                claim_id: 0,
                speed: 40,
                speed_base: 50,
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
            });
            let mut stub = render_actor_stub(1);
            stub.movement_type = movement_type;
            let actor = app
                .world_mut()
                .spawn((stub, GlobalTransform::default(), Visibility::Inherited))
                .id();
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 30.0));
            app.update();
            let inputs = &app.world().get::<FfxiRenderActor>(actor).unwrap().inputs;
            assert!(inputs.moving, "{movement_type}");
            assert!(!inputs.walking, "{movement_type}");
            assert!((inputs.playback_rate - 1.0).abs() < 1e-4, "{movement_type}");
        }
    }

    #[test]
    fn mhaura_sign_nameplate_anchors_at_the_galka_head_joint() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        // The look-to-model path the live spawn takes for the sign NPC (modelid 1315).
        let (_, subject) = crate::look_resolver::resolve_npc_appearance(
            kuluu_snapshot::EntityLook::Standard { modelid: 1315 },
            0,
            None,
        )
        .expect("sign look resolves");
        let ActorSubject::Npc { file_id, .. } = subject else {
            panic!("sign resolves to a standalone NPC subject");
        };
        let loaded = load_npc(&root, file_id).unwrap();
        assert_eq!(loaded.skeleton.id.as_str(), "kan-");
        let locator = crate::scene::NameplateLocator::from_skeleton(&loaded.skeleton, 1.0);
        assert_eq!(
            locator.anchor_joint,
            Some(41),
            "the joint rule missed the sign"
        );
        // The live path: the wire entity's locator follows the posed render actor.
        let mut app = App::new();
        app.add_systems(Update, track_joint_nameplate_offsets);
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        advance_actor_pose_standalone(&mut actor, 0.0, None);
        let root = app.world_mut().spawn(actor).id();
        let wire = app.world_mut().spawn((locator, FfxiRenderRoot(root))).id();
        app.update();
        let locator = *app
            .world()
            .get::<crate::scene::NameplateLocator>(wire)
            .unwrap();
        // The Galka head top is about 2.1 up and stands about 1.4 off the board axis; the
        // label rides 0.5 above it. The above-head reference (2.6, on the axis) and joint 28
        // (1.07 up) are both wrong.
        let offset = locator.offset.unwrap();
        assert!((2.6..2.8).contains(&offset.y), "{offset:?}");
        assert!(offset.z > 1.0, "{offset:?}");
        // The anchor turns with the heading: a quarter turn moves the Galka to the side.
        let model = Transform {
            translation: Vec3::new(10.0, 5.0, 20.0),
            rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            scale: Vec3::ONE,
        };
        let local =
            kuluu_render_core::nameplate_locator::nameplate_anchor(&model, Some(&locator), false)
                .unwrap()
                - model.translation;
        assert!(local.x.abs() > 1.0 && local.z.abs() < 0.5, "{local:?}");
    }

    #[test]
    fn bind_pose_bounds_are_feet_origin_and_race_specific() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut heights: std::collections::HashMap<u8, f32> = std::collections::HashMap::new();
        for race in 1..=8u8 {
            let Ok(actor) = load_pc(&root, race, false, &[], None, None, None) else {
                continue;
            };
            let Some((lo, hi)) = actor.bind_pose_bounds(0.0, 1.0) else {
                panic!("race {race}: no bind-pose bounds");
            };
            assert!(
                lo.y.abs() < 0.05,
                "race {race} feet not at the origin: min.y={:.3}",
                lo.y
            );
            let h = hi.y - lo.y;
            assert!(
                h.is_finite() && h > 0.5,
                "race {race}: implausible height {h}"
            );
            heights.insert(race, h);
        }
        // Hume M (1) vs Elvaan M (3): the bead's own anchor — Elvaan bakes to
        // ~2.08 (vendor/server CharRace order, charentity.h).
        let hume = *heights.get(&1).expect("Hume M loaded");
        let elvaan = *heights.get(&3).expect("Elvaan M loaded");
        assert!(
            (1.5..2.1).contains(&hume),
            "Hume M height {hume} drifted out of band"
        );
        assert!(
            (1.9..2.4).contains(&elvaan),
            "Elvaan M height {elvaan} drifted out of the ~2.08 band"
        );
        let hs = heights.values().copied();
        let (lo_h, hi_h) = (
            hs.clone().fold(f32::INFINITY, f32::min),
            hs.fold(f32::NEG_INFINITY, f32::max),
        );
        assert!(
            hi_h - lo_h > 0.5,
            "races collapsed to one height: {heights:?}"
        );
    }

    /// Skinned Y extent of one posed actor, the same skinning as
    /// `bind_pose_bounds`.
    fn skinned_y_range(loaded: &LoadedActor, pose: &[Mat4]) -> (f32, f32) {
        let basis = ffxi_to_bevy_basis();
        let joint_count = loaded.skeleton.joints.len();
        let hidden = HiddenParts::of(&loaded.skel_meshes);
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for skel_mesh in &loaded.skel_meshes {
            for buffer in &skel_mesh.meshes {
                if hidden.hides(buffer) {
                    continue;
                }
                for v in &buffer.vertices {
                    let w = v.joint0_weight;
                    let j0 = clamp_joint(v.joint_index0, joint_count) as usize;
                    let j1 = clamp_joint(v.joint_index1, joint_count) as usize;
                    let m0 = pose.get(j0).copied().unwrap_or(Mat4::IDENTITY);
                    let m1 = pose.get(j1).copied().unwrap_or(Mat4::IDENTITY);
                    let p = m0 * Vec4::new(v.p0[0], v.p0[1], v.p0[2], w)
                        + m1 * Vec4::new(v.p1[0], v.p1[1], v.p1[2], 1.0 - w);
                    let wp = basis * p.truncate();
                    lo = lo.min(wp.y);
                    hi = hi.max(wp.y);
                }
            }
        }
        (lo, hi)
    }

    #[test]
    fn npc_bind_pose_does_not_describe_the_drawn_extent() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = load_npc(&root, 1556).expect("load NPC model 1556");
        let Some((bind_lo, bind_hi)) = loaded.bind_pose_bounds(0.0, 1.0) else {
            panic!("NPC model 1556: no bind-pose bounds");
        };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        // The idle hover bobs between two heights; the lowest drawn point across sampled
        // frames is what a static anchor must clear (BakedActor, scene.rs).
        let mut drawn_lo = f32::INFINITY;
        for frame in [0.0f32, 8.0, 16.0] {
            advance_actor_pose_standalone(&mut actor, frame, None);
            let (lo, _) = skinned_y_range(&loaded, actor.world_pose());
            drawn_lo = drawn_lo.min(lo);
        }
        assert!(
            drawn_lo > bind_hi.y + 0.5,
            "NPC model 1556 idle no longer lifts off its rest pose: drawn lo {drawn_lo:.3} vs bind [{bind_lo:.3}, {bind_hi:.3}]"
        );
    }

    #[test]
    fn run_composites_both_layers() {
        let Some(actor) = load_hume_m() else { return };
        let ids = resolved_clip_ids(&actor, &inputs_for_pose(PoseState::Run, false));
        assert!(
            ids.contains(&"run0".to_string()) && ids.contains(&"run1".to_string()),
            "casual run must register run0+run1 (got {ids:?})"
        );
    }

    fn registered_slot_name(actor: &FfxiRenderActor, slot: usize) -> Option<String> {
        actor.registered_slots[slot].map(|(id, _)| id.as_str().to_string())
    }

    fn slot_frame(actor: &FfxiRenderActor, slot: usize) -> f32 {
        actor.coordinator.animations[slot]
            .as_ref()
            .and_then(|a| a.current_animation.as_ref())
            .map(|c| c.current_frame)
            .unwrap_or(0.0)
    }

    /// The engage flip changes the selection key (use_battle) but a slot whose
    /// clip is base-only keeps that exact clip: it must not restart, its frame
    /// just keeps advancing — the same-clip no-op of research/xim
    /// SkeletonAnimator.kt setNextAnimation, which is what kept the legs in
    /// sync when the top half switched sets.
    #[test]
    fn engage_flip_keeps_the_base_only_slot_phase() {
        let Some(loaded) = load_hume_m() else { return };
        let has_battle_run0 = loaded
            .all_battle_clips()
            .iter()
            .any(|b| b.id.parameterized_match(&DatId::from_str("run0")));
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);

        for _ in 0..2 {
            actor.inputs = inputs_for_pose(PoseState::Run, false);
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        let before = slot_frame(&actor, 0);
        assert!(before > 0.0, "run0 is playing before the engage flip");

        for _ in 0..2 {
            actor.inputs = inputs_for_pose(PoseState::Run, true);
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        let after = slot_frame(&actor, 0);
        if has_battle_run0 {
            // A battle run0 legitimately replaces the base one: the slot restarts.
            assert!(
                after < before,
                "the battle run0 took over: {before} -> {after}"
            );
        } else {
            assert!(
                (after - before - 2.0).abs() < 0.1,
                "the base-only legs slot restarted on the engage flip: {before} -> {after}"
            );
        }
    }

    /// Half-frame native steps verify draw/sheathe clips complete once, retain their last sampled positions, then release the occupied slots.
    #[test]
    fn engage_transition_clips_play_once_and_hold_their_last_sample() {
        let Some(loaded) = load_hume_m() else { return };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        let step = 0.5_f32;

        let mut previous: [Option<(DatId, f32)>; 8] = [None; 8];
        let mut saw_draw_hold = false;
        let mut saw_sheathe_hold = false;
        // A transition window that never started would leave the walk below asserting nothing.
        let mut saw_drawing = false;
        let mut saw_sheathing = false;
        // A transition clip that outlives the fight is a pose welded onto the actor, so the last
        // step of the script re-checks for one.
        let mut overlay_layer_on_last_step = false;

        let script_len = 4 + 200 + 200;
        let script: Vec<bool> = std::iter::repeat_n(false, 4)
            .chain(std::iter::repeat_n(true, 200))
            .chain(std::iter::repeat_n(false, 200))
            .collect();

        for (index, want) in script.into_iter().enumerate() {
            actor.inputs = inputs_for_pose(PoseState::Idle, want);
            advance_engage(
                &mut actor.engage,
                want,
                actor.engage_routines,
                &actor.routines,
                &actor.battle_clips,
                &actor.animations,
                step,
            );
            saw_drawing |= matches!(actor.engage, EngageMachine::Drawing { .. });
            saw_sheathing |= matches!(actor.engage, EngageMachine::Sheathing { .. });

            advance_actor_pose_standalone(&mut actor, step, None);

            let mut overlay_layer = false;
            for (slot, animator) in actor.coordinator.animations.iter().enumerate() {
                let Some(ctx) = animator.as_ref().and_then(|a| a.current_animation.as_ref()) else {
                    previous[slot] = None;
                    continue;
                };
                // Only the transition families are watched: idle and locomotion clips loop by
                // design, and their wrap is not this bug.
                let id = ctx.animation.id;
                let overlay = id.as_str().starts_with("in") || id.as_str().starts_with("ot");
                let (frame, length) = (ctx.current_frame, ctx.animation.length_in_frames());

                if let Some((before_id, before)) = &previous[slot] {
                    if overlay && before_id == &id && frame < before - 0.001 {
                        panic!(
                            "slot {slot} restarted {before_id:?} mid-window: {before:.2} -> {frame:.2}",
                        );
                    }
                }
                if ctx.is_finished_one_shot() && overlay {
                    assert!(frame < length, "completion must retain a sampled position");
                    if id.as_str().starts_with("in") {
                        saw_draw_hold = true;
                    } else {
                        saw_sheathe_hold = true;
                    }
                }
                previous[slot] = Some((id, frame));
                overlay_layer |= overlay;
            }
            if index + 1 == script_len {
                overlay_layer_on_last_step = overlay_layer;
            }
        }

        assert!(
            !overlay_layer_on_last_step,
            "a draw/sheathe layer is still holding the pose after the fight ended"
        );
        assert!(
            saw_drawing && saw_sheathing,
            "the script never drew or sheathed"
        );
        assert!(saw_draw_hold, "the draw clip never held its last sample");
        assert!(
            saw_sheathe_hold,
            "the sheathe clip never held its last sample"
        );
    }

    /// A weapon draw and sheathe play once and hold their last sampled position
    /// (`engage_transition_clips_play_once_and_hold_their_last_sample`), and each is authored to end where the next
    /// motion takes over, so the bones it hands on change hands as the clips write them: while a slot blends away
    /// from a played-out transition clip, every bone that slot writes stands on its own record. The skeleton
    /// authority carried those handovers on top, which kept the weapon moving after the draw or sheathe had
    /// finished, as if it played again: on Hume M's race-wide battle set the bone the drawn weapon rides on stood up
    /// to 84 deg off its record after the draw.
    #[test]
    fn a_finished_draw_or_sheathe_hands_its_bones_on_as_the_clips_write_them() {
        const RECORD_TOLERANCE_DEG: f32 = 0.5;
        let Some(loaded) = load_hume_m() else { return };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        let step = 0.5_f32;
        let mut work = PoseScratch::default();
        let mut clips_pose = Vec::new();
        let mut checked = 0_usize;

        let script: Vec<bool> = std::iter::repeat_n(false, 4)
            .chain(std::iter::repeat_n(true, 200))
            .chain(std::iter::repeat_n(false, 200))
            .collect();
        for (index, want) in script.into_iter().enumerate() {
            actor.inputs = inputs_for_pose(PoseState::Idle, want);
            advance_engage(
                &mut actor.engage,
                want,
                actor.engage_routines,
                &actor.routines,
                &actor.battle_clips,
                &actor.animations,
                step,
            );
            advance_actor_pose_standalone(&mut actor, step, None);

            // The clips' pose this pass, as the coordinator wrote it.
            pose_world_mounted_into(
                &mut clips_pose,
                &mut work,
                &actor.skeleton,
                |joint| actor.pose_scratch.get(joint),
                RootTransform {
                    facing_dir: actor.facing_dir,
                    tilt: Quat::IDENTITY,
                    scale: Vec3::splat(actor.scale),
                },
                &[],
                None,
            )
            .unwrap();
            let shown = actor.world_pose();
            let local = |pose: &[Mat4], joint: usize| match actor.skeleton.joints[joint].parent {
                Some(parent) => pose[parent].inverse() * pose[joint],
                None => pose[joint],
            };
            for slot in 0..actor.coordinator.animations.len() {
                if !actor.coordinator.holds_finished_one_shot(slot) {
                    continue;
                }
                for joint in 0..actor.skeleton.joints.len() {
                    if actor.pose_scratch.writer(joint) != Some(slot) {
                        continue;
                    }
                    if clips_pose[joint].determinant().abs() < f32::EPSILON {
                        // A suppressed branch has no defined quaternion or invertible parent basis.
                        assert!(shown[joint].is_finite() && clips_pose[joint].is_finite());
                        assert!(
                            shown[joint].abs_diff_eq(clips_pose[joint], 1e-4),
                            "step {index}: suppressed joint {joint} differs from its sampled matrix"
                        );
                        checked += 1;
                        continue;
                    }
                    let (_, on, _) = local(shown, joint).to_scale_rotation_translation();
                    let (_, record, _) = local(&clips_pose, joint).to_scale_rotation_translation();
                    let off_deg = on.angle_between(record).to_degrees();
                    assert!(
                        off_deg < RECORD_TOLERANCE_DEG,
                        "step {index}: joint {joint} of slot {slot} stands {off_deg:.2} deg off its record \
                         while the slot hands on a played-out transition clip"
                    );
                    checked += 1;
                }
            }
        }
        assert!(
            checked > 0,
            "no slot ever handed on from a played-out transition clip"
        );
    }

    /// A weapon is on its hand exactly while that hand holds it ([`WeaponHolds`]), and otherwise stands where the clips
    /// put it. With no hold stage in their routines, the draw takes the weapon onto the hand once its busy stages end
    /// ([`EngageTimeline::busy_until`]), the weapon riding the draw's clips until then, and the sheathe lets it go from
    /// its first frame. Every race holding the dagger, driven the way the live tick drives it; the stance the draw ends
    /// in holds the weapon on the hand.
    #[test]
    fn a_pc_holds_its_weapon_exactly_while_its_hand_holds_it() {
        const SAME_PLACE: f32 = 1e-5;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        let step = 0.5_f32;
        let script: Vec<bool> = std::iter::repeat_n(false, 4)
            .chain(std::iter::repeat_n(true, 200))
            .chain(std::iter::repeat_n(false, 200))
            .collect();
        let mut checked = 0_usize;
        for race in 1..=8u8 {
            let Some(dagger) = crate::look_resolver::equipment_dat_id(&dll, 6, DAGGER_MODEL, race)
            else {
                continue;
            };
            let loaded = load_pc(&root, race, false, &[dagger], None, Some(dagger), None)
                .expect("load a PC holding the dagger");
            let Some(&WeaponHandle {
                handle, bone: hand, ..
            }) = loaded.weapon_handles.first()
            else {
                continue;
            };
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            let holds_nothing = |routine: DatId| {
                engage_timeline(routine, &actor.routines, actor.engage_routines)
                    .holds
                    .is_empty()
            };
            let (draw_plain, sheathe_plain) = (
                holds_nothing(actor.engage_routines.draw),
                holds_nothing(actor.engage_routines.sheathe),
            );
            let draw_busy = engage_timeline(
                actor.engage_routines.draw,
                &actor.routines,
                actor.engage_routines,
            )
            .busy_until();
            let mut draw_clock = 0.0_f32;
            let mut work = PoseScratch::default();
            let mut clips_pose = Vec::new();
            let (mut drew, mut sheathed, mut held_in_stance) = (false, false, false);
            for want in script.iter().copied() {
                let state = advance_engage(
                    &mut actor.engage,
                    want,
                    actor.engage_routines,
                    &actor.routines,
                    &actor.battle_clips,
                    &actor.animations,
                    step,
                );
                actor.inputs = inputs_for_pose(PoseState::Idle, want);
                actor.inputs.engage_state = state;
                advance_actor_pose_standalone(&mut actor, step, None);
                let held = actor.weapon_holds.holds(WeaponHand::Main);
                let shown = actor.world_pose();
                if held {
                    let off = (shown[handle].w_axis - shown[hand].w_axis)
                        .truncate()
                        .length();
                    assert!(
                        off < SAME_PLACE,
                        "race {race}: {:?} holds the weapon {off:.3} off the hand",
                        actor.engage
                    );
                } else {
                    pose_world_mounted_into(
                        &mut clips_pose,
                        &mut work,
                        &actor.skeleton,
                        |joint| actor.pose_scratch.get(joint),
                        RootTransform {
                            facing_dir: actor.facing_dir,
                            tilt: Quat::IDENTITY,
                            scale: Vec3::splat(actor.scale),
                        },
                        &[],
                        None,
                    )
                    .unwrap();
                    let off = (shown[handle].w_axis - clips_pose[handle].w_axis)
                        .truncate()
                        .length();
                    assert!(
                        shown[handle].abs_diff_eq(clips_pose[handle], SAME_PLACE),
                        "race {race}: {:?} posed the weapon {off:.3} from where its clips put it",
                        actor.engage
                    );
                }
                match actor.engage {
                    EngageMachine::Drawing { .. } => {
                        if drew {
                            draw_clock += step;
                        }
                        drew = true;
                        assert!(
                            held == (draw_clock >= draw_busy) || !draw_plain,
                            "race {race}: {draw_clock} frames into the draw the hand's hold is {held}, and the draw's \
                             busy stages end at {draw_busy}"
                        );
                    }
                    EngageMachine::Sheathing { .. } => {
                        sheathed = true;
                        assert!(
                            !held || !sheathe_plain,
                            "race {race}: the sheathe kept the weapon on the hand"
                        );
                    }
                    EngageMachine::Engaged => held_in_stance |= held,
                    EngageMachine::NotEngaged => {}
                }
            }
            assert!(
                drew && sheathed,
                "race {race}: the script never drew and sheathed"
            );
            assert!(
                held_in_stance,
                "race {race}: the stance never held the weapon on the hand"
            );
            checked += 1;
        }
        assert!(checked > 0, "no race loaded holding the dagger");
    }

    /// A PC draws and sheathes on the routines its main-hand weapon's Info names ([`EngageRoutines`]): the pair is read
    /// off the equipped weapon when the PC loads, and while the draw or sheathe plays the clips on screen are that
    /// routine's motion. Every race holding the dagger, driven the way the live tick drives it.
    #[test]
    fn a_pc_draws_and_sheathes_on_the_routines_its_weapon_names() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        let step = 0.5_f32;
        let script: Vec<bool> = std::iter::repeat_n(false, 4)
            .chain(std::iter::repeat_n(true, 200))
            .chain(std::iter::repeat_n(false, 200))
            .collect();
        let mut checked = 0_usize;
        for race in 1..=8u8 {
            let Some(dagger) = crate::look_resolver::equipment_dat_id(&dll, 6, DAGGER_MODEL, race)
            else {
                continue;
            };
            let info = read_dat(&root, dagger)
                .map(ResourceDir::from_bytes)
                .and_then(|dir| dir.merged_cib());
            let loaded = load_pc(&root, race, false, &[dagger], None, Some(dagger), None)
                .expect("load a PC holding the dagger");
            assert_eq!(
                loaded.engage_routines,
                EngageRoutines::for_main_weapon(info.as_ref()),
                "race {race}: the routines are not the ones the dagger's Info names"
            );
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            let motion = |routine: DatId| {
                routine_motion_clip(&actor.routines, &actor.rejected_routines, routine)
            };
            let (draw, sheathe) = (
                motion(actor.engage_routines.draw),
                motion(actor.engage_routines.sheathe),
            );
            let (mut drew, mut sheathed) = (false, false);
            for want in script.iter().copied() {
                let state = advance_engage(
                    &mut actor.engage,
                    want,
                    actor.engage_routines,
                    &actor.routines,
                    &actor.battle_clips,
                    &actor.animations,
                    step,
                );
                actor.inputs = inputs_for_pose(PoseState::Idle, want);
                actor.inputs.engage_state = state;
                advance_actor_pose_standalone(&mut actor, step, None);
                let playing = actor.current_clip.map(|(id, _)| id);
                match actor.engage {
                    EngageMachine::Drawing { .. } => {
                        assert_eq!(playing, draw, "race {race}: the draw played {playing:?}");
                        drew = true;
                    }
                    EngageMachine::Sheathing { .. } => {
                        assert_eq!(
                            playing, sheathe,
                            "race {race}: the sheathe played {playing:?}"
                        );
                        sheathed = true;
                    }
                    EngageMachine::NotEngaged | EngageMachine::Engaged => {}
                }
            }
            assert!(
                drew && sheathed,
                "race {race}: the script never drew and sheathed"
            );
            checked += 1;
        }
        assert!(checked > 0, "no race loaded holding the dagger");
    }

    /// A transition window that outlasts its own clip must not hand it a second pass. Live, the
    /// crossing comes from dt drift (the render step is 0.49-0.52 authored frames, never exactly
    /// 0.5), and the authored Motion stage for `in 0`/`out0` runs longer than the clip it names
    /// (`dur=72` against a 36-tick clip in the Hume battle set). Either way the window can still be
    /// holding the overlay when the playhead crosses the end, and what plays there is decided by the
    /// loop parameters: without the one-shot the layer wraps to frame 0 and the animation restarts.
    #[test]
    fn an_overlay_window_longer_than_its_clip_does_not_replay_the_clip() {
        let Some(loaded) = load_hume_m() else { return };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);

        // The window is deliberately set past one pass of the clip; the draw selection follows it.
        actor.inputs = inputs_for_pose(PoseState::Idle, true);
        actor.engage = EngageMachine::Drawing { remaining: 200.0 };

        let mut previous: [Option<(DatId, f32)>; 8] = [None; 8];
        // Real render steps: never the same twice, so the crossing lands mid-window.
        let dts = [0.519_f32, 0.478, 0.506, 0.492, 0.517, 0.483];
        let mut crossed_end = false;

        for dt in dts.iter().cycle().take(220) {
            actor.inputs = inputs_for_pose(PoseState::Idle, true);
            advance_actor_pose_standalone(&mut actor, *dt, None);

            for (slot, animator) in actor.coordinator.animations.iter().enumerate() {
                let Some(ctx) = animator.as_ref().and_then(|a| a.current_animation.as_ref()) else {
                    previous[slot] = None;
                    continue;
                };
                let id = ctx.animation.id;
                if !id.as_str().starts_with("in") {
                    previous[slot] = None;
                    continue;
                }
                let frame = ctx.current_frame;
                crossed_end |= ctx.is_finished_one_shot();

                if let Some((before_id, before)) = &previous[slot] {
                    if before_id == &id && frame < before - 0.001 {
                        panic!("slot {slot} restarted {before_id:?}: {before:.2} -> {frame:.2}");
                    }
                }
                previous[slot] = Some((id, frame));
            }
        }

        assert!(crossed_end, "the clip never completed");
    }

    /// A slot hands over only once its current layer is finished, so the disengage selection can ask for
    /// the idle clips while its own transition layer is still mid-pass. Recording that refusal as a done
    /// registration ends the conversation, and the finished sheathe pose keeps owning every bone its clip
    /// keys — measured live at the default cap: slots 0/1 pinned on `ota`'s last frame with only idle's
    /// slot-2 clip advancing, until something else changed the selection ~95 s later.
    #[test]
    fn a_declined_idle_registration_is_asked_again_until_it_lands() {
        let Some(loaded) = load_hume_m() else { return };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        // The engage window and the pose clock drift apart live (and a layer registered underneath an
        // interrupted Action clip starts even later), so widen the gap on purpose: with equal clocks the
        // window expires exactly when the pass ends and nothing is ever refused.
        let dts = [0.519_f32, 0.478, 0.506, 0.492, 0.517, 0.483];
        const WINDOW_OVER_POSE_CLOCK: f32 = 4.0;

        let script: Vec<bool> = std::iter::repeat_n(false, 4)
            .chain(std::iter::repeat_n(true, 60))
            .chain(std::iter::repeat_n(false, 150))
            .collect();
        let script_len = script.len();
        let mut saw_sheathing = false;

        for (index, want) in script.into_iter().enumerate() {
            let dt = dts[index % dts.len()];
            actor.inputs = inputs_for_pose(PoseState::Idle, want);
            advance_engage(
                &mut actor.engage,
                want,
                actor.engage_routines,
                &actor.routines,
                &actor.battle_clips,
                &actor.animations,
                dt * WINDOW_OVER_POSE_CLOCK,
            );
            saw_sheathing |= matches!(actor.engage, EngageMachine::Sheathing { .. });
            advance_actor_pose_standalone(&mut actor, dt, None);

            // Whatever a slot holds is what its bookkeeping names; an outstanding request lives in its
            // own list, so this invariant holds even while a handover waits.
            for (slot, animator) in actor.coordinator.animations.iter().enumerate() {
                assert_eq!(
                    registered_slot_name(&actor, slot).as_deref(),
                    animator
                        .as_ref()
                        .and_then(|a| a.current_animation.as_ref())
                        .map(|c| c.animation.id.as_str().to_string())
                        .as_deref(),
                    "slot {slot} at step {index}",
                );
            }

            // The tail of the script is plain idle: no transition layer may still own a slot there.
            if index + 40 >= script_len {
                for (slot, animator) in actor.coordinator.animations.iter().enumerate() {
                    let Some(id) = animator
                        .as_ref()
                        .and_then(|a| a.current_animation.as_ref())
                        .map(|c| c.animation.id)
                    else {
                        continue;
                    };
                    assert!(
                        !(id.as_str().starts_with("in") || id.as_str().starts_with("ot")),
                        "step {index}: slot {slot} still owns the transition clip {}",
                        id.as_str()
                    );
                }
            }
        }

        assert!(saw_sheathing, "the script never sheathed");
    }

    /// A Left/Right movement blend holds exactly the two clips it is blending — idle never enters
    /// it. xim's PoC gave mvl?/mvr? requests a third pose (`inBetween` = idle frame 0,
    /// `research/xim` ActorManager.kt needsInBetweenFrame) as the mitigation for mvl? <-> mvr?
    /// rotating some joints ~180 degrees. `FFXiMain.dll retail-2026-09` gives its blend site (`RVA
    /// 0x33220`, dancer_engine.md §4a-bis) only the outgoing and incoming bone records — one weighted
    /// sum, with the shortest-arc sign flip doing the 180-degree work. Measured on shipped Hume M data the waypoint
    /// dragged held-weapon chains through the casual-idle bone records (`mvl?` registers digit 0/1/2 as
    /// three simultaneous layers and digit 1 owns joint 9 — see gaps §G.12), which is what reads on
    /// screen as the weapon reaching for the other hand on the first strafe frame.
    #[test]
    fn a_movement_blend_holds_only_the_two_clips_it_is_blending() {
        let Some(loaded) = load_hume_m() else { return };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);

        let animator_on = |actor: &FfxiRenderActor, prefix: &str| {
            (0..8).find_map(|slot| {
                actor.coordinator.animations[slot]
                    .as_ref()
                    .filter(|a| {
                        a.current_animation
                            .as_ref()
                            .is_some_and(|c| c.animation.id.as_str().starts_with(prefix))
                    })
                    .map(|_| slot)
            })
        };

        for _ in 0..2 {
            actor.inputs = inputs_for_pose(PoseState::Run, false);
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        actor.inputs = inputs_for_pose(PoseState::StrafeLeft, false);
        advance_actor_pose_standalone(&mut actor, 1.0, None);

        let Some(slot) = animator_on(&actor, "mvl") else {
            panic!("StrafeLeft must select an mvl? clip on hume");
        };
        let transition = actor.coordinator.animations[slot]
            .as_ref()
            .and_then(|a| a.transition.as_ref())
            .expect("the strafe entry is a fresh register, so its slot transitions");
        assert!(
            transition.next.animation.id.as_str().starts_with("mvl"),
            "the incoming side of the blend must be the requested movement clip"
        );

        let live: Vec<String> = actor
            .coordinator
            .animations
            .iter()
            .filter_map(|a| a.as_ref())
            .filter_map(|a| a.current_animation.as_ref())
            .map(|c| c.animation.id.as_str())
            .collect();
        assert!(
            !live.iter().any(|id| id.starts_with("idl")),
            "no idle clip may be live while strafing — the waypoint put one there: {live:?}"
        );
    }

    /// A held A straight into D, camera locked: the pose shows the plain run for two frames before
    /// `mvr?` (actor_state::SideStepFlipLatch), so it never goes from one side step straight to the
    /// other. Reaching a side step from the run, or after a stop, takes it at once. Stand-in clips with
    /// one keyed bone each: the clip choice is the subject, not the pose.
    #[test]
    fn a_side_step_flip_runs_straight_for_two_frames_before_the_new_side_step() {
        let keyed = |id: &[u8; 4]| {
            let mut clip = synth_anim(id, 8);
            clip.key_frame_sets.insert(
                0,
                vec![ffxi_dat::skel_anim::KeyFrameTransform::default(); clip.num_frames],
            );
            clip
        };
        let clips = [b"idl0", b"run0", b"mvl0", b"mvr0"]
            .into_iter()
            .map(keyed)
            .collect();
        let mut actor = render_actor_with_skeleton_clips(1, clips);
        let mut step = |state: PoseState| {
            actor.inputs = inputs_for_pose(state, false);
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            actor.current_clip.map(|(id, _)| id.as_str())
        };
        let mut chosen = |script: &[PoseState]| -> Vec<String> {
            script
                .iter()
                .map(|&state| step(state).unwrap_or_default())
                .collect()
        };

        use PoseState::{Idle, Run, StrafeLeft, StrafeRight};
        assert_eq!(
            chosen(&[Run, StrafeLeft, StrafeLeft]),
            ["run?", "mvl?", "mvl?"],
            "from the run the side step starts at once"
        );
        assert_eq!(
            chosen(&[StrafeRight, StrafeRight, StrafeRight, StrafeRight]),
            ["run?", "run?", "mvr?", "mvr?"],
            "a direct flip runs straight for two frames first"
        );
        assert_eq!(
            chosen(&[Idle, StrafeLeft]),
            ["idl?", "mvl?"],
            "a stop in between is no flip"
        );
    }

    /// A locked A held straight into D turns the body through the target, never round its back, and so does a
    /// let-go of A with D pressed a couple of frames later, on every race's own clips, weapon away or engaged with the
    /// dagger drawn. The chooser shows the straight gait for two frames between the side steps
    /// (actor_state::SideStepFlipLatch), or idle when the feet stop, so the side step that lands the flip crossfades
    /// from a still that is nearly all the other side step. A rig whose side steps key a bone past a right angle either
    /// way swung the chest round its back on the short way; one whose side steps do not came round the front either
    /// way. Engaged, the gait and stance are the battle set's and the status byte holds the look-at off, as live.
    #[test]
    fn a_locked_side_step_flip_turns_the_body_through_the_target() {
        // How far the chest may face off the target before the body has turned its back on it.
        const BEHIND_DEG: f32 = 90.0;
        use PoseState::{Idle, StrafeLeft, StrafeRight};
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        for race in 1..=8u8 {
            for engaged in [false, true] {
                let loaded = if engaged {
                    let Some(dagger) =
                        crate::look_resolver::equipment_dat_id(&dll, 6, DAGGER_MODEL, race)
                    else {
                        continue;
                    };
                    load_pc(&root, race, false, &[dagger], None, Some(dagger), None)
                        .expect("load a PC holding the dagger")
                } else {
                    load_pc(&root, race, false, &[], None, None, None).expect("bare PC")
                };
                let chest = loaded
                    .skeleton
                    .reference_at(ffxi_dat::skel::standard_position::CHEST)
                    .map(|reference| reference.index)
                    .expect("chest reference");
                let bind = pose_world(&loaded.skeleton, |_| None, RootTransform::identity(), &[]);
                let (_, bind_rotation, _) = bind[chest].to_scale_rotation_translation();
                let chest_forward = bind_rotation.inverse() * POSE_FORWARD;
                for (from, to) in [(StrafeLeft, StrafeRight), (StrafeRight, StrafeLeft)] {
                    for still in [0_usize, 2] {
                        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
                        actor.locked_on = true;
                        if engaged {
                            actor.engage = EngageMachine::Engaged;
                            actor.wire_animation = ffxi_proto::decode::animation::ATTACK;
                        }
                        for tick in 0..90_usize {
                            actor.inputs = inputs_for_pose(
                                if tick < 60 {
                                    from
                                } else if tick < 60 + still {
                                    Idle
                                } else {
                                    to
                                },
                                engaged,
                            );
                            if engaged {
                                advance_actor_pose(
                                    &mut actor,
                                    0.5,
                                    crate::look_at_gates::LookState::Suppressed,
                                    None,
                                    None,
                                    false,
                                    None,
                                );
                            } else {
                                advance_actor_pose(
                                    &mut actor,
                                    0.5,
                                    crate::look_at_gates::LookState::Aiming,
                                    Some(LookAtInput {
                                        pose_rotation: Quat::IDENTITY,
                                        actor_world: Vec3::ZERO,
                                        target_attach_world: Vec3::new(19.0, -1.4, 0.0),
                                    }),
                                    None,
                                    false,
                                    None,
                                );
                            }
                            let (_, rotation, _) =
                                actor.world_pose()[chest].to_scale_rotation_translation();
                            let facing = rotation * chest_forward;
                            let off_deg = facing.z.atan2(facing.x).to_degrees().abs();
                            assert!(
                                off_deg < BEHIND_DEG,
                                "race {race} engaged {engaged}: {from:?} into {to:?} with {still} still frames \
                                 between turned the chest {off_deg:.1} deg off the target at tick {tick}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// Engaged, a locked flip turns through the target even where the battle set's straight gait and stance are
    /// authored side-on: what faces the target is the actor's standing pose, not the gait the slot holds. A rig whose
    /// side steps turn its spine past a right angle either side, and whose battle gait and stance turn it 60 deg off
    /// the root. Measured from that gait, the flip swung the spine round the back.
    #[test]
    fn an_engaged_flip_turns_through_the_target_whatever_way_the_battle_gait_faces() {
        use ffxi_dat::skel::Joint;
        use PoseState::{Idle, StrafeLeft, StrafeRight};
        const SIDE_STEP_DEG: f32 = 110.0;
        const SIDE_ON_DEG: f32 = -60.0;
        // Through the front the spine turns no further off the target than the side steps hold it, give or take the
        // blend's own slack; round the back it passes a half turn.
        const REACH_DEG: f32 = SIDE_STEP_DEG + 5.0;
        const SPINE: usize = 1;
        let skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: vec![
                Joint {
                    rotation: Quat::IDENTITY.to_array(),
                    translation: [0.0; 3],
                    parent: None,
                },
                Joint {
                    rotation: Quat::IDENTITY.to_array(),
                    translation: [0.0, -1.0, 0.0],
                    parent: Some(0),
                },
            ],
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let turned = |id: &[u8; 4], deg: f32| {
            let key = KeyFrameTransform {
                rotation: Quat::from_rotation_y(deg.to_radians()).to_array(),
                ..KeyFrameTransform::default()
            };
            SkeletonAnimation {
                id: DatId::from_name(id),
                num_joints: SPINE + 1,
                num_frames: 2,
                key_frame_duration: 1.0,
                channel_markers: Default::default(),
                key_frame_sets: [(SPINE as u32, vec![key; 2])].into_iter().collect(),
            }
        };
        let mut loaded = empty_loaded_actor(skeleton, None);
        loaded.animations = Arc::new(vec![
            turned(b"idl0", 0.0),
            turned(b"run0", 0.0),
            turned(b"mvl0", SIDE_STEP_DEG),
            turned(b"mvr0", -SIDE_STEP_DEG),
        ]);
        loaded.battle_clips = Arc::new(vec![
            turned(b"run0", SIDE_ON_DEG),
            turned(b"btl0", SIDE_ON_DEG),
        ]);
        for (from, to) in [(StrafeLeft, StrafeRight), (StrafeRight, StrafeLeft)] {
            for still in [0_usize, 2] {
                let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
                actor.locked_on = true;
                actor.engage = EngageMachine::Engaged;
                actor.wire_animation = ffxi_proto::decode::animation::ATTACK;
                for tick in 0..120_usize {
                    actor.inputs = inputs_for_pose(
                        if tick < 60 {
                            from
                        } else if tick < 60 + still {
                            Idle
                        } else {
                            to
                        },
                        true,
                    );
                    advance_actor_pose(
                        &mut actor,
                        0.5,
                        crate::look_at_gates::LookState::Suppressed,
                        None,
                        None,
                        false,
                        None,
                    );
                    let (_, rotation, _) =
                        actor.world_pose()[SPINE].to_scale_rotation_translation();
                    let off_deg = (rotation * POSE_FORWARD)
                        .angle_between(POSE_FORWARD)
                        .to_degrees();
                    assert!(
                        off_deg < REACH_DEG,
                        "{from:?} into {to:?} with {still} still frames between turned the spine {off_deg:.1} deg off \
                         the target at tick {tick}"
                    );
                }
            }
        }
    }

    /// Travel back from the target, the locked S, plays the back step `mvb?`, walking or running, from
    /// the run or from a stop. Stand-in clips with one keyed bone each: the clip choice is the subject,
    /// not the pose.
    #[test]
    fn a_locked_back_step_plays_the_back_step_clip() {
        let keyed = |id: &[u8; 4]| {
            let mut clip = synth_anim(id, 8);
            clip.key_frame_sets.insert(
                0,
                vec![ffxi_dat::skel_anim::KeyFrameTransform::default(); clip.num_frames],
            );
            clip
        };
        let clips = [b"idl0", b"run0", b"wlk0", b"mvb0"]
            .into_iter()
            .map(keyed)
            .collect();
        let mut actor = render_actor_with_skeleton_clips(1, clips);
        let mut step = |state: PoseState, walking: bool| {
            actor.inputs = ActorAnimInputs {
                walking,
                ..inputs_for_pose(state, false)
            };
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            actor
                .current_clip
                .map(|(id, _)| id.as_str())
                .unwrap_or_default()
        };

        use PoseState::{Back, Idle, Run};
        assert_eq!(step(Run, false), "run?");
        assert_eq!(step(Back, false), "mvb?", "from the run");
        assert_eq!(step(Idle, false), "idl?");
        assert_eq!(step(Back, true), "mvb?", "walking, from a stop");
    }

    /// Locked on and stepping back from a target, the head follows the point and the walk, nothing else. Each target
    /// starts at twice the up/down reach of one of the rig's own look-at records, above or below the neck, and recedes
    /// as the actor backs off, so the point crosses that record's rim with the back step's bob carrying it back and
    /// forth. A clamp handing back its stretched projection inside the rim and the true rim point past it jumps the
    /// head 7 to 11 deg in a frame there, back and forth on every step (#1023, measured on Mithra's and Hume M's
    /// clips). Every race in the install, off its own skeleton and clips.
    #[test]
    fn a_locked_back_step_never_jumps_the_head_at_a_records_rim() {
        use crate::look_at_gates::LookState;
        use ffxi_actor::look_bend::{attach_frame, authored_bones, BEND_RECORDS_MAX};
        use ffxi_dat::skel::standard_position::NECK;
        // Frames for the look-at to open and its point to settle on the target before the target recedes.
        const SETTLE_TICKS: usize = 150;
        const RECEDE_TICKS: usize = 240;
        const START_DISTANCE: f32 = 1.0;
        // A slow back step: the point's own motion stays well under a degree a frame.
        const RECEDE_PER_TICK: f32 = 0.0125;
        // How much the look-at may add to the largest frame-to-frame step the clip gives the neck on its own.
        const MARGIN_DEG: f32 = 2.0;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for race in 1..=8u8 {
            let loaded = load_pc(&root, race, false, &[], None, None, None).expect("bare PC");
            let skeleton = &loaded.skeleton;
            let neck = skeleton
                .reference_at(NECK)
                .map(|reference| reference.index)
                .expect("neck reference");
            let bind = pose_world(skeleton, |_| None, RootTransform::identity(), &[]);
            let (_, bind_rotation, _) = bind[neck].to_scale_rotation_translation();
            let neck_forward = bind_rotation.inverse() * POSE_FORWARD;
            let neck_origin = attach_frame(&bind, skeleton, NECK)
                .expect("neck frame")
                .origin;
            // How far above level the neck faces (pose space stands up `-Y`).
            let pitch = |pose: &[Mat4]| {
                let (_, rotation, _) = pose[neck].to_scale_rotation_translation();
                let facing = rotation * neck_forward;
                (-facing.y)
                    .atan2(Vec2::new(facing.x, facing.z).length())
                    .to_degrees()
            };
            for bone in authored_bones(skeleton, BEND_RECORDS_MAX) {
                let reach = (bone.limit.y_limit / bone.limit.scale).atan();
                for above in [true, false] {
                    let rise =
                        START_DISTANCE * (2.0 * reach).tan() * if above { -1.0 } else { 1.0 };
                    let largest_step = |aiming: bool| {
                        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
                        actor.locked_on = true;
                        let mut last: Option<f32> = None;
                        let mut largest = 0.0_f32;
                        for tick in 0..SETTLE_TICKS + RECEDE_TICKS {
                            let ahead = START_DISTANCE
                                + RECEDE_PER_TICK * tick.saturating_sub(SETTLE_TICKS) as f32;
                            actor.inputs = inputs_for_pose(PoseState::Back, false);
                            advance_actor_pose(
                                &mut actor,
                                0.5,
                                if aiming {
                                    LookState::Aiming
                                } else {
                                    LookState::IdleNoTarget
                                },
                                aiming.then_some(LookAtInput {
                                    pose_rotation: Quat::IDENTITY,
                                    actor_world: Vec3::ZERO,
                                    target_attach_world: neck_origin + Vec3::new(ahead, rise, 0.0),
                                }),
                                None,
                                false,
                                None,
                            );
                            let now = pitch(actor.world_pose());
                            if let Some(last) = last.filter(|_| tick >= SETTLE_TICKS) {
                                largest = largest.max((now - last).abs());
                            }
                            last = Some(now);
                        }
                        largest
                    };
                    let (aimed, clip) = (largest_step(true), largest_step(false));
                    assert!(
                        aimed <= clip + MARGIN_DEG,
                        "race {race}: a target {} the neck, crossing joint {}'s rim, stepped the neck {aimed:.2} deg \
                         in a frame where the clip alone steps it {clip:.2}",
                        if above { "above" } else { "below" },
                        bone.joint
                    );
                }
            }
        }
    }

    /// A side step taken from the run starts in step with it over the locomotion blend
    /// (ffxi_actor::animation::in_step_start), while the first clip a model plays starts on its first frame.
    /// The fixture uses one key per frame and an extra terminal sample.
    #[test]
    fn a_side_step_from_the_run_starts_in_step_with_it() {
        const RUN_LENGTH: usize = 8;
        const SIDE_STEP_LENGTH: usize = 12;
        let keyed = |id: &[u8; 4], length: usize| {
            let mut clip = synth_anim(id, length);
            clip.key_frame_sets.insert(
                0,
                vec![ffxi_dat::skel_anim::KeyFrameTransform::default(); clip.num_frames],
            );
            clip
        };
        let clips = vec![
            keyed(b"idl0", RUN_LENGTH),
            keyed(b"run0", RUN_LENGTH),
            keyed(b"mvl0", SIDE_STEP_LENGTH),
        ];
        let mut actor = render_actor_with_skeleton_clips(1, clips);
        let mut step = |state: PoseState| {
            actor.inputs = inputs_for_pose(state, false);
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            let slot = actor.coordinator.animations[0].as_ref().unwrap();
            let clip = slot.current_animation.as_ref().unwrap();
            (clip.animation.id.as_str(), clip.current_frame)
        };

        assert_eq!(step(PoseState::Run), ("run0".into(), 1.0));
        step(PoseState::Run);
        assert_eq!(step(PoseState::Run), ("run0".into(), 3.0));

        // Encoded counts nine and thirteen give cycle spans eight and twelve.
        let start = 4.5;
        let (id, frame) = step(PoseState::StrafeLeft);
        assert_eq!(id, "mvl0");
        assert!(
            (frame - (start + 1.0)).abs() < 1e-4,
            "the side step should run on from frame {start}, got {frame}"
        );
    }

    /// This frame's sampled bone rotations, before world mounting and the look-at bends.
    fn rotation_snapshot(actor: &FfxiRenderActor) -> Vec<Option<[f32; 4]>> {
        (0..actor.pose_scratch.bone_count())
            .map(|bone| actor.pose_scratch.get(bone).map(|record| record.rotation))
            .collect()
    }

    /// The largest rotation any single bone covers between two consecutive pose samples, in degrees.
    fn max_pose_delta(previous: &[Option<[f32; 4]>], current: &[Option<[f32; 4]>]) -> f32 {
        previous
            .iter()
            .zip(current)
            .filter_map(|(past, now)| match (past, now) {
                (Some(past), Some(now)) => Some((past, now)),
                _ => None,
            })
            .map(|(past, now)| {
                let dot: f32 = past.iter().zip(now).fold(0.0, |sum, (a, b)| sum + a * b);
                (2.0 * dot.abs().clamp(0.0, 1.0).acos()).to_degrees()
            })
            .fold(0.0_f32, f32::max)
    }

    /// A locked release from a side step into the gait must not move any bone further in one tick
    /// than that same bone ever moves inside the running gait alone. Locked re-gaits used to route every
    /// crossfade through the long way (`HeldArc::set_out`'s toward-target flip), which swung the chest
    /// chain past 30 deg/tick over its own reach — the flicker at strafe end. Only flips between opposite
    /// side steps keep that routing (`a_crossfade_toward_the_target_turns_through_it_and_any_other_the_short_way`).
    #[test]
    fn releasing_a_locked_side_step_never_overswings_the_gaits_own_reach() {
        // Headroom over each bone's own gait maximum: the release tick carries a small clip-swap pop
        // in every mode, locked or not; the long-way swing it must stay under sat 3x past this.
        const OVERSWING_MARGIN_DEG: f32 = 12.0;

        let Some(loaded) = load_hume_m() else { return };

        for locked in [true, false] {
            let mut ceiling = vec![0.0f32; loaded.skeleton.joints.len()];
            let mut events: Vec<(f32, i32, usize, f32)> = Vec::new();
            for run_ticks in [35_u32, 47] {
                // Ceilings from pure-run ticks across two drives at different phases.
                let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
                actor.locked_on = locked;
                let mut prev: Option<Vec<Mat4>> = None;
                for tick in 0..(run_ticks + 25 + 28) {
                    let release_at = run_ticks + 25;
                    actor.inputs = inputs_for_pose(
                        if tick < run_ticks {
                            PoseState::Run
                        } else if tick < release_at {
                            PoseState::StrafeLeft
                        } else {
                            PoseState::Run
                        },
                        false,
                    );
                    advance_actor_pose(
                        &mut actor,
                        1.0,
                        crate::look_at_gates::LookState::Aiming,
                        Some(LookAtInput {
                            pose_rotation: Quat::IDENTITY,
                            actor_world: Vec3::ZERO,
                            target_attach_world: Vec3::new(0.0, 1.2, 3.0),
                        }),
                        None,
                        false,
                        None,
                    );
                    let now = actor.world_pose().to_vec();
                    if let Some(p) = &prev {
                        for bone in 0..loaded.skeleton.joints.len() {
                            let d = axis_disp(&p[bone], &now[bone]);
                            if tick < run_ticks {
                                ceiling[bone] = ceiling[bone].max(d);
                            } else if (release_at.saturating_sub(3)..release_at + 24)
                                .contains(&tick)
                            {
                                let excess = d - ceiling[bone];
                                if excess > OVERSWING_MARGIN_DEG {
                                    events.push((excess, tick as i32 - release_at as i32, bone, d));
                                }
                            }
                        }
                    }
                    prev = Some(now);
                }
            }
            events.sort_by(|a, c| c.0.total_cmp(&a.0));
            assert!(
                events.is_empty(),
                "locked={}: {} release ticks swung a bone past its own gait reach; worst:",
                locked,
                events.len()
            );
        }
    }
    /// A locked stop must not hand a joint back in one frame. The second-layer locomotion clips key
    /// joints 38..47 while `idl2` keys only {38,40,42,43,44,47}, so every stop releases joints
    /// {39,41,45,46} mid-playback; their final records now ride to rest over the handover that let them go
    /// ([`crate::skeleton_authority`]). Joint 46's pose is watched relative to its parent against the bind-local
    /// placement. The tick after the stop blend dies was measured at -15.9 deg with no glide (identical
    /// across drives and modes), then frozen for good; a live side-step steps at most ~10 deg/tick by
    /// its own motion, so the boundary is asserted continuous while gait ticks are left alone.
    #[test]
    fn releasing_a_locked_stop_glides_released_joints_to_rest() {
        // Between the honest gait's largest single step (~10) and the measured snap (15.9): what the
        // eye caught at side-step end was that boundary jump, not the gait.
        const MAX_BOUNDARY_STEP_DEG: f32 = 12.0;

        let Some(loaded) = load_hume_m() else { return };

        // The joint's placement under bind composition (no records at all), parent-relative: the rest
        // position a released bone settles to.
        let mut bind_pose = Vec::new();
        ffxi_actor::skeleton_instance::pose_world_into(
            &mut bind_pose,
            &mut PoseScratch::default(),
            &loaded.skeleton,
            |_| None as Option<KeyFrameTransform>,
            RootTransform {
                facing_dir: 0.0,
                tilt: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
            &[],
        )
        .unwrap();
        let parent = loaded.skeleton.joints[46].parent.unwrap();
        let rest_local = bind_pose[parent].inverse() * bind_pose[46];

        for (locked, aim) in [(true, true), (false, false)] {
            // Three strafe lengths put the release at different points of the side-step loop.
            for strafe_ticks in [23_u32, 35, 47] {
                let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
                actor.locked_on = locked;
                let release_at = strafe_ticks;
                let mut previous: Option<(u32, f32)> = None;
                let mut was_transitioning = false;
                for tick in 0..release_at + 24 {
                    actor.inputs = inputs_for_pose(
                        if tick < release_at {
                            PoseState::StrafeLeft
                        } else {
                            PoseState::Idle
                        },
                        false,
                    );
                    advance_actor_pose(
                        &mut actor,
                        1.0,
                        crate::look_at_gates::LookState::Aiming,
                        if aim {
                            Some(LookAtInput {
                                pose_rotation: Quat::IDENTITY,
                                actor_world: Vec3::ZERO,
                                target_attach_world: Vec3::new(0.0, 1.2, 3.0),
                            })
                        } else {
                            None
                        },
                        None,
                        false,
                        None,
                    );
                    let transitioning = actor.coordinator.is_transitioning();
                    if tick >= release_at.saturating_sub(1) {
                        let now = actor.world_pose();
                        let dev_from_rest =
                            axis_disp(&rest_local, &(now[parent].inverse() * now[46]));
                        // Assert exactly at the blend-death boundary: the frame's step against the one
                        // before it. Live-gait ticks stay unmeasured - a running side-step legitimately
                        // steps ~10 deg/tick by its own motion, and that is not what this pins.
                        if was_transitioning && !transitioning {
                            if let Some((prev_tick, prev_dev)) = previous {
                                let step = (dev_from_rest - prev_dev).abs();
                                assert!(
                                    step <= MAX_BOUNDARY_STEP_DEG,
                                    "locked={locked} aim={aim} strafe={strafe_ticks}: joint 46 moved                                      {step:.1} deg against its rest placement on the blend-death tick                                      ({prev_tick}->{tick}); released records must glide to rest over                                      the gait handover window",
                                );
                            }
                        }
                        previous = Some((tick, dev_from_rest));
                    }
                    was_transitioning = transitioning;
                }
            }
        }
    }

    /// Every phase of a locked stop hands over at gait speed: across the whole handover window,
    /// no parented joint moves further in one tick than it ever does while the side step runs.
    /// Measured before this rule held for every phase: stopping with the playhead near its loop
    /// seam (frame 23 of a 24-frame cycle) sized a 1-tick crossfade, which dies inside its own
    /// registration tick without ever blending - spine joint 25 stepped 21.7 deg in one frame
    /// there while the same joint's gait step tops out near 3. Mid-cycle phases blended clean.
    /// A stop now hands over settled: the held pose is frozen at the release tick and idle rises
    /// from its matching key frame (`a_stop_freezes_the_gait_it_leaves`), so every phase blends -
    /// none can collapse to a swap or play fresh gait frames.
    #[test]
    fn a_locked_stop_hands_over_at_gait_speed_from_any_phase() {
        // Headroom over each joint's own gait step, parent-relative: measured 4.6 deg worst on
        // blended handovers and 21.7 on the unblended swap; ceiling + this margin separates them.
        const STEP_MARGIN_DEG: f32 = 8.0;

        let Some(loaded) = load_hume_m() else { return };
        let parented: Vec<usize> = (0..loaded.skeleton.joints.len())
            .filter(|j| loaded.skeleton.joints[*j].parent.is_some() && *j != 2)
            .collect();

        for strafe_ticks in [23_u32, 35, 47] {
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            actor.locked_on = true;
            let release_at = strafe_ticks;
            let mut ceiling = vec![0.0f32; loaded.skeleton.joints.len()];
            let mut previous: Option<Vec<Mat4>> = None;
            let mut worst: Vec<(usize, f32, u32)> = Vec::new();
            for tick in 0..release_at + 45 {
                actor.inputs = inputs_for_pose(
                    if tick < release_at {
                        PoseState::StrafeLeft
                    } else {
                        PoseState::Idle
                    },
                    false,
                );
                advance_actor_pose(
                    &mut actor,
                    1.0,
                    crate::look_at_gates::LookState::Aiming,
                    Some(LookAtInput {
                        pose_rotation: Quat::IDENTITY,
                        actor_world: Vec3::ZERO,
                        target_attach_world: Vec3::new(0.0, 1.2, 3.0),
                    }),
                    None,
                    false,
                    None,
                );
                // Parent-relative placements only: the root's own turn is not a joint moving.
                let pose = actor.world_pose().to_vec();
                let locals: Vec<(usize, Mat4)> = parented
                    .iter()
                    .map(|j| {
                        let p = loaded.skeleton.joints[*j].parent.unwrap();
                        (*j, pose[p].inverse() * pose[*j])
                    })
                    .collect();
                if let Some(prev_mats) = &previous {
                    for (j, l) in &locals {
                        let pp = loaded.skeleton.joints[*j].parent.unwrap();
                        let prev_local = prev_mats[pp].inverse() * prev_mats[*j];
                        let d = axis_disp(&prev_local, l);
                        if tick <= release_at - 2 {
                            ceiling[*j] = ceiling[*j].max(d);
                        } else if d > ceiling[*j] + STEP_MARGIN_DEG {
                            worst.push((*j, d - ceiling[*j], tick));
                        }
                    }
                }
                previous = Some(pose);
            }
            worst.sort_by(|a, c| c.1.total_cmp(&a.1));
            assert!(
                worst.is_empty(),
                "strafe={strafe_ticks}: {} handover ticks swung a joint past its own gait step; worst: {:?}",
                worst.len(),
                worst
                    .iter()
                    .take(3)
                    .map(|(j, d, t)| format!("joint {j} +{d:.1} deg at tick +{}", t - release_at))
                    .collect::<Vec<_>>()
            );
        }
    }

    /// The upper-body side-step layer claims Mithra's spine base; its idle layer does not.
    /// Leaving that layer must transfer the bone without a visible discontinuity. Entering it may snap only the bones
    /// the idle lists with marked channels: the reference takes their full side-step key on the first blend frame
    /// (`docs/skeletal-marked-bone-blend-observations.json`). Every other bone must blend in.
    /// Lower-body marker records do not establish upper-body admission.
    #[test]
    fn a_locked_side_step_hands_over_the_bones_only_it_keys_with_its_blends() {
        // A tick past both of its neighbours by more than this is a jump, not a blend: measured at most 1.5 deg on
        // every joint once the handovers are carried, against the 7.5 to 90 above.
        const SPIKE_LIMIT_DEG: f32 = 3.0;
        // Half way through the settle a bone it hands to rest has gone about half way; held, it has gone nowhere.
        const HALF_SETTLE_SHARE_MOVED: f32 = 0.25;
        // A bone the side step barely turns says nothing about whether it was held.
        const HELD_TURN_MIN_DEG: f32 = 5.0;
        // 60 fps in skeleton frames.
        const DT: f32 = 0.5;

        let Some(loaded) = load_mithra() else { return };
        let keyed = |prefix: &str| -> std::collections::BTreeSet<usize> {
            loaded
                .all_animations()
                .iter()
                .filter(|clip| {
                    clip.id.as_str().starts_with(prefix) && clip.id.final_digit() == Some(1)
                })
                .flat_map(|clip| {
                    ffxi_actor::channel_sampling::admitted_joints(clip, 1)
                        .map(|joint| joint as usize)
                })
                .collect()
        };
        let side_only: Vec<usize> = keyed("mvl").difference(&keyed("idl")).copied().collect();
        assert!(
            side_only.contains(&36),
            "Mithra's side step should be all that keys her upper body's root; side-only joints {side_only:?}"
        );
        let local = |pose: &[Mat4], joint: usize| -> Mat4 {
            pose[loaded.skeleton.joints[joint].parent.unwrap()].inverse() * pose[joint]
        };
        let bind = ffxi_actor::skeleton_instance::pose_world(
            &loaded.skeleton,
            |_| None,
            RootTransform::identity(),
            &[],
        );
        let parented: Vec<usize> = (0..loaded.skeleton.joints.len())
            .filter(|j| loaded.skeleton.joints[*j].parent.is_some() && *j != 2)
            .collect();
        let idle_ticks = 60_usize;
        let settle_ticks = (LOCOMOTION_XFADE_IN / DT) as usize;
        let idle_marked: std::collections::BTreeSet<usize> = loaded
            .all_animations()
            .iter()
            .filter(|clip| clip.id.as_str().starts_with("idl") && clip.id.final_digit() == Some(1))
            .flat_map(|clip| clip.key_frame_sets.keys().map(|&joint| joint as usize))
            .filter(|joint| side_only.contains(joint))
            .collect();
        assert!(
            idle_marked.contains(&36),
            "Mithra's idle should mark joint 36"
        );
        // The step series starts 5 ticks before the side step, so entry 5 is the step into its first tick.
        let start_step = 5_usize;

        for strafe_ticks in [78_usize, 120, 186] {
            let release_at = idle_ticks + strafe_ticks;
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            actor.locked_on = true;
            let mut steps: Vec<Vec<f32>> = vec![Vec::new(); loaded.skeleton.joints.len()];
            let mut held: Vec<(usize, f32)> = Vec::new();
            let mut previous: Option<Vec<Mat4>> = None;
            for tick in 0..release_at + 2 * settle_ticks {
                actor.inputs = inputs_for_pose(
                    if (idle_ticks..release_at).contains(&tick) {
                        PoseState::StrafeLeft
                    } else {
                        PoseState::Idle
                    },
                    false,
                );
                advance_actor_pose(
                    &mut actor,
                    DT,
                    crate::look_at_gates::LookState::Aiming,
                    Some(LookAtInput {
                        pose_rotation: Quat::IDENTITY,
                        actor_world: Vec3::ZERO,
                        target_attach_world: Vec3::new(5.0, -0.3, 0.0),
                    }),
                    None,
                    false,
                    None,
                );
                let pose = actor.world_pose().to_vec();
                if let Some(past) = &previous {
                    if tick + 5 >= idle_ticks {
                        for &joint in &parented {
                            steps[joint].push(axis_disp(&local(past, joint), &local(&pose, joint)));
                        }
                    }
                    if tick == release_at {
                        held = side_only
                            .iter()
                            .map(|&joint| {
                                (joint, axis_disp(&local(&bind, joint), &local(past, joint)))
                            })
                            .filter(|&(_, turned)| turned >= HELD_TURN_MIN_DEG)
                            .collect();
                    }
                }
                if tick == release_at + settle_ticks / 2 {
                    for &(joint, turned) in &held {
                        let left = axis_disp(&local(&bind, joint), &local(&pose, joint));
                        assert!(
                            left <= turned * (1.0 - HALF_SETTLE_SHARE_MOVED),
                            "strafe={strafe_ticks}: half way through the settle joint {joint} still stands \
                             {left:.1} of the {turned:.1} deg only the side step keys"
                        );
                    }
                }
                previous = Some(pose);
            }
            assert!(
                held.iter().any(|&(joint, _)| joint == 36),
                "strafe={strafe_ticks}: the side step never turned joint 36"
            );
            let mut spikes: Vec<(usize, f32, usize)> = Vec::new();
            for &joint in &parented {
                let series = &steps[joint];
                for tick in 1..series.len().saturating_sub(1) {
                    if tick == start_step && idle_marked.contains(&joint) {
                        continue;
                    }
                    let spike = series[tick] - series[tick - 1].max(series[tick + 1]);
                    if spike > SPIKE_LIMIT_DEG {
                        spikes.push((joint, spike, tick));
                    }
                }
            }
            spikes.sort_by(|a, c| c.1.total_cmp(&a.1));
            assert!(
                spikes.is_empty(),
                "strafe={strafe_ticks}: {} ticks jumped a joint past both neighbours; worst: {:?}",
                spikes.len(),
                spikes
                    .iter()
                    .take(4)
                    .map(|(joint, spike, tick)| format!(
                        "joint {joint} +{spike:.1} deg at tick {:+}",
                        *tick as i64 - 5 - strafe_ticks as i64
                    ))
                    .collect::<Vec<_>>()
            );
        }
    }

    /// Mithra's joint 36 is keyed only by her side steps; her idles list it with every rotation channel marked. The
    /// reference fades it to rest across the whole stop blend and takes the full side-step key on the first frame of
    /// a start (`docs/skeletal-marked-bone-blend-observations.json`, read at 30 fps, both directions, a 1 s strafe and
    /// a tap). The shown pose must follow that series, not a hold-and-drop or a fade-in from rest.
    #[test]
    fn mithras_side_step_only_bone_snaps_in_and_fades_out_as_the_reference_does() {
        // Degrees from rest on each frame of the reference's stop blend, from its first frame to landing.
        const REFERENCE_STOP_DEG: [f32; 8] = [35.07, 30.08, 25.05, 20.0, 14.95, 9.92, 4.93, 0.0];
        const REFERENCE_KEY_DEG: f32 = 40.0;
        // The reference series is printed to two decimals; the readback derives it from world matrices.
        const TOLERANCE_DEG: f32 = 0.1;
        const IDLE_TICKS: usize = 30;
        const JOINT: usize = 36;

        let Some(loaded) = load_mithra() else { return };
        let parent = loaded.skeleton.joints[JOINT].parent.unwrap();
        let local = |pose: &[Mat4]| pose[parent].inverse() * pose[JOINT];
        let bind = ffxi_actor::skeleton_instance::pose_world(
            &loaded.skeleton,
            |_| None,
            RootTransform::identity(),
            &[],
        );
        let from_rest = |pose: &[Mat4]| {
            let (_, turn, _) =
                (local(&bind).inverse() * local(pose)).to_scale_rotation_translation();
            (2.0 * turn.w.abs().clamp(0.0, 1.0).acos()).to_degrees()
        };
        // 30 ticks is the reference's 1 s hold; 8 is its 0.25 s tap.
        for (side, strafe_ticks) in [
            (PoseState::StrafeLeft, 30_usize),
            (PoseState::StrafeRight, 30),
            (PoseState::StrafeRight, 8),
        ] {
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            actor.locked_on = true;
            let release_at = IDLE_TICKS + strafe_ticks;
            let mut series = Vec::new();
            for tick in 0..release_at + REFERENCE_STOP_DEG.len() + 4 {
                actor.inputs = inputs_for_pose(
                    if (IDLE_TICKS..release_at).contains(&tick) {
                        side
                    } else {
                        PoseState::Idle
                    },
                    false,
                );
                advance_actor_pose(
                    &mut actor,
                    1.0,
                    crate::look_at_gates::LookState::Aiming,
                    None,
                    None,
                    false,
                    None,
                );
                series.push(from_rest(actor.world_pose()));
            }
            let expected = |tick: usize| match tick {
                t if t < IDLE_TICKS => 0.0,
                t if t < release_at => REFERENCE_KEY_DEG,
                t => REFERENCE_STOP_DEG[(t - release_at).min(REFERENCE_STOP_DEG.len() - 1)],
            };
            let off: Vec<String> = series
                .iter()
                .enumerate()
                .filter(|&(tick, deg)| (deg - expected(tick)).abs() > TOLERANCE_DEG)
                .map(|(tick, deg)| format!("tick {tick}: {deg:.2} vs {:.2}", expected(tick)))
                .collect();
            assert!(
                off.is_empty(),
                "{side:?} for {strafe_ticks} ticks left the reference series: {off:?}"
            );
        }
    }

    /// Locked on, a stop leaves Mithra's head on the target and only untwists her body: the target did not move, so
    /// neither does the head. Measured on her shipped clips before standing and stepping shared one aim, standing put
    /// her head twice as far round as the point (19.8 deg for a point 10 deg off, 37.1 for 20) while the locked side
    /// step put it on the point, so every stop swung her head 10 to 28 deg with the target standing still. The head
    /// is where the neck record's chain fans out, read off the rig.
    #[test]
    fn a_locked_stop_keeps_mithras_head_on_the_target() {
        // Measured at most 1.9 deg off the target from the last strafe tick through the stop, against 9.9 while
        // standing and stepping aimed apart.
        // Measured at handover speed: 1.9 deg on the [`RETAIL_LOCOMOTION_XFADE_IN`] clock, 2.8 on this half one (was 9.9
        // before one-aim). Re-measure if LOCOMOTION_XFADE_IN moves.
        const HEAD_OFF_TARGET_MAX_DEG: f32 = 4.0;
        // 60 fps in skeleton frames.
        const DT: f32 = 0.5;

        let Some(loaded) = load_mithra() else { return };
        let skeleton = &loaded.skeleton;
        let mut head = skeleton
            .reference_at(ffxi_dat::skel::standard_position::NECK)
            .map(|reference| reference.index)
            .expect("Mithra's neck reference");
        loop {
            let mut children =
                (0..skeleton.joints.len()).filter(|&j| skeleton.joints[j].parent == Some(head));
            match (children.next(), children.next()) {
                (Some(only), None) => head = only,
                _ => break,
            }
        }
        let bind = ffxi_actor::skeleton_instance::pose_world(
            skeleton,
            |_| None,
            RootTransform::identity(),
            &[],
        );
        let (_, head_bind, _) = bind[head].to_scale_rotation_translation();
        let head_axis = head_bind.inverse() * POSE_FORWARD;
        let ground_yaw = |v: Vec3| v.z.atan2(v.x).to_degrees();

        for state in [PoseState::StrafeLeft, PoseState::StrafeRight] {
            // Locked, the target sits about dead ahead of her.
            for target_deg in [0.0_f32, 10.0, -10.0] {
                let yaw = target_deg.to_radians();
                let target = Vec3::new(19.0 * yaw.cos(), -1.4, 19.0 * yaw.sin());
                let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
                actor.locked_on = true;
                let idle_ticks = 90_usize;
                let release_at = idle_ticks + 120;
                let mut worst = 0.0_f32;
                for tick in 0..release_at + 90 {
                    actor.inputs = inputs_for_pose(
                        if (idle_ticks..release_at).contains(&tick) {
                            state
                        } else {
                            PoseState::Idle
                        },
                        false,
                    );
                    advance_actor_pose(
                        &mut actor,
                        DT,
                        crate::look_at_gates::LookState::Aiming,
                        Some(LookAtInput {
                            pose_rotation: Quat::IDENTITY,
                            actor_world: Vec3::ZERO,
                            target_attach_world: target,
                        }),
                        None,
                        false,
                        None,
                    );
                    if tick + 1 < release_at {
                        continue;
                    }
                    let pose = actor.world_pose();
                    let (_, rotation, _) = pose[head].to_scale_rotation_translation();
                    let neck = ffxi_actor::look_bend::attach_frame(
                        pose,
                        skeleton,
                        ffxi_dat::skel::standard_position::NECK,
                    )
                    .expect("Mithra's neck frame");
                    let off = ground_yaw(rotation * head_axis) - ground_yaw(target - neck.origin);
                    worst = worst.max(off.abs());
                }
                assert!(
                    worst <= HEAD_OFF_TARGET_MAX_DEG,
                    "{} with the target at {target_deg} deg: her head turned {worst:.1} deg off it through the stop",
                    state.label()
                );
            }
        }
    }

    /// A stop freezes the locomotion it leaves. The registration that hands a slot from a held gait
    /// clip to idle must carry its outgoing side as a snapshot - `PreviousSide::Frozen` - so nothing
    /// plays after the intent ends: whatever swing a joint had left becomes where the settle starts,
    /// not something more of the gait gets played through it (`stopping_a_held_movement_never_winds_
    /// the_arms_up_after_release`: "MATCH the key frame instead of playing animations"). A live side
    /// here would let the arm finish the cycle's wind-up after release and land forward - the exact
    /// reported error. Re-gaits (movement to movement) keep their live crossfade untouched.
    #[test]
    fn a_stop_freezes_the_gait_it_leaves() {
        let Some(loaded) = load_hume_m() else { return };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.locked_on = true;
        let release_at: u32 = 9;
        for tick in 0..release_at + 2 {
            actor.inputs = inputs_for_pose(
                if tick < release_at {
                    PoseState::StrafeLeft
                } else {
                    PoseState::Idle
                },
                false,
            );
            advance_actor_pose(
                &mut actor,
                1.0,
                crate::look_at_gates::LookState::Aiming,
                Some(LookAtInput {
                    pose_rotation: Quat::IDENTITY,
                    actor_world: Vec3::ZERO,
                    target_attach_world: Vec3::new(0.0, 1.2, 3.0),
                }),
                None,
                false,
                None,
            );
            if tick != release_at {
                continue;
            }
            for (slot, animation) in actor.coordinator.animations.iter().enumerate().take(3) {
                let animator = animation.as_ref().expect("the side step runs every slot");
                assert!(
                    animator.current_animation.as_ref().is_some_and(|c| c
                        .animation
                        .id
                        .as_str()
                        .starts_with("idl")),
                    "slot {slot}: the stop should have installed the idle"
                );
                let transition = animator.transition.as_ref().unwrap_or_else(|| {
                    panic!("slot {slot}: a settled handover should be blending")
                });
                assert!(
                    matches!(
                        transition.previous, ffxi_actor::animation::PreviousSide::Frozen(_)
                    ),
                    "slot {slot}: the held side step kept playing into the stop instead of freezing \
                     at the release tick"
                );
            }
        }
    }

    /// Releasing a held movement settles: while the pose comes to rest, no joint may wind further
    /// from its bind placement than it ever was under the hold's own control or within anything the
    /// two contents themselves reach. Two laws, both measured on Hume M (see constants): a stop must
    /// not start a fresh back-swing after the intent ends - releasing with an arm mid-cycle used to
    /// watch that arm finish the cycle's wind-up first (`prev LIVE` tape rolling through its loop
    /// seam under the fade) before jumping forward into idle: "arms go too far backwards then snap
    /// to idle forward". The handover matches the incoming key frame to the outgoing pose and lets
    /// it settle there instead of playing either animation further.
    #[test]
    fn stopping_a_held_movement_never_winds_the_arms_up_after_release() {
        // Winding past anything both clip contents reach: measured bulges of 6-13 deg mid-blend when
        // the two sides' arm phases disagree; a matched settle stays under 2. Tighter than that is
        // clip-interpolation noise, and the live-playing offender sat far above.
        const ENVELOPE_MARGIN_DEG: f32 = 4.0;
        // Winding past where the joint was at the moment of release while settling toward rest:
        // measured +7 deg spine overshoots when the gait plays on through its wind-up frames; a
        // matched settle must not need to move away from the released pose further than a step.
        const RELEASE_HEADROOM_DEG: f32 = 4.0;

        let Some(loaded) = load_hume_m() else { return };
        let mut bind_pose = Vec::new();
        ffxi_actor::skeleton_instance::pose_world_into(
            &mut bind_pose,
            &mut PoseScratch::default(),
            &loaded.skeleton,
            |_| None as Option<KeyFrameTransform>,
            RootTransform {
                facing_dir: 0.0,
                tilt: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
            &[],
        )
        .unwrap();
        let joints = &loaded.skeleton.joints;
        // Axis-agnostic distance from bind, per joint, parent-relative so the root never counts.
        let dev_from_bind = |pose: &[Mat4], bone: usize| -> Option<f32> {
            let p = joints.get(bone)?.parent?;
            let local = pose[p].inverse() * pose[bone];
            let b = bind_pose[p].inverse() * bind_pose[bone];
            Some(axis_disp(&(b.inverse() * local), &b))
        };

        let scenarios: [(&str, PoseState, &[u32], bool); 4] = [
            ("strafeL", PoseState::StrafeLeft, &[6_u32, 17, 23], true),
            ("run", PoseState::Run, &[12_u32, 18, 30], true),
            ("walk", PoseState::Walk, &[9_u32], false),
            ("run-free", PoseState::Run, &[24_u32], false),
        ];
        let n = joints.len();

        for (label, gait, holds, locked) in scenarios {
            // Steady drives first: the contents' own reach, per joint.
            let mut drive = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            drive.locked_on = locked;
            let mut env_hold = vec![(f32::MIN, f32::MAX); n];
            let mut env_idle = vec![(f32::MIN, f32::MAX); n];
            for tick in 0..96 {
                drive.inputs =
                    inputs_for_pose(if tick < 80 { gait } else { PoseState::Idle }, false);
                advance_actor_pose(
                    &mut drive,
                    1.0,
                    if locked {
                        crate::look_at_gates::LookState::Aiming
                    } else {
                        crate::look_at_gates::LookState::IdleNoTarget
                    },
                    locked.then_some(LookAtInput {
                        pose_rotation: Quat::IDENTITY,
                        actor_world: Vec3::ZERO,
                        target_attach_world: Vec3::new(0.0, 1.2, 3.0),
                    }),
                    None,
                    false,
                    None,
                );
                let pose = drive.world_pose().to_vec();
                for bone in 0..n {
                    let Some(d) = dev_from_bind(&pose, bone) else {
                        continue;
                    };
                    let band = if (60..80).contains(&tick) {
                        &mut env_hold
                    } else if tick >= 89 {
                        &mut env_idle
                    } else {
                        continue;
                    };
                    band[bone].0 = band[bone].0.min(d);
                    band[bone].1 = band[bone].1.max(d);
                }
            }

            let mut violations: Vec<(f32, String)> = Vec::new();
            for release_at in holds {
                let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
                actor.locked_on = locked;
                let mut held_tail_max = vec![0.0f32; n];
                // The window the settling owns: one handover fade plus the released-record glide.
                // Past it the pose is idle's own content, which this law does not speak to.
                let settle_end = *release_at + LOCOMOTION_XFADE_IN as u32 * 2;
                for tick in 0..settle_end + 1 {
                    actor.inputs = inputs_for_pose(
                        if tick < *release_at {
                            gait
                        } else {
                            PoseState::Idle
                        },
                        false,
                    );
                    advance_actor_pose(
                        &mut actor,
                        1.0,
                        if locked {
                            crate::look_at_gates::LookState::Aiming
                        } else {
                            crate::look_at_gates::LookState::IdleNoTarget
                        },
                        locked.then_some(LookAtInput {
                            pose_rotation: Quat::IDENTITY,
                            actor_world: Vec3::ZERO,
                            target_attach_world: Vec3::new(0.0, 1.2, 3.0),
                        }),
                        None,
                        false,
                        None,
                    );
                    let pose = actor.world_pose().to_vec();
                    for bone in 0..n {
                        let Some(d) = dev_from_bind(&pose, bone) else {
                            continue;
                        };
                        // The hold's last ticks: how far the joint already was when intent ended.
                        if (release_at.saturating_sub(2)..*release_at).contains(&tick) {
                            held_tail_max[bone] = held_tail_max[bone].max(d);
                            continue;
                        }
                        if tick < *release_at {
                            continue;
                        }
                        let past_content =
                            d - (env_hold[bone].1.max(env_idle[bone].1) + ENVELOPE_MARGIN_DEG);
                        if past_content > 0.0 {
                            violations.push((past_content, format!("{label} stop {release_at} joint {bone} tick +{}: dev {:.1} (content reach {:.1})", tick - release_at, d, env_hold[bone].1.max(env_idle[bone].1))));
                        }
                        // ...and while the handover is alive, a joint may move toward where idle
                        // itself holds it but no further: fresh swing measured against the released
                        // pose (the gait playing on) sat far past both, and so does any bulge the
                        // blend could sneak between the two poses.
                        if tick - *release_at < LOCOMOTION_XFADE_IN as u32 {
                            let ceiling =
                                held_tail_max[bone].max(env_idle[bone].1) + RELEASE_HEADROOM_DEG;
                            let past_release = d - ceiling;
                            if past_release > 0.0 {
                                violations.push((past_release, format!("{label} stop {release_at} joint {bone} tick +{}: dev {:.1} (held {:.1})", tick - release_at, d, held_tail_max[bone])));
                            }
                        }
                    }
                }
            }
            violations.sort_by(|a, c| c.0.total_cmp(&a.0));
            assert!(
                violations.is_empty(),
                "{label}: {} settling ticks wound a joint past its release or its content; worst:{}",
                violations.len(),
                violations
                    .iter()
                    .take(6)
                    .map(|(_, v)| format!("\n  {v}"))
                    .collect::<String>()
            );
        }
    }

    /// Releasing side step into forward hands over with no snap: across the tick where the locomotion
    /// blend lands and the first frames after it, no bone moves further per tick than the running gait
    /// ever covers alone. The release's blend wiring goes with it — every layer crossfades for exactly
    /// `LOCOMOTION_XFADE_IN`, once, settling inside its own window.
    #[test]
    fn releasing_a_side_step_hands_off_without_a_pose_snap() {
        // The window that holds the landing tick and the frames straight after it.
        const HANDOFF_WATCH_TICKS: u32 = 4;
        // A handover must not swing more than half again what the running gait reaches per tick;
        // shorter blends compress the same pose travel into fewer ticks, so the ratio scales by
        // [`RETAIL_LOCOMOTION_XFADE_IN`]/handover length and any surprise twist still trips it.
        const HANDOFF_POSE_SLEW_RATIO_LIMIT: f32 =
            1.5 * (RETAIL_LOCOMOTION_XFADE_IN / LOCOMOTION_XFADE_IN);

        let Some(loaded) = load_hume_m() else { return };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        let mut previous: Option<Vec<Option<[f32; 4]>>> = None;
        let mut step_pose = |actor: &mut FfxiRenderActor, state| {
            actor.inputs = inputs_for_pose(state, false);
            advance_actor_pose_standalone(actor, 1.0, None);
            let now = rotation_snapshot(actor);
            let delta = previous
                .as_ref()
                .map_or(0.0, |past| max_pose_delta(past, &now));
            previous = Some(now);
            delta
        };

        // The baseline: a running gait ticking alone, no crossfade anywhere near it.
        let mut baseline_slew = 0.0_f32;
        for _ in 0..40 {
            baseline_slew = baseline_slew.max(step_pose(&mut actor, PoseState::Run));
        }

        // Release at several points of the side step's cycle, including a release that cuts across
        // the side step's own entry blend.
        let window = LOCOMOTION_XFADE_IN as u32 + 2;
        for strafe_ticks in [2_u32, 9, 16, 23] {
            for _ in 0..strafe_ticks {
                step_pose(&mut actor, PoseState::StrafeLeft);
            }
            let mut handoff_slew = 0.0_f32;
            for tick in 0..window {
                let delta = step_pose(&mut actor, PoseState::Run);
                if tick >= window - HANDOFF_WATCH_TICKS {
                    handoff_slew = handoff_slew.max(delta);
                }
                if tick == 0 {
                    let blending: Vec<f32> = actor
                        .coordinator
                        .animations
                        .iter()
                        .flatten()
                        .filter_map(|a| a.transition.as_ref())
                        .map(|t| t.transition_duration)
                        .collect();
                    assert!(
                        !blending.is_empty()
                            && blending
                                .iter()
                                .all(|d| *d == LOCOMOTION_XFADE_IN),
                        "every layer the release re-gaits should blend for {LOCOMOTION_XFADE_IN}, got {blending:?}"
                    );
                }
            }
            assert!(
                !actor.coordinator.is_transitioning(),
                "the gait blend outlived its window after {strafe_ticks} ticks of side step"
            );
            assert!(
                handoff_slew <= baseline_slew * HANDOFF_POSE_SLEW_RATIO_LIMIT,
                "the pose swung {handoff_slew:.1} deg/tick across the handoff, {:.2}x the run's own \
                 {baseline_slew:.1}",
                handoff_slew / baseline_slew.max(0.001)
            );
        }
    }

    /// A rig carrying both look-at records the way Hume M authors them (neck on reference 3, chest on reference 7),
    /// standing up `-Y` and facing `+X`: root, hips, spine, chest, neck, head.
    fn look_rig() -> Skeleton {
        use ffxi_dat::skel::{Joint, JointReference, LookAtLimit};
        let joint = |parent: Option<usize>, rise: f32| Joint {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0, -rise, 0.0],
            parent,
        };
        let reference = |index: usize| JointReference {
            index,
            rotation: [0.0; 3],
            position_offset: [0.0; 3],
        };
        let mut references: Vec<JointReference> = (0..=ffxi_dat::skel::standard_position::CHEST)
            .map(|_| reference(0))
            .collect();
        references[ffxi_dat::skel::standard_position::NECK] = reference(4);
        references[ffxi_dat::skel::standard_position::CHEST] = reference(3);
        Skeleton {
            id: DatId::from_str("look"),
            joints: vec![
                joint(None, 0.0),
                joint(Some(0), 1.0),
                joint(Some(1), 0.1),
                joint(Some(2), 0.2),
                joint(Some(3), 0.25),
                joint(Some(4), 0.12),
            ],
            references,
            bounding_boxes: Vec::new(),
            look_at_limits: vec![
                LookAtLimit {
                    x_limit: 0.24,
                    y_limit: 0.16,
                    scale: 0.5,
                },
                LookAtLimit {
                    x_limit: 0.16,
                    y_limit: 0.06,
                    scale: 0.5,
                },
            ],
        }
    }

    /// Stopping a locked side step hands the correction back on the stop's own blend: no record bone is still owed
    /// anything past the tick the coordinator's handover lands, so chest and legs settle together.
    #[test]
    fn a_locked_stop_hands_the_correction_back_on_its_own_blend() {
        const LAND_TOLERANCE_TICKS: i32 = 1;
        const CHEST: usize = 3;
        const NECK: usize = 4;

        let keyed = |id: &[u8; 4], chest_twist: f32| {
            let mut clip = synth_anim(id, 8);
            for joint in 0..6_u32 {
                let rotation = if joint as usize == CHEST {
                    Quat::from_rotation_y(chest_twist).to_array()
                } else {
                    [0.0, 0.0, 0.0, 1.0]
                };
                clip.key_frame_sets.insert(
                    joint,
                    vec![
                        KeyFrameTransform {
                            rotation,
                            ..Default::default()
                        };
                        clip.num_frames
                    ],
                );
            }
            clip
        };
        let loaded = empty_loaded_actor(look_rig(), None);
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.animations = Arc::new(vec![
            keyed(b"idl0", 0.0),
            keyed(b"run0", 0.0),
            keyed(b"mvl0", 0.7),
        ]);

        for _ in 0..(LOCOMOTION_XFADE_IN as u32 + 8) {
            actor.inputs = inputs_for_pose(PoseState::StrafeLeft, false);
            actor.locked_on = true;
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert!(
            !actor.coordinator.is_transitioning(),
            "the side step settled before the stop"
        );

        // Standing again: the lock flag goes with the movement and the side step settles into idle.
        let mut owed_until = None;
        let mut blend_until = None;
        for tick in 1..=(LOCOMOTION_XFADE_IN as i32 + 4) {
            actor.inputs = inputs_for_pose(PoseState::Idle, false);
            actor.locked_on = false;
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            let owed = [CHEST, NECK]
                .iter()
                .any(|&joint| actor.skeleton_authority.owes(joint));
            if owed_until.is_none() && !owed {
                owed_until = Some(tick);
            }
            if blend_until.is_none() && !actor.coordinator.is_transitioning() {
                blend_until = Some(tick);
            }
        }
        let (owed, blend) = match (owed_until, blend_until) {
            (Some(owed), Some(blend)) => (owed, blend),
            _ => panic!("the stop never landed: owed {owed_until:?}, blend {blend_until:?}"),
        };
        assert!(owed > 1, "the correction was dropped in one frame");
        assert!(
            (owed - blend).abs() <= LAND_TOLERANCE_TICKS,
            "the blend landed on tick {blend} but the correction was still owed until tick {owed}"
        );
    }

    /// A side step that ships only an upper-body clip leaves the legs on the gait they were running. The client adds
    /// a motion only to the slots it has a clip in ([`release_uncovered_slots`]), so the legs keep their clip and its playhead through the side
    /// step and back, never dropping to bind or starting over while the upper body steps.
    #[test]
    fn a_side_step_with_no_leg_clip_leaves_the_legs_running() {
        use PoseState::{Run, StrafeRight};
        const LENGTH: usize = 12;
        const LEGS: usize = 0;
        const UPPER_BODY: usize = 1;
        let keyed = |id: &[u8; 4], joint: usize| {
            let mut clip = synth_anim(id, LENGTH);
            clip.key_frame_sets.insert(
                joint as u32,
                vec![ffxi_dat::skel_anim::KeyFrameTransform::default(); clip.num_frames],
            );
            clip
        };
        let clips = vec![
            keyed(b"run0", LEGS),
            keyed(b"run1", UPPER_BODY),
            keyed(b"mvr1", UPPER_BODY),
        ];
        let mut actor = render_actor_with_skeleton_clips(1, clips);
        let length = synth_anim(b"span", LENGTH).length_in_frames();
        let mut legs_frame: Option<f32> = None;
        for (frame, state) in [Run; 4]
            .into_iter()
            .chain([StrafeRight; 6])
            .chain([Run; 4])
            .enumerate()
        {
            actor.inputs = inputs_for_pose(state, false);
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            let clip_in = |slot: usize| {
                actor.coordinator.animations[slot]
                    .as_ref()
                    .and_then(|a| a.current_animation.as_ref())
                    .map(|c| (c.animation.id.as_str().to_string(), c.current_frame))
            };
            let (legs, playhead) = clip_in(LEGS).unwrap_or_else(|| {
                panic!(
                    "frame {frame} ({}): the legs lost their slot",
                    state.label()
                )
            });
            assert_eq!(legs, "run0", "frame {frame} ({})", state.label());
            assert!(
                actor.coordinator.get_joint_transform(LEGS).is_some(),
                "frame {frame}: the legs dropped to bind"
            );
            if let Some(before) = legs_frame {
                let drift = (playhead - before - 1.0).rem_euclid(length);
                assert!(
                    drift.min(length - drift) < 1e-4,
                    "frame {frame}: the legs restarted, {before} -> {playhead}"
                );
            }
            legs_frame = Some(playhead);
            if state == StrafeRight {
                assert_eq!(clip_in(UPPER_BODY).map(|c| c.0).as_deref(), Some("mvr1"));
            }
        }
    }

    /// A request that covers the legs drops a played-out one-shot from a body slot it leaves out; one that does
    /// not cover the legs leaves every body slot alone, and a running loop always stays. Slots past the body
    /// clear whenever a selection leaves them out. A slot already holding the clip asked for keeps it running,
    /// unless it is a one-shot that has played out.
    #[test]
    fn only_a_request_covering_the_legs_drops_a_played_out_one_shot() {
        let looping = LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: false,
        };
        let once = LoopParams {
            num_loops: Some(1),
            ..looping
        };
        let mut coordinator = SkeletonAnimationCoordinator::new();
        let mut registered = [None; 8];
        for (id, params) in [(b"run1", looping), (b"atk2", once), (b"fac4", looping)] {
            let clip = synth_anim(id, 2);
            registered[clip.id.final_digit().unwrap() as usize] = Some((clip.id, false));
            coordinator.register_animation(clip, params, None, |_| true);
        }
        coordinator.update(5.0);
        assert!(coordinator.holds_finished_one_shot(2));
        let book = |slot: usize| registered[slot].unwrap();
        assert!(
            !slot_keeps_clip(&coordinator, &registered, 2, book(2)),
            "a played-out one-shot asked for again plays again"
        );
        assert!(slot_keeps_clip(&coordinator, &registered, 1, book(1)));

        release_uncovered_slots(&mut coordinator, &mut registered, 1 << 1, false);
        assert!(coordinator.animations[2].is_some() && registered[2].is_some());
        assert!(coordinator.animations[4].is_none() && registered[4].is_none());

        release_uncovered_slots(&mut coordinator, &mut registered, 1 << 0, false);
        assert!(coordinator.animations[2].is_none() && registered[2].is_none());
        assert!(coordinator.animations[1].is_some() && registered[1].is_some());
    }

    /// Stopping into a battle idle that ships legs and upper body but no waist clip: the waist the run left
    /// looping is let go, where a travelling selection that leaves it out keeps it running.
    #[test]
    fn an_idle_selection_lets_go_of_the_body_slots_it_leaves_out() {
        const WAIST: usize = 2;
        let looping = LoopParams {
            loop_duration: None,
            num_loops: None,
            low_priority: false,
        };
        let running = || {
            let mut coordinator = SkeletonAnimationCoordinator::new();
            let mut registered = [None; 8];
            for id in [b"run0", b"run1", b"run2"] {
                let clip = synth_anim(id, 2);
                registered[clip.id.final_digit().unwrap() as usize] = Some((clip.id, false));
                coordinator.register_animation(clip, looping, None, |_| true);
            }
            (coordinator, registered)
        };
        let legs_and_upper_body = (1 << 0) | (1 << 1);

        let (mut coordinator, mut registered) = running();
        release_uncovered_slots(
            &mut coordinator,
            &mut registered,
            legs_and_upper_body,
            false,
        );
        assert!(
            coordinator.animations[WAIST].is_some() && registered[WAIST].is_some(),
            "travelling, the waist keeps running"
        );

        let (mut coordinator, mut registered) = running();
        release_uncovered_slots(&mut coordinator, &mut registered, legs_and_upper_body, true);
        assert!(
            coordinator.animations[WAIST].is_none() && registered[WAIST].is_none(),
            "standing in the battle idle, the waist stops"
        );
        assert!(coordinator.animations[0].is_some() && coordinator.animations[1].is_some());
    }

    /// Body bones must remain nondegenerate while the stowed ranged branch can collapse.
    #[test]
    fn strafing_while_engaged_preserves_body_bones() {
        let Some(loaded) = load_hume_m() else { return };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        let step = 0.5_f32;

        // Idle first, then engaged strafing with the bucket flipping every few frames (holding A or D in lock does
        // exactly that to the heading), finishing on a long steady hold so no collapse can hide inside a fade.
        let mut script: Vec<(PoseState, bool)> = Vec::new();
        for _ in 0..8 {
            script.push((PoseState::Idle, false));
        }
        for _ in 0..4 {
            script.push((PoseState::Idle, true));
        }
        let mut phase = PoseState::StrafeLeft;
        for frame in 0..48 {
            if frame % 6 == 0 {
                phase = match phase {
                    PoseState::StrafeLeft => PoseState::StrafeRight,
                    _ => PoseState::StrafeLeft,
                };
            }
            script.push((phase, true));
        }
        for _ in 0..40 {
            script.push((PoseState::StrafeLeft, true));
        }

        let mut best: Vec<f32> = Vec::new();
        let mut saw_strafe_clip = false;
        for (i, (st, eng)) in script.iter().enumerate() {
            actor.inputs = inputs_for_pose(*st, *eng);
            advance_engage(
                &mut actor.engage,
                *eng,
                actor.engage_routines,
                &actor.routines,
                &actor.battle_clips,
                &actor.animations,
                step,
            );
            advance_actor_pose(
                &mut actor,
                step,
                crate::look_at_gates::look_state_of(true, false),
                None,
                None,
                false,
                None,
            );

            // Exercise both strafe families, including their transitions.
            if actor.coordinator.animations.iter().flatten().any(|a| {
                a.current_animation.as_ref().is_some_and(|c| {
                    let id = c.animation.id.as_str();
                    id.starts_with("mvl") || id.starts_with("mvr")
                })
            }) {
                saw_strafe_clip = true;
            }

            let scales: Vec<f32> = actor
                .world_pose()
                .iter()
                .map(|m| (m.x_axis.length() + m.y_axis.length() + m.z_axis.length()) / 3.0)
                .collect();
            if best.len() != scales.len() {
                best = vec![0.0; scales.len()];
            }

            for joint in 0..scales.len() {
                // The installed Hume ranged subtree intentionally collapses while stowed.
                if (89..=93).contains(&joint) {
                    continue;
                }
                let prior_best = best[joint];
                if prior_best > 0.5 && scales[joint] < 1e-4 {
                    panic!(
                        "frame {} ({} engaged={eng}): joint {joint} collapsed to {:.6} after reaching {:.3} in this run",
                        i,
                        st.label(),
                        scales[joint],
                        prior_best,
                    );
                }
                best[joint] = prior_best.max(scales[joint]);
            }
        }
        assert!(
            saw_strafe_clip,
            "no mvl?/mvr? clip ever ran, so this script never exercised the bone that collapsed"
        );
    }

    #[test]
    fn installed_idle_and_run_suppress_ranged_meshes_without_collapsing_the_body() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        if !root.profile().name().starts_with("retail-2026") {
            return;
        }
        let dll = main_dll_for_root(root.root()).expect("qualified install has its model table");
        for model in [40, 143, 27, 56] {
            let ranged = crate::look_resolver::equipment_dat_id(&dll, 8, model, 1).unwrap();
            let mut equipment = default_pc_equipment(&dll, 1);
            equipment.push(ranged);
            let loaded = load_pc(&root, 1, false, &equipment, None, None, None).unwrap();
            assert!(loaded.skeleton.joints.len() > 93);
            assert!(
                loaded
                    .skel_meshes
                    .iter()
                    .flat_map(|mesh| &mesh.meshes)
                    .flat_map(|mesh| &mesh.vertices)
                    .any(|v| {
                        (v.joint0_weight > 0.0 && (89..=93).contains(&v.joint_index0))
                            || (v.joint0_weight < 1.0 && (89..=93).contains(&v.joint_index1))
                    }),
                "model {model} has no ranged skinning influence"
            );
            for state in [PoseState::Idle, PoseState::Run] {
                let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
                actor.inputs = inputs_for_pose(state, false);
                for _ in 0..8 {
                    advance_actor_pose_standalone(&mut actor, 0.25, None);
                    let pose = actor.world_pose();
                    assert_eq!(pose.len(), loaded.skeleton.joints.len());
                    for (joint, matrix) in pose.iter().enumerate() {
                        assert!(matrix.is_finite(), "model {model}, joint {joint}");
                        let basis = matrix.x_axis.length()
                            + matrix.y_axis.length()
                            + matrix.z_axis.length();
                        // Joints 89-93 are the Hume ranged branch; docs/ranged-weapon-scale-observations.json
                        // records its original collapse in these clips.
                        if (89..=93).contains(&joint) {
                            assert!(basis < 1e-5, "model {model}, joint {joint}: {basis}");
                        } else {
                            assert!(basis > 1e-4, "body collapsed: model {model}, joint {joint}");
                        }
                    }
                }
            }
        }
    }

    /// A weapon's Info standard-joint byte is only worth re-parenting if the mesh hangs off the joint it
    /// names; otherwise the override moves an empty subtree and the held mesh still rides the pelvis chain.
    /// Pins the measured byte->joint table, and sweeps every main-hand model this install resolves for Hume M
    /// to check each mesh's bound bones against that handle's ancestor chain. The sweep also pins its own
    /// exception set, so a new escape (or a fix) fails loudly instead of being absorbed.
    #[test]
    fn every_held_weapon_mesh_hangs_off_the_joint_its_info_byte_names() {
        use crate::look_resolver::equipment_dat_id;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");

        const MAIN_HAND_SLOT: u8 = 6;
        /// `(Info standard-joint byte, joint it names in the Hume M skeleton)`, measured over every
        /// main-hand model this install resolves.
        const MEASURED_HANDLES: [(u8, usize); 9] = [
            (0x70, 3),
            (0x71, 4),
            (0x72, 6),
            (0x73, 7),
            (0x74, 9),
            (0x75, 11),
            (0x76, 12),
            (0x77, 14),
            (0x78, 16),
        ];
        /// Highest slot-6 model id resolved on this install (measured); ids above it return nothing.
        const SWEPT_MODEL_IDS: u16 = 24;
        /// Slot-6 model id 18 names joint 12 while its skel_mesh binds bone 15, which hangs off joint 14,
        /// so the re-parent cannot follow that mesh. Pinned as a defect of this install's pairing, not of
        /// the law. Named closer: identify what slot-6 id 18 is here and whether the reference client (unverified) pairs it with a
        /// different handle or skeleton.
        const UNMATCHED_MODEL_IDS: [u16; 1] = [18];

        let loaded = load_pc(&root, HUME_M, false, &[], None, None, None).expect("bare Hume M");
        let sk = &loaded.skeleton;
        for (byte, joint) in MEASURED_HANDLES {
            assert_eq!(
                sk.reference_at(usize::from(byte)).map(|r| r.index),
                Some(joint),
                "Info byte {byte:#x} does not name Hume M joint {joint}"
            );
        }
        let ancestors_of = |joint: usize| -> Vec<usize> {
            let mut chain = vec![joint];
            let mut next = sk.joints[joint].parent;
            while let Some(p) = next {
                chain.push(p);
                next = sk.joints[p].parent;
            }
            chain
        };

        let mut swept = 0u16;
        let mut unmatched: Vec<u16> = Vec::new();
        for model_id in 0..=SWEPT_MODEL_IDS {
            let Some(dat) = equipment_dat_id(&dll, MAIN_HAND_SLOT, model_id, HUME_M) else {
                continue;
            };
            let Some(bytes) = read_dat(&root, dat) else {
                continue;
            };
            let dir = ResourceDir::from_bytes(bytes);
            let mut anchors: Vec<usize> = dir
                .collect_skel_meshes()
                .iter()
                .flat_map(|m| m.meshes.iter())
                .flat_map(|b| b.vertices.iter().map(|v| v.joint_index0 as usize))
                .collect();
            anchors.sort_unstable();
            anchors.dedup();
            // Models with no skinned mesh carry the byte but bind nothing (measured ids 0, 19, 20, 21).
            if anchors.is_empty() {
                continue;
            }
            swept += 1;
            let handle = dir
                .merged_cib()
                .and_then(|c| c.standard_joint)
                .and_then(|slot| sk.reference_at(usize::from(slot)))
                .map(|r| r.index);
            let outside: Vec<usize> = match handle {
                Some(h) => anchors
                    .iter()
                    .filter(|a| !ancestors_of(**a).contains(&h))
                    .copied()
                    .collect(),
                None => anchors.clone(),
            };
            if !outside.is_empty() {
                unmatched.push(model_id);
                assert!(
                    UNMATCHED_MODEL_IDS.contains(&model_id),
                    "slot-6 model {model_id} binds bone(s) {outside:?} outside its Info handle {handle:?}; \
                     every other swept model's mesh hangs off the joint its own byte names"
                );
            }
        }
        assert!(
            swept >= 20,
            "only {swept} slot-6 models have a skinned mesh, so this sweep proves nothing"
        );
        assert_eq!(
            unmatched, UNMATCHED_MODEL_IDS,
            "the set of main-hand models whose mesh escapes its Info-named handle changed"
        );
    }

    /// Same containment law swept over every playable look race (HumeM=1..Galka=8), because the re-parent is
    /// applied to any PC skeleton and one install-wide pairing is bad in a way this pins. Two facts the sweep
    /// pinned, both measured on this install:
    ///   - Slot-6 model id 18 escapes the law on every race except 7 (Mithra): its mesh binds a bone outside the
    ///     joint its Info byte names, and on Elvaan-male (race 3) that bone is the root. Elvaan-female (race 4)
    ///     additionally fails for model id 1, whose mesh also binds the root.
    ///   - Weapon handles are NOT parented under joint 2 on every rig: races 1,2,4,5,6,7,8 have them there (all
    ///     but the exceptions above), but Elvaan-male (race 3) has zero of its 44 weapon handles under joint 2.
    ///     So "every weapon chain inherits the strafe pelvis swing" is a Hume-class fact, not an engine-wide one.
    #[test]
    fn every_pc_race_hangs_its_weapon_mesh_off_the_joint_its_info_byte_names() {
        use crate::look_resolver::equipment_dat_id;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        const MAIN_HAND_SLOT: u8 = 6;
        /// `(race, model id)` measured on this install where the mesh is bound outside its Info-named handle.
        const MEASURED_ESCAPES: [(u8, u16); 8] = [
            (1, 18),
            (2, 18),
            (3, 18),
            (4, 1),
            (4, 18),
            (5, 18),
            (6, 18),
            (8, 18),
        ];
        /// Highest slot-6 model id any race resolves (measured); ids past it return nothing.
        const SWEPT_MODEL_IDS: u16 = 47;

        let mut swept_total = 0usize;
        for race in 1..=8u8 {
            let loaded =
                load_pc(&root, race, false, &[], None, None, None).expect("bare PC skeleton");
            let sk = &loaded.skeleton;
            let is_under = |mut joint: usize, ancestor: usize| -> bool {
                while joint != ancestor {
                    match sk.joints[joint].parent {
                        Some(p) => joint = p,
                        None => return false,
                    }
                }
                true
            };
            let mut escapes: Vec<u16> = Vec::new();
            for model_id in 0..=SWEPT_MODEL_IDS {
                let Some(dat) = equipment_dat_id(&dll, MAIN_HAND_SLOT, model_id, race) else {
                    continue;
                };
                let Some(bytes) = read_dat(&root, dat) else {
                    continue;
                };
                let dir = ResourceDir::from_bytes(bytes);
                let mut anchors: Vec<usize> = dir
                    .collect_skel_meshes()
                    .iter()
                    .flat_map(|m| m.meshes.iter())
                    .flat_map(|b| b.vertices.iter().map(|v| v.joint_index0 as usize))
                    .collect();
                anchors.sort_unstable();
                anchors.dedup();
                if anchors.is_empty() {
                    continue;
                }
                swept_total += 1;
                let Some(handle) = dir
                    .merged_cib()
                    .and_then(|c| c.standard_joint)
                    .and_then(|slot| sk.reference_at(usize::from(slot)))
                    .map(|r| r.index)
                else {
                    escapes.push(model_id);
                    continue;
                };
                if !anchors.iter().all(|a| is_under(*a, handle)) {
                    escapes.push(model_id);
                }
            }
            let mut expected: Vec<u16> = MEASURED_ESCAPES
                .iter()
                .filter(|(r, _)| *r == race)
                .map(|(_, m)| *m)
                .collect();
            expected.sort_unstable();
            assert_eq!(
                escapes, expected,
                "race {race}: main-hand models whose mesh escapes its Info-named handle changed"
            );
        }
        assert!(
            swept_total >= 8 * 40,
            "only {swept_total} weapon meshes swept across all races, so this proves nothing"
        );
    }

    /// A held weapon mesh has no transform of its own: every vertex binds to one skeleton bone, and that
    /// anchor joint authors no bind pose at all (measured zero-transform set on the Hume M rig: 2, 5, 8,
    /// 10, 13, 15, 17, 19, 22, 27). A frame with no keyer on an anchor leaves the held mesh wherever its
    /// parent chain happens to stand, so which motion blocks got loaded decides whether a drawn weapon has
    /// any authored writer. FFXiMain picks those blocks from each hand's own animation-type byte
    /// (research/xim poc/Model.kt PcModel.getMainBattleAnimationDirectory / getSubBattleAnimationDirectory /
    /// getSkirtBattleAnimationResource), which is what [`combat_stance::BattleMotionBlocks::resolve`] ports - of
    /// which only the main-hand stance block may join the body's motion pool, because a second member of an id
    /// family becomes a simultaneous layer rather than a variant.
    /// Pins each main-hand model's anchor joint, how many loaded clips key it on this install, and that the
    /// battle-stance id family has exactly its two shipped members. A pinned count is measured reality, not an
    /// endorsement: dagger model 2 (anchor joint 10) has no writer in any race-wide or stance clip at all, so while
    /// *unengaged* it stands wherever its chain happens to be; while display-engaged the weapon-handle re-parent
    /// supplies its transform instead ([`weapon_handle_overrides`], pinned by
    /// `an_engaged_pc_holds_its_weapon_on_the_hand_not_on_its_own_chain`). A third family member would pose two battle
    /// stances at once and pull the mesh off its hand.
    #[test]
    fn weapon_anchor_writers_follow_the_battle_motion_block_law() {
        use crate::look_resolver::equipment_dat_id;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        const HUME_M: u8 = 1;
        const MAIN_HAND_SLOT: u8 = 6;

        /// One main-hand model id, the joint its mesh is bound to, and how many loaded clips key that joint.
        struct HeldWeapon {
            model_id: u16,
            anchor: usize,
            writers: usize,
        }
        const PINNED: [HeldWeapon; 9] = [
            HeldWeapon {
                model_id: 1,
                anchor: 3,
                writers: 125,
            },
            // The dagger-family anchor has no authored writer in either the race-wide block or its own stance
            // block on this install, so only the engaged handle re-parent gives it a transform.
            HeldWeapon {
                model_id: 2,
                anchor: 10,
                writers: 0,
            },
            HeldWeapon {
                model_id: 4,
                anchor: 5,
                writers: 7,
            },
            HeldWeapon {
                model_id: 5,
                anchor: 5,
                writers: 7,
            },
            HeldWeapon {
                model_id: 9,
                anchor: 6,
                writers: 117,
            },
            HeldWeapon {
                model_id: 10,
                anchor: 15,
                writers: 94,
            },
            HeldWeapon {
                model_id: 11,
                anchor: 13,
                writers: 97,
            },
            HeldWeapon {
                model_id: 12,
                anchor: 13,
                writers: 97,
            },
            HeldWeapon {
                model_id: 13,
                anchor: 8,
                writers: 29,
            },
        ];

        for pinned in PINNED.iter() {
            let Some(main) = equipment_dat_id(&dll, MAIN_HAND_SLOT, pinned.model_id, HUME_M) else {
                continue;
            };
            let mut bound = Vec::new();
            for mesh in
                ResourceDir::from_bytes(read_dat(&root, main).unwrap()).collect_skel_meshes()
            {
                for buffer in &mesh.meshes {
                    for v in &buffer.vertices {
                        let joint = v.joint_index0 as usize;
                        if !bound.contains(&joint) {
                            bound.push(joint);
                        }
                    }
                }
            }
            assert_eq!(
                bound,
                vec![pinned.anchor],
                "model {} binds its mesh to a different joint than measured",
                pinned.model_id
            );

            let equipment = [main]
                .into_iter()
                .chain((1u8..=5).filter_map(|slot| equipment_dat_id(&dll, slot, 0, HUME_M)))
                .collect::<Vec<_>>();
            let loaded = load_pc(&root, HUME_M, false, &equipment, None, Some(main), None)
                .expect("load Hume M with an equipped weapon");

            let keyed = loaded
                .animations
                .iter()
                .chain(loaded.battle_clips.iter())
                // The `/sitchair` clips load with every PC and play only while seated.
                .filter(|c| {
                    !["ci0", "ci1", "ci2"]
                        .iter()
                        .any(|p| c.id.as_str().starts_with(p))
                })
                .filter(|c| {
                    ffxi_actor::channel_sampling::initially_admits(
                        c,
                        pinned.anchor as u32,
                        c.id.final_digit().unwrap_or(0) as usize,
                    )
                })
                .count();
            let mut stance: Vec<String> = loaded
                .battle_clips
                .iter()
                .filter(|c| c.id.as_str().starts_with("btl"))
                .map(|c| c.id.as_str().to_string())
                .collect();
            stance.sort();
            assert_eq!(
                keyed, pinned.writers,
                "model {} anchor {}: {} loaded clips key it, pinned {}",
                pinned.model_id, pinned.anchor, keyed, pinned.writers
            );
            // One member per slot: pose_clip_matches registers every clip matching a parameterized id as a
            // simultaneous layer, so a second `btl?` on a slot poses two stances at once. The waist block's
            // `btl2` is the waist slot's own member.
            assert!(
                stance == ["btl0", "btl1"] || stance == ["btl0", "btl1", "btl2"],
                "model {} resolved a second battle-stance family member: {stance:?}",
                pinned.model_id
            );
        }
    }

    /// A body with waist motion also loads the waist-slot companions of the action animation
    /// files, so a chair and a cast move all three layers.
    #[test]
    fn a_body_with_waist_motion_loads_the_action_companions() {
        use crate::look_resolver::equipment_dat_id;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        const HUME_M: u8 = 1;
        const BODY_SLOT: u8 = 2;
        let body = (1u16..512)
            .filter_map(|model| equipment_dat_id(&dll, BODY_SLOT, model, HUME_M))
            .find(|&file| {
                read_dat(&root, file)
                    .and_then(|bytes| ResourceDir::from_bytes(bytes).merged_cib())
                    .is_some_and(|cib| cib.body_armour_waist == 1)
            })
            .expect("a body with waist byte 1");
        let load = |body: Option<u32>| {
            load_pc(&root, HUME_M, false, &[], body, None, None).expect("load Hume M")
        };
        let has =
            |actor: &LoadedActor, id: &str| actor.animations.iter().any(|c| c.id.as_str() == id);

        let skirted = load(Some(body));
        assert!(has(&skirted, "fh02"), "the cast's waist clip");
        assert!(has(&skirted, "ci02"), "the chair's waist clip");
        let bare = load(None);
        assert!(!has(&bare, "fh02") && !has(&bare, "ci02"));
    }

    /// A dual wielder with main motion class 0 takes its main swing from the dual-wield block, whose
    /// `ar?` motions the waist block completes with `ar?2`. The race block names its swings `at??`.
    #[test]
    fn a_class_zero_dual_wielder_loads_the_dual_wield_main_block() {
        use crate::look_resolver::equipment_dat_id;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        const HUME_M: u8 = 1;
        const MAIN_HAND_SLOT: u8 = 6;
        let weapon = (1u16..512)
            .filter_map(|model| equipment_dat_id(&dll, MAIN_HAND_SLOT, model, HUME_M))
            .find(|&file| {
                read_dat(&root, file)
                    .and_then(|bytes| ResourceDir::from_bytes(bytes).merged_cib())
                    .is_some_and(|cib| cib.motion_index == 0)
            })
            .expect("a main-hand weapon of motion class 0");
        let equipment: Vec<u32> = (1u8..=5)
            .filter_map(|slot| equipment_dat_id(&dll, slot, 0, HUME_M))
            .collect();
        let loaded = load_pc(
            &root,
            HUME_M,
            false,
            &equipment,
            None,
            Some(weapon),
            Some(weapon),
        )
        .expect("load Hume M with a weapon in each hand");

        let has = |id: &str| loaded.battle_clips.iter().any(|c| c.id.as_str() == id);
        assert!(has("ar01"), "the dual-wield main block's swing");
        assert!(has("ar02"), "its waist-slot clip");
    }

    /// The rig carries two parallel attach chains for held weapons, and the last letter/digit of a clip's
    /// id says which one it drives. A dagger (model 2) binds every vertex to joint 10, whose chain is
    /// 2 -> 9 -> 10 with all three authored at zero offset; `btl1`/`mvl1`-style ids key joint 9, while the
    /// matching `btl0`/`mvl0`-style ids key joint 2 and never touch 9. Pinned because it is what makes a
    /// held mesh move at all: nothing in the loaded pool writes joint 10 directly (measured above), so the
    /// weapon follows whichever attach chain the registered clip happens to drive - and registering both
    /// variants of one id family at once puts two motions on two chains, which is a fight over the hand.
    /// Superseded while display-engaged: there the handle joint takes the hand's transform outright
    /// ([`weapon_handle_overrides`]), so keyed-ness of these chains no longer decides where the mesh stands.
    #[test]
    fn held_weapons_follow_an_attach_chain_that_the_clip_id_selects() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        const HUME_M: u8 = 1;
        let dagger =
            crate::look_resolver::equipment_dat_id(&dll, 6, 2, HUME_M).expect("dagger model 2");
        let equipment: Vec<u32> = (1u8..=5)
            .filter_map(|slot| crate::look_resolver::equipment_dat_id(&dll, slot, 0, HUME_M))
            .collect();
        let loaded = load_pc(&root, HUME_M, false, &equipment, None, Some(dagger), None)
            .expect("load Hume M with an equipped dagger");

        let clips = || loaded.animations.iter().chain(loaded.battle_clips.iter());
        let present = |id: &str| clips().any(|c| c.id.as_str() == id);
        let keys = |id: &str, joint: usize| {
            clips().filter(|c| c.id.as_str() == id).any(|c| {
                ffxi_actor::channel_sampling::initially_admits(
                    c,
                    joint as u32,
                    c.id.final_digit().unwrap_or(0) as usize,
                )
            })
        };

        assert_eq!(loaded.skeleton.joints[10].parent, Some(9));
        assert_eq!(loaded.skeleton.joints[9].parent, Some(2));
        // Joint 2 and the anchor itself are authored at zero, so the anchor sits exactly where its parent
        // puts it: the chain contributes one torso-height offset (joint 9) and nothing else. Everything that
        // actually parks a weapon in a hand is motion.
        let near = |j: usize, want: [f32; 3]| {
            let got = loaded.skeleton.joints[j].translation;
            (0..3).all(|k| (got[k] - want[k]).abs() < 1e-4)
        };
        assert!(near(2, [0.0; 3]), "joint 2 authors no offset");
        assert!(
            near(9, [0.0, 1.052848, 0.04654]),
            "joint 9's authored offset is the chain's only reach: {:?}",
            loaded.skeleton.joints[9].translation
        );
        assert!(
            near(10, [0.0; 3]),
            "the weapon anchor itself authors no offset"
        );

        for id in ["btl0", "btl1", "mvl0", "mvl1"] {
            assert!(present(id), "{id} should be loaded for Hume M");
        }
        assert!(
            keys("btl1", 9) && keys("mvl1", 9),
            "digit-1 ids drive the chain that holds the weapon (joint 9)"
        );
        assert!(
            !keys("btl0", 9) && !keys("mvl0", 9),
            "digit-0 ids must not reach joint 9"
        );
        assert!(
            keys("btl0", 2) && keys("mvl0", 2),
            "digit-0 ids drive the other chain (joint 2)"
        );
    }

    #[test]
    fn casual_set_excludes_battle_clips_and_run_differs() {
        let Some(actor) = load_hume_m() else { return };
        let casual: Vec<String> = actor
            .all_animations()
            .iter()
            .map(|a| a.id.as_str())
            .collect();
        let battle: Vec<String> = actor
            .all_battle_clips()
            .iter()
            .map(|a| a.id.as_str())
            .collect();

        assert!(
            casual.contains(&"run1".to_string()),
            "casual set has casual run1 (got {casual:?})"
        );
        assert!(
            !casual.iter().any(|s| s.starts_with("btl")),
            "casual set must exclude battle idle (got {casual:?})"
        );
        assert!(
            !casual.iter().any(|s| s.starts_with("at0")),
            "casual set must exclude swings (got {casual:?})"
        );

        assert!(
            battle.iter().any(|s| s.starts_with("btl")),
            "battle overlay has btl"
        );
        assert!(
            battle.contains(&"run1".to_string()),
            "battle overlay has drawn-stance run1"
        );

        let run1 =
            |set: &[SkeletonAnimation]| set.iter().find(|a| a.id.as_str() == "run1").cloned();
        let c = run1(&actor.all_animations()).unwrap();
        let b = run1(&actor.all_battle_clips()).unwrap();
        assert!(
            c.num_frames != b.num_frames
                || c.key_frame_duration != b.key_frame_duration
                || c.key_frame_sets.len() != b.key_frame_sets.len()
                || c.channel_markers != b.channel_markers,
            "casual run1 must be a distinct clip from the battle run1"
        );
    }

    /// The past chocobo is a chocobo like the yellow race config, with its own body. Self-skips
    /// without a retail install.
    #[test]
    fn the_past_chocobo_file_loads_as_a_chocobo_with_its_own_body() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let race = chocobo_race_for_colour(kuluu_snapshot::ChocoboColour::Yellow);
        let past = load_mount_file(&root, race, PAST_CHOCOBO_FILE_ID).expect("past chocobo");
        let yellow = load_mount_race(&root, race, RIDDEN_CHOCOBO_MODELS).expect("yellow chocobo");
        assert_eq!(past.chocobo_race, Some(race));
        assert!(past.cib.is_none());
        assert_eq!(past.skel_meshes.len(), 5);
        for clip in ["chi", "run", "wlk"] {
            let has = |actor: &LoadedActor| {
                actor
                    .animations
                    .iter()
                    .any(|a| a.id.as_str().starts_with(clip))
            };
            assert!(has(&past) && has(&yellow), "both ship {clip}?");
        }
    }

    /// Pins the whole ridden-chocobo model path against the real DAT: the
    /// FFXiMain race table entry, its body parts, and the `chi?` seat clip the
    /// rider needs. Self-skips without a retail install.
    #[test]
    fn chocobo_mount_race_loads_with_a_seat_clip() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let race = chocobo_race_for_colour(kuluu_snapshot::ChocoboColour::Yellow);
        let actor = load_mount_race(&root, race, RIDDEN_CHOCOBO_MODELS)
            .expect("yellow chocobo race config");
        assert!(
            !actor.skel_meshes.is_empty(),
            "the race config ships no meshes of its own; the body comes from the \
             equipment table and an empty result means that lookup broke"
        );
        assert!(
            actor
                .animations
                .iter()
                .any(|a| a.id.as_str().starts_with("chi")),
            "the mount's carrying pose is chi?; got {:?}",
            actor
                .animations
                .iter()
                .map(|a| a.id.as_str())
                .collect::<Vec<_>>()
        );
        // Every colour is its own race config, so they must not collide.
        let black = chocobo_race_for_colour(kuluu_snapshot::ChocoboColour::Black);
        assert_ne!(race, black);
        assert!(
            load_mount_race(&root, black, RIDDEN_CHOCOBO_MODELS).is_ok(),
            "black chocobo race config"
        );
    }

    /// A chocobo race skeleton leaves the whole per-race saddle block pointing
    /// at joint 0 with a zero offset, so attaching a rider to it would drop him
    /// to the ground. Self-skips without a retail install.
    #[test]
    fn chocobo_race_skeletons_define_no_saddle_joints() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let race = chocobo_race_for_colour(kuluu_snapshot::ChocoboColour::Yellow);
        let actor = load_mount_race(&root, race, RIDDEN_CHOCOBO_MODELS)
            .expect("yellow chocobo race config");
        let pose = pose_world(
            &actor.skeleton,
            |_| None,
            ffxi_actor::skeleton_instance::RootTransform::identity(),
            &[],
        );
        for rider_race in 1..=8u8 {
            let joint = saddle_joint_index(rider_race).expect("playable race");
            assert_eq!(
                standard_joint_world_position(&pose, &actor.skeleton, joint),
                Some(Vec3::ZERO),
                "std {joint} is unexpectedly a real saddle joint; reading the \
                 spine instead would then be discarding real data"
            );
        }
    }

    /// The hip heights the reference draws on a chocobo, unscaled: 2.30 for a
    /// Galka and 1.70 for a female Tarutaru at idle (measured h 2.21 and 1.47
    /// at race scales 0.96 and 0.87). Self-skips without a retail install.
    #[test]
    fn a_chocobo_riders_own_clip_seats_the_hip() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for (race, height) in [(8u8, 2.29_f32), (6, 1.69)] {
            let rider = load_pc(&root, race, true, &[], None, None, None).expect("load rider");
            assert_eq!(
                mount_seat_local(&[], &rider.skeleton, race, true),
                None,
                "a chocobo must not override the rider's hip"
            );
            let seat_clips: Vec<SkeletonAnimation> = rider
                .animations
                .iter()
                .filter(|c| c.id.parameterized_match(&DatId::from_str("chi?")))
                .cloned()
                .collect();
            let pose = pose_world(
                &rider.skeleton,
                |joint| {
                    seat_clips
                        .iter()
                        .find_map(|c| c.get_joint_transform(joint as u32, 0.0))
                },
                ffxi_actor::skeleton_instance::RootTransform::identity(),
                &[],
            );
            let hip = pose[ffxi_actor::skeleton_instance::HIP_JOINT]
                .w_axis
                .truncate();
            assert!(
                (-hip.y - height).abs() < 0.03,
                "race {race}: hip height {} is not {height}",
                -hip.y
            );
        }
    }

    /// The rider's seat clips live in a DAT that is only loaded while mounted.
    #[test]
    fn mounted_rider_gains_the_seat_clip_an_unmounted_one_lacks() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let has_chi = |mounted: bool| {
            load_pc(&root, 1, mounted, &[], None, None, None)
                .expect("load Hume M")
                .animations
                .iter()
                .any(|a| a.id.as_str().starts_with("chi"))
        };
        assert!(has_chi(true), "a rider must have chi? to sit on a chocobo");
        let rider = load_pc(&root, 1, true, &[], None, None, None).expect("load Hume M");
        assert_eq!(
            routine_motion_clip(
                &rider.routines,
                &rider.rejected_routines,
                DatId::from_str("coff")
            ),
            Some(DatId::from_str("ch1?")),
            "a rider's dismount routine must be the chocobo one, which starts on ch1?"
        );
        assert!(
            rider
                .mount_dismount
                .as_ref()
                .expect("the other mounts have their own dismount")
                .stages
                .iter()
                .any(|timed| timed.stage.kind == ffxi_dat::scheduler::StageKind::ActorFadeOnCaster),
            "a dismount from another mount fades the rider in"
        );
        assert!(
            rider
                .animations
                .iter()
                .any(|a| a.id.as_str().starts_with("ch1")),
            "the dismount clip ships with the chocobo DAT"
        );
        assert!(
            !has_chi(false),
            "the seat clips must not be paid for by every PC on foot"
        );
    }

    #[test]
    fn engaged_idle_differs_from_casual_idle() {
        let Some(actor) = load_hume_m() else { return };
        let idle = resolved_clip_ids(&actor, &inputs_for_pose(PoseState::Idle, false));
        let battle = resolved_clip_ids(&actor, &inputs_for_pose(PoseState::Idle, true));
        assert_ne!(idle, battle, "engaged idle must switch idl?->btl?");
        assert!(
            idle.iter().any(|s| s.starts_with("idl")),
            "casual idle = idl? (got {idle:?})"
        );
        assert!(
            battle.iter().any(|s| s.starts_with("btl")),
            "engaged idle = btl? (got {battle:?})"
        );
    }

    #[test]
    fn walk_differs_from_run() {
        let Some(actor) = load_hume_m() else { return };
        let run = resolved_clip_ids(&actor, &inputs_for_pose(PoseState::Run, false));
        let walk = resolved_clip_ids(&actor, &inputs_for_pose(PoseState::Walk, false));
        assert_ne!(run, walk, "walk must be a different clip set than run");
        assert!(
            walk.contains(&"wlk0".to_string()) && walk.contains(&"wlk1".to_string()),
            "walk must register wlk0+wlk1 (got {walk:?})"
        );
    }

    #[test]
    fn rest_poses_resolve_to_layered_clips() {
        let Some(actor) = load_hume_m() else { return };

        let sit = resolved_clip_ids(&actor, &inputs_for_pose(PoseState::Sit, false));
        assert!(
            sit.contains(&"si00".to_string()) && sit.contains(&"si01".to_string()),
            "/sit must register si00+si01 (got {sit:?})"
        );

        let kneel = resolved_clip_ids(&actor, &inputs_for_pose(PoseState::Kneel, false));
        let heal = resolved_clip_ids(&actor, &inputs_for_pose(PoseState::Heal, false));
        assert!(
            kneel.contains(&"rx00".to_string()) && kneel.contains(&"rx01".to_string()),
            "/kneel must register rx00+rx01 (got {kneel:?})"
        );
        assert_eq!(kneel, heal, "/heal and /kneel share the rx0? kneel pose");

        let idle = resolved_clip_ids(&actor, &inputs_for_pose(PoseState::Idle, false));
        assert_ne!(sit, idle, "/sit must not fall back to idle");
        assert_ne!(kneel, idle, "/kneel must not fall back to idle");
    }

    #[test]
    fn observed_rest_kind_maps_broadcast_animation_byte() {
        use ffxi_proto::decode::animation;
        assert_eq!(observed_rest_kind(animation::HEALING), RestKind::Heal);
        assert_eq!(observed_rest_kind(animation::SIT), RestKind::Sit);
        assert_eq!(observed_rest_kind(animation::NONE), RestKind::None);
        assert_eq!(observed_rest_kind(animation::ATTACK), RestKind::None);
    }

    #[test]
    fn rest_phase_machine_sequences_in_loop_out() {
        let anims: Vec<SkeletonAnimation> = Vec::new();
        let mut phase = RestPlayback::Inactive;
        let step = |phase: &mut RestPlayback, desired| {
            advance_rest_phase(phase, desired, &HashMap::new(), &anims, 1.0, false)
                .map(|d| d.as_str())
        };

        assert_eq!(step(&mut phase, RestKind::Kneel).as_deref(), Some("rx0?"));
        assert_eq!(step(&mut phase, RestKind::Kneel).as_deref(), Some("rx1?"));
        assert_eq!(step(&mut phase, RestKind::Kneel).as_deref(), Some("rx1?"));

        assert_eq!(step(&mut phase, RestKind::None).as_deref(), Some("rx2?"));
        assert_eq!(step(&mut phase, RestKind::None), None);
        assert_eq!(step(&mut phase, RestKind::None), None);
    }

    #[test]
    fn only_the_middle_rest_phase_loops() {
        let anims = vec![synth_anim(b"rx00", 4), synth_anim(b"rx20", 4)];
        let mut phase = RestPlayback::Inactive;
        let looping = |phase: &mut RestPlayback, desired| {
            advance_rest_phase(phase, desired, &HashMap::new(), &anims, 1.0, false)
                .map(|_| matches!(phase, RestPlayback::Looping { .. }))
        };

        assert_eq!(
            looping(&mut phase, RestKind::Kneel),
            Some(false),
            "the kneel-down must play once, not loop back to standing"
        );
        for _ in 0..4 {
            looping(&mut phase, RestKind::Kneel);
        }
        assert_eq!(looping(&mut phase, RestKind::Kneel), Some(true));

        assert_eq!(
            looping(&mut phase, RestKind::None),
            Some(false),
            "the stand-up must play once, not replay the kneel from frame 0"
        );
    }

    /// The work routine's Motion stage holds its pose without a loop limit and nothing replaces
    /// it when the machine ends. Releasing the hold lets the rest tier play the stand-up and
    /// return to idle.
    #[test]
    fn a_crafter_stands_once_the_work_motion_hold_is_released() {
        let mut actor = prepared_motion_tests::actor_with_membership(Some(vec![0]));
        actor.animations = Arc::new(vec![
            (*prepared_motion_tests::clip("rx00")).clone(),
            (*prepared_motion_tests::clip("rx10")).clone(),
            (*prepared_motion_tests::clip("rx20")).clone(),
            (*prepared_motion_tests::clip("idl0")).clone(),
        ]);
        let work = vec![(*prepared_motion_tests::clip("ri00")).clone()];
        actor.begin_completion_motion(
            DatId::from_name(b"ri0?"),
            CompletionMotion {
                local_clips: &work,
                duration_frames: 30.0,
                max_loops: 0,
                transition_in: HalfFrames::ZERO,
                transition_out: HalfFrames::ZERO,
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        actor.inputs.rest = RestKind::Kneel;
        for _ in 0..200 {
            let id = motion_selection::select_motion(&mut actor, 1.0, false, None).id;
            assert!(id.as_str().starts_with("ri"), "the work pose holds: {id:?}");
        }
        actor.inputs.rest = RestKind::None;
        assert!(actor.release_held_motion());
        let mut frames = 0;
        while !motion_selection::select_motion(&mut actor, 1.0, false, None)
            .id
            .as_str()
            .starts_with("idl")
        {
            frames += 1;
            assert!(frames < 60, "the crafter never returned to idle");
        }
    }

    /// docs/cure-finish-busy-hold-implement-2d89-w236-20261229.json: `rx00` starts inside the first
    /// loop of `mw20`, as soon as the status applies. With no new status `mw20` plays both loops.
    #[test]
    fn a_rest_or_a_sit_replaces_the_clip_of_a_spell_finish() {
        let finish = || CompletionMotion {
            local_clips: &[],
            duration_frames: 60.0,
            max_loops: 2,
            transition_in: HalfFrames::ZERO,
            transition_out: HalfFrames::ZERO,
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        };
        let caster = |spell: bool| {
            let mut actor = render_actor_stub(1);
            actor.animations = Arc::new(vec![
                keyed_test_anim(b"idl0", 0, 100),
                keyed_test_anim(b"mw20", 0, 30),
                keyed_test_anim(b"rx00", 0, 30),
                keyed_test_anim(b"si00", 0, 30),
            ]);
            let clip = DatId::from_str("mw2?");
            if spell {
                actor.begin_spell_finish_motion(clip, finish());
            } else {
                actor.begin_completion_motion(clip, finish());
            }
            actor
        };
        let select = |actor: &mut FfxiRenderActor| {
            motion_selection::select_motion(actor, 1.0, false, None)
                .id
                .as_str()
        };

        for (rest, clip) in [(RestKind::Heal, "rx0?"), (RestKind::Sit, "si0?")] {
            let mut actor = caster(true);
            for _ in 0..20 {
                assert_eq!(select(&mut actor), "mw2?");
            }
            actor.inputs.rest = rest;
            assert_eq!(select(&mut actor), clip);

            let mut actor = caster(false);
            actor.inputs.rest = rest;
            assert_eq!(
                select(&mut actor),
                "mw2?",
                "the clip of another routine keeps the pose"
            );
        }
    }

    /// docs/emote-blocking-states-paired-implement-ae58-w63-20270102.json: an emote that arrives
    /// with the sit-down plays standing before the actor sits.
    #[test]
    fn a_pending_sit_down_starts_after_the_emote_motion_and_ends_it() {
        use ffxi_proto::decode::animation;
        let mut actor = render_actor_stub(1);
        actor.animations = Arc::new(vec![
            keyed_test_anim(b"idl0", 0, 100),
            keyed_test_anim(b"lau0", 0, 30),
            keyed_test_anim(b"si00", 0, 30),
        ]);
        let select = |actor: &mut FfxiRenderActor| {
            motion_selection::select_motion(actor, 1.0, false, None)
                .id
                .as_str()
        };
        select(&mut actor);
        assert_eq!(
            actor.status_before_sit_change(animation::SIT),
            Some(animation::NONE)
        );
        assert_eq!(actor.status_before_sit_change(animation::ATTACK), None);

        actor.follow_emote_motion(true);
        actor.inputs.rest = RestKind::Sit;
        assert_eq!(select(&mut actor), "idl?", "the change waits");
        let lau = || CompletionMotion {
            local_clips: &[],
            duration_frames: 60.0,
            max_loops: 1,
            transition_in: HalfFrames::ZERO,
            transition_out: HalfFrames::ZERO,
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        };
        actor.begin_completion_motion(DatId::from_str("lau?"), lau());
        assert_eq!(select(&mut actor), "lau?");
        assert_eq!(select(&mut actor), "si0?");
        assert!(actor.sits_down_or_stands_up());
        assert!(!actor.changes_pose());
        assert_eq!(actor.active_action_clip(), None);

        // A sit-down that comes later ends the emote that plays.
        let mut actor = render_actor_stub(1);
        actor.animations = Arc::new(vec![
            keyed_test_anim(b"idl0", 0, 100),
            keyed_test_anim(b"lau0", 0, 30),
            keyed_test_anim(b"si00", 0, 30),
        ]);
        actor.follow_emote_motion(false);
        actor.begin_completion_motion(DatId::from_str("lau?"), lau());
        for _ in 0..3 {
            assert_eq!(select(&mut actor), "lau?");
        }
        actor.inputs.rest = RestKind::Sit;
        assert_eq!(select(&mut actor), "si0?");

        // With no motion to play the change starts after a few passes.
        let mut actor = render_actor_stub(1);
        actor.animations = Arc::new(vec![
            keyed_test_anim(b"idl0", 0, 100),
            keyed_test_anim(b"si00", 0, 30),
        ]);
        actor.follow_emote_motion(true);
        actor.inputs.rest = RestKind::Sit;
        for _ in 0..EMOTE_BEFORE_SIT_CHANGE_PASSES + 1 {
            select(&mut actor);
        }
        assert_eq!(select(&mut actor), "si0?");
    }

    /// docs/motion-standup-turn-ready-paired-implement-084c-w422-20261225.json
    /// `stand_up_by_movement_key`: with a movement key held, the first base pick after `rx20` is
    /// `run0`, and no `idl0` starts between them in 10 of 10 reference runs.
    #[test]
    fn a_stand_up_into_movement_starts_no_idle() {
        let mut actor = prepared_motion_tests::actor_with_membership(Some(vec![0]));
        actor.animations = Arc::new(
            ["rx00", "rx10", "rx20", "idl0", "run0"]
                .into_iter()
                .map(|name| (*prepared_motion_tests::clip(name)).clone())
                .collect(),
        );
        let select = |actor: &mut FfxiRenderActor| {
            motion_selection::select_motion(actor, 1.0, false, None)
                .id
                .as_str()
        };
        actor.inputs.rest = RestKind::Heal;
        for _ in 0..30 {
            select(&mut actor);
        }

        actor.inputs.rest = RestKind::None;
        actor.inputs.stand_up_into_move = true;
        // The gate holds movement until the stand-up reports that it is done.
        for _ in 0..30 {
            let id = select(&mut actor);
            assert!(id.starts_with("rx2"), "{id}");
        }
        assert!(
            !matches!(actor.rest_phase, RestPlayback::Stopping { .. }),
            "the movement gate is released"
        );

        actor.inputs.stand_up_into_move = false;
        actor.inputs.moving = true;
        actor.inputs.forward_vel = 1.0;
        let id = select(&mut actor);
        assert!(id.starts_with("run"), "{id}");
    }

    /// docs/motion-standup-turn-ready-paired-implement-084c-w422-20261225.json
    /// `item_use_move_during_ready_pose`: a use that completes while the user runs stops the user
    /// at `mi20`, and `idl0` starts when the lock lapses, about one second later, in place of the
    /// rest of the finish. A user who stood still keeps the finish clip.
    #[test]
    fn a_stopped_runner_leaves_the_item_finish_when_the_lock_lapses() {
        for ran in [true, false] {
            let mut actor = prepared_motion_tests::actor_with_membership(Some(vec![0]));
            actor.animations = Arc::new(
                ["idl0", "run0", "mi30"]
                    .into_iter()
                    .map(|name| (*prepared_motion_tests::clip(name)).clone())
                    .collect(),
            );
            let select = |actor: &mut FfxiRenderActor, locked: bool| {
                motion_selection::select_motion(actor, 1.0, locked, None)
                    .id
                    .as_str()
            };
            actor.inputs.moving = ran;
            actor.inputs.forward_vel = 1.0;
            select(&mut actor, false);
            actor.begin_item_motion(
                DatId::from_str("mi3?"),
                CompletionMotion {
                    local_clips: &[],
                    duration_frames: 120.0,
                    max_loops: 1,
                    transition_in: HalfFrames::ZERO,
                    transition_out: HalfFrames::ZERO,
                    clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                },
            );
            actor.inputs.moving = false;
            for _ in 0..30 {
                let id = select(&mut actor, true);
                assert!(id.starts_with("mi3"), "ran={ran}: {id}");
            }
            let id = select(&mut actor, false);
            assert!(
                id.starts_with(if ran { "idl" } else { "mi3" }),
                "ran={ran}: {id}"
            );
        }
    }

    pub(super) fn synth_routines(pairs: &[(&[u8; 4], &[u8; 4])]) -> HashMap<DatId, Scheduler> {
        use ffxi_dat::scheduler::{SchedulerStage, TimedStage};
        let mut out = HashMap::new();
        for &(name, clip) in pairs {
            out.insert(
                DatId::from_name(name),
                Scheduler {
                    name: *name,
                    stages: vec![TimedStage {
                        frame: 0,
                        stage: SchedulerStage {
                            clock_window: None,
                            hand_off_to: None,
                            routine_call: 0,
                            stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                            kind: StageKind::Motion,
                            raw_type: 0x05,
                            delay_frames: 0,
                            duration_frames: 0,
                            id: *clip,
                            actor_rotation: None,
                            turn_toward_step_degrees: None,
                            overlay: None,
                            animation_mode: None,
                            hand: None,
                            max_loops: 0,
                            transition_in: 0,
                            transition_out: 0,
                            random_group: None,
                            sound_range: None,
                            control_flow: None,
                            local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                            model_transform: None,
                            follow_points: None,
                            screen_color: None,
                            afterimage: None,
                            actor_fade: None,
                            idle_transition_time: None,
                            flinch_duration: None,
                            flinch_blend: None,
                            knockback: None,
                            defend_pose: None,
                            model_visibility: None,
                            look: None,
                            death_motion_file_scope: None,
                            spell_effect: None,
                            light_multiplier: None,
                            motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                            random_gate_bit: None,
                        },
                    }],
                },
            );
        }
        out
    }

    /// The stage [`synth_routines`] authors for `clip`: no duration and no blend times.
    fn unblended(clip: &[u8; 4]) -> StageMotion {
        StageMotion {
            clip: DatId::from_name(clip),
            duration: 0.0,
            blend: stage_motion::StageBlend {
                incoming: HalfFrames::ZERO,
                outgoing: HalfFrames::ZERO,
            },
        }
    }

    fn synth_anim(id: &[u8; 4], length: usize) -> SkeletonAnimation {
        SkeletonAnimation {
            id: DatId::from_name(id),
            num_joints: 0,
            num_frames: length + 1,
            key_frame_duration: 1.0,
            channel_markers: Default::default(),
            key_frame_sets: Default::default(),
        }
    }

    pub(super) fn synth_death_routine(
        stages: &[(&[u8; 4], u16, u32)],
    ) -> HashMap<DatId, Scheduler> {
        use ffxi_dat::scheduler::{SchedulerStage, TimedStage};
        let name = *b"dead";
        let mut out = HashMap::new();
        out.insert(
            DatId::from_name(&name),
            Scheduler {
                name,
                stages: stages
                    .iter()
                    .map(|&(clip, duration_frames, frame)| TimedStage {
                        frame,
                        stage: SchedulerStage {
                            clock_window: None,
                            hand_off_to: None,
                            routine_call: 0,
                            stage_words: ffxi_dat::scheduler::SYNTHESIZED_STAGE_WORDS,
                            kind: StageKind::Motion,
                            raw_type: 0x05,
                            delay_frames: 0,
                            duration_frames: duration_frames as i16,
                            id: *clip,
                            actor_rotation: None,
                            turn_toward_step_degrees: None,
                            overlay: None,
                            animation_mode: None,
                            hand: None,
                            max_loops: 1,
                            transition_in: 0,
                            transition_out: 0,
                            random_group: None,
                            sound_range: None,
                            control_flow: None,
                            local_dir: ffxi_dat::scheduler::NO_LOCAL_DIR,
                            model_transform: None,
                            follow_points: None,
                            screen_color: None,
                            afterimage: None,
                            actor_fade: None,
                            idle_transition_time: None,
                            flinch_duration: None,
                            flinch_blend: None,
                            knockback: None,
                            defend_pose: None,
                            model_visibility: None,
                            look: None,
                            death_motion_file_scope: None,
                            spell_effect: None,
                            light_multiplier: None,
                            motion_clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                            random_gate_bit: None,
                        },
                    })
                    .collect(),
            },
        );
        out
    }

    #[test]
    fn death_collapse_clip_reads_the_dead_routine_stages() {
        let routines = synth_death_routine(&[(b"ded?", 116, 0), (b"cor?", 2, 116)]);
        let (clip, frames) = death_collapse_clip(&routines).expect("collapse stage");
        assert_eq!(clip.as_str(), "ded?");
        assert_eq!(frames, 58.0, "duration_frames is in half-frame units");
    }

    #[test]
    fn death_collapse_clip_needs_a_corpse_stage_to_settle_on() {
        let routines = synth_death_routine(&[(b"ded?", 116, 0)]);
        assert_eq!(death_collapse_clip(&routines), None);
        assert_eq!(death_collapse_clip(&HashMap::new()), None);
    }

    #[test]
    fn death_phase_selects_the_collapse_then_releases_to_the_corpse_pose() {
        let routines = synth_death_routine(&[(b"ded?", 116, 0), (b"cor?", 2, 116)]);
        let (collapse_id, collapse_frames) = death_collapse_clip(&routines).unwrap();

        let mut phase = actor_state::DeathPhase::Unobserved;
        let mut step = |dead: bool| {
            phase = actor_state::next_death_phase(phase, dead, collapse_frames, 1.0);
            match phase {
                actor_state::DeathPhase::Collapsing { .. } => Some(collapse_id.as_str()),
                _ => None,
            }
        };

        assert_eq!(step(false), None);
        for _ in 0..collapse_frames as u32 {
            assert_eq!(step(true).as_deref(), Some("ded?"));
        }
        for _ in 0..600 {
            assert_eq!(
                step(true),
                None,
                "the collapse must not replay under the held corpse pose"
            );
        }
    }

    /// `dat-routine-stages <pc skeleton> dead`, half-frames halved, over races 1..=8
    /// (skeletons 7072/10248/13424/16600/19776 shared by both Tarutaru/23176/26352):
    /// the collapse length is authored per race, so it has to be read from the routine.
    const PC_COLLAPSE_FRAMES: [(u8, f32); 8] = [
        (1, 58.0),
        (2, 78.0),
        (3, 43.0),
        (4, 68.0),
        (5, 34.0),
        (6, 34.0),
        (7, 60.0),
        (8, 60.0),
    ];

    /// Retail-DAT guard (skips without an install) for the oracle the phase machine is
    /// built on: every PC `dead` routine is a one-shot `ded?` collapse followed by
    /// `cor?`, and `cor?` is itself static -- so the held frame is the corpse
    /// frame, not the collapse (docs/charts/world-render-bee-clips.md reads a looping `cor?` in the identified
    /// binary).
    #[test]
    fn retail_dead_routine_is_a_one_shot_collapse_into_a_static_corpse_pose() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };

        for (race, expected_frames) in PC_COLLAPSE_FRAMES {
            let actor = load_pc(&root, race, false, &[], None, None, None).expect("load PC race");
            let routines = actor.all_routines();

            let (collapse_id, collapse_frames) =
                death_collapse_clip(&routines).expect("PC dead routine");
            assert_eq!(collapse_id.as_str(), "ded?");
            assert_eq!(
                collapse_frames, expected_frames,
                "race {race} collapse length"
            );
            assert_eq!(
                routine_motion_lookup(
                    &routines,
                    &actor.rejected_routines,
                    actor_state::death_routine_id(),
                    true,
                )
                .ok()
                .flatten()
                .map(|d| d.as_str()),
                Some("cor?".to_string()),
                "race {race} dead routine settles on the corpse pose"
            );

            let animations = actor.all_animations();
            let clips = |id: DatId| -> Vec<&SkeletonAnimation> {
                animations
                    .iter()
                    .filter(|a| a.id.parameterized_match(&id))
                    .collect()
            };

            let collapse = clips(collapse_id);
            assert!(
                !collapse.is_empty(),
                "race {race} collapse clip is loadable"
            );
            for a in &collapse {
                assert!(
                    a.length_in_frames() > 1.0,
                    "race {race} {} is a motion, not a pose",
                    a.id.as_str()
                );
            }

            let corpse = clips(actor_state::corpse_pose_id());
            assert!(!corpse.is_empty(), "race {race} corpse pose is loadable");
            for a in &corpse {
                for set in a.key_frame_sets.values() {
                    let first = set[0];
                    let last = set[a.num_frames - 1];
                    assert!(
                        same_orientation(first.rotation, last.rotation),
                        "race {race} {} rotates between its first and last keyframe",
                        a.id.as_str()
                    );
                    assert!(
                        same_component(first.translation, last.translation),
                        "race {race} {} translates between its first and last keyframe",
                        a.id.as_str()
                    );
                    assert!(
                        same_component(first.scale, last.scale),
                        "race {race} {} scales between its first and last keyframe",
                        a.id.as_str()
                    );
                }
            }
        }
    }

    /// The DATs store `cor?` as compressed keyframes, so its first and last frame decode to the
    /// same pose only up to f32 round-off: measured over all seven PC skeletons the worst gap is
    /// 2.4e-7 on a translation and 2.4e-7 on |q1.q2| - 1.
    const STATIC_POSE_TOLERANCE: f32 = 1e-6;

    fn same_component(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter()
            .zip(b.iter())
            .all(|(x, y)| (x - y).abs() <= STATIC_POSE_TOLERANCE)
    }

    /// A quaternion and its negation name the same orientation, and the `cor?` clip does store
    /// one bone's identity rotation as `[0,0,0,1]` on the first keyframe and `[0,0,0,-1]` on
    /// the last, so the static-pose check compares orientations rather than raw components.
    fn same_orientation(a: [f32; 4], b: [f32; 4]) -> bool {
        let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
        (dot.abs() - 1.0).abs() <= STATIC_POSE_TOLERANCE
    }

    // Retail-DAT end-to-end (skips without an install). Unverified: that death plays a collapse
    // motion once and holds the final corpse frame; watch a K.O. in the reference.
    #[test]
    fn death_collapse_plays_once_then_holds_the_corpse_frame() {
        let Some(loaded) = load_hume_m() else {
            return;
        };
        let routines = loaded.all_routines();
        let (collapse_id, collapse_frames) =
            death_collapse_clip(&routines).expect("HumeM dead routine");
        let corpse_id = actor_state::corpse_pose_id();
        let is = |actor: &FfxiRenderActor, id: &DatId| {
            actor.last_clip.is_some_and(|c| c.parameterized_match(id))
        };

        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        actor.inputs.dead = true;

        let mut collapse_frames_seen = 0;
        for _ in 0..collapse_frames as usize {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            collapse_frames_seen += usize::from(is(&actor, &collapse_id));
        }
        assert_eq!(
            collapse_frames_seen, collapse_frames as usize,
            "the collapse runs for the routine stage's whole duration"
        );

        for _ in 0..collapse_frames as usize {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert!(is(&actor, &corpse_id), "the collapse settles on `cor?`");

        let held = actor.world_pose().to_vec();
        for _ in 0..600 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            assert!(!is(&actor, &collapse_id), "the collapse must not replay");
        }
        assert_eq!(
            actor.world_pose(),
            held,
            "the corpse frame is held, not re-animated"
        );
    }

    // A homepoint warp is a zone change, and zoning in while still KO'd is the one
    // case where the client sees `dead` without having watched the death
    // (death-ko-behavior.md, "0x00A LOGIN carries a DeadCounter").
    #[test]
    fn a_death_the_client_never_watched_holds_the_corpse_frame() {
        let Some(loaded) = load_hume_m() else {
            return;
        };
        let (collapse_id, _) =
            death_collapse_clip(&loaded.all_routines()).expect("HumeM dead routine");

        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        reset_actor_pose_state(&mut actor, 1.0, None);
        actor.inputs.dead = true;

        for _ in 0..600 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            assert!(
                !actor
                    .last_clip
                    .is_some_and(|c| c.parameterized_match(&collapse_id)),
                "a death the client never watched must not replay the collapse"
            );
        }
        assert!(actor
            .last_clip
            .is_some_and(|c| c.parameterized_match(&actor_state::corpse_pose_id())));
    }

    // Iron giant model 2138 in mode 0 runs `dead` -> `dse0` -> `de00`, whose only Motion stage is
    // a 2-frame `1cr?` with no loops. `1cr0` scales joint 3 to zero, so the corpse stays hidden,
    // and the reference showed no body through the death window. The generic `cor0` draws one.
    #[test]
    fn a_mode_zero_iron_giant_corpse_keeps_the_dead_routine_pose() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(2138)).expect("model 2138");
        let mode_corpse = DatId::from_str("1cr?");
        let hidden_joint = 3;
        let corpse_clips: Vec<_> = loaded
            .all_animations()
            .iter()
            .filter(|a| a.id.parameterized_match(&mode_corpse))
            .cloned()
            .collect();
        assert!(!corpse_clips.is_empty(), "model 2138 ships 1cr?");
        assert!(corpse_clips.iter().all(|clip| clip
            .key_frame_sets
            .get(&hidden_joint)
            .is_some_and(|keys| keys.iter().all(|k| k.scale == [0.0; 3]))));

        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        actor.inputs.dead = true;
        actor.begin_corpse_motion(
            mode_corpse,
            CompletionMotion {
                local_clips: &[],
                duration_frames: 2.0,
                max_loops: 0,
                transition_in: HalfFrames::from_dat(0),
                transition_out: HalfFrames::from_dat(0),

                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        for frame in 0..600 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            assert!(
                actor
                    .last_clip
                    .is_some_and(|c| c.parameterized_match(&mode_corpse)),
                "frame {frame}: the corpse holds 1cr?, got {:?}",
                actor.last_clip.map(|c| c.as_str())
            );
        }
    }

    // Cats model 28 plays its death clips from a spell-effect DAT, so its `dead` routine has no
    // Motion stage. The battle idle must not come back after those clips (kuluu-next-w7r7.111).
    #[test]
    fn a_spell_effect_death_routine_does_not_hold_the_battle_idle() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(28)).expect("model 28");
        let battle = DatId::from_str("btl?");

        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.inputs = inputs_for_pose(PoseState::Idle, true);
        for _ in 0..10 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        actor.inputs = inputs_for_pose(PoseState::Dead, false);
        for frame in 0..600 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            assert!(
                !actor
                    .last_clip
                    .is_some_and(|c| c.parameterized_match(&battle)),
                "frame {frame}: the cat replays btl?"
            );
        }
    }

    // Plated troll model 1680 ships a `cor0` clip but no `dead` routine. The reference kept it
    // in `btl0` for the whole death window and never played `cor0`
    // (docs/monster-family-lower-middle-paired-observations-20261206-survey-67d9-p139.json).
    #[test]
    fn a_model_without_a_dead_routine_keeps_its_battle_pose_at_death() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(1680)).expect("model 1680");
        assert!(!loaded
            .all_routines()
            .contains_key(&actor_state::death_routine_id()));
        let battle = DatId::from_str("btl?");

        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.inputs = inputs_for_pose(PoseState::Idle, true);
        for _ in 0..10 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert!(actor
            .last_clip
            .is_some_and(|c| c.parameterized_match(&battle)));

        // The death also drops the engage state; the pose must not follow it to idle.
        actor.inputs = inputs_for_pose(PoseState::Dead, false);
        for frame in 0..600 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            assert!(
                actor
                    .last_clip
                    .is_some_and(|c| c.parameterized_match(&battle)),
                "frame {frame}: the troll holds btl?, got {:?}",
                actor.last_clip.map(|c| c.as_str())
            );
        }

        actor.inputs = inputs_for_pose(PoseState::Idle, false);
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        assert!(
            actor
                .last_clip
                .is_some_and(|c| c.parameterized_match(&DatId::from_str("idl?"))),
            "revival releases the held pose"
        );
    }

    #[test]
    fn a_drawn_stance_survives_the_death_animation_byte() {
        let death = Some(ffxi_proto::decode::animation::DEATH);
        assert!(engaged_through_death_byte(
            false,
            false,
            death,
            &EngageMachine::Engaged
        ));
        assert!(!engaged_through_death_byte(
            false,
            false,
            death,
            &EngageMachine::NotEngaged
        ));
        assert!(!engaged_through_death_byte(
            false,
            false,
            Some(0),
            &EngageMachine::Engaged
        ));
        assert!(!engaged_through_death_byte(
            false,
            true,
            death,
            &EngageMachine::Engaged
        ));
    }

    #[test]
    fn a_wire_death_waits_for_the_action_in_progress() {
        assert!(actor_death_deferred(true, false, true));
        assert!(
            !actor_death_deferred(true, false, false),
            "idle-moment kill"
        );
        assert!(!actor_death_deferred(false, false, true));
        assert!(
            !actor_death_deferred(true, true, true),
            "self is not deferred"
        );
    }

    #[test]
    fn a_one_shot_that_replaced_the_base_clip_gives_the_corpse_cor() {
        let admission = ffxi_actor::animation::AnimationRoleAdmission::default();
        let slot = |name: &str| admission.animation_slot(DatId::from_str(name));
        let replaced = |action: &str, base: &str, ships: bool| {
            motion_selection::replaced_base_at_death(slot(action), slot(base), ships)
        };
        assert!(replaced("at10", "btl0", false), "hebi1 at10 over btl0");
        assert!(
            !replaced("at45", "btl0", false),
            "hebi2 at45 over a running btl0"
        );
        assert!(
            !replaced("at10", "btl0", true),
            "a dead routine clip keeps its pose"
        );
        assert!(!motion_selection::replaced_base_at_death(
            None,
            slot("btl0"),
            false
        ));
    }

    // Hebi 1151 and hen- 1554 ship a `dead` routine whose branches select a clip only in modes 2
    // and 3 (hebi) or call a routine no DAT defines (hen-). In mode 0 it plays nothing, and the
    // reference kept both in `btl0` through the death window
    // (docs/monster-family-siblings-batch2-survey-8d0c-w46-20261208.json). Riz 1620 and the iron
    // giants 2138 / 2395 reach a Motion stage in mode 0 or 1, so their corpse pose still applies.
    #[test]
    fn a_dead_routine_that_plays_no_clip_keeps_the_battle_pose_at_death() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dead = actor_state::death_routine_id();
        let plays = |model: u16, mode: u8| {
            let loaded =
                load_npc(&root, crate::look_resolver::npc_dat_id(model)).expect("model dat");
            let routines = loaded.all_routines();
            assert!(routines.contains_key(&dead), "model {model} ships `dead`");
            crate::routine_timeline::routine_plays_motion(&routines, &dead.0, mode)
        };
        assert!(!plays(1151, 0));
        assert!(plays(1151, 2));
        assert!(!plays(1554, 0));
        assert!(plays(1620, 0));
        assert!(plays(2138, 0));
        assert!(plays(2138, 1));

        let battle = DatId::from_str("btl?");
        for model in [1151u16, 1554] {
            let loaded =
                load_npc(&root, crate::look_resolver::npc_dat_id(model)).expect("model dat");
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            actor.inputs = inputs_for_pose(PoseState::Idle, true);
            for _ in 0..10 {
                advance_actor_pose_standalone(&mut actor, 1.0, None);
            }
            actor.inputs = inputs_for_pose(PoseState::Dead, false);
            for frame in 0..600 {
                advance_actor_pose_standalone(&mut actor, 1.0, None);
                assert!(
                    actor
                        .last_clip
                        .is_some_and(|c| c.parameterized_match(&battle)),
                    "model {model} frame {frame}: holds btl?, got {:?}",
                    actor.last_clip.map(|c| c.as_str())
                );
            }
        }
    }

    // Selh 3094 ships a `dead` routine that names `ded?` and `cor?`, and neither clip. The
    // reference started no clip at its death: `btl0` looped on, or a swing held its last frame
    // (docs/world-render-retrial-observations-20261221.json, row2_selh_3094).
    #[test]
    fn a_death_with_no_death_clip_keeps_the_motion_the_actor_dies_in() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(3094)).expect("model 3094");
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.inputs = inputs_for_pose(PoseState::Idle, true);
        for _ in 0..10 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert!(!actor.ships_motion_clip(DatId::from_str("cor?"), &[]));
        actor.begin_completion_motion(
            DatId::from_str("at0?"),
            CompletionMotion {
                local_clips: &[],
                duration_frames: 20.0,
                max_loops: 0,
                transition_in: HalfFrames::from_dat(0),
                transition_out: HalfFrames::from_dat(0),
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        actor.death_deferred = true;
        for _ in 0..200 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert_eq!(actor.active_action_clip(), Some(&DatId::from_str("at0?")));
        actor.death_deferred = false;
        actor.inputs.dead = true;
        actor.inputs.engage_state = actor_state::EngageAnimationState::NotEngaged;
        for _ in 0..30 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        let at_swing_end = actor.current_clip_id().copied();
        assert!(at_swing_end.is_some_and(|id| id.as_str().starts_with("at0")));

        let mut idle = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        idle.inputs = inputs_for_pose(PoseState::Idle, true);
        for _ in 0..10 {
            advance_actor_pose_standalone(&mut idle, 1.0, None);
        }
        idle.inputs.dead = true;
        idle.inputs.engage_state = actor_state::EngageAnimationState::NotEngaged;
        for _ in 0..30 {
            advance_actor_pose_standalone(&mut idle, 1.0, None);
        }
        assert!(idle
            .current_clip_id()
            .is_some_and(|id| id.as_str().starts_with("btl")));
    }

    // Adam 2925 ships `idl0`, `wlk0` and `run0` and no `dead` routine, `btl?` or `cor?`. The
    // reference looped `wlk0` through its death
    // (docs/death-held-gait-implement-b978-w29-20261222.json).
    #[test]
    fn a_corpse_with_no_death_clip_keeps_the_gait_it_held_engaged() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = load_npc(&root, crate::look_resolver::npc_dat_id(2925)).expect("model 2925");
        let walk = DatId::from_str("wlk?");
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.inputs = inputs_for_pose(PoseState::Walk, true);
        for _ in 0..10 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        actor.inputs = inputs_for_pose(PoseState::Idle, true);
        for _ in 0..10 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        actor.inputs = inputs_for_pose(PoseState::Dead, false);
        for frame in 0..600 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            assert!(
                actor
                    .last_clip
                    .is_some_and(|c| c.parameterized_match(&walk)),
                "frame {frame}: the corpse keeps wlk0, got {:?}",
                actor.last_clip.map(|c| c.as_str())
            );
        }
    }

    /// A death that waits for a spell to land leaves the pose pass with a living actor: no
    /// corpse input and no latch until the hold ends.
    #[test]
    fn a_held_death_neither_latches_nor_poses_the_corpse() {
        let Some(install_root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::ComputeTaskPool::get_or_init(Default::default);

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<combat_stance::EntityMotion>()
            .init_resource::<combat_stance::RestStance>()
            .init_resource::<combat_stance::WalkMode>()
            .init_resource::<combat_stance::SelfMoveIntent>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<crate::scene::Target>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<crate::defeat_latch::DeathHolds>()
            .add_systems(Update, tick_live_ffxi_actors);

        let loaded = load_npc(&install_root, 1568).expect("installed retail NPC DAT"); // Hare
        let skin = app
            .world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_skin();
        let actor_entity = app
            .world_mut()
            .spawn((
                make_render_actor(&loaded, skin, Vec::new(), 1, 0.0, 1.0),
                GlobalTransform::default(),
                Visibility::Inherited,
            ))
            .id();
        app.world_mut()
            .resource_mut::<crate::defeat_latch::DeathHolds>()
            .0
            .insert(1);
        let hare = kuluu_snapshot::Entity {
            id: 1,
            act_index: 1,
            kind: kuluu_snapshot::EntityKind::Mob,
            name: Some("Hare".into()),
            pos: Default::default(),
            heading: 0,
            hp_pct: Some(0),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: ffxi_proto::decode::animation::DEATH,
            animationsub: 0,
            mount: None,
            status: 1,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        };
        let snapshot = &mut app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot;
        snapshot.zone_id = Some(103);
        snapshot.entities = vec![hare];
        app.update();
        app.update();
        let actor = app.world().get::<FfxiRenderActor>(actor_entity).unwrap();
        assert!(!actor.inputs.dead);
        assert!(!app
            .world()
            .entity(actor_entity)
            .contains::<crate::defeat_latch::DeadFromAction>());

        app.world_mut()
            .resource_mut::<crate::defeat_latch::DeathHolds>()
            .0
            .clear();
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .set_changed();
        app.update();
        app.update();
        let actor = app.world().get::<FfxiRenderActor>(actor_entity).unwrap();
        assert!(actor.inputs.dead);
        assert!(app
            .world()
            .entity(actor_entity)
            .contains::<crate::defeat_latch::DeadFromAction>());
    }

    /// A Raise is a 0 -> >0 transition of that entity's hp_pct on the snapshot: the wire owns
    /// death state again, so tick_live_ffxi_actors clears the Defeated latch that a killing
    /// result started (DeadFromAction) and the pose falls back to idle. Self's raise arrives
    /// through the party row / homepoint timer channel instead of an entity hp_pct. The `dead`
    /// routine is dispatched only by dispatch_melee_action_started on INFO_DEFEATED, so a raise
    /// must not re-fire it: no ActiveScheduler named `dead` may exist after the raise tick.
    #[test]
    fn a_raise_clears_the_defeated_latch_and_returns_to_idle() {
        let Some(install_root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::ComputeTaskPool::get_or_init(Default::default);

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<combat_stance::EntityMotion>()
            .init_resource::<combat_stance::RestStance>()
            .init_resource::<combat_stance::WalkMode>()
            .init_resource::<combat_stance::SelfMoveIntent>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<crate::scene::Target>()
            .init_resource::<crate::scene::TrackedEntities>()
            .add_systems(Update, tick_live_ffxi_actors);

        let tick = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / FRAME_RATE));
            app.update();
        };
        let set_hp = |app: &mut App, id: u32, hp_pct: Option<u8>| {
            for e in &mut app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>()
                .snapshot
                .entities
            {
                if e.id == id {
                    e.hp_pct = hp_pct;
                }
            }
        };
        let no_dead_routine = |app: &mut App| {
            // Bevy 0.19: World::query takes &mut self (archetype refresh) and QueryState::iter
            // takes the world separately (zone_point_lights.rs uses the same two-step shape).
            let mut q = app
                .world_mut()
                .query::<&crate::routine_timeline::ActiveSchedulers>();
            q.iter(app.world())
                .all(|s| !s.routine_names().any(|n| n == *b"dead"))
        };

        // Mob case: the latch is what dispatch_melee_action_started inserts on a Defeated
        // result (scheduler_runtime.rs); here it is inserted directly and the wire hp_pct owns
        // death state.
        let loaded = load_npc(&install_root, 1568).expect("installed retail NPC DAT"); // Hare
        let skin = app
            .world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_skin();
        let actor_entity = app
            .world_mut()
            .spawn((
                make_render_actor(&loaded, skin, Vec::new(), 1, 0.0, 1.0),
                GlobalTransform::default(),
                Visibility::Inherited,
            ))
            .id();
        let snapshot = &mut app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot;
        snapshot.zone_id = Some(103);
        snapshot.entities.push(kuluu_snapshot::Entity {
            id: 1,
            act_index: 1,
            kind: kuluu_snapshot::EntityKind::Mob,
            name: Some("Hare".into()),
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(0),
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
            status: 1,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        });
        app.world_mut()
            .entity_mut(actor_entity)
            .insert(crate::defeat_latch::DeadFromAction::default());

        tick(&mut app);
        let actor = app.world().get::<FfxiRenderActor>(actor_entity).unwrap();
        assert!(actor.inputs.dead, "the Defeated latch holds the death pose");
        assert!(app
            .world()
            .entity(actor_entity)
            .contains::<crate::defeat_latch::DeadFromAction>());

        // Raise: the wire hp_pct goes 0 -> >0. The removal is a command (scheduler_runtime.rs
        // DeadFromAction), so it lands after this frame's pose pass; from the next frame the
        // latch is gone and dead false.
        set_hp(&mut app, 1, Some(50));
        tick(&mut app);
        tick(&mut app);
        assert!(
            !app.world()
                .entity(actor_entity)
                .contains::<crate::defeat_latch::DeadFromAction>(),
            "the raise clears the Defeated latch"
        );
        assert!(
            no_dead_routine(&mut app),
            "a raise must not re-fire the dead routine"
        );
        let actor = app.world().get::<FfxiRenderActor>(actor_entity).unwrap();
        assert!(!actor.inputs.dead, "the wire hp_pct owns death state again");

        // Idle within the death-clip length: with no collapse clip to play (or once it has run),
        // the pose resolves back to the idle family (ffxi-actor/src/actor_state.rs
        // idle_animation_id).
        let bound = death_collapse_clip(&actor.routines)
            .map_or(1.0, |(_, f)| f.max(1.0))
            .ceil() as usize
            + 2;
        for _ in 0..bound {
            tick(&mut app);
        }
        let actor = app.world().get::<FfxiRenderActor>(actor_entity).unwrap();
        assert!(
            actor
                .last_clip
                .is_some_and(|c| c.parameterized_match(&DatId::from_str("idl?"))),
            "the raised mob returns to idle within the death-clip length"
        );

        // Self case after a login on a corpse: self's entity hp_pct keeps the login value 0 (it
        // only updates when CHAR_PC carries UPDATE_HP), so death and raise both arrive through
        // the party row / homepoint timer channel that self_dead reads (snapshot.rs
        // resolve_self).
        let loaded = load_pc(&install_root, 1, false, &[], None, None, None)
            .expect("installed retail PC DAT");
        let skin = app
            .world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_skin();
        let self_entity = app
            .world_mut()
            .spawn((
                make_render_actor(&loaded, skin, Vec::new(), 42, 0.0, 1.0),
                GlobalTransform::default(),
                Visibility::Inherited,
            ))
            .id();
        let snapshot = &mut app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot;
        snapshot.self_char_id = Some(42);
        snapshot.entities.push(kuluu_snapshot::Entity {
            id: 42,
            act_index: 42,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: Some("Self".into()),
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(0),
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
            status: 1,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        });
        snapshot.party.push(kuluu_snapshot::PartyMember {
            id: 42,
            act_index: 42,
            name: Some("Self".into()),
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 103,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            is_level_sync: false,
            in_mog_house: false,
            party_no: 0,
        });
        snapshot.death_homepoint_secs = Some(30);
        app.world_mut()
            .entity_mut(self_entity)
            .insert(crate::defeat_latch::DeadFromAction::default());

        tick(&mut app);
        let actor = app.world().get::<FfxiRenderActor>(self_entity).unwrap();
        assert!(
            actor.inputs.dead,
            "the party row / homepoint channel holds self's death pose"
        );

        // Raise: the party row recovers and the homepoint timer clears (snapshot.rs party).
        for m in &mut app
            .world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .party
        {
            if m.id == 42 {
                m.hp = 500;
                m.hp_pct = 50;
            }
        }
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .snapshot
            .death_homepoint_secs = None;
        tick(&mut app);
        tick(&mut app);
        // A later snapshot still carries the login hp_pct and must not latch the death again.
        app.world_mut()
            .resource_mut::<kuluu_render_core::snapshot::SceneState>()
            .set_changed();
        tick(&mut app);
        tick(&mut app);
        assert!(
            !app.world()
                .entity(self_entity)
                .contains::<crate::defeat_latch::DeadFromAction>(),
            "the raise clears self's Defeated latch"
        );
        assert!(
            no_dead_routine(&mut app),
            "a raise must not re-fire the dead routine for self"
        );
        let actor = app.world().get::<FfxiRenderActor>(self_entity).unwrap();
        assert!(
            !actor.inputs.dead,
            "the party row / homepoint channel owns self's death state"
        );

        let bound = death_collapse_clip(&actor.routines)
            .map_or(1.0, |(_, f)| f.max(1.0))
            .ceil() as usize
            + 2;
        for _ in 0..bound {
            tick(&mut app);
        }
        let actor = app.world().get::<FfxiRenderActor>(self_entity).unwrap();
        assert!(
            actor
                .last_clip
                .is_some_and(|c| c.parameterized_match(&DatId::from_str("idl?"))),
            "the raised self returns to idle within the death-clip length"
        );
    }

    #[test]
    fn swing_routine_chains_its_later_motion_stages() {
        let mut routines = synth_routines(&[(b"atf0", b"atf?")]);
        let routine = DatId::from_name(b"atf0");
        let first = routines[&routine].stages[0];
        let sched = routines.get_mut(&routine).unwrap();
        for (frame, clip) in [(16, b"ats?"), (38, b"atb?"), (50, b"atb?")] {
            let mut stage = first;
            stage.frame = frame;
            stage.stage.id = *clip;
            sched.stages.push(stage);
        }
        let chain = routine_motion_chain(&routines, routine, DatId::from_name(b"atf?"));
        assert_eq!(
            chain,
            [
                Some(ChainedClip {
                    start: 8.0,
                    stage: unblended(b"ats?"),
                    speed: 1.0,
                }),
                Some(ChainedClip {
                    start: 19.0,
                    stage: unblended(b"atb?"),
                    speed: 1.0,
                }),
            ],
            "the repeat of atb? adds no stage"
        );
        let single = synth_routines(&[(b"ati0", b"at0?")]);
        assert_eq!(
            routine_motion_chain(
                &single,
                DatId::from_name(b"ati0"),
                DatId::from_name(b"at0?")
            ),
            [None; 2]
        );
    }

    #[test]
    fn routine_motion_clip_resolves_first_motion_stage() {
        let routines = synth_routines(&[(b"ati0", b"at0?"), (b"in 0", b"ind?")]);
        assert_eq!(
            routine_motion_clip(&routines, &[], DatId::from_str("ati0")).map(|d| d.as_str()),
            Some("at0?".to_string())
        );

        assert_eq!(
            routine_motion_clip(&routines, &[], DatId::from_str("in 0")).map(|d| d.as_str()),
            Some("ind?".to_string())
        );

        assert_eq!(
            routine_motion_clip(&routines, &[], DatId::from_str("cawh")),
            None
        );
    }

    /// `routines[name]` rebuilt as a routine of links only, in `links` order.
    fn link_only_routine(
        routines: &mut HashMap<DatId, Scheduler>,
        name: &[u8; 4],
        links: &[&[u8; 4]],
    ) {
        let sched = routines
            .get_mut(&DatId::from_name(name))
            .expect("routine to rewrite");
        let template = sched.stages[0];
        sched.stages = links
            .iter()
            .map(|&&id| ffxi_dat::scheduler::TimedStage {
                stage: ffxi_dat::scheduler::SchedulerStage {
                    id,
                    kind: StageKind::SubRoutine,
                    ..template.stage
                },
                ..template
            })
            .collect();
    }

    #[test]
    fn a_wind_up_without_a_motion_stage_takes_the_linked_routines_clip() {
        let mut routines =
            synth_routines(&[(b"cate", b"xxx?"), (b"nerm", b"xxx?"), (b"cast", b"ma0?")]);
        link_only_routine(&mut routines, b"cate", &[b"nerm", b"cast"]);
        link_only_routine(&mut routines, b"nerm", &[b"none"]);
        let cate = DatId::from_str("cate");
        assert_eq!(routine_motion_clip(&routines, &[], cate), None);
        assert_eq!(
            linked_motion_stage(&routines, cate).map(|stage| stage.clip.as_str()),
            Some("ma0?".to_string())
        );
    }

    #[test]
    fn a_routine_link_cycle_ends_without_a_clip() {
        let mut routines = synth_routines(&[(b"cate", b"xxx?"), (b"cast", b"xxx?")]);
        link_only_routine(&mut routines, b"cate", &[b"cast"]);
        link_only_routine(&mut routines, b"cast", &[b"cate"]);
        assert_eq!(
            linked_motion_stage(&routines, DatId::from_str("cate")),
            None
        );
    }

    // Retail-DAT guard (skips without an install): Ooze, model 292.
    #[test]
    fn the_installed_ooze_cate_reaches_its_cast_clip() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(bytes) = std::fs::read(root.root().join("ROM").join("4").join("123.DAT")) else {
            return;
        };
        let (schedulers, _, _) = kuluu_render_gfx::action_assets::parse_action_bytes(&bytes);
        let routines: HashMap<DatId, Scheduler> = schedulers
            .into_iter()
            .map(|s| (DatId::from_name(&s.name), s))
            .collect();
        let cate = DatId::from_str("cate");
        assert_eq!(routine_motion_clip(&routines, &[], cate), None);
        assert_eq!(
            linked_motion_stage(&routines, cate).map(|stage| stage.clip.as_str()),
            Some("ma0?".to_string())
        );
    }

    #[test]
    fn settle_motion_stage_is_the_stage_after_the_wind_up() {
        let mut routines = synth_routines(&[(b"cait", b"mi0?"), (b"cast", b"mb0?")]);
        let wind_up = routine_motion_clip(&routines, &[], DatId::from_str("cait")).unwrap();
        assert_eq!(
            settle_motion_stage(&routines, DatId::from_str("cait"), wind_up),
            None,
            "a routine with one Motion stage has nothing to hand off to"
        );

        let stage = routines[&DatId::from_str("cait")].stages[0];
        routines
            .get_mut(&DatId::from_str("cait"))
            .unwrap()
            .stages
            .push(ffxi_dat::scheduler::TimedStage {
                stage: ffxi_dat::scheduler::SchedulerStage {
                    clock_window: None,
                    hand_off_to: None,
                    routine_call: 0,
                    id: *b"mi1?",
                    ..stage.stage
                },
                ..stage
            });
        assert_eq!(
            settle_motion_stage(&routines, DatId::from_str("cait"), wind_up)
                .map(|stage| stage.clip.as_str()),
            Some("mi1?".to_string())
        );

        let cast = routine_motion_clip(&routines, &[], DatId::from_str("cast")).unwrap();
        assert_eq!(
            settle_motion_stage(&routines, DatId::from_str("cast"), cast),
            None,
            "the magic cast pose loops its single stage; it never settles elsewhere"
        );
    }

    // Retail-DAT guard (skips without an install). An item use has an activation window the
    // server times (vendor/server/src/map/ai/states/item_state.cpp CItemState::Update reads
    // `item_usable.activation`), and `cait` is authored to cover it: a short wind-up plus a
    // settled stage several times its length. Stopping at the wind-up drops the character back
    // to idle while the use is still running.
    #[test]
    fn a_transition_to_idle_stage_ends_the_finish_clip_early() {
        let Some(loaded) = load_hume_m() else {
            return;
        };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        let clip = DatId::from_str("mi3?");
        actor.begin_item_motion(
            clip,
            CompletionMotion {
                local_clips: &[],
                duration_frames: 160.0,
                max_loops: 1,
                transition_in: HalfFrames::ZERO,
                transition_out: HalfFrames::ZERO,
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        assert!(actor.has_action(), "the finish clip is still playing");
        actor.transition_to_idle(20.0);
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        assert!(!actor.has_action(), "idle takes the pose at once");
        assert_eq!(body_clip(&actor).as_deref(), Some("idl0"));
    }

    // A job ability routine holds its last Motion stage with no loop limit and ends it only with
    // stage 0x28: DAT 4692 `mot1` loops `cm1?`, then carries a transition time of 30.
    #[test]
    fn a_transition_to_idle_stage_ends_an_ability_pose_with_no_loop_limit() {
        let Some(loaded) = load_hume_m() else {
            return;
        };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.begin_completion_motion(
            DatId::from_str("mi3?"),
            CompletionMotion {
                local_clips: &[],
                duration_frames: 120.0,
                max_loops: 0,
                transition_in: HalfFrames::ZERO,
                transition_out: HalfFrames::ZERO,
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        for _ in 0..600 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert!(actor.has_action(), "the pose holds without the stage");
        actor.transition_to_idle(30.0);
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        assert!(!actor.has_action());
        assert_eq!(body_clip(&actor).as_deref(), Some("idl0"));
    }

    #[test]
    fn an_item_use_holds_its_settled_stage_past_the_wind_up() {
        let Some(loaded) = load_hume_m() else {
            return;
        };
        let routines = loaded.all_routines();
        let routine = DatId::from_str("cait");
        let wind_up = routine_motion_clip(&routines, &[], routine).expect("HumeM cait wind-up");
        let settled = settle_motion_stage(&routines, routine, wind_up).expect("HumeM cait settles");

        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        let len = rest_clip_len_frames(&actor.battle_clips, wind_up)
            .max(rest_clip_len_frames(&actor.animations, wind_up));
        assert!(len > 0.0, "HumeM ships the wind-up clip");
        actor.action = Some(ActionPlayback {
            clip_id: wind_up,
            looping: false,
            remaining: len,
            num_loops: None,
            transition_in: LOCOMOTION_XFADE_IN,
            transition_out: LOCOMOTION_XFADE_OUT,
            cast_pose: false,
            settle: Some(settled),
            authored_rate: None,
            item_preparation: true,
            chain: [None; 2],
            elapsed: 0.0,
            yields_to_pick: false,
            holds_through_replay: false,
            yields_to_status: false,
            turn: false,
            unended_from: None,
            ends_on_sit_change: false,
            drawn: false,
            routine: None,

            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        });

        advance_actor_pose_standalone(&mut actor, 1.0, None);
        assert!(
            actor
                .last_clip
                .is_some_and(|c| c.parameterized_match(&wind_up)),
            "the wind-up plays first"
        );

        // Well past the wind-up's own length, and past anything the activation window could be
        // (item_state.cpp CItemState::Update).
        for _ in 0..(len as usize * 8) {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert!(
            actor
                .last_clip
                .is_some_and(|c| c.parameterized_match(&settled.clip)),
            "the settled stage owns the pose until the use resolves"
        );
    }

    // Retail-DAT guard (skips without an install). Moving ends an item preparation before the
    // server's `spit` arrives (docs/item-use-precision-observations.json `interrupt`). A held
    // spell cast keeps its pose under the same input.
    #[test]
    fn moving_ends_an_item_preparation_but_not_a_cast() {
        let Some(loaded) = load_hume_m() else {
            return;
        };
        let routines = loaded.all_routines();
        let routine = DatId::from_str("cait");
        let wind_up = routine_motion_clip(&routines, &[], routine).expect("HumeM cait wind-up");
        let settled = settle_motion_stage(&routines, routine, wind_up).expect("HumeM cait settles");
        let playback = |item_preparation: bool| ActionPlayback {
            clip_id: wind_up,
            looping: !item_preparation,
            remaining: CAST_TIMEOUT_FRAMES,
            num_loops: None,
            transition_in: LOCOMOTION_XFADE_IN,
            transition_out: LOCOMOTION_XFADE_OUT,
            cast_pose: !item_preparation,
            settle: item_preparation.then_some(settled),
            authored_rate: None,
            item_preparation,
            chain: [None; 2],
            elapsed: 0.0,
            yields_to_pick: false,
            holds_through_replay: false,
            yields_to_status: false,
            turn: false,
            unended_from: None,
            ends_on_sit_change: false,
            drawn: false,
            routine: None,

            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        };

        for item_preparation in [true, false] {
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            actor.action = Some(playback(item_preparation));
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            assert!(actor.action.is_some(), "standing keeps the pose");

            actor.inputs.moving = true;
            actor.inputs.forward_vel = 1.0;
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            assert_eq!(
                actor.action.is_none(),
                item_preparation,
                "item_preparation={item_preparation}"
            );

            actor.inputs.moving = false;
            actor.inputs.forward_vel = 0.0;
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            assert_eq!(
                actor.action.is_none(),
                item_preparation,
                "stopping does not bring the preparation back"
            );
        }
    }

    // Retail-DAT guard (skips without an install): the cast-start effects now run through the
    // scheduler with Motion stages suppressed (kuluu-ky8c), so the overlay must remain the sole
    // owner of the looping cast pose — HumeM's `cabk` still yields its mb0? clip here.
    #[test]
    fn cast_overlay_still_owns_the_looping_pose() {
        let (routine, looping) =
            action_routine(MAGIC_START_CATEGORY, 0, Some("bk"), None).expect("black magic poses");
        assert_eq!(routine.as_str(), "cabk");
        assert!(looping, "the cast pose loops until the cast resolves");

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let Ok(loc) = root.resolve(ffxi_dat::file_ids::HUME_M_SKELETON_FILE) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        let (schedulers, _, _) = kuluu_render_gfx::action_assets::parse_action_bytes(&bytes);
        let routines: HashMap<DatId, Scheduler> = schedulers
            .into_iter()
            .map(|s| (DatId::from_name(&s.name), s))
            .collect();
        assert_eq!(
            routine_motion_clip(&routines, &[], routine).map(|d| d.as_str()),
            Some("mb0?".to_string()),
            "the cast pose clip is still resolved from the caster's own routine"
        );
    }

    // Retail-DAT guard (skips without an install). The melee hit chain resolves `ef h` (the hit
    // spark) and `se h`/`skaz` (the impact/whoosh) out of the EQUIPPED WEAPON's DAT, and `chit`
    // out of the skeleton — research/xim EffectRoutineInstance.kt searchAssociatedDir
    // walks every one of the actor's animation directories (unverified lead). load_pc drops an equipment file whose
    // `collect_skel_meshes()` is empty, so a weapon that stops contributing meshes would silently
    // take the whole spark chain with it.
    #[test]
    fn equipped_weapon_routines_reach_the_actor_lookup() {
        use crate::look_resolver::equipment_dat_id;
        const HUME_M: u8 = 1;
        const MAIN_HAND_SLOT: u8 = 6;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        let main_weapon =
            equipment_dat_id(&dll, MAIN_HAND_SLOT, 0, HUME_M).expect("HumeM main-hand model 0");
        let mut equipment = vec![main_weapon];
        equipment.extend((1u8..=5).filter_map(|slot| equipment_dat_id(&dll, slot, 0, HUME_M)));
        let actor = load_pc(
            &root,
            HUME_M,
            false,
            &equipment,
            None,
            Some(main_weapon),
            None,
        )
        .expect("load Hume M with a main-hand weapon");
        for id in ["ef h", "se h", "skaz", "chit"] {
            assert!(
                actor.routines.contains_key(&DatId::from_str(id)),
                "actor routine lookup is missing `{id}`"
            );
        }
    }

    #[test]
    fn action_routing_maps_categories() {
        let r = |k, cmd_arg, suffix, animation| {
            action_routine(k, cmd_arg, suffix, animation).map(|(d, looping)| (d.as_str(), looping))
        };

        assert_eq!(r(1, 0, None, None), Some(("ati0".to_string(), false)));

        assert_eq!(r(1, 0, None, Some(0)), Some(("ati0".to_string(), false)));
        assert_eq!(r(1, 0, None, Some(1)), Some(("bti0".to_string(), false)));
        assert_eq!(r(1, 0, None, Some(2)), Some(("cti0".to_string(), false)));
        assert_eq!(r(1, 0, None, Some(3)), Some(("dti0".to_string(), false)));
        assert_eq!(
            r(1, 0, None, Some(4)),
            Some(("ati0".to_string(), false)),
            "Throw has no limb routine"
        );
        assert_eq!(
            r(1, 0, None, Some(9)),
            Some(("ati0".to_string(), false)),
            "out-of-range falls back"
        );

        assert_eq!(r(8, 0, Some("wh"), None), Some(("cawh".to_string(), true)));

        assert_eq!(r(8, 0, Some("bk"), None), Some(("cabk".to_string(), true)));

        assert_eq!(r(8, 0, None, None), Some(("cast".to_string(), true)));

        const CATE: u32 = 0x65746163;
        const CAIT: u32 = 0x74696163;
        const CALG: u32 = 0x676C6163;

        assert_eq!(r(7, CATE, None, None), Some(("cate".to_string(), false)));
        assert_eq!(
            r(7, 0, None, None),
            Some(("cate".to_string(), false)),
            "fallback"
        );
        assert_eq!(r(9, CAIT, None, None), Some(("cait".to_string(), false)));
        assert_eq!(
            r(9, 0, None, None),
            Some(("cait".to_string(), false)),
            "fallback"
        );
        assert_eq!(r(12, CALG, None, None), Some(("calg".to_string(), true)));
        assert_eq!(
            r(12, 0, None, None),
            Some(("calg".to_string(), true)),
            "fallback"
        );
        assert_eq!(
            r(10, 0, None, None),
            Some(("cast".to_string(), true)),
            "fallback"
        );

        // RangedFinish runs `shlg` once; dispatch_action_overlay resolves it to the weapon's shot.
        assert_eq!(
            r(2, 0, None, None),
            Some(("shlg".to_string(), false)),
            "the ranged finish plays the shot"
        );

        for finish in [3u8, 4, 5, 6, 0] {
            assert_eq!(
                r(finish, 0, None, None),
                None,
                "category {finish} should not pose"
            );
        }
    }

    // An interrupted aim re-issues the ranged-start category carrying the
    // SkillInterrupt animation (vendor/server/src/map/action/interrupts.cpp
    // RangedInterrupt): the looping aim pose must drop, while a plain start
    // still arms it.
    #[test]
    fn ranged_interrupt_drops_the_aiming_pose() {
        use bevy::ecs::system::RunSystemOnce;

        const CALG: u32 = 0x676C6163;

        let mut world = World::new();
        world.init_resource::<kuluu_render_core::snapshot::EventLog>();
        world.init_resource::<SpellSuffixCache>();
        world.init_resource::<crate::melee_swing::MeleeTravel>();
        world.init_resource::<ActorDatRoot>();
        world.init_resource::<crate::combat_stance::EntityMotion>();
        let skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let mut actor = render_actor_for_test(skeleton, vec![Mat4::IDENTITY]);
        actor.world_id = 7;
        actor.routines = Arc::new(synth_routines(&[(b"calg", b"cl0?")]));
        let ent = world.spawn(actor).id();

        let run_overlay = |world: &mut World| {
            world
                .run_system_once(
                    |events: Res<kuluu_render_core::snapshot::EventLog>,
                     motion: Res<crate::combat_stance::EntityMotion>,
                     travel_memo: ResMut<crate::melee_swing::MeleeTravel>,
                     q: Query<&mut FfxiRenderActor>,
                     running: Query<(
                        &kuluu_render_core::components::WorldEntity,
                        &crate::routine_timeline::ActiveSchedulers,
                    )>,
                     last: Local<u64>,
                     suffix: ResMut<SpellSuffixCache>,
                     root: Res<ActorDatRoot>| {
                        dispatch_action_overlay(
                            events,
                            motion,
                            travel_memo,
                            q,
                            running,
                            last,
                            suffix,
                            root,
                            None,
                            None,
                            None,
                        )
                    },
                )
                .unwrap();
        };

        let ranged = |animation: Option<u16>| kuluu_snapshot::ViewerEvent::ActionStarted {
            actor_id: 7,
            action_id: CALG,
            action_kind: ffxi_proto::melee::CATEGORY_RANGED_START,
            target_id: None,
            result: None,
            animation,
            outcome: None,
            first_value: None,
            first_resolution: None,
        };

        // The aim start arms the looping pose.
        world
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(ranged(None));
        run_overlay(&mut world);
        {
            let mut em = world.entity_mut(ent);
            let actor = em.get_mut::<FfxiRenderActor>().unwrap();
            assert!(
                actor.action.is_some_and(|a| a.looping),
                "a ranged start arms the looping aim pose"
            );
        }

        // The interrupt (start category + SkillInterrupt animation) drops it.
        world
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(ranged(Some(ffxi_proto::melee::RANGED_INTERRUPT_ANIMATION)));
        run_overlay(&mut world);
        {
            let mut em = world.entity_mut(ent);
            let actor = em.get_mut::<FfxiRenderActor>().unwrap();
            assert!(actor.action.is_none(), "the interrupt drops the aim pose");
        }
    }

    // Retail-DAT guard (skips without an install). The item finish carries no motion of its
    // own, so the preparation pose outlasts it.
    #[test]
    fn an_item_finish_keeps_the_preparation_pose_until_its_motion_starts() {
        use bevy::ecs::system::RunSystemOnce;
        let Some(loaded) = load_hume_m() else {
            return;
        };
        let actor = make_render_actor(&loaded, 0, Vec::new(), 7, 0.0, 1.0);
        let (mut world, ent) = ranged_overlay_world(actor);
        let mut run = |action_kind: u8, animation: Option<u16>| {
            world
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::ActionStarted {
                    actor_id: 7,
                    action_id: 4_181,
                    action_kind,
                    target_id: None,
                    result: None,
                    animation,
                    outcome: None,
                    first_value: None,
                    first_resolution: None,
                });
            world.run_system_once(dispatch_action_overlay).unwrap();
            world
                .get::<FfxiRenderActor>(ent)
                .unwrap()
                .action
                .map(|a| a.item_preparation)
        };
        assert_eq!(
            run(ffxi_proto::melee::CATEGORY_ITEM_START, None),
            Some(true)
        );
        assert_eq!(
            run(ffxi_proto::melee::CATEGORY_ITEM_FINISH, Some(55)),
            Some(true)
        );
    }

    /// Feeds item-use action events for actor 7 through the overlay.
    fn dispatch_item_action(world: &mut World, action_kind: u8, action_id: u32, anim: Option<u16>) {
        use bevy::ecs::system::RunSystemOnce;
        world
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id: 7,
                action_id,
                action_kind,
                target_id: None,
                result: None,
                animation: anim,
                outcome: None,
                first_value: None,
                first_resolution: None,
            });
        world.run_system_once(dispatch_action_overlay).unwrap();
    }

    // Retail-DAT guard (skips without an install). A finished use plays its finish motion and
    // then holds nothing: the reference returns to idle
    // (docs/motion-standup-turn-ready-paired-implement-084c-w422-20261225.json
    // `item_use_move_during_ready_pose`).
    #[test]
    fn an_item_start_then_finish_leaves_no_held_pose() {
        let Some(loaded) = load_hume_m() else {
            return;
        };
        let actor = make_render_actor(&loaded, 0, Vec::new(), 7, 0.0, 1.0);
        let (mut world, ent) = ranged_overlay_world(actor);
        dispatch_item_action(
            &mut world,
            ffxi_proto::melee::CATEGORY_ITEM_START,
            4_112,
            None,
        );
        assert!(world.get::<FfxiRenderActor>(ent).unwrap().has_action());
        dispatch_item_action(
            &mut world,
            ffxi_proto::melee::CATEGORY_ITEM_FINISH,
            4_112,
            Some(30),
        );

        let mut actor = world.get_mut::<FfxiRenderActor>(ent).unwrap();
        actor.begin_item_motion(
            DatId::from_str("mi3?"),
            CompletionMotion {
                local_clips: &[],
                duration_frames: 80.0,
                max_loops: 1,
                transition_in: HalfFrames::ZERO,
                transition_out: HalfFrames::ZERO,
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        for _ in 0..240 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert!(!actor.has_action(), "no pose stays held after the finish");
    }

    // Retail-DAT guard (skips without an install). The server's `spit` ends the preparation
    // pose, and the reference plays no finish clip
    // (docs/motion-standup-turn-ready-paired-implement-084c-w422-20261225.json
    // `item_use_move_during_ready_pose`).
    #[test]
    fn an_item_start_then_interrupt_leaves_no_held_pose() {
        let Some(loaded) = load_hume_m() else {
            return;
        };
        let actor = make_render_actor(&loaded, 0, Vec::new(), 7, 0.0, 1.0);
        let (mut world, ent) = ranged_overlay_world(actor);
        dispatch_item_action(
            &mut world,
            ffxi_proto::melee::CATEGORY_ITEM_START,
            4_112,
            None,
        );
        assert!(world.get::<FfxiRenderActor>(ent).unwrap().has_action());
        dispatch_item_action(
            &mut world,
            ffxi_proto::melee::CATEGORY_ITEM_START,
            u32::from_le_bytes(*b"spit"),
            None,
        );
        assert!(!world.get::<FfxiRenderActor>(ent).unwrap().has_action());
    }

    // Retail-DAT guard (skips without an install).
    #[test]
    fn an_item_start_without_the_item_plugin_holds_no_pose() {
        let Some(loaded) = load_hume_m() else {
            return;
        };
        let actor = make_render_actor(&loaded, 0, Vec::new(), 7, 0.0, 1.0);
        let (mut world, ent) = ranged_overlay_world(actor);
        world.remove_resource::<crate::item_use_presentation::ItemUsePresentation>();
        dispatch_item_action(
            &mut world,
            ffxi_proto::melee::CATEGORY_ITEM_START,
            4_112,
            None,
        );
        assert!(!world.get::<FfxiRenderActor>(ent).unwrap().has_action());
    }

    pub(super) fn ranged_overlay_world(actor: FfxiRenderActor) -> (World, Entity) {
        let mut world = World::new();
        world.init_resource::<kuluu_render_core::snapshot::EventLog>();
        world.init_resource::<SpellSuffixCache>();
        world.init_resource::<crate::melee_swing::MeleeTravel>();
        world.init_resource::<ActorDatRoot>();
        world.init_resource::<crate::combat_stance::EntityMotion>();
        world.insert_resource(crate::item_use_presentation::ItemUsePresentation);
        let ent = world.spawn(actor).id();
        (world, ent)
    }

    // docs/dual-wield-swing-tempo-20261217-w78.json: the body of each swing in a round of
    // several swings plays at the routine's speed, 1/0.7; a one-swing round keeps the natural rate.
    #[test]
    fn a_swing_of_a_multi_swing_round_plays_its_body_faster() {
        use crate::melee_swing::follow_up_swing::{
            release_follow_up_swings, round_swing_speed, FollowUpSwings,
        };
        use bevy::ecs::system::RunSystemOnce;

        let swing_rate = |follow_up_count: usize| -> Option<f32> {
            let skeleton = Skeleton {
                id: DatId::from_str("test"),
                joints: Vec::new(),
                references: Vec::new(),
                bounding_boxes: Vec::new(),
                look_at_limits: Vec::new(),
            };
            let mut actor = render_actor_for_test(skeleton, vec![Mat4::IDENTITY]);
            actor.world_id = 1;
            actor.routines = Arc::new(synth_routines(&[(b"ati0", b"at0?")]));
            let (mut world, ent) = ranged_overlay_world(actor);
            world.init_resource::<Time>();
            world.init_resource::<FollowUpSwings>();
            let right = ffxi_proto::melee::AttackAnimation::RightAttack.to_wire();
            let mut log = world.resource_mut::<kuluu_render_core::snapshot::EventLog>();
            log.push(kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id: 1,
                action_id: 0,
                action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                target_id: Some(2),
                result: Some((0, right)),
                animation: Some(right),
                outcome: None,
                first_value: None,
                first_resolution: None,
            });
            if follow_up_count > 0 {
                log.push(kuluu_snapshot::ViewerEvent::FollowUpSwings {
                    actor_id: 1,
                    target_id: 2,
                    swings: vec![
                        kuluu_snapshot::FollowUpSwing {
                            result: (0, right),
                            outcome: (0, 1, 0),
                            value: 1,
                        };
                        follow_up_count
                    ],
                });
            }
            world.run_system_once(release_follow_up_swings).unwrap();
            world
                .run_system_once(
                    |events: Res<kuluu_render_core::snapshot::EventLog>,
                     motion: Res<crate::combat_stance::EntityMotion>,
                     travel_memo: ResMut<crate::melee_swing::MeleeTravel>,
                     q: Query<&mut FfxiRenderActor>,
                     running: Query<(
                        &kuluu_render_core::components::WorldEntity,
                        &crate::routine_timeline::ActiveSchedulers,
                    )>,
                     last: Local<u64>,
                     suffix: ResMut<SpellSuffixCache>,
                     root: Res<ActorDatRoot>,
                     follow_ups: Option<Res<FollowUpSwings>>| {
                        dispatch_action_overlay(
                            events,
                            motion,
                            travel_memo,
                            q,
                            running,
                            last,
                            suffix,
                            root,
                            follow_ups,
                            None,
                            None,
                        )
                    },
                )
                .unwrap();
            let action = world.entity(ent).get::<FfxiRenderActor>()?.action?;
            assert_eq!(action.clip_id, DatId::from_str("at0?"));
            action.authored_rate
        };

        assert_eq!(
            swing_rate(0),
            None,
            "a one-swing round keeps the natural rate"
        );
        assert_eq!(
            swing_rate(1),
            Some(round_swing_speed(true)),
            "the first swing of a two-swing round plays at the round speed"
        );
    }

    fn push_and_dispatch(world: &mut World, actor_id: u32, kind: u8, animation: Option<u16>) {
        use bevy::ecs::system::RunSystemOnce;
        const CALG: u32 = 0x676C6163;
        const CASO: u32 = 0x6F736163;
        world
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id,
                action_id: match kind {
                    ffxi_proto::melee::CATEGORY_RANGED_START => CALG,
                    MAGIC_START_CATEGORY => CASO,
                    _ => 0,
                },
                action_kind: kind,
                target_id: None,
                result: None,
                animation,
                outcome: None,
                first_value: None,
                first_resolution: None,
            });
        world
            .run_system_once(
                |events: Res<kuluu_render_core::snapshot::EventLog>,
                 motion: Res<crate::combat_stance::EntityMotion>,
                 travel_memo: ResMut<crate::melee_swing::MeleeTravel>,
                 q: Query<&mut FfxiRenderActor>,
                 running: Query<(
                    &kuluu_render_core::components::WorldEntity,
                    &crate::routine_timeline::ActiveSchedulers,
                )>,
                 last: Local<u64>,
                 suffix: ResMut<SpellSuffixCache>,
                 root: Res<ActorDatRoot>| {
                    dispatch_action_overlay(
                        events,
                        motion,
                        travel_memo,
                        q,
                        running,
                        last,
                        suffix,
                        root,
                        None,
                        None,
                        None,
                    )
                },
            )
            .unwrap();
    }

    /// Retail-shaped ranged routines: `calg`/`shlg` carry only the equipment-motion stage, and the
    /// bow's `lc06` winds up then holds while `ls06` shoots once.
    fn retail_shaped_ranged_routines() -> HashMap<DatId, Scheduler> {
        let mut routines = synth_routines(&[
            (b"calg", b"\0\0\0\0"),
            (b"shlg", b"\0\0\0\0"),
            (b"lc06", b"yu0?"),
            (b"ls06", b"yu2?"),
        ]);
        for (name, opcode) in [
            ("calg", ffxi_dat::scheduler::EQUIPMENT_CHARGE_OPCODE),
            ("shlg", ffxi_dat::scheduler::EQUIPMENT_RELEASE_OPCODE),
        ] {
            let stage = &mut routines.get_mut(&DatId::from_str(name)).unwrap().stages[0];
            stage.stage.kind = StageKind::Unknown;
            stage.stage.raw_type = opcode;
        }
        let hold = synth_routines(&[(b"lc06", b"yu1?")])[&DatId::from_str("lc06")].stages[0];
        routines
            .get_mut(&DatId::from_str("lc06"))
            .unwrap()
            .stages
            .push(ffxi_dat::scheduler::TimedStage { frame: 116, ..hold });
        routines
    }

    // The ranged start and finish name their motion from the ranged model's Info byte: a bow
    // aims with lc06, the interrupt drops the aim, and the finish shoots once with ls06.
    #[test]
    fn ranged_start_aims_through_the_range_byte_and_the_interrupt_drops_it() {
        let skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let mut actor = render_actor_for_test(skeleton, vec![Mat4::IDENTITY]);
        actor.world_id = 7;
        actor.ranged_info = Some(6);
        actor.routines = Arc::new(retail_shaped_ranged_routines());
        let (mut world, ent) = ranged_overlay_world(actor);
        let action = |world: &mut World| world.get::<FfxiRenderActor>(ent).unwrap().action;
        let start = ffxi_proto::melee::CATEGORY_RANGED_START;

        push_and_dispatch(&mut world, 7, start, None);
        let aim = action(&mut world).expect("the start arms the aim");
        assert_eq!(aim.clip_id, DatId::from_str("yu0?"), "wind-up first");
        assert_eq!(
            aim.settle.map(|stage| stage.clip),
            Some(DatId::from_str("yu1?")),
            "then the hold"
        );
        assert!(aim.held());

        push_and_dispatch(
            &mut world,
            7,
            start,
            Some(ffxi_proto::melee::RANGED_INTERRUPT_ANIMATION),
        );
        assert!(
            action(&mut world).is_none(),
            "the interrupt leaves no held pose"
        );

        // An unset Info byte names no routine, so the start plays nothing.
        world.get_mut::<FfxiRenderActor>(ent).unwrap().ranged_info = Some(ffxi_dat::cib::CIB_UNSET);
        push_and_dispatch(&mut world, 7, start, None);
        assert!(action(&mut world).is_none());

        world.get_mut::<FfxiRenderActor>(ent).unwrap().ranged_info = Some(6);
        push_and_dispatch(&mut world, 7, start, None);
        push_and_dispatch(
            &mut world,
            7,
            ffxi_proto::melee::CATEGORY_RANGED_FINISH,
            None,
        );
        let shot = action(&mut world).expect("the finish shoots");
        assert_eq!(shot.clip_id, DatId::from_str("yu2?"));
        assert!(!shot.held(), "the shot plays once");
    }

    // A song cast names its motion through the same equipment-motion stage, in song mode: the
    // instrument's Info byte 1 picks `lc01`, whose clips scale the instrument into view.
    #[test]
    fn song_cast_plays_the_instrument_charge_routine() {
        let skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let mut actor = render_actor_for_test(skeleton, vec![Mat4::IDENTITY]);
        actor.world_id = 7;
        actor.ranged_info = Some(1);
        let mut routines = synth_routines(&[
            (b"caso", b"\0\0\0\0"),
            (b"lc01", b"sf0?"),
            (b"lc00", b"sk1?"),
        ]);
        let caso = routines.get_mut(&DatId::from_str("caso")).unwrap();
        caso.stages[0].stage.kind = StageKind::Unknown;
        caso.stages[0].stage.raw_type = ffxi_dat::scheduler::EQUIPMENT_CHARGE_OPCODE;
        caso.stages[0].stage.id = 1u32.to_le_bytes();
        let instrument = routines.get_mut(&DatId::from_str("lc01")).unwrap();
        let mut hold = instrument.stages[0];
        hold.stage.id = *b"sf1?";
        instrument.stages.push(hold);
        actor.routines = Arc::new(routines);
        let (mut world, ent) = ranged_overlay_world(actor);

        push_and_dispatch(&mut world, 7, MAGIC_START_CATEGORY, None);
        let song = world.get::<FfxiRenderActor>(ent).unwrap().action;
        let song = song.expect("the song arms");
        assert_eq!(song.clip_id, DatId::from_str("sf0?"));
        assert!(!song.looping, "the wind-up plays once");
        assert_eq!(
            song.settle.map(|stage| stage.clip),
            Some(DatId::from_str("sf1?"))
        );

        // With no instrument the reference sings with the `lc00` voice pose.
        world.get_mut::<FfxiRenderActor>(ent).unwrap().ranged_info = None;
        push_and_dispatch(&mut world, 7, MAGIC_START_CATEGORY, None);
        let voice = world.get::<FfxiRenderActor>(ent).unwrap().action;
        let voice = voice.expect("the voice song arms");
        assert_eq!(voice.clip_id, DatId::from_str("sk1?"));
        assert!(voice.looping, "the one stage loops until the release");
    }

    // With the installed Hume data, each ranged weapon draws its weapon only while the aim and the
    // shot play: the authored scale of the ranged branch (joints 89-93) grows during the wind-up,
    // holds, and falls back to zero at the end of the shot.
    #[test]
    fn installed_ranged_attack_shows_the_weapon_only_for_the_aim_and_the_shot() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        if !root.profile().name().starts_with("retail-2026") {
            return;
        }
        let dll = main_dll_for_root(root.root()).expect("qualified install has its model table");
        // Bow, gun, chakram, crossbow: docs/ranged-attack-motion-observations.json.
        for (model, range_byte, wind_up, hold, shot) in [
            (40, 6, "yu0?", "yu1?", "yu2?"),
            (143, 3, "gu0?", "gu1?", "gu2?"),
            (27, 4, "na0?", "na1?", "na2?"),
            (56, 3, "gu0?", "gu1?", "gu2?"),
        ] {
            let ranged = crate::look_resolver::equipment_dat_id(&dll, 8, model, 1).unwrap();
            assert_eq!(
                ranged_info_byte(&root, ranged),
                Some(range_byte),
                "model {model}"
            );
            let mut equipment = default_pc_equipment(&dll, 1);
            equipment.push(ranged);
            let mut loaded = load_pc(&root, 1, false, &equipment, None, None, None).unwrap();
            loaded.ranged_info = ranged_info_byte(&root, ranged);
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 7, 0.0, 1.0);
            actor.inputs = inputs_for_pose(PoseState::Idle, false);
            let (mut world, ent) = ranged_overlay_world(actor);
            let branch_scale = |actor: &FfxiRenderActor| {
                let m = actor.world_pose()[89];
                (m.x_axis.length() + m.y_axis.length() + m.z_axis.length()) / 3.0
            };
            let step = |world: &mut World, frames: usize| {
                let mut actor = world.get_mut::<FfxiRenderActor>(ent).unwrap();
                let mut max = 0.0_f32;
                for _ in 0..frames {
                    advance_actor_pose_standalone(&mut actor, 1.0, None);
                    max = max.max(branch_scale(&actor));
                }
                (max, branch_scale(&actor))
            };

            let (_, idle) = step(&mut world, 4);
            assert!(idle < 1e-4, "model {model}: hidden at idle ({idle})");

            push_and_dispatch(
                &mut world,
                7,
                ffxi_proto::melee::CATEGORY_RANGED_START,
                None,
            );
            let aim = world.get::<FfxiRenderActor>(ent).unwrap().action.unwrap();
            assert_eq!(aim.clip_id, DatId::from_str(wind_up), "model {model}");
            assert_eq!(
                aim.settle.map(|stage| stage.clip),
                Some(DatId::from_str(hold)),
                "model {model}"
            );
            let (_, aiming) = step(&mut world, 90);
            assert!(
                aiming > 0.5,
                "model {model}: visible while aiming ({aiming})"
            );
            assert_eq!(
                world
                    .get::<FfxiRenderActor>(ent)
                    .unwrap()
                    .action
                    .map(|a| a.clip_id),
                Some(DatId::from_str(hold)),
                "model {model}: the aim holds"
            );

            push_and_dispatch(
                &mut world,
                7,
                ffxi_proto::melee::CATEGORY_RANGED_FINISH,
                None,
            );
            let fired = world.get::<FfxiRenderActor>(ent).unwrap().action.unwrap();
            assert_eq!(fired.clip_id, DatId::from_str(shot), "model {model}");
            let (shooting, _) = step(&mut world, 10);
            assert!(shooting > 0.5, "model {model}: visible as the shot starts");
            let (_, after) = step(&mut world, 200);
            assert!(
                world.get::<FfxiRenderActor>(ent).unwrap().action.is_none(),
                "model {model}: the shot returns to idle"
            );
            assert!(
                after < 1e-4,
                "model {model}: hidden after the shot ({after})"
            );
        }
    }

    // A mob DAT that lacks the spell school's cast routine (cawh & co) still
    // shows the start: the pose falls back to the generic `cast` routine.
    #[test]
    fn a_mob_magic_start_without_the_school_routine_falls_back_to_cast() {
        use bevy::ecs::system::RunSystemOnce;

        const CAWH: u32 = 0x68776163;

        let mut world = World::new();
        world.init_resource::<kuluu_render_core::snapshot::EventLog>();
        world.init_resource::<SpellSuffixCache>();
        world.init_resource::<crate::melee_swing::MeleeTravel>();
        world.init_resource::<ActorDatRoot>();
        world.init_resource::<crate::combat_stance::EntityMotion>();
        let skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let mut actor = render_actor_for_test(skeleton, vec![Mat4::IDENTITY]);
        actor.world_id = 7;
        actor.routines = Arc::new(synth_routines(&[(b"cast", b"cl0?")]));
        let ent = world.spawn(actor).id();

        let run_overlay = |world: &mut World| {
            world
                .run_system_once(
                    |events: Res<kuluu_render_core::snapshot::EventLog>,
                     motion: Res<crate::combat_stance::EntityMotion>,
                     travel_memo: ResMut<crate::melee_swing::MeleeTravel>,
                     q: Query<&mut FfxiRenderActor>,
                     running: Query<(
                        &kuluu_render_core::components::WorldEntity,
                        &crate::routine_timeline::ActiveSchedulers,
                    )>,
                     last: Local<u64>,
                     suffix: ResMut<SpellSuffixCache>,
                     root: Res<ActorDatRoot>| {
                        dispatch_action_overlay(
                            events,
                            motion,
                            travel_memo,
                            q,
                            running,
                            last,
                            suffix,
                            root,
                            None,
                            None,
                            None,
                        )
                    },
                )
                .unwrap();
        };

        let magic_start = kuluu_snapshot::ViewerEvent::ActionStarted {
            actor_id: 7,
            action_id: CAWH,
            action_kind: MAGIC_START_CATEGORY,
            target_id: None,
            result: None,
            animation: None,
            outcome: None,
            first_value: None,
            first_resolution: None,
        };

        world
            .resource_mut::<kuluu_render_core::snapshot::EventLog>()
            .push(magic_start);
        run_overlay(&mut world);
        {
            let mut em = world.entity_mut(ent);
            let actor = em.get_mut::<FfxiRenderActor>().unwrap();
            assert!(
                actor.action.is_some_and(|a| a.looping && a.cast_pose),
                "a magic start without the school routine holds the cast pose"
            );
        }
    }

    // The pose pass must answer a travelling attacker with the routine the scheduler armed: research/xim
    // Actor.kt onAttackMainHand picks `atf0/atl0/atr0/atb0` by direction of travel, so if only
    // `dispatch_melee_action_started` moved, the swing's sound and damage chain run while the body is
    // still holding the standing clip. Each synth routine names its own clip so the assertion can tell
    // which one resolved; the real race weapon DAT shares a lunge between `atf0` and `atb0`
    // (`dat-routine-stages 9672 at`).
    #[test]
    fn a_travelling_swing_poses_its_own_clip() {
        use bevy::ecs::system::RunSystemOnce;

        let pose_for = |routines: &[(&[u8; 4], &[u8; 4])], travel: (f32, f32), victim_x: f32| {
            let mut world = World::new();
            world.init_resource::<kuluu_render_core::snapshot::EventLog>();
            world.init_resource::<SpellSuffixCache>();
            world.init_resource::<crate::melee_swing::MeleeTravel>();
            world.init_resource::<ActorDatRoot>();

            let mut motion = crate::combat_stance::EntityMotion::default();
            motion.by_id.insert(
                1,
                crate::combat_stance::MotionSample {
                    smooth_vx: travel.0,
                    smooth_vz: travel.1,
                    ..Default::default()
                },
            );
            motion.by_id.insert(
                2,
                crate::combat_stance::MotionSample {
                    last_pos: Vec3::new(victim_x, 0.0, 0.0),
                    ..Default::default()
                },
            );
            world.insert_resource(motion);

            let skeleton = Skeleton {
                id: DatId::from_str("test"),
                joints: Vec::new(),
                references: Vec::new(),
                bounding_boxes: Vec::new(),
                look_at_limits: Vec::new(),
            };
            let mut actor = render_actor_for_test(skeleton, vec![Mat4::IDENTITY]);
            actor.world_id = 1;
            actor.routines = Arc::new(synth_routines(routines));
            let ent = world.spawn(actor).id();

            world
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::ActionStarted {
                    actor_id: 1,
                    action_id: 0,
                    action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                    target_id: Some(2),
                    result: None,
                    animation: Some(ffxi_proto::melee::AttackAnimation::RightAttack.to_wire()),
                    outcome: None,
                    first_value: None,
                    first_resolution: None,
                });
            world
                .run_system_once(
                    |events: Res<kuluu_render_core::snapshot::EventLog>,
                     motion: Res<crate::combat_stance::EntityMotion>,
                     travel_memo: ResMut<crate::melee_swing::MeleeTravel>,
                     q: Query<&mut FfxiRenderActor>,
                     running: Query<(
                        &kuluu_render_core::components::WorldEntity,
                        &crate::routine_timeline::ActiveSchedulers,
                    )>,
                     last: Local<u64>,
                     suffix: ResMut<SpellSuffixCache>,
                     root: Res<ActorDatRoot>| {
                        dispatch_action_overlay(
                            events,
                            motion,
                            travel_memo,
                            q,
                            running,
                            last,
                            suffix,
                            root,
                            None,
                            None,
                            None,
                        )
                    },
                )
                .unwrap();
            world
                .entity(ent)
                .get::<FfxiRenderActor>()
                .and_then(|a| a.action.map(|p| p.clip_id.as_str().to_string()))
        };

        const STANDING_AND_RIGHT: &[(&[u8; 4], &[u8; 4])] =
            &[(b"ati0", b"at0?"), (b"atr0", b"amr?")];

        // +Z travel with the target at +X is travel to its right: xim's lateral axis, bearing x UP.
        assert_eq!(
            pose_for(STANDING_AND_RIGHT, (0.0, 1.0), 2.0).as_deref(),
            Some("amr?"),
            "a circling attacker poses the strafe-attack clip"
        );

        assert_eq!(
            pose_for(&[(b"ati0", b"at0?"), (b"atf0", b"amb?")], (1.0, 0.0), 2.0).as_deref(),
            Some("amb?"),
            "an attacker closing on its target poses the advancing clip"
        );

        assert_eq!(
            pose_for(STANDING_AND_RIGHT, (1.0, 0.0), 2.0).as_deref(),
            Some("at0?"),
            "an uncarried direction falls back to the standing limb clip"
        );
        assert_eq!(
            pose_for(STANDING_AND_RIGHT, (0.0, 0.0), 2.0).as_deref(),
            Some("at0?"),
            "a standing attack keeps the standing limb clip"
        );
    }

    // The same resolution over shipped data instead of synth stubs: these are the clip ids the hume_m
    // weapon-motion DAT really carries, so a rewire that quietly keeps asking `at0?` fails here too.
    #[test]
    fn a_travelling_swing_resolves_the_shipped_directional_clip() {
        use bevy::ecs::system::RunSystemOnce;

        const HUME_M: u8 = 1;
        const MAIN_HAND_SLOT: u8 = 6;

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        let main_weapon = crate::look_resolver::equipment_dat_id(&dll, MAIN_HAND_SLOT, 0, HUME_M)
            .expect("Hume M main-hand model 0");
        let loaded = load_pc(
            &root,
            HUME_M,
            false,
            &[main_weapon],
            None,
            Some(main_weapon),
            None,
        )
        .expect("load Hume M with a main-hand weapon");
        let pose_with_travel = |travel: (f32, f32)| -> Option<DatId> {
            let mut world = World::new();
            world.init_resource::<kuluu_render_core::snapshot::EventLog>();
            world.init_resource::<SpellSuffixCache>();
            world.init_resource::<crate::melee_swing::MeleeTravel>();
            world.init_resource::<ActorDatRoot>();
            let mut motion = crate::combat_stance::EntityMotion::default();
            motion.by_id.insert(
                1,
                crate::combat_stance::MotionSample {
                    smooth_vx: travel.0,
                    smooth_vz: travel.1,
                    ..Default::default()
                },
            );
            motion.by_id.insert(
                2,
                crate::combat_stance::MotionSample {
                    last_pos: Vec3::new(2.0, 0.0, 0.0),
                    ..Default::default()
                },
            );
            world.insert_resource(motion);
            let actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            let ent = world.spawn(actor).id();
            world
                .resource_mut::<kuluu_render_core::snapshot::EventLog>()
                .push(kuluu_snapshot::ViewerEvent::ActionStarted {
                    actor_id: 1,
                    action_id: 0,
                    action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                    target_id: Some(2),
                    result: None,
                    animation: Some(ffxi_proto::melee::AttackAnimation::RightAttack.to_wire()),
                    outcome: None,
                    first_value: None,
                    first_resolution: None,
                });
            world
                .run_system_once(
                    |events: Res<kuluu_render_core::snapshot::EventLog>,
                     motion: Res<crate::combat_stance::EntityMotion>,
                     travel_memo: ResMut<crate::melee_swing::MeleeTravel>,
                     q: Query<&mut FfxiRenderActor>,
                     running: Query<(
                        &kuluu_render_core::components::WorldEntity,
                        &crate::routine_timeline::ActiveSchedulers,
                    )>,
                     last: Local<u64>,
                     suffix: ResMut<SpellSuffixCache>,
                     root: Res<ActorDatRoot>| {
                        dispatch_action_overlay(
                            events,
                            motion,
                            travel_memo,
                            q,
                            running,
                            last,
                            suffix,
                            root,
                            None,
                            None,
                            None,
                        )
                    },
                )
                .unwrap();
            world
                .entity(ent)
                .get::<FfxiRenderActor>()
                .and_then(|a| a.action.map(|p| p.clip_id))
        };

        // Which clip each swing names lives in that weapon-animation-type's own DAT: this model
        // resolves `atf0` to `amf?`, while another Hume M motion DAT routes the same routine name to
        // `amb?`. So the mapping is read from the data here rather than quoted - the routine *names*
        // are universal, the clips are not.
        let motion_of = |routine: &str| -> Option<DatId> {
            loaded
                .routines
                .get(&DatId::from_str(routine))
                .and_then(|s| s.stages.iter().find(|t| t.stage.kind == StageKind::Motion))
                .map(|t| DatId(t.stage.id))
        };
        for (routine, clip) in [
            ("ati0", "at0?"),
            ("atf0", "amf?"),
            ("atb0", "amb?"),
            ("atr0", "amr?"),
            ("atl0", "aml?"),
        ] {
            let named =
                motion_of(routine).unwrap_or_else(|| panic!("{routine} has no Motion stage"));
            assert!(
                named.parameterized_match(&DatId::from_str(clip)),
                "{routine} names {}, expected {clip}",
                named.as_str()
            );
        }

        // And the pose pass asks for exactly those: +Z travel with the victim at +X is travel to its
        // right, -Z to its left; a stationary attacker keeps the limb routine.
        let resolve = |travel: (f32, f32), wildcard: &str| {
            let clip =
                pose_with_travel(travel).unwrap_or_else(|| panic!("{wildcard} posed nothing"));
            assert!(
                clip.parameterized_match(&DatId::from_str(wildcard)),
                "travel {travel:?} resolved {}, expected {wildcard}",
                clip.as_str()
            );
        };
        resolve((1.0, 0.0), "amf?");
        resolve((0.0, 1.0), "amr?");
        resolve((-1.0, 0.0), "amb?");
        resolve((0.0, -1.0), "aml?");
        // The standing swing is drawn over the weapon block's `ati?` routines, so either one may answer.
        let standing = pose_with_travel((0.0, 0.0)).expect("standing swing posed nothing");
        assert!(
            ["at0?", "at1?"]
                .iter()
                .any(|wildcard| standing.parameterized_match(&DatId::from_str(wildcard))),
            "standing swing resolved {}, expected at0? or at1?",
            standing.as_str()
        );
    }

    #[test]
    fn engage_machine_draws_then_sheathes() {
        use actor_state::EngageAnimationState as S;
        let routines = synth_routines(&[(b"in 0", b"ind?"), (b"out0", b"otd?")]);

        let anims = vec![synth_anim(b"ind0", 2), synth_anim(b"otd0", 1)];
        let mut m = EngageMachine::NotEngaged;
        let step = |m: &mut EngageMachine, want| {
            advance_engage(
                m,
                want,
                EngageRoutines::default(),
                &routines,
                &anims,
                &[],
                1.0,
            )
        };

        assert_eq!(step(&mut m, true), S::Engaging);
        assert_eq!(step(&mut m, true), S::Engaging);
        assert_eq!(step(&mut m, true), S::Engaged);
        assert_eq!(step(&mut m, true), S::Engaged);

        assert_eq!(step(&mut m, false), S::Disengaging);
        assert_eq!(step(&mut m, false), S::NotEngaged);
        assert_eq!(step(&mut m, false), S::NotEngaged);
    }

    #[test]
    fn engage_machine_snaps_when_transition_clip_absent() {
        use actor_state::EngageAnimationState as S;

        let routines = synth_routines(&[]);
        let anims: Vec<SkeletonAnimation> = Vec::new();
        let mut m = EngageMachine::NotEngaged;
        assert_eq!(
            advance_engage(
                &mut m,
                true,
                EngageRoutines::default(),
                &routines,
                &anims,
                &[],
                1.0
            ),
            S::Engaged
        );
        assert_eq!(
            advance_engage(
                &mut m,
                false,
                EngageRoutines::default(),
                &routines,
                &anims,
                &[],
                1.0
            ),
            S::NotEngaged
        );
    }

    /// A draw clip that ships only in the base animation set still opens the
    /// Drawing window; the battle set alone is not the lookup.
    #[test]
    fn engage_machine_sizes_the_window_from_the_base_set_too() {
        use actor_state::EngageAnimationState as S;
        let routines = synth_routines(&[(b"in 0", b"ind?"), (b"out0", b"otd?")]);
        let battle: Vec<SkeletonAnimation> = Vec::new();
        let base = vec![synth_anim(b"ind0", 2), synth_anim(b"otd0", 1)];
        let mut m = EngageMachine::NotEngaged;
        assert_eq!(
            advance_engage(
                &mut m,
                true,
                EngageRoutines::default(),
                &routines,
                &battle,
                &base,
                1.0
            ),
            S::Engaging
        );
        assert!(matches!(m, EngageMachine::Drawing { .. }));
        assert_eq!(
            advance_engage(
                &mut m,
                true,
                EngageRoutines::default(),
                &routines,
                &battle,
                &base,
                1.0
            ),
            S::Engaging
        );
        assert_eq!(
            advance_engage(
                &mut m,
                true,
                EngageRoutines::default(),
                &routines,
                &battle,
                &base,
                1.0
            ),
            S::Engaged
        );
        assert_eq!(
            advance_engage(
                &mut m,
                false,
                EngageRoutines::default(),
                &routines,
                &battle,
                &base,
                1.0
            ),
            S::Disengaging
        );
        assert!(matches!(m, EngageMachine::Sheathing { .. }));
    }

    /// When both sets carry the draw clip, the window is the battle set's
    /// (the one that plays), not the longest variant anywhere.
    #[test]
    fn engage_machine_window_is_the_battle_clip_when_both_sets_have_it() {
        use actor_state::EngageAnimationState as S;
        let routines = synth_routines(&[(b"in 0", b"ind?"), (b"out0", b"otd?")]);
        let battle = vec![synth_anim(b"ind0", 2), synth_anim(b"otd0", 1)];
        let base = vec![synth_anim(b"ind3", 20), synth_anim(b"otd3", 20)];
        let mut m = EngageMachine::NotEngaged;
        assert_eq!(
            advance_engage(
                &mut m,
                true,
                EngageRoutines::default(),
                &routines,
                &battle,
                &base,
                1.0
            ),
            S::Engaging
        );
        assert!(
            matches!(m, EngageMachine::Drawing { remaining } if (remaining - 2.0).abs() < f32::EPSILON),
            "the window must be the battle clip's 2 frames, got {m:?}"
        );
        assert_eq!(
            advance_engage(
                &mut m,
                true,
                EngageRoutines::default(),
                &routines,
                &battle,
                &base,
                1.0
            ),
            S::Engaging
        );
        assert_eq!(
            advance_engage(
                &mut m,
                true,
                EngageRoutines::default(),
                &routines,
                &battle,
                &base,
                1.0
            ),
            S::Engaged
        );
        assert_eq!(
            advance_engage(
                &mut m,
                false,
                EngageRoutines::default(),
                &routines,
                &battle,
                &base,
                1.0
            ),
            S::Disengaging
        );
        assert!(
            matches!(m, EngageMachine::Sheathing { remaining } if (remaining - 1.0).abs() < f32::EPSILON),
            "the sheathe window must be the battle clip's 1 frame, got {m:?}"
        );
    }

    /// The draw and sheathe ids are built the way the client builds them from the main-hand Info byte 0x04
    /// (`FFXiMain.dll retail-2026-09` RVA 0xD2ED0 / 0xD2EF0): the byte as a digit after `in ` and `out`, a negative
    /// byte reading as 0. No main-hand weapon reads as 0.
    #[test]
    fn the_draw_and_sheathe_ids_are_built_from_the_main_weapon_info() {
        let ids = |pair: EngageRoutines| (pair.draw.as_str(), pair.sheathe.as_str());
        assert_eq!(
            ids(EngageRoutines::for_motion_option(0)),
            ("in 0".to_string(), "out0".to_string())
        );
        assert_eq!(
            ids(EngageRoutines::for_motion_option(1)),
            ("in 1".to_string(), "out1".to_string())
        );
        assert_eq!(
            ids(EngageRoutines::for_motion_option(u8::MAX)),
            ("in 0".to_string(), "out0".to_string()),
            "a negative Info byte reads as 0"
        );
        assert_eq!(
            EngageRoutines::for_main_weapon(None),
            EngageRoutines::default()
        );
    }

    /// The engage machine times the pair the weapon names, not routine 0: a set shipping both `in 0`/`out0` and
    /// `in 1`/`out1` opens its windows on whichever the main-hand Info byte picks.
    #[test]
    fn the_engage_machine_times_the_routines_the_weapon_names() {
        use actor_state::EngageAnimationState as S;
        let routines = synth_routines(&[
            (b"in 0", b"ind?"),
            (b"out0", b"otd?"),
            (b"in 1", b"inb?"),
            (b"out1", b"otb?"),
        ]);
        let battle = vec![
            synth_anim(b"ind0", 2),
            synth_anim(b"otd0", 1),
            synth_anim(b"inb0", 5),
            synth_anim(b"otb0", 3),
        ];
        for (motion_option, draw, sheathe) in [(0_u8, 2.0_f32, 1.0_f32), (1, 5.0, 3.0)] {
            let pair = EngageRoutines::for_motion_option(motion_option);
            let mut m = EngageMachine::NotEngaged;
            assert_eq!(
                advance_engage(&mut m, true, pair, &routines, &battle, &[], 1.0),
                S::Engaging
            );
            assert!(
                matches!(m, EngageMachine::Drawing { remaining } if (remaining - draw).abs() < f32::EPSILON),
                "routine {motion_option}: the draw window is {m:?}, its clip is {draw} frames"
            );
            m = EngageMachine::Engaged;
            assert_eq!(
                advance_engage(&mut m, false, pair, &routines, &battle, &[], 1.0),
                S::Disengaging
            );
            assert!(
                matches!(m, EngageMachine::Sheathing { remaining } if (remaining - sheathe).abs() < f32::EPSILON),
                "routine {motion_option}: the sheathe window is {m:?}, its clip is {sheathe} frames"
            );
        }
    }

    /// One routine stage at its fire frame (routine frames), carrying a hand payload when it has one.
    fn hand_test_stage(
        frame: u32,
        kind: StageKind,
        raw_type: u8,
        id: &[u8; 4],
        duration_frames: u16,
        hand: Option<HandStage>,
    ) -> ffxi_dat::scheduler::TimedStage {
        let mut stage = synth_routines(&[(b"tmp0", id)])[&DatId::from_name(b"tmp0")].stages[0];
        stage.frame = frame;
        stage.stage.kind = kind;
        stage.stage.raw_type = raw_type;
        stage.stage.duration_frames = duration_frames as i16;
        stage.stage.hand = hand;
        stage
    }

    fn hand_test_routine(
        name: &[u8; 4],
        stages: Vec<ffxi_dat::scheduler::TimedStage>,
    ) -> (DatId, Scheduler) {
        (
            DatId::from_name(name),
            Scheduler {
                name: *name,
                stages,
            },
        )
    }

    fn hand_of(hand: WeaponHand, sheathe: bool) -> Option<HandStage> {
        Some(HandStage { hand, sheathe })
    }

    /// A clip that keys `joint` on every frame, so the pose pass can play it.
    pub(super) fn keyed_test_anim(id: &[u8; 4], joint: u32, length: usize) -> SkeletonAnimation {
        SkeletonAnimation {
            id: DatId::from_name(id),
            num_joints: joint as usize + 1,
            num_frames: length + 1,
            key_frame_duration: 1.0,
            channel_markers: Default::default(),
            key_frame_sets: [(joint, vec![KeyFrameTransform::default(); length + 1])]
                .into_iter()
                .collect(),
        }
    }

    /// A draw or sheathe is read off its own stages and every routine it starts: each hand's routine through a
    /// hand-routine stage (named from that hand's Info byte 0x04) and a linked routine, each at the frame its stage
    /// fires. Motions, hold changes and busy stages come out in skeleton frames, by time, and the engage machine steps
    /// again once the busy stages running from the first frame end.
    #[test]
    fn a_draw_or_sheathe_reads_the_holds_and_motions_of_every_routine_it_starts() {
        use ffxi_dat::scheduler::NO_STAGE_ID;
        let routines: HashMap<DatId, Scheduler> = [
            hand_test_routine(
                b"out2",
                vec![
                    hand_test_stage(0, StageKind::BusyFor, 0x1F, &NO_STAGE_ID, 72, None),
                    hand_test_stage(
                        0,
                        StageKind::HandRoutine,
                        0x84,
                        &NO_STAGE_ID,
                        0,
                        hand_of(WeaponHand::Main, true),
                    ),
                    hand_test_stage(
                        4,
                        StageKind::HandRoutine,
                        0x84,
                        &NO_STAGE_ID,
                        0,
                        hand_of(WeaponHand::Sub, true),
                    ),
                    hand_test_stage(4, StageKind::SubRoutine, 0x57, b"sotr", 0, None),
                ],
            ),
            hand_test_routine(
                b"ot12",
                vec![
                    hand_test_stage(0, StageKind::Motion, 0x05, b"om1?", 0, None),
                    hand_test_stage(
                        2,
                        StageKind::WeaponHoldFor,
                        0x9B,
                        &NO_STAGE_ID,
                        20,
                        hand_of(WeaponHand::Main, false),
                    ),
                    hand_test_stage(100, StageKind::BusyFor, 0x1F, &NO_STAGE_ID, 10, None),
                ],
            ),
            hand_test_routine(
                b"ot21",
                vec![
                    hand_test_stage(0, StageKind::Motion, 0x05, b"os2?", 0, None),
                    hand_test_stage(2, StageKind::BusyFor, 0x1F, &NO_STAGE_ID, 80, None),
                    hand_test_stage(
                        6,
                        StageKind::WeaponRelease,
                        0xA8,
                        &NO_STAGE_ID,
                        0,
                        hand_of(WeaponHand::Sub, false),
                    ),
                ],
            ),
            hand_test_routine(
                b"sotr",
                vec![hand_test_stage(
                    0,
                    StageKind::WeaponHold,
                    0xA7,
                    &NO_STAGE_ID,
                    0,
                    hand_of(WeaponHand::Sub, false),
                )],
            ),
        ]
        .into_iter()
        .collect();
        // Main hand's Info byte 0x04 = 2 names `out2` and `ot12`; the sub hand's = 1 names `ot21`.
        let pair = EngageRoutines {
            sub_option: 1,
            ..EngageRoutines::for_motion_option(2)
        };
        let timeline = engage_timeline(pair.sheathe, &routines, pair);
        assert_eq!(
            timeline,
            EngageTimeline {
                motions: vec![(0.0, unblended(b"om1?")), (2.0, unblended(b"os2?"))],
                holds: vec![
                    (1.0, WeaponHand::Main, true),
                    (2.0, WeaponHand::Sub, true),
                    (5.0, WeaponHand::Sub, false),
                    (11.0, WeaponHand::Main, false),
                ],
                busy: vec![(0.0, 36.0), (3.0, 43.0), (50.0, 55.0)],
                sounds: Vec::new(),
            }
        );
        // The sub hand's busy stage starts inside the first one and runs on past it; the main hand's starts after.
        assert_eq!(timeline.busy_until(), 43.0);
    }

    /// Real DATs: the draw and sheathe sounds resolve from the main-hand weapon's own DAT. Hume M's main-hand model
    /// 268 (Bronze Sword) names se006065/se006066 and the empty hand (model 0, the fists) se006083/se006084, the two
    /// pairs the pinned reference requested on engage and battle end.
    #[test]
    fn the_weapon_dat_names_the_draw_and_sheathe_sounds() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root()).expect("FFXiMain.dll loads");
        for (model, draw, sheathe) in [(268_u16, 6065_u32, 6066_u32), (0, 6083, 6084)] {
            let weapon = crate::look_resolver::equipment_dat_id(&dll, 6, model, 1)
                .expect("main-hand model resolves");
            let loaded =
                load_pc(&root, 1, false, &[weapon], None, Some(weapon), None).expect("load Hume M");
            let actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            let sounds = |routine: DatId| -> Vec<u32> {
                let assets = actor.action_assets();
                engage_timeline(routine, &actor.routines, actor.engage_routines)
                    .sounds
                    .iter()
                    .filter_map(|(_, t)| {
                        ffxi_dat::action::resolve_stage_to_se(
                            &t.stage.id,
                            t.stage.kind,
                            &assets.generators,
                            &assets.sound_defs,
                            &assets.seps,
                            t.stage.sound_range,
                        )
                    })
                    .map(|r| r.se_id)
                    .collect()
            };
            assert_eq!(
                sounds(actor.engage_routines.draw),
                vec![draw],
                "model {model} draw"
            );
            assert_eq!(
                sounds(actor.engage_routines.sheathe),
                vec![sheathe],
                "model {model} sheathe"
            );
        }
    }

    /// The draw sound is a stage of `sinr`, which the draw starts 36 routine frames in: the engage machine's clock
    /// releases it once, when it reaches that frame, and a sheathe started before then drops it.
    #[test]
    fn the_draw_releases_its_linked_sound_stage_once_on_its_own_clock() {
        let routines: HashMap<DatId, Scheduler> = [
            hand_test_routine(
                b"in 0",
                vec![
                    hand_test_stage(0, StageKind::Motion, 0x05, b"ind?", 0, None),
                    hand_test_stage(36, StageKind::SubRoutine, 0x03, b"sinr", 0, None),
                ],
            ),
            hand_test_routine(
                b"sinr",
                vec![hand_test_stage(
                    0,
                    StageKind::SoundOnCaster,
                    0x0A,
                    b"sinr",
                    0,
                    None,
                )],
            ),
        ]
        .into_iter()
        .collect();
        let pair = EngageRoutines::for_motion_option(0);
        let timeline = engage_timeline(pair.draw, &routines, pair);
        let at = 36.0 / kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR;
        assert_eq!(
            timeline
                .sounds
                .iter()
                .map(|(t, s)| (*t, s.stage.id))
                .collect::<Vec<_>>(),
            vec![(at, *b"sinr")]
        );

        let mut holds = WeaponHolds::default();
        holds.start(true, timeline.clone());
        assert!(
            holds.take_due_sounds().is_empty(),
            "not reached at the start"
        );
        holds.advance(at - 1.0);
        assert!(holds.take_due_sounds().is_empty());
        holds.advance(1.0);
        let due = holds.take_due_sounds();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].stage.kind, StageKind::SoundOnCaster);
        holds.advance(100.0);
        assert!(holds.take_due_sounds().is_empty(), "played once");

        holds.start(true, timeline);
        holds.advance(at - 1.0);
        holds.start(false, EngageTimeline::default());
        holds.advance(100.0);
        assert!(
            holds.take_due_sounds().is_empty(),
            "a draw cut short by a sheathe drops its unplayed sound"
        );
    }

    /// The client's hold law (`FFXiMain.dll retail-2026-09` RVA 0x2A153..0x2A1C1): while either hand's routine
    /// override is up, each hand follows its own override; otherwise both follow the engaged flag.
    #[test]
    fn a_hand_override_decides_both_hands_while_either_is_up() {
        let timeline = |holds: Vec<(f32, WeaponHand, bool)>| EngageTimeline {
            holds,
            ..EngageTimeline::default()
        };
        let mut holds = WeaponHolds::default();
        holds.start(true, timeline(Vec::new()));
        assert!(holds.holds(WeaponHand::Main) && holds.holds(WeaponHand::Sub));
        holds.start(
            true,
            timeline(vec![
                (1.0, WeaponHand::Main, true),
                (3.0, WeaponHand::Main, false),
            ]),
        );
        holds.advance(1.0);
        assert!(holds.holds(WeaponHand::Main));
        assert!(
            !holds.holds(WeaponHand::Sub),
            "while the main hand's override is up the sub hand follows its own, which is down"
        );
        holds.advance(2.0);
        assert!(holds.holds(WeaponHand::Main) && holds.holds(WeaponHand::Sub));
        holds.start(false, timeline(vec![(0.0, WeaponHand::Sub, true)]));
        assert!(!holds.holds(WeaponHand::Main) && holds.holds(WeaponHand::Sub));
        holds.start(false, timeline(Vec::new()));
        assert!(
            holds.holds(WeaponHand::Sub),
            "an override keeps its value until a stage moves it"
        );
    }

    /// A PC with a weapon in each hand, on a skeleton whose handles sit on the hip and whose hands hang elsewhere:
    /// main handle reference 0x74 on joint 2, sub 0x75 on joint 4, right hand on joint 3, left on joint 5.
    fn two_weapon_test_actor(
        routines: HashMap<DatId, Scheduler>,
        battle_clips: Vec<SkeletonAnimation>,
        pair: EngageRoutines,
    ) -> FfxiRenderActor {
        use ffxi_dat::skel::{standard_position, Joint, JointReference};
        const MAIN_REFERENCE: u8 = 0x74;
        const SUB_REFERENCE: u8 = 0x75;
        let joint = |translation: [f32; 3], parent: Option<usize>| Joint {
            rotation: Quat::IDENTITY.to_array(),
            translation,
            parent,
        };
        let reference = |index: usize| JointReference {
            index,
            rotation: [0.0; 3],
            position_offset: [0.0; 3],
        };
        let mut references = vec![reference(0); standard_position::RIGHT_HAND + 1];
        references[usize::from(MAIN_REFERENCE)] = reference(2);
        references[usize::from(SUB_REFERENCE)] = reference(4);
        references[standard_position::RIGHT_HAND] = reference(3);
        references[standard_position::LEFT_HAND] = reference(5);
        let skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: vec![
                joint([0.0, 0.0, 0.0], None),
                joint([0.0, -1.0, 0.0], Some(0)),
                joint([0.3, 0.0, 0.0], Some(1)),
                joint([-0.5, -1.2, 0.4], Some(0)),
                joint([-0.3, 0.0, 0.0], Some(1)),
                joint([0.5, -1.2, 0.4], Some(0)),
            ],
            references,
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let weapon = |standard_joint: u8| {
            let mut body = [0u8; ffxi_dat::cib::CIB_LEN];
            body[0x06] = standard_joint;
            Cib::parse(*b"cib0", &body).unwrap()
        };
        let mut loaded = empty_loaded_actor(skeleton, None);
        loaded.weapon_handles = weapon_handle_overrides(
            &loaded.skeleton,
            Some(&weapon(MAIN_REFERENCE)),
            Some(&weapon(SUB_REFERENCE)),
        );
        loaded.routines = Arc::new(routines);
        loaded.battle_clips = Arc::new(battle_clips);
        loaded.engage_routines = pair;
        make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0)
    }

    fn drive_engage(actor: &mut FfxiRenderActor, want: bool) {
        let state = advance_engage(
            &mut actor.engage,
            want,
            actor.engage_routines,
            &actor.routines,
            &actor.battle_clips,
            &actor.animations,
            1.0,
        );
        actor.inputs = inputs_for_pose(PoseState::Idle, want);
        actor.inputs.engage_state = state;
        advance_actor_pose_standalone(actor, 1.0, None);
    }

    /// Whether the weapon in `hand` stands on the hand that holds it this frame.
    fn weapon_on_hand(actor: &FfxiRenderActor, hand: WeaponHand) -> bool {
        let weapon = actor
            .weapon_handles
            .iter()
            .find(|w| w.hand == hand)
            .expect("the test actor holds a weapon in each hand");
        let pose = actor.world_pose();
        (pose[weapon.handle].w_axis - pose[weapon.bone].w_axis)
            .truncate()
            .length()
            < 1e-5
    }

    /// A draw's motion starts once: a turn clip that takes the pose from it does not hand it back to be started over
    /// (docs/monster-windup-and-blend-check-implement-084c-w236-20261224.json, `weapon_draw`).
    #[test]
    fn a_turn_clip_during_the_draw_does_not_restart_the_draw_motion() {
        let routines = synth_routines(&[(b"in 0", b"ind?")]);
        let clips = vec![
            keyed_test_anim(b"ind0", 1, 60),
            keyed_test_anim(b"wlk0", 1, 8),
            keyed_test_anim(b"btl0", 1, 8),
        ];
        let mut actor = two_weapon_test_actor(routines, clips, EngageRoutines::default());
        let layer = |actor: &FfxiRenderActor| {
            actor.coordinator.animations[0]
                .as_ref()
                .and_then(|animator| animator.current_animation.as_ref())
                .map(|ctx| (ctx.animation.id, ctx.current_frame))
        };
        let draw = DatId::from_name(b"ind0");
        let mut starts = 0;
        let mut last = None;
        drive_engage(&mut actor, false);
        for frame in 0..30 {
            if frame == 1 {
                actor.begin_turn_motion(
                    DatId::from_str("wlk?"),
                    CompletionMotion {
                        local_clips: &[],
                        duration_frames: 16.0,
                        max_loops: 1,
                        transition_in: HalfFrames::ZERO,
                        transition_out: HalfFrames::ZERO,
                        clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                    },
                );
            }
            drive_engage(&mut actor, true);
            let now = layer(&actor);
            if let Some((id, at)) = now {
                if id == draw && !matches!(last, Some((was, then)) if was == draw && then <= at) {
                    starts += 1;
                }
            }
            last = now;
        }
        assert_eq!(starts, 1, "the draw motion was started over");
    }

    /// docs/ranged-spark-sit-engage-target-despawn-paired-survey-b64a-w149-20261228.json
    /// `sit_engage_after_self_cure`: the draw starts as the finish lets go, inside `mw20`.
    #[test]
    fn a_draw_or_a_sheathe_replaces_the_clip_of_a_spell_finish() {
        let routines = synth_routines(&[(b"in 0", b"ind?"), (b"out0", b"otd?")]);
        let clips = vec![
            keyed_test_anim(b"ind0", 1, 60),
            keyed_test_anim(b"otd0", 1, 60),
            keyed_test_anim(b"mw20", 1, 30),
        ];
        for engaged in [false, true] {
            let mut actor =
                two_weapon_test_actor(routines.clone(), clips.clone(), EngageRoutines::default());
            for _ in 0..80 {
                drive_engage(&mut actor, engaged);
            }
            actor.begin_spell_finish_motion(
                DatId::from_str("mw2?"),
                CompletionMotion {
                    local_clips: &[],
                    duration_frames: 60.0,
                    max_loops: 2,
                    transition_in: HalfFrames::ZERO,
                    transition_out: HalfFrames::ZERO,
                    clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                },
            );
            let clip = |actor: &FfxiRenderActor| actor.current_clip_id().map(|id| id.as_str());
            for _ in 0..20 {
                drive_engage(&mut actor, engaged);
                assert_eq!(clip(&actor).as_deref(), Some("mw2?"));
            }
            drive_engage(&mut actor, !engaged);
            let expected = if engaged { "otd?" } else { "ind?" };
            assert_eq!(clip(&actor).as_deref(), Some(expected));
        }
    }

    /// docs/kill-swing-sheathe-kneel-implement-2d89-20261229.json: the sheathe replaces the killing swing's clip and
    /// plays in full before another pose follows.
    #[test]
    fn a_sheathe_replaces_the_clip_of_a_swing_and_plays_to_its_end() {
        const SHEATHE_FRAMES: usize = 30;
        let routines = synth_routines(&[(b"in 0", b"ind?"), (b"out0", b"otd?")]);
        let clips = vec![
            keyed_test_anim(b"ind0", 1, 20),
            keyed_test_anim(b"otd0", 1, SHEATHE_FRAMES),
            keyed_test_anim(b"at00", 1, 40),
        ];
        let mut actor = two_weapon_test_actor(routines, clips, EngageRoutines::default());
        for _ in 0..40 {
            drive_engage(&mut actor, true);
        }
        actor.begin_swing_motion(
            DatId::from_str("at0?"),
            CompletionMotion {
                local_clips: &[],
                duration_frames: 80.0,
                max_loops: 1,
                transition_in: HalfFrames::ZERO,
                transition_out: HalfFrames::ZERO,
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        let clip = |actor: &FfxiRenderActor| actor.current_clip_id().map(|id| id.as_str());
        for _ in 0..20 {
            drive_engage(&mut actor, true);
            assert_eq!(clip(&actor).as_deref(), Some("at0?"));
        }
        let mut sheathed = 0;
        for _ in 0..2 * SHEATHE_FRAMES {
            drive_engage(&mut actor, false);
            assert_ne!(clip(&actor).as_deref(), Some("at0?"));
            sheathed += usize::from(clip(&actor).as_deref() == Some("otd?"));
        }
        assert!(
            sheathed >= SHEATHE_FRAMES - 1,
            "the sheathe showed for {sheathed} frames"
        );
    }

    /// With no hold or busy stage in its routines, a hand takes its weapon as the draw starts and keeps it through the
    /// stance, and lets it go as the sheathe starts (`FFXiMain.dll retail-2026-09` RVA 0x8B789..0x8B794 raises the
    /// engaged flag the update after the draw routine starts; RVA 0x8B98C..0x8B9A6 drops it as the sheathe routine
    /// starts).
    #[test]
    fn a_hand_takes_its_weapon_as_the_draw_starts_and_lets_go_as_the_sheathe_starts() {
        use actor_state::EngageAnimationState as S;
        let routines = synth_routines(&[(b"in 0", b"ind?"), (b"out0", b"otd?")]);
        let clips = vec![
            keyed_test_anim(b"ind0", 1, 4),
            keyed_test_anim(b"otd0", 1, 4),
        ];
        let mut actor = two_weapon_test_actor(routines, clips, EngageRoutines::default());
        let both_held = |actor: &FfxiRenderActor| {
            weapon_on_hand(actor, WeaponHand::Main) && weapon_on_hand(actor, WeaponHand::Sub)
        };
        let neither_held = |actor: &FfxiRenderActor| {
            !weapon_on_hand(actor, WeaponHand::Main) && !weapon_on_hand(actor, WeaponHand::Sub)
        };

        drive_engage(&mut actor, false);
        assert!(
            neither_held(&actor),
            "unengaged, both weapons ride their own chains"
        );
        drive_engage(&mut actor, true);
        assert_eq!(actor.inputs.engage_state, S::Engaging);
        assert!(
            both_held(&actor),
            "the draw's first frame holds both weapons"
        );
        for _ in 0..8 {
            drive_engage(&mut actor, true);
            assert!(both_held(&actor), "{:?} let a weapon go", actor.engage);
        }
        assert!(matches!(actor.engage, EngageMachine::Engaged));
        drive_engage(&mut actor, false);
        assert_eq!(actor.inputs.engage_state, S::Disengaging);
        assert!(
            neither_held(&actor),
            "the sheathe's first frame lets both weapons go"
        );
        for _ in 0..8 {
            drive_engage(&mut actor, false);
            assert!(neither_held(&actor), "{:?} held a weapon", actor.engage);
        }
        assert!(matches!(actor.engage, EngageMachine::NotEngaged));
    }

    #[test]
    fn an_actor_first_seen_engaged_stands_drawn_without_a_draw() {
        use actor_state::EngageAnimationState as S;
        let routines = synth_routines(&[(b"in 0", b"ind?"), (b"out0", b"otd?")]);
        let clips = vec![
            keyed_test_anim(b"ind0", 1, 4),
            keyed_test_anim(b"otd0", 1, 4),
        ];
        let mut actor = two_weapon_test_actor(routines, clips, EngageRoutines::default());

        settle_first_engage(&mut actor, true);
        drive_engage(&mut actor, true);
        assert_eq!(actor.inputs.engage_state, S::Engaged);
        assert!(weapon_on_hand(&actor, WeaponHand::Main));
        assert!(weapon_on_hand(&actor, WeaponHand::Sub));
        assert!(!actor.has_due_engage_sounds());

        drive_engage(&mut actor, false);
        assert_eq!(actor.inputs.engage_state, S::Disengaging);
    }

    #[test]
    fn an_actor_first_seen_idle_draws_when_it_engages() {
        use actor_state::EngageAnimationState as S;
        let routines = synth_routines(&[(b"in 0", b"ind?"), (b"out0", b"otd?")]);
        let clips = vec![
            keyed_test_anim(b"ind0", 1, 4),
            keyed_test_anim(b"otd0", 1, 4),
        ];
        let mut actor = two_weapon_test_actor(routines, clips, EngageRoutines::default());

        settle_first_engage(&mut actor, false);
        drive_engage(&mut actor, false);
        settle_first_engage(&mut actor, true);
        drive_engage(&mut actor, true);
        assert_eq!(actor.inputs.engage_state, S::Engaging);
    }

    #[test]
    fn a_knocked_out_player_keeps_its_weapons_in_hand_until_a_revive_puts_them_back() {
        let routines = synth_routines(&[(b"in 0", b"ind?"), (b"out0", b"otd?")]);
        let clips = vec![
            keyed_test_anim(b"ind0", 1, 4),
            keyed_test_anim(b"otd0", 1, 4),
        ];
        let mut actor = two_weapon_test_actor(routines, clips, EngageRoutines::default());
        for _ in 0..9 {
            drive_engage(&mut actor, true);
        }
        let mut step = |dead: bool| {
            let state = step_engage(&mut actor, false, dead, 1.0);
            actor.inputs = inputs_for_pose(PoseState::Idle, false);
            actor.inputs.engage_state = state;
            actor.inputs.dead = dead;
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            assert!(!matches!(actor.engage, EngageMachine::Sheathing { .. }));
            weapon_on_hand(&actor, WeaponHand::Main)
        };
        for _ in 0..30 {
            assert!(step(true), "the fall and the corpse keep the weapon");
        }
        assert!(!step(false), "the revive puts it back at once");
    }

    #[test]
    fn a_knocked_out_unarmed_player_plays_no_sheathe() {
        let routines = synth_routines(&[(b"in 0", b"ind?"), (b"out0", b"otd?")]);
        let clips = vec![
            keyed_test_anim(b"ind0", 1, 4),
            keyed_test_anim(b"otd0", 1, 4),
        ];
        let mut actor = two_weapon_test_actor(routines, clips, EngageRoutines::default());
        actor.weapon_handles.clear();
        for _ in 0..9 {
            drive_engage(&mut actor, true);
        }
        assert!(matches!(actor.engage, EngageMachine::Engaged));
        step_engage(&mut actor, false, true, 1.0);
        assert!(matches!(actor.engage, EngageMachine::NotEngaged));
    }

    /// A draw whose routine keeps its actor busy ([`StageKind::BusyFor`]) leaves each weapon where the draw's clip
    /// carries it until that stage ends, and only then does the hand take it (`FFXiMain.dll retail-2026-09`: the engage
    /// machine does not step while the busy count is up, RVA 0x8B49B..0x8B4C1). The clip here carries each handle from
    /// the hip to its hand over its first 6 frames and the busy stage runs 8, so each hand takes its weapon where the
    /// clip already put it.
    #[test]
    fn the_hand_takes_its_weapon_once_the_draws_busy_stages_end() {
        use ffxi_dat::scheduler::NO_STAGE_ID;
        const GRAB: usize = 6;
        const BUSY_ROUTINE_FRAMES: u16 = 16;
        let mut routines = synth_routines(&[(b"out0", b"otd?")]);
        routines.extend([hand_test_routine(
            b"in 0",
            vec![
                hand_test_stage(0, StageKind::Motion, 0x05, b"ind?", 0, None),
                hand_test_stage(
                    0,
                    StageKind::BusyFor,
                    0x1F,
                    &NO_STAGE_ID,
                    BUSY_ROUTINE_FRAMES,
                    None,
                ),
            ],
        )]);
        // Each handle's way from where it rests to its hand: main joint 2 to the right hand (joint 3), sub joint 4 to
        // the left (joint 5).
        let reach = |to: Vec3| -> Vec<KeyFrameTransform> {
            (0..GRAB + 5)
                .map(|frame| KeyFrameTransform {
                    translation: (to * (frame.min(GRAB) as f32 / GRAB as f32)).to_array(),
                    ..KeyFrameTransform::default()
                })
                .collect()
        };
        let draw = SkeletonAnimation {
            id: DatId::from_name(b"ind0"),
            num_joints: 5,
            num_frames: GRAB + 5,
            key_frame_duration: 1.0,
            channel_markers: Default::default(),
            key_frame_sets: [
                (2, reach(Vec3::new(-0.8, -0.2, 0.4))),
                (4, reach(Vec3::new(0.8, -0.2, 0.4))),
            ]
            .into_iter()
            .collect(),
        };
        let clips = vec![draw, keyed_test_anim(b"otd0", 1, 4)];
        let mut actor =
            two_weapon_test_actor(routines.clone(), clips.clone(), EngageRoutines::default());
        // The same actor with nothing re-parented shows where the clips alone put each handle.
        let mut bare = two_weapon_test_actor(routines, clips, EngageRoutines::default());
        bare.weapon_handles.clear();
        let busy_end =
            f32::from(BUSY_ROUTINE_FRAMES) / kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR;

        drive_engage(&mut actor, false);
        drive_engage(&mut bare, false);
        for frame in 0..10 {
            drive_engage(&mut actor, true);
            drive_engage(&mut bare, true);
            assert!(matches!(actor.engage, EngageMachine::Drawing { .. }));
            if frame == 0 {
                assert!(
                    !weapon_on_hand(&actor, WeaponHand::Main),
                    "the draw's first frame put the weapon on the hand"
                );
            }
            let (shown, clips_pose) = (actor.world_pose(), bare.world_pose());
            for weapon in &actor.weapon_handles {
                let held = actor.weapon_holds.holds(weapon.hand);
                assert_eq!(
                    held,
                    frame as f32 >= busy_end,
                    "draw frame {frame}: the {:?} hand's hold",
                    weapon.hand
                );
                if held {
                    let jump = (clips_pose[weapon.handle].w_axis - shown[weapon.bone].w_axis)
                        .truncate()
                        .length();
                    assert!(
                        weapon_on_hand(&actor, weapon.hand) && jump < 1e-4,
                        "draw frame {frame}: the {:?} hand took its weapon {jump:.3} from where the clip had it",
                        weapon.hand
                    );
                } else {
                    assert!(
                        shown[weapon.handle].abs_diff_eq(clips_pose[weapon.handle], 1e-5),
                        "draw frame {frame}: the {:?} weapon left the clip before its hand took it",
                        weapon.hand
                    );
                }
            }
        }
    }

    /// A sheathe whose routine holds the main hand (stage 0x9B) keeps the main weapon on the hand for the stage's
    /// length and lets it go after; while that override is up the sub hand follows its own, which no stage raised.
    #[test]
    fn a_hold_stage_keeps_its_hand_on_the_weapon_for_its_length() {
        use ffxi_dat::scheduler::NO_STAGE_ID;
        let mut routines = synth_routines(&[(b"in 0", b"ind?")]);
        routines.extend([hand_test_routine(
            b"out0",
            vec![
                hand_test_stage(0, StageKind::Motion, 0x05, b"otd?", 0, None),
                hand_test_stage(
                    0,
                    StageKind::WeaponHoldFor,
                    0x9B,
                    &NO_STAGE_ID,
                    6,
                    hand_of(WeaponHand::Main, false),
                ),
            ],
        )]);
        let clips = vec![
            keyed_test_anim(b"ind0", 1, 4),
            keyed_test_anim(b"otd0", 1, 8),
        ];
        let mut actor = two_weapon_test_actor(routines, clips, EngageRoutines::default());
        for _ in 0..8 {
            drive_engage(&mut actor, true);
        }
        assert!(matches!(actor.engage, EngageMachine::Engaged));

        // 6 routine frames are 3 skeleton frames: the sheathe's frames 0, 1 and 2 hold the main hand.
        for frame in 0..3 {
            drive_engage(&mut actor, false);
            assert!(
                weapon_on_hand(&actor, WeaponHand::Main),
                "sheathe frame {frame}: the hold stage let the main weapon go"
            );
            assert!(
                !weapon_on_hand(&actor, WeaponHand::Sub),
                "sheathe frame {frame}: the sub hand held a weapon no stage holds"
            );
        }
        drive_engage(&mut actor, false);
        assert!(matches!(actor.engage, EngageMachine::Sheathing { .. }));
        assert!(
            !weapon_on_hand(&actor, WeaponHand::Main),
            "the hold stage ended but the main weapon stayed on the hand"
        );
    }

    /// A draw or sheathe made of hand-routine stages plays both hands' routines at once: the window runs to the end of
    /// the longer, and the pose carries every clip each one names, a later start taking the slots it shares.
    #[test]
    fn a_two_hand_sheathe_plays_both_hands_routines_at_once() {
        use ffxi_dat::scheduler::NO_STAGE_ID;
        let mut routines =
            synth_routines(&[(b"in 0", b"ind?"), (b"ot10", b"om1?"), (b"ot20", b"os2?")]);
        routines.extend([hand_test_routine(
            b"out0",
            vec![
                hand_test_stage(
                    0,
                    StageKind::HandRoutine,
                    0x84,
                    &NO_STAGE_ID,
                    0,
                    hand_of(WeaponHand::Main, true),
                ),
                hand_test_stage(
                    0,
                    StageKind::HandRoutine,
                    0x84,
                    &NO_STAGE_ID,
                    0,
                    hand_of(WeaponHand::Sub, true),
                ),
            ],
        )]);
        let clips = vec![
            keyed_test_anim(b"ind0", 1, 4),
            keyed_test_anim(b"om10", 1, 6),
            keyed_test_anim(b"om11", 3, 6),
            keyed_test_anim(b"os21", 5, 9),
        ];
        let mut actor = two_weapon_test_actor(routines, clips, EngageRoutines::default());
        for _ in 0..8 {
            drive_engage(&mut actor, true);
        }
        assert!(matches!(actor.engage, EngageMachine::Engaged));
        drive_engage(&mut actor, false);
        // The main hand's clips run 6 frames, the sub hand's 9.
        assert!(
            matches!(actor.engage, EngageMachine::Sheathing { remaining } if (remaining - 9.0).abs() < 1e-4),
            "the window runs to the end of the longer routine: {:?}",
            actor.engage
        );
        let playing: Vec<String> = actor
            .coordinator
            .animations
            .iter()
            .flatten()
            .filter_map(|slot| slot.current_animation.as_ref())
            .map(|clip| clip.animation.id.as_str())
            .collect();
        assert!(
            playing.contains(&"om10".to_string()) && playing.contains(&"os21".to_string()),
            "both hands' routines play: {playing:?}"
        );
        assert!(
            !playing.contains(&"om11".to_string()),
            "the sub hand's routine starts with the main hand's and takes slot 1: {playing:?}"
        );
    }

    /// The race-wide block behind a weapon block lends no member to a family the weapon block authors, and keeps the
    /// families only it carries.
    #[test]
    fn the_race_wide_block_lends_no_member_to_a_family_the_weapon_block_plays() {
        let weapon_block = ResourceDir::from_bytes(
            [b"otd1", b"btl0"]
                .iter()
                .flat_map(|name| {
                    let mut header = name.to_vec();
                    header.extend_from_slice(
                        &((1u32 << 7) | u32::from(ChunkKind::AnimMo2 as u8)).to_le_bytes(),
                    );
                    header.extend_from_slice(&[0; 8]);
                    header
                })
                .collect(),
        );
        let merged = Arc::new(
            [b"otd1", b"btl0", b"otd0", b"btl1", b"dfm1"]
                .map(|id| synth_anim(id, 1))
                .to_vec(),
        );
        let kept: Vec<String> = drop_borrowed_family_members(merged, &[weapon_block])
            .iter()
            .map(|clip| clip.id.as_str())
            .collect();
        assert_eq!(kept, ["otd1", "btl0", "dfm1"]);
    }

    /// The routine twin: a family a weapon block authors keeps only that block's routines, so an unarmed
    /// Hume male's block (`ati0`, `ati1`) hides the race block's `ati2` while the race block's other families stay.
    #[test]
    fn the_race_wide_block_lends_no_routine_to_a_family_the_weapon_block_authors() {
        let ids = |names: &[&[u8; 4]]| -> std::collections::HashSet<DatId> {
            names.iter().map(|n| DatId::from_name(n)).collect()
        };
        let weapon = ids(&[b"ati0", b"ati1"]);
        let race = ids(&[b"ati0", b"ati1", b"ati2", b"bti0"]);
        let sched = |name: &[u8; 4]| Scheduler {
            name: *name,
            ..Default::default()
        };
        let routines: HashMap<DatId, Scheduler> = [b"ati0", b"ati1", b"ati2", b"bti0"]
            .iter()
            .map(|n| (DatId::from_name(n), sched(n)))
            .collect();
        let kept = retain_weapon_families(Arc::new(routines), &weapon, &race);
        let mut names: Vec<String> = kept.keys().map(|id| id.as_str()).collect();
        names.sort();
        assert_eq!(names, ["ati0", "ati1", "bti0"]);
    }

    /// The self pose reads the wire motion only under the goals where the
    /// reactor moves the player; an engage goal, pending or accepted, leaves
    /// the pose on the keys.
    #[test]
    fn self_pose_follows_reactor_only_under_movement_goals() {
        use kuluu_snapshot::ReactorGoal as G;
        let follows = [
            G::Following {
                target_id: 7,
                distance: 2.0,
            },
            G::Pathing {
                x: 0.0,
                y: 0.0,
                z: 0.0,
                waypoints_remaining: 1,
            },
            G::Banking {
                threshold: 50,
                mog_house_zoneline: 1,
            },
        ];
        for g in &follows {
            assert!(self_pose_follows_reactor(Some(g)), "{g:?}");
        }
        let keys = [
            G::Idle,
            G::Engaging {
                target_id: 7,
                attack_issued: true,
            },
            G::Engaged {
                target_id: 7,
                attack_issued: true,
            },
        ];
        for g in &keys {
            assert!(!self_pose_follows_reactor(Some(g)), "{g:?}");
        }
        assert!(!self_pose_follows_reactor(None));
    }

    fn knockback_actor() -> FfxiRenderActor {
        let skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        render_actor_for_test(skeleton, Vec::new())
    }

    fn level_shove(level: u8) -> KnockbackShove {
        KnockbackShove::new(None, level, Vec3::ZERO, Vec3::X).expect("a shoving level")
    }

    fn clip_name(actor: &FfxiRenderActor) -> Option<String> {
        actor.action.map(|a| a.clip_id.as_str())
    }

    #[test]
    fn the_stand_up_starts_when_the_shove_timer_of_each_level_runs_out() {
        for (level, timer) in (1u8..).zip([5, 5, 10, 18, 30, 35, 45]) {
            for (rear, down, up) in [(false, "bf0?", "bf1?"), (true, "bb0?", "bb1?")] {
                let mut actor = knockback_actor();
                actor.begin_knockback(level_shove(level), rear);
                for frame in 1..=timer {
                    assert_eq!(
                        clip_name(&actor).as_deref(),
                        Some(down),
                        "level {level}, before frame {frame}"
                    );
                    let _ = actor.advance_knockback(None, 1.0);
                }
                assert_eq!(clip_name(&actor).as_deref(), Some(up), "level {level}");
                assert!(actor.knockback_active(), "level {level} still slides");
            }
        }
    }

    #[test]
    fn a_knockback_ends_with_its_shove() {
        let mut actor = knockback_actor();
        assert!(actor.advance_knockback(None, 1.0).is_none());
        actor.begin_knockback(level_shove(1), false);
        let step = actor.advance_knockback(None, 2.0).expect("running");
        assert!((step.x - 2.0 / 12.0).abs() < 1e-6, "{step:?}");
        for _ in 0..46 {
            let _ = actor.advance_knockback(None, 1.0);
        }
        assert!(!actor.knockback_active(), "a level 1 shove lasts 47 ticks");
        assert!(actor.advance_knockback(None, 1.0).is_none());
    }

    #[test]
    fn one_long_step_still_starts_the_stand_up() {
        let mut actor = knockback_actor();
        actor.begin_knockback(level_shove(7), false);
        let _ = actor.advance_knockback(None, 200.0);
        assert_eq!(clip_name(&actor).as_deref(), Some("bf1?"));
        assert!(!actor.knockback_active());
    }

    #[test]
    fn an_actor_that_dies_on_the_way_down_drops_the_held_clip() {
        let mut actor = knockback_actor();
        actor.begin_knockback(level_shove(3), false);
        actor.wire_animation = ffxi_proto::decode::animation::DEATH;
        let _ = actor.advance_knockback(None, 9.0);
        assert_eq!(clip_name(&actor).as_deref(), Some("bf0?"));
        let _ = actor.advance_knockback(None, 1.0);
        assert_eq!(clip_name(&actor), None);
    }

    #[test]
    fn the_status_gates_the_shove_and_the_clips() {
        use ffxi_proto::decode::animation;
        for (status, moves, clip) in [
            (animation::ATTACK, true, Some("bf0?")),
            (animation::SITCHAIR_FIRST, true, Some("bf0?")),
            (animation::SYNTH, true, None),
            (animation::MOUNT, false, None),
            (animation::DEATH, false, None),
        ] {
            let mut actor = knockback_actor();
            actor.wire_animation = status;
            actor.begin_knockback(level_shove(3), false);
            assert_eq!(actor.knockback_active(), moves, "status {status}");
            assert_eq!(clip_name(&actor).as_deref(), clip, "status {status}");
        }
    }

    #[test]
    fn engage_transition_in_progress_only_while_drawing_or_sheathing() {
        let skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let cases = [
            (EngageMachine::NotEngaged, false),
            (EngageMachine::Drawing { remaining: 0.5 }, true),
            (EngageMachine::Engaged, false),
            (EngageMachine::Sheathing { remaining: 0.5 }, true),
        ];
        for (engage, in_progress) in cases {
            let mut actor = render_actor_for_test(skeleton.clone(), Vec::new());
            actor.engage = engage;
            assert_eq!(actor.engage_transition_in_progress(), in_progress);
        }
    }

    #[test]
    fn weapon_never_out_without_an_active_target() {
        use ffxi_proto::decode::animation::ATTACK;
        assert!(
            !weapon_drawn(ATTACK, false, false),
            "engaged, target gone: sheathes"
        );
        assert!(
            weapon_drawn(ATTACK, true, false),
            "engaged, target live: out"
        );
        assert!(
            !weapon_drawn(0, true, false),
            "not engaged: sheathed with a target"
        );
        assert!(
            !weapon_drawn(0, false, false),
            "not engaged: sheathed without a target"
        );
    }

    #[test]
    fn animation_locked_status_holds_the_weapon_past_the_corpse() {
        use ffxi_proto::decode::animation::ATTACK;
        assert!(
            weapon_drawn(ATTACK, false, true),
            "stone-locked: stays drawn past the corpse"
        );
        assert!(
            !weapon_drawn(ATTACK, false, false),
            "no lock, no target: sheathed"
        );
        assert!(
            weapon_drawn(ATTACK, true, true),
            "lock with a live target: still out"
        );
    }

    #[test]
    fn has_animation_lock_effect_matches_the_prevent_action_set() {
        // Each of the server's HasPreventActionEffect icons locks
        // (vendor/server/src/map/status_effect_container.cpp).
        for icon in [2u16, 7, 10, 14, 17, 19, 28, 159, 193] {
            assert!(has_animation_lock_effect(&[icon]), "icon {icon} must lock");
        }
        assert!(
            !has_animation_lock_effect(&[40, 41]),
            "Protect/Shell do not lock"
        );
        assert!(!has_animation_lock_effect(&[]));
        assert!(
            has_animation_lock_effect(&[40, 7, 41]),
            "a lock among non-locks still detects"
        );
    }

    #[test]
    fn real_routines_resolve_to_clips() {
        let Some(actor) = load_hume_m() else { return };
        let routines = actor.all_routines();
        let clip = |routine: &str| {
            routine_motion_clip(
                &routines,
                &actor.rejected_routines,
                DatId::from_str(routine),
            )
            .map(|d| d.as_str())
        };

        assert_eq!(clip("ati0").as_deref(), Some("at0?"), "swing routine");
        assert_eq!(clip("in 0").as_deref(), Some("ind?"), "draw routine");
        assert_eq!(clip("out0").as_deref(), Some("otd?"), "sheathe routine");
        assert_eq!(
            clip("cawh").as_deref(),
            Some("mw0?"),
            "white-magic cast routine"
        );

        let swing =
            routine_motion_clip(&routines, &actor.rejected_routines, DatId::from_str("ati0"))
                .unwrap();
        let anims = actor.all_animations();
        let battle = actor.all_battle_clips();
        let ids: Vec<String> = pose_clip_matches(&anims, battle.iter(), swing)
            .iter()
            .map(|a| a.id.as_str())
            .collect();
        assert!(
            ids.contains(&"at00".to_string()) && ids.contains(&"at01".to_string()),
            "swing resolves to at00+at01 (got {ids:?})"
        );
    }

    // A stop-all cue and the event end clear the render child's action: this pins that clearing
    // drops the held cast and the pose pass falls back to idle.
    #[test]
    fn clearing_the_held_scheduler_motion_falls_back_to_idle() {
        let Some(loaded) = load_hume_m() else { return };
        const CAST: [u8; 4] = *b"mw2?";
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.begin_completion_motion(
            DatId::from_name(&CAST),
            CompletionMotion {
                local_clips: &[],
                duration_frames: 600.0,
                max_loops: 2,
                transition_in: HalfFrames::ZERO,
                transition_out: HalfFrames::ZERO,

                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        advance_actor_pose_standalone_locked(&mut actor, 10.0, true);
        assert!(actor.has_action());
        actor.clear_cutscene_action();
        assert!(!actor.has_action());
        advance_actor_pose_standalone_locked(&mut actor, 1.0, false);
        assert!(
            actor
                .coordinator
                .animations
                .iter()
                .flatten()
                .all(|slot| slot
                    .current_animation
                    .as_ref()
                    .is_none_or(|c| !c.animation.id.parameterized_match(&DatId::from_name(&CAST)))),
            "cleared cast must not survive a pose pass"
        );
    }

    // The runtime's stop path (scheduler_runtime) clears the held motion on the render
    // actor when its routine queue dies; either release route must hand the skeleton
    // back to the idle pose set rather than leaving the cast keyed.
    #[test]
    fn released_held_cast_leaves_the_pose_coordinator() {
        let Some(loaded) = load_hume_m() else { return };
        const CAST: [u8; 4] = *b"mw2?";
        for fresh_actor in [false, true] {
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            if !fresh_actor {
                actor.begin_completion_motion(
                    DatId::from_name(&CAST),
                    CompletionMotion {
                        local_clips: &[],
                        duration_frames: 600.0,
                        max_loops: 2,
                        transition_in: HalfFrames::ZERO,
                        transition_out: HalfFrames::ZERO,

                        clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
                    },
                );
            }
            advance_actor_pose_standalone_locked(&mut actor, 30.0, true);
            if fresh_actor {
                let still_held = actor.coordinator.animations.iter().flatten().any(|slot| {
                    slot.current_animation.as_ref().is_some_and(|c| {
                        c.animation.id.parameterized_match(&DatId::from_name(&CAST))
                    })
                });
                assert!(!still_held, "idle actor never held the cast");
                continue;
            }
            actor.clear_cutscene_action();
            advance_actor_pose_standalone_locked(&mut actor, 1.0, false);
            assert!(
                actor
                    .coordinator
                    .animations
                    .iter()
                    .flatten()
                    .all(|slot| slot.current_animation.as_ref().is_none_or(|c| !c
                        .animation
                        .id
                        .parameterized_match(&DatId::from_name(&CAST)))),
                "released cast still owns the rendered skeleton"
            );
        }
    }

    /// An item Motion stage plays its layers at one authored rate and releases after the longest.
    /// The ssit `mi3?` stage lasts 80 routine units, 40 skeleton frames, with a 20 half-frame
    /// transition out (docs/item-use-blocking-observations.json `item_motion_contract`).
    /// Hume male `mi30` declares 16 keys at 0.3, a 53.3-frame span fitted to 40 frames.
    /// `mi31` declares 16 keys at 0.25 and so ends at frame 45 at that shared rate.
    /// A generic completion motion of the same stage still runs to its natural clip length.
    #[test]
    fn item_motion_fits_its_authored_duration_and_generic_motion_keeps_natural_length() {
        let Some(loaded) = load_hume_m() else { return };
        let clip_id = DatId::from_str("mi3?");
        let stage = || CompletionMotion {
            local_clips: &[],
            duration_frames: 80.0,
            max_loops: 1,
            transition_in: HalfFrames::ZERO,
            transition_out: HalfFrames::from_dat(20),

            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        };
        let mut item = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        let natural = rest_clip_len_frames(&item.animations, clip_id)
            .max(rest_clip_len_frames(&item.battle_clips, clip_id));
        assert!(natural > 46.0, "HumeM mi3? outlasts its stage ({natural})");

        item.begin_item_motion(clip_id, stage());
        let mut released_after = None;
        let mut layer_done = HashMap::new();
        for frame in 1..=120 {
            advance_actor_pose_standalone(&mut item, 1.0, None);
            for slot in item.coordinator.animations.iter().flatten() {
                if let Some(c) = slot.current_animation.as_ref() {
                    if c.animation.id.parameterized_match(&clip_id) && c.is_done_looping() {
                        layer_done.entry(c.animation.id.as_str()).or_insert(frame);
                    }
                }
            }
            if !item.has_action() && released_after.is_none() {
                released_after = Some(frame);
            }
        }
        assert_eq!(
            layer_done.get("mi30"),
            Some(&38),
            "the primary layer ends inside the stage"
        );
        assert!(
            released_after.is_some_and(|f| (45..=46).contains(&f)),
            "release follows the longest layer ({released_after:?})"
        );

        let mut generic = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        generic.begin_natural_motion(clip_id, stage());
        let mut generic_released = None;
        for frame in 1..=200 {
            advance_actor_pose_standalone(&mut generic, 1.0, None);
            if !generic.has_action() && generic_released.is_none() {
                generic_released = Some(frame);
            }
        }
        assert_eq!(
            generic_released,
            Some(natural.ceil() as u32),
            "an unpaced motion keeps its natural length"
        );
    }

    #[test]
    fn real_dat_rod_index_twelve_loads_the_second_fishing_file() {
        const ROD_SLOT: u16 = 8 << 12;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for (rod_index, second) in [(10, false), (12, true), (13, false)] {
            let word = Some(ROD_SLOT | rod_index);
            let loaded = load_pc_with_sub_model(&root, 1, false, &[], None, None, None, None, word)
                .expect("load Hume M");
            // The give-up routine's motion in the second file alone.
            assert_eq!(
                is_fishing_routine_motion(&loaded.routines, DatId::from_str("rx2?")),
                second,
                "rod index {rod_index}"
            );
        }
    }

    /// The Elvaan male model and the clips of its fishing DAT, or `None` without an install.
    fn load_elvaan_m_fishing() -> Option<(LoadedActor, Vec<SkeletonAnimation>)> {
        use ffxi_dat::main_dll::{MainDll, ACTION_ANIM_FISHING_OFFSET};
        const ELVAAN_M: u8 = 3;
        let root = ffxi_dat::archive::open_test_install()?;
        let loaded = load_pc(&root, ELVAAN_M, false, &[], None, None, None).expect("load Elvaan M");
        let dll = MainDll::load(root.root()).expect("main dll");
        let base = dll
            .base_action_animation_index(ELVAAN_M)
            .expect("action base");
        let loc = root
            .resolve(u32::from(base + ACTION_ANIM_FISHING_OFFSET))
            .expect("fishing DAT");
        let dir = ffxi_dat::resource_dir::ResourceDir::from_bytes(
            std::fs::read(loc.path_under(&root)).expect("read fishing DAT"),
        );
        Some((loaded, dir.collect_animations()))
    }

    /// A one-loop fishing Motion stage, with its duration and transitions in routine units.
    fn fishing_stage(
        clips: &[SkeletonAnimation],
        duration_frames: f32,
        transition_in: u16,
        transition_out: u16,
    ) -> CompletionMotion<'_> {
        CompletionMotion {
            local_clips: clips,
            duration_frames,
            max_loops: 1,
            transition_in: HalfFrames(transition_in),
            transition_out: HalfFrames(transition_out),

            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        }
    }

    /// The clip, completed loops and finished flag of coordinator slot 0.
    fn body_layer(actor: &FfxiRenderActor) -> Option<(String, u32, bool)> {
        actor
            .motion_playback()
            .layers
            .into_iter()
            .find(|l| l.slot == 0)
            .map(|l| (l.clip.as_str().to_string(), l.loops_completed, l.finished))
    }

    fn body_clip(actor: &FfxiRenderActor) -> Option<String> {
        body_layer(actor).map(|(clip, _, _)| clip)
    }

    /// The stop result `fsh6` plays `fh9?` for 40 routine units, then `fh4?` for 124, under one
    /// AnimationLock. If `fh40` ends before the lock lapses, the fishing tier holds the same
    /// clip after the Motion stage ends. It must not replay it. A replay is a second `fh40`
    /// pass that refuses idle until it ends. The re-trial saw it in 9 of 15 Kuluu releases and
    /// in no reference release
    /// (docs/fishing-idle-nudge-fsh7-9-retrial-survey-131d-w513-20261209.json). Idle starts on
    /// the frame the fishing status clears.
    #[test]
    fn a_finished_result_clip_holds_after_its_stage_and_yields_to_idle() {
        let Some((loaded, clips)) = load_elvaan_m_fishing() else {
            return;
        };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.inputs.fishing_phase = Some(6);
        actor.begin_fitted_motion(DatId::from_str("fh9?"), fishing_stage(&clips, 40.0, 8, 0));
        let mut finished_at = None;
        for frame in 0..110u32 {
            if frame == 20 {
                actor.begin_fitted_motion(
                    DatId::from_str("fh4?"),
                    fishing_stage(&clips, 124.0, 0, 8),
                );
            }
            advance_actor_pose_standalone_locked(&mut actor, 1.0, frame < 86);
            if frame < 20 {
                continue;
            }
            let (clip, loops, finished) = body_layer(&actor).expect("a body layer");
            assert_eq!(clip, "fh40", "frame {frame}");
            match finished_at {
                None if finished => finished_at = Some(frame),
                None => {}
                Some(_) => assert!(finished && loops == 1, "fh40 replayed at frame {frame}"),
            }
        }
        assert!(
            finished_at.is_some_and(|f| f < 85),
            "fh40 ends inside the lock: {finished_at:?}"
        );

        actor.inputs.fishing_phase = None;
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        assert_eq!(body_clip(&actor).as_deref(), Some("idl0"));
    }

    /// The reference plays the Elvaan male `ma0?` finish stage (file 61562 `main`: 24 routine
    /// units, transitions 12 and 12, loop limit 2) as two loops of 0.41 s each, one per stage
    /// duration. The stage ends after the second loop, then the actor returns to `idl0`
    /// (docs/motion-trace-paired-observations-20261204-w33.json `stage_loop_gt1`).
    #[test]
    fn a_two_loop_finish_stage_completes_two_loops_then_idles() {
        const ELVAAN_M: u8 = 3;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = load_pc(&root, ELVAAN_M, false, &[], None, None, None).expect("Elvaan M");
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        let clip_id = DatId::from_str("ma0?");
        let natural = rest_clip_len_frames(&actor.animations, clip_id)
            .max(rest_clip_len_frames(&actor.battle_clips, clip_id));
        assert!(
            natural > 12.0,
            "ma00 outlasts one stage duration ({natural})"
        );
        actor.begin_fitted_motion(
            clip_id,
            CompletionMotion {
                local_clips: &[],
                duration_frames: 24.0,
                max_loops: 2,
                transition_in: HalfFrames::from_dat(12),
                transition_out: HalfFrames::from_dat(12),
                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        let mut most_loops = 0;
        let mut released_after = None;
        for frame in 1..=300u32 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            if let Some((clip, loops, _)) = body_layer(&actor) {
                if clip == "ma00" {
                    most_loops = most_loops.max(loops);
                }
            }
            if !actor.has_action() {
                released_after = Some(frame);
                break;
            }
        }
        assert_eq!(most_loops, 2, "ma00 completes both loops before it ends");
        // 24 routine units are 12 skeleton frames per loop.
        let released_after = released_after.expect("the finish stage ends") as f32;
        assert!(
            (released_after - 24.0).abs() <= 1.5,
            "each loop lasts the stage duration: {released_after} frames"
        );
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        assert_eq!(body_clip(&actor).as_deref(), Some("idl0"));
    }

    /// The wait routine `fsh0` loops its clip many times. When the angler's status leaves fishing
    /// with no result status, the stopped routine's clip must not go on looping.
    #[test]
    fn a_stopped_routine_releases_the_clip_it_loops() {
        let Some((loaded, clips)) = load_elvaan_m_fishing() else {
            return;
        };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.inputs.fishing_phase = Some(0);
        let mut stage = fishing_stage(&clips, 40.0, 8, 0);
        stage.max_loops = 19;
        actor.begin_fitted_motion(DatId::from_str("fh1?"), stage);
        actor.tag_action_routine(*b"fsh0");
        for _ in 0..30 {
            advance_actor_pose_standalone_locked(&mut actor, 1.0, true);
        }
        assert_eq!(body_clip(&actor).as_deref(), Some("fh10"));

        assert!(!actor.release_routine_motion(&[*b"fsh7"]));
        assert!(actor.release_routine_motion(&[*b"fsh0"]));
        actor.inputs.fishing_phase = None;
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        assert!(!actor.has_action());
        assert_eq!(body_clip(&actor).as_deref(), Some("idl0"));
    }

    /// A cast queues the `fsh0` routine before the pose pass, but its first Motion stage
    /// `fh0?` starts after it. Until then the fishing tier must not start the wait clip `fh1?`
    /// itself. The same re-trial saw `fh10` before `fh00` in 13 of 19 Kuluu casts and in no
    /// reference cast.
    #[test]
    fn a_cast_keeps_idle_until_the_cast_stage_starts() {
        let Some((loaded, clips)) = load_elvaan_m_fishing() else {
            return;
        };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        for _ in 0..5 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert_eq!(body_clip(&actor).as_deref(), Some("idl0"));

        actor.inputs.fishing_phase = Some(0);
        for frame in 0..3 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            assert_eq!(body_clip(&actor).as_deref(), Some("idl0"), "frame {frame}");
        }
        actor.begin_fitted_motion(
            DatId::from_str("fh0?"),
            fishing_stage(&clips, 136.0, 16, 16),
        );
        advance_actor_pose_standalone_locked(&mut actor, 1.0, true);
        assert_eq!(body_clip(&actor).as_deref(), Some("fh00"));
    }

    /// A fitted Motion stage plays one loop of its primary clip per stage duration. The Elvaan
    /// male fight stage loops `fhb?` (60 frames) in 80 routine units, 40 skeleton frames, so its
    /// rate is 1.5 and each loop ends 40 frames after the last, as the reference trace shows
    /// (docs/fishing-idle-nudge-fsh7-9-paired-survey-131d-w499-20261209.json `motion_rates`).
    /// A completion motion of the same stage loops at the clip's natural 60 frames.
    #[test]
    fn fitted_motion_loops_the_fight_clip_once_per_stage_duration() {
        let Some((loaded, clips)) = load_elvaan_m_fishing() else {
            return;
        };
        let clip_id = DatId::from_str("fhb?");
        let stage = || CompletionMotion {
            local_clips: &clips,
            duration_frames: 80.0,
            max_loops: 100,
            transition_in: HalfFrames::ZERO,
            transition_out: HalfFrames::ZERO,

            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        };
        let loops_at = |actor: &mut FfxiRenderActor, frames: u32| {
            let mut out = Vec::new();
            for _ in 0..frames {
                advance_actor_pose_standalone(actor, 1.0, None);
                let primary = actor
                    .coordinator
                    .animations
                    .iter()
                    .flatten()
                    .filter_map(|slot| slot.current_animation.as_ref())
                    .find(|c| c.animation.id.as_str() == "fhb0")
                    .map(|c| c.loops_completed());
                out.push(primary);
            }
            out
        };

        let mut fitted = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        fitted.begin_fitted_motion(clip_id, stage());
        assert_eq!(fitted.action.and_then(|a| a.authored_rate), Some(1.5));
        let loops = loops_at(&mut fitted, 121);
        assert_eq!(loops[38], Some(0), "first loop still running at frame 39");
        assert_eq!(loops[40], Some(1), "one loop by frame 41");
        assert_eq!(loops[120], Some(3), "three loops by frame 121");

        let mut natural = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        natural.begin_natural_motion(clip_id, stage());
        let loops = loops_at(&mut natural, 121);
        assert_eq!(loops[40], Some(0), "natural loop lasts 60 frames");
        assert_eq!(loops[120], Some(2));
    }

    fn keyed_span_clip(id: &str, num_frames: usize, key_frame_duration: f32) -> SkeletonAnimation {
        SkeletonAnimation {
            id: DatId::from_str(id),
            num_joints: 0,
            num_frames,
            key_frame_duration,
            key_frame_sets: HashMap::new(),
            channel_markers: HashMap::new(),
        }
    }

    /// Every routine kind paces a clip by its stage: ranged, cast, event, death, swing and ability
    /// stages. Each row holds the clip's frame count and key-frame duration, the stage duration,
    /// and the rate the reference trace reports (docs/ranged-attack-motion-observations.json `stage_rate`).
    #[test]
    fn fitted_loop_rate_matches_the_recorded_routine_rates() {
        for (stage, num_frames, key_frame_duration, duration, rate) in [
            ("lc03 gu00", 16, 0.5, 56.0, 1.0714),
            ("lc03 gu10", 16, 0.25, 85.0, 1.4118),
            ("ls03 gu20", 42, 1.0, 84.0, 0.9762),
            ("lc06 yu00", 28, 0.5, 116.0, 0.931),
            ("lc06 yu10", 16, 0.25, 85.0, 1.4118),
            ("ls06 yu20", 44, 1.0, 86.0, 1.0),
            ("lc04 na00", 16, 0.5, 56.0, 1.0714),
            ("lc04 na10", 16, 0.25, 85.0, 1.4118),
            ("ls04 na20", 81, 1.0, 160.0, 1.0),
            ("cawh mw0?", 15, 0.3, 93.0, 1.0036),
            ("cabk mb0?", 15, 1.0, 33.0, 0.8485),
            ("event sor1 ae20", 25, 0.4, 96.0, 1.25),
            ("event sor2 ae30", 39, 0.5, 84.0, 1.8095),
            ("event em02 blu0", 41, 0.5, 152.0, 1.0526),
            ("death dd00", 61, 0.5, 184.0, 1.3043),
            ("swing ati0 at00", 46, 1.0, 110.0, 0.8182),
            ("swing ati1 at10", 46, 1.0, 100.0, 0.9),
            ("ability main b000", 11, 1.0, 35.0, 0.5714),
            ("ability main b020", 46, 1.0, 70.0, 1.2857),
        ] {
            let clip = keyed_span_clip("tmp0", num_frames, key_frame_duration);
            let fitted = fitted_loop_rate(&clip, duration)
                .unwrap_or_else(|| panic!("{stage}: a positive stage has a rate"));
            assert!(
                (fitted - rate).abs() < 5e-4,
                "{stage}: fitted {fitted}, reference {rate}"
            );
        }
    }

    #[test]
    fn a_routine_stage_is_fitted_and_an_unpaced_motion_is_not() {
        let motion = |duration_frames| CompletionMotion {
            local_clips: &[],
            duration_frames,
            max_loops: 1,
            transition_in: HalfFrames::ZERO,
            transition_out: HalfFrames::ZERO,
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        };
        type Begin = fn(&mut FfxiRenderActor, DatId, CompletionMotion<'_>);
        let fitted = Some(76.0 / 42.0);
        let cases: [(Begin, f32, Option<f32>); 6] = [
            (FfxiRenderActor::begin_event_motion, 84.0, fitted),
            (FfxiRenderActor::begin_corpse_motion, 84.0, fitted),
            (FfxiRenderActor::begin_swing_motion, 84.0, fitted),
            (FfxiRenderActor::begin_completion_motion, 84.0, fitted),
            (FfxiRenderActor::begin_completion_motion, 0.0, None),
            (FfxiRenderActor::begin_natural_motion, 84.0, None),
        ];
        for (begin, duration, rate) in cases {
            let mut actor = render_actor_stub(1);
            actor.animations = Arc::new(vec![keyed_span_clip("ae30", 39, 0.5)]);
            begin(&mut actor, DatId::from_str("ae3?"), motion(duration));
            assert_eq!(actor.action.unwrap().authored_rate, rate);
        }
    }

    #[test]
    fn a_stage_is_paced_by_its_duration_unless_it_has_none() {
        let clips = [keyed_span_clip("gu10", 16, 0.25)];
        let stage = |duration| StageMotion {
            clip: DatId::from_str("gu1?"),
            duration,
            blend: stage_motion::StageBlend {
                incoming: HalfFrames::ZERO,
                outgoing: HalfFrames::ZERO,
            },
        };
        let rate = Some(60.0 / 42.5);
        assert_eq!(
            stage_pacing(&[], &clips, &stage(85.0), false, 60.0),
            (42.5, rate)
        );
        assert_eq!(
            stage_pacing(&[], &clips, &stage(85.0), true, 900.0),
            (900.0, rate)
        );
        assert_eq!(
            stage_pacing(&[], &clips, &stage(0.0), false, 60.0),
            (60.0, None)
        );
    }

    /// The aim's wind-up and the pose it holds each play at their own stage's rate.
    #[test]
    fn the_ranged_aim_fits_its_wind_up_and_its_hold_to_their_stages() {
        let skeleton = Skeleton {
            id: DatId::from_str("test"),
            joints: Vec::new(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        };
        let mut actor = render_actor_for_test(skeleton, vec![Mat4::IDENTITY]);
        actor.world_id = 7;
        actor.ranged_info = Some(6);
        actor.animations = Arc::new(vec![
            keyed_span_clip("yu00", 28, 0.5),
            keyed_span_clip("yu10", 16, 0.25),
        ]);
        let mut routines = retail_shaped_ranged_routines();
        let aim = routines.get_mut(&DatId::from_str("lc06")).unwrap();
        aim.stages[0].stage.duration_frames = 116;
        aim.stages[1].stage.duration_frames = 85;
        actor.routines = Arc::new(routines);
        let (mut world, ent) = ranged_overlay_world(actor);

        push_and_dispatch(
            &mut world,
            7,
            ffxi_proto::melee::CATEGORY_RANGED_START,
            None,
        );
        let action = |world: &World| world.get::<FfxiRenderActor>(ent).unwrap().action.unwrap();
        assert_eq!(action(&world).authored_rate, Some(54.0 / 58.0));
        for _ in 0..90 {
            let mut actor = world.get_mut::<FfxiRenderActor>(ent).unwrap();
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert_eq!(action(&world).clip_id, DatId::from_str("yu1?"));
        assert_eq!(action(&world).authored_rate, Some(60.0 / 42.5));
    }

    /// The fitted rate reproduces the reference emote rates from the Hume male emote stages
    /// (docs/emote-motion-routine-observations-20261215-implement-e684-w37.json `paired_check`).
    /// Each case is the clip's frame count and key-frame duration, the stage duration, and the
    /// rate the reference trace reports.
    #[test]
    fn fitted_loop_rate_matches_the_recorded_emote_rates() {
        let clip = |num_frames, key_frame_duration| SkeletonAnimation {
            id: DatId::from_str("pok0"),
            num_joints: 0,
            num_frames,
            key_frame_duration,
            key_frame_sets: HashMap::new(),
            channel_markers: HashMap::new(),
        };
        for (emote, num_frames, key_frame_duration, stage, rate) in [
            ("/doubt pok?", 39, 0.5, 110.0, 1.3818),
            ("/poke pok?", 39, 0.5, 152.0, 1.0),
            ("/huh why?", 41, 0.5, 152.0, 1.0526),
            ("/sulk sig?", 41, 0.5, 180.0, 0.8889),
            ("/shocked sur?", 36, 0.5, 140.0, 1.0),
            ("/hurray ye6?", 56, 0.4, 274.0, 1.0036),
        ] {
            let fitted = fitted_loop_rate(&clip(num_frames, key_frame_duration), stage)
                .unwrap_or_else(|| panic!("{emote}: a positive stage has a rate"));
            assert!(
                (fitted - rate).abs() < 5e-4,
                "{emote}: fitted {fitted}, reference {rate}"
            );
        }
        assert_eq!(fitted_loop_rate(&clip(39, 0.5), 0.0), None);
    }

    /// An item Motion stage with no authored duration keeps natural playback.
    #[test]
    fn item_motion_without_a_duration_keeps_natural_length() {
        let Some(loaded) = load_hume_m() else { return };
        let clip_id = DatId::from_str("mi3?");
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        actor.begin_item_motion(
            clip_id,
            CompletionMotion {
                local_clips: &[],
                duration_frames: 0.0,
                max_loops: 1,
                transition_in: HalfFrames::ZERO,
                transition_out: HalfFrames::ZERO,

                clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
            },
        );
        assert!(actor.action.is_some_and(|a| a.authored_rate.is_none()));
    }

    #[test]
    fn recorded_npc_layer_instances_rates_phases_and_retirement_match() {
        use ffxi_actor::animation::{AnimationTransition, PreviousSide};
        fn layers(fade: &AnimationTransition, out: &mut Vec<(String, f32, f32)>) {
            match &fade.previous {
                PreviousSide::Live(ctx) => out.push((
                    ctx.animation.id.as_str().to_owned(),
                    ctx.current_frame * ctx.animation.key_frame_duration,
                    1.0,
                )),
                PreviousSide::Blending(earlier) => layers(earlier, out),
                PreviousSide::Frozen(_) => panic!("NPC locomotion froze a live layer"),
            }
            out.push((
                fade.next.animation.id.as_str().to_owned(),
                fade.next.current_frame * fade.next.animation.key_frame_duration,
                fade.incoming_weight(),
            ));
        }
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("testdata/recorded_npc_layers.json")).unwrap();
        let mut samples = 0;
        for case in cases["cases"].as_array().unwrap() {
            let frames = case.as_array().unwrap();
            let mut coord = SkeletonAnimationCoordinator::new();
            let mut prior_name = String::new();
            for (index, frame) in frames.iter().enumerate() {
                let q = frame["speed"].as_f64().unwrap() as f32;
                let (name, rate, keys, key_rate) = if q <= 0.0001 {
                    ("idl0", 1.0, 16, 0.25)
                } else if q <= 0.5 {
                    ("wlk0", 3.0 * q, 19, 1.0)
                } else {
                    ("run0", q, 11, 0.5)
                };
                let id = DatId::from_str(name);
                if name != prior_name {
                    let mut clip =
                        keyed_test_anim(name.as_bytes().try_into().unwrap(), 0, keys - 1);
                    clip.key_frame_duration = key_rate;
                    coord.register_locomotion_animation(clip, rate, 8.0);
                } else {
                    coord.set_current_playback_rate(id, rate);
                }
                if index == 0 {
                    coord.animations[0]
                        .as_mut()
                        .unwrap()
                        .current_animation
                        .as_mut()
                        .unwrap()
                        .current_frame = frame["layers"][0][1].as_f64().unwrap() as f32 / key_rate;
                } else {
                    coord.update(1.0);
                }
                let animator = coord.animations[0].as_ref().unwrap();
                let mut actual = Vec::new();
                if let Some(fade) = &animator.transition {
                    layers(fade, &mut actual);
                } else {
                    let ctx = animator.current_animation.as_ref().unwrap();
                    actual.push((
                        name.to_owned(),
                        ctx.current_frame * ctx.animation.key_frame_duration,
                        1.0,
                    ));
                }
                let expected = frame["layers"].as_array().unwrap();
                assert_eq!(actual.len(), expected.len(), "sample {index}");
                for ((name, key, weight), expected) in actual.iter().zip(expected) {
                    assert_eq!(name, expected[0].as_str().unwrap(), "sample {index}");
                    assert!(
                        (key - expected[1].as_f64().unwrap() as f32).abs() < 0.0002,
                        "sample {index} {name}: {key} vs {}",
                        expected[1]
                    );
                    assert!(
                        (weight - expected[2].as_f64().unwrap() as f32).abs() < 0.000001,
                        "sample {index} {name} weight"
                    );
                }
                prior_name = name.to_owned();
                samples += 1;
            }
        }
        assert_eq!(samples, 293);
    }

    #[test]
    fn published_npc_pose_clock_matches_at_30_60_and_120_host_fps() {
        use crate::npc_presentation_motion::{
            ActorMotionIdentity, NpcMotionInput, NpcPresentationMotionPlugin,
            NpcPresentationMotionSet,
        };
        let mut results = Vec::new();
        for fps in [30, 15, 60, 120] {
            let mut app = App::new();
            app.init_resource::<Time>()
                .init_resource::<kuluu_render_core::snapshot::SceneState>()
                .init_resource::<combat_stance::RestStance>()
                .init_resource::<combat_stance::WalkMode>()
                .init_resource::<combat_stance::SelfMoveIntent>()
                .init_resource::<FfxiSkinRegistry>()
                .init_resource::<crate::scene::Target>()
                .init_resource::<crate::scene::TrackedEntities>()
                .add_plugins(NpcPresentationMotionPlugin)
                .add_systems(
                    Update,
                    tick_live_ffxi_actors.after(NpcPresentationMotionSet::Publish),
                );
            app.world_mut()
                .resource_mut::<FfxiSkinRegistry>()
                .alloc_skin();
            let mut actor = render_actor_stub(1);
            actor.animations = Arc::new(vec![
                keyed_test_anim(b"idl0", 0, 100),
                keyed_test_anim(b"wlk0", 0, 100),
                keyed_test_anim(b"run0", 0, 100),
            ]);
            let entity = app
                .world_mut()
                .spawn((actor, GlobalTransform::default(), Visibility::Inherited))
                .id();
            let identity = ActorMotionIdentity {
                world_id: 1,
                incarnation: entity.to_bits(),
            };
            let frame = |generation, x| NpcMotionInput::Frame {
                zone_generation: generation,
                actor: identity,
                arrival_position: Vec3::new(x, 0.0, 0.0),
                game_ticks: 2.0,
                animation_base_speed: 5.0,
                speed_rule: Default::default(),
                heading_radians: 0.0,
            };
            {
                let mut scene = app
                    .world_mut()
                    .resource_mut::<kuluu_render_core::snapshot::SceneState>();
                scene.dirty = true;
                scene.snapshot.entities.push(kuluu_snapshot::Entity {
                    id: 1,
                    act_index: 1,
                    kind: kuluu_snapshot::EntityKind::Npc,
                    name: Some("Patrol".into()),
                    pos: Default::default(),
                    heading: 0,
                    hp_pct: Some(100),
                    bt_target_id: 0,
                    face_target: 0,
                    position_update: None,
                    claim_id: 0,
                    speed: 13,
                    speed_base: 50,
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
                });
            }
            app.world_mut()
                .write_message(NpcMotionInput::Reset { zone_generation: 1 });
            app.world_mut().write_message(frame(1, 0.0));
            app.update();
            let pose = |app: &App| {
                let actor = app.world().get::<FfxiRenderActor>(entity).unwrap();
                let animator = actor.coordinator.animations[0].as_ref().unwrap();
                let current = animator.current_animation.as_ref().unwrap();
                (
                    current.animation.id,
                    current.current_frame,
                    animator
                        .transition
                        .as_ref()
                        .map_or(1.0, |fade| fade.incoming_weight()),
                )
            };
            let mut states = std::collections::BTreeMap::new();
            let mut previous_game_frame = 0;
            for host in 1..=fps {
                let game_frame = host * 30 / fps;
                let before = pose(&app);
                for due in previous_game_frame + 1..=game_frame {
                    if due == 16 {
                        app.world_mut()
                            .write_message(NpcMotionInput::Reset { zone_generation: 2 });
                        let mut scene = app
                            .world_mut()
                            .resource_mut::<kuluu_render_core::snapshot::SceneState>();
                        scene.snapshot.zone_id = Some(100);
                        scene.dirty = true;
                    }
                    let position = if due <= 4 {
                        due as f32 * 0.6
                    } else if due < 20 {
                        2.4
                    } else {
                        2.4 + (due - 20) as f32 * 0.05
                    };
                    app.world_mut()
                        .write_message(frame(if due < 16 { 1 } else { 2 }, position));
                }
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(std::time::Duration::from_secs_f32(1.0 / fps as f32));
                app.update();
                let after = pose(&app);
                if game_frame == previous_game_frame {
                    assert_eq!(after, before, "pose advanced without a gameplay frame");
                } else {
                    states.insert(game_frame, after);
                }
                previous_game_frame = game_frame;
            }
            app.world_mut()
                .write_message(NpcMotionInput::Remove { actor: identity });
            app.update();
            assert!(app
                .world()
                .get::<FfxiRenderActor>(entity)
                .unwrap()
                .presentation_playback
                .is_none());
            let before = pose(&app);
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 120.0));
            app.update();
            let after = pose(&app);
            assert_eq!(after.0, before.0);
            assert!(
                (after.1 - before.1 - 0.25).abs() < 0.0001,
                "legacy clock did not resume"
            );
            results.push(states);
        }
        for clip in ["idl0", "wlk0", "run0"] {
            assert!(
                results[0]
                    .values()
                    .any(|state| state.0 == DatId::from_str(clip)),
                "missing {clip} coverage"
            );
        }
        for (fps, states) in [15, 60, 120].into_iter().zip(&results[1..]) {
            for (index, actual) in states {
                let expected = results[0].get(index).unwrap();
                assert_eq!(actual.0, expected.0, "host{fps} sample{index} clip");
                assert!(
                    (actual.1 - expected.1).abs() < 0.0001,
                    "host{fps} sample{index} frame: {actual:?} vs {expected:?}"
                );
                assert!(
                    (actual.2 - expected.2).abs() < 0.000001,
                    "host{fps} sample{index} weight: {actual:?} vs {expected:?}"
                );
            }
        }
    }

    fn chased_mob_clip_starts(clips: &[&[u8; 4]], step_yps: f32) -> Vec<String> {
        engaged_clip_starts(kuluu_snapshot::EntityKind::Mob, Vec3::X, clips, step_yps)
    }

    /// The clips an engaged actor starts while it travels toward `direction`
    /// with a fixed heading.
    fn engaged_clip_starts(
        kind: kuluu_snapshot::EntityKind,
        direction: Vec3,
        clips: &[&[u8; 4]],
        step_yps: f32,
    ) -> Vec<String> {
        use crate::npc_presentation_adapter::NpcPresentationAdapterPlugin;
        use crate::npc_presentation_motion::{
            NpcPresentationMotionPlugin, NpcPresentationMotionSet,
        };
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<kuluu_render_core::snapshot::SceneState>()
            .init_resource::<combat_stance::RestStance>()
            .init_resource::<combat_stance::WalkMode>()
            .init_resource::<combat_stance::SelfMoveIntent>()
            .init_resource::<combat_stance::EntityPrediction>()
            .init_resource::<crate::cutscene_actor_state::CutsceneActorState>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<crate::scene::Target>()
            .init_resource::<crate::scene::TrackedEntities>()
            .insert_resource(combat_stance::MotionProbe::init())
            .add_plugins((NpcPresentationMotionPlugin, NpcPresentationAdapterPlugin))
            .add_systems(
                Update,
                (
                    combat_stance::track_entity_motion_system,
                    tick_live_ffxi_actors,
                )
                    .chain()
                    .after(NpcPresentationMotionSet::Publish),
            );
        app.world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_skin();
        let mob = kuluu_snapshot::Entity {
            id: 1,
            act_index: 1,
            kind,
            name: Some("Chaser".into()),
            pos: Default::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 2,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 125,
            speed_base: 50,
            look: None,
            animation: ffxi_proto::decode::animation::ATTACK,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        };
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&mob);
        {
            let mut scene = app
                .world_mut()
                .resource_mut::<kuluu_render_core::snapshot::SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
            scene.snapshot.zone_generation = 1;
            scene.snapshot.entities = vec![mob];
            scene.dirty = true;
        }
        let mut actor = render_actor_stub(1);
        actor.animations = Arc::new(
            clips
                .iter()
                .map(|name| keyed_test_anim(name, 0, 100))
                .collect(),
        );
        let root = app
            .world_mut()
            .spawn((
                actor,
                Transform::default(),
                GlobalTransform::default(),
                Visibility::Inherited,
            ))
            .id();
        let wire = app
            .world_mut()
            .spawn((
                kuluu_render_core::components::WorldEntity {
                    id: 1,
                    act_index: 1,
                    kind,
                },
                Transform::default(),
                FfxiRenderRoot(root),
            ))
            .id();
        let mut starts: Vec<String> = Vec::new();
        for frame in 0..180 {
            let travelled = (frame.clamp(30, 51) - 30) as f32 * step_yps / 30.0;
            app.world_mut()
                .get_mut::<Transform>(wire)
                .unwrap()
                .translation = direction * travelled;
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 30.0));
            app.update();
            let actor = app.world().get::<FfxiRenderActor>(root).unwrap();
            if let Some(animator) = actor.coordinator.animations[0].as_ref() {
                if let Some(current) = animator.current_animation.as_ref() {
                    let id = current.animation.id.as_str();
                    if starts.last() != Some(&id) {
                        starts.push(id);
                    }
                }
            }
        }
        starts
    }

    #[test]
    fn a_chasing_mob_picks_its_gait_from_motion_speed_not_the_speed_byte() {
        let with_stance: &[&[u8; 4]] = &[b"idl0", b"wlk0", b"run0", b"btl0"];
        assert_eq!(
            chased_mob_clip_starts(with_stance, 5.0),
            ["btl0", "wlk0", "run0", "wlk0", "btl0"]
        );
        assert_eq!(
            chased_mob_clip_starts(with_stance, 2.0),
            ["btl0", "wlk0", "btl0"]
        );
        let without_stance: &[&[u8; 4]] = &[b"idl0", b"wlk0", b"run0"];
        let starts = chased_mob_clip_starts(without_stance, 5.0);
        assert!(
            starts.ends_with(&["wlk0".into(), "run0".into(), "wlk0".into()]),
            "an engaged mob without a stance clip holds its closing walk: {starts:?}"
        );
    }

    #[test]
    fn an_engaged_actor_seen_by_the_player_never_side_steps() {
        use kuluu_snapshot::EntityKind;
        let clips: &[&[u8; 4]] = &[
            b"idl0", b"wlk0", b"run0", b"btl0", b"mvl0", b"mvr0", b"mvb0",
        ];
        for kind in [EntityKind::Pc, EntityKind::Mob] {
            for direction in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
                let starts = engaged_clip_starts(kind, direction, clips, 5.0);
                assert!(
                    starts.iter().any(|id| id == "run0" || id == "wlk0"),
                    "{kind:?} toward {direction}: {starts:?}"
                );
                assert!(
                    !starts.iter().any(|id| id.starts_with("mv")),
                    "{kind:?} toward {direction}: {starts:?}"
                );
            }
        }
    }

    #[test]
    fn a_changed_base_pick_replaces_a_turn_routine_clip() {
        let mut actor = render_actor_stub(1);
        actor.animations = Arc::new(vec![
            keyed_test_anim(b"idl0", 0, 100),
            keyed_test_anim(b"wlk0", 0, 100),
            keyed_test_anim(b"run0", 0, 100),
        ]);
        let play = |actor: &mut FfxiRenderActor, pose| {
            actor.inputs = inputs_for_pose(pose, true);
            advance_actor_pose_standalone(actor, 1.0, None);
            actor.current_clip_id().map(|id| id.as_str())
        };
        let turn = || CompletionMotion {
            local_clips: &[],
            duration_frames: 30.0,
            max_loops: 1,
            transition_in: HalfFrames::ZERO,
            transition_out: HalfFrames::ZERO,
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        };

        assert_eq!(play(&mut actor, PoseState::Walk).as_deref(), Some("wlk?"));
        actor.begin_turn_motion(DatId::from_str("idl?"), turn());
        assert_eq!(play(&mut actor, PoseState::Walk).as_deref(), Some("idl?"));
        assert_eq!(play(&mut actor, PoseState::Run).as_deref(), Some("run?"));
        assert_eq!(play(&mut actor, PoseState::Walk).as_deref(), Some("wlk?"));
        assert_eq!(play(&mut actor, PoseState::Idle).as_deref(), Some("wlk?"));

        // The missing stance clip is a failed pick, which replaces nothing.
        actor.begin_turn_motion(DatId::from_str("idl?"), turn());
        assert_eq!(play(&mut actor, PoseState::Idle).as_deref(), Some("idl?"));

        // Another routine's Motion stage still owns the pose through a new pick.
        actor.begin_completion_motion(DatId::from_str("idl?"), turn());
        assert_eq!(play(&mut actor, PoseState::Run).as_deref(), Some("idl?"));
    }

    fn idle_motion_actor() -> FfxiRenderActor {
        let mut actor = render_actor_stub(1);
        actor.animations = Arc::new(vec![
            keyed_test_anim(b"idl0", 0, 100),
            keyed_test_anim(b"tlk0", 0, 100),
            keyed_test_anim(b"sha0", 0, 100),
        ]);
        actor.inputs = inputs_for_pose(PoseState::Idle, false);
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        actor
    }

    fn settled_clip(actor: &mut FfxiRenderActor) -> Option<String> {
        for _ in 0..8 {
            advance_actor_pose_standalone(actor, 1.0, None);
        }
        actor.current_clip_id().map(|id| id.as_str())
    }

    fn looping_motion() -> CompletionMotion<'static> {
        CompletionMotion {
            local_clips: &[],
            duration_frames: 30.0,
            max_loops: 0,
            transition_in: HalfFrames::ZERO,
            transition_out: HalfFrames::ZERO,
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        }
    }

    #[test]
    fn an_unended_motion_loops_until_the_actor_does_something_else() {
        let wind = DatId::from_str("tlk?");
        let mut actor = idle_motion_actor();
        actor.animations = Arc::new(vec![
            keyed_test_anim(b"idl0", 0, 100),
            keyed_test_anim(b"run0", 0, 100),
            keyed_test_anim(b"tlk0", 0, 100),
        ]);

        actor.begin_unended_motion(wind, looping_motion());
        for _ in 0..400 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert_eq!(actor.active_action_clip(), Some(&wind));
        assert!(!actor.death_waits_on_action());

        actor.inputs = inputs_for_pose(PoseState::Run, false);
        assert_eq!(settled_clip(&mut actor).as_deref(), Some("run?"));
        assert!(!actor.has_action(), "a move ends it");

        actor.inputs = inputs_for_pose(PoseState::Idle, false);
        settled_clip(&mut actor);
        actor.begin_unended_motion(wind, looping_motion());
        actor.wire_animation = ffxi_proto::decode::animation::ATTACK;
        settled_clip(&mut actor);
        assert!(!actor.has_action(), "a new status byte ends it");

        actor.begin_unended_motion(wind, looping_motion());
        actor.drop_unended_motion();
        assert!(!actor.has_action(), "another action ends it");

        actor.begin_unended_motion(wind, looping_motion());
        actor.inputs.dead = true;
        settled_clip(&mut actor);
        assert!(!actor.has_action(), "a death ends it");
    }

    #[test]
    fn a_death_waits_for_a_motion_that_a_routine_ends() {
        let mut actor = idle_motion_actor();
        actor.begin_completion_motion(DatId::from_str("tlk?"), looping_motion());
        assert!(actor.death_waits_on_action());
        actor.drop_unended_motion();
        assert!(actor.has_action());
    }

    #[test]
    fn an_idle_motion_name_ends_a_loop_that_another_routine_started() {
        let mut actor = idle_motion_actor();
        actor.begin_event_motion(DatId::from_str("tlk?"), looping_motion());
        actor.tag_action_routine(*b"tlk0");
        assert_eq!(settled_clip(&mut actor).as_deref(), Some("tlk?"));

        actor.set_event_idle_motion(*b"idl0");
        assert_eq!(settled_clip(&mut actor).as_deref(), Some("idl?"));
        assert!(!actor.has_action());
    }

    #[test]
    fn an_idle_motion_name_stands_until_the_event_end() {
        let mut actor = idle_motion_actor();
        actor.set_event_idle_motion(*b"sha0");
        assert_eq!(settled_clip(&mut actor).as_deref(), Some("sha?"));

        actor.begin_event_motion(
            DatId::from_str("tlk?"),
            CompletionMotion {
                max_loops: 1,
                ..looping_motion()
            },
        );
        assert_eq!(settled_clip(&mut actor).as_deref(), Some("tlk?"));
        for _ in 0..200 {
            advance_actor_pose_standalone(&mut actor, 1.0, None);
        }
        assert_eq!(
            actor.current_clip_id().map(|id| id.as_str()).as_deref(),
            Some("sha?")
        );

        actor.release_event_idle();
        assert_eq!(settled_clip(&mut actor).as_deref(), Some("idl?"));
    }

    #[test]
    fn an_idle_motion_name_keeps_a_loop_of_that_name() {
        let mut actor = idle_motion_actor();
        actor.begin_event_motion(DatId::from_str("sha?"), looping_motion());
        assert_eq!(settled_clip(&mut actor).as_deref(), Some("sha?"));

        actor.set_event_idle_motion(*b"sha0");
        assert_eq!(settled_clip(&mut actor).as_deref(), Some("sha?"));
        assert!(!actor.has_action());
    }

    #[test]
    fn a_locked_swing_holds_and_the_new_gait_replaces_it_when_the_lock_lapses() {
        let mut actor = render_actor_stub(1);
        actor.animations = Arc::new(vec![
            keyed_test_anim(b"btl0", 0, 100),
            keyed_test_anim(b"at00", 0, 100),
            keyed_test_anim(b"run0", 0, 100),
        ]);
        let play = |actor: &mut FfxiRenderActor, pose, locked| {
            actor.inputs = inputs_for_pose(pose, true);
            super::test_support::advance_actor_pose_standalone_locked(actor, 1.0, locked);
            actor.current_clip_id().map(|id| id.as_str())
        };
        let swing = || CompletionMotion {
            local_clips: &[],
            duration_frames: 200.0,
            max_loops: 1,
            transition_in: HalfFrames::ZERO,
            transition_out: HalfFrames::ZERO,
            clip_range: ffxi_dat::scheduler::MotionClipRange::Whole,
        };

        play(&mut actor, PoseState::Idle, false);
        actor.begin_swing_motion(DatId::from_str("at0?"), swing());
        assert_eq!(
            play(&mut actor, PoseState::Idle, true).as_deref(),
            Some("at0?")
        );
        assert_eq!(
            play(&mut actor, PoseState::Run, true).as_deref(),
            Some("at0?"),
            "no base pick is played under the lock"
        );
        assert_eq!(
            play(&mut actor, PoseState::Run, false).as_deref(),
            Some("run?"),
            "the pick that changed under the lock is played when it lapses"
        );

        // A standing actor's pick does not change, so its swing outlasts the lock.
        play(&mut actor, PoseState::Idle, false);
        actor.begin_swing_motion(DatId::from_str("at0?"), swing());
        play(&mut actor, PoseState::Idle, true);
        assert_eq!(
            play(&mut actor, PoseState::Idle, false).as_deref(),
            Some("at0?")
        );
    }

    #[test]
    fn presentation_cadence_uses_context_rates_and_releases_them_to_legacy() {
        let mut actor = render_actor_stub(1);
        actor.animations = Arc::new(vec![
            keyed_test_anim(b"idl0", 0, 100),
            keyed_test_anim(b"wlk0", 0, 100),
            keyed_test_anim(b"run0", 0, 100),
        ]);
        actor.inputs = inputs_for_pose(PoseState::Idle, false);
        actor.presentation_playback = Some(1.0);
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        actor.inputs = inputs_for_pose(PoseState::Walk, false);
        actor.inputs.playback_rate = 0.6;
        actor.presentation_playback = Some(0.6);
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        let start = slot_frame(&actor, 0);
        actor.presentation_playback = Some(0.3);
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        assert!((slot_frame(&actor, 0) - start - 0.3).abs() < 1e-5);
        assert!(actor.coordinator.is_transitioning());
        let before_handoff = slot_frame(&actor, 0);
        actor.presentation_playback = None;
        actor.inputs.playback_rate = 1.2;
        advance_actor_pose_standalone(&mut actor, 1.0, None);
        assert!((slot_frame(&actor, 0) - before_handoff - 1.2).abs() < 1e-5);
        advance_actor_pose_standalone(&mut actor, 5.0 / 1.2, None);
        assert!(!actor.coordinator.is_transitioning());
    }

    #[test]
    fn a_ridden_mount_clip_advances_at_its_own_share_of_the_rider_rate() {
        let advance = |pose, mount_clip_rate| {
            let mut actor = render_actor_stub(1);
            actor.animations = Arc::new(vec![
                keyed_test_anim(b"idl0", 0, 100),
                keyed_test_anim(b"wlk0", 0, 100),
            ]);
            actor.mount_clip_rate = mount_clip_rate;
            actor.inputs = inputs_for_pose(pose, false);
            advance_actor_pose_standalone(&mut actor, 1.0, None);
            let start = slot_frame(&actor, 0);
            advance_actor_pose_standalone(&mut actor, 4.0, None);
            slot_frame(&actor, 0) - start
        };
        for pose in [PoseState::Idle, PoseState::Walk] {
            let rider = advance(pose, 1.0);
            assert!(rider > 0.0);
            assert!((advance(pose, 0.5) - rider * 0.5).abs() < 1e-4);
            assert_eq!(advance(pose, 0.0), 0.0);
        }
    }

    #[test]
    fn locomotion_clip_loops_continuously_across_updates() {
        let Some(loaded) = load_hume_m() else { return };
        let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
        let inputs = inputs_for_pose(PoseState::Walk, false);

        const UPDATES: usize = 10;
        const FRAME_STEP: f32 = 24.0;

        // First update registers the walk clip set (ffxi-actor/src/animation.rs
        // SkeletonAnimationCoordinator). Capture current_clip and every registered non-idle
        // clip's cursor; an unchanged gait does not re-select or re-register them.
        actor.inputs = inputs;
        advance_actor_pose_standalone(&mut actor, FRAME_STEP, None);
        let first_clip = actor
            .current_clip
            .expect("a locomotion clip is selected on the first update");
        assert!(
            !first_clip.0.as_str().starts_with("idl"),
            "expected a walk clip, got the idle fallback {}",
            first_clip.0.as_str()
        );

        #[derive(Clone)]
        struct Reg {
            id: DatId,
            frame: f32,
        }
        let mut regs: Vec<Reg> = actor
            .coordinator
            .animations
            .iter()
            .flatten()
            .filter_map(|slot| slot.current_animation.as_ref())
            .filter(|c| !c.animation.id.as_str().starts_with("idl"))
            .map(|c| Reg {
                id: c.animation.id,
                frame: c.current_frame,
            })
            .collect();
        assert!(
            !regs.is_empty(),
            "no locomotion clip registered after the first update"
        );

        for i in 2..=UPDATES {
            actor.inputs = inputs;
            advance_actor_pose_standalone(&mut actor, FRAME_STEP, None);

            // current_clip is written only inside the registration gate (ffxi-actor/src/animation.rs);
            // if it does not change across updates, register_animation was not called again ->
            // registered exactly once.
            assert_eq!(
                actor.current_clip,
                Some(first_clip),
                "update {i}: unchanged gait re-selected the clip"
            );

            for r in regs.iter_mut() {
                let (frame_now, len_now) = actor
                    .coordinator
                    .animations
                    .iter()
                    .flatten()
                    .filter_map(|slot| slot.current_animation.as_ref())
                    .find(|c| c.animation.id == r.id)
                    .map(|c| (c.current_frame, c.animation.length_in_frames()))
                    .unwrap_or_else(|| {
                        panic!(
                            "update {i}: clip {} vanished from the coordinator",
                            r.id.as_str()
                        )
                    });
                // The cursor advances forward by exactly one frame step (mod length); a reset to 0
                // on an unchanged gait would break this. Both representatives of the residue are
                // accepted: SkeletonAnimationContext::apply_loop_bounds (ffxi-actor/src/animation.rs)
                // wraps with `> length`, so a cursor landing exactly on length holds there for one
                // step instead of reading 0 (the two sample identically at loop closure).
                let expected = (r.frame + FRAME_STEP).rem_euclid(len_now);
                assert!(
                    (frame_now - expected).abs() < 1e-3 || (frame_now - (expected + len_now)).abs() < 1e-3,
                    "update {i}: clip {} cursor reset mid-run: {} -> {} (expected ~{expected} mod {len_now})",
                    r.id.as_str(),
                    r.frame,
                    frame_now
                );
                r.frame = frame_now;
            }
        }
    }
    #[test]
    fn bee_secondary_idle_and_battle_tracks_reach_the_published_pose() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = load_npc(&root, 1572).expect("load bee candidate model");
        for (engaged, secondary_id) in [(false, "idl1"), (true, "btl1")] {
            let secondary = loaded
                .animations
                .iter()
                .find(|clip| clip.id.as_str() == secondary_id)
                .expect("secondary bee track");
            let primary_id = if engaged { "btl0" } else { "idl0" };
            let primary = loaded
                .animations
                .iter()
                .find(|clip| clip.id.as_str() == primary_id)
                .expect("primary bee track");
            let overlap: Vec<_> = secondary
                .key_frame_sets
                .keys()
                .filter(|&&joint| {
                    ffxi_actor::channel_sampling::initially_admits(secondary, joint, 1)
                        && ffxi_actor::channel_sampling::initially_admits(primary, joint, 0)
                })
                .copied()
                .collect();
            assert!(!overlap.is_empty());
            let mut actor = make_render_actor(&loaded, 0, Vec::new(), 1, 0.0, 1.0);
            actor.inputs = inputs_for_pose(PoseState::Idle, engaged);
            advance_actor_pose_standalone(&mut actor, 0.0, None);
            let first_pose = actor.world_pose().to_vec();
            let mut changed = false;
            for _ in 0..8 {
                advance_actor_pose_standalone(&mut actor, 0.25, None);
                for &joint in &overlap {
                    let (owner, actual) = actor
                        .coordinator
                        .sample_joint_by_slot(joint as usize)
                        .unwrap();
                    assert_eq!(
                        owner, 1,
                        "{secondary_id} joint {joint} was masked by the body"
                    );
                    let expected = secondary
                        .get_joint_transform(joint, slot_frame(&actor, 1))
                        .unwrap();
                    assert!(actual
                        .rotation
                        .iter()
                        .zip(expected.rotation)
                        .all(|(a, b)| (a - b).abs() < 1e-5));
                    assert!(actual
                        .translation
                        .iter()
                        .zip(expected.translation)
                        .all(|(a, b)| (a - b).abs() < 1e-5));
                    changed |= !actor.world_pose()[joint as usize]
                        .abs_diff_eq(first_pose[joint as usize], 1e-5);
                }
                for &joint in primary.key_frame_sets.keys().filter(|&&joint| {
                    !ffxi_actor::channel_sampling::initially_admits(secondary, joint, 1)
                }) {
                    assert_eq!(
                        actor
                            .coordinator
                            .sample_joint_by_slot(joint as usize)
                            .unwrap()
                            .0,
                        0
                    );
                }
                assert!(actor.world_pose().iter().all(|matrix| matrix.is_finite()));
            }
            assert!(
                changed,
                "{secondary_id} never changed the published wing pose"
            );
        }
    }
}

#[cfg(test)]
mod actor_bounds_tests {
    use super::*;
    use ffxi_dat::skel_mesh::{RenderProperties, SkinVertex};

    // ffxi_zone_material::AMBIENT_FLOOR is tuned once for terrain and actors together, which
    // only works while both decode their vertex colour at the same scale.
    #[test]
    fn actor_and_zone_vertex_colour_decode_at_the_same_scale() {
        assert_eq!(
            ACTOR_VERTEX_COLOR_DIVISOR,
            ffxi_dat::mmb::VERTEX_COLOR_DIVISOR
        );
    }

    fn synth_vertex(q0: Vec3, q1: Vec3, w: f32, j0: u16, j1: u16) -> SkinVertex {
        SkinVertex {
            p0: (q0 * w).to_array(),
            p1: (q1 * (1.0 - w)).to_array(),
            n0: [0.0; 3],
            n1: [0.0; 3],
            u: 0.0,
            v: 0.0,
            joint0_weight: w,
            joint1_weight: 1.0 - w,
            joint_index0: j0,
            joint_index1: j1,
            color: [255; 4],
        }
    }

    fn synth_buffer(samples: &[(Vec3, Vec3, f32, u16, u16)]) -> MeshBuffer {
        MeshBuffer {
            mesh_type: MeshType::Mesh,
            texture_name: String::new(),
            render_properties: RenderProperties::default(),
            has_vertex_color: false,
            vertices: samples
                .iter()
                .map(|&(q0, q1, w, j0, j1)| synth_vertex(q0, q1, w, j0, j1))
                .collect(),
            cloth: None,
        }
    }

    const SAMPLES: [(Vec3, Vec3, f32, u16, u16); 4] = [
        (
            Vec3::new(0.1, 0.5, -0.2),
            Vec3::new(0.3, -0.1, 0.4),
            0.75,
            0,
            1,
        ),
        (
            Vec3::new(-0.4, 0.2, 0.6),
            Vec3::new(0.0, 0.9, -0.3),
            0.5,
            1,
            2,
        ),
        (Vec3::new(0.2, -0.6, 0.1), Vec3::ZERO, 1.0, 2, 0),
        (
            Vec3::new(0.05, 0.0, 0.35),
            Vec3::new(-0.25, 0.15, 0.0),
            0.25,
            0,
            2,
        ),
    ];

    #[test]
    fn built_meshes_have_no_builtin_position_attribute() {
        let mesh = build_mesh(&synth_buffer(&SAMPLES), 3);
        assert!(
            mesh.attribute(Mesh::ATTRIBUTE_POSITION).is_none(),
            "actor meshes must not gain ATTRIBUTE_POSITION: calculate_bounds would \
             start writing bind-space Aabbs and silently flip the culling semantics \
             the manual joint-bounds path owns"
        );
        assert!(mesh.attribute(ATTR_POSITION0).is_some());
    }

    #[test]
    fn skinned_positions_lie_inside_joint_bound_union() {
        let bounds = skel_joint_bounds(&synth_buffer(&SAMPLES), 3);

        let mut joints = FfxiJointMatrices::default();
        joints.matrices[0] = Mat4::from_scale_rotation_translation(
            Vec3::splat(1.2),
            Quat::from_rotation_y(0.7),
            Vec3::new(0.3, 1.1, -0.2),
        );
        joints.matrices[1] =
            Mat4::from_rotation_translation(Quat::from_rotation_x(-0.4), Vec3::new(-0.5, 0.8, 0.6));
        joints.matrices[2] =
            Mat4::from_rotation_translation(Quat::from_rotation_z(1.9), Vec3::new(0.0, 0.4, 1.3));

        let aabb = entity_aabb_from_joints(&joints, &bounds).expect("bounds from skinned verts");
        let lo = Vec3::from(aabb.min());
        let hi = Vec3::from(aabb.max());
        for &(q0, q1, w, j0, j1) in &SAMPLES {
            let m0 = joints.matrices[j0 as usize];
            let m1 = joints.matrices[j1 as usize];
            let p = (m0 * (q0 * w).extend(w) + m1 * (q1 * (1.0 - w)).extend(1.0 - w)).truncate();
            assert!(
                p.cmpge(lo).all() && p.cmple(hi).all(),
                "skinned position {p} escapes the joint-bound union [{lo}, {hi}]"
            );
        }
    }

    #[test]
    fn actor_children_spawn_with_manual_aabbs() {
        let mut world = World::new();
        let mut meshes = Assets::<Mesh>::default();
        let mut materials = Assets::<FfxiSkinnedMaterial>::default();
        let mut cache = FfxiSkinnedMaterialCache::default();
        let mut registry = FfxiSkinRegistry::default();

        let buffer = synth_buffer(&SAMPLES);
        let parts = PreparedParts {
            texture_names: Vec::new(),
            evev_texture: None,
            skel_built: vec![BuiltGroup {
                mesh: build_mesh(&buffer, 3),
                texture_name: String::new(),
                tint: Vec4::ONE,
                texture_alpha_test: true,
                reflection: BlockReflection::default(),
                light_multiplier: 1.0,
                joint_aabbs: skel_joint_bounds(&buffer, 3),
                model_slot: None,
                cloth: None,
            }],
            bind_joints: FfxiJointMatrices::default(),
            bounds: None,
        };
        let mesh_handles = add_part_meshes(&parts, &mut meshes);
        let skin_slot = registry.alloc_skin();

        let mut state: bevy::ecs::system::SystemState<Commands> =
            bevy::ecs::system::SystemState::new(&mut world);
        let mut commands = state.get_mut(&mut world).expect("commands param");
        let root = commands.spawn_empty().id();
        build_actor_children(
            &mut commands,
            &mesh_handles,
            &[],
            &mut materials,
            &mut cache,
            &mut registry,
            &parts,
            root,
            skin_slot,
        );
        state.apply(&mut world);

        let mut q = world.query_filtered::<(
            Option<&Aabb>,
            Option<&ActorMeshJointBounds>,
            Has<bevy::camera::visibility::NoCpuCulling>,
        ), With<FfxiActorMeshChild>>();
        let children: Vec<_> = q.iter(&world).collect();
        assert!(!children.is_empty(), "spawn must produce submesh children");
        for (aabb, bounds, no_cpu_culling) in children {
            assert!(
                !no_cpu_culling,
                "actor view suppression requires per-camera CPU mesh admission"
            );
            assert!(
                aabb.is_some(),
                "actor submesh children must carry an Aabb or every submesh is drawn \
                 in the main pass, prepass, and each shadow cascade regardless of frustum"
            );
            assert!(
                bounds.is_some(),
                "actor submesh children must carry ActorMeshJointBounds so \
                 update_actor_mesh_aabbs keeps the Aabb tracking the pose"
            );
        }
    }
}

#[cfg(test)]
mod motion_dat_tests {
    use super::*;
    use ffxi_dat::resource_dir::ResourceDir;

    fn clip_joints(root: &DatRoot, file_id: u32, prefix: &str) -> Option<Vec<u32>> {
        let bytes = read_dat(root, file_id)?;
        ResourceDir::from_bytes(bytes)
            .collect_animations()
            .iter()
            .find(|a| a.id.as_str().starts_with(prefix))
            .map(|a| {
                let mut j: Vec<u32> = a.key_frame_sets.keys().copied().collect();
                j.sort_unstable();
                j
            })
    }

    // Retail-byte guard (skips without an install). The three motion DATs around
    // the race base drive disjoint joint ranges, so dropping the waist set leaves
    // its joints in bind pose rather than degrading gracefully.
    #[test]
    fn real_dat_waist_motion_covers_joints_no_other_set_touches() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root());
        let Some(base) = skeleton_file_id_for_race(dll.as_deref(), 1) else {
            return;
        };
        let Some(upper) = clip_joints(&root, base + UPPER_BODY_MOTION_OFFSET, "wlk") else {
            return;
        };
        let waist = clip_joints(
            &root,
            base + u32::from(WAIST_TYPE_MIN) + WAIST_MOTION_OFFSET,
            "wlk",
        )
        .expect("waist motion DAT ships a walk clip");

        assert!(!waist.is_empty(), "waist clip drives no joints");
        assert!(
            waist.iter().all(|j| !upper.contains(j)),
            "waist joints {waist:?} overlap upper-body joints {upper:?}"
        );
    }

    // The two waist variants are different sets, not duplicates -- which is why
    // the selector has to come from the body armour's CIB instead of a fixed +3.
    #[test]
    fn real_dat_waist_variants_differ_for_some_race() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let dll = main_dll_for_root(root.root());
        let differs = (1u8..=8).any(|race| {
            let Some(base) = skeleton_file_id_for_race(dll.as_deref(), race) else {
                return false;
            };
            let count = |off: u32| {
                read_dat(&root, base + off)
                    .map(|b| ResourceDir::from_bytes(b).collect_animations().len())
                    .unwrap_or(0)
            };
            let a = count(WAIST_MOTION_OFFSET + 1);
            let b = count(WAIST_MOTION_OFFSET + 2);
            a > 0 && b > 0 && a != b
        });
        assert!(
            differs,
            "no race distinguishes the two waist variants -- selector may be moot"
        );
    }
}

#[cfg(test)]
mod clip_warn_tests {
    use super::*;

    /// The dedupe key is (world_id, clip, reason): one CLIP_WARN line per entity per requested
    /// clip per diagnostic. Unique ids keep this test independent of any other test in the
    /// process sharing the global seen-set.
    #[test]
    fn clip_warn_prints_once_per_pair() {
        let id_a = 0xC0DE_0001;
        let id_b = 0xC0DE_0002;
        let wlk = DatId::from_str("wlk?");

        assert!(clip_warn_once(
            id_a,
            "dedupe-a",
            "ROM/4/999.DAT",
            &wlk,
            "not_found"
        ));
        assert!(
            !clip_warn_once(id_a, "dedupe-a", "ROM/4/999.DAT", &wlk, "not_found"),
            "second sighting of the same pair stays quiet"
        );
        assert!(
            clip_warn_once(id_a, "dedupe-a", "ROM/4/999.DAT", &wlk, "seq_load_error"),
            "a different reason on the same pair gets its own line"
        );
        assert!(
            clip_warn_once(id_b, "dedupe-b", "ROM/4/999.DAT", &wlk, "not_found"),
            "a different entity id gets its own line"
        );
    }
}

#[cfg(test)]
mod skin_slab_tests {
    use super::*;

    fn stub_skeleton(joints: usize) -> Skeleton {
        Skeleton {
            id: DatId::from_str("0000"),
            joints: (0..joints)
                .map(|i| ffxi_dat::skel::Joint {
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    translation: [i as f32, 0.0, 0.0],
                    parent: i.checked_sub(1),
                })
                .collect(),
            references: Vec::new(),
            bounding_boxes: Vec::new(),
            look_at_limits: Vec::new(),
        }
    }

    /// The serial pose copy is the only thing that gets a pose onto the GPU; a wrong setter
    /// here freezes every character on its bind pose.
    #[test]
    fn live_tick_writes_pose_through_the_dirty_setter() {
        let joints = 5;
        let pose: Vec<Mat4> = (0..joints)
            .map(|i| Mat4::from_translation(Vec3::splat(i as f32 + 1.0)))
            .collect();

        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<FfxiSkinRegistry>()
            .add_systems(Update, tick_ffxi_render_actors);

        let slot = app
            .world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_skin();
        let mut actor = render_actor_for_test(stub_skeleton(joints), pose);
        actor.skin_slot = slot;
        app.world_mut().spawn(actor);

        app.update();

        let world_pose = app
            .world_mut()
            .query::<&FfxiRenderActor>()
            .single(app.world())
            .expect("one actor")
            .world_pose
            .clone();
        assert_eq!(world_pose.len(), joints);
        let reg = app.world().resource::<FfxiSkinRegistry>();
        assert_eq!(&reg.skin(slot).joints.matrices[..joints], &world_pose[..]);
    }
}

#[cfg(test)]
mod look_key_tests {
    use super::*;

    fn pc_key(mounted: bool, body: u32) -> ActorPrepKey {
        ActorPrepKey::Pc {
            race: 1,
            graph_size: 1,
            npc_motion: false,
            mounted,
            equipment: vec![body],
            body: Some(body),
            main_weapon: None,
            sub_weapon: None,
            sub_model: None,
            ranged_model: None,
            ranged_weapon: None,
            scale_percent: None,
            mipmaps: true,
            anisotropy: 1,
        }
    }

    #[test]
    fn only_a_seat_change_of_one_pc_appearance_counts_as_seat_only() {
        assert!(pc_key(true, 8).differs_only_in_seat(&pc_key(false, 8)));
        assert!(pc_key(false, 8).differs_only_in_seat(&pc_key(true, 8)));
        assert!(!pc_key(true, 8).differs_only_in_seat(&pc_key(true, 8)));
        assert!(!pc_key(true, 9).differs_only_in_seat(&pc_key(false, 8)));
        let mut armed = pc_key(false, 8);
        if let ActorPrepKey::Pc {
            equipment,
            main_weapon,
            ..
        } = &mut armed
        {
            equipment.push(77);
            *main_weapon = Some(77);
        }
        assert!(pc_key(true, 8).differs_only_in_seat(&armed));
        assert!(armed.differs_only_in_seat(&pc_key(true, 8)));
        let mut armed = pc_key(false, 8);
        if let ActorPrepKey::Pc {
            equipment,
            main_weapon,
            ..
        } = &mut armed
        {
            equipment.push(77);
            *main_weapon = Some(77);
        }
        assert!(pc_key(true, 8).differs_only_in_seat(&armed));
        assert!(armed.differs_only_in_seat(&pc_key(true, 8)));
        let mount = ActorPrepKey::Mount {
            race: 1,
            models: RIDDEN_CHOCOBO_MODELS,
            mipmaps: true,
            anisotropy: 1,
        };
        assert!(!mount.differs_only_in_seat(&pc_key(false, 8)));
    }

    #[test]
    fn a_rider_waits_for_the_seat_of_a_mount_that_is_no_chocobo() {
        assert!(!takes_mount_clip(true, Some(false), false));
        assert!(takes_mount_clip(true, Some(false), true));
        assert!(takes_mount_clip(true, Some(true), false));
        assert!(takes_mount_clip(true, None, false));
        assert!(!takes_mount_clip(false, Some(false), true));
    }

    #[test]
    fn a_mount_takes_its_own_clip_while_its_rider_waits_for_the_seat() {
        const RIDER: u32 = 7;
        let mount = crate::scene::mount_actor_id(RIDER);
        for chocobo in [false, true] {
            let by_id = HashMap::from([(
                mount,
                SnapshotActorState {
                    mount_is_chocobo: chocobo,
                    ..SnapshotActorState::fishing_rod(None)
                },
            )]);
            let takes = |id| takes_mount_clip(true, ridden_mount_is_chocobo(&by_id, id), false);
            assert!(takes(mount), "the mount is posed, chocobo {chocobo}");
            assert_eq!(takes(RIDER), chocobo);
        }
    }

    #[test]
    fn chocobo_races_and_mounted_riders_idle_on_the_chocobo_clip() {
        let idle = |mounted, chocobo_race| {
            let inputs = ActorAnimInputs {
                mount_or_chocobo: idles_on_chocobo_clip(mounted, chocobo_race),
                ..Default::default()
            };
            actor_state::idle_animation_id(&inputs)[0].as_str()
        };
        assert_eq!(idle(false, Some(32)), "chi?");
        assert_eq!(idle(false, Some(33)), "chi?");
        assert_eq!(idle(true, None), "chi?");
        assert_eq!(idle(false, None), "idl?");
    }

    #[test]
    fn chocobo_part_models_are_part_of_the_cache_key() {
        let quality = kuluu_render_gfx::zone_texture::TextureQuality {
            mipmaps: true,
            anisotropy: 1,
        };
        let key = |models| prep_key(&ActorSubject::Mount { race: 32, models }, quality);
        assert!(key(RIDDEN_CHOCOBO_MODELS) != key([0, 1, 0, 0, 0]));
        assert!(key([0, 1, 0, 0, 0]) == key([0, 1, 0, 0, 0]));
    }
}

#[cfg(test)]
mod actor_dat_root_tests {
    use super::*;

    #[test]
    fn some_wired_root_is_reused_verbatim() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no retail DAT root");
            return;
        };
        let root = Arc::new(root);
        let resolved =
            resolve_actor_root(Some(root.clone())).expect("a wired root always resolves");
        assert!(
            Arc::ptr_eq(&root, &resolved),
            "a wired root must be reused, not reopened into a new DatRoot"
        );
    }

    /// Bounded so a stuck task fails the test instead of hanging it; the load is one
    /// race-config DAT read plus a handful of marker scans, so this is orders of magnitude of
    /// slack over a real load.
    const KICK_LOAD_TASK_POLLS: usize = 600;
    const KICK_LOAD_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(5);

    #[test]
    fn kick_load_actor_tasks_reuses_the_wired_root() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no retail DAT root");
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let root = Arc::new(root);
        let entity_id = 1u32;

        let mut app = App::new();
        app.add_message::<LoadActorRequest>()
            .init_resource::<crate::scene::TrackedEntities>()
            .init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>()
            .init_resource::<ActorLoadInFlight>()
            .insert_resource(ActorDatRoot(Some(root.clone())))
            .add_systems(Update, kick_load_actor_tasks);

        let wire_entity = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(entity_id, wire_entity);
        app.world_mut().write_message(LoadActorRequest {
            entity_id,
            subject: ActorSubject::Pc {
                race: 1,
                graph_size: 1,
                npc_motion: false,
                mounted: false,
                equipment: Vec::new(),
                body: None,
                main_weapon: None,
                sub_weapon: None,
                sub_model: None,
                ranged_model: None,
                ranged_weapon: None,
                scale_percent: None,
            },
        });
        app.update();

        for _ in 0..KICK_LOAD_TASK_POLLS {
            let done = {
                let mut in_flight = app.world_mut().resource_mut::<ActorLoadInFlight>();
                let Some(task) = in_flight.tasks.get_mut(&entity_id) else {
                    panic!("kick_load_actor_tasks did not register an in-flight task");
                };
                future::block_on(future::poll_once(task))
            };
            if let Some(result) = done {
                result.expect("load through the wired root must succeed");
                return;
            }
            std::thread::sleep(KICK_LOAD_POLL_INTERVAL);
        }
        panic!("kick_load_actor_tasks task never completed");
    }
}

#[cfg(test)]
#[path = "ffxi_actor_render/prepared_motion_tests.rs"]
mod prepared_motion_tests;

#[cfg(test)]
#[path = "ffxi_actor_render/motion_producer_tests.rs"]
mod motion_producer_tests;

#[cfg(test)]
#[path = "ffxi_actor_render/baseline_motion_tests.rs"]
mod baseline_motion_tests;

#[cfg(any(test, feature = "test-support"))]
#[path = "ffxi_actor_render/test_support.rs"]
pub mod test_support;
#[cfg(any(test, feature = "test-support"))]
pub use test_support::{
    advance_actor_pose_standalone_locked, hold_action_pose_for_test,
    motionless_render_actor_for_test, render_actor_for_test, render_actor_with_routines_for_test,
    render_actor_with_skeleton_clips, set_weapon_effects_for_test, settle_baseline_idle_for_test,
};

#[cfg(test)]
#[path = "ffxi_actor_render/pose_graph_tests.rs"]
mod pose_graph_tests;

#[cfg(test)]
#[path = "ffxi_actor_render/event_motion_tests.rs"]
mod event_motion_tests;

#[cfg(test)]
#[path = "ffxi_actor_render/cast_pose_tests.rs"]
mod cast_pose_tests;

#[path = "ffxi_actor_render/motion_playback.rs"]
mod motion_playback;
#[path = "ffxi_actor_render/stage_motion.rs"]
mod stage_motion;
use stage_motion::{
    first_motion_stage, linked_motion_stage, rest_window, settle_motion_stage, StageMotion,
};
#[path = "ffxi_actor_render/motion_selection.rs"]
mod motion_selection;
use motion_selection::{select_motion, step_weapon_holds, ClipSets, MotionSelection};
#[path = "ffxi_actor_render/base_replay.rs"]
mod base_replay;
#[path = "ffxi_actor_render/baseline_motion.rs"]
mod baseline_motion;
use baseline_motion::request_baseline_motion;
#[cfg(not(target_arch = "wasm32"))]
pub use baseline_motion::{ReactionHit, ReactionMotion};
#[path = "ffxi_actor_render/eye_blink.rs"]
mod eye_blink;
#[path = "ffxi_actor_render/mouth_talk.rs"]
mod mouth_talk;
use eye_blink::{advance_blink, BlinkTimer};
#[path = "ffxi_actor_render/idle_pick.rs"]
mod idle_pick;
use idle_pick::IdlePick;
#[cfg(test)]
#[path = "ffxi_actor_render/idle_pick_tests.rs"]
mod idle_pick_tests;
pub use mouth_talk::feed_event_mouth;
use mouth_talk::{advance_mouth, MouthTalk};
#[path = "ffxi_actor_render/equipment_idle.rs"]
pub mod equipment_idle;
#[path = "ffxi_actor_render/native_layers.rs"]
mod native_layers;
#[path = "ffxi_actor_render/pop_routine.rs"]
mod pop_routine;
mod special_spawn;
pub use motion_playback::{MotionLayerSample, MotionPlaybackSample, MotionStageSample};
use native_layers::{
    live_retarget_rate, register_idle_layers, register_presentation_locomotion,
    register_selected_layers, trace_stale_layers, NativeLayers,
};

#[cfg(test)]
mod role_admission_tests;

#[cfg(test)]
#[path = "ffxi_actor_render/waiting_routine_tests.rs"]
mod waiting_routine_tests;

#[cfg(test)]
#[path = "ffxi_actor_render/fixed_light_tests.rs"]
mod fixed_light_tests;

#[cfg(test)]
#[path = "ffxi_actor_render/near_camera_range_tests.rs"]
mod near_camera_range_tests;

#[cfg(test)]
mod entity_death_tests {
    use super::{corpse_reads_dead, entity_reads_dead};
    use ffxi_proto::decode::animation;
    use kuluu_snapshot::{Entity, EntityKind};

    fn entity(kind: EntityKind, hp_pct: Option<u8>, animation: u8) -> Entity {
        Entity {
            kind,
            hp_pct,
            animation,
            id: 1,
            act_index: 1,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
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
    fn a_remote_entity_at_zero_hp_reads_dead() {
        assert!(entity_reads_dead(
            &entity(EntityKind::Pc, Some(0), 0),
            false
        ));
        assert!(!entity_reads_dead(
            &entity(EntityKind::Pc, Some(40), 0),
            false
        ));
        assert!(!entity_reads_dead(&entity(EntityKind::Pc, None, 0), false));
    }

    #[test]
    fn a_revived_player_reads_dead_until_the_status_byte_drops() {
        let raised = entity(EntityKind::Pc, Some(9), animation::DEATH);
        assert!(entity_reads_dead(&raised, false));
        let standing = entity(EntityKind::Pc, Some(9), animation::NONE);
        assert!(!entity_reads_dead(&standing, false));
        let second_defeat = entity(EntityKind::Pc, Some(0), animation::DEATH);
        assert!(entity_reads_dead(&second_defeat, false));
    }

    #[test]
    fn a_corpse_with_hp_again_holds_while_the_status_byte_is_death() {
        let healed = entity(EntityKind::Mob, Some(100), animation::DEATH);
        assert!(corpse_reads_dead(&healed, false, true));
        assert!(!corpse_reads_dead(&healed, false, false));
        assert!(!corpse_reads_dead(&healed, true, true));
        let standing = entity(EntityKind::Mob, Some(100), animation::NONE);
        assert!(!corpse_reads_dead(&standing, false, true));
    }

    #[test]
    fn a_monster_is_dead_only_at_zero_hp() {
        let dying = entity(EntityKind::Mob, Some(5), animation::DEATH);
        assert!(!entity_reads_dead(&dying, false));
    }

    #[test]
    fn an_idle_npc_at_zero_hp_stands() {
        let standing = entity(EntityKind::Npc, Some(0), animation::NONE);
        assert!(!entity_reads_dead(&standing, false));
        assert!(!standing.is_dead());
        let fallen = entity(EntityKind::Npc, Some(0), animation::DEATH);
        assert!(entity_reads_dead(&fallen, false));
    }

    #[test]
    fn a_monster_or_pet_that_dies_reads_dead_once_its_hp_is_zero() {
        for kind in [EntityKind::Mob, EntityKind::Pet] {
            let alive = entity(kind, Some(40), animation::ATTACK);
            assert!(!entity_reads_dead(&alive, false));
            let dead = entity(kind, Some(0), animation::DEATH);
            assert!(entity_reads_dead(&dead, false));
        }
    }

    #[test]
    fn a_monster_first_seen_dead_reads_dead() {
        for byte in [animation::NONE, animation::DEFEATED, animation::DEATH] {
            let corpse = entity(EntityKind::Mob, Some(0), byte);
            assert!(entity_reads_dead(&corpse, false), "{byte}");
        }
    }

    #[test]
    fn the_self_entity_login_hp_never_reads_dead() {
        assert!(!entity_reads_dead(
            &entity(EntityKind::Pc, Some(0), animation::DEATH),
            true
        ));
    }
}

#[cfg(test)]
#[path = "ffxi_actor_render/dual_wield_tests.rs"]
mod dual_wield_tests;

#[cfg(test)]
#[path = "ffxi_actor_render/look_change_gap_tests.rs"]
mod look_change_gap_tests;

#[cfg(test)]
#[path = "ffxi_actor_render/engage_turn_tests.rs"]
mod engage_turn_tests;

#[cfg(test)]
#[path = "ffxi_actor_render/clip_handover_tests.rs"]
mod clip_handover_tests;

#[cfg(test)]
mod arrival_routine_lookup_tests {
    use super::*;
    use ffxi_actor::actor_state::SPECIAL_SPAWN_ROUTINE;

    fn named(name: [u8; 4]) -> Scheduler {
        Scheduler {
            name,
            stages: Vec::new(),
        }
    }

    #[test]
    fn only_the_arrival_routine_falls_back_to_the_global_dat() {
        let global = [named(SPECIAL_SPAWN_ROUTINE), named(*b"init")];
        let bare = HashMap::new();
        let found = |routine: &[u8; 4]| {
            model_routine_lookup(&bare, routine, Some(&global))
                .get(routine)
                .is_some()
        };

        assert!(found(&SPECIAL_SPAWN_ROUTINE));
        assert!(!found(b"init"));
    }

    #[test]
    fn a_models_own_arrival_routine_wins_over_the_global_one() {
        let global = [named(SPECIAL_SPAWN_ROUTINE)];
        let own = HashMap::from([(
            DatId::from_name(&SPECIAL_SPAWN_ROUTINE),
            named(SPECIAL_SPAWN_ROUTINE),
        )]);

        let lookup = model_routine_lookup(&own, &SPECIAL_SPAWN_ROUTINE, Some(&global));
        let got = lookup.get(&SPECIAL_SPAWN_ROUTINE).expect("the routine");

        assert!(std::ptr::eq(
            got,
            &own[&DatId::from_name(&SPECIAL_SPAWN_ROUTINE)]
        ));
    }
}
