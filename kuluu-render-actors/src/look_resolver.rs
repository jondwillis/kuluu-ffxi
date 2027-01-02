//! The `research/` and XIM citations in this file record history, not authority.
//! `docs/reference-citation-actors-camera-contracts.json` maps the audited ones to evidence or an open question.

use bevy::log::warn_once;
use bevy::prelude::*;
use ffxi_dat::main_dll::MainDll;
use kuluu_snapshot::EntityLook;

use crate::held_look_change::{HeldLookAbsent, HeldLookBuild, HeldLooks};
use crate::routine_colour::RoutineActorColour;
use crate::routine_timeline::{ActionTarget, ActiveScheduler, ActiveSchedulers};
use crate::scene::TrackedEntities;
use kuluu_render_core::components::{
    BodylessLook, EntityModel, LookComp, ReplacedLook, WorldEntity,
};
use kuluu_render_core::dat_root::{main_dll_from_env, ActionMainDll};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_gfx::action_assets::ActionAssets;

const EQUIP_SLOT_ORDER_LEN: usize = 8;

// Slot numbering retail switches on when collecting per-slot CIB bytes
// (research/XIClient/src/XIClient/source/World/Actor/SkeletalMeshActor.cpp SkeletalMeshActor::SetEquipModel:
// 2 = body, 5 = feet, 6 = main, 7 = sub, 8 = ranged), matching the order of
// `slot_models` below. Slot 0 is the face row of the same table.
const EQUIP_SLOT_FACE: u8 = 0;
const EQUIP_SLOT_BODY: u8 = 2;
const EQUIP_SLOT_MAIN: u8 = 6;
const EQUIP_SLOT_SUB: u8 = 7;
const EQUIP_SLOT_RANGED: u8 = 8;
/// Slots omitted from a mounted rider's model. The reference keeps the main
/// weapon sheathed at the hip; the sub and ranged slots are not yet observed.
const MOUNTED_OMITTED_SLOTS: [u8; 2] = [EQUIP_SLOT_SUB, EQUIP_SLOT_RANGED];

/// The playable look races, HumeM=1..Galka=8: the equipment table rows the look
/// race byte indexes directly (the non-playable configs map to other rows, see
/// `MainDll::equipment_model_index`).
pub const PC_LOOK_RACES: std::ops::RangeInclusive<u8> = 1..=8;

/// The child look races. Bastok Mines NPCs Roh Latteh (29) and Valeri (31) carry
/// them with equipped looks.
const CHILD_LOOK_RACES: std::ops::RangeInclusive<u8> = 29..=31;
/// Look race minus this is the equipment table row for the child races. In the
/// 30261006_0 FFXiMain.dll, rows 9..=11 hold 64-entry slot bands whose files
/// adjoin the config files that races 30, 31 and 29 name (29912, 30304, 30696).
const CHILD_EQUIPMENT_ROW_OFFSET: u8 = 20;

/// The race an equipped look draws as. The reference draws a look with race byte 0 (Lower Jeuno Yatniel,
/// docs/world-render-lower-jeuno-actor-draw-set-20261205-p66.json) and its race-indexed tables open with the
/// Hume male entry twice (docs/fishing-rod-observations.json), so race 0 draws as race 1.
pub fn drawn_look_race(race: u8) -> u8 {
    if race == 0 {
        1
    } else {
        race
    }
}

/// The equipment table row for a look race that carries an equipped look.
fn equipment_table_row(race: u8) -> Option<u8> {
    if PC_LOOK_RACES.contains(&race) {
        Some(race)
    } else if CHILD_LOOK_RACES.contains(&race) {
        Some(race - CHILD_EQUIPMENT_ROW_OFFSET)
    } else {
        None
    }
}

const EQUIP_SLOT_ID_SHIFT: u32 = 12;
const EQUIP_SLOT_ID_SLOT_MASK: u16 = 0xF;
pub const EQUIP_SLOT_ID_MODEL_MASK: u16 = 0x0FFF;

// FFXiMain.dll horizonxi-2023 RVA 0xC417D / retail-2026-09 RVA 0xC520D (identical
// bytes; pointed at by research/xi-tools/docs/ffximain/ffximain.md "Monster
// Model ID → File ID Formula"): four ranges split at 1500 / 3000 / 3500, the top
// one computed as `(m - 3500) + 101739`.
const NPC_DAT_ID_BASES: [(u32, u32); 4] = [
    (1500, 1300),
    (3000, 50295),
    (3500, 96907),
    (u32::MAX, 98239),
];

pub fn npc_dat_id(modelid: u16) -> u32 {
    let m = modelid as u32;
    let base = NPC_DAT_ID_BASES
        .iter()
        .find_map(|&(limit, base)| (m < limit).then_some(base))
        .unwrap_or(NPC_DAT_ID_BASES[NPC_DAT_ID_BASES.len() - 1].1);
    m + base
}

/// The file a single-model look loads. A standard look has no empty model: model 0 loads the first
/// NPC file, and the reference draws that body with the entity's name. Status and flag gates hide
/// such an entity as they hide any other. The two appearance forms build nothing for model 0
/// (docs/standard-look-model-0-reference-implement-084c-w690-20261226.json).
pub(crate) fn resolve_npc_appearance(
    look: EntityLook,
    graph_size: u8,
    scale_percent: Option<u16>,
) -> Option<(u16, crate::ffxi_actor_render::ActorSubject)> {
    use crate::ffxi_actor_render::ActorSubject;
    let (modelid, initialized) = match look {
        EntityLook::Appearance { modelid: 0 }
        | EntityLook::InitializedAppearance { modelid: 0 } => return None,
        EntityLook::Standard { modelid } | EntityLook::Appearance { modelid } => (modelid, false),
        EntityLook::InitializedAppearance { modelid } => (modelid, true),
        _ => return None,
    };
    let file_id = npc_dat_id(modelid);
    let subject = if initialized {
        ActorSubject::InitializedNpc {
            appearance_file_id: file_id,
            graph_size,
            scale_percent,
        }
    } else {
        // The separate appearance form retains its existing self-contained loader until its composition is qualified.
        ActorSubject::Npc {
            file_id,
            graph_size,
            scale_percent,
        }
    };
    Some((modelid, subject))
}

/// Model DAT for one retail equipment slot (1 head .. 8 ranged) of a playable
/// or child race, from the FFXiMain.dll equipment lookup table
/// (`MainDll::equipment_model_index`; the look race byte is the table row for
/// the playable races). A model id past the slot's bands renders the slot's
/// model 0 instead of dropping the part: retail's "wrong GRP number" clamp
/// (research/XIClient/src/XIClient/source/World/Actor/SkeletalMeshActor.cpp
/// SkeletalMeshActor::SetEquipModel). A race with no equipment row is `None`.
pub fn equipment_dat_id(dll: &MainDll, slot_index: u8, model_id: u16, race: u8) -> Option<u32> {
    if slot_index == EQUIP_SLOT_FACE || slot_index > EQUIP_SLOT_RANGED {
        return None;
    }
    let row = equipment_table_row(race)?;
    let model_id = model_id & EQUIP_SLOT_ID_MODEL_MASK;
    dll.equipment_model_index(row, slot_index, model_id)
        .or_else(|| dll.equipment_model_index(row, slot_index, 0))
}

// Offhand appearance classification is build-scoped.
pub fn offhand_model_id(dll: &MainDll, slot_id: u16, race: u8) -> Option<u16> {
    if !PC_LOOK_RACES.contains(&race) {
        return None;
    }
    let model = slot_id & EQUIP_SLOT_ID_MODEL_MASK;
    if dll
        .equipment_model_index(race, EQUIP_SLOT_SUB, model)
        .is_some()
    {
        Some(model)
    } else {
        dll.equipment_model_index(race, EQUIP_SLOT_SUB, 0)
            .map(|_| 0)
    }
}

/// [`equipment_dat_id`] for a wire slot id: the slot number in the high nibble
/// over a 12-bit model id (the shape s2c 0x00D / 0x051 carry per slot, the wire
/// half of vendor/server/src/map/packets/s2c/0x051_grap_list.cpp). A bare model
/// id with no slot nibble is slot 0 and resolves to nothing, which is how an
/// empty slot reads.
pub fn equipment_slot_dat_id(dll: &MainDll, slot_id: u16, race: u8) -> Option<u32> {
    let slot = ((slot_id >> EQUIP_SLOT_ID_SHIFT) & EQUIP_SLOT_ID_SLOT_MASK) as u8;
    equipment_dat_id(dll, slot, slot_id & EQUIP_SLOT_ID_MODEL_MASK, race)
}

/// The face byte is the 0-based index into the race's Face row (slot 0 of the
/// FFXiMain.dll equipment lookup): file = base + face, no -1. LSB caps creation
/// faces at 15 ("Face 8B", vendor/server/src/login/login_helpers.cpp), the
/// stylist spans the full row; xim EquipmentModelTable.getItemModelPath indexes
/// the Face slot directly the same way.
pub fn face_dat_id(dll: &MainDll, face: u8, race: u8) -> Option<u32> {
    let row = equipment_table_row(race)?;
    let face_zero = dll.equipment_model_index(row, EQUIP_SLOT_FACE, 0)?;
    match dll.equipment_model_index(row, EQUIP_SLOT_FACE, u16::from(face)) {
        Some(file_id) => Some(file_id),
        None => {
            // Retail clamp: an id past the slot's table renders model 0, never a
            // missing part ("wrong GRP number", research/XIClient/src/XIClient/
            // source/World/Actor/SkeletalMeshActor.cpp SkeletalMeshActor::SetEquipModel),
            // so an out-of-band face byte draws face 0 rather than a decapitated
            // PC. Loud because the server named a face this install's table does
            // not know, and the wrong-face render needs explaining.
            warn!("face {face} out of band for race {race}: clamping to face 0 (retail behavior)");
            Some(face_zero)
        }
    }
}

/// [`face_dat_id`] against the install the environment names
/// (`scheduler_runtime::main_dll_from_env`), for callers that open their
/// `DatRoot` from the environment the same way (the launcher's character
/// preview, `//actordiag`). In-world dispatch reads the wired [`ActionMainDll`].
pub fn resolve_face(face: u8, race: u8) -> Option<u32> {
    face_dat_id(&*main_dll_from_env()?, face, race)
}

/// [`equipment_slot_dat_id`] against the environment's install; see [`resolve_face`].
pub fn resolve_equipment_slot(slot_id: u16, race: u8) -> Option<u32> {
    equipment_slot_dat_id(&*main_dll_from_env()?, slot_id, race)
}

