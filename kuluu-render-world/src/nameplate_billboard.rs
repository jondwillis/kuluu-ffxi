mod owned;
mod pulse;

use pulse::pulse_alpha;
pub use pulse::{NameplatePulse, PulseRegion};

use std::sync::Arc;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use bevy::app::PluginGroupBuilder;
use bevy::ecs::system::SystemParam;
use bevy::image::{Image, ImageSampler};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use kuluu_snapshot::{EntityKind, SceneSnapshot};

use crate::camera::{plate_anchor, CameraMode, OperatorCamera};
use crate::nameplate_icons::REFERENCE_LETTER;
use kuluu_render_actors::scene::NameplateLocator;
use kuluu_render_core::components::{InGameEntity, Nameplate, WorldEntity};
use kuluu_render_core::nameplate_locator::{chair_name_anchor, AnchorLift};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_effects::scheduler_runtime::RETAIL_FPS;
pub use kuluu_render_ui::entity_typography::BillboardFont;

// Raster resolution of the plate texture, not its on-screen size: the world
// quad is derived from the texture's height *relative to* one line, so raising
// this only buys sharper glyphs at the same size.
const NAME_PX: f32 = 80.0;

// Retail's plate scale is pixel-exact for a 640x480 client (NAME_SCREEN_SCALE),
// which reads small on a modern display. A deliberate legibility nudge on top
// of it — the whole plate, so the icon/text proportions stay retail's.
const NAMEPLATE_LEGIBILITY_SCALE: f32 = 1.3;

// Retail's depth ramp shrinks a plate to 6% past ~500 yalms and to 31% at a
// routine 20-yalm engage distance — unreadable off a 640x480 CRT. A legibility
// floor over the ramp (scale_for_view_depth stays retail-pure): every drawable
// plate keeps at least this fraction of full size. Reached near ~13 yalms.
const NAMEPLATE_MIN_DEPTH_SCALE: f32 = 0.45;

// The reference's view projection has a 0.1-yalm near plane and no far plane
// (docs/combat-popup-observations.md "Matched camera"). The nameplate ramp reads
// these fixed values, not our camera's user-tunable projection; the far value
// stands in for no far plane.
const RETAIL_NEAR_CLIP_YALMS: f32 = 0.1;
const RETAIL_FAR_CLIP_YALMS: f32 = 65535.0;

// Depth steps of the ramp: floor(4096 * (1 - 0.1 / view depth))
// (docs/nameplate-distance-scale-observations-20261221.json).
const NDC_DEPTH_FIXED_POINT_SCALE: u32 = 4096;
// A name at z >= 1 is not drawn, so the deepest drawable step is one short of
// the scale. Unverified against the reference, and out of reach while it has no
// far plane.
const MAX_DRAWABLE_DEPTH_FIXED: u32 = NDC_DEPTH_FIXED_POINT_SCALE - 1;
// Full scale below the first step, then a linear fall that reaches zero at the
// second (docs/nameplate-distance-scale-observations-20261221.json, measured from
// 4 to 100 yalms).
const FADE_START_DEPTH_FIXED: u32 = 0xFB4;
const FADE_END_DEPTH_FIXED: u32 = 0x1004;

/// The depth scale of a plate nearer than the ramp.
const NEAR_PLATE_SCALE: f32 = 1.0;

// Names under one yalm of view depth are not drawn. In a paired check both clients
// drew the name at about 1.07 yalms and hid it at about 0.93.
const MIN_VIEW_DEPTH_YALMS: f32 = 1.0;

// One glyph unit as a fraction of the window: of its width across and of its
// height down (docs/nameplate-size-observations.json). The plate is a
// screen-space quad, so the camera does not enter.
const NAME_SCREEN_SCALE: f32 = 0.002_343_75;
// Glyph units that one name line is scaled by. It equals the reference's letter
// advance; its letter box is 10 units tall (docs/nameplate-size-observations.json).
// Name rows match at four depths (docs/combat-popup-observations.md).
pub const NAME_LINE_HEIGHT_UNITS: f32 = 8.0;
const NAME_LINE_SCREEN_FRACTION: f32 = NAME_SCREEN_SCALE * NAME_LINE_HEIGHT_UNITS;

// Vertex factor of the selected name's pulse, one step per reference frame
// (docs/charts/nameplate-target-pulse.md, a static read). `pulse::pulse_alpha` turns it into the
// plate's opacity.
const TARGET_PULSE_DEGREES_PER_FRAME: u32 = 16;
const FULL_TURN_DEGREES: u32 = 360;
const TARGET_PULSE_AMPLITUDE: f32 = 32.0;
const TARGET_PULSE_BIAS: f32 = 96.0;
const TARGET_PULSE_DIVISOR: f32 = 128.0;

// Heavier than a hairline on purpose: the plate is unlit and draws over
// arbitrary zone geometry, so the outline is what keeps a light name readable
// against a light wall. Scales with NAME_PX.
const OUTLINE_RADIUS_PX: i32 = 7;

const OUTLINE_COLOR: [u8; 4] = [0, 0, 0, 255];

// The bundled mono font's strokes are thinner than retail's chunky bitmap
// glyphs; a second coverage pass offset horizontally fakes the weight.
const BOLD_DILATE_PX: i32 = 2;

// The reference hides a name behind scenery and draws a damage number behind
// the name (docs/combat-popup-observations.md), so names are depth-tested and
// draw late. Unverified: that fog and other scene effects leave them untouched.
// Bevy's Transparent3d instead sorts every blend
// draw by view-space AABB-centre Z, where camera-anchored quads (lens flare,
// weather) rank nearest and blend over the plates (same failure the sky layers
// hit, kuluu-w4jf). A uniform positive sort bias past the sky dome makes every
// plate outrank all unbiased world transparents while preserving
// plate-vs-plate order and the opaque-geometry depth test.
const NAMEPLATE_SORT_BIAS: f32 = kuluu_render_gfx::skybox::SKYBOX_RADIUS;

const HP_BAR_HEIGHT_PX: u32 = 16;

const HP_BAR_TOP_GAP_PX: u32 = 8;

const HP_BAR_WIDTH_FRACTION: f32 = 1.0;

/// Texture rows under the text that hold the HP bar. Every plate reserves
/// them, so a bar appearing does not move the name.
#[derive(Clone, Copy)]
struct HpStrip {
    gap_px: u32,
    bar_px: u32,
}

impl HpStrip {
    fn rows(self) -> u32 {
        self.gap_px + self.bar_px
    }
}

const LEGIBLE_HP_STRIP: HpStrip = HpStrip {
    gap_px: HP_BAR_TOP_GAP_PX,
    bar_px: HP_BAR_HEIGHT_PX,
};

/// Plate texels per glyph unit in the shape-group raster. The letter art has
/// about 2.4 texels per unit, so this loses none of it.
const SHAPE_TEXELS_PER_UNIT: f32 = 4.0;

/// The legible strip scaled to the shape-group line.
const SHAPE_HP_STRIP: HpStrip = HpStrip {
    gap_px: 3,
    bar_px: 6,
};

// The frustum test centers on the head anchor, not the plate's own quad
// extent, and only gates how often the raster key is rechecked (never
// whether the plate draws) — this radius errs generously above the plate's
// own half-extent so a plate that is genuinely visible is never judged
// off-screen.
const ON_SCREEN_MARGIN_YALMS: f32 = 5.0;

/// Bounds worst-case raster-key staleness for a plate outside the view
/// frustum to about half a second; irrelevant to what the player can see
/// since the frustum test itself is recomputed every frame regardless of
/// this throttle, so a plate that turns on-screen is rechecked that same
/// frame.
const OFFSCREEN_RASTER_CHECK_INTERVAL_FRAMES: u32 = RETAIL_FPS as u32 / 2;

/// The owned baseline face, independent of enhanced and comparison typography.
/// Insert an explicit face before the baseline provider to replace its default.
#[derive(Resource)]
pub struct OwnedNameplateFont(pub Arc<FontArc>);

impl FromWorld for OwnedNameplateFont {
    fn from_world(_: &mut World) -> Self {
        let font = FontArc::try_from_slice(owned::FONT_BYTES)
            .expect("bundled proportional nameplate font must parse");
        Self(Arc::new(font))
    }
}

/// Which lettering draws overhead names. One value is active for the whole
/// client; plates re-raster when it or the glyph provider changes.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NameplateLettering {
    /// The bundled outline font, with the legibility scale and depth floor.
    #[default]
    Legible,
    /// Licensed outlines with the baseline cell geometry and depth scaling.
    Owned,
    /// The game's own letter cells at the size the pinned reference draws:
    /// across by the window's width and down by its height
    /// (docs/nameplate-size-observations.json). A name with a character
    /// outside the letter run falls back to [`Self::Legible`].
    ShapeGroup,
}

/// Baseline lettering selection with an independently replaceable provider.
/// Disable the baseline constituent before adding the client-DAT comparison plugin.
pub struct NameplateLetteringPlugins;

impl PluginGroup for NameplateLetteringPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(BaselineNameplateLetteringPlugin)
    }
}

/// Selects licensed lettering while preserving the baseline projection.
pub struct BaselineNameplateLetteringPlugin;

impl Plugin for BaselineNameplateLetteringPlugin {
    fn build(&self, app: &mut App) {
        assert!(
            !app.is_plugin_added::<ClientDatNameplateLetteringPlugin>(),
            "select only one nameplate lettering provider"
        );
        app.init_resource::<OwnedNameplateFont>()
            .insert_resource(NameplateLettering::Owned);
    }
}

/// Explicit comparison selection for the client-provided lettering.
pub struct ClientDatNameplateLetteringPlugin;

impl Plugin for ClientDatNameplateLetteringPlugin {
    fn build(&self, app: &mut App) {
        assert!(
            !app.is_plugin_added::<BaselineNameplateLetteringPlugin>(),
            "select only one nameplate lettering provider"
        );
        app.insert_resource(NameplateLettering::ShapeGroup);
    }
}

/// Everything the billboard texture is a function of. Comparing the whole key
/// is what keeps the raster off the hot path: it only re-runs when one of these
/// actually changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterKey {
    pub text: String,
    pub color: [u8; 4],
    pub hp: Option<u8>,
    pub markers: Vec<u8>,
    pub linkshell_tint: [u8; 4],
    /// The plate draws the game's letter cells instead of the bundled font.
    pub shape_group: bool,
    /// Nonzero for owned lettering; bounds its texel density from the physical viewport.
    pub owned_density: u16,
    /// [`crate::nameplate_icons::NameplateIcons::revision`]; a reload re-rasters every plate.
    pub icon_revision: u64,
    /// Address of the selected face; replacing the font resource re-rasters every plate.
    pub font_identity: usize,
}

impl RasterKey {
    fn matches(&self, text: &str, other: &Self) -> bool {
        self.text == text
            && self.color == other.color
            && self.hp == other.hp
            && self.markers == other.markers
            && self.linkshell_tint == other.linkshell_tint
            && self.shape_group == other.shape_group
            && self.owned_density == other.owned_density
            && self.icon_revision == other.icon_revision
            && self.font_identity == other.font_identity
    }
}

#[derive(Component)]
pub struct NameplateBillboard {
    pub entity_id: u32,
    pub kind: EntityKind,

    pub base_name: String,

    /// `None` until the first raster, so a freshly spawned plate always gets
    /// one even when its resolved colour happens to match the placeholder.
    pub rastered: Option<RasterKey>,

    pub last_alpha: f32,

    /// Clock frame (`check_frame`) at or after which an off-screen plate's raster key is
    /// next allowed to be rechecked; see `OFFSCREEN_RASTER_CHECK_INTERVAL_FRAMES`.
    pub next_key_check_frame: u32,
}

/// Per-frame billboard visibility breakdown for the Debug menu "Nameplate
/// Debug" panel: main-world mirror of what `Visibility::Hidden` is hiding,
/// with the reason — extract can only read the flag, not why it was set.
#[derive(Resource, Default, Clone, Copy, Debug)]
pub struct NameplateBillboardDebug {
    /// Billboard entities present this frame.
    pub total: u32,
    /// Self-plate camera-mode cull (overhead self name in first person).
    pub hide_self: u32,
    /// Server-hidden cull: namevis VIS_HIDE_NAME or STATUS_TYPE::INVISIBLE
    /// (worms underground, mannequins) — the model is hidden on the same
    /// signals by sync_entities_system.
    pub hidden_status: u32,
    /// View-depth gate: behind the camera forward plane or within
    /// MIN_VIEW_DEPTH_YALMS of it. This is a half-plane test, not frustum.
    /// Hidden here still runs the raster-key pass (colour/hp/markers stay
    /// current while unseen); only transform + pulse are skipped.
    pub hidden_depth: u32,
    /// Plates set Visible + transformed this frame.
    pub visible: u32,
    /// Billboards whose actor is gone — despawned mid-frame.
    pub despawned: u32,
}

#[derive(Component)]
pub struct BillboardAspect {
    pub width: u32,
    pub height: u32,

    /// Texture-space y of the text line's center. The world transform pins the
    /// line — not the icon-padded box — to the anchor, so an icon changes the
    /// plate's extent without moving the name.
    pub text_center_y_px: f32,

    /// Texture rows of one name line, the unit the on-screen size is set in.
    pub line_px: f32,

    /// Texture rows from the anchor up to the line's center. A negative
    /// value hangs the line under the anchor.
    pub line_lift_px: f32,

    /// The texture is in square glyph units and the plate stretches across
    /// with the window's aspect, as the letter cells do.
    pub window_shaped: bool,
}

/// The horizontal aspect the camera draws with, read from its clip matrix.
///
/// A window-shaped plate keeps its on-screen proportion only when its world width follows this
/// aspect. It differs from the window aspect while
/// [`crate::camera::ReferenceProjectionAspectPlugin`] runs. Before Bevy first sizes the camera,
/// the projection's own aspect stands in.
fn drawn_aspect(perspective: &PerspectiveProjection, camera: Option<&Camera>) -> f32 {
    camera
        .map(|camera| camera.computed.clip_from_view)
        .filter(|clip| clip.w_axis.z != 0.0 && clip.x_axis.x > 0.0)
        .map_or(perspective.aspect_ratio, |clip| {
            clip.y_axis.y / clip.x_axis.x
        })
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_nameplate_billboard(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    entity_id: u32,
    kind: EntityKind,
    name: &str,
) -> Entity {
    let image_handle = bevy::image::TRANSPARENT_IMAGE_HANDLE;

    let mesh_handle = meshes.add(Rectangle::new(1.0, 1.0));

    let material_handle = materials.add(StandardMaterial {
        base_color_texture: Some(image_handle),
        base_color: Color::WHITE,

        unlit: true,
        alpha_mode: AlphaMode::Premultiplied,
        depth_bias: NAMEPLATE_SORT_BIAS,

        cull_mode: None,
        ..default()
    });

    commands
        .spawn((
            InGameEntity,
            kuluu_render_core::nameplate_overlay::nameplate_render_layers(),
            Nameplate { entity_id, kind },
            bevy::picking::Pickable {
                should_block_lower: false,
                is_hoverable: true,
            },
            NameplateBillboard {
                entity_id,
                kind,
                base_name: name.to_string(),
                rastered: None,
                last_alpha: 1.0,
                next_key_check_frame: 0,
            },
            BillboardAspect {
                width: 1,
                height: 1,
                text_center_y_px: 0.0,
                line_px: 1.0,
                line_lift_px: 0.0,
                window_shaped: false,
            },
            Mesh3d(mesh_handle),
            MeshMaterial3d(material_handle),
            Transform::from_translation(Vec3::new(0.0, -1_000_000.0, 0.0)),
            Visibility::Hidden,
            NotShadowCaster,
            NotShadowReceiver,
        ))
        .id()
}

/// Bundled so [`update_nameplate_billboards_system`] stays under bevy's 16-param
/// SystemParam ceiling (the plate-existence ensure pass took the mesh-asset slot).
#[derive(SystemParam)]
pub struct RasterInputs<'w> {
    pulse: Option<Res<'w, NameplatePulse>>,
    marks: Option<Res<'w, crate::actor_marks::MarkedActors>>,
    pub font: Res<'w, BillboardFont>,
    pub owned_font: Option<Res<'w, OwnedNameplateFont>>,
    pub name_colors: Res<'w, kuluu_render_ui::nameplate_color::NameColorTable>,
    pub icons: Res<'w, crate::nameplate_icons::NameplateIcons>,
    pub lettering: Res<'w, NameplateLettering>,
    /// Events' 0xB5 renames ([`crate::cutscene::EventNameOverrides`]); win over the
    /// record's name while set.
    pub name_overrides: Res<'w, crate::cutscene::EventNameOverrides>,
    /// Replaces the own record's name; an event's rename still wins.
    pub own_name: Option<Res<'w, kuluu_render_ui::nameplate_marker::OwnNameplateText>>,
    /// Replaces another monipulator's record name; an event's rename still wins.
    pub monster_names: Option<Res<'w, kuluu_render_ui::nameplate_marker::MonsterNameplateText>>,
    pub overhead_names: Option<Res<'w, OverheadNames>>,
    /// The Mog House exit takes the names away with the HUD.
    pub hud_hidden: Option<Res<'w, kuluu_render_ui::hud_hide::HudHidden>>,
    /// A running event decides its own actors' names
    /// ([`crate::cutscene::CutsceneNameplatePlugin`]).
    pub event_nameplates: Option<Res<'w, crate::cutscene::EventNameplates>>,
    /// A plate stays undrawn while its model is withheld at zone arrival: the
    /// reference shows a name only once its model appears.
    pub zone_arrival: Option<Res<'w, kuluu_render_core::zone_arrival::ZoneArrivalState>>,
    /// Selects the arrival owner. Only the baseline owner withholds models at zone arrival.
    pub enhanced_owners:
        Option<Res<'w, kuluu_render_core::graphics_settings::EnhancedGraphicsOwners>>,
    pub hud: Res<'w, kuluu_render_core::hud_settings::HudSettings>,
    pub live_dead: Option<Res<'w, kuluu_render_core::live_dead::LiveDead>>,
    /// The Mog House views hide the player's plate with the body.
    mog_view: Option<Res<'w, crate::mog_view_pose::ShownViewPose>>,
    /// Set between an event's scene-map load and its next camera move.
    pub scene_load: Option<Res<'w, kuluu_render_core::view_camera::SceneLoadEye>>,
}

