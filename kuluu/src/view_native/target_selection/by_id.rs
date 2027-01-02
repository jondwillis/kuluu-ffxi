//! Selection by server id or zone index, for the agent socket and the key-drive port.
//!
//! Both routes end here, so the target keeps its one writer
//! ([`super::input::apply_target_request_system`]). A request follows the rules of a
//! click selection: it is refused while anything but the world has input, during an
//! event that holds the player, while an engage or a lock-on pins the target, and for
//! an actor the cursor does not take. The player's own id is allowed, as F1 allows it.

use bevy::prelude::*;
use kuluu_render::cutscene::CutsceneMode;
use kuluu_render::{InputMode, LockOn, SceneState, Target};
use kuluu_session::debug_control::{SelectedTarget, TargetSelectOutcome, TargetSelector};
use kuluu_snapshot::ReactorGoal;
use tokio::sync::oneshot;

use crate::view_native::DebugControlHandle;

use super::model::TargetRequest;

/// The key-drive selections that wait for the next selection step.
#[derive(Resource, Default)]
pub(crate) struct SelectByIdQueue(Vec<(TargetSelector, oneshot::Sender<serde_json::Value>)>);

impl SelectByIdQueue {
    pub(crate) fn push(
        &mut self,
        selector: TargetSelector,
        reply: oneshot::Sender<serde_json::Value>,
    ) {
        self.0.push((selector, reply));
    }
}

/// The client state a selection must respect.
struct SelectGate<'a> {
    state: &'a SceneState,
    mode: &'a InputMode,
    lock_on: &'a LockOn,
    cutscene: &'a CutsceneMode,
}

impl SelectGate<'_> {
    /// The actor `selector` names, when the player could take it over `current` now.
    fn resolve(&self, selector: TargetSelector, current: Option<u32>) -> TargetSelectOutcome {
        let snapshot = &self.state.snapshot;
        let entity = snapshot
            .entities
            .iter()
            .find(|entity| match selector {
                TargetSelector::Id(id) => entity.id == id,
                TargetSelector::Index(index) => entity.act_index == index,
            })
            .ok_or_else(|| match selector {
                TargetSelector::Id(id) => format!("unknown actor id {id}"),
                TargetSelector::Index(index) => format!("unknown actor index {index}"),
            })?;
        let selected = SelectedTarget {
            id: entity.id,
            act_index: entity.act_index,
        };
        if self.cutscene.holds_player() {
            return Err("an event holds the player".into());
        }
        match self.mode {
            InputMode::World => {}
            InputMode::SubTarget(_) => return Err("a sub-target cursor is open".into()),
            _ => return Err("a menu or a text window has input".into()),
        }
        if current == Some(entity.id) {
            return Ok(selected);
        }
        if snapshot.self_char_id != Some(entity.id)
            && (!entity.is_targetable() || self.state.cursor_ignores.passes_over(entity, snapshot))
        {
            return Err(format!("the cursor does not take actor {}", entity.id));
        }
        let engaged = matches!(snapshot.current_goal, Some(ReactorGoal::Engaged { .. }));
        let has_target = kuluu_render::has_main_target(snapshot, current);
        if kuluu_render::suppresses_retarget(engaged, has_target, self.lock_on) {
            return Err("an engage or a lock-on pins the target".into());
        }
        Ok(selected)
    }
}

/// Turns queued selections into [`TargetRequest::Select`] and answers each one.
pub(crate) fn select_by_id_system(
    handle: Option<Res<DebugControlHandle>>,
    mut queue: ResMut<SelectByIdQueue>,
    state: Res<SceneState>,
    mode: Res<InputMode>,
    target: Res<Target>,
    lock_on: Res<LockOn>,
    cutscene: Res<CutsceneMode>,
    mut requests: MessageWriter<TargetRequest>,
) {
    let gate = SelectGate {
        state: &state,
        mode: &mode,
        lock_on: &lock_on,
        cutscene: &cutscene,
    };
    let mut current = target.id;
    let mut select = |selector: TargetSelector| {
        let outcome = gate.resolve(selector, current);
        // Always write the pick: a Clear or Cycle from a key this frame is still
        // queued, and an unchanged id applies as a no-op.
        if let Ok(selected) = &outcome {
            requests.write(TargetRequest::Select(selected.id));
            current = Some(selected.id);
        }
        outcome
    };
    for (selector, reply) in queue.0.drain(..) {
        // The listener gave up on this line, so it must not select later.
        if reply.is_closed() {
            continue;
        }
        let response = match select(selector) {
            Ok(selected) => serde_json::json!({
                "query": "target",
                "status": "ok",
                "id": selected.id,
                "act_index": selected.act_index,
            }),
            Err(error) => serde_json::json!({ "ack": false, "error": error }),
        };
        let _ = reply.send(response);
    }
    let Some(handle) = handle else {
        return;
    };
    let request = match handle.0.lock() {
        Ok(mut ctrl) => ctrl.take_target_request(),
        Err(_) => return,
    };
    let Some((seq, selector)) = request else {
        return;
    };
    let outcome = select(selector);
    if let Ok(mut ctrl) = handle.0.lock() {
        ctrl.post_target_reply(seq, outcome);
    };
}

#[cfg(test)]
mod tests {
    use kuluu_render::input_mode::SubTargetState;
    use kuluu_snapshot::{Entity, EntityKind};

    use super::*;

    const SELF_ID: u32 = 21_001;
    const PC: u32 = 21_002;
    const NPC: u32 = 0x0100_1001;
    const MOB: u32 = 0x0100_1002;
    const PET: u32 = 0x0100_1703;
    const GONE: u32 = 0x0100_1999;

