//! Screen-space haze FIELD pass for retail's 0x22 `Distortion` generator element. A distortion never
//! draws pixels of its own: it anchors a haze field at its attach site, and inside that field the
//! scene drawn so far is redrawn displaced. The footprint is built into the element — its center plus
//! four axis endpoints, scaled by the authored init scale — because type 0x22 deliberately bypasses
//! named-resource lookup: no mesh, image or sprite sheet is ever resolved for it, and the copy's
//! texture is this frame's scene. Retail-grounded in
//! `.agents/skills/retail-observe/references/2026-10-07-procedural-distortion.md`.
//! Coverage comes from raster interpolation of vertex alpha (center = the element's current alpha,
//! four rim vertices transparent) across a fan of four triangles — not a gradient texture. The authored
//! haze parameter translates the *drawn* fan along both draw axes while sampling coordinates stay on
//! the original footprint, and it stays put while the bound alpha track fades coverage in and out.
//!
//! Each fan draws in the transparent effect phase at its own depth among the other effect draws
//! ([`kuluu_render_core::scene_copy`]). It first copies its own screen box of the scene drawn so far
//! into a 256x256 target, then draws over the view sampling that copy, so effects drawn after it are
//! not displaced. Post-processing, nameplates and the interface come later. This is the reference's
//! per-element copy (`docs/screen-distortion-research-20261202.md` F3, F6;
//! `docs/screen-distortion-paired-observations-20261221.json`). It is a no-op unless a field is
//! alive ([`ActiveDistortion`]).
//!
//! Under MSAA the fan draws into the multi-sample buffer, which the main texture resolves from. The
//! copy reads the main texture, which holds the scene as of the last resolve: the opaque pass and
//! every transparent step that ran before the fan.

use bevy::platform::time::Instant;

use bevy::asset::{embedded_asset, AssetServer};
use bevy::core_pipeline::core_3d::CORE_3D_DEPTH_FORMAT;
use bevy::mesh::VertexBufferLayout;
use bevy::prelude::*;
use bevy::render::render_resource::{
    binding_types::{sampler as smp_entry, texture_2d},
    AddressMode, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
    BlendComponent, BlendFactor, BlendOperation, BlendState, Buffer, BufferDescriptor,
    BufferUsages, CachedRenderPipelineId, ColorTargetState, ColorWrites, CompareFunction,
    DepthBiasState, DepthStencilState, Extent3d, FilterMode, FragmentState, FrontFace, LoadOp,
    MultisampleState, Operations, PipelineCache, PrimitiveState, PrimitiveTopology,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, Sampler,
    SamplerBindingType, SamplerDescriptor, ShaderStages, StencilState, StoreOp, Texture,
    TextureDescriptor, TextureDimension, TextureFormat, TextureSampleType, TextureUsages,
    TextureView, TextureViewDescriptor, VertexFormat, VertexState, VertexStepMode,
};
use bevy::render::renderer::{RenderContext, RenderDevice, RenderQueue};
use bevy::render::view::{ExtractedView, Msaa, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Extract, Render, RenderApp, RenderStartup, RenderSystems};

use kuluu_render_core::scene_copy::{
    PhaseSlot, SceneCopyClass, SceneCopyDraw, SceneCopyDrawers, SceneCopyPlugin, SceneCopyQueue,
};

/// The element's built-in local footprint: its center and the four axis endpoints, in the element's
/// own units before the authored scale. Retail has no other geometry for this element type — that is
/// what lets it draw with no mesh or image bound at all (`.agents/skills/retail-observe/references/2026-10-07-procedural-distortion.md`,
/// "Footprint and scene sampling").
pub const FOOTPRINT_LOCAL: [[f32; 2]; 5] =
    [[0.0, 0.0], [-1.0, 0.0], [0.0, -1.0], [1.0, 0.0], [0.0, 1.0]];

/// The fan's four triangles as (center, rim, next rim) index triples into [`FOOTPRINT_LOCAL`]:
/// center, the four ordered rim points, and the first rim point again.
pub const FAN_TRIANGLES: [[usize; 3]; 4] = [[0, 1, 2], [0, 2, 3], [0, 3, 4], [0, 4, 1]];

/// Retail caps the intermediate capture at this many texels across an axis and magnifies it back over
/// the footprint, so a field wider than that shows coarse scene content (same record: "Capture
/// dimensions at or above 256 are reduced using 255 divided by the projected extent on that axis").
const CAPTURE_MAX_TEXELS_PER_AXIS: f32 = 255.0;
const CAPTURE_REDUCED_FROM_EXTENT_PX: f32 = 256.0;

/// The width of the alpha channel retail's tick keeps sampled values in: scaled by 255, negatives sent
/// to zero, held as one byte (same record, "Coverage, color and time"). Stepping through this is what
/// makes a fade quantise rather than glide.
const ALPHA_BYTE_MAX: f32 = 255.0;

/// The actor carrying a live field while it lives, and where that actor stood when the carry last
/// applied. Retail attaches g142's element to an actor
/// (`.agents/skills/retail-observe/references/2026-10-07-procedural-distortion.md`, "The clean global
/// generator g142"), so a directly armed field tracks that actor frame by frame instead of sitting
/// where the hit landed. Only translation is carried: the fan is built screen-facing from `center` by
/// [`build_fan`], so there is no geometry for a rotation to steer.
#[derive(Clone, Copy)]
pub struct FieldFollow {
    /// The anchor actor — the attach frame's own reference, not necessarily the routine's owner.
    pub actor: Entity,
    last_actor_pos: Option<Vec3>,
}

impl FieldFollow {
    /// A carry that has not seen its anchor yet: the first tick records where the actor stands and
    /// moves nothing, so a field armed before its anchor is measured stays at its attach site.
    pub fn new(actor: Entity) -> Self {
        Self {
            actor,
            last_actor_pos: None,
        }
    }
}

/// One live haze field. Main-world side; extracted verbatim each frame and drawn per-view.
#[derive(Clone)]
pub struct LiveField {
    /// World-space anchor — the generator's attach-frame origin (hit site).
    pub center: Vec3,
    /// Footprint half-size in world units: [`FOOTPRINT_LOCAL`]'s unit axes at the element's scale.
    pub half_extent: Vec2,
    /// The element's rotation about the view axis in radians, counterclockwise on screen. It turns
    /// the scaled footprint, not the haze offset: the reference's Barfira fans keep one scale and
    /// vary from 0.75 to 1.0 of the unturned width
    /// (`docs/world-render-retrial-observations-20261221.json`, row3_fan_0x22).
    pub roll: f32,
    /// sec2 0x32 HazeOffsetInitializer's authored offset (g142: 0.02). It shifts the drawn fan by
    /// this many world units along the camera's right and up axes. The footprint scale does not
    /// multiply it, and it is not a pixel or viewport-UV amount: depth and projection set how far
    /// the displaced image lands. West Ronfaure's bonfire haze (scale 1.7 x 2.0, offset 0.02) moves
    /// +0.02 on both view axes in reference draw logs
    /// (`docs/effects-haze-strength-reanalysis-impl-haze-w52-20261206.json`).
    pub haze_offset: f32,
    pub started_at: Instant,
    pub duration_secs: f32,
    /// sec2 0x2D KeyFrameValueSetup — the alpha track over life (g142 binds k143). It fades coverage
    /// only; in that authored path it never scales the haze translation. `None` = constant full alpha.
    pub envelope: Option<ffxi_dat::particle_gen::KeyFrameTrack>,
    /// Motion carry while an anchor actor lives; dropped when that actor is gone, which leaves the
    /// field finishing its authored life in world space rather than vanishing with it.
    pub follow: Option<FieldFollow>,
    /// Which generator emitted this field — the key that lets `0x1E ParticleDampen` reach it exactly as
    /// it force-expires that generator's live particles. See [`EffectHandle`] and
    /// [`ActiveDistortion::dampen_owned_by`].
    pub owned_by: Option<EffectHandle>,
    /// `center` is in view space (x right, y up, -z forward) and the fan draws with
    /// [`element_clip`], not the scene camera. See [`field_projection`].
    pub camera_space: bool,
    /// The center vertex colour in the half-scale the fan's doubled modulate reads, where
    /// [`FAN_RIM_VERTEX_RGB`] leaves the scene copy untouched.
    pub center_rgb: Vec3,
}

/// The cotangent of half the vertical field of view a camera-space element draws with: 350 / 192.
/// The pinned reference uses it for elements with billboard bits 0x1, 0x4 and 0x8 and none of
/// 0x1C0, whatever the scene camera's field of view: live fans show `P[5]` 1.8229 while the scene
/// shows 2.0142 (`docs/camera-space-distortion-observations-20261220.json`).
pub const ELEMENT_PROJECTION_COT_HALF_FOV: f32 = 350.0 / 192.0;

/// The view depth at which the reference draws a camera-space element that lies nearer.
const CAMERA_SPACE_MIN_DRAW_DEPTH: f32 = 0.20;

/// How much larger a camera-space element's draw matrix is than its view position. The pinned
/// reference moves an element nearer than [`CAMERA_SPACE_MIN_DRAW_DEPTH`] out to that depth and
/// grows x, y and the matrix diagonal by the same ratio, so its projected centre stays. The haze
/// offset is added to the grown matrix. The two off-diagonal terms do not grow
/// (`docs/camera-space-haze-size-rule-implement-084c-w675-20261226.json`).
fn camera_space_draw_scale(depth: f32) -> f32 {
    let depth = depth.abs();
    if depth > 0.0 && depth < CAMERA_SPACE_MIN_DRAW_DEPTH {
        CAMERA_SPACE_MIN_DRAW_DEPTH / depth
    } else {
        1.0
    }
}

