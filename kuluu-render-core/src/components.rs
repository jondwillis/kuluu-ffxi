use bevy::prelude::*;
use kuluu_snapshot::{EntityKind, EntityLook};

#[derive(Component, Debug, Clone, Copy)]
pub struct WorldEntity {
    pub id: u32,
    pub act_index: u16,
    pub kind: EntityKind,
}

/// The displayed actor origin in world space, separate from authoritative movement coordinates.
/// Presentation providers remove this component when they relinquish ownership.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ActorVisualPosition(pub Vec3);

impl ActorVisualPosition {
    /// Substitutes placement while preserving authored orientation and scale.
    pub fn transform(self, base: &Transform) -> Transform {
        Transform {
            translation: self.0,
            ..*base
        }
    }

    /// Offset for visual children whose parent retains the authoritative origin.
    pub fn local_offset(self, parent: &Transform) -> Vec3 {
        parent.compute_affine().inverse().transform_point3(self.0)
    }
}

#[derive(Component, Debug, Clone, Copy)]
pub struct IsSelf;

/// The root transform of this entity is posed from a path of its own model, such as a ship's.
/// The scene sync, motion prediction and floor snapping leave it alone. They run before the pose is
/// written, and effects read the transform in between, so a snapped one puts a ship's effects off
/// its hull.
#[derive(Component, Debug, Clone, Copy)]
pub struct PathPosed;

#[derive(Component, Debug, Clone, Copy)]
pub struct InGameEntity;

/// On an entity currently riding a mount, or still playing its dismount routine, whose body its
/// animation lifts clear of the ground the entity Transform still sits on. Anything anchored off that
/// Transform has to answer for the difference — see [`kuluu_render_world::camera::nameplate_anchor`].
#[derive(Component, Debug, Clone, Copy)]
pub struct MountedRider;

/// On a wire entity whose look changed to a model with no body. The reference then draws neither
/// a body nor a nameplate
/// (docs/curator-costume-rename-paired-observations-survey-b64a-w77-20261227.json).
#[derive(Component, Debug, Clone, Copy)]
pub struct BodylessLook;

#[derive(Component, Debug, Clone, Copy)]
pub struct Nameplate {
    pub entity_id: u32,
    pub kind: EntityKind,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct HpIndicator;

/// Which MMB submesh a zone-geometry mesh entity came from. Attached by
/// `dat_mmb` at spawn; read by the `hud::mesh_debug` hover panel.
#[derive(Component, Debug, Clone)]
pub struct MmbDebugInfo {
    pub file_id: u32,

    pub chunk_idx: usize,

    pub sub_index: usize,

    pub asset_name: String,

    pub variant_name: String,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LookComp(pub EntityLook);

/// The look the server gave an actor whose [`LookComp`] draws another one, such as another
/// player under PC Armor Display Static. An actor without it draws the server's look.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplacedLook(pub EntityLook);

impl ReplacedLook {
    /// The server's look that `drawn` came from.
    pub fn source(replaced: Option<&Self>, drawn: &LookComp) -> EntityLook {
        replaced.map_or(drawn.0, |replaced| replaced.0)
    }
}

/// The look a model was loaded for, plus whether it was loaded in its mounted
/// form. Mounting swaps in a whole extra animation DAT, so it re-keys the model
/// exactly like a gear change does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntityModel {
    pub npc_motion: bool,
    pub look: EntityLook,
    pub mounted: bool,
    /// Part of the signature because it selects which of the model's authored
    /// CIB scales the prepared mesh is built at, so a server-side size change
    /// has to re-dispatch the load the way a look change does.
    pub graph_size: u8,
    /// A running event's model scale percent, which replaces the
    /// `graph_size` scale on a PC or NPC model.
    pub scale_percent: Option<u16>,
}

/// The mount whose model is currently loaded onto a mount actor entity. Memoises
/// the dispatch the way [`EntityModel`] does for looks: a rider can swap mounts
/// without the entity ever going away.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MountModel(pub kuluu_snapshot::Mount);

/// Optional enhanced arrival reveal, owned by `EnhancedActorArrivalPlugin`.
#[derive(Component, Debug, Clone)]
pub struct MorphIn {
    pub elapsed: f32,
    pub actor_root: Entity,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct CameraOccluder;

/// The triangle list of a mesh that the camera tests, when that is only part of the drawn mesh.
/// It indexes the mesh's own vertices.
#[derive(Component, Debug, Clone)]
pub struct CameraFaces(pub std::sync::Arc<[u32]>);

/// Fixed-tick render-position history that smooths self movement between
/// FixedUpdate ticks. `apply_self_prediction_system` writes the authoritative
/// per-tick render position into `CurrRenderPos` (shifting the displaced value
/// into `PrevRenderPos`) instead of mutating Transform directly.
/// `interpolate_self_transform_system` runs every render frame and lerps
/// Transform.translation between the two using `Time<Fixed>::overstep_fraction`,
/// so the camera (which reads Transform) does not see the 60Hz-quantized wobble
/// that shakes the world as you walk up stairs.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct PrevRenderPos(pub Vec3);

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct CurrRenderPos(pub Vec3);

/// A model root hidden by a running cutscene's ActorHide cue (ffxi-event/src/cue.rs).
/// Distance-culling and the entity sync respect it the way they already respect
/// server-invisible entities, so an in-range hide is not re-shown on the next cull
/// pass; release_cutscene_actors removes it at CutsceneEnded.
#[derive(Component, Debug, Default)]
pub struct CutsceneHidden;

/// On a wire entity whose model the running event hides or has not shown yet, as the entity
/// table held it before the frame's event cues. It mirrors the reference actor state byte
/// +0xb2 bit 0x2 (pinned build 4cb22de1): the event pass of a frame reads that bit before the
/// same frame's model update applies a 0x4E show. A generator start on such an actor is refused
/// (docs/event-haze-start-page-paired-implement-084c-w744-20261226.json).
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EventModelHidden;

/// Server ids of the actors that take part in the running event, which the
/// distance cull does not hide: an event stages them away from the player's
/// place (docs/event-distant-participant-actors-20261225.json).
/// `EventOtherPcPlugin` of kuluu-render-actors writes it; empty outside an event.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct DistanceCullExempt(pub std::collections::BTreeSet<u32>);

/// The per-actor fields event opcodes 0xAE subs 1 to 8 and 0xD8 write. An actor without it holds the
/// default; the fields go with the actor entity. Nothing draws from them yet.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventActorFields {
    pub name_colour: u16,
    pub motion_tag: Option<kuluu_snapshot::FourCc>,
    pub word_20c: u32,
    /// Server id of the actor whose motion frames this one follows.
    pub leader: Option<u32>,
    /// The model rotation opcode 0xD8 wrote, about x, y and z, in 4096ths of a turn.
    pub rotation: [i32; 3],
}

impl Default for EventActorFields {
    fn default() -> Self {
        Self {
            name_colour: kuluu_snapshot::DEFAULT_EVENT_NAME_COLOUR,
            motion_tag: None,
            word_20c: 0,
            leader: None,
            rotation: [0; 3],
        }
    }
}
