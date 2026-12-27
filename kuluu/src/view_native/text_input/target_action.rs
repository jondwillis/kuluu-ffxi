use super::*;
use kuluu_render::hud::commands_context::CommandsContext;

/// Why target-action admission refused a direct action before submission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActionRefusal {
    /// The target lies beyond the action's 3D reach, or it is a door or a
    /// lever outside the drawn view. The reference prints
    /// "Target out of range." for both and opens nothing.
    OutOfRange,
    /// The player is mounted. The reference prints
    /// "You cannot use that command while mounted." and opens nothing.
    Mounted,
}

/// What a world key did besides choosing the next input mode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct WorldKeyEffects {
    /// A sent talk names its NPC, so the caller can release the target. The
    /// Mog House door is left out: the reference keeps it targeted while its
    /// menu is open and releases it when the exit closes the HUD
    /// (docs/mog-house-door-swing-kuluu-check-implement-084c-w39-20261224.json,
    /// `further_differences`). Not observed: the target after the menu is
    /// cancelled.
    pub talked_to: Option<u32>,
    /// The admission refusal to print through the shared chat contract.
    pub refusal: Option<ActionRefusal>,
    /// The confirm asks for the target window's cue: a sent talk, or one the
    /// range or mount check refused. The reference played the same cue on a
    /// talk refused for range
    /// (docs/mog-house-door-leaf-and-refused-talk-observations-implement-084c-w29-20261224.json,
    /// `case_b_refused_talk`). Unverified lead: the cue on a mount refusal
    /// rests on static reading only; no reference run has shown it.
    /// The Mog House door opens its list without a cue, as the reference did
    /// (docs/mog-house-entry-audio-paired-implement-084c-w17-20261223.json,
    /// leg `return-to-town`).
    pub confirm_cue: bool,
}