/// The scene projection with its focal terms replaced by the element projection's. The aspect
/// ratio and every depth term stay the scene camera's.
pub fn element_clip(scene_clip: Mat4) -> Mat4 {
    let mut clip = scene_clip;
    let k = ELEMENT_PROJECTION_COT_HALF_FOV / scene_clip.y_axis.y;
    clip.x_axis.x *= k;
    clip.y_axis.y *= k;
    clip
}

/// The view and projection pair a field's fan is built with: the scene's for a world field, and
/// the identity view for a camera-space field, whose drawn fan then takes [`element_clip`]
/// ([`build_fan`]).
pub fn field_projection(field: &LiveField, world_from_view: Mat4, clip: Mat4) -> (Mat4, Mat4) {
    if field.camera_space {
        (Mat4::IDENTITY, clip)
    } else {
        (world_from_view, clip)
    }
}

impl LiveField {
    /// Life progress, computed retail-side as one minus remaining life over initial life.
    fn progress(&self, now: Instant) -> f32 {
        let elapsed = (now - self.started_at).as_secs_f32();
        (elapsed / self.duration_secs.max(1e-6)).clamp(0.0, 1.0)
    }

    /// The element's current alpha as the graphics pipeline holds it: the track is sampled linearly,
    /// scaled by 255, negatives clamped to zero and the result kept in 8 bits (same record, "Coverage,
    /// color and time"). Quantizing here rather than keeping a float is what makes the fade step.
    pub fn alpha_byte(&self, now: Instant) -> u8 {
        let sampled = self
            .envelope
            .as_ref()
            .map(|track| track.sample(self.progress(now)))
            .unwrap_or(1.0);
        (sampled * ALPHA_BYTE_MAX).clamp(0.0, ALPHA_BYTE_MAX) as u8
    }

    /// The center vertex's alpha — the fan rim is transparent, so this is the field's peak coverage.
    fn center_alpha(&self, now: Instant) -> f32 {
        self.alpha_byte(now) as f32 / ALPHA_BYTE_MAX
    }

    fn is_expired(&self, now: Instant) -> bool {
        now >= self.started_at + std::time::Duration::from_secs_f32(self.duration_secs.max(0.0))
    }
}

/// The generator a field answers to. Routine-spawned generators are addressed as `(owner, id)` — that
/// is how `StopParticleGeneratorRoutine` and `0x1E ParticleDampen` name them in
/// `research/xim EffectRoutineInstance.kt handleParticleEffectDampen` — and the field carries the same
/// pair so those stages do not stop at the particle half of an effect. The two lifecycle verbs stay
/// distinct, as retail keeps them: Stop leaves this field to play out its authored life just as it
/// leaves live particles, while dampen force-expires it together with them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectHandle {
    /// The entity the routine ran on, which is how `RoutineOrigin` keys a generator too.
    pub owner: Entity,
    /// The generator chunk id the stage named.
    pub generator: [u8; 4],
}

/// Main-world: the live distortion fields. Pushed by `spawn_particle_generators` when a 0x22 def
/// spawns; pruned here on life expiry and reset (insert [`Default`]) by zone teardown like every
/// other transient effect resource.
#[derive(Resource, Default)]
pub struct ActiveDistortion {
    pub fields: Vec<LiveField>,
}

impl ActiveDistortion {
    pub fn push(&mut self, field: LiveField) {
        self.fields.push(field);
    }

    /// Force-expire the fields one generator owns, which is what `0x1E ParticleDampen` does to the
    /// live particles of the generator it names. Returns how many fields went; fields of other
    /// generators, and any armed without a handle, are left alone.
    pub fn dampen_owned_by(&mut self, owner: Entity, gen_id: [u8; 4]) -> usize {
        let before = self.fields.len();
        self.fields.retain(|f| {
            !f.owned_by
                .is_some_and(|h| h.owner == owner && h.generator == gen_id)
        });
        before - self.fields.len()
    }
}

/// Carries each live field with its anchor actor while that actor is present. When the actor is gone
/// the carry drops, leaving the field's own life clock to finish in world space — the field stops
/// tracking rather than disappearing early.
fn carry_attached_distortion_fields(
    q_actor: Query<&GlobalTransform>,
    mut distortion: ResMut<ActiveDistortion>,
) {
    for field in &mut distortion.fields {
        let Some(follow) = field.follow.as_mut() else {
            continue;
        };
        let Ok(actor) = q_actor.get(follow.actor) else {
            field.follow = None;
            continue;
        };
        let here = actor.translation();
        if let Some(there) = follow.last_actor_pos {
            field.center += here - there;
        }
        follow.last_actor_pos = Some(here);
    }
}

fn prune_distortion_fields(mut d: ResMut<ActiveDistortion>) {
    let now = Instant::now();
    d.fields.retain(|f| !f.is_expired(now));
}

/// What one field drew in the last frame that drew any. Harness readout only: nothing reads it back
/// into the pass.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldDrawRecord {
    /// The field's world anchor at draw time.
    pub center: Vec3,
    pub half_extent: Vec2,
    pub haze_offset: f32,
    /// The center vertex alpha byte; the fan rim is always transparent.
    pub alpha_byte: u8,
    /// The generator that emitted the field, when it has one.
    pub generator: Option<[u8; 4]>,
    /// False when the field contributed no triangles: faded out, behind the near plane, or empty.
    pub drawn: bool,
    /// Shifted minus unshifted center vertex, in NDC. Zero when not drawn.
    pub displacement_ndc: Vec2,
    /// The same displacement in viewport pixels.
    pub displacement_px: Vec2,
    /// Projected bounding box of the unshifted footprint, in viewport pixels.
    pub footprint_px: Vec2,
    /// Texels per axis the footprint's copy fills in the 256x256 target.
    pub capture_texels: Vec2,
    /// Where the fan drew among the transparent phase items. `None` until its draw ran.
    pub phase_slot: Option<PhaseSlot>,
    /// Seconds since the field started.
    pub age_secs: f32,
    /// Unshifted center vertex in viewport pixels, origin top left. Zero when not drawn.
    pub center_px: Vec2,
}

/// The fields of the last frame that drew any, shared between the render world that fills it and the
/// main world that reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DistortionDrawRecord {
    /// Counts frames that drew at least one field.
    pub draw_seq: u64,
    /// Counts frames of the operator view, with or without a field. An occluded window draws none.
    pub view_seq: u64,
    /// The [`Self::view_seq`] of the frame that `fields` belongs to.
    pub fields_view_seq: u64,
    pub viewport_px: Vec2,
    pub fields: Vec<FieldDrawRecord>,
}

/// Shared handle to the latest [`DistortionDrawRecord`]. The same value is a resource in both worlds.
#[derive(Resource, Clone, Default)]
pub struct DistortionDrawLog(std::sync::Arc<std::sync::Mutex<DistortionDrawRecord>>);

impl DistortionDrawLog {
    /// The latest record, or `None` when the lock is poisoned.
    pub fn snapshot(&self) -> Option<DistortionDrawRecord> {
        self.0.lock().ok().map(|record| record.clone())
    }

    /// Counts one frame of the operator view.
    fn record_view(&self) {
        if let Ok(mut record) = self.0.lock() {
            record.view_seq += 1;
        }
    }

    fn record_frame(&self, viewport_px: Vec2, fields: Vec<FieldDrawRecord>) {
        if let Ok(mut record) = self.0.lock() {
            record.draw_seq += 1;
            record.fields_view_seq = record.view_seq;
            record.viewport_px = viewport_px;
            record.fields = fields;
        }
    }

    fn record_slot(&self, field: usize, slot: PhaseSlot) {
        if let Ok(mut record) = self.0.lock() {
            if let Some(field) = record.fields.get_mut(field) {
                field.phase_slot = Some(slot);
            }
        }
    }
}

/// The record for one field given the fan `build_fan` produced for it. The center vertex leads the
/// fan, and its shifted-minus-unshifted gap is the displacement every other vertex shares.
pub fn field_draw_record(
    field: &LiveField,
    now: Instant,
    fan: Option<&[FanVertex]>,
    viewport_px: Vec2,
) -> FieldDrawRecord {
    let mut record = FieldDrawRecord {
        center: field.center,
        half_extent: field.half_extent,
        haze_offset: field.haze_offset,
        alpha_byte: field.alpha_byte(now),
        generator: field.owned_by.map(|h| h.generator),
        drawn: false,
        displacement_ndc: Vec2::ZERO,
        displacement_px: Vec2::ZERO,
        footprint_px: Vec2::ZERO,
        capture_texels: Vec2::ZERO,
        phase_slot: None,
        age_secs: now
            .saturating_duration_since(field.started_at)
            .as_secs_f32(),
        center_px: Vec2::ZERO,
    };
    if let Some(fan) = fan {
        let Some(center) = fan.first() else {
            return record;
        };
        let (lo, hi) = fan.iter().fold(
            (Vec2::splat(f32::MAX), Vec2::splat(-f32::MAX)),
            |(lo, hi), v| (lo.min(v.sample_ndc), hi.max(v.sample_ndc)),
        );
        let extent_ndc = hi - lo;
        let half_viewport = viewport_px * 0.5;
        record.drawn = true;
        record.displacement_ndc = center.pos_shifted - center.sample_ndc;
        record.displacement_px = record.displacement_ndc * half_viewport;
        record.footprint_px = extent_ndc * half_viewport;
        record.capture_texels = copy_texels(record.footprint_px);
        record.center_px = Vec2::new(
            (center.sample_ndc.x * 0.5 + 0.5) * viewport_px.x,
            (0.5 - center.sample_ndc.y * 0.5) * viewport_px.y,
        );
    }
    record
}