/// [`equipment_dat_id`] against the environment's install; see [`resolve_face`].
pub fn resolve_equipment_model(slot_index: u8, model_id: u16, race: u8) -> Option<u32> {
    equipment_dat_id(&*main_dll_from_env()?, slot_index, model_id, race)
}

/// The PC load for an equipped look. The face and slot parts come from the install's equipment table; body and
/// weapons are also passed apart for their CIB selectors. `None` for any other look.
///
/// A chocobo race loads the chocobo race model instead. The pinned reference draws the zone 230 stable Chocobo,
/// an equipped look with race 32, as a chocobo (docs/event-visibility-retrial-w-f18-20261213.json).
pub(crate) fn equipped_subject(
    dll: &MainDll,
    entity_id: u32,
    look: EntityLook,
    mounted: bool,
    graph_size: u8,
    npc_motion: bool,
    scale_percent: Option<u16>,
) -> Option<crate::ffxi_actor_render::ActorSubject> {
    let EntityLook::Equipped {
        face,
        race,
        head,
        body,
        hands,
        legs,
        feet,
        main,
        sub,
        ranged,
    } = look
    else {
        return None;
    };
    if crate::ffxi_actor_render::is_chocobo_race(race) {
        return Some(crate::ffxi_actor_render::ActorSubject::Mount {
            race,
            models: [head, body, hands, legs, feet],
        });
    }
    let race = drawn_look_race(race);
    let mut equipment: Vec<u32> = Vec::new();
    if let Some(file_id) = face_dat_id(dll, face, race) {
        equipment.push(file_id);
    } else {
        warn!(
            "pc face unresolved (entity {}): race {} has no equipment row (face {}) -- head/hair will not render",
            entity_id, race, face
        );
    }

    let slot_models = [head, body, hands, legs, feet, main, sub, ranged];
    debug_assert_eq!(slot_models.len(), EQUIP_SLOT_ORDER_LEN);
    let mut slot_trace: [(u8, u16, Option<u32>); 8] = Default::default();
    for (i, &model_id) in slot_models.iter().enumerate() {
        let slot_index = (i + 1) as u8;
        let file_id = (!(mounted && MOUNTED_OMITTED_SLOTS.contains(&slot_index)))
            .then(|| equipment_dat_id(dll, slot_index, model_id, race))
            .flatten();
        slot_trace[i] = (slot_index, model_id, file_id);
        if let Some(file_id) = file_id {
            equipment.push(file_id);
        }
    }

    if slot_trace.iter().any(|(_, _, r)| r.is_none()) {
        info!(
            "pc equip unresolved (entity {} race {}): {:?}",
            entity_id, race, slot_trace
        );
    }

    let subject = crate::ffxi_actor_render::ActorSubject::Pc {
        race,
        graph_size,
        npc_motion,
        mounted,
        equipment,
        // Slot 2 is the body (SkeletalMeshActor.cpp SkeletalMeshActor::SetEquipModel takes
        // waist_type from that slot's CIB); `equipment` above drops
        // slot identity, so pass it separately.
        body: equipment_dat_id(dll, EQUIP_SLOT_BODY, body, race),

        // Resolved while mounted even when a model is omitted:
        // load_pc reads their CIBs for the waist/shield motion
        // selectors, which the seat pose still needs.
        main_weapon: equipment_dat_id(dll, EQUIP_SLOT_MAIN, main, race),
        sub_weapon: equipment_dat_id(dll, EQUIP_SLOT_SUB, sub, race),
        sub_model: Some(sub),
        ranged_model: Some(ranged),
        ranged_weapon: equipment_dat_id(dll, EQUIP_SLOT_RANGED, ranged, race),
        scale_percent,
    };
    Some(subject)
}

/// The monster model an equipped look names when its race byte is no race the client builds a person for.
///
/// A server that sets a monster's model id on an entity whose look kind is 1 sends the id in the
/// face and race bytes (`face | race << 8`) with every gear word zero. The reference draws that entity as the
/// monster model: synmob model 2671 reads race 10 and face 111, and the reference draws the armoured Morimar
/// figure (docs/synmob-retrial-implement-e757-w93-20261220.json). A race with an equipment row, a child
/// race, a chocobo race or race 0 stays a person. A look that carries gear stays a person.
pub fn monster_model_look(look: EntityLook) -> Option<EntityLook> {
    let EntityLook::Equipped {
        face,
        race,
        head,
        body,
        hands,
        legs,
        feet,
        main,
        sub,
        ranged,
    } = look
    else {
        return None;
    };
    let bare = [head, body, hands, legs, feet, main, sub, ranged] == [0; 8];
    let person = race == 0 || equipment_table_row(race).is_some() || is_chocobo_race_look(race);
    (bare && !person).then(|| EntityLook::Standard {
        modelid: u16::from(face) | u16::from(race) << 8,
    })
}

fn is_chocobo_race_look(race: u8) -> bool {
    crate::ffxi_actor_render::is_chocobo_race(race)
}

/// The model a standard look (wire look type 0) draws when its model has no skeleton and builds a look in `init`.
///
/// The `init` face stage writes the entity's first look word. A standard actor keeps its model id in that same
/// word and reads nothing else of the look, so the actor then draws the face value as an NPC model. The race and
/// equipment slots that `init` also sets do not change what it draws. The pinned reference shows this for model
/// 1012: its look word reads 29 after spawn, and it draws the model 29 beast with that DAT's `btl0`, `ma10` and
/// `cor0` clips, not a Hume look (docs/monster-paired-implement-0013-w20-20261212.json).
///
/// `global` holds the file-0 routines that `init` may call. `None` when the model has a skeleton, builds no look,
/// or sets face 0.
pub fn standard_init_model(
    root: &ffxi_dat::DatRoot,
    modelid: u16,
    global: &[ffxi_dat::scheduler::Scheduler],
) -> Option<u16> {
    let look = crate::ffxi_actor_render::load_npc_init_look(root, npc_dat_id(modelid), global)?;
    let face = look.slots[usize::from(EQUIP_SLOT_FACE)];
    (face != 0).then_some(face)
}

/// The body that a look draws, after the `init` of the file it names.
struct DrawnModel {
    look: EntityLook,
    npc: Option<(u16, crate::ffxi_actor_render::ActorSubject)>,
    skinned: bool,
    redirected: bool,
    scale_percent: Option<u16>,
    auto_run_starts_off: bool,
}

fn drawn_model(
    root: &ffxi_dat::DatRoot,
    look: EntityLook,
    graph_size: u8,
    event_scale_percent: Option<u16>,
    global: &[ffxi_dat::scheduler::Scheduler],
) -> DrawnModel {
    let mut look = monster_model_look(look).unwrap_or(look);
    let named_model = resolve_npc_appearance(look, graph_size, None).map(|(modelid, _)| modelid);
    // Monster/beastmen models nest the skinned mesh under a "mode" subdir
    // (research/xim NpcModel.getMeshResources), so the gate must recurse
    // like load_npc's collect_skel_meshes — not just scan top-level chunks.
    let has_skinned_mesh =
        |modelid| crate::dat_vos2::dat_has_skinned_mesh(root, npc_dat_id(modelid));
    let mut redirected = false;
    let mut skinned = false;
    let mut named_has_body = true;
    if let Some(named) = named_model {
        let mut drawn = named;
        if let EntityLook::Standard { .. } = look {
            drawn = redirected_model(root, named, global);
            redirected = drawn != named;
        }
        skinned = has_skinned_mesh(drawn);
        named_has_body = if redirected {
            has_skinned_mesh(named)
        } else {
            skinned
        };
        if let (false, EntityLook::Standard { .. }) = (skinned, look) {
            if let Some(face_model) = standard_init_model(root, drawn, global) {
                drawn = face_model;
                skinned = has_skinned_mesh(drawn);
            }
        }
        if let EntityLook::Standard { modelid } = &mut look {
            *modelid = drawn;
        }
    }
    // The `init` of a file without a body runs before the body that it gives the actor.
    let kept = named_model
        .filter(|_| !named_has_body)
        .map(|named| {
            crate::ffxi_actor_render::load_npc_kept_values(root, npc_dat_id(named), global)
        })
        .unwrap_or_default();
    let scale_percent = event_scale_percent.or(kept.size_percent);
    DrawnModel {
        npc: resolve_npc_appearance(look, graph_size, scale_percent),
        look,
        skinned,
        redirected,
        scale_percent,
        auto_run_starts_off: kept.auto_run_starts_off,
    }
}

/// Marks a tracked actor whose model load and return from hiding start no auto-run generator.
/// Its routines still start them. It stays over a model change and goes with the actor.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoRunStartsOff;

/// Marks a wire entity whose server model id redirects to another drawn model. The reference
/// reloads such an actor at the death update, so the rebuilt actor is dead from birth.
#[derive(Component, Debug, Clone, Copy)]
pub struct RedirectedModel;

/// Whether two looks build the same chocobo. Its model reads the race and the head to feet words
/// alone, so an event look that differs only in the face or weapon words keeps the built actor.
fn draws_same_chocobo(before: EntityLook, after: EntityLook) -> bool {
    let body = |look| match look {
        EntityLook::Equipped {
            race,
            head,
            body,
            hands,
            legs,
            feet,
            ..
        } if is_chocobo_race_look(race) => Some((race, [head, body, hands, legs, feet])),
        _ => None,
    };
    body(before).is_some_and(|drawn| Some(drawn) == body(after))
}

/// The model a standard look finally draws after its model's `init` or `spop` routine sets the model id.
///
/// The reference rebuilds the actor as the target model and runs that model's own `init` again, so a chain of
/// redirects ends at the last model. The hop count is bounded against a cycle. The server-sent id stays the entity's
/// identity for targeting and names; only the drawn model changes. Returns `modelid` when no routine redirects.
pub fn redirected_model(
    root: &ffxi_dat::DatRoot,
    modelid: u16,
    global: &[ffxi_dat::scheduler::Scheduler],
) -> u16 {
    const MAX_HOPS: usize = 4;
    let mut current = modelid;
    for _ in 0..MAX_HOPS {
        let Some(next) =
            crate::ffxi_actor_render::load_npc_model_redirect(root, npc_dat_id(current), global)
                .filter(|&next| next != current)
        else {
            break;
        };
        current = next;
    }
    current
}