impl RasterInputs<'_> {
    fn monster_text(&self, entity_id: u32, self_char_id: Option<u32>) -> Option<String> {
        if is_self_billboard(entity_id, self_char_id) {
            self.own_name.as_ref()?.0.clone()
        } else {
            self.monster_names.as_ref()?.0.get(&entity_id).cloned()
        }
    }

    /// The text of an actor's plate, or `None` when the actor has no name now. A blank
    /// server name draws no plate, also after an event's rename of that actor ends: the
    /// reference draws none over an actor whose Target window name is empty.
    fn plate_name(
        &self,
        entity: &kuluu_snapshot::Entity,
        self_char_id: Option<u32>,
    ) -> Option<String> {
        self.name_overrides
            .get(entity.id)
            .map(str::to_string)
            .or_else(|| self.monster_text(entity.id, self_char_id))
            .or_else(|| entity.name.clone())
            .filter(|name| !name.is_empty())
    }
}

/// Whether another actor's overhead name is withheld.
///
/// Some models never carry a name; `server_look` is the look an event replaced,
/// which still decides that class. Outside an event, the server hidden and
/// name-hide flags withhold it. While an event runs, an actor the event marked
/// with 0x92 has no name, and a 0x00E actor keeps its name-hide flag through
/// the event's show
/// (docs/event-name-hidden-bit-observation-implement-084c-w335-20261224.json).
/// Otherwise an actor the event showed or hid (0x4E) follows that cue whatever
/// its server flags say
/// (docs/ancestry-moogle-ghost-display-impl-anc-ghost-20261208.json). The
/// reference decides this for each actor block that lists the event. Kuluu has
/// no participant list, so the event's own cues mark the actors it decides.
fn other_name_withheld(
    record: &kuluu_render_core::entity_table::EntityRecord,
    server_look: Option<&kuluu_snapshot::EntityLook>,
    event_loaded: bool,
    event_name_hidden: bool,
) -> bool {
    if crate::nameplate::model_withholds_overhead_name(record.entity.look.as_ref(), server_look) {
        return true;
    }
    let server_rule = || record.is_invisible() || record.entity.overhead_name_hidden();
    if !event_loaded {
        return server_rule();
    }
    let npc_name_hidden =
        record.entity.kind != EntityKind::Pc && record.entity.overhead_name_hidden();
    if event_name_hidden || npc_name_hidden {
        return true;
    }
    record
        .event_shown()
        .map_or_else(server_rule, |shown| !shown)
}

/// Whether the local player's own name is withheld. While an event runs, a
/// player whom the event marked with 0x92 has no name: the reference tests the
/// mark on every actor of the event, the player included
/// (docs/own-name-event-mark-static-read-implement-2d89-w266-20261230.json).
/// Otherwise the event's show or hide (0x4E) of the player decides it. The Mhaura ferry
/// departure hides the player for its ship shots, and the reference draws the
/// player's name on the dock before the event and none in the shots
/// (docs/trial-goldens/ferry-selbina-arrival-timeline-implement-6da8-w20-20261211.json,
/// departure_observations). Otherwise the server's own hide flag withholds it,
/// even while the model is still drawn: a zone-in event sets the flag before
/// its script starts, and the reference then draws the player without a name
/// (docs/own-name-server-hide-reference-implement-084c-w750-20261226.json).
/// The server's name-hide and status flags stay out of this rule.
fn self_name_withheld(
    record: &kuluu_render_core::entity_table::EntityRecord,
    event_loaded: bool,
    event_name_hidden: bool,
    server_hidden: bool,
) -> bool {
    if event_loaded && event_name_hidden {
        return true;
    }
    match record.event_shown() {
        Some(shown) if event_loaded => !shown,
        _ => server_hidden,
    }
}

/// Whether a name falls behind the default camera of a freshly loaded scene map. Until the event
/// moves the camera, the screen keeps the earlier view, but the reference places names with that
/// default camera: at `scene_eye`, facing -Z. In the Windurst opening's water shot it draws Jack of
/// Spades and no name
/// (docs/windurst-367-jack-name-projection-implement-084c-w767-20261226.json).
///
/// Unverified: where the reference puts the name of an actor in front of that camera. Kuluu keeps
/// it over the actor. Check: a scene-map load that leaves a named actor at +Z of the origin.
fn behind_scene_load_camera(scene_eye: Option<Vec3>, anchor: Vec3) -> bool {
    scene_eye.is_some_and(|eye| (anchor - eye).dot(Vec3::NEG_Z) < MIN_VIEW_DEPTH_YALMS)
}

/// The `/names` switch: whether any overhead name is drawn. The reference
/// hides every name and its icons while it is off
/// (docs/option-command-observations.json). Without the resource names show.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverheadNames {
    pub shown: bool,
}

impl Default for OverheadNames {
    fn default() -> Self {
        Self { shown: true }
    }
}

pub fn is_self_billboard(entity_id: u32, self_char_id: Option<u32>) -> bool {
    self_char_id.is_some_and(|cid| cid != 0 && cid == entity_id)
}

/// Retail draws the self plate in the same PC styling as other players
/// (kuluu-hof), but in first-person the plate anchors just above the camera
/// eye — a near-degenerate projection that dips/jitters on stutter frames
/// (kuluu-gr2) and occludes the view — so it is hidden there.
pub fn self_plate_hidden(is_self: bool, mode: CameraMode) -> bool {
    is_self && matches!(mode, CameraMode::FirstPerson)
}

/// Places, sizes and culls the billboard nameplates after the actors and
/// their nameplate data are current. A despawned actor loses its plate on
/// the same frame.
pub struct NameplateBillboardPlugin;

impl Plugin for NameplateBillboardPlugin {
    fn build(&self, app: &mut App) {
        // Without the icons plugin the plates draw with no icons.
        app.init_resource::<crate::nameplate_icons::NameplateIcons>();
        app.init_resource::<NameplatePulse>().add_systems(
            Update,
            pulse::step_nameplate_pulse.before(update_nameplate_billboards_system),
        );
        let plates = update_nameplate_billboards_system
            .in_set(kuluu_render_core::schedule_sets::ActorPresentationSet::Attachments)
            .after(crate::nameplate::update_nameplates_system)
            .after(crate::actor_marks::ActorMarksSet)
            .after(kuluu_render_core::schedule_sets::MogLayoutCameraSet)
            .after(kuluu_render_actors::scene::sync_entities_system)
            .after(kuluu_render_actors::scene::apply_invis_flag_system)
            .after(kuluu_render_actors::despawn_sequence::DespawnSequenceSystems)
            .run_if(resource_exists::<kuluu_render_actors::scene::EntityMesh>);
        #[cfg(not(target_arch = "wasm32"))]
        let plates =
            plates.after(kuluu_render_actors::ffxi_actor_render::track_joint_nameplate_offsets);
        app.add_systems(Update, plates);
    }
}

/// Each entity's animation byte. The local character's own status byte decides
/// for it.
fn seated_status(snapshot: &SceneSnapshot) -> std::collections::HashMap<u32, u8> {
    snapshot
        .entities
        .iter()
        .map(|entity| {
            let status = if Some(entity.id) == snapshot.self_char_id {
                snapshot.self_server_status
            } else {
                entity.animation
            };
            (entity.id, status)
        })
        .collect()
}

