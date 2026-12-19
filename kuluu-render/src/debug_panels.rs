//! Debug-panel state shared by the HUD and the render layers below it: panel flags, graphics
//! metrics, and the nameplate pass debug record.

use std::sync::Mutex;

use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct HudPanels {
    pub perf: bool,
    pub target_cycle: bool,
    pub mesh_debug: bool,
    /// Debug noclip (kuluu-q5sn follow-up): bypass the client-side wall clamp
    /// in movement. Grounding stays on. Toggled from the Debug menu NoClip row
    /// or /noclip; both flip this same flag.
    pub noclip: bool,
    /// Enhanced build only: forces the reference weapon draw/sheathe movement
    /// hold back on (the gated build lifts it by default).
    #[cfg(feature = "enhanced-engage-move-lock-off")]
    pub engage_anim_lock: bool,
    /// Debug auto-enter (enternity-style): when on, event-dialog message frames
    /// advance themselves after their read time instead of waiting for Enter.
    /// Choice frames, item lines, text-entry frames, server custom menus, and
    /// the enternity blacklist (Paintbrush of Souls, Geomantic Reservoir) are
    /// not advanced. Toggled from the Debug menu "Auto-Enter CS" row.
    pub auto_enter_cs: bool,
    /// Stair-climber debug: when true, shows the status panel populated by
    /// the input crate's stair detection state (orbs, slopes, classification
    /// counts). Independent from `stair_draw` (whether the in-world gizmos
    /// render); either can be on without the other.
    pub stair_debug: bool,
    /// Draws the in-world stair-climber gizmos (ring orbs, purple march,
    /// head sphere, ramp line). Off = detection still runs (the character
    /// still climbs), just no visuals.
    pub stair_draw: bool,
    /// Graphics-debug panel (win/img/panel metrics). Runtime-only, no persist.
    pub graphics_debug: bool,
    /// Nameplate Debug panel: last-two-tick pass state from the final in-view
    /// nameplate pass (extract/bind/draw counters + far-plate clip position).
    /// Runtime-only, no persist.
    pub nameplate_debug: bool,
    /// Rolling panel-position capture to panelpositions.txt. Runtime-only,
    /// default off so the game does not spam a log unasked. No persist.
    pub position_log: bool,
    /// Debug weather gate (Debug menu Weather row): when true, suppresses the
    /// active-weather modifier (ambient tint/brightness, sun mul, lightning)
    /// and precipitation particles so scene-graphic errors can be isolated.
    /// The zone DAT environment (sky, base ambient, distance fog) is untouched —
    /// that is what the Fog row controls. Runtime-only, no persist.
    pub weather_off: bool,
    /// Debug fog gate (Debug menu Fog row): when true, strips every fog layer
    /// (DAT DistanceFog, volumetric ground haze + its volume entity) so
    /// scene-graphic errors can be isolated. Independent of `weather_off`.
    /// Runtime-only, no persist.
    pub fog_off: bool,
    /// Debug Entity List overlay (Debug menu "Entity List" row): when true,
    /// shows a scrollable dump of every live wire entity from the
    /// EntityTable — id, name, kind, position, status byte, hp%, invis/name-
    /// hidden/dead flags. Mouse wheel scrolls; default off.
    /// Runtime-only, no persist.
    pub entity_list: bool,
}

#[derive(Resource, Default)]
pub struct GraphicsDebugState {
    /// Window physical size + scale factor.
    pub win: (u32, u32, f32),
    /// Render-scale off-screen image size ((0, 0) when the path is inactive).
    pub img: (u32, u32),
    /// The measured panel's laid-out rect: center (physical px) + size.
    pub panel: (f32, f32, f32, f32),
}

