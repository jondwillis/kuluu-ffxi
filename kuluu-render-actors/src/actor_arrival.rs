//! Arrival presentation for published actor looks.
//!
//! [`ActorArrivalPlugins`] holds two exclusive owners of the arrival effect:
//!
//! * [`BaselineActorFadePlugin`] presents the observed whole-actor composite fade.
//! * [`EnhancedActorArrivalPlugin`] presents the optional dissolve reveal ([`MorphIn`]).
//!
//! Each [`ActorLookPublished`] starts the effect of one owner and cancels the previous effect
//! on that wire entity. The enhanced owner takes publications only while it is present and
//! `enhanced_actor_arrival` is set. Otherwise the baseline owner takes them. Without either
//! plugin, a published look draws opaque from its first frame.
//!
//! [`BaselineActorFadePlugin`] also presents departure fades ([`WholeActorFadeKind::Departure`])
//! through the same composite. [`crate::corpse_fade`] starts them on mob corpses.
//!
//! # Baseline composite approximation
//!
//! The reference renders the opaque actor into an intermediate target. It composites that image
//! once per frame with source-alpha blending, at composite vertex alpha 8, 16, .. 120 on 15
//! consecutive frames at 30 FPS. The next frame draws the actor directly and opaquely.
//!
//! This renderer has no per-actor intermediate target. It approximates the composite with a
//! per-actor depth prepass in the sorted transparent phase:
//!
//! 1. A depth-only sibling of each part writes the actor's nearest surface into scene depth.
//! 2. Each part then draws blended, and only its nearest surface passes the depth test.
//!
//! A render-world pass pins every draw of one actor to the actor's anchor distance, with depth
//! draws first. The result matches one composite of the opaque image for each covered pixel.
//! Known differences:
//!
//! * The actor's depth enters scene depth during the ramp. Later transparent draws test
//!   against it.
//! * Other transparent draws order against the actor as one unit at its anchor distance.
//! * Coplanar surfaces of the same actor can blend twice where both pass the depth test.
//!
//! An outlined actor ([`crate::actor_outline`]) does not blend. The reference puts an opaque copy
//! of the reduced image under its composite, so its body stays solid until its alpha is zero. Its
//! parts keep the opaque material during the fade, and the outline pass applies the alpha.

use std::collections::{HashMap, HashSet};

use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::core_pipeline::core_3d::{Transparent3d, TransparentSortingInfo3d};
use bevy::ecs::lifecycle::Discard;
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use bevy::render::render_phase::{sort_phase_system, ViewSortedRenderPhases};
use bevy::render::sync_world::MainEntity;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};

use crate::actor_outline::OutlinedActors;
use crate::actor_visibility::ActorVisibility;
use crate::event_full_alpha::EventFullAlpha;
use crate::ffxi_actor_render::{
    finish_actor_reveal, poll_load_actor_tasks, tick_morph_in, ActorLookPublished, CutsceneOpacity,
    FfxiActorMeshChild, FfxiRenderActor, FfxiRenderRoot,
};
use crate::routine_colour::{RoutineActorColour, RoutineColourSystems};
use kuluu_render_core::components::{IsSelf, MorphIn};
use kuluu_render_core::element_sort::{
    ACTOR_COMPOSITE_SORT_BIAS, HIDDEN_BODY_SHADOW_SORT_BIAS, HIDDEN_BODY_SORT_BIAS,
};
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::graphics_settings::GraphicsSettings;
use kuluu_render_core::zone_arrival::ZoneArrivalState;
use kuluu_render_gfx::graphics::enhanced::{EnhancedGraphicsOwners, EnhancedLever};
use kuluu_render_gfx::skinned_ffxi_material::{
    BodyTextures, FadeAlpha, FfxiInstanceSlot, FfxiSkinRegistry, FfxiSkinnedMaterial,
    FfxiSkinnedMaterialCache,
};

/// Frames per second of the observed composite ramp.
const COMPOSITE_FRAME_RATE: f32 = 30.0;
/// Composite frames before the actor draws directly.
const COMPOSITE_FRAMES: u32 = 15;
/// Composite vertex alpha added on each frame.
const COMPOSITE_ALPHA_STEP: u32 = 8;
/// Absorbs float error in accumulated frame deltas at exact frame boundaries.
const FRAME_EPSILON: f32 = 1e-3;
/// Sort distance that places an actor's depth draws before its colour draws. It stays above
/// the f32 resolution at `ACTOR_COMPOSITE_SORT_BIAS` (about 1e-3).
const DEPTH_FIRST_BIAS: f32 = -1e-2;

/// Registers both arrival owners. Omit a member to remove that owner.
pub struct ActorArrivalPlugins;

impl PluginGroup for ActorArrivalPlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        bevy::app::PluginGroupBuilder::start::<Self>()
            .add(BaselineActorFadePlugin)
            .add(EnhancedActorArrivalPlugin)
    }
}

/// Arrival systems. They run after look publication in the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ActorArrivalSystems;

fn configure_arrival_set(app: &mut App) {
    app.add_message::<ActorLookPublished>()
        .configure_sets(Update, ActorArrivalSystems.after(poll_load_actor_tasks));
}

/// True when [`EnhancedActorArrivalPlugin`] is registered and the setting selects it.
fn enhanced_selected(
    owners: Option<&EnhancedGraphicsOwners>,
    settings: Option<&GraphicsSettings>,
) -> bool {
    EnhancedGraphicsOwners::selects_enhanced_arrival(owners, settings)
}

/// The composite vertex alpha for a fade `elapsed` seconds after publication. `None` after
/// the last composite frame, when the actor draws directly.
pub fn composite_vertex_alpha(elapsed: f32) -> Option<u8> {
    let frame = (elapsed.max(0.0) * COMPOSITE_FRAME_RATE + FRAME_EPSILON).floor() as u32;
    (frame < COMPOSITE_FRAMES).then(|| (COMPOSITE_ALPHA_STEP * (frame + 1)) as u8)
}

/// The shader gain for a composite vertex alpha. The composite stage doubles it (MODULATE2X).
pub fn composite_gain(vertex_alpha: u8) -> f32 {
    2.0 * f32::from(vertex_alpha) / 255.0
}

/// Baseline whole-actor composite fade.
pub struct BaselineActorFadePlugin;

impl Plugin for BaselineActorFadePlugin {
    fn build(&self, app: &mut App) {
        configure_arrival_set(app);
        app.configure_sets(Update, ActorArrivalSystems.after(RoutineColourSystems));
        app.add_observer(begin_whole_actor_fade)
            .add_observer(end_whole_actor_fade)
            .add_systems(
                Update,
                // Running fades advance before publications replace them. A fade started
                // this frame is not ticked, so the publication frame presents the first
                // composite alpha.
                (
                    tick_whole_actor_fade,
                    // Deferred inserts apply in order, so the carrier fade of a routine colour or
                    // translucent decision goes first and a publication's fade replaces it.
                    start_routine_colour_fade,
                    withhold_arriving_self,
                    start_whole_actor_fade,
                )
                    .chain_ignore_deferred()
                    .in_set(ActorArrivalSystems),
            );
        let Some(render) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render
            .init_resource::<WholeActorFadeSortKeys>()
            .add_systems(ExtractSchedule, extract_whole_actor_fade_sort_keys)
            .add_systems(
                Render,
                pin_whole_actor_fade_sort
                    .in_set(RenderSystems::PhaseSort)
                    .before(sort_phase_system::<Transparent3d>),
            );
    }
}

/// A running baseline fade on a wire entity. Removal or replacement restores the parts.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct WholeActorFade {
    pub elapsed: f32,
    pub actor_root: Entity,
    pub kind: WholeActorFadeKind,
}

/// The opacity curve of a [`WholeActorFade`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WholeActorFadeKind {
    /// The composite ramp in, after a look publication. The fade removes itself when the
    /// actor draws directly.
    Arrival,
    /// A linear ramp out over [`CORPSE_FADE_SECS`]. The faded actor then stays invisible
    /// until its owner removes the fade or the actor.
    Departure,
    /// A linear ramp out over `frames` routine frames, as a routine's actor fade stage
    /// authors it. The faded actor then stays invisible like a finished [`Self::Departure`].
    /// [`crate::mount_departure`] starts it on a departing mount.
    Dismissal { frames: u32 },
    /// No ramp of its own. It carries a [`RoutineActorColour`] to the draw and ends with it.
    Routine,
    /// An arrival while the zone arrival withholds it
    /// ([`ZoneArrivalState::withholds_self`], [`ZoneArrivalState::withholds_others`]). The actor
    /// draws nothing; on release the fade restarts as [`Self::Arrival`].
    Withheld,
}

pub use crate::despawn_sequence::CORPSE_FADE_SECS;
/// Composite gain of a finished departure. The shader treats zero gain as opaque, so the
/// invisible actor keeps the smallest positive gain.
pub(crate) const DEPARTED_GAIN: f32 = f32::MIN_POSITIVE;

impl WholeActorFade {
    /// The composite gain for this fade, or `None` when the actor draws directly again.
    fn gain(&self) -> Option<f32> {
        match self.kind {
            WholeActorFadeKind::Arrival => composite_vertex_alpha(self.elapsed).map(composite_gain),
            WholeActorFadeKind::Departure => {
                Some((1.0 - self.elapsed.max(0.0) / CORPSE_FADE_SECS).max(DEPARTED_GAIN))
            }
            WholeActorFadeKind::Dismissal { frames } => {
                let secs = frames as f32 / ROUTINE_FPS;
                let left = if self.elapsed + FRAME_EPSILON / ROUTINE_FPS < secs {
                    1.0 - self.elapsed.max(0.0) / secs
                } else {
                    0.0
                };
                Some(left.max(DEPARTED_GAIN))
            }
            WholeActorFadeKind::Routine => Some(1.0),
            WholeActorFadeKind::Withheld => Some(DEPARTED_GAIN),
        }
    }

    /// The gain of this fade with the actor's routine colour and visibility alphas multiplied in.
    fn composed_gain(
        &self,
        colour: Option<&RoutineActorColour>,
        visibility: Option<&ActorVisibility>,
    ) -> Option<FadeAlpha> {
        let routine = colour.map(RoutineActorColour::fade_alpha);
        let translucent = visibility
            .filter(|v| v.translucent())
            .map(|v| v.body_fade());
        let own = self.gain().map(FadeAlpha::same);
        if own.is_none() && routine.is_none() && translucent.is_none() {
            return None;
        }
        let gain = own.unwrap_or(FadeAlpha::OPAQUE)
            * routine.unwrap_or(FadeAlpha::OPAQUE)
            * translucent.unwrap_or(FadeAlpha::OPAQUE);
        Some(FadeAlpha {
            stored_bytes: gain.stored_bytes.max(DEPARTED_GAIN),
            linear_light: gain.linear_light.max(DEPARTED_GAIN),
        })
    }

    /// A departure or dismissal fade that has reached zero opacity.
    fn departed(&self) -> bool {
        match self.kind {
            WholeActorFadeKind::Departure => self.elapsed >= CORPSE_FADE_SECS,
            WholeActorFadeKind::Dismissal { frames } => {
                self.elapsed + FRAME_EPSILON / ROUTINE_FPS >= frames as f32 / ROUTINE_FPS
            }
            _ => false,
        }
    }
}

