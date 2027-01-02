//! The `world_input` readback: local target and mode, published scene pose, and the camera.

use crate::view_native::AppPhase;

pub(super) fn input_mode_name(mode: &kuluu_render::InputMode) -> &'static str {
    use kuluu_render::InputMode;
    match mode {
        InputMode::World => "world",
        InputMode::Chat(_) => "chat",
        InputMode::Menu(_) => "menu",
        InputMode::Trade => "trade",
        InputMode::Dialog(_) => "dialog",
        InputMode::GmTell(_) => "gm_tell",
        InputMode::PassiveCursor(_) => "passive_cursor",
        InputMode::SubTarget(_) => "sub_target",
        InputMode::DeliveryBox => "delivery_box",
        InputMode::Check => "check",
        InputMode::Bazaar => "bazaar",
        InputMode::Auction => "auction",
        InputMode::Shop => "shop",
    }
}

/// The reference's menu name for the log view the input mode shows, so goldens recorded against
/// the reference `menu` field can check Kuluu. Other modes report no name here.
pub(super) fn log_menu_name(mode: &kuluu_render::InputMode) -> Option<&'static str> {
    use kuluu_render::hud::log_view::LogViewMode;
    // Catalogue editors report the reference window name so a golden can compare menu level.
    if let kuluu_render::InputMode::Menu(stack) = mode {
        if stack
            .current()
            .is_some_and(|level| level.kind == kuluu_render::MenuKind::BlueSpells)
        {
            return Some("bluequip");
        }
    }
    match LogViewMode::of(mode) {
        LogViewMode::Normal => None,
        LogViewMode::Expanded => Some("logwindo"),
        LogViewMode::FullScreen => Some("fulllog"),
    }
}

/// The reference's menu name for its shared Yes/No prompt
/// (docs/help-desk-mentor-primer-observations-20261221.json `menu_names`). The Return to Home
/// Point box reports it too
/// (docs/raise-prompt-menu-name-paired-implement-084c-w21-20261224.json `steps`).
const YES_NO_MENU_NAME: &str = "comyn";

