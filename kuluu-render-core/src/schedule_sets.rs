//! System sets that several render layers order against.
//! A set lives here so a layer orders on it without naming the system or plugin that fills it.

use bevy::ecs::schedule::{InternedSystemSet, ScheduleConfigs};
use bevy::prelude::*;

/// Camera placement precedes projecting nameplates and target attachments to prevent first-person jitter.
/// World and weather sampling stay outside this chain so motion can publish before drawing.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActorPresentationSet {
    Camera,
    Attachments,
}

/// The stages from the server's retarget to the systems that follow the synced
/// entities, chained by [`configure_entity_scene_order`]. All are in `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntitySceneSet {
    /// Server retarget and stale-target clear.
    Targets,
    /// Entity sync and the per-entity state written with it.
    Entities,
    /// Look publication and look-change handling.
    Looks,
    /// Mount model requests.
    Mounts,
    /// Camera mode transitions.
    Camera,
    /// Aggro marks, nameplate data and zone line markers.
    Followers,
}

/// The one ordering of [`EntitySceneSet`]. Each plugin that fills a stage calls it.
/// `Looks` also precedes `Camera` directly, because `Mounts` is empty on wasm.
pub fn configure_entity_scene_order(app: &mut App) {
    app.configure_sets(
        Update,
        (
            EntitySceneSet::Targets,
            EntitySceneSet::Entities,
            EntitySceneSet::Looks,
            EntitySceneSet::Mounts,
            EntitySceneSet::Camera,
            EntitySceneSet::Followers,
        )
            .chain(),
    )
    .configure_sets(Update, EntitySceneSet::Looks.before(EntitySceneSet::Camera));
}

/// The camera stages in `Update`. `Intent` settles what the player asks of the camera and
/// precedes `Follow`, which places the chase and first-person views. `Solve` plays event routes
/// and resolves collision, and precedes `FinalView`, where a view that replaces the pose writes
/// it. No order joins `Follow` to `Solve`, or `Intent` to `Solve`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CameraSet {
    Intent,
    Follow,
    Solve,
    FinalView,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuNavigationSet {
    Context,
    Providers,
    Projection,
    Input,
    Pointer,
    Presentation,
}

/// Receipt publication precedes same-frame clock callbacks and gauge application.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PreparationLifecycleSet;

/// Render systems that precede either UI owner must order before this boundary and the stock UI pass.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ByteSpaceUiPassSet;

/// Pointer systems that other layers order against. `Collect` and `WheelZoom` run in
/// `PreUpdate`; `Camera` and `Hover` run in `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerSet {
    /// `collect_mouse_system`.
    Collect,
    /// `wheel_zoom_accumulate_system`.
    WheelZoom,
    /// `mouse_camera_system`.
    Camera,
    /// `update_hovered_entity_system`.
    Hover,
}

/// Cutscene handling stages. Event control settles mode, the latched fade, and the clock
/// before any presentation reads them.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum CutsceneSet {
    Control,
    Presentation,
}

/// Zone DAT load stages, chained by [`zone_load_sets`]. Sub-area activation writes the
/// collision request before the mesh tasks read it, and actor tasks start after the zone meshes.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ZoneLoadSet {
    /// Zone geometry auto-load and sub-area activation.
    Activate,
    /// Look-driven model dispatch.
    Looks,
    /// Zone collision and model mesh tasks.
    Meshes,
    /// Actor load tasks.
    Actors,
}

/// The one ordering of [`ZoneLoadSet`]. Production and the doorway tests configure it the same way.
pub fn zone_load_sets() -> ScheduleConfigs<InternedSystemSet> {
    (
        ZoneLoadSet::Activate,
        ZoneLoadSet::Looks,
        ZoneLoadSet::Meshes,
        ZoneLoadSet::Actors,
    )
        .chain()
        .into_configs()
}

/// Cutscene transparency and self-body fade on loaded actors, after the camera picks the fade.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActorBodyFadeSet;

/// The system that writes the Mog House Layout view's camera pose. Hosts order it after
/// every other writer of the operator camera's transform.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MogLayoutCameraSet;

/// Battle-log lines reach the chat panels in one frame: the release system is in `Source` and the
/// chat, speaker and unread systems that read the log are in `Sink`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChatFeedSet {
    Source,
    Sink,
}