    fn actor(id: u32, act_index: u16, kind: &str) -> Entity {
        serde_json::from_value(serde_json::json!({
            "id": id, "act_index": act_index, "kind": kind, "name": null,
            "pos": {"x": 0.0, "y": 0.0, "z": 0.0}, "heading": 0,
            "speed": 0, "speed_base": 0, "hp_pct": 100, "bt_target_id": 0,
        }))
        .unwrap()
    }

    /// An app with the selection step, its single writer and one actor of each kind.
    fn app() -> App {
        let mut app = App::new();
        let mut state = SceneState::default();
        state.snapshot.self_char_id = Some(SELF_ID);
        state.snapshot.entities = vec![
            actor(SELF_ID, 1025, "pc"),
            actor(PC, 1026, "pc"),
            actor(NPC, 1, "npc"),
            actor(MOB, 2, "mob"),
            actor(PET, 1795, "pet"),
        ];
        assert_eq!(state.snapshot.entities[4].kind, EntityKind::Pet);
        app.insert_resource(state)
            .init_resource::<InputMode>()
            .init_resource::<Target>()
            .init_resource::<LockOn>()
            .init_resource::<CutsceneMode>()
            .init_resource::<SelectByIdQueue>()
            .init_resource::<super::super::actor_order::ActorOrder>()
            .add_message::<TargetRequest>()
            .add_systems(
                Update,
                (
                    select_by_id_system,
                    super::super::input::apply_target_request_system,
                )
                    .chain(),
            );
        app
    }

    fn select(app: &mut App, selector: TargetSelector) -> serde_json::Value {
        let (reply, mut receiver) = oneshot::channel();
        app.world_mut()
            .resource_mut::<SelectByIdQueue>()
            .push(selector, reply);
        app.update();
        receiver.try_recv().expect("one answer in the same frame")
    }

    fn target(app: &App) -> Option<u32> {
        app.world().resource::<Target>().id
    }

    #[test]
    fn every_actor_kind_is_selected_by_id_and_by_index() {
        let mut app = app();
        for (id, index) in [(PC, 1026), (NPC, 1), (MOB, 2), (PET, 1795), (SELF_ID, 1025)] {
            app.world_mut().resource_mut::<Target>().id = None;
            let reply = select(&mut app, TargetSelector::Id(id));
            assert_eq!(
                (reply["id"].as_u64(), target(&app)),
                (Some(id.into()), Some(id))
            );
            app.world_mut().resource_mut::<Target>().id = None;
            select(&mut app, TargetSelector::Index(index));
            assert_eq!(target(&app), Some(id));
        }
    }

    #[test]
    fn an_unknown_actor_keeps_the_target() {
        let mut app = app();
        select(&mut app, TargetSelector::Id(NPC));
        for selector in [TargetSelector::Id(GONE), TargetSelector::Index(999)] {
            let reply = select(&mut app, selector);
            assert_eq!(reply["ack"], false, "{reply}");
            assert_eq!(target(&app), Some(NPC));
        }
    }

    #[test]
    fn a_pinned_target_an_open_cursor_and_an_event_refuse() {
        let mut app = app();
        select(&mut app, TargetSelector::Id(MOB));

        app.world_mut().resource_mut::<LockOn>().target_id = Some(MOB);
        assert_eq!(select(&mut app, TargetSelector::Id(PC))["ack"], false);
        assert_eq!(select(&mut app, TargetSelector::Id(MOB))["status"], "ok");
        app.world_mut().resource_mut::<LockOn>().target_id = None;

        *app.world_mut().resource_mut::<InputMode>() = InputMode::SubTarget(SubTargetState::open(
            kuluu_render::input_mode::SubTargetAction::PickSub,
            0,
            InputMode::World,
        ));
        assert_eq!(select(&mut app, TargetSelector::Id(PC))["ack"], false);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;

        app.insert_resource(CutsceneMode {
            active: true,
            ..Default::default()
        });
        assert_eq!(select(&mut app, TargetSelector::Id(PC))["ack"], false);
        assert_eq!(target(&app), Some(MOB));
    }

    #[test]
    fn an_untargetable_actor_is_refused() {
        let mut app = app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities[1]
            .char_flags
            .untargetable = true;
        assert_eq!(select(&mut app, TargetSelector::Id(PC))["ack"], false);
        assert_eq!(target(&app), None);
    }

    #[test]
    fn a_key_drive_target_line_names_one_selector() {
        use crate::view_native::key_drive::KeyMsg;
        for (line, selector) in [
            (r#"{"target":{"id":21002}}"#, TargetSelector::Id(PC)),
            (r#"{"target":{"index":1026}}"#, TargetSelector::Index(1026)),
        ] {
            assert!(matches!(
                KeyMsg::from_json_line(line),
                Some(KeyMsg::SelectTarget(read, None)) if read == selector
            ));
        }
        for line in [
            r#"{"target":{}}"#,
            r#"{"target":{"id":1,"index":2}}"#,
            r#"{"target":{"id":1},"key":"Enter"}"#,
        ] {
            assert!(KeyMsg::from_json_line(line).is_none(), "{line}");
        }
    }

    #[test]
    fn the_socket_request_takes_the_same_step() {
        let mut app = app();
        let ctrl = kuluu_session::debug_control::DebugControl::new_shared();
        app.insert_resource(DebugControlHandle(ctrl.clone()));
        let seq = ctrl.lock().unwrap().request_target(TargetSelector::Id(PC));
        app.update();
        let outcome = ctrl.lock().unwrap().take_target_reply(seq);
        assert_eq!(
            outcome,
            Some(Ok(SelectedTarget {
                id: PC,
                act_index: 1026,
            }))
        );
        assert_eq!(target(&app), Some(PC));
    }
}