/// One render tick's worth of pass state, for the Debug menu "Nameplate
/// Debug" panel. Counters cover every stage between a billboard existing in
/// the scene and its quad actually drawn: extract skips, GPU texture cache
/// misses, bind failures, pipeline readiness, and where the farthest plate
/// lands in clip space (the on-screen check).
#[derive(Clone, Copy)]
pub struct NameplateFrameSnap {
    pub plates_total: u32,
    /// Culled upstream (depth ramp / self-plate first-person) — not GPU-bound.
    pub hidden: u32,
    /// Plate texture not in the render world's GpuImage cache yet.
    pub no_gpu_image: u32,
    /// GpuImage exists but its data hasn't uploaded yet.
    pub not_had_data: u32,
    /// Plates that got a bind group + uniform write this tick.
    pub bound: u32,
    /// Plates whose bind group was rebuilt this tick because the texture behind
    /// their handle changed (a re-raster landed). ~0 in steady state; a burst on
    /// zone-in as ncol colours arrive is expected; constant nonzero = key flap.
    pub rebound: u32,
    /// Render world GPU image cache size (texture-churn context).
    pub gpu_images_total: u32,
    /// Quads actually drawn into the operator view this tick.
    pub draws: u32,
    /// Pipeline was ready when the draw system ran this tick.
    pub pipeline_ready: bool,
    /// Selected semantic variant in the render world PipelineCache.
    pub pipeline_id: Option<usize>,
    /// Operator view color attachment format (None = the draw stage did not run).
    pub target_fmt: Option<TextureFormat>,
    /// Operator view sample count (>1 means MSAA on — shader-side gather test
    /// instead of the hardware depth attachment).
    pub samples: u32,
    /// An operator camera existed when extract ran this tick.
    pub operator_cam: bool,
    /// The draw stage reached the operator view this tick.
    pub reached_draw: bool,
    /// Times another pass flipped the operator view's main texture this
    /// tick, counted when that pass ran.
    pub main_flips: u32,
    /// The value of `main_flips` when the plate pass ran. Nonzero means a
    /// flipping pass ran first on the CPU this tick.
    pub main_flips_before_draw: u32,
    /// Farthest plate (first in blend order) clip position. ndc xy inside
    /// [-1, 1] with w > 0 = on screen and in front of the camera.
    pub far_ndc_x: f32,
    pub far_ndc_y: f32,
    pub far_w: f32,
    /// That plate's fade alpha (0 = fully faded out).
    pub far_alpha: f32,
    /// Billboard visibility breakdown mirrored from the main-world update
    /// system (NameplateBillboardDebug) — answers "why is `hidden` what it is".
    /// Billboard entities present in the main world this frame.
    pub bb_total: u32,
    /// Self-plate camera-mode cull.
    pub bb_hide_self: u32,
    /// Server-hidden cull (namevis VIS_HIDE_NAME / STATUS_TYPE::INVISIBLE).
    pub bb_hidden_status: u32,
    /// Behind-camera-plane / within 1 yalm gate.
    pub bb_hidden_depth: u32,
    /// Plates set Visible this frame (== plates that could be drawn).
    pub bb_visible: u32,
    /// Billboards despawned because their actor is gone.
    pub bb_despawned: u32,
}

impl Default for NameplateFrameSnap {
    fn default() -> Self {
        Self {
            plates_total: 0,
            hidden: 0,
            no_gpu_image: 0,
            not_had_data: 0,
            bound: 0,
            rebound: 0,
            gpu_images_total: 0,
            draws: 0,
            pipeline_ready: false,
            pipeline_id: None,
            target_fmt: None,
            samples: 0,
            operator_cam: false,
            reached_draw: false,
            main_flips: 0,
            main_flips_before_draw: 0,
            far_ndc_x: 0.0,
            far_ndc_y: 0.0,
            far_w: 0.0,
            far_alpha: 0.0,
            bb_total: 0,
            bb_hide_self: 0,
            bb_hidden_status: 0,
            bb_hidden_depth: 0,
            bb_visible: 0,
            bb_despawned: 0,
        }
    }
}

/// Ring of the last two completed ticks for the panel: `prev` is the previous
/// frame, `cur` fills during this tick and rotates on extract's start.
#[derive(Default)]
pub struct NameplatePassDebug {
    pub frame: u64,
    pub cur: NameplateFrameSnap,
    pub prev: NameplateFrameSnap,
    /// Completed ticks in which plates were drawn.
    pub drawn_ticks: u64,
    /// Of those, ticks in which a pass flipped the main texture.
    pub flip_ticks: u64,
    /// Of those, ticks in which the flip ran before the plate pass.
    pub flip_first_ticks: u64,
}

/// Called by a pass on the operator view when it flips the view's main
/// texture, so the debug record can tell which pass ran first.
pub fn note_main_texture_flip() {
    let mut dbg = NAMEPLATE_PASS_DEBUG
        .lock()
        .unwrap_or_else(|p| p.into_inner());
    dbg.cur.main_flips += 1;
}

/// All-zero snapshot (the pass has not produced a tick yet) — const so the
/// static below initializes in place (`Mutex::new` is const on this toolchain).
pub const NAMEPLATE_SNAP_ZERO: NameplateFrameSnap = NameplateFrameSnap {
    plates_total: 0,
    hidden: 0,
    no_gpu_image: 0,
    not_had_data: 0,
    bound: 0,
    rebound: 0,
    gpu_images_total: 0,
    draws: 0,
    pipeline_ready: false,
    pipeline_id: None,
    target_fmt: None,
    samples: 0,
    operator_cam: false,
    reached_draw: false,
    main_flips: 0,
    main_flips_before_draw: 0,
    far_ndc_x: 0.0,
    far_ndc_y: 0.0,
    far_w: 0.0,
    far_alpha: 0.0,
    bb_total: 0,
    bb_hide_self: 0,
    bb_hidden_status: 0,
    bb_hidden_depth: 0,
    bb_visible: 0,
    bb_despawned: 0,
};

/// Render-thread owned; read by the main-world HUD update — a Mutex, not
/// atomics, so the snapshot stays one readable struct. Not held across a
/// system boundary.
pub static NAMEPLATE_PASS_DEBUG: Mutex<NameplatePassDebug> = Mutex::new(NameplatePassDebug {
    frame: 0,
    cur: NAMEPLATE_SNAP_ZERO,
    prev: NAMEPLATE_SNAP_ZERO,
    drawn_ticks: 0,
    flip_ticks: 0,
    flip_first_ticks: 0,
});