/// The reference's menu name for the KO windows. Kuluu shows them in world input with no menu
/// open, so a paired driver needs these names to wait for a window in both clients before it
/// answers. The reference reported `dead` at the K.O. window, `resynus` at the Raise box and
/// `comyn` at the Return to Home Point box
/// (docs/raise-prompt-menu-name-paired-implement-084c-w21-20261224.json `steps`), and `mp_dead`
/// at a monipulator's K.O. window (docs/monstrosity-paired-observations-20261202.json). No record
/// holds a name for the Tractor box.
fn death_prompt_menu_name(
    mode: &kuluu_render::InputMode,
    prompt: &kuluu_render::hud::death_prompt::DeathPromptSelection,
    knocked_out: bool,
    monipulator: bool,
) -> Option<&'static str> {
    use kuluu_snapshot::DeathMenuOffer;
    if !matches!(mode, kuluu_render::InputMode::World) {
        return None;
    }
    match prompt.offer() {
        Some(DeathMenuOffer::Raise) => Some("resynus"),
        Some(DeathMenuOffer::Tractor) => None,
        None if prompt.confirming() => Some(YES_NO_MENU_NAME),
        None => knocked_out.then_some(if monipulator { "mp_dead" } else { "dead" }),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum SessionPublicationStatus {
    PhaseUnavailable,
    Launcher,
    Connecting,
    SceneUnavailable,
    NotInZone,
    IdentityUnavailable,
    ZoneUnavailable,
    EntityUnavailable,
    InZone,
}

/// Classifies the last published state; it does not verify current transport liveness.
/// Snapshots can contain a default self pose when no matching entity exists.
fn session_publication(
    phase: Option<&AppPhase>,
    snapshot: Option<&kuluu_snapshot::SceneSnapshot>,
) -> serde_json::Value {
    use SessionPublicationStatus as Status;
    let status = match (phase, snapshot) {
        (None, _) => Status::PhaseUnavailable,
        (Some(AppPhase::Launcher), _) => Status::Launcher,
        (Some(AppPhase::Connecting), _) => Status::Connecting,
        (Some(AppPhase::InGame), None) => Status::SceneUnavailable,
        (Some(AppPhase::InGame), Some(s)) if s.stage != kuluu_snapshot::Stage::InZone => {
            Status::NotInZone
        }
        (Some(AppPhase::InGame), Some(s)) if s.self_char_id.is_none() => {
            Status::IdentityUnavailable
        }
        (Some(AppPhase::InGame), Some(s)) if s.zone_id.is_none() => Status::ZoneUnavailable,
        (Some(AppPhase::InGame), Some(s))
            if !s
                .entities
                .iter()
                .any(|entity| Some(entity.id) == s.self_char_id) =>
        {
            Status::EntityUnavailable
        }
        (Some(AppPhase::InGame), Some(_)) => Status::InZone,
    };
    let identified = snapshot.filter(|_| status == Status::InZone);
    serde_json::json!({
        "app_phase": phase.map(|phase| match phase {
            AppPhase::Launcher => "launcher",
            AppPhase::Connecting => "connecting",
            AppPhase::InGame => "in_game",
        }),
        "published_stage": snapshot.map(|snapshot| snapshot.stage),
        "status": status,
        "self_char_id": identified.and_then(|snapshot| snapshot.self_char_id),
        "zone_id": identified.and_then(|snapshot| snapshot.zone_id),
        "self_pose": identified.map(|snapshot| snapshot.self_pos),
    })
}

// Queue order does not wait for Update consumers of preceding input.
pub(super) fn world_input_response(
    scene: Option<&kuluu_render::SceneState>,
    target: Option<&kuluu_render::Target>,
    mode: Option<&kuluu_render::InputMode>,
    phase: Option<&crate::view_native::AppPhase>,
    camera: Option<CameraReading>,
) -> serde_json::Value {
    let snapshot = scene.map(|scene| &scene.snapshot);
    let selected = target
        .and_then(|target| target.id)
        .zip(snapshot)
        .and_then(|(id, snapshot)| snapshot.entities.iter().find(|entity| entity.id == id));
    let selected_status = match target {
        None => "target_unavailable",
        Some(target) if target.id.is_none() => "no_target",
        Some(_) if snapshot.is_none() => "scene_unavailable",
        Some(_) if selected.is_none() => "unresolved",
        Some(_) => "resolved",
    };
    serde_json::json!({
        "query": "world_input",
        "status": if scene.is_some() && target.is_some() && mode.is_some() { "ok" } else { "resources_unavailable" },
        "source": {
            "target": target.map(|_| "ecs_target"),
            "input_mode": mode.map(|_| "ecs_input_mode"),
            "scene": scene.map(|_| "published_scene_snapshot"),
        },
        "protocol_version": kuluu_snapshot::PROTOCOL_VERSION,
        "target": target.map(|target| serde_json::json!({"id": target.id})),
        "input_mode": mode.map(input_mode_name),
        "menu": mode.and_then(log_menu_name),
        "sub_target": mode.and_then(|mode| sub_target_json(mode, snapshot)),
        "selected_entity_status": selected_status,
        "selected_entity": selected.map(|entity| serde_json::json!({
            "id": entity.id, "act_index": entity.act_index, "name": entity.name,
        })),
        "self_char_id": snapshot.and_then(|snapshot| snapshot.self_char_id),
        "zone_id": snapshot.and_then(|snapshot| snapshot.zone_id),
        "zone_generation": snapshot.map(|snapshot| snapshot.zone_generation),
        "published_self_pose": snapshot.map(|snapshot| snapshot.self_pos),
        "drawn_self_pose": snapshot.map(|snapshot| snapshot.drawn_self_pos()),
        "session": session_publication(phase, snapshot),
        "player": player_json(snapshot),
        "camera": camera.map(camera_json),
    })
}

/// The `<st>` cursor's candidate id and name while a sub-target pick is open. Null otherwise.
fn sub_target_json(
    mode: &kuluu_render::InputMode,
    snapshot: Option<&kuluu_snapshot::SceneSnapshot>,
) -> Option<serde_json::Value> {
    let kuluu_render::InputMode::SubTarget(st) = mode else {
        return None;
    };
    let entity = st
        .candidate
        .zip(snapshot)
        .and_then(|(id, snapshot)| snapshot.entities.iter().find(|e| e.id == id));
    Some(serde_json::json!({
        "candidate": st.candidate,
        "candidate_name": entity.and_then(|e| e.name.clone()),
        "typed_spell": st.typed_spell,
        "party_row_member": st.party.as_ref().and_then(|cursor| cursor.member()),
    }))
}

/// The local player's status byte. `status` is the last genuine self 0x037 byte (0 idle, 33
/// resting) and is null until one arrives; `status_presentation` is the legacy value that also
/// folds in derived target and local mount updates. Read-only harness diagnostic.
pub(super) fn player_json(snapshot: Option<&kuluu_snapshot::SceneSnapshot>) -> serde_json::Value {
    serde_json::json!({
        "status": snapshot.and_then(|snapshot| snapshot.received_self_server_status),
        "status_presentation": snapshot.map(|snapshot| snapshot.self_server_status),
    })
}

/// The operator camera as the render sees it: the chase rig's yaw, pitch and distance, and the
/// view transform's rotation. Harness diagnostic only.
#[derive(Clone, Copy)]
pub(super) struct CameraReading {
    pub(super) chase_yaw: Option<f32>,
    pub(super) chase_pitch: Option<f32>,
    pub(super) chase_distance: Option<f32>,
    pub(super) rotation: bevy::math::Quat,
    pub(super) translation: bevy::math::Vec3,
}

pub(super) fn camera_json(camera: CameraReading) -> serde_json::Value {
    let (yaw, pitch, roll) = camera.rotation.to_euler(bevy::math::EulerRot::YXZ);
    serde_json::json!({
        "chase_yaw": camera.chase_yaw,
        "chase_pitch": camera.chase_pitch,
        "chase_distance": camera.chase_distance,
        "view_rotation_quat_xyzw": camera.rotation.to_array(),
        "view_rotation_matrix_cols": bevy::math::Mat3::from_quat(camera.rotation).to_cols_array(),
        "view_euler_yxz": [yaw, pitch, roll],
        "view_translation": camera.translation.to_array(),
    })
}

/// The per-actor near-camera fade factors: `self` is the local character's factor, and `actors`
/// lists every actor below full opacity. Harness diagnostic only.
pub(super) fn near_camera_fade_json(
    self_id: Option<u32>,
    fades: impl IntoIterator<Item = (u32, u16, f32)>,
) -> serde_json::Value {
    let mut own = None;
    let mut faded = Vec::new();
    for (id, index, fade) in fades {
        if Some(id) == self_id {
            own = Some(fade);
        }
        if fade < 1.0 {
            faded.push((index, id, fade));
        }
    }
    faded.sort_by_key(|&(index, id, _)| (index, id));
    serde_json::json!({
        "self": own,
        "actors": faded
            .into_iter()
            .map(|(index, id, fade)| serde_json::json!({"index": index, "id": id, "fade": fade}))
            .collect::<Vec<_>>(),
    })
}

/// The lock-on state the camera and movement read: `locked` is false when the resource is absent,
/// and `target_id` is the locked entity id. Harness diagnostic only.
pub(super) fn lock_on_json(lock_on: Option<&kuluu_render::lock_on::LockOn>) -> serde_json::Value {
    serde_json::json!({
        "locked": lock_on.map(|lock| lock.is_active()),
        "target_id": lock_on.and_then(|lock| lock.target_id),
    })
}

/// The focal length that gives `projection`'s vertical fov, or `None` for an orthographic or
/// absent projection.
fn drawn_focal(projection: Option<&bevy::prelude::Projection>) -> Option<f32> {
    match projection? {
        bevy::prelude::Projection::Perspective(p) => Some(
            kuluu_render::camera::ViewFov::focal_for_deg(p.fov.to_degrees()),
        ),
        _ => None,
    }
}

/// The `world_input` reply with the camera, pose override, lock-on, rumble count and launcher
/// screen merged in.
pub(super) fn full_reading(
    (scene, target, mode): (
        Option<&kuluu_render::SceneState>,
        Option<&kuluu_render::Target>,
        Option<&kuluu_render::InputMode>,
    ),
    phase: Option<&AppPhase>,
    view: Option<(
        &bevy::transform::components::Transform,
        Option<&kuluu_render::ChaseCamera>,
    )>,
    projection: Option<&bevy::prelude::Projection>,
    controls: &super::HostControlRequests,
) -> serde_json::Value {
    let camera = view.map(|(view, chase)| CameraReading {
        chase_yaw: chase.map(|c| c.yaw),
        chase_pitch: chase.map(|c| c.pitch),
        chase_distance: chase.map(|c| c.distance),
        rotation: view.rotation,
        translation: view.translation,
    });
    let mut reading = world_input_response(scene, target, mode, phase, camera);
    let knocked_out = scene.is_some_and(kuluu_render::hud::death_prompt::is_dead);
    let monipulator = scene.is_some_and(|scene| scene.snapshot.is_monipulator());
    let death = mode
        .zip(controls.death_prompt.as_deref())
        .and_then(|(mode, prompt)| death_prompt_menu_name(mode, prompt, knocked_out, monipulator));
    // The shared prompt draws over whatever level holds the question.
    let asking = controls
        .yes_no
        .as_deref()
        .is_some_and(|prompt| prompt.0.is_some());
    if let Some(name) = death.or(asking.then_some(YES_NO_MENU_NAME)) {
        reading["menu"] = name.into();
    }
    if let Some(camera) = reading["camera"].as_object_mut() {
        camera.insert(
            "pose_override".into(),
            super::camera_pose::pose_json(controls.pose.as_deref()),
        );
        // The drawn projection's focal in reference focal units, so a scene camera route's
        // focal shows here. The reference's proj[5] is this focal over 192
        // (docs/camera-route-attach-paired-retrial-implement-846d-r50-20261221.json).
        camera.insert("view_focal".into(), drawn_focal(projection).into());
        // The third-person zoom (350 default, 242..900), which the projection follows outside
        // a scene camera.
        camera.insert(
            "zoom_focal".into(),
            controls.view_fov.as_ref().map(|f| f.focal_length).into(),
        );
    }
    let self_id = scene.and_then(|scene| scene.snapshot.self_char_id);
    reading["near_camera_fade"] = near_camera_fade_json(
        self_id,
        controls
            .near_fades
            .iter()
            .map(|(entity, fade)| (entity.id, entity.act_index, fade.0)),
    );
    reading["lock_on"] = lock_on_json(controls.lock_on.as_deref());
    reading["rumble_count"] = controls.rumble.as_ref().map(|trace| trace.len()).into();
    reading["launcher"] = controls.launcher.reading();
    reading
}

#[cfg(test)]
mod tests {
    use super::{near_camera_fade_json, player_json};

    #[test]
    fn player_json_reports_received_resting_status_and_null_when_unknown() {
        let mut snapshot = kuluu_snapshot::SceneSnapshot::default();
        assert!(player_json(Some(&snapshot))["status"].is_null());
        snapshot.received_self_server_status = Some(33);
        snapshot.self_server_status = 33;
        let resting = player_json(Some(&snapshot));
        assert_eq!(resting["status"], 33);
        assert_eq!(resting["status_presentation"], 33);
        snapshot.received_self_server_status = Some(0);
        assert_eq!(player_json(Some(&snapshot))["status"], 0);
        assert!(player_json(None)["status"].is_null());
    }

    #[test]
    fn near_camera_fade_json_reports_self_and_faded_actors() {
        let json = near_camera_fade_json(Some(7), [(9, 3, 1.0), (7, 1, 0.5), (8, 2, 0.0)]);
        assert_eq!(json["self"], 0.5);
        let actors = json["actors"].as_array().unwrap();
        assert_eq!(actors.len(), 2);
        assert_eq!(actors[0]["index"], 1);
        assert_eq!(actors[1]["fade"], 0.0);
        assert!(near_camera_fade_json(None, [])["self"].is_null());
    }

    /// Each KO window has its name while it takes the world keys, and the shared Yes/No prompt
    /// has its own.
    #[test]
    fn the_query_names_the_ko_windows_and_the_yes_no_prompt() {
        use crate::view_native::key_drive::{KeyDrivePlugin, KeyDriveQueue, KeyMsg};
        use bevy::prelude::*;
        use kuluu_render::hud::death_prompt::DeathPromptSelection;
        use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
        use kuluu_render::{InputMode, SceneState, Target};
        use kuluu_snapshot::DeathMenuOffer::{Raise, Tractor};
        use std::sync::{Arc, Mutex};

        let menu = |prompt: DeathPromptSelection, mode: InputMode, hp_pct: u8, asking: bool| {
            let (reply, mut receiver) = tokio::sync::oneshot::channel();
            let queue = vec![KeyMsg::ReadWorldInput(reply)];
            let mut scene = SceneState::default();
            scene.snapshot.self_char_id = Some(1);
            scene.snapshot.party = vec![kuluu_snapshot::PartyMember {
                id: 1,
                act_index: 0,
                name: None,
                hp: 0,
                mp: 0,
                tp: 0,
                hp_pct,
                mp_pct: 0,
                zone_no: 0,
                main_job: 0,
                main_job_lv: 0,
                sub_job: 0,
                sub_job_lv: 0,
                is_party_leader: false,
                is_alliance_leader: false,
                party_no: 0,
                in_mog_house: false,
                is_level_sync: false,
            }];
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, KeyDrivePlugin::default()))
                .insert_resource(KeyDriveQueue(Arc::new(Mutex::new(queue))))
                .insert_resource(scene)
                .init_resource::<Target>()
                .insert_resource(mode)
                .insert_resource(prompt)
                .insert_resource(YesNoPrompt(asking.then(|| ("Sure?".into(), 1))));
            app.update();
            receiver.try_recv().unwrap()["menu"].clone()
        };
        let offered = |offer| {
            let mut prompt = DeathPromptSelection::default();
            prompt.sync(offer);
            prompt
        };
        let home_point = || {
            let mut prompt = offered(None);
            prompt.open_confirm();
            prompt
        };
        let world = InputMode::World;
        assert_eq!(
            menu(offered(Some(Raise)), world.clone(), 0, false),
            "resynus"
        );
        assert_eq!(menu(offered(None), world.clone(), 0, false), "dead");
        assert_eq!(menu(home_point(), world.clone(), 0, false), "comyn");
        assert!(menu(offered(Some(Tractor)), world.clone(), 0, false).is_null());
        assert!(menu(offered(None), world.clone(), 100, false).is_null());
        assert!(menu(offered(Some(Raise)), InputMode::Trade, 0, false).is_null());
        assert_eq!(menu(offered(None), world, 100, true), "comyn");
    }
}