/// The chat and confirm keys in the world. Confirm talks to an NPC or a door
/// in reach, whatever kind the door arrives as, and opens the quick Commands
/// list on anything else. `view` is the last drawn frame; without one a door
/// counts as drawn.
#[allow(clippy::too_many_arguments)]
pub(super) fn handle_world_key(
    key: &Key,
    key_code: KeyCode,
    held: Option<&ButtonInput<KeyCode>>,
    bindings: &Bindings,
    current_target: Option<u32>,
    target_changed: bool,
    engaged: bool,
    can_fish: bool,
    view: Option<&DrawnView>,
    cmd_tx: &Sender<AgentCommand>,
    scene_state: &SceneState,
    effects: &mut WorldKeyEffects,
) -> Option<InputMode> {
    if bindings.matches_logical(Action::OpenChat, key) {
        return Some(InputMode::Chat(ChatBuffer::from_world()));
    }
    // The physical binding, as target acquisition reads it: an unbound keypad
    // Enter must not open Commands through its logical Enter.
    if !bindings.matches_press(Action::ConfirmAction, key_code, held) {
        return None;
    }
    // The press that selected the target does not also act on it.
    if current_target.is_some() && target_changed {
        return None;
    }
    let context =
        CommandsContext::observe(&scene_state.snapshot, current_target, engaged, can_fish)?
            .seen_from(&scene_state.snapshot, view);
    let npc = context
        .target
        .and_then(|id| scene_state.snapshot.entities.iter().find(|e| e.id == id))
        .filter(|e| e.kind == kuluu_snapshot::EntityKind::Npc || e.is_door());
    if let Some(npc) = npc {
        let refusal = if !context.in_range {
            Some(ActionRefusal::OutOfRange)
        } else if context.mounted {
            Some(ActionRefusal::Mounted)
        } else {
            None
        };
        let local_menu = npc.id == kuluu_snapshot::MH_DOOR_NPC_ID;
        if let Some(refusal) = refusal {
            effects.refusal = Some(refusal);
            effects.confirm_cue = !local_menu;
        } else {
            let sent = cmd_tx.try_send(AgentCommand::Action {
                target_id: npc.id,
                target_index: npc.act_index,
                kind: ActionKind::Talk,
            });
            if sent.is_ok() {
                effects.talked_to = (!local_menu).then_some(npc.id);
                effects.confirm_cue = !local_menu;
            }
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
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    fn confirm(
        scene: &SceneState,
        target: Option<u32>,
        target_changed: bool,
    ) -> (Option<InputMode>, Option<AgentCommand>) {
        press(
            scene,
            target,
            target_changed,
            KeyCode::Enter,
            &Bindings::default(),
            None,
        )
    }

    fn press(
        scene: &SceneState,
        target: Option<u32>,
        target_changed: bool,
        key_code: KeyCode,
        bindings: &Bindings,
        held: Option<&ButtonInput<KeyCode>>,
    ) -> (Option<InputMode>, Option<AgentCommand>) {
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let next = handle_world_key(
            &Key::Enter,
            key_code,
            held,
            bindings,
            target,
            target_changed,
            false,
            false,
            None,
            &tx,
            scene,
            &mut WorldKeyEffects::default(),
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
    fn a_sent_talk_names_its_npc_and_an_npc_out_of_reach_is_reported() {
        use kuluu_snapshot::EntityKind;
        let scene = scene(vec![
            entity(8, EntityKind::Npc, 2.0),
            entity(9, EntityKind::Npc, 40.0),
            entity(kuluu_snapshot::MH_DOOR_NPC_ID, EntityKind::Npc, 2.0),
        ]);
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        for (target, talked_to, refusal) in [
            (8, Some(8), None),
            (9, None, Some(ActionRefusal::OutOfRange)),
            (kuluu_snapshot::MH_DOOR_NPC_ID, None, None),
        ] {
            let mut effects = WorldKeyEffects::default();
            handle_world_key(
                &Key::Enter,
                KeyCode::Enter,
                None,
                &Bindings::default(),
                Some(target),
                false,
                false,
                false,
                None,
                &tx,
                &scene,
                &mut effects,
            );
            let confirm_cue = target != kuluu_snapshot::MH_DOOR_NPC_ID;
            assert_eq!(
                effects,
                WorldKeyEffects {
                    talked_to,
                    refusal,
                    confirm_cue
                }
            );
        }
    }

    /// A mounted player talks to no NPC or door, sends no action, and leaves
    /// the event state untouched. The reference printed
    /// "You cannot use that command while mounted." for Toh Zonikki.
    #[test]
    fn a_mounted_player_is_refused_before_talk_submission() {
        use kuluu_snapshot::EntityKind;
        let mut scene = scene(vec![
            entity(8, EntityKind::Npc, 2.0),
            entity(9, EntityKind::Npc, 40.0),
        ]);
        scene.snapshot.self_mount = Some(kuluu_snapshot::Mount::Chocobo {
            colour: kuluu_snapshot::ChocoboColour::Yellow,
        });
        let dialog_before = scene.snapshot.dialog.clone();
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        for (target, refusal) in [
            (8, Some(ActionRefusal::Mounted)),
            (9, Some(ActionRefusal::OutOfRange)),
        ] {
            let mut effects = WorldKeyEffects::default();
            handle_world_key(
                &Key::Enter,
                KeyCode::Enter,
                None,
                &Bindings::default(),
                Some(target),
                false,
                false,
                false,
                None,
                &tx,
                &scene,
                &mut effects,
            );
            assert_eq!(
                effects,
                WorldKeyEffects {
                    talked_to: None,
                    refusal,
                    confirm_cue: true,
                }
            );
            assert!(rx.try_recv().is_err(), "no talk is sent on refusal");
        }
        assert_eq!(scene.snapshot.dialog, dialog_before);
    }

    #[test]
    fn confirm_on_a_door_of_any_kind_talks_directly_or_reports_range() {
        use kuluu_snapshot::EntityKind;
        let door = |id, x| {
            let mut e = entity(id, EntityKind::Other, x);
            e.look = Some(kuluu_snapshot::EntityLook::Door {
                size: 0,
                door_id: None,
            });
            e
        };
        let scene = scene(vec![door(8, 2.0), door(9, 5.8), door(10, 6.2)]);
        for id in [8, 9] {
            let (next, sent) = confirm(&scene, Some(id), false);
            assert!(next.is_none());
            assert!(matches!(
                sent,
                Some(AgentCommand::Action {
                    target_id,
                    kind: ActionKind::Talk,
                    ..
                }) if target_id == id
            ));
        }
        let (next, sent) = confirm(&scene, Some(10), false);
        assert!(next.is_none() && sent.is_none());
    }

    #[test]
    fn a_near_door_behind_the_camera_is_reported_out_of_range() {
        use bevy::camera::CameraProjection;
        let mut door = entity(8, kuluu_snapshot::EntityKind::Npc, 5.0);
        door.look = Some(kuluu_snapshot::EntityLook::Door {
            size: 0,
            door_id: None,
        });
        let scene = scene(vec![door]);
        let clip = PerspectiveProjection::default().get_clip_from_view();
        for (looking, talked_to, refusal) in [
            (Vec3::X, Some(8), None),
            (Vec3::NEG_X, None, Some(ActionRefusal::OutOfRange)),
        ] {
            let eye = GlobalTransform::from(Transform::IDENTITY.looking_to(looking, Vec3::Y));
            let (tx, mut rx) = tokio::sync::mpsc::channel(1);
            let mut effects = WorldKeyEffects::default();
            handle_world_key(
                &Key::Enter,
                KeyCode::Enter,
                None,
                &Bindings::default(),
                Some(8),
                false,
                false,
                false,
                DrawnView::new(&eye, clip).as_ref(),
                &tx,
                &scene,
                &mut effects,
            );
            assert_eq!(
                effects,
                WorldKeyEffects {
                    talked_to,
                    refusal,
                    confirm_cue: true,
                }
            );
            assert_eq!(rx.try_recv().is_ok(), talked_to.is_some());
        }
    }

    #[test]
    fn nothing_opens_before_the_player_is_in_a_zone() {
        let mut scene = scene(Vec::new());
        scene.snapshot.stage = kuluu_snapshot::Stage::Zoning;
        let (next, sent) = confirm(&scene, None, false);
        assert!(next.is_none() && sent.is_none());
    }

    /// Compact 2 binds world confirmation to main Enter only. Keypad Enter
    /// shares the logical Enter key but is not bound, so it opens nothing,
    /// as target acquisition already reads it (kuluu-next-n2df.4).
    #[test]
    fn an_unbound_keypad_enter_does_not_open_commands() {
        let scene = scene(Vec::new());
        let compact2 = kuluu_render::keybinds::presets::compact2();
        let (main, _) = press(&scene, None, false, KeyCode::Enter, &compact2, None);
        assert!(main.is_some(), "the bound main Enter opens Commands");
        let (keypad, _) = press(&scene, None, false, KeyCode::NumpadEnter, &compact2, None);
        assert!(keypad.is_none(), "the unbound keypad Enter opens nothing");

        let standard = kuluu_render::keybinds::presets::standard();
        for key_code in [KeyCode::Enter, KeyCode::NumpadEnter] {
            let (next, _) = press(&scene, None, false, key_code, &standard, None);
            assert!(next.is_some(), "Standard binds {key_code:?}");
        }
    }

    /// A rebinding with a modifier opens Commands only with that modifier
    /// held, the rule target acquisition applies.
    #[test]
    fn a_modified_confirm_binding_needs_its_modifier() {
        let scene = scene(Vec::new());
        let mut bindings = Bindings::empty();
        bindings.insert(
            Action::ConfirmAction,
            kuluu_render::keybinds::KeyBind {
                key: KeyCode::KeyE,
                mods: kuluu_render::keybinds::Modifiers::SHIFT,
            },
        );
        let mut held = ButtonInput::<KeyCode>::default();
        let (bare, _) = press(&scene, None, false, KeyCode::KeyE, &bindings, Some(&held));
        assert!(bare.is_none());
        held.press(KeyCode::ShiftLeft);
        let (shifted, _) = press(&scene, None, false, KeyCode::KeyE, &bindings, Some(&held));
        assert!(shifted.is_some());
    }
}