/// The parts of the actor colour alpha that apply this frame. [`EventFullAlpha`] drops them all;
/// the RGB bytes of the colour still tint the body.
#[derive(Clone, Copy)]
struct ColourAlphas<'a> {
    colour: Option<&'a RoutineActorColour>,
    visibility: Option<&'a ActorVisibility>,
    event: Option<&'a CutsceneOpacity>,
}

impl<'a> ColourAlphas<'a> {
    fn read(
        colour: Option<&'a RoutineActorColour>,
        visibility: Option<&'a ActorVisibility>,
        event: Option<&'a CutsceneOpacity>,
        full: bool,
    ) -> Self {
        Self {
            colour: colour.filter(|_| !full),
            visibility: visibility.filter(|_| !full),
            event: event.filter(|_| !full),
        }
    }
}

/// Whether an actor's body draws nothing: a finished departure or dismissal, a withheld arrival,
/// or a routine colour or event opacity at alpha 0. The reference keeps these alphas in the one
/// actor colour and skips the whole body draw at 0, so nothing writes depth and no ground shadow
/// is requested (docs/charts/config-hidden-body-shadow.md#shadow-of-a-body-over-the-model-limit).
pub fn body_draws_nothing(
    fade: Option<&WholeActorFade>,
    colour: Option<&RoutineActorColour>,
    event: Option<&CutsceneOpacity>,
) -> bool {
    fade.is_some_and(|fade| fade.departed() || fade.kind == WholeActorFadeKind::Withheld)
        || colour.is_some_and(RoutineActorColour::hides_body)
        || event.is_some_and(|event| event.hides_body())
}

/// A part that draws into the composite of its actor.
#[derive(Component, Debug)]
pub struct WholeActorFadePart {
    /// The part keeps the opaque material, because its actor is outlined.
    solid: bool,
}

/// The depth-only sibling of a [`WholeActorFadePart`], spawned as its child.
#[derive(Component, Debug)]
pub struct WholeActorFadeDepth;

/// Transparent sort anchor of a composite draw.
#[derive(Component, Debug, Clone, Copy)]
struct WholeActorFadeSort {
    anchor: Entity,
    depth: bool,
}

/// A ground shadow that draws after the translucent body of the actor at `actor_root`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiddenBodyShadow {
    pub actor_root: Entity,
}

/// A part whose camera-driven self fade draws through a depth sibling.
#[derive(Component, Debug)]
pub struct SelfFadeComposite;

/// The depth-only sibling of a [`SelfFadeComposite`] part, spawned as its child.
#[derive(Component, Debug)]
pub struct SelfFadeDepth;

/// Gives a blended part a depth-only sibling so that only its nearest surface shows.
/// The caller owns the part's blended material and removes the composite with
/// [`end_self_fade_composite`].
pub(crate) fn begin_self_fade_composite(
    commands: &mut Commands,
    part: Entity,
    anchor: Entity,
    mesh: Handle<Mesh>,
    depth: Handle<FfxiSkinnedMaterial>,
    slot: u32,
    layers: Option<&RenderLayers>,
) {
    commands.entity(part).insert((
        SelfFadeComposite,
        WholeActorFadeSort {
            anchor,
            depth: false,
        },
    ));
    let mut sibling = commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(depth),
        MeshTag::new(slot),
        Transform::IDENTITY,
        NotShadowCaster,
        NoFrustumCulling,
        SelfFadeDepth,
        WholeActorFadeSort {
            anchor,
            depth: true,
        },
        ChildOf(part),
    ));
    if let Some(layers) = layers {
        sibling.insert(layers.clone());
    }
}

/// Removes the composite that [`begin_self_fade_composite`] gave `part`.
pub(crate) fn end_self_fade_composite(
    commands: &mut Commands,
    part: Entity,
    arrival_composite: bool,
    siblings: impl IntoIterator<Item = Entity>,
) {
    let mut entity = commands.entity(part);
    entity.try_remove::<SelfFadeComposite>();
    // A running arrival fade owns the sort anchor until it ends.
    if !arrival_composite {
        entity.try_remove::<WholeActorFadeSort>();
    }
    for sibling in siblings {
        commands.entity(sibling).try_despawn();
    }
}

fn start_whole_actor_fade(
    mut commands: Commands,
    mut published: MessageReader<ActorLookPublished>,
    owners: Option<Res<EnhancedGraphicsOwners>>,
    settings: Option<Res<GraphicsSettings>>,
    arrival: Option<Res<ZoneArrivalState>>,
    fading: Query<(), With<WholeActorFade>>,
    selves: Query<(), With<IsSelf>>,
) {
    let baseline = !enhanced_selected(owners.as_deref(), settings.as_deref());
    let withhold_self = arrival.as_ref().is_some_and(|state| state.withholds_self());
    let withhold_others = arrival
        .as_ref()
        .is_some_and(|state| state.withholds_others());
    for look in published.read() {
        // A rider that only mounts or dismounts stays opaque. A fade already
        // in progress restarts, because its parts belonged to the old root.
        if look.seat_change_only && !fading.contains(look.wire_entity) {
            continue;
        }
        let mut wire = commands.entity(look.wire_entity);
        wire.try_remove::<WholeActorFade>();
        if baseline {
            let is_self = selves.contains(look.wire_entity);
            let kind = if (is_self && withhold_self) || (!is_self && withhold_others) {
                WholeActorFadeKind::Withheld
            } else {
                WholeActorFadeKind::Arrival
            };
            wire.try_insert(WholeActorFade {
                elapsed: 0.0,
                actor_root: look.actor_root,
                kind,
            });
        }
    }
}

/// Withholds the own character whose draw did not start withheld. A look published before the
/// wire entity was tagged as self starts an ordinary arrival, and a model kept across the zone
/// change has no fade. Both would show in the first world frames. During Loading a kept model
/// stays until Streaming, so it does not vanish while the overlay is still fading out. A model
/// that finished its arrival before the zone-in event hid it is withheld too, so that it fades
/// in again after the event.
fn withhold_arriving_self(
    mut commands: Commands,
    owners: Option<Res<EnhancedGraphicsOwners>>,
    settings: Option<Res<GraphicsSettings>>,
    arrival: Option<Res<ZoneArrivalState>>,
    selves: Query<(Entity, &FfxiRenderRoot, Option<&WholeActorFade>), With<IsSelf>>,
    children: Query<&Children>,
    parts: Query<(), (With<FfxiActorMeshChild>, With<FfxiInstanceSlot>)>,
) {
    let Some(arrival) = arrival.filter(|state| state.withholds_self()) else {
        return;
    };
    if enhanced_selected(owners.as_deref(), settings.as_deref()) {
        return;
    }
    for (wire, root, fade) in &selves {
        let replace = match fade.map(|fade| fade.kind) {
            Some(WholeActorFadeKind::Arrival | WholeActorFadeKind::Routine) => true,
            None => arrival.is_streaming() || arrival.event_withholds_self(),
            Some(
                WholeActorFadeKind::Withheld
                | WholeActorFadeKind::Departure
                | WholeActorFadeKind::Dismissal { .. },
            ) => false,
        };
        let has_parts = children
            .get(root.0)
            .is_ok_and(|kids| kids.iter().any(|kid| parts.contains(kid)));
        if replace && has_parts {
            commands.entity(wire).insert(WholeActorFade {
                elapsed: 0.0,
                actor_root: root.0,
                kind: WholeActorFadeKind::Withheld,
            });
        }
    }
}

/// The ambient multiplier of the body for this routine colour, or one without a colour.
fn routine_ambient_tint(colour: Option<&RoutineActorColour>) -> Vec3 {
    colour.map_or(Vec3::ONE, RoutineActorColour::ambient_multiplier)
}