/// Render-world snapshot of the live fields (extracted from [`ActiveDistortion`]).
#[derive(Resource, Default)]
struct DistortionPassData {
    fields: Vec<LiveField>,
    /// The operator camera's main-world entity — only its primary view is distorted.
    operator_cam: Option<Entity>,
}

fn extract_distortion(
    mut data: ResMut<DistortionPassData>,
    src: Extract<Res<ActiveDistortion>>,
    operator_cameras: Extract<Query<Entity, With<kuluu_render_core::view_camera::OperatorCamera>>>,
) {
    data.fields.clone_from(&src.fields);
    data.operator_cam = operator_cameras.iter().next();
}

/// One fan vertex. `FAN_TRIANGLES` × 3 vertices per field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FanVertex {
    /// Projected corner with the haze translation applied (drawn position).
    pub pos_shifted: Vec2,
    /// NDC depth of the drawn corner (reversed: 1 is the near plane). The fan tests it against the
    /// scene depth and writes none.
    pub depth: f32,
    /// The same corner without the translation. It is not uploaded: [`FanVertex::copy_uv`] is
    /// where it lands in the fan's copy, so what shows inside the fan is scene content from the
    /// original footprint.
    pub sample_ndc: Vec2,
    /// Where [`FanVertex::sample_ndc`] lands in the 256x256 copy of the fan's box.
    pub copy_uv: Vec2,
    pub vertex_alpha: f32,
    pub vertex_rgb: Vec3,
}

/// Floats written per [`FanVertex`], and the attribute order `distortion.wesl` expects.
pub const FAN_VERTEX_FLOATS: usize = 9;
const FAN_VERTEX_BYTES: usize = FAN_VERTEX_FLOATS * std::mem::size_of::<f32>();

/// The vertex RGB of the four rim vertices and the closing vertex. The fan's colour op is a
/// doubled modulate of the scene copy and the vertex colour, so this value leaves the copy
/// untouched. The center takes [`LiveField::center_rgb`], the element's own colour: the reference's
/// Atomos haze fans carry it in the center vertex
/// (`docs/distortion-element-colour-implement-b978-w26-20261222.json`).
pub const FAN_RIM_VERTEX_RGB: f32 = 128.0 / 255.0;

fn fan_vertex_bytes(v: &FanVertex, out: &mut Vec<u8>) {
    for value in [
        v.pos_shifted.x,
        v.pos_shifted.y,
        v.depth,
        v.copy_uv.x,
        v.copy_uv.y,
        v.vertex_alpha,
        v.vertex_rgb.x,
        v.vertex_rgb.y,
        v.vertex_rgb.z,
    ] {
        out.extend_from_slice(&value.to_le_bytes());
    }
}

/// Project one footprint point (its local unit axes scaled by the field's authored extent) through the
/// view, to NDC x, y and depth. `Some` only when the point survives the near plane; a billboard basis
/// comes from `world_from_view`, so the footprint faces the camera like every other hi14 element.
/// `turn` is the cosine and sine that turn the scaled footprint. `offset` is a world-unit shift
/// along the camera's right and up axes, added after the scale.
fn project_footprint_point(
    world_from_view: Mat4,
    clip: Mat4,
    center: Vec3,
    half: Vec2,
    turn: Vec2,
    local: [f32; 2],
    offset: Vec2,
) -> Option<Vec3> {
    let right = world_from_view.col(0).truncate();
    let up = world_from_view.col(1).truncate();
    let turned = turn.rotate(Vec2::from(local) * half);
    let point = center + right * (turned.x + offset.x) + up * (turned.y + offset.y);
    let c = clip * world_from_view.inverse() * point.extend(1.0);
    if c.w <= 1e-6 {
        return None;
    }
    Some(c.truncate() / c.w)
}

/// Texels per axis of the reference's offscreen copy target, which every fan copy shares
/// (`docs/screen-distortion-research-20261202.md` F2).
pub const COPY_TARGET_TEXELS: f32 = 256.0;

/// The texels per axis a fan's copy fills for a screen box `extent_px` wide and high. Below
/// [`CAPTURE_REDUCED_FROM_EXTENT_PX`] the copy is one texel per screen pixel; from there up it holds
/// [`CAPTURE_MAX_TEXELS_PER_AXIS`] however wide the box gets, so a large fan shows coarse content.
pub fn copy_texels(extent_px: Vec2) -> Vec2 {
    let axis = |px: f32| {
        if px >= CAPTURE_REDUCED_FROM_EXTENT_PX {
            CAPTURE_MAX_TEXELS_PER_AXIS
        } else {
            px.max(1.0)
        }
    };
    Vec2::new(axis(extent_px.x), axis(extent_px.y))
}

/// NDC (y up) to viewport pixels (origin top left).
fn ndc_to_px(ndc: Vec2, viewport_px: Vec2) -> Vec2 {
    Vec2::new(
        (ndc.x * 0.5 + 0.5) * viewport_px.x,
        (0.5 - ndc.y * 0.5) * viewport_px.y,
    )
}

/// The screen box one fan copies: the projected bounding box of its unshifted footprint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FanCopy {
    /// Top-left corner of the box in viewport pixels.
    pub min_px: Vec2,
    pub extent_px: Vec2,
    /// Texels of the 256x256 target the box fills, from [`copy_texels`].
    pub texels: Vec2,
}

impl FanCopy {
    /// The box of `fan`'s sampling points. `None` for an empty fan or a box with no area.
    pub fn of(fan: &[FanVertex], viewport_px: Vec2) -> Option<Self> {
        let (lo, hi) = fan.iter().fold(
            (Vec2::splat(f32::MAX), Vec2::splat(-f32::MAX)),
            |(lo, hi), v| {
                let px = ndc_to_px(v.sample_ndc, viewport_px);
                (lo.min(px), hi.max(px))
            },
        );
        let extent_px = hi - lo;
        (extent_px.x > 0.0 && extent_px.y > 0.0).then(|| FanCopy {
            min_px: lo,
            extent_px,
            texels: copy_texels(extent_px),
        })
    }

    /// Where a viewport pixel inside the box lands in the copy target, as a texture coordinate.
    pub fn copy_uv(&self, px: Vec2) -> Vec2 {
        (px - self.min_px) / self.extent_px * self.texels / COPY_TARGET_TEXELS
    }

    /// The copy quad as two triangles of (target NDC, source UV): the box's part of the scene
    /// drawn into the top-left `texels` of the 256x256 target.
    pub fn quad(&self, viewport_px: Vec2) -> [[f32; 4]; 6] {
        let size = self.texels / COPY_TARGET_TEXELS * 2.0;
        let (x0, y0, x1, y1) = (-1.0, 1.0, -1.0 + size.x, 1.0 - size.y);
        let uv0 = self.min_px / viewport_px;
        let uv1 = (self.min_px + self.extent_px) / viewport_px;
        let tl = [x0, y0, uv0.x, uv0.y];
        let tr = [x1, y0, uv1.x, uv0.y];
        let bl = [x0, y1, uv0.x, uv1.y];
        let br = [x1, y1, uv1.x, uv1.y];
        [tl, bl, tr, tr, bl, br]
    }
}

/// The fan for one field: the five projected footprint points joined center→rim in [`FAN_TRIANGLES`],
/// drawn at the haze-translated position while sampling stays on the untranslated projection. `None`
/// when anything of the footprint falls behind the near plane, or once the bounding box has no area —
/// untouched pixels either way.
pub fn build_fan(
    world_from_view: Mat4,
    clip: Mat4,
    field: &LiveField,
    now: Instant,
    viewport_px: Vec2,
) -> Option<Vec<FanVertex>> {
    let center_alpha = field.center_alpha(now);
    if center_alpha <= 0.0 {
        return None;
    }
    // The reference adds the haze offset to the element matrix translation after the scale, so the
    // fan moves the same world distance whatever the footprint size. Both draw axes take it;
    // sampling must not. A camera-space element's offset is added to its grown draw matrix, so in view
    // units it is smaller. So is the sine of its roll, which the growth leaves out: a turned fan
    // narrows by the cosine and gains less width from the sine.
    // Such an element draws with the element projection, but the reference finds its screen copy with
    // the scene projection of the frame. The copy boxes are therefore larger and further apart than the
    // fans by the ratio of the two.
    let mut turn = Vec2::from_angle(field.roll);
    let (draw_scale, draw_clip) = if field.camera_space {
        (camera_space_draw_scale(field.center.z), element_clip(clip))
    } else {
        (1.0, clip)
    };
    turn.y /= draw_scale;
    let haze = Vec2::splat(field.haze_offset / draw_scale);

    let mut shifted = [Vec3::ZERO; 5];
    let mut unshifted = [Vec2::ZERO; 5];
    for i in 0..5 {
        let project = |clip, offset| {
            project_footprint_point(
                world_from_view,
                clip,
                field.center,
                field.half_extent,
                turn,
                FOOTPRINT_LOCAL[i],
                offset,
            )
        };
        let (Some(s), Some(u)) = (project(draw_clip, haze), project(clip, Vec2::ZERO)) else {
            return None;
        };
        shifted[i] = s;
        unshifted[i] = u.truncate();
    }

    let mut fan = Vec::with_capacity(FAN_TRIANGLES.len() * 3);
    for tri in FAN_TRIANGLES.iter() {
        for &idx in tri.iter() {
            let is_center = FOOTPRINT_LOCAL[idx][0] == 0.0 && FOOTPRINT_LOCAL[idx][1] == 0.0;
            fan.push(FanVertex {
                pos_shifted: shifted[idx].truncate(),
                // A camera-space field projects through the element projection, whose depth is
                // not the scene's; it keeps drawing over everything, as it did before the fan
                // tested depth.
                depth: if field.camera_space {
                    1.0
                } else {
                    shifted[idx].z
                },
                sample_ndc: unshifted[idx],
                copy_uv: Vec2::ZERO,
                vertex_alpha: if is_center { center_alpha } else { 0.0 },
                vertex_rgb: if is_center {
                    field.center_rgb
                } else {
                    Vec3::splat(FAN_RIM_VERTEX_RGB)
                },
            });
        }
    }
    let copy = FanCopy::of(&fan, viewport_px)?;
    for v in &mut fan {
        v.copy_uv = copy.copy_uv(ndc_to_px(v.sample_ndc, viewport_px));
    }
    Some(fan)
}