/// Drives every nameplate billboard each frame. Plate existence is owned
/// here, not by sync_entities_system: every frame, any table record with a
/// name whose model exists (a position) but which has no billboard gets one,
/// read from the same source the Entity List overlay reads; gating on
/// pos_by_id keeps this flap-free while the floor gate holds new models back
/// and during despawn races (no model, no plate yet). A freshly spawned plate
/// is Hidden at y=-1e6 until the next frame's pass positions and rasters it.
///
/// No dirty gate: the re-raster inputs (colour, hp, markers, tint) are
/// recomputed from LIVE entity-table records per billboard, so a plate holds
/// no stale key past the frame its facts changed; the stored-key comparison
/// keeps the raster itself off the hot path. Server-hidden entities draw no
/// plate: namevis VIS_HIDE_NAME (mannequins, "blank" cutscene actors),
/// STATUS_TYPE::INVISIBLE (worms underground), or Flags1.InvisFlag on a PC
/// (GM-hidden / EFFECTFLAG_INVISIBLE;
/// vendor/server/src/map/entities/char_entity.h) — retail's CanBuildActorName
/// returns false while InvisFlag is set, and the model is hidden on the same
/// signals. The cull reads the live EntityTable record rather than a
/// snapshot-rebuilt id set, so it moves with the packet that changed it.
/// Self is exempt from the STATUS/namevis pair: the server does not hide
/// players on those bytes, and a stray byte must not delete our own plate
/// (same exemption as the model); InvisFlag is not exempt — the server sets
/// it for self too (m_isGMHidden), and retail hides the local player's name
/// with it. While [`crate::cutscene::EventNameplates`] reports a loaded event,
/// [`other_name_withheld`] lets the event decide the names of its actors, and
/// [`kuluu_render_actors::event_other_pcs::EventOtherPcHide`] withholds every other player
/// character's name while the local player's event mode says so. A dead
/// mob keeps its plate through the corpse hold and fade; the plate goes when its
/// despawn sequence ([`kuluu_render_actors::despawn_sequence::ActorDespawnSequence`]) stops drawing
/// it or the despawn removes the actor.
///
/// View-depth gate: behind the camera forward plane (or inside
/// MIN_VIEW_DEPTH_YALMS) the plate is hidden and its transform/pulse are
/// skipped, but only those — the raster-key pass still runs for a hidden
/// plate, because rastering is a fact about the actor, not about where the
/// camera points; a plate that zones in behind the camera is already correct
/// the frame it first becomes visible. [`NameplatePulse`] names the plate that
/// pulses; only its [`PulseRegion`] takes the factor, in the final pass.
///
/// A plate outside the view frustum only rechecks its raster key once every
/// OFFSCREEN_RASTER_CHECK_INTERVAL_FRAMES: the raster is the hot path in a
/// crowd, and nothing off-screen can show a stale bake; a plate behind the
/// view-depth gate stays unthrottled. The key is recomputed from LIVE table
/// facts every checked frame: an hp tick, a claim flip or the colour-table
/// load all re-raster on the next checked frame. The name lives on the
/// component, not the record: a later update can drop it and the plate keeps
/// the name it spawned with. A 0xB5 rename (event_dialog.rs) overrides the
/// record's name for the event's duration; when the override clears the
/// record's name returns. A live plate with no record is anomalous: surface
/// it instead of silently holding the last raster, deduped per id (a despawn
/// race can drop the record for one or two frames).
///
/// The mob_hp diagnostic fires only on a real hp or colour move off the last
/// rastered key; paired with the session-side 0x0E UPDATE_HP line it proves
/// or breaks the table -> billboard link, and the white-on-load fix shows up
/// here as a colour move off the fallback bake.
///
/// A FRESH image handle per raster, not `images.insert` into the existing
/// one: Bevy's GpuImage prepare reuses a same-size texture and only
/// re-uploads mip level 0 (write_texture), leaving every upper mip stale on
/// the last bake; plates draw minified almost everywhere, so a
/// colour/hp/claim move kept sampling the old mips. A new handle gets a fresh
/// texture with the full CPU-built mip chain, and the final pass's
/// view-mismatch rebuild picks it up in the same frame: PrepareAssets runs
/// before PrepareBindGroups. The displaced texture is unreferenced after the
/// swap and bevy GCs it.
///
/// Debug breakdown mirrors each gate; see NameplateBillboardDebug.
pub fn update_nameplate_billboards_system(
    state: Res<SceneState>,
    settings: Res<kuluu_render_gfx::graphics::settings::GraphicsSettings>,
    camera_mode: Res<CameraMode>,
    time: Res<Time>,
    cam_q: Query<
        (
            &Transform,
            &Projection,
            &bevy::camera::primitives::Frustum,
            Option<&Camera>,
        ),
        (With<OperatorCamera>, Without<NameplateBillboard>),
    >,
    world_q: Query<
        (
            &Transform,
            &WorldEntity,
            Option<&NameplateLocator>,
            Option<&kuluu_render_core::components::ActorVisualPosition>,
            Has<kuluu_render_core::components::MountedRider>,
            Option<&kuluu_render_actors::despawn_sequence::ActorDespawnSequence>,
            Option<&kuluu_render_actors::actor_visibility::ActorVisibility>,
            Option<&kuluu_render_core::components::EventActorFields>,
            Has<kuluu_render_core::components::BodylessLook>,
            Option<&AnchorLift>,
        ),
        Without<NameplateBillboard>,
    >,
    mut billboards: Query<(
        Entity,
        &mut NameplateBillboard,
        &mut BillboardAspect,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    raster: RasterInputs,
    mut commands: Commands,
    mut dbg_out: ResMut<NameplateBillboardDebug>,
    table: Res<kuluu_render_core::entity_table::EntityTable>,
    mut missing_record_warned: Local<std::collections::HashSet<u32>>,
) {
    let Ok((cam_t, projection, frustum, camera)) = cam_q.single() else {
        return;
    };
    let Projection::Perspective(perspective) = projection else {
        return;
    };
    let owned_density =
        owned::density_for_viewport(camera.and_then(Camera::physical_viewport_size));
    let cam_pos = cam_t.translation;
    let cam_forward = Vec3::from(cam_t.forward());
    let half_fov_tan = (perspective.fov * 0.5).tan();
    let drawn_aspect = drawn_aspect(perspective, camera);
    // Paces the off-screen raster checks.
    let check_frame = (time.elapsed_secs() * RETAIL_FPS) as u32;
    let pulse = raster.pulse.as_deref().copied().unwrap_or_default();

    let mut pos_by_id: std::collections::HashMap<u32, Option<Vec3>> =
        std::collections::HashMap::with_capacity(world_q.iter().len());
    // Dead mobs whose despawn sequence has ended their nameplate.
    let mut sequence_ended = std::collections::HashSet::new();
    // Actors whose published visibility withholds the plate: a hidden peer, the own character
    // under Invisible, a character the running event withholds.
    let mut visibility_withheld = std::collections::HashSet::new();
    // Actors whose look update left no body to name.
    let mut bodyless = std::collections::HashSet::new();
    let mut event_colours = std::collections::HashMap::new();
    let seated = seated_status(&state.snapshot);
    for (t, w, locator, visual, mounted, sequence, visibility, event_fields, no_body, lift) in
        &world_q
    {
        if no_body {
            bodyless.insert(w.id);
        }
        if let Some(fields) = event_fields {
            event_colours.insert(w.id, fields.name_colour);
        }
        if visibility.is_some_and(|v| v.hides_nameplate()) {
            visibility_withheld.insert(w.id);
        }
        let placement = visual.map_or(*t, |position| position.transform(t));
        let anchor = plate_anchor(&placement, locator, mounted)
            .map(|anchor| AnchorLift::raise(lift, anchor));
        if let (Some(anchor), Some(_)) = (anchor, locator.and_then(|l| l.plate_reference)) {
            tracing::trace!(target: "nameplate_anchor", id = w.id, root = ?placement.translation,
                anchor = ?anchor, below_root = placement.translation.y - anchor.y,
                "plate anchored at its reference point");
        }
        let status = seated.get(&w.id).copied().unwrap_or(0);
        pos_by_id.insert(
            w.id,
            anchor.map(|anchor| chair_name_anchor(anchor, locator, status)),
        );
        if sequence.is_some_and(|sequence| !sequence.phase.draws_nameplate()) {
            sequence_ended.insert(w.id);
        }
    }

    let self_char_id: Option<u32> = state.snapshot.self_char_id;
    {
        let mut have: std::collections::HashSet<u32> = billboards
            .iter_mut()
            .map(|(_, np, ..)| np.entity_id)
            .collect();
        for rec in table.iter() {
            let id = rec.entity.id;
            if have.contains(&id) || !pos_by_id.get(&id).is_some_and(Option::is_some) {
                continue;
            }
            let Some(name) = raster.plate_name(&rec.entity, self_char_id) else {
                continue;
            };
            spawn_nameplate_billboard(
                &mut commands,
                &mut meshes,
                &mut materials,
                id,
                rec.entity.kind,
                &name,
            );
            have.insert(id);
        }
    }

    let mut total = 0u32;
    let mut hide_self = 0u32;
    let mut hidden_status = 0u32;
    let mut hidden_depth = 0u32;
    let mut visible_n = 0u32;
    let mut despawned = 0u32;

    // At the HUD close of a Mog House exit or floor change the reference drops the own
    // name and the Moogle's (docs/mog-house-door-arrow-and-names-reference-implement-084c-w65-20261224.json,
    // `names_at_hud_close`).
    let exit_closed_hud = raster
        .hud_hidden
        .as_deref()
        .is_some_and(|hud| hud.mog_house_exit);
    let names_shown = !exit_closed_hud
        && raster
            .overhead_names
            .as_deref()
            .is_none_or(|names| names.shown);
    let event_loaded = raster
        .event_nameplates
        .as_deref()
        .is_some_and(|plates| plates.event_loaded);
    let enhanced_arrival =
        kuluu_render_core::graphics_settings::EnhancedGraphicsOwners::selects_enhanced_arrival(
            raster.enhanced_owners.as_deref(),
            Some(&*settings),
        );
    let event_name_hidden: std::collections::HashSet<u32> = if event_loaded {
        state
            .snapshot
            .event_actor_flags
            .iter()
            .filter(|flags| flags.extra_a)
            .map(|flags| flags.id)
            .collect()
    } else {
        std::collections::HashSet::new()
    };
    let server_looks: std::collections::HashMap<u32, kuluu_snapshot::EntityLook> = state
        .snapshot
        .event_actor_flags
        .iter()
        .filter_map(|flags| Some((flags.id, flags.server_look?)))
        .collect();
    let mog_view = raster
        .mog_view
        .as_deref()
        .is_some_and(crate::mog_view_pose::ShownViewPose::drawing);
    for (ui_entity, mut np, mut aspect, mut transform, mut vis, mat) in &mut billboards {
        total += 1;
        if !names_shown {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        let is_self = is_self_billboard(np.entity_id, self_char_id);
        let arrival_withheld = !enhanced_arrival
            && raster.zone_arrival.as_deref().is_some_and(|arrival| {
                if is_self {
                    arrival.withholds_self()
                } else {
                    arrival.withholds_others()
                }
            });
        if self_plate_hidden(is_self, *camera_mode) || (is_self && mog_view) || arrival_withheld {
            hide_self += 1;
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }

        let event_hides_name = event_name_hidden.contains(&np.entity_id);
        if table.get(np.entity_id).is_some_and(|r| {
            visibility_withheld.contains(&np.entity_id)
                || (is_self
                    && self_name_withheld(
                        r,
                        event_loaded,
                        event_hides_name,
                        state.snapshot.self_hide_flag,
                    ))
                || (!is_self
                    && other_name_withheld(
                        r,
                        server_looks.get(&np.entity_id),
                        event_loaded,
                        event_hides_name,
                    ))
        }) || sequence_ended.contains(&np.entity_id)
            || bodyless.contains(&np.entity_id)
        {
            hidden_status += 1;
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }

        let Some(&anchor) = pos_by_id.get(&np.entity_id) else {
            despawned += 1;
            commands.entity(ui_entity).try_despawn();
            continue;
        };

        let Some(head_pos) = anchor else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        let scene_eye = raster.scene_load.as_deref().and_then(|eye| eye.0);
        if behind_scene_load_camera(scene_eye, head_pos) {
            hidden_depth += 1;
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        let view_depth = (head_pos - cam_pos).dot(cam_forward);
        let legible = legibility_scale_for_view_depth(view_depth);
        let mut on_screen = false;
        match legible {
            None => {
                hidden_depth += 1;
                vis.set_if_neq(Visibility::Hidden);
            }
            Some(legible_scale) => {
                let full_size = raster
                    .marks
                    .as_deref()
                    .is_some_and(|marks| marks.contains(np.entity_id));
                let depth_scale =
                    plate_depth_scale(view_depth, legible_scale, aspect.window_shaped, full_size);
                let (scale, across) = if aspect.window_shaped {
                    (depth_scale, drawn_aspect)
                } else {
                    (depth_scale * NAMEPLATE_LEGIBILITY_SCALE, 1.0)
                };
                let line_px = aspect.line_px;
                let aspect_ratio = aspect.width.max(1) as f32 / aspect.height.max(1) as f32;
                let plate_to_line = aspect.height.max(1) as f32 / line_px;
                let viewport_height_yalms = 2.0 * view_depth * half_fov_tan;
                let world_height =
                    viewport_height_yalms * NAME_LINE_SCREEN_FRACTION * plate_to_line * scale;
                let world_width = world_height * aspect_ratio * across;

                let rise = quad_center_rise(
                    world_height / plate_to_line,
                    line_px,
                    aspect.height,
                    aspect.text_center_y_px,
                    aspect.line_lift_px,
                );
                transform.set_if_neq(Transform {
                    translation: head_pos + Vec3::from(cam_t.up()) * rise,
                    rotation: cam_t.rotation,
                    scale: Vec3::new(world_width, world_height, 1.0),
                });
                vis.set_if_neq(Visibility::Visible);
                visible_n += 1;

                on_screen = frustum.intersects_sphere(
                    &bevy::camera::primitives::Sphere {
                        center: head_pos.into(),
                        radius: ON_SCREEN_MARGIN_YALMS,
                    },
                    true,
                );

                let want_alpha = if pulse.actor == Some(np.entity_id) {
                    pulse_alpha(pulse.frame)
                } else {
                    1.0
                };
                if want_alpha != np.last_alpha {
                    np.last_alpha = want_alpha;
                }
            }
        }

        if np.rastered.is_none() && !on_screen {
            continue;
        }

        let due_for_check =
            legible.is_none() || on_screen || np.next_key_check_frame <= check_frame;
        if !due_for_check {
            continue;
        }
        if legible.is_some() && !on_screen {
            np.next_key_check_frame = check_frame + OFFSCREEN_RASTER_CHECK_INTERVAL_FRAMES;
        }

        let Some(rec) = table.get(np.entity_id) else {
            if missing_record_warned.insert(np.entity_id) {
                tracing::error!(
                    id = np.entity_id,
                    name = %np.base_name,
                    "nameplate has no live entity-table record; holding last raster"
                );
            }
            continue;
        };
        let ctx = kuluu_render_ui::nameplate_color::SelfContext {
            self_id: self_char_id,
            party: &state.snapshot.party,
            self_server_status: state.snapshot.self_server_status,
            live_dead: raster.live_dead.as_deref(),
        };
        let mut key = raster_key_for(
            &rec.entity,
            ctx,
            &raster.name_colors,
            raster.hud.mob_hp_under,
            event_colours.get(&np.entity_id).copied(),
        );
        let Some(name) = raster.plate_name(&rec.entity, self_char_id) else {
            commands.entity(ui_entity).try_despawn();
            continue;
        };
        np.base_name = name;
        key.shape_group = *raster.lettering == NameplateLettering::ShapeGroup
            && raster.icons.spells(&np.base_name);
        key.owned_density = if *raster.lettering == NameplateLettering::Owned {
            owned_density
        } else {
            0
        };
        key.icon_revision = raster.icons.revision();
        let font = if *raster.lettering == NameplateLettering::Owned {
            let Some(font) = raster.owned_font.as_deref() else {
                vis.set_if_neq(Visibility::Hidden);
                np.rastered = None;
                continue;
            };
            &font.0
        } else {
            &raster.font.0
        };
        key.font_identity = Arc::as_ptr(font) as usize;
        if np
            .rastered
            .as_ref()
            .is_some_and(|done| done.matches(&np.base_name, &key))
        {
            continue;
        }
        let want = RasterKey {
            text: np.base_name.clone(),
            ..key
        };
        if let Some(done) = np.rastered.as_ref() {
            if done.hp != want.hp || done.color != want.color {
                tracing::info!(
                    target: "mob_hp",
                    id = np.entity_id,
                    old_hp = ?done.hp,
                    new_hp = ?want.hp,
                    color_moved = done.color != want.color,
                    "nameplate re-raster (hp/colour change)"
                );
            }
        }
        tracing::debug!(target: "nameplate_raster", id = np.entity_id,
            first = np.rastered.is_none(),
            color = np.rastered.as_ref().is_some_and(|done| done.color != want.color),
            hp = np.rastered.as_ref().is_some_and(|done| done.hp != want.hp),
            markers = np.rastered.as_ref().is_some_and(|done| done.markers != want.markers),
            tint = np.rastered.as_ref().is_some_and(|done| done.linkshell_tint != want.linkshell_tint),
            "nameplate raster inputs changed");
        let Some(mut mat_data) = materials.get_mut(&mat.0) else {
            continue;
        };
        kuluu_render_core::perf_probe::note_nameplate_raster();
        let shaped = want.shape_group.then(|| {
            rasterize_shape_group_plate(
                &want.text,
                want.color,
                want.hp,
                &want.markers,
                want.linkshell_tint,
                &raster.icons,
            )
        });
        let new_img = if want.owned_density != 0 {
            owned::rasterize(font, &want, &raster.icons)
        } else {
            shaped.flatten().unwrap_or_else(|| {
                rasterize_plate(
                    &raster.font.0,
                    &want.text,
                    NAME_PX,
                    want.color,
                    want.hp,
                    &want.markers,
                    want.linkshell_tint,
                    Some(&raster.icons),
                )
            })
        };
        aspect.width = new_img.image.width();
        aspect.height = new_img.image.height();
        aspect.text_center_y_px = new_img.text_center_y_px;
        aspect.line_px = new_img.line_px;
        aspect.line_lift_px = new_img.line_lift_px;
        aspect.window_shaped = new_img.window_shaped;
        mat_data.base_color_texture = Some(images.add(new_img.image));
        commands.entity(ui_entity).try_insert(new_img.name_region);
        if np.rastered.is_none() {
            vis.set_if_neq(Visibility::Hidden);
        }
        np.rastered = Some(want);
    }

    dbg_out.total = total;
    dbg_out.hide_self = hide_self;
    dbg_out.hidden_status = hidden_status;
    dbg_out.hidden_depth = hidden_depth;
    dbg_out.visible = visible_n;
    dbg_out.despawned = despawned;
}

/// The full raster input for one entity: retail's name colour, its icon
/// markers, the pearl tint those icons draw with, and — when the Retail+ gate
/// is on — the mob/pet HP bar. The colour resolves to the retail row once the
/// install's table has loaded, the built-in stand-in until then
/// (NameColorTable::color). `enhanced-mob-hp-under` is the compile-time half
/// of the HP-bar gate: without it a persisted `mob_hp_under` from an enhanced
/// build stays off in a plain one.
fn raster_key_for(
    ent: &kuluu_snapshot::Entity,
    ctx: kuluu_render_ui::nameplate_color::SelfContext<'_>,
    name_colors: &kuluu_render_ui::nameplate_color::NameColorTable,
    show_mob_hp: bool,
    event_name_colour: Option<u16>,
) -> RasterKey {
    use kuluu_render_ui::nameplate_color::NameColorResolve;
    let color = event_name_colour
        .and_then(kuluu_render_ui::nameplate_color::event_name_colour_choice)
        .unwrap_or_else(|| kuluu_render_ui::nameplate_color::name_color_choice(ent, ctx))
        .resolve(name_colors);
    #[cfg(feature = "enhanced-mob-hp-under")]
    let hp = if show_mob_hp {
        matches!(ent.kind, EntityKind::Mob | EntityKind::Pet)
            .then_some(ent.hp_pct)
            .flatten()
    } else {
        None
    };
    #[cfg(not(feature = "enhanced-mob-hp-under"))]
    let hp: Option<u8> = {
        let _ = show_mob_hp;
        None
    };
    let markers = kuluu_render_ui::nameplate_marker::nameplate_markers(ent);
    let linkshell_tint = if markers.contains(&kuluu_render_ui::nameplate_marker::glyph::LINKSHELL) {
        color_to_rgba8(kuluu_render_ui::nameplate_color::linkshell_tint(
            &ent.char_flags,
        ))
    } else {
        [0; 4]
    };
    RasterKey {
        text: String::new(),
        color: color_to_rgba8(color),
        hp,
        markers,
        linkshell_tint,
        shape_group: false,
        owned_density: 0,
        icon_revision: 0,
        font_identity: 0,
    }
}

pub fn view_depth_to_fixed_point(view_depth_yalms: f32) -> Option<u32> {
    if view_depth_yalms <= MIN_VIEW_DEPTH_YALMS {
        return None;
    }
    let z_ndc = RETAIL_FAR_CLIP_YALMS / (RETAIL_FAR_CLIP_YALMS - RETAIL_NEAR_CLIP_YALMS)
        * (1.0 - RETAIL_NEAR_CLIP_YALMS / view_depth_yalms);
    if z_ndc < 0.0 {
        return None;
    }
    let depth_fixed = (z_ndc * NDC_DEPTH_FIXED_POINT_SCALE as f32) as u32;
    (depth_fixed <= MAX_DRAWABLE_DEPTH_FIXED).then_some(depth_fixed)
}

pub fn legibility_scale_for_view_depth(view_depth_yalms: f32) -> Option<f32> {
    scale_for_view_depth(view_depth_yalms).map(|s| s.max(NAMEPLATE_MIN_DEPTH_SCALE))
}

/// Scale of a window-shaped plate at this view depth, the same for the
/// player's own name and other names. The reference shrinks the local name
/// with distance: 0.5625 at 10 yalms, 0.1625 at 50 and 0.1125 at 100
/// (`docs/nameplate-distance-scale-observations-20261221.json`).
pub fn window_shaped_plate_scale(view_depth_yalms: f32, legible_scale: f32) -> f32 {
    scale_for_view_depth(view_depth_yalms).unwrap_or(legible_scale)
}

/// The depth scale of a drawn plate. A marked actor's name is `full_size`: it has the
/// near size at every drawn depth. Its icons and outline are in the same raster and follow it.
fn plate_depth_scale(
    view_depth_yalms: f32,
    legible_scale: f32,
    window_shaped: bool,
    full_size: bool,
) -> f32 {
    if full_size {
        NEAR_PLATE_SCALE
    } else if window_shaped {
        window_shaped_plate_scale(view_depth_yalms, legible_scale)
    } else {
        legible_scale
    }
}

/// How far the top of a plate's name line sits above its anchor on screen
/// at this view depth, in the units of `viewport_height`. `None` when the
/// plate is not drawn at that depth.
pub fn line_top_above_anchor(
    lettering: NameplateLettering,
    view_depth_yalms: f32,
    viewport_height: f32,
    full_size: bool,
) -> Option<f32> {
    match lettering {
        NameplateLettering::Legible => {
            let legible = legibility_scale_for_view_depth(view_depth_yalms)?;
            let scale = plate_depth_scale(view_depth_yalms, legible, false, full_size)
                * NAMEPLATE_LEGIBILITY_SCALE;
            Some(viewport_height * NAME_LINE_SCREEN_FRACTION * scale / 2.0)
        }
        // The letter cell hangs from the anchor.
        NameplateLettering::Owned | NameplateLettering::ShapeGroup => {
            scale_for_view_depth(view_depth_yalms).map(|_| 0.0)
        }
    }
}

pub fn scale_for_view_depth(view_depth_yalms: f32) -> Option<f32> {
    let depth_fixed = view_depth_to_fixed_point(view_depth_yalms)?;
    if depth_fixed > FADE_END_DEPTH_FIXED {
        return None;
    }
    if depth_fixed < FADE_START_DEPTH_FIXED {
        return Some(NEAR_PLATE_SCALE);
    }
    Some(
        (FADE_END_DEPTH_FIXED - depth_fixed) as f32
            / (FADE_END_DEPTH_FIXED - FADE_START_DEPTH_FIXED) as f32,
    )
}

/// The lift the quad center needs so the text line — not the center of the
/// icon-padded box — sits at the same anchor-relative height on every plate.
/// Zero for a bare legible plate (its box center already is the anchor, the
/// always-present HP strip balancing the outline pad), nonzero once an icon's
/// overhang grows the box asymmetrically: the name never moves, the overhang
/// just extends the box around it.
fn quad_center_rise(
    line_world: f32,
    line_px: f32,
    texture_height: u32,
    text_center_y_px: f32,
    line_lift_px: f32,
) -> f32 {
    line_world * (line_lift_px - (texture_height.max(1) as f32 * 0.5 - text_center_y_px)) / line_px
}

pub fn target_alpha_pulse(frame: u32) -> f32 {
    let angle_deg = frame.wrapping_mul(TARGET_PULSE_DEGREES_PER_FRAME) % FULL_TURN_DEGREES;
    ((angle_deg as f32).to_radians().sin() * TARGET_PULSE_AMPLITUDE + TARGET_PULSE_BIAS)
        / TARGET_PULSE_DIVISOR
}

fn text_line_height_px(font: &FontArc, px: f32) -> u32 {
    let scaled = font.as_scaled(PxScale::from(px));
    (scaled.ascent() - scaled.descent()).ceil().max(1.0) as u32
}

// An icon that is not the leftmost glyph draws at 0.64 of its box, its left at
// 0.60 of the leftmost box's width and its top at 0.42 of its height, measured
// on plates with a nation flag and the seeking icon
// (docs/nameplate-rules-paired-implement-084c-w700-20261226.json). It advances
// the pen by 0.625. The job-master tail draws at half scale, nudged back over
// the star, and does not advance. Unverified: the advance and the tail values.
// Check: compare the name's left edge on a reference plate with two icons.
const ICON_TRAILING_SCALE: f32 = 0.64;
const ICON_TRAILING_BACKSTEP: f32 = 0.4;
const ICON_TRAILING_DROP: f32 = 0.42;
const ICON_TRAILING_ADVANCE: f32 = 0.625;
const ICON_TAIL_SCALE: f32 = 0.5;
const ICON_TAIL_OFFSET_UNITS: f32 = -2.0;
// Retail boxes the status icons at 15 units against the 8-unit line
// (NAME_LINE_HEIGHT_UNITS), which lands near 1.5x the cap height on the bundled
// font and crowds the name. A deliberate legibility nudge — companion to
// NAMEPLATE_LEGIBILITY_SCALE — shrinking the whole icon run uniformly, so
// icon-to-icon proportions and advances stay retail's.
const ICON_DRAW_SCALE: f32 = 0.75;
// The icons' alpha is doubled. Unverified against the reference.
const ICON_ALPHA_MODULATE: u16 = 2;

// The job-master star run, measured on the reference baseline plate of a
// player with `Flags4.JobMasterFlag` (kuluu-next-fk50.10,
// docs/nameplate-bazaar-star-observations.json): one full-box star over the
// middle of the plate with a half-scale star each side, the group sitting a few
// units above the letter cell. Offsets are in glyph units, from the plate's
// horizontal centre and the letter cell's top.
const CROWN_BIG_BOTTOM_UNITS: f32 = -3.0;
const CROWN_SIDE_DX_UNITS: f32 = 11.0;
const CROWN_SIDE_DROP_UNITS: f32 = 2.7;

/// The three stars of the job-master run, centred on `centre_units`.
fn crown_units(
    centre_units: f32,
    icons: &crate::nameplate_icons::NameplateIcons,
) -> Vec<IconUnits> {
    let code = kuluu_render_ui::nameplate_marker::glyph::JOB_MASTER_TAIL;
    let Some(star) = icons.get(code) else {
        return Vec::new();
    };
    let (w, h) = (star.width_units, star.height_units);
    let big_top = CROWN_BIG_BOTTOM_UNITS - h;
    let (sw, sh) = (w * ICON_TAIL_SCALE, h * ICON_TAIL_SCALE);
    let side_top = big_top + (h - sh) / 2.0 + CROWN_SIDE_DROP_UNITS;
    let at = |x_units: f32, y_units: f32, width_units: f32, height_units: f32| IconUnits {
        code,
        x_units,
        y_units,
        width_units,
        height_units,
    };
    vec![
        at(
            centre_units - CROWN_SIDE_DX_UNITS - sw / 2.0,
            side_top,
            sw,
            sh,
        ),
        at(centre_units - w / 2.0, big_top, w, h),
        at(
            centre_units + CROWN_SIDE_DX_UNITS - sw / 2.0,
            side_top,
            sw,
            sh,
        ),
    ]
}

/// Where one icon glyph lands in the plate, in pixels relative to the text
/// box's top-left. `y_px` may be negative: retail's icons hang above the line.
struct IconPlacement {
    code: u8,
    x_px: f32,
    y_px: f32,
    width_px: f32,
    height_px: f32,
}

/// One icon of the marker run in glyph units. `y_units` is measured from the
/// letter cell's origin and may be negative.
struct IconUnits {
    code: u8,
    x_units: f32,
    y_units: f32,
    width_units: f32,
    height_units: f32,
}

/// How one icon of the run draws against its own box: its scale, the share of its
/// width the pen moves by, and the offset from the pen and the box's top.
struct IconStep {
    scale: f32,
    advance_scale: f32,
    x_nudge: f32,
    y_nudge: f32,
}

fn icon_step(index: usize, is_tail: bool, width_units: f32, height_units: f32) -> IconStep {
    if is_tail {
        IconStep {
            scale: ICON_TAIL_SCALE,
            advance_scale: 0.0,
            x_nudge: ICON_TAIL_OFFSET_UNITS - width_units,
            y_nudge: ICON_TAIL_OFFSET_UNITS,
        }
    } else if index == 0 {
        IconStep {
            scale: 1.0,
            advance_scale: 1.0,
            x_nudge: 0.0,
            y_nudge: 0.0,
        }
    } else {
        IconStep {
            scale: ICON_TRAILING_SCALE,
            advance_scale: ICON_TRAILING_ADVANCE,
            x_nudge: -width_units * ICON_TRAILING_BACKSTEP,
            y_nudge: height_units * ICON_TRAILING_DROP,
        }
    }
}

/// Retail's marker layout pass (CXiActorNameDraw.cpp DrawActorNameText), reduced to the
/// icon run that prefixes the name. Returns the icons and the pen advance the
/// name text starts after, in glyph units.
fn icon_run_units(
    markers: &[u8],
    icons: &crate::nameplate_icons::NameplateIcons,
) -> (Vec<IconUnits>, f32) {
    let mut run = Vec::with_capacity(markers.len());
    let mut pen = 0.0_f32;
    let icons_only = markers
        .iter()
        .copied()
        .filter(|&code| code != kuluu_render_ui::nameplate_marker::glyph::JOB_MASTER_CROWN);
    for (i, code) in icons_only.enumerate() {
        let Some(glyph) = icons.get(code) else {
            continue;
        };
        let is_tail = code == kuluu_render_ui::nameplate_marker::glyph::JOB_MASTER_TAIL;
        let step = icon_step(i, is_tail, glyph.width_units, glyph.height_units);
        run.push(IconUnits {
            code,
            x_units: pen + glyph.x_offset_units + step.x_nudge,
            y_units: glyph.y_offset_units + step.y_nudge,
            width_units: glyph.width_units * step.scale,
            height_units: glyph.height_units * step.scale,
        });
        pen += glyph.width_units * step.advance_scale;
    }
    (run, pen)
}

/// The marker run placed against the bundled font. Returns the placements and
/// the pen advance the name text starts after.
///
/// Retail lays icons and letters out in one run of shape-group cells, so an
/// icon's size is fixed against the *letter* cell (8x10 units against the
/// icon's 15x15), not against a line-height constant. `letter_px` is the same
/// ratio measured on our own font: one letter's advance and line box.
fn layout_icons(
    markers: &[u8],
    icons: Option<&crate::nameplate_icons::NameplateIcons>,
    letter_advance_px: f32,
    letter_box_px: f32,
) -> (Vec<IconPlacement>, f32) {
    let Some(icons) = icons else {
        return (Vec::new(), 0.0);
    };
    let Some(cell) = icons.letter_cell() else {
        return (Vec::new(), 0.0);
    };
    if cell.width_units <= 0.0 || cell.height_units <= 0.0 {
        return (Vec::new(), 0.0);
    }
    // One uniform unit, taken from the letter *advance*. Retail's glyph units
    // are square in cell space, so scaling each axis by its own ratio would
    // stretch a round icon into an egg on any font whose advance-to-line-box
    // aspect differs from retail's 8:10 cell. Sizing off the advance keeps the
    // icon-to-name width ratio retail has, and squares the icon.
    let unit_px = letter_advance_px / cell.width_units * ICON_DRAW_SCALE;
    let letter_center_units = cell.y_offset_units + cell.height_units / 2.0;

    // Each icon is centred on the text line the way retail's cells are.
    let (run, pen) = icon_run_units(markers, icons);
    let placements = run
        .into_iter()
        .map(|icon| IconPlacement {
            code: icon.code,
            x_px: icon.x_units * unit_px,
            y_px: letter_box_px / 2.0 + (icon.y_units - letter_center_units) * unit_px,
            width_px: icon.width_units * unit_px,
            height_px: icon.height_units * unit_px,
        })
        .collect();
    (placements, pen * unit_px)
}

/// The plate texture plus the texture-space y of its text line's center, so the
/// world transform can pin the line to the anchor however tall the icon overhang
/// makes the box.
struct PlateImage {
    image: Image,
    text_center_y_px: f32,
    line_px: f32,
    line_lift_px: f32,
    window_shaped: bool,
    name_region: PulseRegion,
}

/// Linkshell pearls keep their tint; retail forces every other icon to the
/// neutral diffuse (CXiActorNameDraw.cpp DrawActorNameText).
fn icon_tint(code: u8, linkshell_tint: [u8; 4]) -> [u8; 4] {
    if code == kuluu_render_ui::nameplate_marker::glyph::LINKSHELL {
        linkshell_tint
    } else {
        [u8::MAX; 4]
    }
}

/// Draws a name from the game's letter cells in square glyph units. The quad
/// stretches the texture across the window, so no axis is scaled here.
/// Returns `None` when a glyph is missing; the caller then uses the bundled
/// font.
fn rasterize_shape_group_plate(
    text: &str,
    color: [u8; 4],
    hp_pct: Option<u8>,
    markers: &[u8],
    linkshell_tint: [u8; 4],
    icons: &crate::nameplate_icons::NameplateIcons,
) -> Option<PlateImage> {
    let cell = icons.letter_cell()?;
    let t = SHAPE_TEXELS_PER_UNIT;

    let (mut marks, mut pen) = icon_run_units(markers, icons);
    if !marks.is_empty() {
        pen += icons.get(b' ')?.width_units;
    }
    let name_start = pen;
    let mut letters = Vec::with_capacity(text.len());
    for code in text.bytes() {
        let glyph = icons.get(code)?;
        letters.push((glyph, pen));
        pen += glyph.width_units;
    }
    if markers.contains(&kuluu_render_ui::nameplate_marker::glyph::JOB_MASTER_CROWN) {
        marks.extend(crown_units(pen / 2.0, icons));
    }

    let top = marks.iter().map(|m| m.y_units).fold(0.0_f32, f32::min);
    let bottom = marks
        .iter()
        .map(|m| m.y_units + m.height_units)
        .chain(
            letters
                .iter()
                .map(|(glyph, _)| glyph.y_offset_units + glyph.height_units),
        )
        .fold(cell.height_units, f32::max);
    // One unit of margin on every side.
    let width = ((pen + 2.0) * t).ceil() as u32;
    let text_height = ((bottom - top + 2.0) * t).ceil() as u32;
    let origin_x = t;
    let origin_y = (1.0 - top) * t;
    let line_center_y = origin_y + (cell.y_offset_units + cell.height_units / 2.0) * t;

    let height = text_height + SHAPE_HP_STRIP.rows();
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for (glyph, x_units) in letters {
        blit_icon(
            &mut pixels,
            width,
            text_height,
            &glyph.sprite,
            (origin_x + (x_units + glyph.x_offset_units) * t).round() as i32,
            (origin_y + glyph.y_offset_units * t).round() as i32,
            (glyph.width_units * t).round().max(1.0) as u32,
            (glyph.height_units * t).round().max(1.0) as u32,
            color,
        );
    }
    for mark in &marks {
        let Some(glyph) = icons.get(mark.code) else {
            continue;
        };
        blit_icon(
            &mut pixels,
            width,
            text_height,
            &glyph.sprite,
            (origin_x + mark.x_units * t).round() as i32,
            (origin_y + mark.y_units * t).round() as i32,
            (mark.width_units * t).round().max(1.0) as u32,
            (mark.height_units * t).round().max(1.0) as u32,
            icon_tint(mark.code, linkshell_tint),
        );
    }

    Some(PlateImage {
        // The reference rests the top edge of the letter cell on the anchor,
        // measured on the local name and on two reduced NPC names. Marks rise
        // above it.
        line_lift_px: -cell.height_units / 2.0 * t,
        name_region: PulseRegion::of_texels(
            Vec2::new(
                origin_x + (name_start - 1.0) * t,
                origin_y + cell.y_offset_units * t,
            ),
            Vec2::new(
                width as f32,
                origin_y + (cell.y_offset_units + cell.height_units) * t,
            ),
            UVec2::new(width, height),
        ),
        ..finish_plate(
            pixels,
            width,
            text_height,
            hp_pct,
            SHAPE_HP_STRIP,
            line_center_y,
            NAME_LINE_HEIGHT_UNITS * t,
            true,
        )
    })
}

#[allow(clippy::too_many_arguments)]
fn rasterize_plate(
    font: &FontArc,
    text: &str,
    px: f32,
    color: [u8; 4],
    hp_pct: Option<u8>,
    markers: &[u8],
    linkshell_tint: [u8; 4],
    icons: Option<&crate::nameplate_icons::NameplateIcons>,
) -> PlateImage {
    let scale = PxScale::from(px);
    let scaled = font.as_scaled(scale);
    let ascent = scaled.ascent();
    let line_h = text_line_height_px(font, px);

    let letter_advance_px = scaled.h_advance(scaled.glyph_id(char::from(REFERENCE_LETTER)));
    let (placements, icon_strip) = layout_icons(markers, icons, letter_advance_px, line_h as f32);
    // A space separates the marker run from the name
    // (docs/nameplate-size-observations.json).
    let separator_px = if placements.is_empty() {
        0.0
    } else {
        scaled.h_advance(scaled.glyph_id(' '))
    };
    let icon_strip_px = (icon_strip + separator_px).ceil().max(0.0) as u32;
    // Icons are taller than a text line and hang above and below it, so the
    // plate box grows to contain them.
    let icon_top_px = placements.iter().map(|p| p.y_px).fold(0.0_f32, f32::min);
    let icon_bottom_px = placements
        .iter()
        .map(|p| p.y_px + p.height_px)
        .fold(line_h as f32, f32::max);
    let top_extra_px = (-icon_top_px).max(0.0).ceil() as u32;
    let bottom_extra_px = (icon_bottom_px - line_h as f32).max(0.0).ceil() as u32;

    let mut pen_x = 0.0_f32;
    let mut max_x = 0.0_f32;
    let mut ink_left = 0.0_f32;
    let mut ink_right = 0.0_f32;
    let mut glyphs = Vec::with_capacity(text.chars().count());
    let mut prev = None;
    for ch in text.chars() {
        let g = scaled.scaled_glyph(ch);
        if let Some(p) = prev {
            pen_x += scaled.kern(p, g.id);
        }
        let advance = scaled.h_advance(g.id);

        let positioned = ab_glyph::Glyph {
            id: g.id,
            position: ab_glyph::point(pen_x, ascent),
            scale: g.scale,
        };
        pen_x += advance;
        max_x = max_x.max(pen_x);
        prev = Some(positioned.id);
        if let Some(outline) = scaled.outline_glyph(positioned) {
            let bounds = outline.px_bounds();
            ink_left = ink_left.min(bounds.min.x);
            ink_right = ink_right.max(bounds.max.x);
            glyphs.push(outline);
        }
    }

    let pad = (OUTLINE_RADIUS_PX + BOLD_DILATE_PX + 1) as u32;
    // Glyph ink can extend beyond advances, especially in oblique faces.
    let left_overhang = (-ink_left).max(0.0).ceil() as u32;
    let right_overhang = (ink_right - max_x.ceil()).max(0.0).ceil() as u32;
    let text_origin_x = pad + icon_strip_px + left_overhang;
    let text_origin_y = pad + top_extra_px;
    let width =
        (max_x.ceil() as u32).max(1) + 2 * pad + icon_strip_px + left_overhang + right_overhang;
    let text_height = line_h + 2 * pad + top_extra_px + bottom_extra_px;

    let height = text_height + LEGIBLE_HP_STRIP.rows();

    let mut coverage = vec![0u8; (width * height) as usize];
    for outline_glyph in glyphs {
        let bb = outline_glyph.px_bounds();
        outline_glyph.draw(|gx, gy, c| {
            let px_y = bb.min.y as i32 + gy as i32 + text_origin_y as i32;
            if px_y < 0 || px_y >= text_height as i32 {
                return;
            }
            let added = (c * 255.0).round().clamp(0.0, 255.0) as u8;
            for dx in 0..=BOLD_DILATE_PX {
                let px_x = bb.min.x as i32 + gx as i32 + dx + text_origin_x as i32;
                if px_x < 0 || px_x >= width as i32 {
                    continue;
                }
                let i = (px_y as u32 * width + px_x as u32) as usize;
                coverage[i] = coverage[i].saturating_add(added);
            }
        });
    }

    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let r = OUTLINE_RADIUS_PX;
    let r2 = r * r;
    let w_i = width as i32;
    let text_h_i = text_height as i32;
    for y in 0..text_h_i {
        for x in 0..w_i {
            let text_alpha = coverage[(y * w_i + x) as usize];

            let mut outline_alpha: u8 = 0;
            // An opaque glyph pixel fully covers the outline ((1 - ta) = 0),
            // so the neighborhood scan is skippable there.
            if text_alpha < u8::MAX || color[3] < u8::MAX {
                let y0 = (y - r).max(0);
                let y1 = (y + r).min(text_h_i - 1);
                let x0 = (x - r).max(0);
                let x1 = (x + r).min(w_i - 1);
                'scan: for ny in y0..=y1 {
                    let dy = ny - y;
                    let dy2 = dy * dy;
                    for nx in x0..=x1 {
                        let dx = nx - x;
                        if dx * dx + dy2 > r2 {
                            continue;
                        }
                        let na = coverage[(ny * w_i + nx) as usize];
                        if na > outline_alpha {
                            outline_alpha = na;
                            if outline_alpha == u8::MAX {
                                break 'scan;
                            }
                        }
                    }
                }
            }

            let ta = (text_alpha as f32 / 255.0) * (color[3] as f32 / 255.0);
            let oa = (outline_alpha as f32 / 255.0) * (OUTLINE_COLOR[3] as f32 / 255.0);
            let out_a = ta + (1.0 - ta) * oa;
            if out_a <= 0.0 {
                continue;
            }
            let inv = 1.0 / out_a;
            let or = color[0] as f32 * ta + OUTLINE_COLOR[0] as f32 * (1.0 - ta) * oa;
            let og = color[1] as f32 * ta + OUTLINE_COLOR[1] as f32 * (1.0 - ta) * oa;
            let ob = color[2] as f32 * ta + OUTLINE_COLOR[2] as f32 * (1.0 - ta) * oa;
            let pi = ((y * w_i + x) * 4) as usize;
            pixels[pi] = (or * inv).round().clamp(0.0, 255.0) as u8;
            pixels[pi + 1] = (og * inv).round().clamp(0.0, 255.0) as u8;
            pixels[pi + 2] = (ob * inv).round().clamp(0.0, 255.0) as u8;
            pixels[pi + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }

    if let Some(icons) = icons {
        for placement in &placements {
            let Some(glyph) = icons.get(placement.code) else {
                continue;
            };
            blit_icon(
                &mut pixels,
                width,
                text_height,
                &glyph.sprite,
                (pad as f32 + placement.x_px).round() as i32,
                (text_origin_y as f32 + placement.y_px).round() as i32,
                placement.width_px.round().max(1.0) as u32,
                placement.height_px.round().max(1.0) as u32,
                icon_tint(placement.code, linkshell_tint),
            );
        }
    }

    PlateImage {
        // The box starts after the icons' separating space and spans the line
        // with its outline.
        name_region: PulseRegion::of_texels(
            Vec2::new(
                text_origin_x.saturating_sub(left_overhang + pad) as f32,
                text_origin_y.saturating_sub(pad) as f32,
            ),
            Vec2::new(width as f32, (text_origin_y + line_h + pad) as f32),
            UVec2::new(width, height),
        ),
        ..finish_plate(
            pixels,
            width,
            text_height,
            hp_pct,
            LEGIBLE_HP_STRIP,
            text_origin_y as f32 + line_h as f32 * 0.5,
            line_h as f32,
            false,
        )
    }
}

/// Adds the HP bar to a drawn text box and builds the plate texture. `pixels`
/// holds `text_height` rows of straight-alpha text followed by `strip` rows.
#[allow(clippy::too_many_arguments)]
fn finish_plate(
    mut pixels: Vec<u8>,
    width: u32,
    text_height: u32,
    hp_pct: Option<u8>,
    strip: HpStrip,
    text_center_y_px: f32,
    line_px: f32,
    window_shaped: bool,
) -> PlateImage {
    let height = text_height + strip.rows();
    if let Some(pct) = hp_pct {
        let bar_pixel_w = (width as f32 * HP_BAR_WIDTH_FRACTION) as u32;
        let bar_x = (width.saturating_sub(bar_pixel_w)) / 2;
        let bar_y = text_height + strip.gap_px;
        let bar_h = strip.bar_px;
        let fill_color = hp_color_rgba(pct);

        for x in 0..bar_pixel_w {
            paint_pixel(&mut pixels, width, bar_x + x, bar_y, OUTLINE_COLOR);
            paint_pixel(
                &mut pixels,
                width,
                bar_x + x,
                bar_y + bar_h - 1,
                OUTLINE_COLOR,
            );
        }
        for y in 0..bar_h {
            paint_pixel(&mut pixels, width, bar_x, bar_y + y, OUTLINE_COLOR);
            paint_pixel(
                &mut pixels,
                width,
                bar_x + bar_pixel_w - 1,
                bar_y + y,
                OUTLINE_COLOR,
            );
        }

        let interior_w = bar_pixel_w.saturating_sub(2);
        let fill_w = (interior_w as f32 * pct.min(100) as f32 / 100.0).round() as u32;
        for y in 1..(bar_h - 1) {
            for x in 0..fill_w {
                paint_pixel(&mut pixels, width, bar_x + 1 + x, bar_y + y, fill_color);
            }
        }
    }

    // Premultiply (in linear space) before the mip build. Box-filtering
    // straight alpha lets the RGB of transparent texels dilute minified
    // strokes — glyphs turned semi-transparent and took on whatever was behind
    // the plate (sky vs wall read differently, kuluu-iic9 follow-up). With
    // premultiplied texels the filter weights color by coverage, and
    // AlphaMode::Premultiplied keeps the GPU blend consistent with it.
    premultiply_linear(&mut pixels);

    // The legible plate rasters at NAME_PX but draws minified almost everywhere the
    // depth ramp is past its plateau; without mips that minification aliases
    // the glyph edges into sparkle. A shape-group plate draws near its own
    // resolution, and a mip level averages its one-texel strokes to grey
    // where the reference keeps them white, so it has no mips. Clamp sampler:
    // the HP strip touches the texture edge, and a Repeat wrap would bleed it
    // across.
    let mut image = kuluu_render_gfx::zone_texture::image_with_mips(
        pixels,
        width,
        height,
        kuluu_render_gfx::zone_texture::TextureQuality {
            mipmaps: !window_shaped,
            anisotropy: 1,
        },
        false,
    );
    image.sampler = ImageSampler::linear();
    PlateImage {
        image,
        text_center_y_px,
        line_px,
        line_lift_px: strip.rows() as f32 * 0.5,
        window_shaped,
        name_region: PulseRegion::default(),
    }
}

fn premultiply_linear(pixels: &mut [u8]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = px[3] as f32 / 255.0;
        if px[3] == u8::MAX {
            continue;
        }
        if px[3] == 0 {
            px[..3].fill(0);
            continue;
        }
        for c in &mut px[..3] {
            *c = kuluu_render_gfx::zone_texture::linear_to_srgb(
                kuluu_render_gfx::zone_texture::srgb_to_linear(*c) * a,
            );
        }
    }
}

/// Scale one glyph sprite, icon or letter, into the plate and alpha-blend it
/// over what is already there. Retail filters these glyphs linearly
/// (CXiActorNameDraw.cpp CXiActorNameDraw::OnMove), so the resample is bilinear.
#[allow(clippy::too_many_arguments)]
fn blit_icon(
    pixels: &mut [u8],
    width: u32,
    max_y: u32,
    sprite: &ffxi_dat::ui_element::UiSprite,
    dst_x: i32,
    dst_y: i32,
    dst_w: u32,
    dst_h: u32,
    tint: [u8; 4],
) {
    if sprite.width == 0 || sprite.height == 0 {
        return;
    }
    for row in 0..dst_h {
        let y = dst_y + row as i32;
        if y < 0 || y >= max_y as i32 {
            continue;
        }
        let sy = (row as f32 + 0.5) / dst_h as f32 * sprite.height as f32 - 0.5;
        for col in 0..dst_w {
            let x = dst_x + col as i32;
            if x < 0 || x >= width as i32 {
                continue;
            }
            let sx = (col as f32 + 0.5) / dst_w as f32 * sprite.width as f32 - 0.5;
            let texel = sample_bilinear(sprite, sx, sy);

            let src_a = (u16::from(texel[3]) * ICON_ALPHA_MODULATE).min(u16::from(u8::MAX)) as u32
                * u32::from(tint[3])
                / u32::from(u8::MAX);
            if src_a == 0 {
                continue;
            }
            let pi = ((y as u32 * width + x as u32) * 4) as usize;
            let dst_a = u32::from(pixels[pi + 3]);
            let out_a = src_a + dst_a * (u32::from(u8::MAX) - src_a) / u32::from(u8::MAX);
            for c in 0..3 {
                let src = u32::from(texel[c]) * u32::from(tint[c]) / u32::from(u8::MAX);
                let dst = u32::from(pixels[pi + c]);
                let blended = (src * src_a
                    + dst * dst_a * (u32::from(u8::MAX) - src_a) / u32::from(u8::MAX))
                    / out_a.max(1);
                pixels[pi + c] = blended.min(u32::from(u8::MAX)) as u8;
            }
            pixels[pi + 3] = out_a.min(u32::from(u8::MAX)) as u8;
        }
    }
}

fn sample_bilinear(sprite: &ffxi_dat::ui_element::UiSprite, x: f32, y: f32) -> [u8; 4] {
    let clamp = |v: f32, max: u32| v.clamp(0.0, (max - 1) as f32);
    let (x, y) = (clamp(x, sprite.width), clamp(y, sprite.height));
    let (x0, y0) = (x.floor() as u32, y.floor() as u32);
    let (x1, y1) = (
        (x0 + 1).min(sprite.width - 1),
        (y0 + 1).min(sprite.height - 1),
    );
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);

    let texel = |tx: u32, ty: u32| -> [f32; 4] {
        let i = ((ty * sprite.width + tx) * 4) as usize;
        [
            sprite.rgba[i] as f32,
            sprite.rgba[i + 1] as f32,
            sprite.rgba[i + 2] as f32,
            sprite.rgba[i + 3] as f32,
        ]
    };
    let (a, b, c, d) = (texel(x0, y0), texel(x1, y0), texel(x0, y1), texel(x1, y1));
    let mut out = [0u8; 4];
    for i in 0..4 {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        out[i] = (top + (bottom - top) * fy).round().clamp(0.0, 255.0) as u8;
    }
    out
}

fn color_to_rgba8(c: Color) -> [u8; 4] {
    let s = c.to_srgba();
    [
        (s.red.clamp(0.0, 1.0) * 255.0).round() as u8,
        (s.green.clamp(0.0, 1.0) * 255.0).round() as u8,
        (s.blue.clamp(0.0, 1.0) * 255.0).round() as u8,
        (s.alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

#[inline]
fn paint_pixel(pixels: &mut [u8], width: u32, x: u32, y: u32, color: [u8; 4]) {
    let pi = ((y * width + x) * 4) as usize;
    if pi + 4 > pixels.len() {
        return;
    }
    pixels[pi] = color[0];
    pixels[pi + 1] = color[1];
    pixels[pi + 2] = color[2];
    pixels[pi + 3] = color[3];
}

fn hp_color_rgba(pct: u8) -> [u8; 4] {
    let f = (pct.min(100) as f32) / 100.0;
    let (r, g) = if f >= 0.5 {
        let t = (1.0 - f) * 2.0;
        (t, 1.0)
    } else {
        let t = f * 2.0;
        (1.0, t)
    };
    [(r * 255.0).round() as u8, (g * 255.0).round() as u8, 0, 255]
}

#[cfg(test)]
mod icon_raster_tests {
    use super::*;
    use crate::nameplate_icons::NameplateIcons;
    use kuluu_render_ui::nameplate_marker::glyph;

    const WHITE: [u8; 4] = [255, 255, 255, 255];

    fn font() -> FontArc {
        FontArc::try_from_slice(kuluu_render_ui::ui_font::DEJAVU_SANS_MONO)
            .expect("bundled font parses")
    }

    #[test]
    fn overhanging_glyph_outlines_keep_a_transparent_border() {
        for bytes in [
            kuluu_render_ui::ui_font::DEJAVU_SANS_MONO,
            kuluu_render_ui::entity_typography::OBLIQUE_FONT,
        ] {
            let font = FontArc::try_from_slice(bytes).unwrap();
            for name in ["W", "AW", "jW", "Wenzel", "Readability"] {
                let plate = rasterize_plate(&font, name, NAME_PX, WHITE, None, &[], WHITE, None);
                let size = plate.image.texture_descriptor.size;
                let pixels = plate.image.data.as_ref().unwrap();
                assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
                for y in 0..size.height {
                    assert_eq!(
                        pixels[(y * size.width * 4 + 3) as usize],
                        0,
                        "left edge: {name}"
                    );
                    assert_eq!(
                        pixels[((y * size.width + size.width - 1) * 4 + 3) as usize],
                        0,
                        "right edge: {name}"
                    );
                }
            }
        }
    }

    fn retail_icons() -> Option<NameplateIcons> {
        let root = ffxi_dat::archive::open_test_install()?;
        let codes = [
            glyph::PLAY_ONLINE,
            glyph::LINKDEAD,
            glyph::AWAY,
            glyph::SEEKING,
            glyph::LINKSHELL,
            glyph::BAZAAR,
            glyph::AUTO_PARTY,
            glyph::JOB_MASTER,
            glyph::JOB_MASTER_TAIL,
        ];
        let mut icons = NameplateIcons::default();
        let loaded = kuluu_render_ui::ui_element_atlas::read_ui_dats(&root)
            .into_iter()
            .any(|(_, bytes)| icons.load_from_dat(&bytes, &codes));
        loaded.then_some(icons)
    }

    /// Premultiplied invariant: no texel may carry more color than coverage
    /// (decoded rgb <= alpha), else the GPU's One/OneMinusSrcAlpha blend turns
    /// the excess additive and the plate brightens over bright backgrounds.
    #[test]
    fn raster_is_premultiplied_no_texel_outshines_its_coverage() {
        let font = font();
        let plate = rasterize_plate(&font, "Test", NAME_PX, WHITE, Some(50), &[], WHITE, None);
        let data = plate.image.data.as_ref().expect("raster is CPU-side");
        let mip0 = (plate.image.width() * plate.image.height() * 4) as usize;
        let quantization_slack = 2.0 / 255.0;
        for px in data[..mip0].as_chunks::<4>().0 {
            let a = px[3] as f32 / 255.0;
            for &c in &px[..3] {
                assert!(
                    kuluu_render_gfx::zone_texture::srgb_to_linear(c) <= a + quantization_slack,
                    "texel {px:?} carries color beyond its alpha"
                );
            }
        }
    }

    #[test]
    fn no_markers_leaves_the_plate_the_size_it_always_was() {
        let font = font();
        let bare = rasterize_plate(&font, "Test", NAME_PX, WHITE, None, &[], WHITE, None);
        let with_empty_icons =
            rasterize_plate(&font, "Test", NAME_PX, WHITE, None, &[], WHITE, None);
        assert_eq!(bare.image.width(), with_empty_icons.image.width());
        assert_eq!(bare.image.height(), with_empty_icons.image.height());
    }

    /// A bare plate's box center IS the anchor — pinned against the real
    /// raster, not invented numbers, so a layout change (outline pad, HP
    /// strip) that shifts every nameplate vertically cannot pass unnoticed.
    #[test]
    fn a_real_bare_raster_needs_no_quad_rise() {
        let font = font();
        let line_px = text_line_height_px(&font, NAME_PX) as f32;
        let bare = rasterize_plate(&font, "Test", NAME_PX, WHITE, None, &[], WHITE, None);
        assert_eq!(
            quad_center_rise(
                0.02,
                line_px,
                bare.image.height(),
                bare.text_center_y_px,
                bare.line_lift_px
            ),
            0.0
        );
    }

    #[test]
    fn the_second_icon_sits_low_over_the_first() {
        const BOX_UNITS: f32 = 15.0;
        let first = icon_step(0, false, BOX_UNITS, BOX_UNITS);
        let second = icon_step(1, false, BOX_UNITS, BOX_UNITS);
        let pen = BOX_UNITS * first.advance_scale;

        assert_eq!(BOX_UNITS * second.scale, BOX_UNITS * 0.64);
        assert!((pen + second.x_nudge - BOX_UNITS * 0.60).abs() < 1e-4);
        assert!((second.y_nudge - BOX_UNITS * 0.42).abs() < 1e-4);
    }

    #[test]
    fn markers_without_a_loaded_glyph_set_are_a_no_op() {
        let font = font();
        let bare = rasterize_plate(&font, "Test", NAME_PX, WHITE, None, &[], WHITE, None);
        let unresolved = rasterize_plate(
            &font,
            "Test",
            NAME_PX,
            WHITE,
            None,
            &[glyph::LINKSHELL],
            WHITE,
            None,
        );
        assert_eq!(
            (bare.image.width(), bare.image.height()),
            (unresolved.image.width(), unresolved.image.height()),
            "a plate must not reserve icon space it cannot draw"
        );
    }

    /// Gated on a retail install (self-skips). At ICON_DRAW_SCALE the pearl
    /// rides inside the text line; where its residual overhang still grows the
    /// box, quad_center_rise pins the line, so width is the only hard guarantee.
    #[test]
    fn real_dat_pearl_widens_the_plate() {
        let Some(icons) = retail_icons() else {
            return;
        };
        let font = font();
        let bare = rasterize_plate(
            &font,
            "Test",
            NAME_PX,
            WHITE,
            None,
            &[],
            WHITE,
            Some(&icons),
        );
        let with_pearl = rasterize_plate(
            &font,
            "Test",
            NAME_PX,
            WHITE,
            None,
            &[glyph::LINKSHELL],
            WHITE,
            Some(&icons),
        );
        assert!(
            with_pearl.image.width() > bare.image.width(),
            "the icon strip must widen the plate"
        );
        assert!(
            with_pearl.text_center_y_px >= bare.text_center_y_px,
            "an icon may push the line down inside the box, never lift it"
        );
    }

    /// Gated on a retail install (self-skips). The pearl is the one icon retail
    /// tints, so a coloured linkshell must actually change its pixels.
    #[test]
    fn real_dat_pearl_takes_the_linkshell_tint() {
        let Some(icons) = retail_icons() else {
            return;
        };
        let font = font();
        let red: [u8; 4] = [255, 0, 0, 255];
        let untinted = rasterize_plate(
            &font,
            "Test",
            NAME_PX,
            WHITE,
            None,
            &[glyph::LINKSHELL],
            WHITE,
            Some(&icons),
        );
        let tinted = rasterize_plate(
            &font,
            "Test",
            NAME_PX,
            WHITE,
            None,
            &[glyph::LINKSHELL],
            red,
            Some(&icons),
        );
        assert_eq!(untinted.image.width(), tinted.image.width());
        assert_ne!(
            untinted.image.data, tinted.image.data,
            "the pearl must respond to the linkshell colour"
        );

        let green_total: u64 = tinted
            .image
            .data
            .as_ref()
            .expect("raster is CPU-side")
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u64::from(p[1]) * u64::from(p[3]))
            .sum();
        let green_untinted: u64 = untinted
            .image
            .data
            .as_ref()
            .expect("raster is CPU-side")
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| u64::from(p[1]) * u64::from(p[3]))
            .sum();
        assert!(
            green_total < green_untinted,
            "a red pearl must carry less green than an untinted one"
        );
    }

    /// Gated on a retail install (self-skips). Every other icon is forced to the
    /// neutral diffuse, so the tint must not reach it.
    #[test]
    fn real_dat_non_pearl_icons_ignore_the_linkshell_tint() {
        let Some(icons) = retail_icons() else {
            return;
        };
        let font = font();
        let plain = rasterize_plate(
            &font,
            "Test",
            NAME_PX,
            WHITE,
            None,
            &[glyph::AWAY],
            WHITE,
            Some(&icons),
        );
        let with_tint = rasterize_plate(
            &font,
            "Test",
            NAME_PX,
            WHITE,
            None,
            &[glyph::AWAY],
            [255, 0, 0, 255],
            Some(&icons),
        );
        assert_eq!(plain.image.data, with_tint.image.data);
    }

    /// Gated on a retail install (self-skips). The tail glyph does not advance
    /// the pen, so it must not widen the plate beyond the star alone.
    #[test]
    fn real_dat_job_master_tail_does_not_advance_the_pen() {
        let Some(icons) = retail_icons() else {
            return;
        };
        let font = font();
        let star = rasterize_plate(
            &font,
            "Test",
            NAME_PX,
            WHITE,
            None,
            &[glyph::JOB_MASTER],
            WHITE,
            Some(&icons),
        );
        let star_with_tail = rasterize_plate(
            &font,
            "Test",
            NAME_PX,
            WHITE,
            None,
            &[glyph::JOB_MASTER, glyph::JOB_MASTER_TAIL],
            WHITE,
            Some(&icons),
        );
        assert_eq!(star.image.width(), star_with_tail.image.width());
        assert_ne!(
            star.image.data, star_with_tail.image.data,
            "the tail still draws, it just does not advance"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_actors::scene::Target;

    #[test]
    fn a_name_behind_a_loaded_scene_maps_default_camera_is_withheld() {
        let eye = Some(Vec3::new(0.0, 1.7, 0.0));
        let behind = Vec3::new(-9.6, -2.75, 61.08);
        let ahead = Vec3::new(-9.6, -2.75, -61.08);
        assert!(behind_scene_load_camera(eye, behind));
        assert!(!behind_scene_load_camera(eye, ahead));
        assert!(!behind_scene_load_camera(None, behind));
    }

    fn keyed_entity(status: u8, hp_pct: Option<u8>) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id: 1,
            act_index: 1,
            kind: EntityKind::Mob,
            name: Some("Damselfly".into()),
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct,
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
            status,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    #[test]
    fn luopan_models_withhold_the_name_of_owned_and_peer_pets_only() {
        let mut table = kuluu_render_core::entity_table::EntityTable::default();
        let mut pet = |id, modelid, name: &str| {
            let mut entity = keyed_entity(0, Some(100));
            entity.id = id;
            entity.kind = EntityKind::Pet;
            entity.name = Some(name.into());
            entity.look = Some(kuluu_snapshot::EntityLook::Standard { modelid });
            entity.name_vis = Some(0);
            table.upsert(&entity);
        };
        // Geo-Fury (2850), the other end of the range (2865), and an ordinary pet model.
        pet(1, 2850, "Luopan");
        pet(2, 2865, "Luopan");
        pet(3, 337, "Carrie");
        let withheld = |id| other_name_withheld(table.get(id).unwrap(), None, false, false);
        assert!(withheld(1));
        assert!(withheld(2));
        assert!(!withheld(3), "an ordinary pet keeps its name");
    }

    /// Zone 261 event 36: the event shows and dresses every actor, and only the
    /// alter ego arrived from the server with an ordinary model.
    #[test]
    fn an_event_actor_is_named_by_the_model_class_the_server_sent() {
        let standard = |modelid| kuluu_snapshot::EntityLook::Standard { modelid };
        let mut table = kuluu_render_core::entity_table::EntityTable::default();
        for (id, event_model) in [(1, 2706), (2, 2716), (3, 2706)] {
            let mut entity = keyed_entity(6, Some(100));
            entity.id = id;
            entity.kind = EntityKind::Npc;
            entity.look = Some(standard(event_model));
            entity.name_vis = Some(0);
            table.upsert(&entity);
            table.set_cutscene_shown(id, true);
        }
        let withheld = |id, server_model| {
            other_name_withheld(
                table.get(id).unwrap(),
                Some(&standard(server_model)),
                true,
                false,
            )
        };
        assert!(withheld(1, 52), "the original Ygnas has no name");
        assert!(withheld(2, 52), "the maid has no name");
        assert!(!withheld(3, 2714), "the alter ego is named");
    }

    #[test]
    fn walking_and_unused_pearl_tint_do_not_change_raster_pixels() {
        let colors = kuluu_render_ui::nameplate_color::NameColorTable::default();
        let key = |entity: &kuluu_snapshot::Entity| {
            raster_key_for(
                entity,
                kuluu_render_ui::nameplate_color::SelfContext {
                    self_id: None,
                    party: &[],
                    self_server_status: 0,
                    live_dead: None,
                },
                &colors,
                false,
                None,
            )
        };
        let mut entity = keyed_entity(0, Some(100));
        entity.kind = EntityKind::Pc;
        let initial = key(&entity);
        entity.pos.x += 1.0;
        entity.heading = 10;
        entity.char_flags.linkshell_color = [10, 20, 30];
        assert_eq!(initial, key(&entity));
        entity.char_flags.linkshell = true;
        let pearl = key(&entity);
        entity.char_flags.linkshell_color = [30, 20, 10];
        assert_ne!(pearl, key(&entity));
    }

    #[test]
    fn raster_key_ignores_status_flips_but_tracks_death() {
        let colors = kuluu_render_ui::nameplate_color::NameColorTable::default();
        let key = |e: &kuluu_snapshot::Entity| {
            let ctx = kuluu_render_ui::nameplate_color::SelfContext {
                self_id: None,
                party: &[],
                self_server_status: 0,
                live_dead: None,
            };
            raster_key_for(e, ctx, &colors, false, None)
        };
        let idle = key(&keyed_entity(0, Some(100)));
        assert_eq!(
            idle,
            key(&keyed_entity(1, Some(100))),
            "an engage/disengage status flip must not re-raster"
        );
        assert_ne!(
            idle,
            key(&keyed_entity(0, Some(0))),
            "death recolours the plate"
        );
    }

    #[test]
    fn nameplate_system_hides_during_loading_and_restores_without_a_snapshot() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<kuluu_render_gfx::graphics::settings::GraphicsSettings>()
            .init_resource::<kuluu_render_core::hud_settings::HudSettings>()
            .init_resource::<CameraMode>()
            .init_resource::<Time>()
            .init_resource::<Target>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<BillboardFont>()
            .init_resource::<kuluu_render_ui::nameplate_color::NameColorTable>()
            .init_resource::<crate::nameplate_icons::NameplateIcons>()
            .init_resource::<NameplateLettering>()
            .init_resource::<NameplateBillboardDebug>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<crate::cutscene::EventNameOverrides>()
            .add_systems(Update, update_nameplate_billboards_system);
        app.world_mut().spawn((
            OperatorCamera,
            Transform::default(),
            Projection::Perspective(PerspectiveProjection::default()),
            test_frustum(Transform::default()),
        ));
        let actor = app
            .world_mut()
            .spawn((
                Transform::from_xyz(0.0, 0.0, -10.0),
                WorldEntity {
                    id: 1,
                    act_index: 1,
                    kind: EntityKind::Mob,
                },
            ))
            .id();
        let plate = app
            .world_mut()
            .spawn((
                NameplateBillboard {
                    entity_id: 1,
                    kind: EntityKind::Mob,
                    base_name: "Damselfly".into(),
                    rastered: None,
                    last_alpha: 1.0,
                    next_key_check_frame: 0,
                },
                BillboardAspect {
                    width: 130,
                    height: 130,
                    text_center_y_px: 53.0,
                    line_px: text_line_height_px(
                        &BillboardFont::from_world(&mut World::new()).0,
                        NAME_PX,
                    ) as f32,
                    line_lift_px: LEGIBLE_HP_STRIP.rows() as f32 * 0.5,
                    window_shaped: false,
                },
                Transform::default(),
                Visibility::Visible,
                MeshMaterial3d::<StandardMaterial>(Handle::default()),
            ))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(plate),
            Some(&Visibility::Hidden)
        );
        app.world_mut().entity_mut(actor).insert(NameplateLocator {
            offset: Some(Vec3::Y * 3.5),
            root_attached: true,
            anchor_joint: None,
            plate_reference: None,
            model_scale: 1.0,
            seat_shift: Vec3::ZERO,
            name_rise: kuluu_render_core::nameplate_locator::MOUNTED_ANCHOR_RISE,
        });
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(plate),
            Some(&Visibility::Visible)
        );
        let position = app.world().get::<Transform>(plate).unwrap().translation;
        assert!((position.y - 3.5).abs() < 1e-5);
        app.world_mut()
            .entity_mut(actor)
            .insert(kuluu_render_core::components::BodylessLook);
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(plate),
            Some(&Visibility::Hidden),
            "a look with no body has no plate"
        );
        app.world_mut()
            .entity_mut(actor)
            .remove::<kuluu_render_core::components::BodylessLook>();
        app.update();
        let ticks = |app: &App| {
            let plate = app.world().entity(plate);
            (
                plate.get_ref::<Transform>().unwrap().last_changed(),
                plate.get_ref::<Visibility>().unwrap().last_changed(),
            )
        };
        let settled = ticks(&app);
        app.update();
        assert_eq!(ticks(&app), settled, "a still plate is not rewritten");
        app.world_mut()
            .entity_mut(actor)
            .remove::<NameplateLocator>();
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(plate),
            Some(&Visibility::Hidden)
        );
        app.world_mut().entity_mut(actor).insert(NameplateLocator {
            offset: Some(Vec3::Y * 2.6),
            root_attached: true,
            anchor_joint: None,
            plate_reference: None,
            model_scale: 1.0,
            seat_shift: Vec3::ZERO,
            name_rise: kuluu_render_core::nameplate_locator::MOUNTED_ANCHOR_RISE,
        });
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(plate),
            Some(&Visibility::Visible)
        );
        assert!((app.world().get::<Transform>(plate).unwrap().translation.y - 2.6).abs() < 1e-5);
        for shown in [false, true] {
            app.insert_resource(OverheadNames { shown });
            app.update();
            let expected = if shown {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
            assert_eq!(app.world().get::<Visibility>(plate), Some(&expected));
        }
        for (mog_house_exit, expected) in [(true, Visibility::Hidden), (false, Visibility::Visible)]
        {
            app.insert_resource(kuluu_render_ui::hud_hide::HudHidden {
                mog_house_exit,
                ..default()
            });
            app.update();
            assert_eq!(app.world().get::<Visibility>(plate), Some(&expected));
        }
        let authoritative = *app.world().get::<Transform>(actor).unwrap();
        app.world_mut().entity_mut(actor).insert(
            kuluu_render_core::components::ActorVisualPosition(Vec3::new(0.4, 0.0, -9.8)),
        );
        app.update();
        let visual = app.world().get::<Transform>(plate).unwrap().translation;
        assert!((visual.x - 0.4).abs() < 1e-5);
        assert!((visual.y - 2.6).abs() < 1e-5);
        assert!((visual.z + 9.8).abs() < 1e-5);
        assert_eq!(*app.world().get::<Transform>(actor).unwrap(), authoritative);
        app.world_mut()
            .entity_mut(actor)
            .remove::<kuluu_render_core::components::ActorVisualPosition>();
        app.update();
        assert!(
            app.world()
                .get::<Transform>(plate)
                .unwrap()
                .translation
                .x
                .abs()
                < 1e-5
        );
        app.world_mut().despawn(actor);
        app.update();
        assert!(app.world().get_entity(plate).is_err());
    }

    fn test_frustum(transform: Transform) -> bevy::camera::primitives::Frustum {
        use bevy::camera::{CameraProjection, PerspectiveProjection};
        PerspectiveProjection::default().compute_frustum(&GlobalTransform::from(transform))
    }

    /// A minimal app wired the same way as
    /// [`nameplate_system_hides_during_loading_and_restores_without_a_snapshot`],
    /// plus a real `EntityTable` record and a real `StandardMaterial` asset so
    /// re-raster is observable as a texture-handle change.
    fn throttle_test_app(actor_pos: Vec3, initial_hp_pct: Option<u8>) -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<kuluu_render_gfx::graphics::settings::GraphicsSettings>()
            .init_resource::<kuluu_render_core::hud_settings::HudSettings>()
            .init_resource::<CameraMode>()
            .init_resource::<Time>()
            .init_resource::<Target>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<BillboardFont>()
            .init_resource::<kuluu_render_ui::nameplate_color::NameColorTable>()
            .init_resource::<crate::nameplate_icons::NameplateIcons>()
            .init_resource::<NameplateLettering>()
            .init_resource::<NameplateBillboardDebug>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<crate::cutscene::EventNameOverrides>()
            .add_systems(Update, update_nameplate_billboards_system);
        app.world_mut().spawn((
            OperatorCamera,
            Transform::default(),
            Projection::Perspective(PerspectiveProjection::default()),
            test_frustum(Transform::default()),
        ));
        app.world_mut().spawn((
            Transform::from_translation(actor_pos),
            WorldEntity {
                id: 1,
                act_index: 1,
                kind: EntityKind::Mob,
            },
            NameplateLocator {
                offset: Some(Vec3::ZERO),
                root_attached: false,
                anchor_joint: None,
                plate_reference: None,
                model_scale: 1.0,
                seat_shift: Vec3::ZERO,
                name_rise: kuluu_render_core::nameplate_locator::MOUNTED_ANCHOR_RISE,
            },
        ));
        let material = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial::default());
        let plate = app
            .world_mut()
            .spawn((
                NameplateBillboard {
                    entity_id: 1,
                    kind: EntityKind::Mob,
                    base_name: "Damselfly".into(),
                    rastered: None,
                    last_alpha: 1.0,
                    next_key_check_frame: 0,
                },
                BillboardAspect {
                    width: 130,
                    height: 130,
                    text_center_y_px: 53.0,
                    line_px: text_line_height_px(
                        &BillboardFont::from_world(&mut World::new()).0,
                        NAME_PX,
                    ) as f32,
                    line_lift_px: LEGIBLE_HP_STRIP.rows() as f32 * 0.5,
                    window_shaped: false,
                },
                Transform::default(),
                Visibility::Visible,
                MeshMaterial3d(material),
            ))
            .id();
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&keyed_entity(0, initial_hp_pct));
        (app, plate)
    }

    #[test]
    fn a_full_size_name_ignores_its_depth_until_the_mark_ends() {
        use crate::actor_marks::MarkedActors;
        const DEPTH: f32 = 20.0;
        let marked = |id| MarkedActors {
            cursor: Some(id),
            ..default()
        };
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -DEPTH), Some(100));
        // The first frame rasters the plate, the second sizes the new raster.
        app.update();
        app.update();
        let scale = |app: &App| app.world().get::<Transform>(plate).unwrap().scale;
        let far = scale(&app);
        app.insert_resource(marked(2));
        app.update();
        assert_eq!(scale(&app), far, "another actor's mark");
        app.insert_resource(marked(1));
        app.update();
        let growth = scale(&app) / far;
        let want = 1.0 / legibility_scale_for_view_depth(DEPTH).unwrap();
        assert!(want > 1.0);
        assert!((growth.x - want).abs() < 1e-4, "{growth:?}");
        assert!((growth.y - want).abs() < 1e-4, "{growth:?}");
        app.insert_resource(MarkedActors::default());
        app.update();
        assert_eq!(scale(&app), far, "the distance size returns at once");
    }

    #[test]
    fn full_size_replaces_the_depth_ramp_in_both_letterings() {
        const DEPTH: f32 = 25.0;
        let ramp = scale_for_view_depth(DEPTH).unwrap();
        let legible = legibility_scale_for_view_depth(DEPTH).unwrap();
        assert_eq!(plate_depth_scale(DEPTH, legible, true, false), ramp);
        assert_eq!(plate_depth_scale(DEPTH, legible, false, false), legible);
        for window_shaped in [true, false] {
            assert_eq!(plate_depth_scale(DEPTH, legible, window_shaped, true), 1.0);
        }
        let top = |full_size| {
            line_top_above_anchor(NameplateLettering::Legible, DEPTH, 720.0, full_size).unwrap()
        };
        assert!((top(true) * legible - top(false)).abs() < 1e-4);
        assert_eq!(
            line_top_above_anchor(NameplateLettering::Owned, DEPTH, 720.0, true),
            Some(0.0),
            "a hung line starts on the anchor at any size"
        );
    }

    fn move_test_actor(app: &mut App, position: Vec3) {
        let world = app.world_mut();
        let mut actors = world.query_filtered::<&mut Transform, With<WorldEntity>>();
        actors.single_mut(world).unwrap().translation = position;
    }

    #[test]
    fn model_name_suppression_does_not_hide_the_actor_or_survive_a_visible_model() {
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        let mut record = keyed_entity(0, Some(100));
        record.look = Some(kuluu_snapshot::EntityLook::Standard { modelid: 51 });
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&record);
        advance_one_frame(&mut app);
        assert_eq!(
            app.world().get::<Visibility>(plate),
            Some(&Visibility::Hidden)
        );
        assert_eq!(
            app.world_mut()
                .query::<&WorldEntity>()
                .iter(app.world())
                .count(),
            1
        );
        assert_eq!(record.name_vis, None);
        record.look = Some(kuluu_snapshot::EntityLook::Standard { modelid: 60 });
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&record);
        advance_one_frame(&mut app);
        advance_one_frame(&mut app);
        assert_eq!(
            app.world().get::<Visibility>(plate),
            Some(&Visibility::Visible)
        );
    }

    /// A dead mob keeps its plate through the corpse hold, fade and invisible wait. The
    /// plate goes when the despawn sequence reaches `Disappeared`, and the actor stays.
    #[test]
    fn a_disappeared_corpse_draws_no_plate_but_keeps_the_actor() {
        use kuluu_render_actors::corpse_fade::{ActorDespawnSequence, DespawnPhase};
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(0));
        let actor = app
            .world_mut()
            .query_filtered::<Entity, With<WorldEntity>>()
            .single(app.world())
            .unwrap();
        advance_one_frame(&mut app);
        advance_one_frame(&mut app);
        assert_eq!(
            app.world().get::<Visibility>(plate),
            Some(&Visibility::Visible),
            "no sequence"
        );
        for (phase, expected) in [
            (DespawnPhase::Hold, Visibility::Visible),
            (DespawnPhase::Fade, Visibility::Visible),
            (DespawnPhase::Gone, Visibility::Visible),
            (DespawnPhase::Disappeared, Visibility::Hidden),
        ] {
            app.world_mut()
                .entity_mut(actor)
                .insert(ActorDespawnSequence {
                    elapsed: 0.0,
                    phase,
                });
            advance_one_frame(&mut app);
            advance_one_frame(&mut app);
            assert_eq!(
                app.world().get::<Visibility>(plate),
                Some(&expected),
                "{phase:?}"
            );
        }
        assert!(app.world().get_entity(plate).is_ok());
        assert!(app.world().get_entity(actor).is_ok());
    }

    #[test]
    fn npc_wire_name_suppression_updates_without_removing_the_actor() {
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        let mut record = keyed_entity(0, Some(100));
        record.kind = EntityKind::Npc;
        record.look = Some(kuluu_snapshot::EntityLook::Standard { modelid: 2321 });
        for (flags, force_visible, hidden) in [
            (0x70, false, true),
            (0x08, false, true),
            (0x20, false, true),
            (0x20, true, false),
            (0, false, false),
        ] {
            record.name_vis = Some(flags);
            record.char_flags.play_online = force_visible;
            app.world_mut()
                .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
                .upsert(&record);
            advance_one_frame(&mut app);
            advance_one_frame(&mut app);
            let expected = if hidden {
                Visibility::Hidden
            } else {
                Visibility::Visible
            };
            assert_eq!(app.world().get::<Visibility>(plate), Some(&expected));
            assert_eq!(
                app.world_mut()
                    .query::<&WorldEntity>()
                    .iter(app.world())
                    .count(),
                1
            );
        }
    }

    /// A running event decides the names of the actors it shows, hides or
    /// marks with 0x92; a bystander keeps the server rule, camera lock or not.
    /// The server name-hide flag of a 0x00E actor outlasts the event's show.
    #[test]
    fn a_running_event_decides_the_names_of_its_own_actors() {
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        let mut record = keyed_entity(0, Some(100));
        record.kind = EntityKind::Npc;
        record.look = Some(kuluu_snapshot::EntityLook::Standard { modelid: 2321 });
        record.name_vis = Some(0x20);
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&record);
        let check = |app: &mut App, expected: Visibility, why: &str| {
            advance_one_frame(app);
            advance_one_frame(app);
            assert_eq!(
                app.world().get::<Visibility>(plate),
                Some(&expected),
                "{why}"
            );
        };
        check(
            &mut app,
            Visibility::Hidden,
            "no event: the server name-hide flag",
        );
        app.insert_resource(crate::cutscene::EventNameplates { event_loaded: true });
        check(
            &mut app,
            Visibility::Hidden,
            "a bystander keeps the server rule",
        );
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_cutscene_shown(1, true);
        check(
            &mut app,
            Visibility::Hidden,
            "the server name-hide flag outlasts the event's show",
        );
        record.name_vis = Some(0);
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&record);
        check(
            &mut app,
            Visibility::Visible,
            "an actor the event shows is named",
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .event_actor_flags = vec![kuluu_snapshot::EventActorFlags {
            id: 1,
            extra_a: true,
            ..Default::default()
        }];
        check(&mut app, Visibility::Hidden, "0x92 withholds the name");
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .event_actor_flags
            .clear();
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_cutscene_shown(1, false);
        check(
            &mut app,
            Visibility::Hidden,
            "an actor the event hides has no name",
        );
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .clear_cutscene_shown();
        check(
            &mut app,
            Visibility::Visible,
            "a bystander NPC keeps its name",
        );
    }

    /// An event that hides the local player, or marks it with 0x92, withholds
    /// the player's own name. The name returns when the event shows the player
    /// again, clears the mark or ends.
    #[test]
    fn an_event_that_hides_the_local_player_withholds_its_name() {
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        let mut record = keyed_entity(0, Some(100));
        record.kind = EntityKind::Pc;
        record.look = Some(kuluu_snapshot::EntityLook::Standard { modelid: 2321 });
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&record);
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_self_id(Some(1));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(1);
        let check = |app: &mut App, expected: Visibility, why: &str| {
            advance_one_frame(app);
            advance_one_frame(app);
            assert_eq!(
                app.world().get::<Visibility>(plate),
                Some(&expected),
                "{why}"
            );
        };
        let shown = |app: &mut App, shown: Option<bool>| {
            let mut table = app
                .world_mut()
                .resource_mut::<kuluu_render_core::entity_table::EntityTable>();
            match shown {
                Some(shown) => table.set_cutscene_shown(1, shown),
                None => table.clear_cutscene_shown(),
            }
        };
        check(&mut app, Visibility::Visible, "no event");
        app.insert_resource(crate::cutscene::EventNameplates { event_loaded: true });
        check(
            &mut app,
            Visibility::Visible,
            "an event that leaves the player",
        );
        shown(&mut app, Some(false));
        check(&mut app, Visibility::Hidden, "the event hides the player");
        shown(&mut app, Some(true));
        check(&mut app, Visibility::Visible, "the event shows the player");
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .event_actor_flags = vec![kuluu_snapshot::EventActorFlags {
            id: 1,
            extra_a: true,
            ..Default::default()
        }];
        check(&mut app, Visibility::Hidden, "0x92 withholds the own name");
        shown(&mut app, None);
        check(
            &mut app,
            Visibility::Hidden,
            "0x92 on a player whom the event does not show",
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .event_actor_flags
            .clear();
        check(&mut app, Visibility::Visible, "the mark is gone");
        shown(&mut app, Some(false));
        app.insert_resource(crate::cutscene::EventNameplates {
            event_loaded: false,
        });
        check(&mut app, Visibility::Visible, "the event ended");
        shown(&mut app, None);
    }

    /// The server's own hide flag withholds the local player's name until the
    /// event's script shows the player.
    #[test]
    fn the_server_hide_flag_withholds_the_own_name_until_the_event_shows_the_player() {
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        let mut record = keyed_entity(0, Some(100));
        record.kind = EntityKind::Pc;
        record.look = Some(kuluu_snapshot::EntityLook::Standard { modelid: 2321 });
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&record);
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_self_id(Some(1));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(1);
        let check = |app: &mut App, expected: Visibility, why: &str| {
            advance_one_frame(app);
            advance_one_frame(app);
            assert_eq!(
                app.world().get::<Visibility>(plate),
                Some(&expected),
                "{why}"
            );
        };
        let hide = |app: &mut App, hidden: bool| {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .self_hide_flag = hidden;
        };
        check(&mut app, Visibility::Visible, "no flag");
        hide(&mut app, true);
        check(&mut app, Visibility::Hidden, "before the event loads");
        app.insert_resource(crate::cutscene::EventNameplates { event_loaded: true });
        check(&mut app, Visibility::Hidden, "the script has not shown");
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .set_cutscene_shown(1, true);
        check(&mut app, Visibility::Visible, "the script shows the player");
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .clear_cutscene_shown();
        app.insert_resource(crate::cutscene::EventNameplates {
            event_loaded: false,
        });
        check(&mut app, Visibility::Hidden, "the server still hides");
        hide(&mut app, false);
        check(&mut app, Visibility::Visible, "the server clears the flag");
    }

    /// The local player's event withholds another player's name, not the
    /// local player's own or an NPC's, and the name returns when the hide ends.
    #[test]
    fn the_local_players_event_withholds_other_player_names() {
        use kuluu_render_actors::event_other_pcs::EventOtherPcHide;
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        // The actor integration publishes the visibility the plate pass reads.
        app.add_systems(
            Update,
            kuluu_render_actors::scene::apply_invis_flag_system
                .before(update_nameplate_billboards_system),
        );
        let mut record = keyed_entity(0, Some(100));
        record.kind = EntityKind::Pc;
        let set_wire_kind = |app: &mut App, kind: EntityKind| {
            let mut wires = app.world_mut().query::<&mut WorldEntity>();
            for mut wire in wires.iter_mut(app.world_mut()) {
                wire.kind = kind;
            }
        };
        set_wire_kind(&mut app, EntityKind::Pc);
        record.look = Some(kuluu_snapshot::EntityLook::Standard { modelid: 2321 });
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&record);
        let check = |app: &mut App, expected: Visibility, why: &str| {
            advance_one_frame(app);
            advance_one_frame(app);
            assert_eq!(
                app.world().get::<Visibility>(plate),
                Some(&expected),
                "{why}"
            );
        };
        let set_self = |app: &mut App, id: u32| {
            app.world_mut()
                .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
                .set_self_id(Some(id));
        };
        set_self(&mut app, 2);
        check(&mut app, Visibility::Visible, "no event");
        app.insert_resource(EventOtherPcHide::with_mode(0x2003));
        check(&mut app, Visibility::Hidden, "another player in the event");
        record.kind = EntityKind::Npc;
        set_wire_kind(&mut app, EntityKind::Npc);
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&record);
        check(&mut app, Visibility::Visible, "an NPC keeps its name");
        record.kind = EntityKind::Pc;
        set_wire_kind(&mut app, EntityKind::Pc);
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&record);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(1);
        set_self(&mut app, 1);
        check(
            &mut app,
            Visibility::Visible,
            "the local player keeps its name",
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(2);
        set_self(&mut app, 2);
        app.insert_resource(EventOtherPcHide::default());
        check(&mut app, Visibility::Visible, "the hide ended");
    }

    /// The plate pass reads the one published visibility: a translucent own character and a
    /// hidden peer lose the plate, and it returns when the decision is Shown again.
    #[test]
    fn the_published_visibility_withholds_the_plate_and_restores_it() {
        use kuluu_render_actors::actor_visibility::ActorVisibility;
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&keyed_entity(0, Some(100)));
        let wire = app
            .world_mut()
            .query_filtered::<Entity, With<WorldEntity>>()
            .single(app.world())
            .unwrap();
        for (decision, expected) in [
            (ActorVisibility::Shown, Visibility::Visible),
            (ActorVisibility::SelfTranslucent, Visibility::Hidden),
            (ActorVisibility::Hidden, Visibility::Hidden),
            (ActorVisibility::Shown, Visibility::Visible),
        ] {
            app.world_mut().entity_mut(wire).insert(decision);
            advance_one_frame(&mut app);
            advance_one_frame(&mut app);
            assert_eq!(
                app.world().get::<Visibility>(plate),
                Some(&expected),
                "{decision:?}"
            );
        }
    }

    #[test]
    fn first_raster_waits_for_visibility_and_uses_latest_facts() {
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, 10.0), Some(100));
        app.update();
        assert!(base_color_texture_of(&app, plate).is_none());
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&keyed_entity(0, Some(0)));
        move_test_actor(&mut app, Vec3::new(0.0, 0.0, -10.0));
        advance_one_frame(&mut app);
        let first = base_color_texture_of(&app, plate);
        assert!(first.is_some());
        assert_eq!(
            app.world().get::<Visibility>(plate),
            Some(&Visibility::Hidden)
        );
        advance_one_frame(&mut app);
        assert_eq!(base_color_texture_of(&app, plate), first);
        assert_eq!(
            app.world().get::<Visibility>(plate),
            Some(&Visibility::Visible)
        );
    }

    /// The reference draws the own name only once the own model appears after a
    /// zone change (kuluu-next-yxn4.114, paired GM !zone 100 burst).
    #[test]
    fn the_own_plate_waits_for_the_own_model_at_zone_arrival() {
        use kuluu_render_core::zone_arrival::{ZoneArrivalPhase, ZoneArrivalState};
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        app.init_resource::<ZoneArrivalState>();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(1);
        let visibility = |app: &App| app.world().get::<Visibility>(plate).copied();
        let publish = |app: &mut App, phase| {
            app.world_mut()
                .resource_mut::<ZoneArrivalState>()
                .publish(phase);
            advance_one_frame(app);
            advance_one_frame(app);
        };
        publish(&mut app, ZoneArrivalPhase::Loading);
        assert_eq!(visibility(&app), Some(Visibility::Hidden));
        publish(&mut app, ZoneArrivalPhase::Streaming);
        assert_eq!(visibility(&app), Some(Visibility::Hidden), "model withheld");
        publish(&mut app, ZoneArrivalPhase::Ready);
        assert_eq!(visibility(&app), Some(Visibility::Visible));
    }

    /// Only the baseline arrival owner withholds other models through Streaming, so only it
    /// withholds their plates.
    #[test]
    fn other_plates_wait_for_streaming_only_under_the_baseline_arrival() {
        use kuluu_render_core::graphics_settings::{EnhancedGraphicsOwners, EnhancedLever};
        use kuluu_render_core::zone_arrival::{ZoneArrivalPhase, ZoneArrivalState};
        let streaming_visibility = |enhanced: bool| {
            let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
            app.init_resource::<ZoneArrivalState>();
            if enhanced {
                app.insert_resource(
                    EnhancedGraphicsOwners::default().with(EnhancedLever::ActorArrival),
                );
                app.world_mut()
                    .resource_mut::<kuluu_render_core::graphics_settings::GraphicsSettings>()
                    .enhanced_actor_arrival = true;
            }
            app.world_mut()
                .resource_mut::<ZoneArrivalState>()
                .publish(ZoneArrivalPhase::Streaming);
            advance_one_frame(&mut app);
            advance_one_frame(&mut app);
            app.world().get::<Visibility>(plate).copied()
        };
        assert_eq!(streaming_visibility(false), Some(Visibility::Hidden));
        assert_eq!(streaming_visibility(true), Some(Visibility::Visible));
    }

    fn base_color_texture_of(app: &App, plate: Entity) -> Option<Handle<Image>> {
        let mat_handle = app.world().get::<MeshMaterial3d<StandardMaterial>>(plate)?;
        app.world()
            .resource::<Assets<StandardMaterial>>()
            .get(&mat_handle.0)?
            .base_color_texture
            .clone()
    }

    /// A blank-named actor that an event renamed loses its plate when the override is
    /// cleared at event end, and no new plate is made for it.
    #[test]
    fn a_blank_named_actor_keeps_no_plate_after_its_event_rename_ends() {
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        let mut record = keyed_entity(0, Some(100));
        record.name = Some(String::new());
        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&record);
        app.world_mut()
            .resource_mut::<crate::cutscene::EventNameOverrides>()
            .set(1, "Feliz".into());
        advance_one_frame(&mut app);
        assert_eq!(
            app.world()
                .get::<NameplateBillboard>(plate)
                .expect("a plate while the event names the actor")
                .base_name,
            "Feliz"
        );
        app.world_mut()
            .resource_mut::<crate::cutscene::EventNameOverrides>()
            .clear();
        advance_one_frame(&mut app);
        advance_one_frame(&mut app);
        let plates = app
            .world_mut()
            .query::<&NameplateBillboard>()
            .iter(app.world())
            .count();
        assert_eq!(plates, 0);
    }

    fn advance_one_frame(app: &mut App) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(1.0 / RETAIL_FPS));
        app.update();
    }

    /// An actor well outside the camera's view frustum (but still in front of
    /// it, past the view-depth gate) holds its last raster across a key change
    /// until `OFFSCREEN_RASTER_CHECK_INTERVAL_FRAMES` elapses, then catches up.
    #[test]
    fn offscreen_key_check_is_throttled_then_catches_up() {
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        app.update();
        move_test_actor(&mut app, Vec3::new(20.0, 0.0, -10.0));
        app.update();
        let baseline = base_color_texture_of(&app, plate);
        assert!(baseline.is_some(), "the plate was rastered while visible");

        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&keyed_entity(0, Some(0)));
        for _ in 0..(OFFSCREEN_RASTER_CHECK_INTERVAL_FRAMES - 1) {
            advance_one_frame(&mut app);
        }
        assert_eq!(
            base_color_texture_of(&app, plate),
            baseline,
            "an off-screen plate must hold its bake until the throttle window elapses"
        );

        advance_one_frame(&mut app);
        assert_ne!(
            base_color_texture_of(&app, plate),
            baseline,
            "an off-screen plate must still catch up once the throttle window elapses"
        );
    }

    /// An actor directly in the camera's view is not throttled: a key change
    /// re-rasters on the very next frame regardless of `next_key_check_frame`.
    #[test]
    fn onscreen_plate_reraster_is_never_throttled() {
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        app.update();
        let baseline = base_color_texture_of(&app, plate);
        assert!(baseline.is_some());

        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&keyed_entity(0, Some(0)));
        advance_one_frame(&mut app);
        assert_ne!(
            base_color_texture_of(&app, plate),
            baseline,
            "an on-screen plate must re-raster the very next frame"
        );
    }

    /// An actor behind the camera's view-depth gate (`hidden_depth`) keeps
    /// rechecking its raster key every frame, per the pre-existing
    /// view-independent invariant — the throttle applies only to the
    /// in-front-but-off-screen case.
    #[test]
    fn hidden_depth_plate_still_checks_every_frame() {
        let (mut app, plate) = throttle_test_app(Vec3::new(0.0, 0.0, -10.0), Some(100));
        app.update();
        move_test_actor(&mut app, Vec3::new(0.0, 0.0, 10.0));
        app.update();
        let baseline = base_color_texture_of(&app, plate);
        assert!(baseline.is_some());
        assert_eq!(
            app.world().get::<Visibility>(plate),
            Some(&Visibility::Hidden)
        );

        app.world_mut()
            .resource_mut::<kuluu_render_core::entity_table::EntityTable>()
            .upsert(&keyed_entity(0, Some(0)));
        advance_one_frame(&mut app);
        assert_ne!(
            base_color_texture_of(&app, plate),
            baseline,
            "a hidden_depth plate must re-raster the very next frame"
        );
    }

    /// With and without a mark above the line, a negative lift of half the
    /// letter cell leaves the top of the cell on the anchor.
    #[test]
    fn a_hung_line_keeps_its_cell_top_on_the_anchor() {
        let (line_world, line_px, cell_px) = (0.02_f32, 32.0, 40.0);
        for (h, tc) in [(57_u32, 24.0), (77, 32.0)] {
            let center = quad_center_rise(line_world, line_px, h, tc, -cell_px / 2.0)
                + line_world * (h as f32 * 0.5 - tc) / line_px;
            let top = center + line_world * (cell_px / 2.0) / line_px;
            assert!(top.abs() < 1e-7, "cell top {top} for a {h}-row plate");
        }
    }

    #[test]
    fn text_line_pins_to_one_anchor_height_with_or_without_icons() {
        // (texture height, text-center y) pairs consistent with the raster
        // layout: an icon's overhang grows the box and pushes the line down
        // inside it by the same amount above and below.
        let line_world = 0.02;
        let line_px = 94.0;
        let bare = (130, 53.0);
        let pearl = (160, 68.0);
        // Top overhang exceeding the bottom: the box grows asymmetrically, so
        // a rise of exactly zero (a "pin the box center" impl) would move the
        // line. This is the fixture that makes the equality non-vacuous.
        let lopsided = (160, 75.0);
        // Where the line lands relative to the anchor: the quad rise plus the
        // line's own offset from the quad center.
        let line_height = |(h, tc): (u32, f32)| {
            quad_center_rise(
                line_world,
                line_px,
                h,
                tc,
                LEGIBLE_HP_STRIP.rows() as f32 * 0.5,
            ) + line_world * (h as f32 * 0.5 - tc) / line_px
        };
        assert!((line_height(bare) - line_height(pearl)).abs() < 1e-9);
        assert!((line_height(bare) - line_height(lopsided)).abs() < 1e-9);
        assert!(
            quad_center_rise(
                line_world,
                line_px,
                lopsided.0,
                lopsided.1,
                LEGIBLE_HP_STRIP.rows() as f32 * 0.5
            ) > 0.0,
            "an upward overhang lifts the quad to keep the line put"
        );
        assert_eq!(
            quad_center_rise(
                line_world,
                line_px,
                bare.0,
                bare.1,
                LEGIBLE_HP_STRIP.rows() as f32 * 0.5
            ),
            0.0,
            "a bare plate keeps its box centered on the anchor"
        );
    }

    #[test]
    fn self_billboard_matches_known_self_id() {
        assert!(is_self_billboard(0xCAFE, Some(0xCAFE)));
    }

    #[test]
    fn other_entities_are_not_self() {
        assert!(!is_self_billboard(0x4242, Some(0xCAFE)));
    }

    #[test]
    fn unknown_self_id_matches_nothing() {
        assert!(!is_self_billboard(0xCAFE, None));
    }

    #[test]
    fn zero_self_id_is_unresolved_not_a_match() {
        assert!(!is_self_billboard(0, Some(0)));
    }

    #[test]
    fn self_plate_hidden_only_in_first_person() {
        assert!(self_plate_hidden(true, CameraMode::FirstPerson));
        assert!(!self_plate_hidden(true, CameraMode::Chase));
    }

    #[test]
    fn other_plates_visible_in_both_camera_modes() {
        assert!(!self_plate_hidden(false, CameraMode::FirstPerson));
        assert!(!self_plate_hidden(false, CameraMode::Chase));
    }

    const SCALE_EPSILON: f32 = 1e-5;
    // The deepest drawable plate: (0x1004 - 4095) / 80.
    const SCALE_FLOOR: f32 = 0.0625;

    #[test]
    fn scale_ramp_matches_retail_depth_table() {
        let table = [
            (3.0_f32, 1.0_f32),
            (5.0, 1.0),
            (5.38, 1.0),
            (5.5, 0.9875),
            (10.0, 0.5625),
            (20.0, 0.3125),
            (50.0, 0.1625),
            (100.0, 0.1125),
            (500.0, SCALE_FLOOR),
            (5000.0, SCALE_FLOOR),
        ];
        for (depth, want) in table {
            let got = scale_for_view_depth(depth).expect("depth is inside the drawable range");
            assert!(
                (got - want).abs() < SCALE_EPSILON,
                "depth {depth}: got {got}, want {want}"
            );
        }
    }

    #[test]
    fn window_shaped_plate_scale_follows_the_depth_ramp_at_field_and_chase_depths() {
        // Reference field fixture and cs 15 chase camera: the local name shrinks
        // by the same depth ramp as other names.
        let table = [
            (4.0_f32, 1.0_f32),
            (5.38, 1.0),
            (10.0, 0.5625),
            (50.0, 0.1625),
            (100.0, 0.1125),
        ];
        for (depth, want) in table {
            let legible = legibility_scale_for_view_depth(depth).unwrap();
            let got = window_shaped_plate_scale(depth, legible);
            assert!(
                (got - want).abs() < SCALE_EPSILON,
                "depth {depth}: got {got}, want {want}"
            );
        }
    }

    #[test]
    fn plates_outrank_camera_anchored_transparents_at_any_populated_distance() {
        // Camera-anchored quads (lens flare, weather) rank ~0 in the
        // Transparent3d sort; a plate at view depth d ranks -d + bias. Server
        // entity visibility tops out near 50 yalms; 1000 bounds it with room.
        const FARTHEST_POPULATED_ENTITY_YALMS: f32 = 1000.0;
        const { assert!(NAMEPLATE_SORT_BIAS - FARTHEST_POPULATED_ENTITY_YALMS > 0.0) }
    }

    #[test]
    fn legibility_floor_caps_the_retail_shrink_without_touching_near_plates() {
        assert_eq!(legibility_scale_for_view_depth(3.0), Some(1.0));
        assert_eq!(
            legibility_scale_for_view_depth(10.0),
            scale_for_view_depth(10.0)
        );
        for depth in [20.0, 50.0, 100.0, 5000.0] {
            assert_eq!(
                legibility_scale_for_view_depth(depth),
                Some(NAMEPLATE_MIN_DEPTH_SCALE),
                "depth {depth} must sit on the legibility floor"
            );
        }
        assert_eq!(legibility_scale_for_view_depth(0.5), None);
        assert_eq!(legibility_scale_for_view_depth(1.0e6), None);
    }

    #[test]
    fn plateau_ends_at_the_fade_start_depth() {
        assert_eq!(
            view_depth_to_fixed_point(5.38),
            Some(FADE_START_DEPTH_FIXED - 1)
        );
        assert_eq!(view_depth_to_fixed_point(5.4), Some(FADE_START_DEPTH_FIXED));
        assert_eq!(scale_for_view_depth(5.38), Some(1.0));
        assert_eq!(scale_for_view_depth(5.4), Some(1.0));
        assert!(scale_for_view_depth(5.5).unwrap() < 1.0);
    }

    #[test]
    fn deepest_drawable_plate_sits_on_the_floor() {
        assert_eq!(
            view_depth_to_fixed_point(5000.0),
            Some(MAX_DRAWABLE_DEPTH_FIXED)
        );
        let floor = (FADE_END_DEPTH_FIXED - MAX_DRAWABLE_DEPTH_FIXED) as f32
            / (FADE_END_DEPTH_FIXED - FADE_START_DEPTH_FIXED) as f32;
        assert!((floor - SCALE_FLOOR).abs() < SCALE_EPSILON);
    }

    #[test]
    fn plates_inside_one_yalm_of_the_view_plane_are_dropped() {
        assert_eq!(scale_for_view_depth(1.0), None);
        assert_eq!(scale_for_view_depth(0.5), None);
        assert_eq!(scale_for_view_depth(-10.0), None);
    }

    #[test]
    fn plates_past_the_far_clip_are_dropped() {
        assert_eq!(scale_for_view_depth(1.0e6), None);
    }

    #[test]
    fn scale_never_grows_with_depth() {
        let mut prev = 1.0_f32;
        for step in 2..2000 {
            let depth = step as f32 * 0.5;
            let Some(scale) = scale_for_view_depth(depth) else {
                continue;
            };
            assert!(scale <= prev + SCALE_EPSILON, "depth {depth} scaled up");
            assert!(
                scale >= SCALE_FLOOR - SCALE_EPSILON,
                "depth {depth} below floor"
            );
            prev = scale;
        }
    }

    #[test]
    fn target_alpha_pulse_breathes_between_half_and_full() {
        let trough = (TARGET_PULSE_BIAS - TARGET_PULSE_AMPLITUDE) / TARGET_PULSE_DIVISOR;
        let crest = (TARGET_PULSE_BIAS + TARGET_PULSE_AMPLITUDE) / TARGET_PULSE_DIVISOR;
        for frame in 0..FULL_TURN_DEGREES {
            let alpha = target_alpha_pulse(frame);
            assert!((trough..=crest).contains(&alpha), "frame {frame}: {alpha}");
        }
        assert!(
            (target_alpha_pulse(0) - TARGET_PULSE_BIAS / TARGET_PULSE_DIVISOR).abs()
                < SCALE_EPSILON
        );
    }

    #[test]
    fn target_alpha_pulse_period_is_a_full_turn_of_frames() {
        fn gcd(a: u32, b: u32) -> u32 {
            if b == 0 {
                a
            } else {
                gcd(b, a % b)
            }
        }
        let period = FULL_TURN_DEGREES / gcd(FULL_TURN_DEGREES, TARGET_PULSE_DEGREES_PER_FRAME);
        for frame in 0..period {
            assert_eq!(
                target_alpha_pulse(frame),
                target_alpha_pulse(frame + period)
            );
        }
    }

    /// Bounding box of the pixels `hit` accepts at or right of `from_x`, as
    /// (left, right, top, bottom).
    fn bounds(
        image: &[[u8; 4]],
        width: usize,
        from_x: usize,
        hit: impl Fn([u8; 4]) -> bool,
    ) -> (usize, usize, usize, usize) {
        let mut found = (usize::MAX, 0, usize::MAX, 0);
        for (i, px) in image.iter().enumerate() {
            let (x, y) = (i % width, i / width);
            if x >= from_x && hit(*px) {
                found = (
                    found.0.min(x),
                    found.1.max(x),
                    found.2.min(y),
                    found.3.max(y),
                );
            }
        }
        assert_ne!(found.0, usize::MAX, "no pixel matched");
        found
    }

    /// Gated on a retail install (self-skips). The job-master run sits above
    /// the name and never widens the plate or shifts the name.
    #[test]
    fn the_job_master_crown_raises_the_plate_without_widening_it() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut icons = crate::nameplate_icons::NameplateIcons::default();
        let codes = crate::nameplate_icons::plate_codes();
        assert!(kuluu_render_ui::ui_element_atlas::read_ui_dats(&root)
            .into_iter()
            .any(|(_, bytes)| icons.load_from_dat(&bytes, &codes)));
        let plate = |markers: &[u8]| {
            rasterize_shape_group_plate(
                "Surveythrr",
                [u8::MAX; 4],
                None,
                markers,
                [u8::MAX; 4],
                &icons,
            )
            .expect("every letter resolves")
        };
        use kuluu_render_ui::nameplate_marker::glyph;
        let bare = plate(&[glyph::BAZAAR]);
        let crowned = plate(&[glyph::BAZAAR, glyph::JOB_MASTER_CROWN]);
        assert_eq!(bare.image.width(), crowned.image.width());
        assert!(crowned.image.height() > bare.image.height());
        assert!(crowned.text_center_y_px > bare.text_center_y_px);
        let alone = plate(&[glyph::JOB_MASTER_CROWN]);
        assert!(
            alone.image.width() < crowned.image.width(),
            "the crown adds no icon prefix"
        );
    }

    /// Gated on a 2026 retail install (self-skips): its letter art is italic
    /// and heavier than that of older installs. The reference draws the
    /// local name `Shadecheck` with the new-player mark at 1280x720 as recorded in
    /// docs/nameplate-size-observations.json: ten white letter cores 13 px
    /// tall at the listed columns, and a red mark 26x23 px whose top is 5 px
    /// above the letters.
    #[test]
    fn shape_group_plate_matches_the_reference_name_at_1280x720() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        if !root.profile().name().starts_with("retail-2026") {
            return;
        }
        let mut icons = crate::nameplate_icons::NameplateIcons::default();
        let codes = crate::nameplate_icons::plate_codes();
        assert!(kuluu_render_ui::ui_element_atlas::read_ui_dats(&root)
            .into_iter()
            .any(|(_, bytes)| icons.load_from_dat(&bytes, &codes)));
        let plate = rasterize_shape_group_plate(
            "Shadecheck",
            [u8::MAX; 4],
            None,
            &[kuluu_render_ui::nameplate_marker::glyph::NEW_PLAYER],
            [u8::MAX; 4],
            &icons,
        )
        .expect("every letter resolves");
        assert!(plate.window_shaped);
        assert_eq!(
            plate.line_px,
            NAME_LINE_HEIGHT_UNITS * SHAPE_TEXELS_PER_UNIT
        );

        // Sample the plate at window pixel centres, as the linear sampler
        // does, over a mid-grey ground.
        let per_texel = Vec2::new(1280.0, 720.0) * NAME_SCREEN_SCALE / SHAPE_TEXELS_PER_UNIT;
        let (tw, th) = (plate.image.width() as usize, plate.image.height() as usize);
        let data = plate.image.data.as_ref().expect("plate pixels");
        assert_eq!(data.len(), tw * th * 4, "a shape-group plate has no mips");
        let texel = |x: usize, y: usize, c: usize| f32::from(data[(y * tw + x) * 4 + c]);
        let (sw, sh) = (
            (tw as f32 * per_texel.x) as usize,
            (th as f32 * per_texel.y) as usize,
        );
        let mut screen = vec![[0u8; 4]; sw * sh];
        for sy in 0..sh {
            for sx in 0..sw {
                let u = ((sx as f32 + 0.5) / per_texel.x - 0.5).clamp(0.0, (tw - 1) as f32);
                let v = ((sy as f32 + 0.5) / per_texel.y - 0.5).clamp(0.0, (th - 1) as f32);
                let (x0, y0) = (u as usize, v as usize);
                let (x1, y1) = ((x0 + 1).min(tw - 1), (y0 + 1).min(th - 1));
                let (fx, fy) = (u - x0 as f32, v - y0 as f32);
                let mix = |c: usize| {
                    let top = texel(x0, y0, c) + (texel(x1, y0, c) - texel(x0, y0, c)) * fx;
                    let bottom = texel(x0, y1, c) + (texel(x1, y1, c) - texel(x0, y1, c)) * fx;
                    top + (bottom - top) * fy
                };
                // The texels are premultiplied; add the ground under them.
                let ground = 96.0 * (255.0 - mix(3)) / 255.0;
                for (c, out) in screen[sy * sw + sx].iter_mut().take(3).enumerate() {
                    *out = (mix(c) + ground).min(255.0) as u8;
                }
            }
        }

        let red = bounds(&screen, sw, 0, |p| p[0] > 170 && p[1] < 90 && p[2] < 90);
        // The mark has white highlights of its own; the letters start past it.
        let white = bounds(&screen, sw, red.1 + 8, |p| p[0].min(p[1]).min(p[2]) > 215);
        let near = |got: usize, want: usize| got.abs_diff(want) <= 2;
        assert!(near(red.1 - red.0 + 1, 26), "mark wide: {red:?}");
        assert!(near(red.3 - red.2 + 1, 23), "mark tall: {red:?}");
        assert!(near(white.3 - white.2 + 1, 13), "letters tall: {white:?}");
        assert!(
            near(white.2 - red.2, 5),
            "mark above name: {red:?} {white:?}"
        );

        // First and last column of each letter, counted from the mark's
        // right edge, against the reference frame's columns.
        const REFERENCE_RUNS: [(usize, usize); 10] = [
            (24, 38),
            (50, 62),
            (72, 83),
            (93, 107),
            (119, 130),
            (143, 154),
            (167, 179),
            (191, 202),
            (215, 226),
            (239, 251),
        ];
        let lit = |x: usize| (0..sh).any(|y| screen[y * sw + x].iter().take(3).all(|c| *c > 215));
        let mut runs: Vec<(usize, usize)> = Vec::new();
        // A dim column can split a stem from its arch; letters are at least
        // eight columns apart.
        for x in (white.0..=white.1).filter(|&x| lit(x)) {
            match runs.last_mut() {
                Some(run) if run.1 + 3 >= x => run.1 = x,
                _ => runs.push((x, x)),
            }
        }
        let runs: Vec<(usize, usize)> = runs
            .into_iter()
            .map(|(left, right)| (left - red.1, right - red.1))
            .collect();
        assert_eq!(runs.len(), REFERENCE_RUNS.len(), "letters: {runs:?}");
        for (got, want) in runs.iter().zip(REFERENCE_RUNS) {
            assert!(
                got.0.abs_diff(want.0) <= 1 && got.1.abs_diff(want.1) <= 1,
                "letters: {runs:?}"
            );
        }
    }

    /// A shape-group plate is sized in glyph units: down by the viewport
    /// height and across by its width, with no legibility scale. The local
    /// name shrinks with depth like other names.
    #[test]
    fn shape_group_plates_stretch_with_the_window_and_shrink_with_depth() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<kuluu_render_gfx::graphics::settings::GraphicsSettings>()
            .init_resource::<kuluu_render_core::hud_settings::HudSettings>()
            .init_resource::<CameraMode>()
            .init_resource::<Time>()
            .init_resource::<Target>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<BillboardFont>()
            .init_resource::<kuluu_render_ui::nameplate_color::NameColorTable>()
            .init_resource::<crate::nameplate_icons::NameplateIcons>()
            .add_plugins(ClientDatNameplateLetteringPlugin)
            .init_resource::<NameplateBillboardDebug>()
            .init_resource::<kuluu_render_core::entity_table::EntityTable>()
            .init_resource::<crate::cutscene::EventNameOverrides>()
            .add_systems(Update, update_nameplate_billboards_system);
        assert_eq!(
            *app.world().resource::<NameplateLettering>(),
            NameplateLettering::ShapeGroup
        );
        const SELF_ID: u32 = 7;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(SELF_ID);
        let projection = PerspectiveProjection {
            aspect_ratio: 16.0 / 9.0,
            ..default()
        };
        let half_fov_tan = (projection.fov * 0.5).tan();
        app.world_mut().spawn((
            OperatorCamera,
            Transform::default(),
            Projection::Perspective(projection),
            test_frustum(Transform::default()),
        ));
        let depth = 10.0;
        let mut plate = |id: u32| {
            app.world_mut().spawn((
                Transform::from_xyz(0.0, 0.0, -depth),
                WorldEntity {
                    id,
                    act_index: id as u16,
                    kind: EntityKind::Pc,
                },
                NameplateLocator {
                    offset: Some(Vec3::ZERO),
                    root_attached: true,
                    anchor_joint: None,
                    plate_reference: None,
                    model_scale: 1.0,
                    seat_shift: Vec3::ZERO,
                    name_rise: kuluu_render_core::nameplate_locator::MOUNTED_ANCHOR_RISE,
                },
            ));
            app.world_mut()
                .spawn((
                    NameplateBillboard {
                        entity_id: id,
                        kind: EntityKind::Pc,
                        base_name: "Name".into(),
                        rastered: None,
                        last_alpha: 1.0,
                        next_key_check_frame: 0,
                    },
                    BillboardAspect {
                        width: 400,
                        height: 100,
                        text_center_y_px: 50.0,
                        line_px: 32.0,
                        line_lift_px: 0.0,
                        window_shaped: true,
                    },
                    Transform::default(),
                    Visibility::Visible,
                    MeshMaterial3d::<StandardMaterial>(Handle::default()),
                ))
                .id()
        };
        let (own, other) = (plate(SELF_ID), plate(SELF_ID + 1));
        app.update();

        let line = 2.0 * depth * half_fov_tan * NAME_LINE_SCREEN_FRACTION;
        let ramp = scale_for_view_depth(depth).unwrap();
        assert!(ramp < 1.0);
        let own_scale = app.world().get::<Transform>(own).unwrap().scale;
        assert!(
            (own_scale.y - line * ramp * 100.0 / 32.0).abs() < 1e-5,
            "{own_scale:?}"
        );
        assert!(
            (own_scale.x / own_scale.y - 4.0 * 16.0 / 9.0).abs() < 1e-4,
            "{own_scale:?}"
        );
        let other_scale = app.world().get::<Transform>(other).unwrap().scale;
        assert!(
            (other_scale.y - own_scale.y).abs() < 1e-5,
            "{other_scale:?}"
        );
        assert!((other_scale.x / other_scale.y - own_scale.x / own_scale.y).abs() < 1e-4);

        let mut view = crate::mog_view_pose::ShownViewPose::default();
        view.show(crate::mog_view_pose::ViewPose::default());
        app.insert_resource(view);
        app.update();
        let shown = |plate| *app.world().get::<Visibility>(plate).unwrap();
        assert_eq!(shown(own), Visibility::Hidden);
        assert_ne!(shown(other), Visibility::Hidden);
    }
}
