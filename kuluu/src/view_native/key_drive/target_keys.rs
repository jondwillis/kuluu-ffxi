//! Target function keys F7 and F9 to F12 through the key driver.

use super::tests::control_handler_app;
use super::*;

/// An app with an own party, two allied parties, a non-party player, an
/// own-party member and an NPC ahead of the camera.
fn target_keys_app() -> (App, Arc<Mutex<Vec<KeyMsg>>>) {
    use kuluu_render::keybinds::Preset;
    use kuluu_render::{OperatorCamera, SceneState};
    const SELF: u32 = 0xE111_0001;
    let member = |id, party_no, leader: bool| kuluu_snapshot::PartyMember {
        id,
        act_index: 0,
        name: None,
        hp: 0,
        mp: 0,
        tp: 0,
        hp_pct: 0,
        mp_pct: 0,
        zone_no: 0,
        main_job: 0,
        main_job_lv: 0,
        sub_job: 0,
        sub_job_lv: 0,
        is_party_leader: leader,
        is_alliance_leader: false,
        party_no,
        is_level_sync: false,
        in_mog_house: false,
    };
    let entity = |id: u32, kind: &str, x: f32| -> kuluu_snapshot::Entity {
        serde_json::from_value(serde_json::json!({
            "id": id, "act_index": 0, "kind": kind, "name": null,
            "pos": {"x": x, "y": 0.0, "z": 0.0}, "heading": 0,
            "speed": 0, "speed_base": 0, "hp_pct": 100, "bt_target_id": 0,
        }))
        .unwrap()
    };
    let queue = Arc::new(Mutex::new(Vec::new()));
    let mut app = control_handler_app(queue.clone(), Preset::Standard.bindings());
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_char_id = Some(SELF);
        scene.snapshot.party = vec![
            member(SELF, 0, true),
            member(SELF + 1, 0, false),
            member(SELF + 11, 1, true),
            member(SELF + 12, 1, false),
            member(SELF + 21, 2, true),
        ];
        scene.snapshot.entities = vec![
            entity(SELF + 2, "pc", 1.0),
            entity(SELF + 1, "pc", 3.0),
            entity(SELF + 100, "npc", 5.0),
        ];
    }
    let mut camera = Camera::default();
    camera.computed.clip_from_view = bevy::math::proj::perspective(1.0, 16.0 / 9.0, 0.1, 100.0);
    let transform =
        Transform::from_xyz(-5.0, 1.0, 0.0).looking_at(Vec3::new(10.0, 1.0, 0.0), Vec3::Y);
    app.world_mut().spawn((
        camera,
        transform,
        GlobalTransform::from(transform),
        OperatorCamera,
    ));
    (app, queue)
}

/// F7 and F9 to F12 pick the recorded reference targets: self, the nearest
/// own-party member ahead, the nearest NPC, and the leaders of the two
/// allied parties. A repeat press keeps the target; Escape clears it.
#[test]
fn function_keys_f7_to_f12_select_their_recorded_targets() {
    use kuluu_render::Target;
    const SELF: u32 = 0xE111_0001;
    let cases = [
        ("F7", Some(SELF)),
        ("F9", Some(SELF + 1)),
        ("F10", Some(SELF + 100)),
        ("F11", Some(SELF + 11)),
        ("F12", Some(SELF + 21)),
    ];
    let (mut app, queue) = target_keys_app();
    for (key, expected) in cases {
        let press = |queue: &Arc<Mutex<Vec<KeyMsg>>>, app: &mut App, msg| {
            queue.lock().unwrap().push(msg);
            app.update();
            app.update();
        };
        press(&queue, &mut app, KeyMsg::Press(key.to_owned()));
        assert_eq!(app.world().resource::<Target>().id, expected, "{key}");
        press(&queue, &mut app, KeyMsg::Release(key.to_owned()));
        press(&queue, &mut app, KeyMsg::Press(key.to_owned()));
        assert_eq!(
            app.world().resource::<Target>().id,
            expected,
            "{key} repeat"
        );
        press(&queue, &mut app, KeyMsg::Release(key.to_owned()));
    }
    queue
        .lock()
        .unwrap()
        .push(KeyMsg::Press("Escape".to_owned()));
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Target>().id, None);
}

/// The Standard preset's Hide Windows key toggles the HUD and restores it.
#[test]
fn standard_scroll_lock_toggles_hud_and_restores_it() {
    use kuluu_render::hud_hide::HudHidden;
    use kuluu_render::keybinds::Preset;
    let queue = Arc::new(Mutex::new(vec![KeyMsg::Press("ScrollLock".to_owned())]));
    let mut app = control_handler_app(queue.clone(), Preset::Standard.bindings());
    app.update();
    app.update();
    assert!(app.world().resource::<HudHidden>().manual);
    queue
        .lock()
        .unwrap()
        .push(KeyMsg::Release("ScrollLock".to_owned()));
    app.update();
    app.update();
    assert!(app.world().resource::<HudHidden>().manual);
    queue
        .lock()
        .unwrap()
        .push(KeyMsg::Press("scroll_lock".to_owned()));
    app.update();
    app.update();
    assert!(!app.world().resource::<HudHidden>().manual);
}

#[test]
fn resolve_scroll_lock_names() {
    for name in ["ScrollLock", "scroll_lock"] {
        assert_eq!(
            KeyMsg::resolve(name),
            Some((KeyCode::ScrollLock, Key::ScrollLock))
        );
    }
}