/// Gives an actor with a routine colour or a translucent visibility a fade to carry it, once its
/// parts exist.
fn start_routine_colour_fade(
    mut commands: Commands,
    actors: Query<
        (
            Entity,
            &FfxiRenderRoot,
            Option<&RoutineActorColour>,
            Option<&ActorVisibility>,
        ),
        Without<WholeActorFade>,
    >,
    children: Query<&Children>,
    parts: Query<(), (With<FfxiActorMeshChild>, With<FfxiInstanceSlot>)>,
) {
    for (wire, root, colour, visibility) in &actors {
        let coloured = colour.is_some_and(|colour| !colour.settled_unchanged());
        if !coloured && !visibility.is_some_and(|v| v.translucent()) {
            continue;
        }
        let has_parts = children
            .get(root.0)
            .is_ok_and(|kids| kids.iter().any(|kid| parts.contains(kid)));
        if has_parts {
            commands.entity(wire).insert(WholeActorFade {
                elapsed: 0.0,
                actor_root: root.0,
                kind: WholeActorFadeKind::Routine,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn begin_whole_actor_fade(
    trigger: On<Insert<WholeActorFade>>,
    mut commands: Commands,
    fades: Query<(
        &WholeActorFade,
        Option<&RoutineActorColour>,
        Option<&ActorVisibility>,
        Option<&CutsceneOpacity>,
        Has<EventFullAlpha>,
    )>,
    children: Query<&Children>,
    parts: Query<
        (
            &FfxiInstanceSlot,
            &Mesh3d,
            &MeshMaterial3d<FfxiSkinnedMaterial>,
        ),
        With<FfxiActorMeshChild>,
    >,
    mut registry: ResMut<FfxiSkinRegistry>,
    mut material_cache: ResMut<FfxiSkinnedMaterialCache>,
    mut materials: ResMut<Assets<FfxiSkinnedMaterial>>,
    outlined: OutlinedActors,
) {
    let Ok((fade, colour, visibility, event, full)) = fades.get(trigger.event().event_target())
    else {
        return;
    };
    let alphas = ColourAlphas::read(colour, visibility, event, full);
    let gain = fade
        .composed_gain(alphas.colour, alphas.visibility)
        .unwrap_or(FadeAlpha::same(0.0));
    let departed = body_draws_nothing(Some(fade), alphas.colour, alphas.event);
    let solid = !departed && outlined.contains(fade.actor_root);
    let tint = routine_ambient_tint(colour);
    let Ok(root_children) = children.get(fade.actor_root) else {
        return;
    };
    for &part in root_children {
        let Ok((slot, mesh, material)) = parts.get(part) else {
            continue;
        };
        let textures = materials
            .get(&material.0)
            .map(BodyTextures::of)
            .unwrap_or_default();
        registry.set_instance_composite_gain(slot.0, gain);
        registry.set_instance_ambient_tint(slot.0, tint);
        let body = material_cache.get_for_phase(textures.clone(), !solid, &mut materials);
        commands
            .entity(part)
            .insert((MeshMaterial3d(body), WholeActorFadePart { solid }));
        if solid {
            continue;
        }
        let depth = material_cache.get_depth_only(textures, &mut materials);
        commands.entity(part).insert(WholeActorFadeSort {
            anchor: fade.actor_root,
            depth: false,
        });
        // An invisible actor needs no depth draw.
        if departed {
            continue;
        }
        // The sibling shares the part's instance record through its tag. It carries no
        // FfxiInstanceSlot, so its despawn leaves the part's slot allocated.
        commands.spawn((
            Mesh3d(mesh.0.clone()),
            MeshMaterial3d(depth),
            MeshTag::new(slot.0),
            Transform::IDENTITY,
            NotShadowCaster,
            NoFrustumCulling,
            WholeActorFadeDepth,
            WholeActorFadeSort {
                anchor: fade.actor_root,
                depth: true,
            },
            ChildOf(part),
        ));
    }
}

#[allow(clippy::type_complexity)]
fn tick_whole_actor_fade(
    time: Res<Time>,
    arrival: Option<Res<ZoneArrivalState>>,
    mut commands: Commands,
    mut fades: Query<(
        Entity,
        &mut WholeActorFade,
        Option<&RoutineActorColour>,
        Option<&ActorVisibility>,
        Option<&CutsceneOpacity>,
        Has<EventFullAlpha>,
    )>,
    children: Query<&Children>,
    parts: Query<(
        &FfxiInstanceSlot,
        &WholeActorFadePart,
        Option<&RenderLayers>,
    )>,
    depth_layers: Query<Option<&RenderLayers>, With<WholeActorFadeDepth>>,
    mut registry: ResMut<FfxiSkinRegistry>,
    selves: Query<(), With<IsSelf>>,
    mut published: MessageReader<ActorLookPublished>,
    outlined: OutlinedActors,
) {
    let republished: Vec<Entity> = published.read().map(|look| look.wire_entity).collect();
    for (wire, mut fade, colour, visibility, event, full) in &mut fades {
        let Ok(root_children) = children.get(fade.actor_root) else {
            // A publication this frame replaces the fade. Removing it here could land
            // before the replacement reads it and drop a seat change's restart.
            if !republished.contains(&wire) {
                commands.entity(wire).remove::<WholeActorFade>();
            }
            continue;
        };
        // A released self restarts as an ordinary arrival. The replacement restores the parts
        // and gives them their depth siblings again.
        let still_withheld = arrival.as_ref().is_some_and(|state| {
            if selves.contains(wire) {
                state.withholds_self()
            } else {
                state.withholds_others()
            }
        });
        if fade.kind == WholeActorFadeKind::Withheld && !still_withheld {
            commands.entity(wire).insert(WholeActorFade {
                elapsed: 0.0,
                actor_root: fade.actor_root,
                kind: WholeActorFadeKind::Arrival,
            });
            continue;
        }
        // The colour can change while the departure has finished, so only the ramp stops.
        // An arriving actor waits unseen under the zone loading overlay, then ramps in once the
        // world shows.
        let held = fade.kind == WholeActorFadeKind::Arrival
            && arrival.as_ref().is_some_and(|state| state.is_loading());
        if !fade.departed() && !held {
            fade.elapsed += time.delta_secs();
        }
        let translucent = visibility.is_some_and(|v| v.translucent());
        let unchanged = colour.is_none_or(RoutineActorColour::settled_unchanged);
        if fade.kind == WholeActorFadeKind::Routine && unchanged && !translucent {
            commands.entity(wire).remove::<WholeActorFade>();
            continue;
        }
        let alphas = ColourAlphas::read(colour, visibility, event, full);
        let Some(gain) = fade.composed_gain(alphas.colour, alphas.visibility) else {
            commands.entity(wire).remove::<WholeActorFade>();
            continue;
        };
        // A finished arrival ramp hands the draw to the routine colour, if the actor has one.
        if (colour.is_some() || translucent)
            && fade.kind == WholeActorFadeKind::Arrival
            && fade.gain().is_none()
        {
            fade.kind = WholeActorFadeKind::Routine;
        }
        let departed = body_draws_nothing(Some(&fade), alphas.colour, alphas.event);
        let solid = !departed && outlined.contains(fade.actor_root);
        let tint = routine_ambient_tint(colour);
        let mut lacks_depth = false;
        let mut wrong_material = false;
        for &part in root_children {
            let Ok((slot, drawn, layers)) = parts.get(part) else {
                continue;
            };
            wrong_material |= drawn.solid != solid;
            lacks_depth |= !children
                .get(part)
                .is_ok_and(|siblings| siblings.iter().any(|s| depth_layers.contains(s)));
            registry.set_instance_composite_gain(slot.0, gain);
            registry.set_instance_ambient_tint(slot.0, tint);
            // Views that draw the part, such as the self silhouette, also need its depth.
            for &sibling in children.get(part).into_iter().flatten() {
                let Ok(current) = depth_layers.get(sibling) else {
                    continue;
                };
                // An invisible actor must not hide later transparent draws behind its depth.
                if departed {
                    commands.entity(sibling).try_despawn();
                    continue;
                }
                if current != layers {
                    match layers {
                        Some(layers) => commands.entity(sibling).insert(layers.clone()),
                        None => commands.entity(sibling).remove::<RenderLayers>(),
                    };
                }
            }
        }
        // An alpha that rises from 0 shows an actor whose depth siblings are gone.
        // Without them its far surfaces blend over its near ones. An outlined actor changes
        // material when its colour reaches or leaves alpha 0. The insert rebuilds both.
        if wrong_material || (lacks_depth && !departed && !solid) {
            commands.entity(wire).insert(*fade);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn end_whole_actor_fade(
    trigger: On<Discard<WholeActorFade>>,
    mut commands: Commands,
    fades: Query<(
        &WholeActorFade,
        Has<IsSelf>,
        Option<&CutsceneOpacity>,
        Has<EventFullAlpha>,
    )>,
    children: Query<&Children>,
    parts: Query<
        (&FfxiInstanceSlot, &MeshMaterial3d<FfxiSkinnedMaterial>),
        With<WholeActorFadePart>,
    >,
    depth: Query<(), With<WholeActorFadeDepth>>,
    self_fade: Option<Res<kuluu_render_core::view_camera::SelfBodyFade>>,
    mut registry: ResMut<FfxiSkinRegistry>,
    mut material_cache: ResMut<FfxiSkinnedMaterialCache>,
    mut materials: ResMut<Assets<FfxiSkinnedMaterial>>,
) {
    let Ok((fade, is_self, event, full)) = fades.get(trigger.event().event_target()) else {
        return;
    };
    let Ok(root_children) = children.get(fade.actor_root) else {
        return;
    };
    // The body keeps blending while the camera fades the self body or an event fades the actor.
    let fading = (is_self && self_fade.is_some_and(|f| f.opacity < 1.0))
        || event.is_some_and(|event| !full && event.0 < 1.0);
    for &part in root_children {
        let Ok((slot, material)) = parts.get(part) else {
            continue;
        };
        registry.set_instance_composite_gain(slot.0, FadeAlpha::same(0.0));
        registry.set_instance_ambient_tint(slot.0, Vec3::ONE);
        let textures = materials
            .get(&material.0)
            .map(BodyTextures::of)
            .unwrap_or_default();
        let restored = material_cache.get_for_phase(textures, fading, &mut materials);
        commands
            .entity(part)
            .try_insert(MeshMaterial3d(restored))
            .try_remove::<(WholeActorFadePart, WholeActorFadeSort)>();
        for &sibling in children.get(part).into_iter().flatten() {
            if depth.contains(sibling) {
                commands.entity(sibling).try_despawn();
            }
        }
    }
}

/// Render-world sort anchors of composite draws: anchor position and sort bias.
#[derive(Resource, Default)]
struct WholeActorFadeSortKeys(HashMap<MainEntity, (Vec3, f32)>);

fn extract_whole_actor_fade_sort_keys(
    mut keys: ResMut<WholeActorFadeSortKeys>,
    draws: Extract<Query<(Entity, &WholeActorFadeSort)>>,
    shadows: Extract<Query<(Entity, &HiddenBodyShadow)>>,
    visibilities: Extract<Query<(&FfxiRenderRoot, &ActorVisibility)>>,
    anchors: Extract<Query<&GlobalTransform>>,
) {
    keys.0.clear();
    let translucent: HashSet<Entity> = visibilities
        .iter()
        .filter(|(_, visibility)| visibility.translucent())
        .map(|(root, _)| root.0)
        .collect();
    let composites = draws.iter().map(|(entity, sort)| {
        let hidden = translucent.contains(&sort.anchor);
        (entity, sort.anchor, composite_bias(hidden, sort.depth))
    });
    let shadows = shadows
        .iter()
        .map(|(entity, shadow)| (entity, shadow.actor_root, HIDDEN_BODY_SHADOW_SORT_BIAS));
    for (entity, anchor, bias) in composites.chain(shadows) {
        let Ok(anchor) = anchors.get(anchor) else {
            continue;
        };
        keys.0
            .insert(MainEntity::from(entity), (anchor.translation(), bias));
    }
}

/// Places every draw of one actor at its anchor distance in its composite band, with its depth
/// draws first. A translucent body takes the band after the generator elements.
fn pin_whole_actor_fade_sort(
    keys: Res<WholeActorFadeSortKeys>,
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>,
) {
    if keys.0.is_empty() {
        return;
    }
    for phase in phases.values_mut() {
        for item in phase.items.values_mut() {
            if let Some(&(anchor, bias)) = keys.0.get(&item.entity.1) {
                item.sorting_info = sorting_info(anchor, bias);
            }
        }
    }
}

fn composite_bias(translucent_body: bool, depth: bool) -> f32 {
    let band = if translucent_body {
        HIDDEN_BODY_SORT_BIAS
    } else {
        ACTOR_COMPOSITE_SORT_BIAS
    };
    band + if depth { DEPTH_FIRST_BIAS } else { 0.0 }
}

/// The sort bias of the scene copy that a body samples: after the depth draws of the body, which
/// write no colour, and before its colour draws.
pub(crate) fn scene_copy_bias(translucent_body: bool) -> f32 {
    composite_bias(translucent_body, false) + DEPTH_FIRST_BIAS / 2.0
}

fn sorting_info(anchor: Vec3, depth_bias: f32) -> TransparentSortingInfo3d {
    TransparentSortingInfo3d::Sorted {
        mesh_center: anchor,
        depth_bias,
    }
}

/// Optional enhanced dissolve reveal. Selected by `enhanced_actor_arrival`.
pub struct EnhancedActorArrivalPlugin;

impl Plugin for EnhancedActorArrivalPlugin {
    fn build(&self, app: &mut App) {
        configure_arrival_set(app);
        kuluu_render_gfx::graphics::enhanced::register_owner(app, EnhancedLever::ActorArrival);
        app.add_observer(finish_actor_reveal).add_systems(
            Update,
            (start_morph_in, tick_morph_in)
                .chain()
                .in_set(ActorArrivalSystems),
        );
    }
}

fn start_morph_in(
    mut commands: Commands,
    mut published: MessageReader<ActorLookPublished>,
    settings: Option<Res<GraphicsSettings>>,
    actors: Query<&FfxiRenderActor>,
    morphing: Query<(), With<MorphIn>>,
    mut registry: ResMut<FfxiSkinRegistry>,
) {
    let enhanced = settings.is_some_and(|s| s.enhanced_actor_arrival);
    for look in published.read() {
        if look.seat_change_only && !morphing.contains(look.wire_entity) {
            continue;
        }
        let mut wire = commands.entity(look.wire_entity);
        wire.try_remove::<MorphIn>();
        if !enhanced {
            continue;
        }
        wire.try_insert(MorphIn {
            elapsed: 0.0,
            actor_root: look.actor_root,
        });
        if let Ok(actor) = actors.get(look.actor_root) {
            for &slot in actor.instance_slots() {
                registry.set_instance_reveal(slot, 0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::ecs::schedule::ScheduleLabel;
    use bevy::math::Affine3A;
    use bevy::pbr::Material;
    use bevy::render::extract_plugin::ExtractPlugin;
    use bevy::render::render_phase::{
        DrawFunctionId, PhaseItemExtraIndex, SortedRenderPhase, ViewRangefinder3d,
    };
    use bevy::render::render_resource::{CachedRenderPipelineId, TextureFormat};
    use bevy::render::view::{ExtractedView, RetainedViewEntity};

    use super::*;
    use crate::ffxi_actor_render::{publish_prop_arrivals, PropActorArrives};
    use kuluu_render_core::config_values::ConfigFieldValues;
    use kuluu_render_gfx::outline_pass::{ActorOutlines, BLUR_EFFECT};
    use kuluu_render_gfx::skinned_ffxi_material::FfxiInstance;

    const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 30);

    /// Reference graphics cells never hand an arrival to the enhanced owner,
    /// even when the plugin is installed and the preference was on.
    #[test]
    fn reference_cells_never_select_the_enhanced_arrival() {
        use kuluu_render_core::graphics_settings::{FidelityMode, QualityPreset};
        for preset in [
            QualityPreset::Minimum,
            QualityPreset::Low,
            QualityPreset::Medium,
            QualityPreset::High,
            QualityPreset::Ultra,
            QualityPreset::Maximum,
        ] {
            let mut settings = GraphicsSettings::for_level(preset, FidelityMode::Enhanced);
            settings.enhanced_actor_arrival = true;
            assert!(enhanced_selected(
                Some(&EnhancedGraphicsOwners::all()),
                Some(&settings)
            ));
            let reference = settings.reference_clamped();
            assert!(!enhanced_selected(
                Some(&EnhancedGraphicsOwners::all()),
                Some(&reference)
            ));
            assert!(
                !GraphicsSettings::for_level(preset, FidelityMode::Reference)
                    .enhanced_actor_arrival
            );
        }
    }

    #[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
    struct CameraFadeProbe;

    fn arrival_app<M>(plugins: impl bevy::app::Plugins<M>, enhanced: bool) -> App {
        arrival_app_from(App::new(), plugins, enhanced)
    }

    fn arrival_app_from<M>(
        mut app: App,
        plugins: impl bevy::app::Plugins<M>,
        enhanced: bool,
    ) -> App {
        app.init_resource::<Assets<FfxiSkinnedMaterial>>()
            .init_resource::<FfxiSkinnedMaterialCache>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<Time>()
            .insert_resource(GraphicsSettings {
                enhanced_actor_arrival: enhanced,
                ..default()
            })
            .add_message::<ActorLookPublished>()
            .add_plugins(plugins);
        app
    }

    /// Spawns an actor root with two opaque parts. Returns the root and each part with its slot.
    fn spawn_actor(app: &mut App) -> (Entity, Vec<(Entity, u32)>) {
        let world = app.world_mut();
        let opaque = world.resource_scope(|world, mut cache: Mut<FfxiSkinnedMaterialCache>| {
            cache.get_or_create(
                None,
                &mut world.resource_mut::<Assets<FfxiSkinnedMaterial>>(),
            )
        });
        let root = world.spawn(Transform::default()).id();
        let parts = (0..2)
            .map(|_| {
                let slot = world
                    .resource_mut::<FfxiSkinRegistry>()
                    .alloc_instance(FfxiInstance::default());
                let part = world
                    .spawn((
                        Mesh3d(Handle::default()),
                        MeshMaterial3d(opaque.clone()),
                        MeshTag::new(slot),
                        FfxiInstanceSlot(slot),
                        FfxiActorMeshChild,
                        ChildOf(root),
                    ))
                    .id();
                (part, slot)
            })
            .collect();
        (root, parts)
    }

    fn publish(app: &mut App, wire_entity: Entity, actor_root: Entity) {
        app.world_mut().write_message(ActorLookPublished {
            wire_entity,
            actor_root,
            seat_change_only: false,
            npc_model_changed: false,
        });
        app.update();
    }

    fn next_frame(app: &mut App) {
        app.world_mut().resource_mut::<Time>().advance_by(FRAME);
        app.update();
    }

    fn gain(app: &mut App, slot: u32) -> f32 {
        app.world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .instance_mut(slot)
            .composite_gain
    }

    fn blended(app: &App, part: Entity) -> bool {
        let handle = &app
            .world()
            .get::<MeshMaterial3d<FfxiSkinnedMaterial>>(part)
            .unwrap()
            .0;
        let material = app
            .world()
            .resource::<Assets<FfxiSkinnedMaterial>>()
            .get(handle)
            .unwrap();
        matches!(material.alpha_mode(), AlphaMode::Blend)
    }

    fn depth_draws(app: &mut App) -> Vec<(Entity, u32)> {
        let mut q = app
            .world_mut()
            .query_filtered::<(&ChildOf, &MeshTag), With<WholeActorFadeDepth>>();
        let mut draws: Vec<_> = q
            .iter(app.world())
            .map(|(p, t)| (p.parent(), t.value))
            .collect();
        draws.sort();
        draws
    }

    fn assert_opaque(app: &mut App, parts: &[(Entity, u32)]) {
        for &(part, slot) in parts {
            assert_eq!(gain(app, slot), 0.0);
            assert!(!blended(app, part));
            assert!(app.world().get::<WholeActorFadePart>(part).is_none());
        }
        assert!(depth_draws(app).is_empty());
    }

    #[test]
    fn the_composite_ramp_steps_by_eight_over_fifteen_frames() {
        let alphas: Vec<u8> = (0..16)
            .filter_map(|frame| composite_vertex_alpha(frame as f32 / 30.0))
            .collect();
        assert_eq!(alphas, (1..=15).map(|k| 8 * k).collect::<Vec<u8>>());
        // Accumulated frame deltas can land just below exact frame boundaries.
        let mut elapsed = 0.0f32;
        for frame in 1..15u8 {
            elapsed += FRAME.as_secs_f32();
            assert_eq!(composite_vertex_alpha(elapsed), Some(8 * (frame + 1)));
        }
        elapsed += FRAME.as_secs_f32();
        assert_eq!(composite_vertex_alpha(elapsed), None);
        assert_eq!(composite_gain(120), 240.0 / 255.0);
    }

    /// Face meshes carry TFACTOR alpha 0 and half-scale texel alpha, yet draw opaque. A
    /// composite alpha that reads either value hides the head and thins the body.
    #[test]
    fn composite_alpha_depends_only_on_gain_and_opacity() {
        let src = include_str!("../../kuluu-render-gfx/src/skinned_ffxi.wesl");
        let start = src
            .find("fn presented_alpha(")
            .expect("actor shader declares presented_alpha");
        let end = start + src[start..].find("\n}\n").expect("presented_alpha ends");
        let function = &src[start..end];
        let (signature, body) = function.split_once('{').unwrap();
        assert_eq!(
            signature.trim(),
            "fn presented_alpha(rec: FfxiInstance) -> f32"
        );
        for field in ["tint", "texel", "flags"] {
            assert!(
                !body.contains(field),
                "composite alpha reads `{field}`:\n{function}"
            );
        }
        assert!(body.contains("rec.composite_gain") && body.contains("rec.opacity"));
    }

    /// Only the visibility opacity has a linear-light value of its own; the ramp and the
    /// routine colour draw the same gain in both blends.
    #[test]
    fn a_composite_gain_keeps_the_ramp_and_routine_colour_in_linear_light() {
        let colour = RoutineActorColour::starting([128.0; 4], [128, 128, 128, 25], 0, false);
        for kind in [WholeActorFadeKind::Arrival, WholeActorFadeKind::Departure] {
            let fade = WholeActorFade {
                elapsed: 0.1,
                actor_root: Entity::PLACEHOLDER,
                kind,
            };
            let ramp = fade.gain().unwrap();
            let faded = fade.composed_gain(Some(&colour), None).unwrap();
            assert_eq!(faded.stored_bytes, ramp * colour.drawn_opacity());
            assert_eq!(faded.linear_light, faded.stored_bytes);
            let invisible = fade
                .composed_gain(None, Some(&ActorVisibility::SelfTranslucent))
                .unwrap();
            assert!((invisible.stored_bytes - ramp * 0.381).abs() < 0.001);
            assert!((invisible.linear_light - ramp * 0.577).abs() < 0.001);
        }
    }

    #[test]
    fn a_baseline_arrival_composites_for_fifteen_frames_then_draws_opaque() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let wire = app.world_mut().spawn_empty().id();
        let (root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        publish(&mut app, wire, root);

        assert_eq!(
            depth_draws(&mut app),
            parts,
            "each part has one depth draw sharing its instance record"
        );
        for frame in 0..15u8 {
            if frame > 0 {
                next_frame(&mut app);
            }
            for &(part, slot) in &parts {
                assert_eq!(gain(&mut app, slot), composite_gain(8 * (frame + 1)));
                assert!(blended(&app, part));
            }
        }
        next_frame(&mut app);
        assert!(app.world().get::<WholeActorFade>(wire).is_none());
        assert_opaque(&mut app, &parts);
        for &(_, slot) in &parts {
            assert_eq!(
                app.world()
                    .resource::<FfxiSkinRegistry>()
                    .instance_opacity(slot),
                1.0
            );
        }
    }

    /// The translucent visibility decision multiplies into the arrival ramp, outlives it, and
    /// restores the opaque draw when the decision returns to Shown. The ramp stays a separate
    /// owner: it advances the same with or without the decision.
    #[test]
    fn a_translucent_visibility_composes_with_the_arrival_fade_and_restores() {
        use crate::actor_visibility::ActorVisibility;

        let mut app = arrival_app(ActorArrivalPlugins, false);
        let wire = app.world_mut().spawn(ActorVisibility::SelfTranslucent).id();
        let (root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        app.world_mut()
            .entity_mut(wire)
            .insert(FfxiRenderRoot(root));
        publish(&mut app, wire, root);
        for frame in 0..15u8 {
            if frame > 0 {
                next_frame(&mut app);
            }
            for &(_, slot) in &parts {
                assert_eq!(
                    gain(&mut app, slot),
                    composite_gain(8 * (frame + 1))
                        * ActorVisibility::SelfTranslucent.body_opacity()
                );
            }
        }
        // The ramp ends and the translucent colour keeps drawing.
        next_frame(&mut app);
        assert_eq!(
            fade_kind(&app, wire),
            Some(WholeActorFadeKind::Routine),
            "the visibility, not the arrival, carries the draw now"
        );
        for &(part, slot) in &parts {
            assert_eq!(
                gain(&mut app, slot),
                ActorVisibility::SelfTranslucent.body_opacity()
            );
            assert!(blended(&app, part));
        }
        // A later decision change starts translucency on a settled actor too, and ends it.
        app.world_mut()
            .entity_mut(wire)
            .insert(ActorVisibility::Shown);
        next_frame(&mut app);
        assert!(app.world().get::<WholeActorFade>(wire).is_none());
        assert_opaque(&mut app, &parts);
        app.world_mut()
            .entity_mut(wire)
            .insert(ActorVisibility::SelfTranslucent);
        next_frame(&mut app);
        next_frame(&mut app);
        for &(part, slot) in &parts {
            assert_eq!(
                gain(&mut app, slot),
                ActorVisibility::SelfTranslucent.body_opacity()
            );
            assert!(blended(&app, part));
        }
        app.world_mut().entity_mut(wire).despawn();
        next_frame(&mut app);
        assert_opaque(&mut app, &parts);
    }

    #[test]
    fn an_arrival_waits_under_the_zone_loading_overlay_then_ramps() {
        use kuluu_render_core::zone_arrival::{ZoneArrivalPhase, ZoneArrivalState};
        let mut app = arrival_app(ActorArrivalPlugins, false);
        app.init_resource::<ZoneArrivalState>();
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Loading);
        let wire = app.world_mut().spawn_empty().id();
        let (root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        publish(&mut app, wire, root);
        for _ in 0..40 {
            next_frame(&mut app);
        }
        assert_eq!(fade_kind(&app, wire), Some(WholeActorFadeKind::Withheld));
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Streaming);
        next_frame(&mut app);
        assert_eq!(
            fade_kind(&app, wire),
            Some(WholeActorFadeKind::Withheld),
            "the world shows before the other actors"
        );
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Ready);
        for _ in 0..21 {
            next_frame(&mut app);
        }
        assert!(app.world().get::<WholeActorFade>(wire).is_none());
    }

    #[test]
    fn the_own_character_stays_undrawn_into_streaming_then_ramps() {
        use kuluu_render_core::zone_arrival::{
            ZoneArrivalPhase, ZoneArrivalState, SELF_ARRIVAL_DELAY,
        };
        let mut app = arrival_app(ActorArrivalPlugins, false);
        app.init_resource::<ZoneArrivalState>();
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Loading);
        let wire = app.world_mut().spawn(IsSelf).id();
        let (root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        publish(&mut app, wire, root);
        let withheld = |app: &mut App| {
            app.world()
                .get::<WholeActorFade>(wire)
                .is_some_and(|fade| fade.kind == WholeActorFadeKind::Withheld)
        };
        assert!(withheld(&mut app));
        assert!(
            depth_draws(&mut app).is_empty(),
            "an undrawn self writes no depth"
        );
        for &(part, slot) in &parts {
            assert_eq!(gain(&mut app, slot), DEPARTED_GAIN);
            assert!(blended(&app, part));
        }

        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Streaming);
        next_frame(&mut app);
        assert!(withheld(&mut app), "the world shows before the own model");

        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .advance_streaming(SELF_ARRIVAL_DELAY);
        next_frame(&mut app);
        let fade = *app.world().get::<WholeActorFade>(wire).unwrap();
        assert_eq!(fade.kind, WholeActorFadeKind::Arrival);
        assert_eq!(depth_draws(&mut app), parts, "the ramp draws depth again");
        for &(_, slot) in &parts {
            assert_eq!(gain(&mut app, slot), composite_gain(8));
        }
        for _ in 0..20 {
            next_frame(&mut app);
        }
        assert!(app.world().get::<WholeActorFade>(wire).is_none());
        assert_opaque(&mut app, &parts);
    }

    /// Invisible reaching the own actor at any frame of the arrival, the zone loading hold or
    /// before its parts exist ends with the body at the translucent opacity.
    #[test]
    fn a_translucent_visibility_set_at_any_arrival_frame_settles_translucent() {
        use crate::actor_visibility::ActorVisibility;
        use kuluu_render_core::zone_arrival::{
            ZoneArrivalPhase, ZoneArrivalState, SELF_ARRIVAL_DELAY,
        };

        for with_zone in [false, true] {
            for before_parts in [false, true] {
                for at in 0..45u32 {
                    let mut app = arrival_app(ActorArrivalPlugins, false);
                    app.init_resource::<ZoneArrivalState>();
                    if with_zone {
                        app.world_mut()
                            .resource_mut::<ZoneArrivalState>()
                            .publish(ZoneArrivalPhase::Loading);
                    }
                    let wire = app.world_mut().spawn((IsSelf, ActorVisibility::Shown)).id();
                    let (root, mut parts) = spawn_actor(&mut app);
                    parts.sort();
                    app.world_mut()
                        .entity_mut(wire)
                        .insert(FfxiRenderRoot(root));
                    let step = |app: &mut App, frame: u32| {
                        if with_zone {
                            let mut state = app.world_mut().resource_mut::<ZoneArrivalState>();
                            match frame {
                                8 => state.publish(ZoneArrivalPhase::Streaming),
                                12 => state.advance_streaming(SELF_ARRIVAL_DELAY),
                                14 => state.publish(ZoneArrivalPhase::Ready),
                                _ => {}
                            }
                        }
                        if frame == at {
                            app.world_mut()
                                .entity_mut(wire)
                                .insert(ActorVisibility::SelfTranslucent);
                        }
                        next_frame(app);
                    };
                    let mut frame = 0;
                    if before_parts {
                        // The decision lands before the look publishes.
                        app.world_mut()
                            .entity_mut(wire)
                            .insert(ActorVisibility::SelfTranslucent);
                    }
                    app.world_mut().write_message(ActorLookPublished {
                        wire_entity: wire,
                        actor_root: root,
                        seat_change_only: false,
                        npc_model_changed: false,
                    });
                    while frame < 90 {
                        step(&mut app, frame);
                        frame += 1;
                    }
                    for &(part, slot) in &parts {
                        assert_eq!(
                            gain(&mut app, slot),
                            ActorVisibility::SelfTranslucent.body_opacity(),
                            "zone {with_zone} before {before_parts} at {at}"
                        );
                        assert!(blended(&app, part));
                    }
                }
            }
        }
    }

    /// The camera self fade dropping below 1 and returning around Invisible, in either system
    /// order, leaves the body at the translucent opacity and blended.
    #[test]
    fn the_camera_self_fade_ending_around_invisible_keeps_the_body_translucent() {
        use crate::actor_visibility::ActorVisibility;
        use crate::ffxi_actor_render::apply_self_body_fade;
        use kuluu_render_core::view_camera::SelfBodyFade;

        for camera_first in [false, true] {
            for invisible_at in 0..22u32 {
                for fade_from in 0..22u32 {
                    let mut app = arrival_app(ActorArrivalPlugins, false);
                    app.init_resource::<SelfBodyFade>();
                    if camera_first {
                        app.configure_sets(Update, ActorArrivalSystems.after(CameraFadeProbe));
                        app.add_systems(Update, apply_self_body_fade.in_set(CameraFadeProbe));
                    } else {
                        app.add_systems(Update, apply_self_body_fade.after(ActorArrivalSystems));
                    }
                    let wire = app.world_mut().spawn((IsSelf, ActorVisibility::Shown)).id();
                    let (root, mut parts) = spawn_actor(&mut app);
                    parts.sort();
                    app.world_mut()
                        .entity_mut(wire)
                        .insert(FfxiRenderRoot(root));
                    publish(&mut app, wire, root);
                    for frame in 0..80u32 {
                        if frame == invisible_at {
                            app.world_mut()
                                .entity_mut(wire)
                                .insert(ActorVisibility::SelfTranslucent);
                        }
                        let opacity = if (fade_from..fade_from + 5).contains(&frame) {
                            0.5
                        } else {
                            1.0
                        };
                        app.world_mut().resource_mut::<SelfBodyFade>().opacity = opacity;
                        next_frame(&mut app);
                    }
                    for &(part, slot) in &parts {
                        assert_eq!(
                            gain(&mut app, slot),
                            ActorVisibility::SelfTranslucent.body_opacity(),
                            "camera first {camera_first} invisible {invisible_at} fade {fade_from}"
                        );
                        assert!(blended(&app, part));
                    }
                }
            }
        }
    }

    /// A routine colour stage carries its RGB tint to every body part and restores it when the
    /// stage state ends.
    #[test]
    fn a_routine_colour_scales_the_body_ambient_and_restores() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let wire = app.world_mut().spawn_empty().id();
        let (root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        app.world_mut()
            .entity_mut(wire)
            .insert(FfxiRenderRoot(root));
        next_frame(&mut app);
        assert_opaque(&mut app, &parts);
        let mut colour =
            RoutineActorColour::starting([128.0; 4], [0xF0, 0x80, 0x80, 0x80], 52, false);
        colour.elapsed_frames = 52.0;
        app.world_mut().entity_mut(wire).insert(colour);
        next_frame(&mut app);
        next_frame(&mut app);
        for &(_, slot) in &parts {
            let tint = app
                .world()
                .resource::<FfxiSkinRegistry>()
                .instance(slot)
                .ambient_tint;
            assert!(tint.abs_diff_eq(Vec3::new(1.875, 1.0, 1.0), 1e-6), "{tint}");
        }
        app.world_mut()
            .entity_mut(wire)
            .remove::<RoutineActorColour>();
        next_frame(&mut app);
        for &(_, slot) in &parts {
            let tint = app
                .world()
                .resource::<FfxiSkinRegistry>()
                .instance(slot)
                .ambient_tint;
            assert_eq!(tint, Vec3::ONE);
        }
    }

    /// Sets a linear routine colour from alpha `from` to alpha `to` at `frame` of `frames`.
    fn set_routine_alpha(app: &mut App, wire: Entity, from: f32, to: u8, frame: f32, frames: u16) {
        let mut colour = RoutineActorColour::starting(
            [128.0, 128.0, 128.0, from],
            [128, 128, 128, to],
            frames,
            false,
        );
        colour.elapsed_frames = frame;
        app.world_mut().entity_mut(wire).insert(colour);
        next_frame(app);
    }

    /// The reference draws every part opaque into one image and blends that image, so a fading
    /// actor shows its near surfaces only, also when it returns from alpha 0.
    #[test]
    fn a_routine_fade_in_from_invisible_draws_depth_again() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let (root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        let wire = app.world_mut().spawn(FfxiRenderRoot(root)).id();
        next_frame(&mut app);
        assert_opaque(&mut app, &parts);

        set_routine_alpha(&mut app, wire, 128.0, 0, 32.5, 65);
        next_frame(&mut app);
        assert_eq!(depth_draws(&mut app), parts);

        set_routine_alpha(&mut app, wire, 128.0, 0, 65.0, 65);
        assert!(depth_draws(&mut app).is_empty());
        for &(_, slot) in &parts {
            assert_eq!(gain(&mut app, slot), DEPARTED_GAIN);
        }

        for frame in [1.0, 13.0, 25.0] {
            set_routine_alpha(&mut app, wire, 0.0, 128, frame, 26);
            assert_eq!(depth_draws(&mut app), parts, "fade-in frame {frame}");
        }
        set_routine_alpha(&mut app, wire, 0.0, 128, 13.0, 26);
        for &(part, slot) in &parts {
            assert_eq!(gain(&mut app, slot), 0.86 * 0.5);
            assert!(blended(&app, part));
        }

        set_routine_alpha(&mut app, wire, 0.0, 128, 26.0, 26);
        next_frame(&mut app);
        assert_opaque(&mut app, &parts);
    }

    /// 0xA4 replaces the colour alpha by 1 while it is set. The colour's RGB bytes still tint
    /// the body, and a clear gives the alpha back.
    #[test]
    fn an_event_full_alpha_draws_a_body_that_its_routine_colour_hides() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let (root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        let hidden = RoutineActorColour::starting([128.0; 4], [0xF0, 0x80, 0x80, 0], 0, false);
        let wire = app
            .world_mut()
            .spawn((FfxiRenderRoot(root), hidden, EventFullAlpha))
            .id();
        for _ in 0..3 {
            next_frame(&mut app);
        }
        assert_eq!(depth_draws(&mut app), parts);
        for &(_, slot) in &parts {
            assert_eq!(gain(&mut app, slot), 1.0);
            let tint = app
                .world()
                .resource::<FfxiSkinRegistry>()
                .instance(slot)
                .ambient_tint;
            assert!(tint.abs_diff_eq(Vec3::new(1.875, 1.0, 1.0), 1e-6), "{tint}");
        }

        app.world_mut().entity_mut(wire).remove::<EventFullAlpha>();
        next_frame(&mut app);
        next_frame(&mut app);
        assert!(depth_draws(&mut app).is_empty());
        for &(_, slot) in &parts {
            assert_eq!(gain(&mut app, slot), DEPARTED_GAIN);
        }
    }

    /// An event hides an actor with opacity 0, changes its look and places it behind the lit
    /// actors (zone 112 event 68). The arrival of the new look must not write depth.
    #[test]
    fn an_arrival_at_event_opacity_zero_writes_no_depth() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let (root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        let wire = app
            .world_mut()
            .spawn((FfxiRenderRoot(root), CutsceneOpacity(0.0)))
            .id();
        publish(&mut app, wire, root);
        for _ in 0..4 {
            assert_eq!(fade_kind(&app, wire), Some(WholeActorFadeKind::Arrival));
            assert!(depth_draws(&mut app).is_empty());
            next_frame(&mut app);
        }

        let before = *app.world().get::<WholeActorFade>(wire).unwrap();
        app.world_mut()
            .entity_mut(wire)
            .insert(CutsceneOpacity(0.5));
        next_frame(&mut app);
        assert_eq!(depth_draws(&mut app), parts);
        let after = *app.world().get::<WholeActorFade>(wire).unwrap();
        assert_eq!(after.kind, WholeActorFadeKind::Arrival);
        assert!(after.elapsed > before.elapsed);

        app.world_mut()
            .entity_mut(wire)
            .insert(CutsceneOpacity(0.0));
        next_frame(&mut app);
        assert!(depth_draws(&mut app).is_empty());
    }

    /// The opaque material ignores the instance opacity. A hidden actor that returned to it when
    /// its arrival ends would show for a frame, in either order of the two fade owners.
    #[test]
    fn a_hidden_event_actor_with_a_new_look_stays_undrawn_until_its_own_fade() {
        use crate::ffxi_actor_render::apply_self_body_fade;
        use kuluu_render_core::view_camera::SelfBodyFade;

        for event_first in [false, true] {
            let mut app = arrival_app(ActorArrivalPlugins, false);
            app.init_resource::<SelfBodyFade>();
            if event_first {
                app.configure_sets(Update, ActorArrivalSystems.after(CameraFadeProbe));
                app.add_systems(Update, apply_self_body_fade.in_set(CameraFadeProbe));
            } else {
                app.add_systems(Update, apply_self_body_fade.after(ActorArrivalSystems));
            }
            let (root, parts) = spawn_actor(&mut app);
            let wire = app
                .world_mut()
                .spawn((FfxiRenderRoot(root), CutsceneOpacity(0.0)))
                .id();
            publish(&mut app, wire, root);
            for frame in 0..20 {
                assert!(depth_draws(&mut app).is_empty());
                for &(part, slot) in &parts {
                    assert!(
                        blended(&app, part),
                        "event first {event_first} frame {frame}"
                    );
                    let registry = app.world().resource::<FfxiSkinRegistry>();
                    assert_eq!(registry.instance(slot).opacity, 0.0);
                }
                next_frame(&mut app);
            }
            assert!(app.world().get::<WholeActorFade>(wire).is_none());

            app.world_mut()
                .entity_mut(wire)
                .insert(CutsceneOpacity(1.0));
            next_frame(&mut app);
            assert_opaque(&mut app, &parts);
        }
    }

    /// A render actor on `root` whose model lists two outline copies.
    fn give_outline(app: &mut App, root: Entity, parts: &[(Entity, u32)]) {
        let mut payload = vec![0u8; 12];
        payload[1] = 3;
        for _ in 0..3 {
            payload.extend(50.0f32.to_le_bytes());
            payload.extend([0xff, 0xff, 0x80, 0x0c]);
        }
        let actor = crate::ffxi_actor_render::render_actor_with_outline_for_test(
            parts.iter().map(|&(_, slot)| slot).collect(),
            ffxi_dat::fixed_light::ModelOutline::parse(&payload),
        );
        app.world_mut().entity_mut(root).insert(actor);
        app.init_resource::<ActorOutlines>();
    }

    /// Whether every part keeps the opaque material under a fade.
    fn fades_solid(app: &mut App, parts: &[(Entity, u32)]) -> bool {
        let solid = |&(part, _): &(Entity, u32)| {
            let drawn = app.world().get::<WholeActorFadePart>(part).unwrap();
            assert_eq!(drawn.solid, !blended(app, part));
            drawn.solid
        };
        let solid = parts.iter().all(solid);
        solid && depth_draws(app).is_empty()
    }

    #[test]
    fn an_outlined_actor_fades_solid_until_its_alpha_is_zero() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let (root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        give_outline(&mut app, root, &parts);
        let wire = app.world_mut().spawn(FfxiRenderRoot(root)).id();
        next_frame(&mut app);

        for frame in [1.0, 25.0, 50.0] {
            set_routine_alpha(&mut app, wire, 128.0, 0, frame, 51);
            next_frame(&mut app);
            assert!(fades_solid(&mut app, &parts), "fade-out frame {frame}");
        }
        for &(_, slot) in &parts {
            let alpha = gain(&mut app, slot);
            assert_eq!(alpha, 0.86 * (2.0 / 128.0));
        }

        set_routine_alpha(&mut app, wire, 128.0, 0, 51.0, 51);
        assert!(!fades_solid(&mut app, &parts));
        assert!(depth_draws(&mut app).is_empty());
        assert_eq!(gain(&mut app, parts[0].1), DEPARTED_GAIN);

        set_routine_alpha(&mut app, wire, 0.0, 128, 13.0, 26);
        assert!(fades_solid(&mut app, &parts));
        set_routine_alpha(&mut app, wire, 0.0, 128, 26.0, 26);
        next_frame(&mut app);
        assert_opaque(&mut app, &parts);
    }

    #[test]
    fn an_outlined_actor_blends_while_the_blur_setting_is_off() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let (root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        give_outline(&mut app, root, &parts);
        app.init_resource::<ConfigFieldValues>();
        let wire = app.world_mut().spawn(FfxiRenderRoot(root)).id();
        set_routine_alpha(&mut app, wire, 128.0, 0, 25.0, 51);
        next_frame(&mut app);
        assert!(fades_solid(&mut app, &parts));
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(BLUR_EFFECT, 0);
        next_frame(&mut app);
        assert!(!fades_solid(&mut app, &parts));
        assert_eq!(depth_draws(&mut app), parts);
    }

    #[test]
    fn a_rebuilt_arrival_keeps_its_clock() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let (root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        let wire = app.world_mut().spawn(FfxiRenderRoot(root)).id();
        publish(&mut app, wire, root);
        set_routine_alpha(&mut app, wire, 128.0, 0, 26.0, 26);
        assert!(depth_draws(&mut app).is_empty());
        let before = *app.world().get::<WholeActorFade>(wire).unwrap();
        assert_eq!(before.kind, WholeActorFadeKind::Arrival);

        set_routine_alpha(&mut app, wire, 0.0, 128, 13.0, 26);
        let after = *app.world().get::<WholeActorFade>(wire).unwrap();
        assert_eq!(after.kind, WholeActorFadeKind::Arrival);
        assert!(after.elapsed > before.elapsed);
        assert_eq!(depth_draws(&mut app), parts);
    }

    fn fade_kind(app: &App, wire: Entity) -> Option<WholeActorFadeKind> {
        app.world()
            .get::<WholeActorFade>(wire)
            .map(|fade| fade.kind)
    }

    /// Moves the zone arrival into Streaming, then past the self delay. Returns the fade kind of
    /// `wire` on the first world frame and after the release.
    fn stream_past_self_delay(
        app: &mut App,
        wire: Entity,
    ) -> (Option<WholeActorFadeKind>, Option<WholeActorFadeKind>) {
        use kuluu_render_core::zone_arrival::{
            ZoneArrivalPhase, ZoneArrivalState, SELF_ARRIVAL_DELAY,
        };
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Streaming);
        next_frame(app);
        let first = fade_kind(app, wire);
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .advance_streaming(SELF_ARRIVAL_DELAY);
        next_frame(app);
        (first, fade_kind(app, wire))
    }

    /// The walked zone line: the own look is published before its wire entity is tagged as
    /// self. The own model still stays undrawn into Streaming.
    #[test]
    fn a_self_tagged_after_its_publication_is_still_withheld() {
        use kuluu_render_core::zone_arrival::{ZoneArrivalPhase, ZoneArrivalState};
        let mut app = arrival_app(ActorArrivalPlugins, false);
        app.init_resource::<ZoneArrivalState>();
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Loading);
        let (root, parts) = spawn_actor(&mut app);
        let wire = app.world_mut().spawn(FfxiRenderRoot(root)).id();
        publish(&mut app, wire, root);
        assert_eq!(fade_kind(&app, wire), Some(WholeActorFadeKind::Withheld));

        app.world_mut().entity_mut(wire).insert(IsSelf);
        next_frame(&mut app);
        assert_eq!(fade_kind(&app, wire), Some(WholeActorFadeKind::Withheld));
        for &(_, slot) in &parts {
            assert_eq!(gain(&mut app, slot), DEPARTED_GAIN);
        }
        let (first, released) = stream_past_self_delay(&mut app, wire);
        assert_eq!(first, Some(WholeActorFadeKind::Withheld));
        assert_eq!(released, Some(WholeActorFadeKind::Arrival));
    }

    /// An own model kept across the zone change stays drawn under the Loading overlay, is
    /// withheld when the world shows, and ramps in after the self delay.
    #[test]
    fn a_kept_self_model_is_withheld_when_the_world_shows() {
        use kuluu_render_core::zone_arrival::{ZoneArrivalPhase, ZoneArrivalState};
        for enhanced in [false, true] {
            let mut app = arrival_app(ActorArrivalPlugins, enhanced);
            app.init_resource::<ZoneArrivalState>();
            let (root, mut parts) = spawn_actor(&mut app);
            parts.sort();
            let wire = app.world_mut().spawn((IsSelf, FfxiRenderRoot(root))).id();
            app.world_mut()
                .resource_mut::<ZoneArrivalState>()
                .publish(ZoneArrivalPhase::Loading);
            next_frame(&mut app);
            assert_eq!(fade_kind(&app, wire), None);
            assert_opaque(&mut app, &parts);

            let (first, released) = stream_past_self_delay(&mut app, wire);
            if enhanced {
                assert_eq!(
                    (first, released),
                    (None, None),
                    "enhanced keeps its own arrival"
                );
                continue;
            }
            assert_eq!(first, Some(WholeActorFadeKind::Withheld));
            assert_eq!(released, Some(WholeActorFadeKind::Arrival));
            for _ in 0..20 {
                next_frame(&mut app);
            }
            assert_eq!(fade_kind(&app, wire), None);
            assert_opaque(&mut app, &parts);
        }
    }

    /// Windurst event 367 and the ferry arrival: the own model finished its arrival while the
    /// zone-in event waited. The event hides it in a Ready zone, and it fades in after the end.
    #[test]
    fn a_settled_self_that_the_zone_in_event_hides_fades_in_after_it() {
        use kuluu_render_core::zone_arrival::{
            ZoneArrivalPhase, ZoneArrivalState, SELF_ARRIVAL_DELAY,
        };
        let mut app = arrival_app(ActorArrivalPlugins, false);
        app.init_resource::<ZoneArrivalState>();
        let (root, _) = spawn_actor(&mut app);
        let wire = app.world_mut().spawn((IsSelf, FfxiRenderRoot(root))).id();
        let arrival = |app: &mut App, change: fn(&mut ZoneArrivalState)| {
            change(&mut app.world_mut().resource_mut::<ZoneArrivalState>());
            next_frame(app);
            fade_kind(app, wire)
        };
        arrival(&mut app, |state| {
            state.publish(ZoneArrivalPhase::Loading);
            state.note_running_event();
            state.publish(ZoneArrivalPhase::Ready);
        });
        assert_eq!(fade_kind(&app, wire), None, "the event still waits");
        assert_eq!(
            arrival(&mut app, ZoneArrivalState::hold_self_for_event),
            Some(WholeActorFadeKind::Withheld)
        );
        assert_eq!(
            arrival(&mut app, ZoneArrivalState::release_self_event),
            Some(WholeActorFadeKind::Withheld)
        );
        assert_eq!(
            arrival(&mut app, |state| {
                state.advance_event_release(SELF_ARRIVAL_DELAY);
            }),
            Some(WholeActorFadeKind::Arrival)
        );
    }

    #[test]
    fn other_actors_appear_when_streaming_ends_and_a_settled_self_is_not_withheld() {
        use kuluu_render_core::zone_arrival::{ZoneArrivalPhase, ZoneArrivalState};
        let mut app = arrival_app(ActorArrivalPlugins, false);
        app.init_resource::<ZoneArrivalState>();
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Streaming);
        let npc = app.world_mut().spawn_empty().id();
        let (npc_root, _) = spawn_actor(&mut app);
        publish(&mut app, npc, npc_root);
        let kind = |app: &App, wire| app.world().get::<WholeActorFade>(wire).map(|f| f.kind);
        assert_eq!(kind(&app, npc), Some(WholeActorFadeKind::Withheld));
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Ready);
        next_frame(&mut app);
        assert_eq!(kind(&app, npc), Some(WholeActorFadeKind::Arrival));

        // A look change in normal play fades the self in at once.
        app.world_mut()
            .resource_mut::<ZoneArrivalState>()
            .publish(ZoneArrivalPhase::Ready);
        let me = app.world_mut().spawn(IsSelf).id();
        let (my_root, _) = spawn_actor(&mut app);
        publish(&mut app, me, my_root);
        assert_eq!(kind(&app, me), Some(WholeActorFadeKind::Arrival));
    }

    fn publish_seat_change(app: &mut App, wire_entity: Entity, actor_root: Entity) {
        app.world_mut().write_message(ActorLookPublished {
            wire_entity,
            actor_root,
            seat_change_only: true,
            npc_model_changed: false,
        });
        app.update();
    }

    #[test]
    fn a_settled_rider_stays_opaque_when_only_the_seat_changes() {
        for enhanced in [false, true] {
            let mut app = arrival_app(ActorArrivalPlugins, enhanced);
            let wire = app.world_mut().spawn_empty().id();
            let (root, parts) = spawn_actor(&mut app);
            publish_seat_change(&mut app, wire, root);

            assert!(app.world().get::<WholeActorFade>(wire).is_none());
            assert!(app.world().get::<MorphIn>(wire).is_none());
            assert_opaque(&mut app, &parts);
        }
    }

    #[test]
    fn a_seat_change_during_a_fade_restarts_the_ramp_on_the_new_root() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let wire = app.world_mut().spawn_empty().id();
        let (old_root, _) = spawn_actor(&mut app);
        publish(&mut app, wire, old_root);
        for _ in 0..5 {
            next_frame(&mut app);
        }
        let (new_root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        app.world_mut().entity_mut(old_root).despawn();
        publish_seat_change(&mut app, wire, new_root);

        assert_eq!(
            app.world().get::<WholeActorFade>(wire).unwrap().actor_root,
            new_root
        );
        assert_eq!(depth_draws(&mut app), parts);
    }

    #[test]
    fn a_look_change_restarts_the_ramp_on_the_new_root() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let wire = app.world_mut().spawn_empty().id();
        let (old_root, _) = spawn_actor(&mut app);
        publish(&mut app, wire, old_root);
        for _ in 0..5 {
            next_frame(&mut app);
        }
        let (new_root, mut parts) = spawn_actor(&mut app);
        parts.sort();
        app.world_mut().entity_mut(old_root).despawn();
        publish(&mut app, wire, new_root);

        let fade = *app.world().get::<WholeActorFade>(wire).unwrap();
        assert_eq!(fade.actor_root, new_root);
        assert_eq!(fade.elapsed, 0.0);
        for &(_, slot) in &parts {
            assert_eq!(gain(&mut app, slot), composite_gain(8));
        }
        assert_eq!(depth_draws(&mut app), parts);
    }

    /// Draws a built prop actor under a new owner, as the prop spawn does, and runs that frame.
    fn draw_prop(app: &mut App) -> (Entity, Vec<(Entity, u32)>) {
        let (root, parts) = spawn_actor(app);
        let owner = app
            .world_mut()
            .spawn((PropActorArrives, FfxiRenderRoot(root)))
            .add_child(root)
            .id();
        app.update();
        (owner, parts)
    }

    /// A mannequin's gear change despawns its owner and builds another one.
    #[test]
    fn a_prop_actor_fades_in_and_a_rebuild_during_the_fade_restarts_it() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        app.add_systems(Update, publish_prop_arrivals.before(ActorArrivalSystems));
        let (old, old_parts) = draw_prop(&mut app);
        for _ in 0..5 {
            next_frame(&mut app);
        }
        assert_eq!(gain(&mut app, old_parts[0].1), composite_gain(48));

        app.world_mut().entity_mut(old).despawn();
        let (new, parts) = draw_prop(&mut app);
        for frame in 0..15u8 {
            if frame > 0 {
                next_frame(&mut app);
            }
            for &(part, slot) in &parts {
                assert_eq!(gain(&mut app, slot), composite_gain(8 * (frame + 1)));
                assert!(blended(&app, part));
            }
        }
        next_frame(&mut app);
        assert!(app.world().get::<WholeActorFade>(new).is_none());
        assert_opaque(&mut app, &parts);
    }

    #[test]
    fn cancelling_a_fade_restores_opaque_parts_and_removes_depth_draws() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let wire = app.world_mut().spawn_empty().id();
        let (root, parts) = spawn_actor(&mut app);
        publish(&mut app, wire, root);
        next_frame(&mut app);
        app.world_mut().entity_mut(wire).remove::<WholeActorFade>();
        app.update();
        assert_opaque(&mut app, &parts);
    }

    #[test]
    fn despawning_the_wire_entity_restores_its_surviving_parts() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let wire = app.world_mut().spawn_empty().id();
        let (root, parts) = spawn_actor(&mut app);
        publish(&mut app, wire, root);
        app.world_mut().entity_mut(wire).despawn();
        app.update();
        assert_opaque(&mut app, &parts);
    }

    #[test]
    fn despawning_the_actor_root_ends_the_fade_and_its_depth_draws() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        let wire = app.world_mut().spawn_empty().id();
        let (root, _) = spawn_actor(&mut app);
        publish(&mut app, wire, root);
        app.world_mut().entity_mut(root).despawn();
        next_frame(&mut app);
        assert!(app.world().get::<WholeActorFade>(wire).is_none());
        assert!(depth_draws(&mut app).is_empty());
    }

    #[test]
    fn the_self_body_stays_blended_after_the_fade_while_the_camera_fades_it() {
        let mut app = arrival_app(ActorArrivalPlugins, false);
        app.init_resource::<kuluu_render_core::view_camera::SelfBodyFade>();
        app.world_mut()
            .resource_mut::<kuluu_render_core::view_camera::SelfBodyFade>()
            .opacity = 0.5;
        let wire = app.world_mut().spawn(IsSelf).id();
        let (root, parts) = spawn_actor(&mut app);
        publish(&mut app, wire, root);
        app.world_mut().entity_mut(wire).remove::<WholeActorFade>();
        app.update();
        for &(part, slot) in &parts {
            assert_eq!(gain(&mut app, slot), 0.0);
            assert!(blended(&app, part));
        }
        assert!(depth_draws(&mut app).is_empty());
    }

    #[test]
    fn the_enhanced_selection_owns_arrival_alone() {
        let mut app = arrival_app(ActorArrivalPlugins, true);
        let wire = app.world_mut().spawn_empty().id();
        let (root, parts) = spawn_actor(&mut app);
        publish(&mut app, wire, root);
        assert!(app.world().get::<MorphIn>(wire).is_some());
        assert!(app.world().get::<WholeActorFade>(wire).is_none());
        assert_opaque(&mut app, &parts);

        // A later publication under the baseline selection replaces the enhanced reveal.
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .enhanced_actor_arrival = false;
        let (next_root, next_parts) = spawn_actor(&mut app);
        publish(&mut app, wire, next_root);
        assert!(app.world().get::<MorphIn>(wire).is_none());
        assert!(app.world().get::<WholeActorFade>(wire).is_some());
        assert!(blended(&app, next_parts[0].0));
    }

    #[test]
    fn omitting_the_enhanced_plugin_leaves_the_baseline_owner() {
        let mut app = arrival_app(BaselineActorFadePlugin, true);
        let wire = app.world_mut().spawn_empty().id();
        let (root, _) = spawn_actor(&mut app);
        publish(&mut app, wire, root);
        assert!(app.world().get::<WholeActorFade>(wire).is_some());
        assert!(app.world().get::<MorphIn>(wire).is_none());
    }

    #[test]
    fn omitting_the_baseline_plugin_publishes_opaque_looks() {
        let mut app = arrival_app(EnhancedActorArrivalPlugin, false);
        let wire = app.world_mut().spawn_empty().id();
        let (root, parts) = spawn_actor(&mut app);
        publish(&mut app, wire, root);
        assert!(app.world().get::<WholeActorFade>(wire).is_none());
        assert!(app.world().get::<MorphIn>(wire).is_none());
        assert_opaque(&mut app, &parts);
    }

    #[test]
    fn depth_draws_sort_before_colour_draws_of_the_same_actor() {
        let view = ViewRangefinder3d::from_world_from_view(&Affine3A::from_translation(Vec3::new(
            0.0, 1.5, 300.0,
        )));
        let near = Vec3::new(0.5, 0.0, 10.0);
        let far = Vec3::new(-0.5, 0.0, -40.0);
        let order = |anchor: Vec3, depth: bool| {
            sorting_info(anchor, composite_bias(false, depth)).sort_distance(&view)
        };
        assert!(order(near, true) < order(near, false));
        assert!(order(far, false) < order(near, true));
    }

    #[test]
    fn a_fading_actor_sorts_before_the_ground_shadow_and_after_the_zone_tiles() {
        use kuluu_render_core::element_sort::{GROUND_SHADOW_SORT_BIAS, ZONE_TILE_SORT_BIAS};
        let view = ViewRangefinder3d::from_world_from_view(&Affine3A::IDENTITY);
        let anchor = Vec3::new(0.0, 0.0, -10.0);
        let depth = sorting_info(anchor, composite_bias(false, true)).sort_distance(&view);
        let colour = sorting_info(anchor, composite_bias(false, false)).sort_distance(&view);
        assert!(depth < colour);
        assert!(colour < GROUND_SHADOW_SORT_BIAS - 10.0);
        assert!(depth > ZONE_TILE_SORT_BIAS - 10.0);
    }

    /// Builds a baseline app with a GPU-free render sub-app. The sub-app uses Bevy's render
    /// extraction and `Render` schedule, plus the transparent sort system of the core pipeline.
    fn baseline_render_app() -> App {
        let mut app = App::new();
        app.add_plugins(ExtractPlugin::<RenderApp>::new(
            |_, _| {},
            Render::base_schedule,
            Render.intern(),
            RenderSystems::ExtractCommands.intern(),
            RenderSystems::PostCleanup.intern(),
        ));
        let render = app.sub_app_mut(RenderApp);
        render.update_schedule = Some(Render.intern());
        render
            .init_resource::<ViewSortedRenderPhases<Transparent3d>>()
            .add_systems(
                Render,
                sort_phase_system::<Transparent3d>.in_set(RenderSystems::PhaseSort),
            );
        arrival_app_from(app, BaselineActorFadePlugin, false)
    }

    fn transparent_item(render: &mut World, main: Entity, mesh_center: Vec3) -> Transparent3d {
        Transparent3d {
            sorting_info: TransparentSortingInfo3d::Sorted {
                mesh_center,
                depth_bias: 0.0,
            },
            distance: 0.0,
            pipeline: CachedRenderPipelineId::INVALID,
            entity: (render.spawn_empty().id(), MainEntity::from(main)),
            draw_function: DrawFunctionId(0),
            batch_range: 0..1,
            extra_index: PhaseItemExtraIndex::None,
            indexed: false,
        }
    }

    #[test]
    fn the_sorted_phase_groups_each_fading_actor_with_its_depth_draws_first() {
        #[derive(Debug, Clone, Copy, PartialEq)]
        enum Draw {
            Depth(usize),
            Colour(usize),
            Unrelated,
        }

        let mut app = baseline_render_app();
        let anchors = [Vec3::new(0.5, 0.0, 10.0), Vec3::new(-0.5, 0.0, -40.0)];
        let mut draws = Vec::new();
        for (actor, &anchor) in anchors.iter().enumerate() {
            let wire = app.world_mut().spawn_empty().id();
            let (root, parts) = spawn_actor(&mut app);
            app.world_mut()
                .entity_mut(root)
                .insert(GlobalTransform::from_translation(anchor));
            publish(&mut app, wire, root);
            // Stale centres put each colour draw at the other actor and each depth draw in
            // front of its own actor, so only the pinned keys produce the expected order.
            let other = anchors[1 - actor];
            for (part, _) in parts {
                let depth = app.world().get::<Children>(part).unwrap()[0];
                assert!(app.world().get::<WholeActorFadeDepth>(depth).is_some());
                draws.push((part, other, Draw::Colour(actor)));
                draws.push((depth, anchor + Vec3::Z * 5.0, Draw::Depth(actor)));
            }
        }
        let unrelated = app.world_mut().spawn_empty().id();
        // Between the two actors' composite keys.
        let between = Vec3::new(0.0, 0.0, -15.0 + ACTOR_COMPOSITE_SORT_BIAS);
        draws.push((unrelated, between, Draw::Unrelated));
        let camera = app.world_mut().spawn_empty().id();

        let render = app.sub_app_mut(RenderApp).world_mut();
        let view = RetainedViewEntity::new(MainEntity::from(camera), None, 0);
        render.spawn(ExtractedView {
            retained_view_entity: view,
            clip_from_view: Mat4::IDENTITY,
            world_from_view: GlobalTransform::from_translation(Vec3::new(0.0, 1.5, 300.0)),
            clip_from_world: None,
            target_format: TextureFormat::Rgba8UnormSrgb,
            viewport: UVec4::ZERO,
            color_grading: default(),
            invert_culling: false,
        });
        let mut phase = SortedRenderPhase::default();
        for &(main, centre, _) in &draws {
            phase.add_retained(transparent_item(render, main, centre));
        }
        render
            .resource_mut::<ViewSortedRenderPhases<Transparent3d>>()
            .insert(view, phase);

        next_frame(&mut app);

        let render = app.sub_app(RenderApp).world();
        let sorted: Vec<Draw> = render.resource::<ViewSortedRenderPhases<Transparent3d>>()[&view]
            .items
            .values()
            .map(|item| {
                draws
                    .iter()
                    .find(|&&(main, _, _)| MainEntity::from(main) == item.entity.1)
                    .unwrap()
                    .2
            })
            .collect();
        use Draw::*;
        assert_eq!(
            sorted,
            [
                Depth(1),
                Depth(1),
                Colour(1),
                Colour(1),
                Unrelated,
                Depth(0),
                Depth(0),
                Colour(0),
                Colour(0),
            ]
        );
    }

    /// The sea sheets under a GM-hidden own character write depth, so they have to draw before
    /// its body. An actor that only fades keeps the band before the generator elements.
    #[test]
    fn the_sorted_phase_draws_a_translucent_body_and_its_shadow_after_the_water_sheets() {
        use kuluu_render_core::element_sort::{
            constant_key_distance, constant_order_key, transparent_sort_bias,
            GROUND_SHADOW_SORT_BIAS,
        };

        #[derive(Debug, Clone, Copy, PartialEq)]
        enum Draw {
            FadingDepth,
            FadingColour,
            Shadow,
            Sheet,
            DepthElement,
            HiddenDepth,
            HiddenColour,
            HiddenShadow,
            NamePlate,
        }
        use Draw::*;

        const AHEAD: f32 = 10.0;
        let element = |draw_priority, sort_offset| ffxi_dat::particle_gen::ParticleGeneratorDef {
            draw_priority,
            sort_offset,
            ..default()
        };
        let pinned = ffxi_dat::particle_gen::DrawPriority::Pinned;
        let mut app = baseline_render_app();
        let anchor = Vec3::new(0.0, 0.0, -AHEAD);
        let mut draws = Vec::new();
        let mut roots = Vec::new();
        for (visibility, depth_kind, colour_kind) in [
            (ActorVisibility::Shown, FadingDepth, FadingColour),
            (ActorVisibility::SelfTranslucent, HiddenDepth, HiddenColour),
        ] {
            let (root, parts) = spawn_actor(&mut app);
            app.world_mut()
                .entity_mut(root)
                .insert(GlobalTransform::from_translation(anchor));
            let wire = app
                .world_mut()
                .spawn((visibility, FfxiRenderRoot(root)))
                .id();
            publish(&mut app, wire, root);
            for (part, _) in parts {
                let depth = app.world().get::<Children>(part).unwrap()[0];
                draws.push((part, anchor, colour_kind));
                draws.push((depth, anchor, depth_kind));
            }
            roots.push(root);
        }
        let shadow = app
            .world_mut()
            .spawn(HiddenBodyShadow {
                actor_root: roots[1],
            })
            .id();
        draws.push((shadow, Vec3::ZERO, HiddenShadow));
        // Each other draw sits at the sort distance that its own plugin gives it.
        let at = |distance: f32| Vec3::new(0.0, 0.0, distance);
        let sheet_def = element(pinned, 10.0);
        let sheet = constant_key_distance(constant_order_key(&sheet_def).unwrap(), 0);
        let unkeyed = transparent_sort_bias(&element(pinned, 0.0), 1 << 24) - AHEAD;
        let near = element(ffxi_dat::particle_gen::DrawPriority::Depth, 0.0);
        for (distance, kind) in [
            (GROUND_SHADOW_SORT_BIAS - AHEAD, Shadow),
            (sheet, Sheet),
            (unkeyed, Sheet),
            (transparent_sort_bias(&near, 0) - 1.0, DepthElement),
            (kuluu_render_gfx::skybox::SKYBOX_RADIUS - AHEAD, NamePlate),
        ] {
            let main = app.world_mut().spawn_empty().id();
            draws.push((main, at(distance), kind));
        }
        let camera = app.world_mut().spawn_empty().id();

        let render = app.sub_app_mut(RenderApp).world_mut();
        let view = RetainedViewEntity::new(MainEntity::from(camera), None, 0);
        render.spawn(ExtractedView {
            retained_view_entity: view,
            clip_from_view: Mat4::IDENTITY,
            world_from_view: GlobalTransform::IDENTITY,
            clip_from_world: None,
            target_format: TextureFormat::Rgba8UnormSrgb,
            viewport: UVec4::ZERO,
            color_grading: default(),
            invert_culling: false,
        });
        let mut phase = SortedRenderPhase::default();
        for &(main, centre, _) in &draws {
            phase.add_retained(transparent_item(render, main, centre));
        }
        render
            .resource_mut::<ViewSortedRenderPhases<Transparent3d>>()
            .insert(view, phase);

        next_frame(&mut app);

        let render = app.sub_app(RenderApp).world();
        let sorted: Vec<Draw> = render.resource::<ViewSortedRenderPhases<Transparent3d>>()[&view]
            .items
            .values()
            .map(|item| {
                draws
                    .iter()
                    .find(|&&(main, _, _)| MainEntity::from(main) == item.entity.1)
                    .unwrap()
                    .2
            })
            .collect();
        assert_eq!(
            sorted,
            [
                FadingDepth,
                FadingDepth,
                FadingColour,
                FadingColour,
                Shadow,
                Sheet,
                DepthElement,
                Sheet,
                HiddenDepth,
                HiddenDepth,
                HiddenColour,
                HiddenColour,
                HiddenShadow,
                NamePlate,
            ]
        );
    }

    #[test]
    fn a_dismissal_fade_ramps_out_over_its_routine_frames() {
        let mut app = arrival_app(BaselineActorFadePlugin, false);
        let (root, parts) = spawn_actor(&mut app);
        let wire = app
            .world_mut()
            .spawn(WholeActorFade {
                elapsed: 0.0,
                actor_root: root,
                kind: WholeActorFadeKind::Dismissal { frames: 12 },
            })
            .id();
        app.update();
        let slot = parts[0].1;
        assert_eq!(gain(&mut app, slot), 1.0);
        for _ in 0..3 {
            next_frame(&mut app);
        }
        assert!((gain(&mut app, slot) - 0.5).abs() < 1e-3);
        for _ in 0..3 {
            next_frame(&mut app);
        }
        assert_eq!(gain(&mut app, slot), DEPARTED_GAIN);
        next_frame(&mut app);
        assert_eq!(gain(&mut app, slot), DEPARTED_GAIN);
        assert!(app.world().get::<WholeActorFade>(wire).is_some());
    }
}