/// The look an NPC model builds in `init` when it has no skeleton of its own
/// ([`crate::ffxi_actor_render::load_npc_init_look`]), as the equipped look the PC path loads. `global` holds the
/// file-0 routines that `init` may call. `None` when the model DAT is unreadable or builds no look.
///
/// The dispatch uses this only for the appearance look kinds. A standard look draws [`standard_init_model`]
/// instead. How the reference draws an appearance kind whose model builds a look has not been observed.
pub(crate) fn npc_built_look(
    root: &ffxi_dat::DatRoot,
    modelid: u16,
    global: &[ffxi_dat::scheduler::Scheduler],
) -> Option<EntityLook> {
    let look = crate::ffxi_actor_render::load_npc_init_look(root, npc_dat_id(modelid), global)?;
    let [face, head, body, hands, legs, feet, main, sub, ranged] = look.slots;
    Some(EntityLook::Equipped {
        // The face setter keeps 12 bits but the equipped look holds a byte face; a wider id becomes u8::MAX.
        face: u8::try_from(face).unwrap_or(u8::MAX),
        race: look.race,
        head,
        body,
        hands,
        legs,
        feet,
        main,
        sub,
        ranged,
    })
}

/// The motion set an actor's model is built with: true for the NPC set. An event model variant
/// replaces the actor's own: variant 1 takes the NPC set and the others the player set. Only an
/// equipped look of race 1 to 8 that is not mounted has both sets.
/// Identified binary 30261102_0: the model build reads the effective variant (0x10087DC0) and
/// loads the NPC motion DATs for variant 1 alone.
fn drawn_npc_motion(look: EntityLook, mounted: bool, own: bool, event_variant: Option<u8>) -> bool {
    match (event_variant, look) {
        (Some(variant), EntityLook::Equipped { race, .. })
            if !mounted && (1..=8).contains(&drawn_look_race(race)) =>
        {
            variant == 1
        }
        _ => own,
    }
}

/// On a mount actor that shows the armoured chocobo of an \[S\] zone. The mount value is the same
/// in both kinds of zone, so [`dispatch_mount_models`] needs this to see the change.
#[derive(Component, Debug, Clone, Copy)]
pub struct PastChocobo;

/// Loads the model for each ridden mount. Kept apart from
/// [`dispatch_look_driven_models`] because a mount is not chosen by the rider's
/// look at all — it is a separate actor whose model comes from the mount id.
/// An actor spawned after this system ran loads on the next frame.
pub fn dispatch_mount_models(
    state: Res<SceneState>,
    tracked: Res<TrackedEntities>,
    q_spawned: Query<(), Added<WorldEntity>>,
    q_current: Query<(
        &kuluu_render_core::components::MountModel,
        Option<&crate::mount_scale::MountRider>,
        Has<PastChocobo>,
    )>,
    departures: Option<Res<crate::mount_departure::MountDepartures>>,
    mut load_actor_tx: MessageWriter<crate::ffxi_actor_render::LoadActorRequest>,
    mut commands: Commands,
) {
    // Entity sync also spawns on a frame with no publication, when the zone floor becomes ready.
    if !state.dirty && q_spawned.is_empty() {
        return;
    }
    let past_zone = state
        .snapshot
        .zone_id
        .is_some_and(ffxi_dat::zone_dat::is_past_zone);
    for wire in &state.snapshot.entities {
        let Some(mount) =
            crate::mount_departure::presented_mount(departures.as_deref(), &state.snapshot, wire)
        else {
            continue;
        };
        let id = crate::scene::mount_actor_id(wire.id);
        let Some(&bevy_e) = tracked.by_id.get(&id) else {
            continue;
        };
        let rider = crate::mount_scale::MountRider::of(wire);
        let past_chocobo = past_zone && matches!(mount, kuluu_snapshot::Mount::Chocobo { .. });
        if q_current.get(bevy_e).is_ok_and(|(model, sized_for, past)| {
            model.0 == mount && sized_for.copied() == rider && past == past_chocobo
        }) {
            continue;
        }

        let subject = match mount {
            kuluu_snapshot::Mount::Chocobo { .. } if past_chocobo => {
                crate::ffxi_actor_render::ActorSubject::MountFile {
                    race: crate::ffxi_actor_render::chocobo_race_for_colour(
                        kuluu_snapshot::ChocoboColour::Yellow,
                    ),
                    file_id: crate::ffxi_actor_render::PAST_CHOCOBO_FILE_ID,
                }
            }
            kuluu_snapshot::Mount::Chocobo { colour } => {
                crate::ffxi_actor_render::ActorSubject::Mount {
                    race: crate::ffxi_actor_render::chocobo_race_for_colour(colour),
                    models: crate::ffxi_actor_render::RIDDEN_CHOCOBO_MODELS,
                }
            }
            kuluu_snapshot::Mount::EventChocobo { race, models }
            | kuluu_snapshot::Mount::PersonalChocobo { race, models } => {
                crate::ffxi_actor_render::ActorSubject::Mount { race, models }
            }
            // Every non-chocobo mount is an ordinary NPC-shaped model, in one
            // contiguous file-table block ordered by MOUNTTYPE.
            kuluu_snapshot::Mount::Other { mount_id } => {
                crate::ffxi_actor_render::ActorSubject::Npc {
                    file_id: mount_dat_id(mount_id),
                    graph_size: 0,
                    scale_percent: None,
                }
            }
        };
        let subject = match rider {
            Some(rider) => crate::ffxi_actor_render::ActorSubject::Ridden {
                mount: Box::new(subject),
                rider,
            },
            None => subject,
        };
        load_actor_tx.write(crate::ffxi_actor_render::LoadActorRequest {
            entity_id: id,
            subject,
        });
        let mut actor = commands.entity(bevy_e);
        actor.try_insert(kuluu_render_core::components::MountModel(mount));
        if past_chocobo {
            actor.try_insert(PastChocobo);
        } else {
            actor.try_remove::<PastChocobo>();
        }
        match rider {
            Some(rider) => actor.try_insert(rider),
            None => actor.try_remove::<crate::mount_scale::MountRider>(),
        };
        info!("actor dispatch (mount): rider={} mount={mount:?}", wire.id);
    }
}

/// File table index of a non-chocobo mount's model: one file per mount index
/// from 0x19131, verified against the retail DAT 2026-08-04 (0x19131 raptor,
/// 0x19133 tiger, 0x19136 bomb, 0x19141 hippogryph, each carrying a `moun`
/// chunk). FFXiMain.dll 30261102_0 loads 0x19131 + (index - 1), and 0x19131 for
/// index 0 (VA 0x100D33AC..0x100D33DE with the file rule at VA 0x100C5270).
fn mount_dat_id(mount_id: u8) -> u32 {
    const MOUNT_BLOCK_BASE: u32 = 0x0001_9131;
    const FIRST_MODELLED_MOUNT: u8 = 1;
    MOUNT_BLOCK_BASE + u32::from(mount_id.saturating_sub(FIRST_MODELLED_MOUNT))
}

/// Whether the NPC model `subject` can draw: a skinned mesh, and its own skeleton.
fn has_drawable_body(
    root: &ffxi_dat::DatRoot,
    skinned: bool,
    subject: &crate::ffxi_actor_render::ActorSubject,
) -> bool {
    skinned
        && match subject {
            crate::ffxi_actor_render::ActorSubject::Npc { file_id, .. } => {
                crate::ffxi_actor_render::dat_has_skeleton(root, *file_id)
            }
            _ => true,
        }
}

/// Drops the old model of an actor whose look changed to one with no body.
fn release_bodyless_look(
    commands: &mut Commands,
    bevy_e: Entity,
    render_root: Option<&crate::ffxi_actor_render::FfxiRenderRoot>,
    signature: EntityModel,
) {
    if let Some(old_root) = render_root {
        commands.entity(old_root.0).try_despawn();
    }
    commands
        .entity(bevy_e)
        .try_remove::<(
            crate::ffxi_actor_render::FfxiRenderRoot,
            RedirectedModel,
            Mesh3d,
        )>()
        .try_insert((signature, BodylessLook));
}

