use super::*;
use kuluu_render::hud::commands_context::CommandsContext;

/// The chat and confirm keys in the world. Confirm talks to an NPC or a door
/// in reach and opens the quick Commands list on anything else.
#[allow(clippy::too_many_arguments)]
pub(super) fn handle_world_key(
    key: &Key,
    bindings: &Bindings,
    current_target: Option<u32>,
    target_changed: bool,
    engaged: bool,
    can_fish: bool,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &SceneState,
) -> Option<InputMode> {
    if bindings.matches_logical(Action::OpenChat, key) {
        return Some(InputMode::Chat(ChatBuffer::from_world()));
    }
    if !bindings.matches_logical(Action::ConfirmAction, key) {
        return None;
    }
    // The press that selected the target does not also act on it.
    if current_target.is_some() && target_changed {
        return None;
    }
    let context =
        CommandsContext::observe(&scene_state.snapshot, current_target, engaged, can_fish)?;
    let npc = context
        .target
        .and_then(|id| scene_state.snapshot.entities.iter().find(|e| e.id == id))
        .filter(|e| e.kind == kuluu_snapshot::EntityKind::Npc);
    if let Some(npc) = npc {
        if context.in_range {
            let _ = cmd_tx.try_send(AgentCommand::Action {
                target_id: npc.id,
                target_index: npc.act_index,
                kind: ActionKind::Talk,
            });
        }
        return None;
    }
    Some(InputMode::Menu(MenuStack::commands(context)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(entities: Vec<kuluu_snapshot::Entity>) -> SceneState {
        let mut scene = SceneState::default();
        scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
        scene.snapshot.self_char_id = Some(3);
        scene.snapshot.entities = entities;
        scene
    }

    fn entity(id: u32, kind: kuluu_snapshot::EntityKind, x: f32) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 48,
            kind,
            name: None,
            pos: kuluu_snapshot::Vec3 { x, y: 0.0, z: 0.0 },
            heading: 0,
            hp_pct: Some(100),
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
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            name_vis: None,
        }
    }

    fn confirm(
        scene: &SceneState,
        target: Option<u32>,
        target_changed: bool,
    ) -> (Option<InputMode>, Option<AgentCommand>) {
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let next = handle_world_key(
            &Key::Enter,
            &Bindings::default(),
            target,
            target_changed,
            false,
            false,
            &tx,
            scene,
        );
        (next, rx.try_recv().ok())
    }

    #[test]
    fn confirm_opens_commands_with_no_target_and_on_an_enemy() {
        use kuluu_snapshot::EntityKind;
        let scene = scene(vec![entity(7, EntityKind::Mob, 2.0)]);
        for target in [None, Some(7)] {
            let (next, sent) = confirm(&scene, target, false);
            let Some(InputMode::Menu(stack)) = next else {
                panic!("Commands opens");
            };
            assert_eq!(stack.commands.unwrap().target, target);
            assert!(sent.is_none());
        }
    }

    #[test]
    fn the_press_that_selected_the_target_does_not_open_commands() {
        use kuluu_snapshot::EntityKind;
        let scene = scene(vec![entity(7, EntityKind::Mob, 2.0)]);
        let (next, sent) = confirm(&scene, Some(7), true);
        assert!(next.is_none() && sent.is_none());
    }

    #[test]
    fn confirm_talks_to_an_npc_in_reach_and_opens_no_list() {
        use kuluu_snapshot::EntityKind;
        let scene = scene(vec![
            entity(8, EntityKind::Npc, 2.0),
            entity(9, EntityKind::Npc, 40.0),
        ]);
        let (next, sent) = confirm(&scene, Some(8), false);
        assert!(next.is_none());
        assert!(matches!(
            sent,
            Some(AgentCommand::Action {
                target_id: 8,
                target_index: 48,
                kind: ActionKind::Talk,
            })
        ));
        let (next, sent) = confirm(&scene, Some(9), false);
        assert!(next.is_none() && sent.is_none());
    }

    #[test]
    fn nothing_opens_before_the_player_is_in_a_zone() {
        let mut scene = scene(Vec::new());
        scene.snapshot.stage = kuluu_snapshot::Stage::Zoning;
        let (next, sent) = confirm(&scene, None, false);
        assert!(next.is_none() && sent.is_none());
    }
}