/// View-space z of a field's anchor, the key its fan sorts by among the transparent items.
pub fn field_sort_distance(field: &LiveField, world_from_view: Mat4) -> f32 {
    if field.camera_space {
        field.center.z * camera_space_draw_scale(field.center.z)
    } else {
        world_from_view.inverse().transform_point3(field.center).z
    }
}

fn texture_sampler_bgl(label: &'static str) -> BindGroupLayoutDescriptor {
    BindGroupLayoutDescriptor::new(
        label,
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                smp_entry(SamplerBindingType::Filtering),
            ),
        ),
    )
}

/// GPU handles shared by the fan draws, created once at `RenderStartup`. The copy target is created
/// lazily in the view's format; the vertex buffers grow with the number of fans drawing.
#[derive(Resource)]
struct DistortionPassGpu {
    field_shader: Handle<Shader>,
    copy_shader: Handle<Shader>,
    field_bgl: BindGroupLayoutDescriptor,
    copy_bgl: BindGroupLayoutDescriptor,
    /// Reads the fan's copy, filtered linearly and clamped at the target's edge.
    fan_sampler: Sampler,
    /// Reads the scene. The reference copy stage mirrors and filters linearly
    /// (`docs/screen-distortion-research-20261202.md` F3 step 4).
    copy_sampler: Sampler,
    copy_target: Option<(TextureFormat, Texture, TextureView)>,
    fan_buffer: GrowBuffer,
    copy_buffer: GrowBuffer,
}

/// A vertex buffer that grows to the largest frame and never shrinks.
struct GrowBuffer {
    label: &'static str,
    buffer: Buffer,
    capacity: u64,
}

impl GrowBuffer {
    fn new(device: &RenderDevice, label: &'static str) -> Self {
        Self {
            label,
            buffer: Self::create(device, label, 1024),
            capacity: 1024,
        }
    }

    fn create(device: &RenderDevice, label: &'static str, size: u64) -> Buffer {
        device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn write(&mut self, device: &RenderDevice, queue: &RenderQueue, bytes: &[u8]) {
        let needed = bytes.len() as u64;
        if needed > self.capacity {
            self.capacity = needed.next_power_of_two();
            self.buffer.destroy();
            self.buffer = Self::create(device, self.label, self.capacity);
        }
        queue.write_buffer(&self.buffer, 0, bytes);
    }
}

impl DistortionPassGpu {
    fn new(device: &RenderDevice, asset_server: &AssetServer) -> Self {
        let fan_sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("distortion_fan_sampler"),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let copy_sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("distortion_copy_sampler"),
            address_mode_u: AddressMode::MirrorRepeat,
            address_mode_v: AddressMode::MirrorRepeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        Self {
            field_shader: asset_server.load("embedded://kuluu_render_gfx/distortion.wesl"),
            copy_shader: asset_server.load("embedded://kuluu_render_gfx/distortion_copy.wesl"),
            field_bgl: texture_sampler_bgl("distortion_field_bgl"),
            copy_bgl: texture_sampler_bgl("distortion_copy_bgl"),
            fan_sampler,
            copy_sampler,
            copy_target: None,
            fan_buffer: GrowBuffer::new(device, "distortion_fan_vertices"),
            copy_buffer: GrowBuffer::new(device, "distortion_copy_vertices"),
        }
    }

    /// The 256x256 copy target in `format`, recreated when the view format changes.
    fn ensure_copy_target(&mut self, device: &RenderDevice, format: TextureFormat) {
        if self
            .copy_target
            .as_ref()
            .is_some_and(|(f, ..)| *f == format)
        {
            return;
        }
        if let Some((_, old, _)) = self.copy_target.take() {
            old.destroy();
        }
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("distortion_copy_target"),
            size: Extent3d {
                width: COPY_TARGET_TEXELS as u32,
                height: COPY_TARGET_TEXELS as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&TextureViewDescriptor {
            label: Some("distortion_copy_target_view"),
            ..Default::default()
        });
        self.copy_target = Some((format, texture, view));
    }
}

/// Four triangles per fan.
const VERTICES_PER_FIELD: u32 = (FAN_TRIANGLES.len() * 3) as u32;
/// Two triangles per copy quad.
const VERTICES_PER_COPY: u32 = 6;
const COPY_VERTEX_BYTES: usize = 4 * std::mem::size_of::<f32>();

fn fan_vertex_layout() -> VertexBufferLayout {
    VertexBufferLayout::from_vertex_formats(
        VertexStepMode::Vertex,
        [
            VertexFormat::Float32x3,
            VertexFormat::Float32x2,
            VertexFormat::Float32,
            VertexFormat::Float32x3,
        ],
    )
}

fn copy_vertex_layout() -> VertexBufferLayout {
    VertexBufferLayout::from_vertex_formats(
        VertexStepMode::Vertex,
        [VertexFormat::Float32x2, VertexFormat::Float32x2],
    )
}

fn field_pipeline_descriptor(
    shader: &Handle<Shader>,
    bgl: &BindGroupLayoutDescriptor,
    format: TextureFormat,
    samples: u32,
) -> RenderPipelineDescriptor {
    RenderPipelineDescriptor {
        label: Some("distortion_field".into()),
        layout: vec![bgl.clone()],
        vertex: VertexState {
            shader: shader.clone(),
            entry_point: Some("vs".into()),
            buffers: vec![fan_vertex_layout()],
            ..Default::default()
        },
        fragment: Some(FragmentState {
            constants: Default::default(),
            shader: shader.clone(),
            entry_point: Some("fs".into()),
            shader_defs: Vec::new(),
            targets: vec![Some(ColorTargetState {
                format,
                // The fan's own coverage decides how much displaced scene shows; outside it the pixel
                // stays as drawn. Same factors retail uses for this element (src-alpha / inv-src-alpha).
                blend: Some(BlendState {
                    color: BlendComponent {
                        operation: BlendOperation::Add,
                        src_factor: BlendFactor::SrcAlpha,
                        dst_factor: BlendFactor::OneMinusSrcAlpha,
                    },
                    alpha: BlendComponent {
                        operation: BlendOperation::Add,
                        src_factor: BlendFactor::One,
                        dst_factor: BlendFactor::OneMinusSrcAlpha,
                    },
                }),
                write_mask: ColorWrites::ALL,
            })],
        }),
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            // The fan's winding follows the projection basis, which flips with handedness; nothing
            // here needs back-face culling.
            front_face: FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        // The reference fan pass tests depth and writes none
        // (`docs/screen-distortion-research-20261202.md` F3 step 8). Bevy's depth is reversed.
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(CompareFunction::GreaterEqual),
            stencil: StencilState::default(),
            bias: DepthBiasState::default(),
        }),
        multisample: MultisampleState {
            count: samples,
            ..Default::default()
        },
        immediate_size: 0,
        zero_initialize_workgroup_memory: true,
    }
}