/// Dispatches look-driven model loads. Every PC part is named by the wired
/// install's equipment table, so until `ActionMainDll` lands (it loads
/// off-thread after the root is wired) the look is left unsigned and comes
/// back on the next dirty frame; NPCs need no table and are not held up.
/// A face that cannot resolve is only reachable for a race outside 1..=8;
/// the face DAT carries the head and hair, so the failure is a loud warn —
/// a user's stderr should explain a decapitated screenshot.
pub fn dispatch_look_driven_models(
    state: Res<SceneState>,
    tracked: Res<TrackedEntities>,
    q_changed: Query<(
        &WorldEntity,
        &LookComp,
        Option<&ReplacedLook>,
        Option<&EntityModel>,
        Option<&crate::ffxi_actor_render::FfxiRenderRoot>,
        Option<&ActiveSchedulers>,
    )>,
    q_written: Query<(), Changed<LookComp>>,
    mut held: Local<HeldLooks>,
    mut load_actor_tx: MessageWriter<crate::ffxi_actor_render::LoadActorRequest>,
    mut commands: Commands,
    dll: Option<Res<ActionMainDll>>,
    dat_root: Res<kuluu_render_core::dat_root::SharedDatRoot>,
    departures: Option<Res<crate::mount_departure::MountDepartures>>,
    mut in_flight: Option<ResMut<crate::ffxi_actor_render::ActorLoadInFlight>>,
    global_dir: Option<Res<kuluu_render_gfx::action_assets::GlobalEffectDir>>,
    table: Option<Res<kuluu_render_core::entity_table::EntityTable>>,
    cutscene: Option<Res<crate::cutscene_actor_state::CutsceneActorState>>,
    mut event_variants: Local<std::collections::HashMap<u32, u8>>,
) {
    let Some(zone_id) = state.snapshot.zone_id else {
        return;
    };
    let Some(root) = dat_root.get() else {
        return;
    };
    // A `LookComp` can be written after this system ran: it is not ordered against
    // `sync_entity_looks_system`. That write runs it again, or the load would wait for the next
    // publication. The gate keeps the unfiltered query cheap; mount changes need that query,
    // since they move no `LookComp`. An event model variant moves neither. A held look moves
    // nothing, so it runs again each frame until its actor is free.
    let variants = cutscene
        .as_deref()
        .map(|cutscene| cutscene.event_model_variants())
        .unwrap_or_default();
    if !state.dirty && q_written.is_empty() && held.is_empty() && *event_variants == variants {
        return;
    }
    *event_variants = variants;

    // An NPC `init` that builds a look calls file-0 routines; without that file the look itself still resolves.
    let global_schedulers = global_dir
        .as_ref()
        .map_or(&[][..], |dir| dir.schedulers.as_slice());
    let dll: Option<&MainDll> = dll.as_ref().and_then(|dll| dll.0.as_deref());
    // A rider keeps the seated model, and its dismount clips, until its chocobo has left.
    let mounted_riders: std::collections::HashSet<u32> = state
        .snapshot
        .entities
        .iter()
        .filter(|e| {
            crate::mount_departure::presented_mount(departures.as_deref(), &state.snapshot, e)
                .is_some()
        })
        .map(|e| e.id)
        .collect();
    let appearance_by_id: std::collections::HashMap<u32, (u8, bool)> = state
        .snapshot
        .entities
        .iter()
        .map(|e| (e.id, (e.char_flags.graph_size, e.char_flags.npc_motion)))
        .collect();
    // The server lists a dynamic mob with status DISAPPEAR, often with its pool's model, before the
    // real spawn. The reference builds no actor for that record, and `init` runs with the first
    // body it builds (docs/motionless-body-model-change-observations-20261221.json).
    // The spawn record changes the status and the look together, but `LookComp` follows one dirty
    // frame later. A first body waits for it, or the pool's model would load first.
    let awaits_spawn_look = |id: u32, look: &EntityLook| {
        state.snapshot.entities.iter().any(|e| {
            e.id == id
                && (e.is_unspawned_dynamic() || e.drawn_look().is_some_and(|wire| wire != *look))
        })
    };
    let event_scale_by_id: std::collections::HashMap<u32, u16> = state
        .snapshot
        .event_actor_scales
        .iter()
        .map(|scale| (scale.id, scale.percent))
        .collect();
    let released = |id| {
        table
            .as_deref()
            .and_then(|table| table.get(id))
            .is_some_and(|record| record.without_actor())
    };
    let mut was_held = std::mem::take(&mut *held);
    for (we, look, replaced, current_model, render_root, routines) in q_changed.iter() {
        if released(we.id) {
            continue;
        }
        if render_root.is_none() && awaits_spawn_look(we.id, &ReplacedLook::source(replaced, look))
        {
            continue;
        }
        let mounted = mounted_riders.contains(&we.id);
        let (graph_size, own_npc_motion) =
            appearance_by_id.get(&we.id).copied().unwrap_or_default();
        let npc_motion = drawn_npc_motion(
            look.0,
            mounted,
            own_npc_motion,
            event_variants.get(&we.id).copied(),
        );
        let signature = EntityModel {
            npc_motion,
            look: look.0,
            mounted,
            graph_size,
            scale_percent: event_scale_by_id.get(&we.id).copied(),
        };
        if current_model == Some(&signature) {
            continue;
        }
        let look_changed = current_model.is_some_and(|before| before.look != look.0);
        if look_changed
            && render_root.is_some()
            && routines.is_some_and(ActiveSchedulers::in_busy_stage)
        {
            held.insert(we.id);
            continue;
        }
        if current_model.is_some_and(|before| draws_same_chocobo(before.look, signature.look)) {
            if let Some(&bevy_e) = tracked.by_id.get(&we.id) {
                commands.entity(bevy_e).try_insert(signature);
            }
            continue;
        }
        if let Some(in_flight) = in_flight.as_mut() {
            in_flight.cancel(we.id);
        }

        let DrawnModel {
            look: drawn_look,
            npc,
            skinned,
            redirected,
            scale_percent,
            auto_run_starts_off,
        } = drawn_model(
            root,
            look.0,
            graph_size,
            signature.scale_percent,
            global_schedulers,
        );
        if let (true, Some(&actor)) = (auto_run_starts_off, tracked.by_id.get(&we.id)) {
            commands.entity(actor).try_insert(AutoRunStartsOff);
        }
        // An appearance-kind model with no skinned mesh can still build a PC look in its `init`; it then loads as
        // that look. A standard look never reaches the PC path this way.
        let built = npc
            .as_ref()
            .filter(|_| !skinned && !matches!(drawn_look, EntityLook::Standard { .. }))
            .and_then(|(modelid, _)| npc_built_look(root, *modelid, global_schedulers));
        let pc_look = built.unwrap_or(drawn_look);

        if let EntityLook::Equipped { race, .. } = pc_look {
            let Some(dll) = dll else {
                warn_once!(
                    "pc dispatch deferred: the wired install's FFXiMain.dll has not loaded (entity {})",
                    we.id
                );
                continue;
            };
            let Some(subject) = equipped_subject(
                dll,
                we.id,
                pc_look,
                mounted,
                graph_size,
                npc_motion,
                scale_percent,
            ) else {
                continue;
            };
            let parts = match &subject {
                crate::ffxi_actor_render::ActorSubject::Pc { equipment, .. } => equipment.len(),
                _ => 0,
            };
            load_actor_tx.write(crate::ffxi_actor_render::LoadActorRequest {
                entity_id: we.id,
                subject,
            });
            info!(
                "actor dispatch (pc): entity_id={} race={} equip={} npc_built={}",
                we.id,
                race,
                parts,
                built.is_some()
            );
            if let Some(&bevy_e) = tracked.by_id.get(&we.id) {
                // The reference destroys the old model when the look changes and draws no model
                // until the new one is built (docs/actor-appearance-rebuild-execution-20261213.json).
                // A size, scale, motion set or seat change keeps the old model until its rebuild
                // publishes.
                if let (true, Some(old_root)) = (look_changed, render_root) {
                    if was_held.remove(&we.id) {
                        commands.entity(bevy_e).try_insert(HeldLookAbsent);
                        if routines.is_some_and(|running| {
                            running
                                .routines
                                .iter()
                                .any(ActiveScheduler::ends_on_held_look)
                        }) {
                            commands
                                .entity(bevy_e)
                                .try_remove::<(
                                    ActiveSchedulers,
                                    ActionAssets,
                                    ActionTarget,
                                    RoutineActorColour,
                                )>()
                                .try_insert(HeldLookBuild::default());
                        }
                    }
                    commands.entity(old_root.0).try_despawn();
                    commands
                        .entity(bevy_e)
                        .try_remove::<crate::ffxi_actor_render::FfxiRenderRoot>();
                }
                commands.entity(bevy_e).try_insert(signature);
                commands
                    .entity(bevy_e)
                    .try_remove::<(RedirectedModel, BodylessLook)>();
            }
            continue;
        }

        let Some((modelid, subject)) = npc else {
            continue;
        };

        let dat_id = npc_dat_id(modelid);
        let _ = zone_id;
        if !has_drawable_body(root, skinned, &subject) {
            warn!(
                "actor dispatch (npc): no drawable body at dat_id={} for modelid={} \
                 (entity_id={})",
                dat_id, modelid, we.id
            );
            // A look update replaces the old visual even when the new model has no body.
            if let (true, Some(&bevy_e)) = (look_changed, tracked.by_id.get(&we.id)) {
                release_bodyless_look(&mut commands, bevy_e, render_root, signature);
            }
            continue;
        }
        debug_assert!(tracked.by_id.contains_key(&we.id));

        load_actor_tx.write(crate::ffxi_actor_render::LoadActorRequest {
            entity_id: we.id,
            subject,
        });
        info!(
            "actor dispatch (npc): entity_id={} modelid={} dat_id={}",
            we.id, modelid, dat_id
        );
        if let Some(&bevy_e) = tracked.by_id.get(&we.id) {
            // A player whose gear look gives way to a whole model (costume, monster form) drops
            // the old body at once, as on a gear change above. Model-to-model changes take
            // `LookChangeGap` at the load.
            let left_gear = we.kind == kuluu_snapshot::EntityKind::Pc
                && current_model.is_some_and(|before| {
                    matches!(before.look, EntityLook::Equipped { .. }) && before.look != look.0
                });
            if let (true, Some(old_root)) = (left_gear, render_root) {
                commands.entity(old_root.0).try_despawn();
                commands
                    .entity(bevy_e)
                    .try_remove::<crate::ffxi_actor_render::FfxiRenderRoot>();
            }
            commands
                .entity(bevy_e)
                .try_insert(signature)
                .try_remove::<BodylessLook>();
            if redirected {
                commands.entity(bevy_e).try_insert(RedirectedModel);
            } else {
                commands.entity(bevy_e).try_remove::<RedirectedModel>();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::message::Messages;

    /// The files of models 471 and 760 set a size and name another body, which keeps the size.
    #[test]
    fn installed_bodyless_files_give_their_size_to_the_body_they_name() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let standard = |modelid| EntityLook::Standard { modelid };
        let drawn = |modelid, event| drawn_model(&root, standard(modelid), 0, event, &[]);

        let built = drawn(471, None);
        assert_ne!(built.look, standard(471));
        assert!(built.skinned && !built.redirected && !built.auto_run_starts_off);
        assert_eq!(built.scale_percent, Some(125));
        assert_eq!(drawn(471, Some(60)).scale_percent, Some(60));

        let redirected = drawn(760, None);
        assert_eq!(redirected.look, standard(790));
        assert!(redirected.skinned && redirected.redirected && redirected.auto_run_starts_off);
        assert_eq!(redirected.scale_percent, Some(150));

        let plain = drawn(790, None);
        assert_eq!(plain.look, standard(790));
        assert_eq!(plain.scale_percent, None);
        assert!(!plain.redirected && !plain.auto_run_starts_off);
    }

    #[test]
    fn a_chocobo_look_that_differs_only_in_unread_words_draws_the_same_model() {
        let look = |race: u8, face: u8, body: u16| EntityLook::Equipped {
            face,
            race,
            head: 0,
            body,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        assert!(draws_same_chocobo(look(32, 32, 1), look(32, 0, 1)));
        assert!(!draws_same_chocobo(look(32, 0, 0), look(32, 0, 1)));
        assert!(!draws_same_chocobo(look(32, 0, 1), look(33, 0, 1)));
        assert!(!draws_same_chocobo(look(1, 1, 1), look(1, 0, 1)));
    }

    #[test]
    fn a_bare_look_with_a_non_person_race_names_a_monster_model() {
        let look = |race: u8, face: u8, head: u16| EntityLook::Equipped {
            face,
            race,
            head,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        assert_eq!(
            monster_model_look(look(10, 111, 0)),
            Some(EntityLook::Standard { modelid: 2671 })
        );
        for race in [0, 1, 8, 29, 31, 32] {
            assert_eq!(monster_model_look(look(race, 1, 0)), None, "race {race}");
        }
        assert_eq!(monster_model_look(look(10, 111, 0x1234)), None);
        assert_eq!(
            monster_model_look(EntityLook::Standard { modelid: 5 }),
            None
        );
    }

    /// The looks the zone 230 stall chocobo reads in each case of
    /// docs/chocobo-stall-gear-observations-implement-084c-w42-20261224.json.
    #[test]
    fn a_chocobo_look_carries_its_five_part_words() {
        let f = SyntheticDll::new("chocobo-words", &[(1, 0, &[(HUME_M_FACE_BASE, 32)])]);
        for (race, head, body, hands, legs, feet) in [(32, 0, 1, 0, 0, 0), (33, 1, 1, 1, 0, 1)] {
            let look = EntityLook::Equipped {
                face: 0,
                race,
                head,
                body,
                hands,
                legs,
                feet,
                main: 0,
                sub: 0,
                ranged: 0,
            };
            let subject = equipped_subject(&f.dll, 0, look, false, 0, false, None);
            assert!(
                matches!(
                    subject,
                    Some(crate::ffxi_actor_render::ActorSubject::Mount { race: r, models })
                        if r == race && models == [head, body, hands, legs, feet]
                ),
                "race {race}: {subject:?}"
            );
        }
    }

    #[test]
    fn a_chocobo_part_id_past_the_slot_bands_draws_model_zero() {
        use crate::ffxi_actor_render::mount_part_file;
        const BODY: u8 = EQUIP_SLOT_BODY;
        let f = SyntheticDll::new(
            "chocobo-parts",
            &[(1, 0, &[(HUME_M_FACE_BASE, 32)]), (1, BODY, &[(5000, 2)])],
        );
        assert_eq!(mount_part_file(&f.dll, 1, BODY, 0), Some(5000));
        assert_eq!(mount_part_file(&f.dll, 1, BODY, 1), Some(5001));
        assert_eq!(mount_part_file(&f.dll, 1, BODY, 0x2001), Some(5001));
        assert_eq!(mount_part_file(&f.dll, 1, BODY, 0x0FFF), Some(5000));
    }

    #[test]
    fn race_zero_look_draws_as_the_first_race() {
        assert_eq!(drawn_look_race(0), 1);
        assert_eq!(drawn_look_race(5), 5);
        assert_eq!(drawn_look_race(31), 31);
        assert!(equipment_table_row(drawn_look_race(0)).is_some());
    }

    // A FFXiMain.dll carrying only the tables the resolver reads, laid out the
    // way ffxi-dat's reader locates them (ffxi-dat/src/main_dll.rs): each table
    // is found by its big-endian marker word inside the fallback scan window (no
    // PE header here), the two required per-race tables are present so
    // `MainDll::load` accepts the file, and the equipment table's marker is its
    // own first `(file_id, count)` pair -- HumeM's face row -- so that row is
    // fixed at the real base. Layout constants are the reader's own.
    use ffxi_dat::main_dll::{
        DANCE_SKILL_HINT as DLL_DANCE_SKILL_MARKER, EQUIPMENT_HINT as DLL_EQUIPMENT_MARKER,
        EQUIPMENT_RACE_STRIDE as DLL_EQUIPMENT_RACE_STRIDE,
        EQUIPMENT_SLOT_STRIDE as DLL_EQUIPMENT_SLOT_STRIDE, SCAN_START as DLL_SCAN_START,
        WEAPON_SKILL_HINT as DLL_WEAPON_SKILL_MARKER,
    };
    const DLL_EQUIPMENT_TABLE_AT: usize = DLL_SCAN_START + 0x1000;
    const HUME_M_FACE_BASE: u32 = DLL_EQUIPMENT_MARKER.swap_bytes();

    /// The playable rows and the three child rows after them.
    const SYNTHETIC_TABLE_ROWS: usize = 11;

    /// `rows`: `(table row, slot, bands)` with bands as the `(first_file_id, count)`
    /// pairs the table stores.
    struct SyntheticDll {
        dir: std::path::PathBuf,
        dll: MainDll,
    }

    impl SyntheticDll {
        fn new(tag: &str, rows: &[(u8, u8, &[(u32, u32)])]) -> Self {
            let mut bytes = vec![
                0u8;
                DLL_EQUIPMENT_TABLE_AT
                    + DLL_EQUIPMENT_RACE_STRIDE * SYNTHETIC_TABLE_ROWS
            ];
            bytes[DLL_SCAN_START..DLL_SCAN_START + 4]
                .copy_from_slice(&DLL_WEAPON_SKILL_MARKER.to_be_bytes());
            bytes[DLL_SCAN_START + 0x10..DLL_SCAN_START + 0x14]
                .copy_from_slice(&DLL_DANCE_SKILL_MARKER.to_be_bytes());
            for &(race, slot, bands) in rows {
                let row = DLL_EQUIPMENT_TABLE_AT
                    + DLL_EQUIPMENT_RACE_STRIDE * usize::from(race - 1)
                    + DLL_EQUIPMENT_SLOT_STRIDE * usize::from(slot);
                for (i, &(first, count)) in bands.iter().enumerate() {
                    let at = row + i * 8;
                    bytes[at..at + 4].copy_from_slice(&first.to_le_bytes());
                    bytes[at + 4..at + 8].copy_from_slice(&count.to_le_bytes());
                }
            }
            assert_eq!(
                &bytes[DLL_EQUIPMENT_TABLE_AT..DLL_EQUIPMENT_TABLE_AT + 4],
                &DLL_EQUIPMENT_MARKER.to_be_bytes(),
                "race 1 face row must start at HumeM's base for the reader to find the table"
            );
            let dir = std::env::temp_dir().join(format!(
                "kuluu-render-look-resolver-{tag}-{}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).expect("temp dir");
            std::fs::write(dir.join("FFXiMain.dll"), &bytes).expect("write synthetic dll");
            let dll = MainDll::load(&dir).expect("synthetic dll loads");
            Self { dir, dll }
        }
    }

    impl Drop for SyntheticDll {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// HumeM face and head, Tarutaru F face, Elvaan M body: the retail bands the
    /// unit assertions below step along.
    fn fixture(tag: &str) -> SyntheticDll {
        SyntheticDll::new(
            tag,
            &[
                (1, 0, &[(HUME_M_FACE_BASE, 32)]),
                (
                    1,
                    1,
                    &[
                        (7112, 256),
                        (63323, 64),
                        (71247, 256),
                        (98787, 32),
                        (102961, 64),
                    ],
                ),
                (
                    1,
                    6,
                    &[(8392, 512), (63643, 128), (72527, 256), (107301, 32)],
                ),
                (3, 2, &[(13720, 256)]),
                (6, 0, &[(22952, 32)]),
            ],
        )
    }

    // The bands are the 30261006_0 values for rows 9 and 11.
    #[test]
    fn child_look_races_read_the_rows_after_the_playable_races() {
        let dll = SyntheticDll::new(
            "child-rows",
            &[
                (1, 0, &[(HUME_M_FACE_BASE, 32)]),
                (9, 0, &[(30376, 64)]),
                (9, 2, &[(30312, 64)]),
                (11, 0, &[(29984, 64)]),
                (11, 2, &[(29920, 64)]),
            ],
        );
        assert_eq!(face_dat_id(&dll.dll, 0, 29), Some(30376));
        assert_eq!(face_dat_id(&dll.dll, 20, 31), Some(30004));
        assert_eq!(equipment_slot_dat_id(&dll.dll, 8212, 31), Some(29940));
        assert_eq!(equipment_slot_dat_id(&dll.dll, 8199, 29), Some(30319));
        assert_eq!(face_dat_id(&dll.dll, 0, 28), None);
        assert_eq!(equipment_slot_dat_id(&dll.dll, 8212, 32), None);
    }

    fn pc_wire(look: EntityLook) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id: 1,
            act_index: 1,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: None,
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: Some(look),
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

    #[test]
    fn a_first_body_in_a_replaced_look_loads() {
        use bevy::ecs::message::Messages;
        let Some((mut app, wire)) = pc_dispatch_app("replaced-look", equipped_body(50)) else {
            return;
        };
        app.world_mut()
            .entity_mut(wire)
            .insert((LookComp(equipped_body(8)), ReplacedLook(equipped_body(50))));
        app.update();
        let requests = app
            .world()
            .resource::<Messages<crate::ffxi_actor_render::LoadActorRequest>>();
        assert_eq!(requests.len(), 1);
    }

    /// One tracked PC wire entity with `look`, in a dispatch-only app over the test install.
    fn pc_dispatch_app(tag: &str, look: EntityLook) -> Option<(App, Entity)> {
        let root = ffxi_dat::archive::open_test_install()?;
        let fixture = fixture(tag);
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .insert_resource(kuluu_render_core::dat_root::SharedDatRoot(Some(
                std::sync::Arc::new(root),
            )))
            .insert_resource(ActionMainDll(Some(std::sync::Arc::new(
                MainDll::load(&fixture.dir).unwrap(),
            ))))
            .add_message::<crate::ffxi_actor_render::LoadActorRequest>()
            .add_systems(Update, dispatch_look_driven_models);
        let wire = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 1,
                    act_index: 1,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                LookComp(look),
            ))
            .id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(1, wire);
        let entity = pc_wire(look);
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.zone_id = Some(231);
            state.snapshot.entities.push(entity);
            state.dirty = true;
        }
        Some((app, wire))
    }

    #[test]
    fn a_look_synced_after_dispatch_loads_without_another_publication() {
        use crate::ffxi_actor_render::LoadActorRequest;
        use bevy::ecs::message::Messages;
        let look = EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body: 8,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        let Some((mut app, wire)) = pc_dispatch_app("pc-late-look", look) else {
            return;
        };
        app.add_systems(
            Update,
            crate::scene::sync_entity_looks_system.after(dispatch_look_driven_models),
        );
        app.world_mut().entity_mut(wire).remove::<LookComp>();
        let sent = |app: &mut App| {
            app.update();
            app.world_mut().resource_mut::<SceneState>().dirty = false;
            app.world_mut()
                .resource_mut::<Messages<LoadActorRequest>>()
                .drain()
                .count()
        };
        assert_eq!(sent(&mut app), 0, "dispatch ran before the look existed");
        assert_eq!(sent(&mut app), 1);
        assert_eq!(sent(&mut app), 0);
    }

    /// Stands in for entity sync: spawns and tracks the mount actor of rider 1.
    fn spawn_mount_actor(
        state: Res<SceneState>,
        mut tracked: ResMut<TrackedEntities>,
        mut commands: Commands,
    ) {
        let id = crate::scene::mount_actor_id(1);
        if !state.dirty || tracked.by_id.contains_key(&id) {
            return;
        }
        let actor = commands
            .spawn(WorldEntity {
                id,
                act_index: 1,
                kind: kuluu_snapshot::EntityKind::Pc,
            })
            .id();
        tracked.by_id.insert(id, actor);
    }

    #[test]
    fn a_mount_actor_spawned_after_dispatch_loads_without_another_publication() {
        use crate::ffxi_actor_render::LoadActorRequest;
        use bevy::ecs::message::Messages;
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .add_message::<LoadActorRequest>()
            .add_systems(
                Update,
                (
                    dispatch_mount_models,
                    spawn_mount_actor.after(dispatch_mount_models),
                ),
            );
        let mut rider = pc_wire(EntityLook::Standard { modelid: 0 });
        rider.mount = Some(kuluu_snapshot::Mount::Other { mount_id: 1 });
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.entities = vec![rider];
            state.dirty = true;
        }
        let sent = |app: &mut App| {
            app.update();
            app.world_mut().resource_mut::<SceneState>().dirty = false;
            app.world_mut()
                .resource_mut::<Messages<LoadActorRequest>>()
                .drain()
                .count()
        };
        assert_eq!(
            sent(&mut app),
            0,
            "dispatch ran before the mount actor existed"
        );
        assert_eq!(sent(&mut app), 1);
        assert_eq!(sent(&mut app), 0);
    }

    /// LSB's `!mount` leaves the packet's mount index at its last `/mount` value, 0 without
    /// one, so a rider can change mount with the status byte unchanged.
    #[test]
    fn a_changed_mount_index_loads_the_new_model() {
        use crate::ffxi_actor_render::{ActorSubject, LoadActorRequest};
        use bevy::ecs::message::Messages;
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .add_message::<LoadActorRequest>()
            .add_systems(Update, (spawn_mount_actor, dispatch_mount_models).chain());
        let mut rider = pc_wire(EntityLook::Standard { modelid: 0 });
        let mut loaded_file = |mount_id: u8| {
            rider.mount = Some(kuluu_snapshot::Mount::Other { mount_id });
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.entities = vec![rider.clone()];
                state.dirty = true;
            }
            app.update();
            let files: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<LoadActorRequest>>()
                .drain()
                .map(|request| match request.subject {
                    ActorSubject::Npc { file_id, .. } => file_id,
                    other => panic!("mount {mount_id} loads an NPC model, not {other:?}"),
                })
                .collect();
            files
        };
        assert_eq!(loaded_file(1), [mount_dat_id(1)]);
        assert_eq!(loaded_file(37), [mount_dat_id(37)]);
        assert_eq!(loaded_file(0), [mount_dat_id(1)]);
    }

    /// A rented chocobo wears armour in an \[S\] zone; a personal one keeps its parts there.
    #[test]
    fn a_rented_chocobo_changes_model_with_the_era_of_the_zone() {
        use crate::ffxi_actor_render::{ActorSubject, LoadActorRequest, PAST_CHOCOBO_FILE_ID};
        use bevy::ecs::message::Messages;
        use kuluu_snapshot::Mount;
        const PARTS: [u16; 5] = [1, 7, 1, 0, 1];
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .add_message::<LoadActorRequest>()
            .add_systems(Update, (spawn_mount_actor, dispatch_mount_models).chain());
        let mut rider = pc_wire(EntityLook::Standard { modelid: 0 });
        let mut loaded = |zone_id: u16, mount: Mount| {
            rider.mount = Some(mount);
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.zone_id = Some(zone_id);
                state.snapshot.entities = vec![rider.clone()];
                state.dirty = true;
            }
            app.update();
            app.world_mut()
                .resource_mut::<Messages<LoadActorRequest>>()
                .drain()
                .map(|request| request.subject)
                .collect::<Vec<_>>()
        };
        let rented = Mount::Chocobo {
            colour: kuluu_snapshot::ChocoboColour::Yellow,
        };
        assert!(matches!(
            loaded(81, rented)[..],
            [ActorSubject::MountFile {
                file_id: PAST_CHOCOBO_FILE_ID,
                ..
            }]
        ));
        assert!(loaded(82, rented).is_empty(), "the same model stays");
        assert!(matches!(
            loaded(104, rented)[..],
            [ActorSubject::Mount { race: 32, .. }]
        ));
        let personal = Mount::PersonalChocobo {
            race: 36,
            models: PARTS,
        };
        assert!(matches!(
            loaded(81, personal)[..],
            [ActorSubject::Mount {
                race: 36,
                models: PARTS
            }]
        ));
    }

    #[test]
    fn an_event_chocobo_loads_the_parts_its_event_names() {
        use crate::ffxi_actor_render::{ActorSubject, LoadActorRequest};
        use bevy::ecs::message::Messages;
        const PARTS: [u16; 5] = [1, 2, 3, 0, 4];
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .add_message::<LoadActorRequest>()
            .add_systems(Update, (spawn_mount_actor, dispatch_mount_models).chain());
        let mut rider = pc_wire(EntityLook::Standard { modelid: 0 });
        rider.mount = Some(kuluu_snapshot::Mount::EventChocobo {
            race: 33,
            models: PARTS,
        });
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.entities = vec![rider];
            state.dirty = true;
        }
        app.update();
        let requests: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<LoadActorRequest>>()
            .drain()
            .collect();
        assert_eq!(requests.len(), 1);
        assert!(matches!(
            requests[0].subject,
            ActorSubject::Mount {
                race: 33,
                models: PARTS
            }
        ));
    }

    #[test]
    fn a_mob_record_before_the_real_spawn_dispatches_no_body() {
        use bevy::ecs::message::Messages;
        use kuluu_snapshot::status_type::{DISAPPEAR, UPDATE};
        let look = EntityLook::Standard { modelid: 1996 };
        let Some((mut app, wire)) = pc_dispatch_app("mob-unspawned", look) else {
            return;
        };
        let spawned = EntityLook::Standard { modelid: 2704 };
        // The last step repeats the spawn record after `LookComp` has caught up with it.
        for (status, component, sent) in [
            (DISAPPEAR, look, 0),
            (UPDATE, look, 0),
            (UPDATE, spawned, 1),
        ] {
            app.world_mut().entity_mut(wire).insert(LookComp(component));
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.dirty = true;
            let mob = &mut state.snapshot.entities[0];
            mob.kind = kuluu_snapshot::EntityKind::Npc;
            mob.act_index = kuluu_snapshot::DYNAMIC_INDEX_START;
            mob.status = status;
            mob.look = Some(if status == DISAPPEAR { look } else { spawned });
            app.update();
            let requests = app
                .world()
                .resource::<Messages<crate::ffxi_actor_render::LoadActorRequest>>();
            assert_eq!(requests.len(), sent, "status {status}, look {component:?}");
        }
    }

    /// Models 46 and 48 hold no drawable body, so the update takes the equipped body with it;
    /// model 2361 draws again.
    #[test]
    fn a_look_update_to_a_model_with_no_body_releases_the_old_one() {
        use crate::ffxi_actor_render::{FfxiRenderRoot, LoadActorRequest};
        use bevy::ecs::message::Messages;
        const DRAWN_MODEL: u16 = 2361;
        let gear = EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body: 8,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        for bodyless in [46, 48] {
            let Some((mut app, wire)) = pc_dispatch_app("npc-bodyless", gear) else {
                return;
            };
            app.update();
            let mut old_root = None;
            for (modelid, drawn) in [(bodyless, false), (DRAWN_MODEL, true)] {
                let root = app.world_mut().spawn_empty().id();
                old_root.get_or_insert(root);
                let look = EntityLook::Standard { modelid };
                app.world_mut()
                    .resource_mut::<Messages<LoadActorRequest>>()
                    .clear();
                let mut actor = app.world_mut().entity_mut(wire);
                actor.insert(LookComp(look));
                if !drawn {
                    actor.insert(FfxiRenderRoot(root));
                }
                {
                    let mut state = app.world_mut().resource_mut::<SceneState>();
                    state.snapshot.entities[0].kind = kuluu_snapshot::EntityKind::Npc;
                    state.snapshot.entities[0].look = Some(look);
                    state.dirty = true;
                }
                app.update();
                let requests = app.world().resource::<Messages<LoadActorRequest>>().len();
                assert_eq!(requests, usize::from(drawn), "model {modelid}");
                let actor = app.world().entity(wire);
                assert_eq!(actor.contains::<BodylessLook>(), !drawn, "model {modelid}");
                assert!(!actor.contains::<FfxiRenderRoot>(), "model {modelid}");
            }
            assert!(app.world().get_entity(old_root.unwrap()).is_err());
        }
    }

    #[test]
    fn a_player_costume_and_its_removal_each_release_the_old_model() {
        use crate::ffxi_actor_render::{ActorSubject, FfxiRenderRoot, LoadActorRequest};
        use bevy::ecs::message::Messages;
        const COSTUME_MODEL: u16 = 268;
        let gear = EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body: 8,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        let costume = EntityLook::Standard {
            modelid: COSTUME_MODEL,
        };
        let Some((mut app, wire)) = pc_dispatch_app("pc-costume", gear) else {
            return;
        };
        app.update();
        for look in [costume, gear] {
            let old_root = app.world_mut().spawn_empty().id();
            app.world_mut()
                .resource_mut::<Messages<LoadActorRequest>>()
                .clear();
            app.world_mut()
                .entity_mut(wire)
                .insert((FfxiRenderRoot(old_root), LookComp(look)));
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.entities[0].costume = (look == costume).then_some(COSTUME_MODEL);
                state.dirty = true;
            }
            app.update();
            let requests: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<LoadActorRequest>>()
                .drain()
                .collect();
            assert_eq!(requests.len(), 1, "{look:?}");
            assert_eq!(
                matches!(requests[0].subject, ActorSubject::Pc { .. }),
                look == gear,
                "{look:?}"
            );
            assert!(app.world().get_entity(old_root).is_err(), "{look:?}");
            assert!(app.world().get::<FfxiRenderRoot>(wire).is_none());
            assert_eq!(app.world().get::<EntityModel>(wire).unwrap().look, look);
        }
    }

    #[test]
    fn a_costume_model_replaces_the_gear_look_until_it_ends() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<TrackedEntities>()
            .add_systems(Update, crate::scene::sync_entity_looks_system);
        let bevy_e = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(1, bevy_e);

        let gear = EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body: 8,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        for costume in [None, Some(31), Some(268), None] {
            let wire = kuluu_snapshot::Entity {
                costume,
                ..pc_wire(gear)
            };
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.entities = vec![wire];
                state.dirty = true;
            }
            app.update();
            let drawn = costume.map_or(gear, |modelid| EntityLook::Standard { modelid });
            assert_eq!(
                app.world().get::<LookComp>(bevy_e).map(|l| l.0),
                Some(drawn),
                "{costume:?}"
            );
        }
    }

    #[test]
    fn pc_equipment_change_releases_the_old_model_at_dispatch() {
        use crate::ffxi_actor_render::FfxiRenderRoot;
        let bare = EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        let Some((mut app, wire)) = pc_dispatch_app("pc-equip-release", bare) else {
            return;
        };
        let published_root = |app: &mut App| {
            let root = app.world_mut().spawn_empty().id();
            app.world_mut()
                .entity_mut(wire)
                .insert(FfxiRenderRoot(root));
            root
        };
        let dispatched = |app: &mut App| {
            app.world_mut().resource_mut::<SceneState>().dirty = true;
            app.update();
            app.world_mut()
                .resource_mut::<Messages<crate::ffxi_actor_render::LoadActorRequest>>()
                .drain()
                .count()
        };
        assert_eq!(dispatched(&mut app), 1);
        let first = published_root(&mut app);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities[0]
            .char_flags
            .graph_size = 2;
        assert_eq!(dispatched(&mut app), 1);
        assert!(app.world().get_entity(first).is_ok());
        assert_eq!(app.world().get::<FfxiRenderRoot>(wire).unwrap().0, first);

        let tunic = EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body: 8,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        app.world_mut().entity_mut(wire).insert(LookComp(tunic));
        assert_eq!(dispatched(&mut app), 1);
        assert!(app.world().get_entity(first).is_err());
        assert!(app.world().get::<FfxiRenderRoot>(wire).is_none());

        let second = published_root(&mut app);
        assert_eq!(dispatched(&mut app), 0);
        assert!(app.world().get_entity(second).is_ok());
    }

    /// The job-change shape: the look arrives during a 250-frame busy stage of a longer routine.
    /// A PC with body 0 and a drawn root, running `main` made of `records` and holding a routine
    /// colour. `None` without a test install.
    fn busy_pc(tag: &str, records: &[[u8; 12]]) -> Option<(App, Entity, Entity)> {
        use crate::ffxi_actor_render::FfxiRenderRoot;
        use crate::routine_timeline::RoutineLookup;
        let (mut app, wire) = pc_dispatch_app(tag, equipped_body(0))?;
        assert_eq!(requests_sent(&mut app), 1);
        let root = app.world_mut().spawn_empty().id();
        let mut body = vec![0; ffxi_dat::scheduler::SCHEDULER_HEADER_LEN];
        body.extend(records.iter().flatten());
        body.extend([0, 1, 0, 0]);
        let main = ffxi_dat::scheduler::Scheduler::parse(*b"main", &body)
            .expect("the authored routine parses");
        let routine =
            ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(&[main]), b"main")
                .expect("main is in the lookup");
        app.world_mut().entity_mut(wire).insert((
            FfxiRenderRoot(root),
            ActiveSchedulers::one(routine),
            RoutineActorColour::transparent(),
        ));
        Some((app, wire, root))
    }

    fn equipped_body(body: u16) -> EntityLook {
        EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        }
    }

    /// One update without a snapshot change; returns the requests it sent.
    fn requests_sent(app: &mut App) -> usize {
        app.update();
        app.world_mut().resource_mut::<SceneState>().dirty = false;
        app.world_mut()
            .resource_mut::<Messages<crate::ffxi_actor_render::LoadActorRequest>>()
            .drain()
            .count()
    }

    fn pass_the_busy_stage(app: &mut App, wire: Entity) {
        app.world_mut()
            .get_mut::<ActiveSchedulers>(wire)
            .unwrap()
            .routines[0]
            .elapsed = 250.5 / kuluu_render_core::frame_clock::ROUTINE_FPS;
    }

    /// A 0x1F busy record of 250 frames; the next record starts `delay` frames after it.
    fn busy_record(delay: u16) -> [u8; 12] {
        let [lo, hi] = delay.to_le_bytes();
        [0x1F, 3, 0, 0, lo, hi, 250, 0, 0, 0, 0, 0]
    }

    /// A 0x29 caster colour record that fades to the neutral colour over 26 frames.
    const FADE_IN_RECORD: [u8; 12] = [0x29, 3, 0, 0, 0, 0, 26, 0, 0x80, 0x80, 0x80, 0x80];

    /// The job change: the look arrives during a 250-frame busy stage of a marked routine that
    /// fades its actor back in at frame 287.
    #[test]
    fn a_released_job_change_look_ends_the_routine_and_delays_the_new_body() {
        let Some((mut app, wire, root)) =
            busy_pc("pc-job-look", &[busy_record(287), FADE_IN_RECORD])
        else {
            return;
        };
        let mut running = app.world_mut().get_mut::<ActiveSchedulers>(wire).unwrap();
        let marked = running.routines[0].clone().ending_on_held_look();
        running.routines[0] = marked;
        app.world_mut()
            .entity_mut(wire)
            .insert(LookComp(equipped_body(8)));
        assert_eq!(requests_sent(&mut app), 0);
        assert!(app.world().get_entity(root).is_ok(), "the old model stays");
        assert!(app.world().get::<HeldLookAbsent>(wire).is_none());

        pass_the_busy_stage(&mut app, wire);
        assert_eq!(requests_sent(&mut app), 1);
        assert!(app.world().get_entity(root).is_err());
        assert!(app.world().get::<HeldLookAbsent>(wire).is_some());
        assert!(app.world().get::<HeldLookBuild>(wire).is_some());
        assert!(app.world().get::<ActiveSchedulers>(wire).is_none());
        assert!(app.world().get::<RoutineActorColour>(wire).is_none());
        assert_eq!(requests_sent(&mut app), 0);
    }

    #[test]
    fn a_job_change_with_the_same_look_keeps_its_routine() {
        let Some((mut app, wire, root)) =
            busy_pc("pc-same-look", &[busy_record(287), FADE_IN_RECORD])
        else {
            return;
        };
        app.world_mut()
            .entity_mut(wire)
            .insert(LookComp(equipped_body(0)));
        pass_the_busy_stage(&mut app, wire);
        assert_eq!(requests_sent(&mut app), 0);
        assert!(app.world().get_entity(root).is_ok());
        assert!(app.world().get::<HeldLookBuild>(wire).is_none());
        assert!(app.world().get::<ActiveSchedulers>(wire).is_some());
        assert!(app.world().get::<RoutineActorColour>(wire).is_some());
    }

    /// Spell and ability routines of the pinned install also fade their actor in after a busy
    /// stage. A look they hold keeps its timing.
    #[test]
    fn a_look_held_by_another_routine_keeps_its_timing() {
        let Some((mut app, wire, root)) =
            busy_pc("pc-busy-look", &[busy_record(90), FADE_IN_RECORD])
        else {
            return;
        };
        app.world_mut()
            .entity_mut(wire)
            .insert(LookComp(equipped_body(8)));
        assert_eq!(requests_sent(&mut app), 0);
        assert!(app.world().get_entity(root).is_ok(), "the old model stays");

        pass_the_busy_stage(&mut app, wire);
        assert_eq!(requests_sent(&mut app), 1);
        assert!(app.world().get_entity(root).is_err());
        assert!(app.world().get::<HeldLookAbsent>(wire).is_some());
        assert!(app.world().get::<HeldLookBuild>(wire).is_none());
        assert!(app.world().get::<ActiveSchedulers>(wire).is_some());
        assert!(app.world().get::<RoutineActorColour>(wire).is_some());
    }

    #[test]
    fn pc_graph_size_change_redispatches_without_a_look_change() {
        let look = EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        let Some((mut app, wire)) = pc_dispatch_app("pc-size-dispatch", look) else {
            return;
        };
        for (size, npc_motion, expected_count) in [
            (1, false, 1),
            (1, false, 0),
            (2, false, 1),
            (2, true, 1),
            (2, true, 0),
            (2, false, 1),
        ] {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities[0]
                .char_flags
                .graph_size = size;
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities[0]
                .char_flags
                .npc_motion = npc_motion;
            app.update();
            let requests: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<crate::ffxi_actor_render::LoadActorRequest>>()
                .drain()
                .collect();
            assert_eq!(requests.len(), expected_count);
            if let Some(request) = requests.first() {
                assert!(
                    matches!(request.subject, crate::ffxi_actor_render::ActorSubject::Pc { graph_size, npc_motion: family, .. } if graph_size == size && family == npc_motion)
                );
            }
            assert_eq!(
                app.world().get::<EntityModel>(wire).unwrap().graph_size,
                size
            );
        }
    }

    #[test]
    fn an_event_model_variant_picks_the_motion_set_of_a_race_1_to_8_look_only() {
        let person = |race| EntityLook::Equipped {
            face: 0,
            race,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        for own in [false, true] {
            assert_eq!(drawn_npc_motion(person(1), false, own, None), own);
            assert!(drawn_npc_motion(person(8), false, own, Some(1)));
            for variant in [0, 2, 3] {
                assert!(!drawn_npc_motion(person(2), false, own, Some(variant)));
            }
            for (look, mounted) in [
                (EntityLook::Standard { modelid: 5 }, false),
                (person(29), false),
                (person(1), true),
            ] {
                for variant in [0, 1] {
                    assert_eq!(drawn_npc_motion(look, mounted, own, Some(variant)), own);
                }
            }
        }
    }

    #[test]
    fn an_event_model_variant_rebuilds_the_motion_set_until_0x96() {
        use crate::cutscene_actor_state::CutsceneActorState;
        use crate::ffxi_actor_render::{ActorSubject, LoadActorRequest};
        use bevy::ecs::message::Messages;
        use kuluu_snapshot::EventActorFlag;
        let look = EntityLook::Equipped {
            face: 0,
            race: 1,
            head: 0,
            body: 8,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        let Some((mut app, _)) = pc_dispatch_app("pc-event-variant", look) else {
            return;
        };
        app.init_resource::<CutsceneActorState>();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities[0]
            .char_flags
            .npc_motion = true;
        let requested = |app: &mut App| -> Vec<bool> {
            app.update();
            app.world_mut().resource_mut::<SceneState>().dirty = false;
            app.world_mut()
                .resource_mut::<Messages<LoadActorRequest>>()
                .drain()
                .filter_map(|request| match request.subject {
                    ActorSubject::Pc { npc_motion, .. } => Some(npc_motion),
                    _ => None,
                })
                .collect()
        };
        let model_mode = |app: &mut App, set: bool| {
            app.world_mut()
                .resource_mut::<CutsceneActorState>()
                .assign_event_flag(1, EventActorFlag::ModelMode, set);
        };
        assert_eq!(requested(&mut app), [true]);
        model_mode(&mut app, true);
        assert_eq!(requested(&mut app), [false], "0x95 variant 0");
        model_mode(&mut app, true);
        assert!(requested(&mut app).is_empty(), "0x95 variant 0 again");
        model_mode(&mut app, false);
        assert_eq!(requested(&mut app), [true], "0x96");
        model_mode(&mut app, true);
        assert_eq!(requested(&mut app), [false]);
        app.world_mut().resource_mut::<CutsceneActorState>().clear();
        assert!(requested(&mut app).is_empty(), "the event end keeps it");
    }

    #[test]
    fn mount_dat_id_maps_the_block_from_index_one() {
        /// Verified against the retail DAT 2026-08-04 by dumping each file's
        /// skeleton chunk: the block is MOUNTTYPE-ordered from QUEST_RAPTOR.
        /// The base stays literal here: it is the dump's second source, not
        /// the resolver's own const.
        const MOUNT_BLOCK_BASE_PINNED: u32 = 0x0001_9131;
        assert_eq!(
            mount_dat_id(1),
            MOUNT_BLOCK_BASE_PINNED,
            "MOUNT_QUEST_RAPTOR (wyve)"
        );
        assert_eq!(mount_dat_id(3), 0x0001_9133); // MOUNT_TIGER, "tige"
        assert_eq!(mount_dat_id(17), 0x0001_9141); // MOUNT_HIPPOGRYPH, "kiri"

        // A mount status with index 0 loads the first file, as the reference does.
        assert_eq!(mount_dat_id(0), MOUNT_BLOCK_BASE_PINNED);
    }

    #[test]
    fn a_mounted_rider_keeps_armour_and_the_main_weapon() {
        assert_eq!(MOUNTED_OMITTED_SLOTS, [7, 8]);
        for slot in [1u8, 2, 3, 4, 5, EQUIP_SLOT_MAIN] {
            assert!(
                !MOUNTED_OMITTED_SLOTS.contains(&slot),
                "slot {slot} must still render while mounted"
            );
        }
    }

    #[test]
    fn npc_forms_keep_existing_dispatch_and_scope_authored_composition() {
        use crate::ffxi_actor_render::ActorSubject;
        for look in [
            EntityLook::Standard { modelid: 1977 },
            EntityLook::Appearance { modelid: 1977 },
        ] {
            assert!(matches!(
                resolve_npc_appearance(look, 2, Some(60)),
                Some((
                    1977,
                    ActorSubject::Npc {
                        file_id: 52272,
                        graph_size: 2,
                        scale_percent: Some(60),
                    }
                ))
            ));
        }
        assert!(matches!(
            resolve_npc_appearance(
                EntityLook::InitializedAppearance { modelid: 1977 },
                2,
                Some(60)
            ),
            Some((
                1977,
                ActorSubject::InitializedNpc {
                    appearance_file_id: 52272,
                    graph_size: 2,
                    scale_percent: Some(60),
                }
            ))
        ));
    }

    #[test]
    fn model_0_is_a_body_for_a_standard_look_only() {
        use crate::ffxi_actor_render::ActorSubject;
        assert!(matches!(
            resolve_npc_appearance(EntityLook::Standard { modelid: 0 }, 0, None),
            Some((0, ActorSubject::Npc { file_id: 1300, .. }))
        ));
        for look in [
            EntityLook::Appearance { modelid: 0 },
            EntityLook::InitializedAppearance { modelid: 0 },
        ] {
            assert!(resolve_npc_appearance(look, 0, None).is_none(), "{look:?}");
        }
    }

    /// A monster model whose `init` or `spop` sets the model id draws as the target model; a model with no such
    /// stage, or whose slot-0 face belongs to a PC look (1012), draws as itself.
    #[test]
    fn monster_model_redirects_follow_the_dat_stage() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        for (model, target) in [
            (1620, 1600),
            (1615, 1601),
            (1564, 1554),
            (1600, 1600),
            (1012, 1012),
        ] {
            assert_eq!(redirected_model(&root, model, &[]), target, "model {model}");
        }
    }

    /// Mhaura Laughing Bison ferry sign (modelid 1315): a prop NPC whose DAT
    /// must pass the dispatch gate and load as an NPC model.
    #[test]
    fn mhaura_ferry_sign_look_resolves_to_a_loadable_prop_model() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let (modelid, subject) =
            resolve_npc_appearance(EntityLook::Standard { modelid: 1315 }, 0, None)
                .expect("sign look resolves");
        assert_eq!(modelid, 1315);
        let crate::ffxi_actor_render::ActorSubject::Npc { file_id, .. } = subject else {
            panic!("sign resolves to a standalone NPC subject");
        };
        assert_eq!(file_id, 2615);
        assert!(
            crate::dat_vos2::dat_has_skinned_mesh(&root, file_id),
            "sign DAT passes the skinned-mesh dispatch gate"
        );
        let loaded = crate::ffxi_actor_render::load_npc(&root, file_id).expect("sign DAT loads");
        assert!(
            loaded
                .skel_meshes
                .iter()
                .flat_map(|part| &part.meshes)
                .any(|buffer| buffer.texture_name.trim_end().ends_with("kanban")),
            "sign DAT carries the board mesh"
        );
    }

    #[test]
    fn npc_dat_id_bucket_lower_edges() {
        assert_eq!(npc_dat_id(0), 1300);
        assert_eq!(npc_dat_id(1500), 51795);
        assert_eq!(npc_dat_id(3000), 99907);
        // The disassembly's own anchor: `(m - 3500) + 101739`.
        assert_eq!(npc_dat_id(3500), 101739);
    }

    #[test]
    fn npc_dat_id_bucket_boundary_off_by_one() {
        assert_eq!(npc_dat_id(1499), 1499 + 1300);
        assert_eq!(npc_dat_id(1500), 51795);
        assert_eq!(npc_dat_id(2999), 2999 + 50295);
        assert_eq!(npc_dat_id(3000), 99907);
        assert_eq!(npc_dat_id(3499), 3499 + 96907);
        assert_eq!(npc_dat_id(3500), 3500 + 98239);
    }

    /// The 3000-range base applies all the way to 3499: the split is at 3500,
    /// not wherever the install's registered files happen to thin out.
    #[test]
    fn npc_dat_id_keeps_the_3000_range_base_through_3499() {
        for m in [3193u16, 3194, 3300, 3499] {
            assert_eq!(npc_dat_id(m), u32::from(m) + 96907, "modelid {m}");
        }
        assert_ne!(npc_dat_id(3500), npc_dat_id(3499) + 1);
    }

    #[test]
    fn equipment_slot_extraction() {
        let f = fixture("slot-extraction");
        assert_eq!(equipment_slot_dat_id(&f.dll, 0x1000, 1), Some(7112));
        assert_eq!(equipment_slot_dat_id(&f.dll, 0x2004, 3), Some(13724));
    }

    #[test]
    fn equipment_model_retags_bare_wire_ids() {
        let f = fixture("retag");
        assert_eq!(equipment_dat_id(&f.dll, 2, 4, 3), Some(13724));

        assert_eq!(
            equipment_slot_dat_id(&f.dll, 4, 3),
            None,
            "a bare model id is slot 0: an empty slot, not a face"
        );

        assert_eq!(equipment_dat_id(&f.dll, 2, 0x2004, 3), Some(13724));

        assert_eq!(equipment_dat_id(&f.dll, 0, 4, 3), None);
        assert_eq!(equipment_dat_id(&f.dll, 9, 4, 3), None);
    }

    #[test]
    fn equipment_sentinels_return_none() {
        let f = fixture("sentinels");
        assert_eq!(equipment_slot_dat_id(&f.dll, 0x0000, 3), None);
        assert_eq!(equipment_slot_dat_id(&f.dll, 0x2004, 0), None);
        assert_eq!(equipment_slot_dat_id(&f.dll, 0x2004, 9), None);
        assert_eq!(equipment_slot_dat_id(&f.dll, 0x2000, 3), Some(13720));
        assert_eq!(
            equipment_dat_id(&f.dll, EQUIP_SLOT_RANGED, 0, 1),
            None,
            "a slot the race's row leaves empty resolves to nothing, not to a clamp"
        );
    }

    #[test]
    fn equipment_bands_partition_the_model_id_space_in_order() {
        let f = fixture("bands");
        let head = |id: u16| equipment_slot_dat_id(&f.dll, 0x1000 | id, 1);
        assert_eq!(head(0), Some(7112));
        assert_eq!(head(1), Some(7113));
        assert_eq!(head(255), Some(7367));
        assert_eq!(head(256), Some(63323));
        assert_eq!(head(319), Some(63386));
        assert_eq!(head(320), Some(71247));
        assert_eq!(head(575), Some(71502));
        assert_eq!(head(576), Some(98787));
        assert_eq!(head(607), Some(98818));
        assert_eq!(head(608), Some(102961));
        assert_eq!(head(671), Some(103024));

        // Past the last band: retail clamps to model 0 of the slot ("wrong GRP
        // number", SkeletalMeshActor.cpp SkeletalMeshActor::SetEquipModel), so
        // the head slot's base file comes back instead of a dropped body part.
        assert_eq!(head(672), Some(7112));
        assert_eq!(head(0xFFF), Some(7112));
    }

    #[test]
    fn main_hand_ids_past_the_old_hand_table_still_resolve() {
        let f = fixture("main-hand");
        let main = |id: u16| equipment_dat_id(&f.dll, EQUIP_SLOT_MAIN, id, 1);
        assert_eq!(main(0), Some(8392));
        assert_eq!(main(896), Some(107301));
        assert_eq!(main(927), Some(107332));
        assert_eq!(main(928), Some(8392), "past every band: the clamp");
    }

    #[test]
    fn face_is_zero_based_direct_index() {
        let f = fixture("face-index");
        assert_eq!(face_dat_id(&f.dll, 0, 1), Some(7080));
        assert_eq!(face_dat_id(&f.dll, 1, 1), Some(7081));
        assert_eq!(face_dat_id(&f.dll, 17, 1), Some(7097));
        // Face 8B == 15 is LSB's creation maximum.
        assert_eq!(face_dat_id(&f.dll, 15, 1), Some(7095));
        assert_eq!(
            face_dat_id(&f.dll, 0, 6),
            Some(22952),
            "Tarutaru F: the row the dll places at 22952"
        );
        assert_eq!(face_dat_id(&f.dll, 31, 6), Some(22983));
    }

    #[test]
    fn face_band_boundaries() {
        let f = fixture("face-bounds");
        // 32 face entries (0..31); index 31 is the last face file. An
        // out-of-band face clamps to face 0 the way retail does ("wrong GRP
        // number", SkeletalMeshActor.cpp SkeletalMeshActor::SetEquipModel) --
        // never a decapitated PC.
        assert_eq!(face_dat_id(&f.dll, 31, 1), Some(7111));
        assert_eq!(face_dat_id(&f.dll, 32, 1), Some(7080));
        assert_eq!(face_dat_id(&f.dll, 255, 6), Some(22952));
        assert_eq!(
            face_dat_id(&f.dll, 0, 0),
            None,
            "invalid races reject; a race with no face row is nothing, not a clamp"
        );
        assert_eq!(face_dat_id(&f.dll, 0, 9), None);
        assert_eq!(face_dat_id(&f.dll, 0, 3), None);
    }
}