fn copy_pipeline_descriptor(
    shader: &Handle<Shader>,
    bgl: &BindGroupLayoutDescriptor,
    format: TextureFormat,
) -> RenderPipelineDescriptor {
    RenderPipelineDescriptor {
        label: Some("distortion_copy".into()),
        layout: vec![bgl.clone()],
        vertex: VertexState {
            shader: shader.clone(),
            entry_point: Some("vs".into()),
            buffers: vec![copy_vertex_layout()],
            ..Default::default()
        },
        fragment: Some(FragmentState {
            constants: Default::default(),
            shader: shader.clone(),
            entry_point: Some("fs".into()),
            shader_defs: Vec::new(),
            targets: vec![Some(ColorTargetState {
                format,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
        }),
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: MultisampleState::default(),
        immediate_size: 0,
        zero_initialize_workgroup_memory: true,
    }
}

/// This frame's fans of the operator view, uploaded and queued in [`SceneCopyQueue`].
#[derive(Resource, Default)]
struct FanBatch {
    /// Render-world entity of the view the fans belong to.
    view: Option<Entity>,
    copy_pipeline: Option<CachedRenderPipelineId>,
    field_pipeline: Option<CachedRenderPipelineId>,
    /// The draw-log record index of each queued fan.
    records: Vec<usize>,
}

/// Pipelines by view colour format and sample count.
#[derive(Resource, Default)]
struct FanPipelines(
    Vec<(
        TextureFormat,
        u32,
        CachedRenderPipelineId,
        CachedRenderPipelineId,
    )>,
);

/// Builds the operator view's fans, uploads their copy quads and fan vertices, and queues one
/// scene-copy draw per fan. Only the operator camera's primary view carries the effect; every
/// other 3D camera (launcher, minimap bake, ...) skips, as `nameplate_final_pass` does.
fn prepare_distortion_fans(
    views: Query<(Entity, &ExtractedView, &ViewTarget, Option<&Msaa>)>,
    (data, log): (Res<DistortionPassData>, Res<DistortionDrawLog>),
    (mut gpu, mut pipelines, mut batch): (
        ResMut<DistortionPassGpu>,
        ResMut<FanPipelines>,
        ResMut<FanBatch>,
    ),
    mut queue_draws: ResMut<SceneCopyQueue>,
    (device, queue, pipeline_cache): (Res<RenderDevice>, Res<RenderQueue>, Res<PipelineCache>),
) {
    *batch = FanBatch::default();
    let Some(operator_cam) = data.operator_cam else {
        return;
    };
    // `ExtractedView` is a render-world entity; the main-world camera is its retained entity.
    let Some((view_entity, ev, target, msaa)) = views.iter().find(|(_, ev, ..)| {
        ev.retained_view_entity.main_entity.id() == operator_cam
            && ev.retained_view_entity.subview_index == 0
    }) else {
        return;
    };
    log.record_view();
    // The pipelines queue before the empty check, so the first effect does not compile them.
    let format = target.main_texture_format();
    let samples = msaa.map_or(1, Msaa::samples);
    let (field_id, copy_id) = match pipelines
        .0
        .iter()
        .find(|(f, s, ..)| *f == format && *s == samples)
    {
        Some(&(_, _, field, copy)) => (field, copy),
        None => {
            let field = pipeline_cache.queue_render_pipeline(field_pipeline_descriptor(
                &gpu.field_shader,
                &gpu.field_bgl,
                format,
                samples,
            ));
            let copy = pipeline_cache.queue_render_pipeline(copy_pipeline_descriptor(
                &gpu.copy_shader,
                &gpu.copy_bgl,
                format,
            ));
            pipelines.0.push((format, samples, field, copy));
            (field, copy)
        }
    };

    if data.fields.is_empty() {
        return;
    }
    gpu.ensure_copy_target(&device, format);

    let size = target.main_texture().size();
    let viewport_px = Vec2::new(size.width as f32, size.height as f32);
    let world_from_view = ev.world_from_view.to_matrix();
    let now = Instant::now();
    let mut fan_bytes = Vec::new();
    let mut copy_bytes = Vec::new();
    let mut records = Vec::with_capacity(data.fields.len());
    for field in &data.fields {
        let (view, projection) = field_projection(field, world_from_view, ev.clip_from_view);
        let fan = build_fan(view, projection, field, now, viewport_px);
        let copy = fan.as_deref().and_then(|fan| FanCopy::of(fan, viewport_px));
        if let (Some(fan), Some(copy)) = (fan.as_deref(), copy) {
            for v in fan {
                fan_vertex_bytes(v, &mut fan_bytes);
            }
            for v in copy.quad(viewport_px) {
                for value in v {
                    copy_bytes.extend_from_slice(&value.to_le_bytes());
                }
            }
            queue_draws.push(
                view_entity,
                SceneCopyDraw {
                    distance: field_sort_distance(field, world_from_view),
                    class: SceneCopyClass::Fan,
                    index: batch.records.len() as u32,
                },
            );
            batch.records.push(records.len());
        }
        records.push(field_draw_record(field, now, fan.as_deref(), viewport_px));
    }
    log.record_frame(viewport_px, records);
    if batch.records.is_empty() {
        return;
    }
    gpu.fan_buffer.write(&device, &queue, &fan_bytes);
    gpu.copy_buffer.write(&device, &queue, &copy_bytes);
    batch.view = Some(view_entity);
    batch.field_pipeline = Some(field_id);
    batch.copy_pipeline = Some(copy_id);
}

/// The [`SceneCopyClass::Fan`] drawer: copies fan `index`'s screen box of the scene drawn so far into
/// the 256x256 target, then draws the fan over the view sampling that copy. The pair runs at the
/// fan's place among the transparent items, so effects drawn later are not in its copy.
fn draw_fan(world: &World, view: Entity, index: u32, slot: PhaseSlot, ctx: &mut RenderContext) {
    let batch = world.resource::<FanBatch>();
    let gpu = world.resource::<DistortionPassGpu>();
    let cache = world.resource::<PipelineCache>();
    let device = world.resource::<RenderDevice>();
    if batch.view != Some(view) {
        return;
    }
    let (Some(target), Some(depth)) = (
        world.get::<ViewTarget>(view),
        world.get::<ViewDepthStencilTexture>(view),
    ) else {
        return;
    };
    let (Some(copy_pipeline), Some(field_pipeline), Some((.., copy_view))) = (
        batch
            .copy_pipeline
            .and_then(|id| cache.get_render_pipeline(id)),
        batch
            .field_pipeline
            .and_then(|id| cache.get_render_pipeline(id)),
        gpu.copy_target.as_ref(),
    ) else {
        return;
    };
    let copy_layout = cache.get_bind_group_layout(&gpu.copy_bgl);
    let copy_bind = device.create_bind_group(
        "distortion_copy",
        &copy_layout,
        &BindGroupEntries::sequential((target.main_texture_view(), &gpu.copy_sampler)),
    );
    let first = u64::from(index);
    {
        let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("distortion_copy"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: copy_view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Default::default()),
                    store: StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let bytes = COPY_VERTEX_BYTES as u64 * u64::from(VERTICES_PER_COPY);
        pass.set_render_pipeline(copy_pipeline);
        pass.set_bind_group(0, &copy_bind, &[]);
        pass.set_vertex_buffer(
            0,
            gpu.copy_buffer
                .buffer
                .slice(first * bytes..(first + 1) * bytes),
        );
        pass.draw(0..VERTICES_PER_COPY, 0..1);
    }
    let field_layout = cache.get_bind_group_layout(&gpu.field_bgl);
    let field_bind = device.create_bind_group(
        "distortion_field",
        &field_layout,
        &BindGroupEntries::sequential((copy_view, &gpu.fan_sampler)),
    );
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("distortion_field"),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    let bytes = FAN_VERTEX_BYTES as u64 * u64::from(VERTICES_PER_FIELD);
    pass.set_render_pipeline(field_pipeline);
    pass.set_bind_group(0, &field_bind, &[]);
    pass.set_vertex_buffer(
        0,
        gpu.fan_buffer
            .buffer
            .slice(first * bytes..(first + 1) * bytes),
    );
    pass.draw(0..VERTICES_PER_FIELD, 0..1);
    if let Some(&record) = batch.records.get(index as usize) {
        world
            .resource::<DistortionDrawLog>()
            .record_slot(record, slot);
    }
}

fn init_distortion_pass_gpu(
    mut commands: Commands,
    device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
    mut drawers: ResMut<SceneCopyDrawers>,
) {
    commands.insert_resource(DistortionPassGpu::new(&device, &asset_server));
    drawers.register(SceneCopyClass::Fan, draw_fan);
}

pub struct DistortionPassPlugin;

impl Plugin for DistortionPassPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "distortion.wesl");
        embedded_asset!(app, "distortion_copy.wesl");
        if !app.is_plugin_added::<SceneCopyPlugin>() {
            app.add_plugins(SceneCopyPlugin);
        }
        // The distortion-model ring is the other reference draw over a copy of the scene.
        if !app.is_plugin_added::<crate::distortion_ring::DistortionRingPlugin>() {
            app.add_plugins(crate::distortion_ring::DistortionRingPlugin);
        }
        app.init_resource::<DistortionDrawLog>();
        let log = app.world().resource::<DistortionDrawLog>().clone();
        app.init_resource::<ActiveDistortion>().add_systems(
            Update,
            (carry_attached_distortion_fields, prune_distortion_fields).chain(),
        );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<DistortionPassData>()
                .init_resource::<FanBatch>()
                .init_resource::<FanPipelines>()
                .insert_resource(log)
                .add_systems(ExtractSchedule, extract_distortion)
                .add_systems(RenderStartup, init_distortion_pass_gpu)
                .add_systems(
                    Render,
                    prepare_distortion_fans.in_set(RenderSystems::PrepareResources),
                );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn draw_record_reports_the_center_vertex_displacement() {
        let view = Mat4::from_translation(Vec3::new(0.0, 0.0, 3.0));
        let clip = bevy::math::proj::perspective(std::f32::consts::FRAC_PI_3, 1.0, 0.1, 500.0);
        let viewport = Vec2::new(800.0, 600.0);
        let f = field(Vec2::splat(0.5), 0.1);
        let now = Instant::now();
        let fan = build_fan(view, clip, &f, now, viewport).expect("in front of the eye");
        let record = field_draw_record(&f, now, Some(&fan), viewport);
        assert!(record.drawn);
        assert_eq!(record.alpha_byte, 255);
        assert_eq!(
            record.displacement_ndc,
            fan[0].pos_shifted - fan[0].sample_ndc
        );
        assert!(record.displacement_px.x > 0.0 && record.displacement_px.y > 0.0);
        assert!(record.footprint_px.x > 0.0 && record.capture_texels.x >= 1.0);

        let culled = field_draw_record(&f, now, None, viewport);
        assert!(!culled.drawn);
        assert_eq!(culled.displacement_px, Vec2::ZERO);
    }

    #[test]
    fn draw_log_keeps_the_latest_frame() {
        let log = DistortionDrawLog::default();
        assert_eq!(log.snapshot().unwrap().draw_seq, 0);
        let f = field(Vec2::ONE, 0.0);
        let rec = field_draw_record(&f, Instant::now(), None, Vec2::ONE);
        log.record_frame(Vec2::ONE, vec![rec.clone()]);
        log.record_frame(Vec2::ONE, vec![rec.clone(), rec]);
        let snap = log.snapshot().unwrap();
        assert_eq!((snap.draw_seq, snap.fields.len()), (2, 2));
    }

    /// The fields stay from the last frame that drew any, so the view count tells their age.
    #[test]
    fn draw_log_counts_view_frames_without_fields() {
        let log = DistortionDrawLog::default();
        let rec = field_draw_record(&field(Vec2::ONE, 0.0), Instant::now(), None, Vec2::ONE);
        log.record_view();
        log.record_frame(Vec2::ONE, vec![rec]);
        log.record_view();
        let snap = log.snapshot().unwrap();
        assert_eq!(
            (snap.draw_seq, snap.view_seq, snap.fields_view_seq),
            (1, 2, 1)
        );
    }

    fn field(half: Vec2, haze: f32) -> LiveField {
        LiveField {
            center_rgb: Vec3::splat(FAN_RIM_VERTEX_RGB),
            center: Vec3::ZERO,
            half_extent: half,
            roll: 0.0,
            haze_offset: haze,
            started_at: Instant::now(),
            duration_secs: 1.0,
            envelope: None,
            follow: None,
            owned_by: None,
            camera_space: false,
        }
    }

    #[test]
    fn the_fan_center_takes_the_element_colour_and_the_rim_stays_neutral() {
        let mut f = field(Vec2::ONE, 0.0);
        f.center_rgb = Vec3::new(0.42, 0.38, 0.5);
        let view = eye_ahead_of_origin();
        let clip = bevy::math::proj::perspective(std::f32::consts::FRAC_PI_3, 1.0, 0.1, 500.0);
        let fan = build_fan(view, clip, &f, f.started_at, Vec2::splat(1280.0)).expect("fan");
        for v in fan {
            let want = if v.vertex_alpha > 0.0 {
                f.center_rgb
            } else {
                Vec3::splat(FAN_RIM_VERTEX_RGB)
            };
            assert_eq!(v.vertex_rgb, want);
        }
    }

    /// The eye that has the world origin in front of it. `build_fan` takes the view's own pair of
    /// matrices, and `clip_from_view` is right-handed — its forward axis is −Z — so an eye pushed to +3
    /// on Z looks back along the origin, while one at −3 has the origin behind it.
    fn eye_ahead_of_origin() -> Mat4 {
        Mat4::from_translation(Vec3::new(0.0, 0.0, 3.0))
    }

    /// A camera-space field ignores where the scene camera stands and its field of view: it projects
    /// from the eye with `P[5]` 350/192 and the scene's aspect. Its screen copy keeps the scene's.
    #[test]
    fn camera_space_field_projects_with_the_element_projection() {
        let aspect = 1280.0 / 720.0;
        let scene =
            bevy::math::proj::perspective(2.0 * (1.0_f32 / 2.0142).atan(), aspect, 0.1, 500.0);
        let viewport = Vec2::new(1280.0, 720.0);
        let f = LiveField {
            center_rgb: Vec3::splat(FAN_RIM_VERTEX_RGB),
            center: Vec3::new(0.06, 0.02, -0.12),
            camera_space: true,
            ..field(Vec2::splat(0.04), 0.0)
        };
        let moved = Mat4::from_rotation_translation(
            Quat::from_rotation_y(1.0),
            Vec3::new(50.0, 3.0, -20.0),
        );
        let (view, clip) = field_projection(&f, moved, scene);
        let fan = build_fan(view, clip, &f, f.started_at, viewport).expect("in front of the eye");
        let p5 = ELEMENT_PROJECTION_COT_HALF_FOV;
        let p0 = p5 / aspect;
        let centre = fan[0].pos_shifted;
        assert!((centre.x - p0 * 0.06 / 0.12).abs() < 1e-4, "{centre:?}");
        assert!((centre.y - p5 * 0.02 / 0.12).abs() < 1e-4, "{centre:?}");
        let scene_ratio = 2.0142 / p5;
        let copied = fan[0].sample_ndc;
        assert!(
            (copied - centre * scene_ratio).length() < 1e-4,
            "{copied:?}"
        );
        let record = field_draw_record(&f, f.started_at, Some(&fan), viewport);
        let width = 2.0 * p0 * scene_ratio * 0.04 / 0.12 * 640.0;
        assert!((record.footprint_px.x - width).abs() < 0.5, "{record:?}");

        // The haze offset 0.02 lands at the draw-matrix depth 0.20. At 1280x720 the reference
        // P[0] 1.0814 makes that 69 px right and 66 px up; a 16:9 aspect gives 66 px on both.
        let hazy = LiveField {
            center_rgb: Vec3::splat(FAN_RIM_VERTEX_RGB),
            haze_offset: 0.02,
            ..f.clone()
        };
        let fan = build_fan(view, clip, &hazy, hazy.started_at, viewport).expect("fan");
        let shift = (fan[0].pos_shifted - centre) * viewport * 0.5;
        assert!(
            (shift.x - p0 * 0.02 / 0.20 * 640.0).abs() < 0.5,
            "{shift:?}"
        );
        assert!(
            (shift.y - p5 * 0.02 / 0.20 * 360.0).abs() < 0.5,
            "{shift:?}"
        );

        // A world field keeps the scene pair.
        let world = LiveField {
            center_rgb: Vec3::splat(FAN_RIM_VERTEX_RGB),
            camera_space: false,
            ..f.clone()
        };
        assert_eq!(field_projection(&world, moved, scene), (moved, scene));
    }

    /// The fan is four triangles over the built-in footprint — twelve vertices, and every one of them
    /// references the center or a rim corner exactly once around.
    #[test]
    fn fan_covers_the_built_in_footprint_with_four_triangles() {
        let world_from_view = eye_ahead_of_origin();
        let clip = bevy::math::proj::perspective(std::f32::consts::FRAC_PI_3, 1.0, 0.1, 500.0);
        let f = field(Vec2::ONE, 0.0);
        let fan =
            build_fan(world_from_view, clip, &f, f.started_at, Vec2::splat(1280.0)).expect("fan");
        assert_eq!(fan.len(), FAN_TRIANGLES.len() * 3);

        // The diamond's own extents: the four rim corners sit left/right/below/above the center.
        let mut xs = fan.iter().map(|v| v.sample_ndc.x).collect::<Vec<_>>();
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!(xs[0] < 0.0 && *xs.last().unwrap() > 0.0);
        let mut ys = fan.iter().map(|v| v.sample_ndc.y).collect::<Vec<_>>();
        ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!(ys[0] < 0.0 && *ys.last().unwrap() > 0.0);

        // Exactly four center vertices carry the alpha; eight rim vertices are transparent.
        let centers = fan.iter().filter(|v| v.vertex_alpha > 0.0).count();
        assert_eq!(centers, 4);
        assert!(fan.iter().filter(|v| v.vertex_alpha == 0.0).count() == 8);
    }

    /// The haze offset moves the drawn fan on BOTH axes by the same authored amount while leaving the
    /// sampling coordinate of that corner untouched — displacement without a second sample.
    #[test]
    fn haze_shifts_the_draw_on_both_axes_but_never_the_sample() {
        let clip = bevy::math::proj::perspective(std::f32::consts::FRAC_PI_3, 1.0, 0.1, 500.0);
        let world = eye_ahead_of_origin();
        let no_haze = field(Vec2::ONE, 0.0);
        let with = field(Vec2::ONE, 0.02);

        let a = build_fan(
            world,
            clip,
            &no_haze,
            no_haze.started_at,
            Vec2::splat(1280.0),
        )
        .unwrap();
        let b = build_fan(world, clip, &with, with.started_at, Vec2::splat(1280.0)).unwrap();

        // Same corner index in both fans (same triangle order), so compare per-corner.
        for i in 0..a.len() {
            let dx = (b[i].pos_shifted.x - a[i].pos_shifted.x).abs();
            let dy = (b[i].pos_shifted.y - a[i].pos_shifted.y).abs();
            assert!(dx > 1e-6, "corner {i} must move horizontally with the haze");
            assert!(dy > 1e-6, "corner {i} must move vertically too");
            assert_eq!(
                a[i].sample_ndc, b[i].sample_ndc,
                "sampling stays put at {i}"
            );
        }
    }

    /// The shift is the authored offset in world units along camera right and up. A footprint of
    /// any size moves its center the same distance, which projects to `offset / depth` scaled by
    /// the projection on each axis.
    #[test]
    fn haze_shift_is_the_authored_world_distance_whatever_the_footprint() {
        let clip = bevy::math::proj::perspective(std::f32::consts::FRAC_PI_3, 1.6, 0.1, 500.0);
        let world = eye_ahead_of_origin();
        let viewport = Vec2::new(1280.0, 800.0);
        let center_shift = |half: Vec2| {
            let f = field(half, 0.02);
            let fan = build_fan(world, clip, &f, f.started_at, viewport).unwrap();
            fan[0].pos_shifted - fan[0].sample_ndc
        };
        let depth = 3.0;
        let expected = Vec2::new(clip.col(0).x * 0.02 / depth, clip.col(1).y * 0.02 / depth);
        for half in [Vec2::ONE, Vec2::new(1.7, 2.0), Vec2::splat(0.3)] {
            let shift = center_shift(half);
            assert!(
                (shift - expected).abs().max_element() < 1e-6,
                "{half:?}: {shift:?} vs {expected:?}"
            );
        }
    }

    /// The envelope fades coverage only. Two fields with the same authored haze must be displaced by
    /// exactly the same amount regardless of where their alpha track has got to.
    #[test]
    fn haze_translation_does_not_scale_with_the_alpha_track() {
        let clip = bevy::math::proj::perspective(std::f32::consts::FRAC_PI_3, 1.0, 0.1, 500.0);
        let world = eye_ahead_of_origin();
        // g142's k143 knots at the precision the record carries them: the DAT stores these as 32-bit
        // floats, so rounding a knot here would move the plateau the test is measuring.
        #[allow(clippy::excessive_precision)]
        let track = ffxi_dat::particle_gen::KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![
                (0.0, 0.0),
                (0.26666688919067383, 0.479_999_661_445_617_7),
                (0.7260417938232422, 0.479_999_721_050_262_45),
                (1.0, 0.010_000_495_240_092_278),
            ],
        };
        let mut early = field(Vec2::ONE, 0.02);
        early.envelope = Some(track.clone());
        let late = LiveField {
            center_rgb: Vec3::splat(FAN_RIM_VERTEX_RGB),
            envelope: Some(track.clone()),
            ..field(Vec2::ONE, 0.02)
        };

        // Early in life the track has climbed to its plateau; later it has fallen away. The drawn
        // position must not care which of the two it is.
        let at_plateau = build_fan(
            world,
            clip,
            &early,
            early.started_at + Duration::from_secs_f32(0.3 * 1.0),
            Vec2::splat(1280.0),
        );
        let faded = build_fan(
            world,
            clip,
            &late,
            late.started_at + Duration::from_secs_f32(0.95 * 1.0),
            Vec2::splat(1280.0),
        );
        match (at_plateau, faded) {
            (Some(p), Some(d)) => {
                for i in 0..p.len() {
                    assert_eq!(p[i].pos_shifted.x, d[i].pos_shifted.x);
                    assert_eq!(p[i].pos_shifted.y, d[i].pos_shifted.y);
                }
            }
            (Some(_), None) => {
                panic!("a nearly-faded g142 field still draws (k143 ends above zero)")
            }
            _ => panic!("both fields must draw"),
        }

        // Coverage, though, is quantized to a byte and it does fall: the plateau is brighter than
        // the tail, and both are non-zero (which is why the tail still draws above).
        let mut f = field(Vec2::ONE, 0.0);
        f.envelope = Some(track.clone());
        let plateau_byte = f.alpha_byte(f.started_at + Duration::from_secs_f32(0.3));
        let tail_byte = f.alpha_byte(f.started_at + Duration::from_secs_f32(0.95));
        assert!(plateau_byte > 0 && tail_byte > 0);
        assert!(
            plateau_byte > tail_byte,
            "k143 fades coverage: plateau byte {plateau_byte} must sit above the tail byte {tail_byte}"
        );
    }

    /// A field whose alpha track has reached zero contributes no geometry at all.
    #[test]
    fn a_field_at_zero_alpha_draws_nothing() {
        let clip = bevy::math::proj::perspective(std::f32::consts::FRAC_PI_3, 1.0, 0.1, 500.0);
        let world = eye_ahead_of_origin();
        let mut f = field(Vec2::ONE, 0.02);
        f.envelope = Some(ffxi_dat::particle_gen::KeyFrameTrack {
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
            points: vec![(0.0, 0.0), (1.0, 0.0)],
        });
        assert!(build_fan(world, clip, &f, f.started_at, Vec2::splat(1280.0)).is_none());

        // Same field and same view with the track taken away: it is the alpha that produced no
        // geometry here, not the matrices.
        let untracked = LiveField {
            center_rgb: Vec3::splat(FAN_RIM_VERTEX_RGB),
            envelope: None,
            ..f
        };
        assert!(build_fan(world, clip, &untracked, f.started_at, Vec2::splat(1280.0)).is_some());
    }

    /// A footprint that has fallen behind the eye contributes nothing — there is no projected box to
    /// copy the scene out of.
    #[test]
    fn a_field_behind_the_eye_draws_nothing() {
        let clip = bevy::math::proj::perspective(std::f32::consts::FRAC_PI_3, 1.0, 0.1, 500.0);
        let behind = Mat4::from_translation(Vec3::new(0.0, 0.0, -3.0));
        let f = field(Vec2::ONE, 0.02);
        assert!(build_fan(behind, clip, &f, f.started_at, Vec2::splat(1280.0)).is_none());
    }

    /// The copy size: one texel per pixel below the cap, then 255 across however wide the box gets,
    /// which is what makes a big field look coarse.
    #[test]
    fn copy_texels_reduce_only_from_the_authored_extent_cap() {
        let at_cap = Vec2::splat(CAPTURE_REDUCED_FROM_EXTENT_PX);
        assert_eq!(
            copy_texels(at_cap),
            Vec2::splat(CAPTURE_MAX_TEXELS_PER_AXIS)
        );
        assert_eq!(
            copy_texels(Vec2::new(640.0, 255.0)),
            Vec2::new(CAPTURE_MAX_TEXELS_PER_AXIS, 255.0)
        );
        assert_eq!(copy_texels(Vec2::new(96.5, 75.0)), Vec2::new(96.5, 75.0));
    }

    /// The copy quad puts the fan's screen box into the top-left texels of the 256x256 target, and a
    /// pixel of the box maps to the same place in the copy's texture coordinates.
    #[test]
    fn copy_quad_and_uv_agree_on_the_box() {
        let viewport = Vec2::new(1280.0, 720.0);
        let copy = FanCopy {
            min_px: Vec2::new(600.0, 300.0),
            extent_px: Vec2::new(128.0, 64.0),
            texels: copy_texels(Vec2::new(128.0, 64.0)),
        };
        let quad = copy.quad(viewport);
        // Top-left corner: target NDC (-1, 1), source uv at the box's own corner.
        assert_eq!(quad[0], [-1.0, 1.0, 600.0 / 1280.0, 300.0 / 720.0]);
        // Bottom-right corner: half the target across, a quarter down.
        assert_eq!(quad[5], [0.0, 0.5, 728.0 / 1280.0, 364.0 / 720.0]);
        assert_eq!(copy.copy_uv(copy.min_px), Vec2::ZERO);
        assert_eq!(
            copy.copy_uv(copy.min_px + copy.extent_px),
            Vec2::new(0.5, 0.25)
        );
        // A reduced box fills 255 of the 256 texels.
        let wide = FanCopy {
            min_px: Vec2::ZERO,
            extent_px: Vec2::splat(400.0),
            texels: copy_texels(Vec2::splat(400.0)),
        };
        assert_eq!(wide.copy_uv(Vec2::splat(400.0)), Vec2::splat(255.0 / 256.0));
    }

    /// The fan's box is the projected box of its unshifted corners, and every vertex samples the
    /// copy at its own unshifted place.
    #[test]
    fn fan_samples_its_own_box_of_the_copy() {
        let viewport = Vec2::new(1280.0, 720.0);
        let clip =
            bevy::math::proj::perspective(std::f32::consts::FRAC_PI_3, 16.0 / 9.0, 0.1, 500.0);
        let f = field(Vec2::splat(0.6), 0.04);
        let fan = build_fan(
            Mat4::from_translation(Vec3::new(0.0, 0.0, 4.0)),
            clip,
            &f,
            f.started_at,
            viewport,
        )
        .expect("a field ahead of the eye draws");
        let copy = FanCopy::of(&fan, viewport).expect("the box has area");
        let lo = fan
            .iter()
            .map(|v| v.copy_uv)
            .fold(Vec2::splat(f32::MAX), Vec2::min);
        let hi = fan
            .iter()
            .map(|v| v.copy_uv)
            .fold(Vec2::splat(f32::MIN), Vec2::max);
        assert!(lo.abs_diff_eq(Vec2::ZERO, 1e-5));
        assert!(hi.abs_diff_eq(copy.texels / COPY_TARGET_TEXELS, 1e-5));
        // The centre vertex samples the middle of the box.
        assert!(fan[0].copy_uv.abs_diff_eq(hi * 0.5, 1e-4));
    }

    /// The zone 31 haze `gds0`: scale 0.036 + 0.0004 a frame, roll 0.01047 rad a frame, life 90
    /// frames, no random term. The reference copy boxes were 482 to 624 px wide over 20 fans, first
    /// growing with age and then narrowing as the fan turns.
    #[test]
    fn camera_space_copy_boxes_grow_then_narrow_with_the_roll() {
        // The reference's 1280x720 window draws with P[0] 1.0814 against P[5] 1.8229.
        let aspect = 1.8229 / 1.0814;
        let scene =
            bevy::math::proj::perspective(2.0 * (1.0_f32 / 2.0142).atan(), aspect, 0.1, 500.0);
        let viewport = Vec2::new(1280.0, 720.0);
        let widths: Vec<f32> = (0..=88)
            .map(|age| {
                let age = age as f32;
                let f = LiveField {
                    center: Vec3::new(0.0, 0.0, -0.12),
                    camera_space: true,
                    roll: 0.01047 * age,
                    ..field(Vec2::splat(0.036 + 0.0004 * age), 0.02)
                };
                let (view, clip) = field_projection(&f, Mat4::IDENTITY, scene);
                let fan = build_fan(view, clip, &f, f.started_at, viewport).expect("fan");
                field_draw_record(&f, f.started_at, Some(&fan), viewport)
                    .footprint_px
                    .x
            })
            .collect();
        let widest = widths.iter().copied().fold(0.0, f32::max);
        assert!((widest - 624.0).abs() < 8.0, "{widest}");
        assert!((widths[4] - 482.0).abs() < 8.0, "{}", widths[4]);
        assert!(widths[88] < widest - 50.0, "{}", widths[88]);
    }

    /// A fan sorts among the transparent items by its anchor's view-space depth, the key Bevy gives
    /// `Transparent3d` items, so it draws after the effects behind it and before the nearer ones.
    #[test]
    fn fan_sorts_by_its_anchor_view_depth() {
        let world_from_view = Mat4::from_translation(Vec3::new(0.0, 0.0, 10.0));
        let mut f = field(Vec2::ONE, 0.04);
        f.center = Vec3::new(3.0, 1.0, 4.0);
        assert!((field_sort_distance(&f, world_from_view) + 6.0).abs() < 1e-5);
        f.camera_space = true;
        f.center = Vec3::new(0.0, 0.0, -2.0);
        assert!(
            (field_sort_distance(&f, world_from_view) + 2.0).abs() < 1e-5,
            "a far element keeps its depth"
        );
        f.center.z = -0.12;
        assert!((field_sort_distance(&f, world_from_view) + 0.20).abs() < 1e-5);
    }

    #[test]
    fn fields_expire_on_their_authored_life() {
        let live = field(Vec2::ONE, 0.02);
        assert!(!live.is_expired(Instant::now()));
        let later = live.started_at + Duration::from_secs_f32(1.1);
        assert!(live.is_expired(later));

        let mut d = ActiveDistortion::default();
        assert!(d.fields.is_empty());
        d.push(live);
        assert_eq!(d.fields.len(), 1);
    }

    /// Dampen reaches a haze field through the generator that armed it — same `(owner, id)` pair the
    /// particle lifecycle uses — and takes only that generator's fields.
    #[test]
    fn a_dampen_takes_the_named_generators_fields() {
        let mine = EffectHandle {
            owner: Entity::from_bits(3),
            generator: *b"gr01",
        };
        let other = EffectHandle {
            owner: Entity::from_bits(4),
            generator: *b"gr02",
        };
        let mut d = ActiveDistortion::default();
        for handle in [Some(mine), Some(other), None] {
            let mut f = field(Vec2::ONE, 0.02);
            f.owned_by = handle;
            d.push(f);
        }

        assert_eq!(d.dampen_owned_by(Entity::from_bits(3), *b"gr01"), 1);
        assert_eq!(
            d.fields.len(),
            2,
            "another generator's field and an unhandled one both survive"
        );
        assert!(d.fields.iter().any(|f| f.owned_by == Some(other)));
        assert!(d.fields.iter().any(|f| f.owned_by.is_none()));
    }

    /// A carried field moves by exactly what its anchor actor moved, and stops being carried once that
    /// actor despawns — leaving the authored life to run out where the field then stands.
    #[test]
    fn a_carried_field_moves_with_its_anchor_and_freezes_without_it() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::default();
        world.init_resource::<ActiveDistortion>();
        let actor = world.spawn(GlobalTransform::from_xyz(0.0, 0.0, 2.0)).id();

        let mut armed = field(Vec2::ONE, 0.0);
        armed.follow = Some(FieldFollow::new(actor));
        world.resource_mut::<ActiveDistortion>().push(armed);

        // First sight of the anchor only records where it stands: an armed field stays at its attach
        // site rather than snapping to the actor.
        let carried = |world: &mut World| {
            world
                .run_system_once(carry_attached_distortion_fields)
                .unwrap()
        };
        carried(&mut world);
        assert_eq!(
            world.resource::<ActiveDistortion>().fields[0].center,
            Vec3::ZERO,
            "the first tick of a carry moves nothing"
        );

        world
            .entity_mut(actor)
            .insert(GlobalTransform::from_xyz(0.0, 0.0, 5.0));
        carried(&mut world);
        assert_eq!(
            world.resource::<ActiveDistortion>().fields[0].center,
            Vec3::new(0.0, 0.0, 3.0),
            "the field follows its anchor's movement"
        );

        world.entity_mut(actor).despawn();
        carried(&mut world);
        let fields = &world.resource::<ActiveDistortion>().fields;
        assert!(
            fields[0].follow.is_none(),
            "a despawned anchor stops carrying the field"
        );
        assert_eq!(
            fields[0].center,
            Vec3::new(0.0, 0.0, 3.0),
            "the field keeps its last position rather than vanishing with the actor"
        );
    }

    /// A footprint hanging off the edge of the screen keeps its own projected coordinates: nothing in
    /// the mapping is clamped to the viewport, so the field neither stretches nor shrinks as it gets
    /// partly cut off. Corners outside NDC are simply not rasterized.
    #[test]
    fn partially_offscreen_field_keeps_its_projected_footprint() {
        // Close enough that the footprint is wider than the frustum: some corners land outside NDC.
        let world_from_view = Mat4::from_translation(Vec3::new(0.0, 0.0, 1.2));
        let clip = bevy::math::proj::perspective(std::f32::consts::FRAC_PI_3, 1.0, 0.1, 500.0);
        let f = field(Vec2::ONE, 0.0);
        let fan =
            build_fan(world_from_view, clip, &f, f.started_at, Vec2::splat(1280.0)).expect("fan");

        let off_screen = fan
            .iter()
            .any(|v| v.sample_ndc.x.abs() > 1.0 || v.sample_ndc.y.abs() > 1.0);
        assert!(
            off_screen,
            "this fixture is meant to put corners outside the viewport"
        );

        // Every rim corner equals its straight projection, outside the viewport exactly as inside it.
        for (idx, &local) in FOOTPRINT_LOCAL.iter().enumerate().skip(1) {
            let Some(expected) = project_footprint_point(
                world_from_view,
                clip,
                f.center,
                f.half_extent,
                Vec2::from_angle(f.roll),
                local,
                Vec2::ZERO,
            )
            .map(Vec3::truncate) else {
                panic!("a corner in front of the near plane must project");
            };
            assert!(
                fan.iter().any(|v| v.sample_ndc == expected),
                "corner {idx} projects to {expected:?}, which no fan vertex carries"
            );
        }
    }

    /// A turned diamond keeps its corners at one radius, so its box shrinks to cos(45 deg).
    #[test]
    fn a_rolled_fan_turns_the_footprint_and_not_the_haze_offset() {
        let viewport = Vec2::splat(1000.0);
        let view = eye_ahead_of_origin();
        let clip = bevy::math::proj::perspective(1.0, 1.0, 0.1, 500.0);
        let straight = field(Vec2::ONE, 0.02);
        let turned = LiveField {
            center_rgb: Vec3::splat(FAN_RIM_VERTEX_RGB),
            roll: std::f32::consts::FRAC_PI_4,
            ..straight.clone()
        };
        let record = |f: &LiveField| {
            let fan = build_fan(view, clip, f, f.started_at, viewport).expect("in front");
            field_draw_record(f, f.started_at, Some(&fan), viewport)
        };
        let (a, b) = (record(&straight), record(&turned));
        let ratio = b.footprint_px / a.footprint_px;
        assert!(
            (ratio - Vec2::splat(std::f32::consts::FRAC_1_SQRT_2))
                .abs()
                .max_element()
                < 1e-3
        );
        assert!((a.displacement_px - b.displacement_px).length() < 1e-3);
    }

    /// The vertex stream is a wire contract with distortion.wesl: a vec3, a vec2, then two scalars,
    /// little endian, so a reorder cannot silently desync the two.
    #[test]
    fn fan_vertex_bytes_match_the_wgsl_layout() {
        let v = FanVertex {
            pos_shifted: Vec2::new(-0.5, -0.25),
            depth: 0.125,
            sample_ndc: Vec2::new(9.0, 9.0),
            copy_uv: Vec2::new(0.25, 0.75),
            vertex_alpha: 0.48,
            vertex_rgb: Vec3::new(1.0, 0.5, 0.25),
        };
        let mut bytes = Vec::new();
        fan_vertex_bytes(&v, &mut bytes);
        assert_eq!(bytes.len(), FAN_VERTEX_BYTES);
        let float_at = |slot: usize| -> [u8; 4] {
            bytes[slot * 4..(slot + 1) * 4]
                .try_into()
                .expect("one float")
        };
        let contract: [(usize, f32); FAN_VERTEX_FLOATS] = [
            (0, -0.5),
            (1, -0.25),
            (2, 0.125),
            (3, 0.25),
            (4, 0.75),
            (5, 0.48),
            (6, 1.0),
            (7, 0.5),
            (8, 0.25),
        ];
        for (slot, want) in contract {
            assert_eq!(float_at(slot), want.to_le_bytes(), "slot {slot}");
        }

        let layout = fan_vertex_layout();
        assert_eq!(layout.array_stride as usize, FAN_VERTEX_BYTES);
    }
}
