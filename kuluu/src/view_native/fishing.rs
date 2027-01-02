//! Maps bound fishing actions to [`AgentCommand::FishingInput`] while a cast is active.
//! Claims physical and logical input before world targeting or menu dispatch.
//! Enter confirms the attempt; reel prompts begin without that confirmation.
//! A left or right click also confirms, in the bite wait only.

use bevy::picking::{events::PointerClick, pointer::PointerButton};
use bevy::prelude::*;
use kuluu_render::fishing_spot::{FishingEligibilitySet, FishingWaterLost};
use kuluu_render::{Action, Bindings, InputMode, MousePointer, SceneState};
use kuluu_session::state::{AgentCommand, FishingInput};

use super::gamepad_input::PadPressed;
use super::input::{handle_input_system, CommandTx, WorldInputClaim};
use super::text_input::{KeyEventStreams, WorldKeyClaims};
use super::AppPhase;

/// Owns manual fishing input. Omitting it leaves fishing keys to their
/// shared world actions; `FishingMachine` and its wire commands stay in the
/// session, and agent-driven fishing is unaffected.
pub struct FishingInputPlugin;

impl Plugin for FishingInputPlugin {
    fn build(&self, app: &mut App) {
        // The /fish command joins the dispatcher with its input owner.
        super::slash_commands::register_fishing_commands(app);
        app.init_resource::<WorldKeyClaims>()
            .init_resource::<MousePointer>()
            .add_message::<PointerClick>()
            .add_systems(
                Update,
                fishing_input_system
                    .before(handle_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

/// Gives the fish up when the water ahead is gone, with the input Esc sends. This is a
/// protocol rule, not manual input, so it does not belong to [`FishingInputPlugin`].
pub struct FishingGroundPlugin;

impl Plugin for FishingGroundPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<FishingWaterLost>().add_systems(
            Update,
            give_up_dry_fight
                .after(FishingEligibilitySet)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

fn give_up_dry_fight(mut lost: MessageReader<FishingWaterLost>, cmd_tx: Res<CommandTx>) {
    if lost.read().count() > 0 {
        let _ = cmd_tx.0.try_send(AgentCommand::FishingInput {
            input: FishingInput::Cancel,
        });
    }
}

/// [`kuluu_snapshot::SelfFishing::phase`] while no fish has bitten.
const BITE_WAIT_PHASE: u8 = 0;

/// Whether this frame holds a left or right click that no window took. A release that ends a
/// camera drag is not a click.
fn clicked_past_windows(
    clicks: &mut MessageReader<PointerClick>,
    mouse: &MousePointer,
    ui_nodes: &Query<(), With<ComputedNode>>,
) -> bool {
    let (mut clicked, mut on_window) = (false, false);
    for click in clicks.read() {
        let is_click = match click.button {
            PointerButton::Primary => !mouse.left_dragged && !mouse.left_released_after_drag,
            PointerButton::Secondary => mouse.right_clicked,
            PointerButton::Middle => false,
        };
        if is_click {
            clicked = true;
            on_window |= ui_nodes.contains(click.entity);
        }
    }
    clicked && !on_window
}

pub fn fishing_input_system(
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<Bindings>,
    pad: Res<PadPressed>,
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    cmd_tx: Res<CommandTx>,
    mut claim: ResMut<WorldInputClaim>,
    mut events: KeyEventStreams,
    mut logical_claims: ResMut<WorldKeyClaims>,
    mouse: Res<MousePointer>,
    mut clicks: MessageReader<PointerClick>,
    ui_nodes: Query<(), With<ComputedNode>>,
) {
    let clicked = clicked_past_windows(&mut clicks, &mouse, &ui_nodes);
    let pad_keys: Vec<_> = events.pad.read().map(|event| event.0.clone()).collect();
    let logical_keys = events.keyboard.read().chain(pad_keys.iter());
    let active = matches!(*mode, InputMode::World) && scene.snapshot.self_fishing.is_some();
    // Physical world input and logical menu input have separate consumers.
    // Claim repeats while fishing owns the key, so menu dispatch cannot reuse them.
    for event in logical_keys {
        if active
            && [
                Action::FishingHook,
                Action::FishingReelLeft,
                Action::FishingReelRight,
                Action::FishingCancel,
            ]
            .iter()
            .any(|action| {
                bindings
                    .get(*action)
                    .is_some_and(|bind| bind.key == event.key_code && bind.mods.matches(&keys))
            })
        {
            logical_claims.claim(&event.logical_key);
        }
    }
    if !active {
        return;
    }
    let just = |a: Action| bindings.just_pressed(a, &keys) || pad.just_pressed(a);
    // The reference gives up on a click in the bite wait and ignores one in the fight
    // (docs/fishing-rod-effect-pointer-paired-observations-survey-b64a-w82-20261227.json). The
    // session applies the same wait latch as for the key.
    let pointer_confirm = clicked
        && scene
            .snapshot
            .self_fishing
            .is_some_and(|fishing| fishing.phase == BITE_WAIT_PHASE);
    let input = if just(Action::FishingHook) || pointer_confirm {
        FishingInput::Confirm
    } else if just(Action::FishingReelLeft) {
        FishingInput::Left
    } else if just(Action::FishingReelRight) {
        FishingInput::Right
    } else if just(Action::FishingCancel) {
        FishingInput::Cancel
    } else {
        return;
    };
    let _ = cmd_tx.0.try_send(AgentCommand::FishingInput { input });
    claim.claim();
}

#[cfg(test)]
mod plugin_tests {
    use super::*;
    use crate::view_native::input::AutoRun;
    use crate::view_native::screenshot::ScreenshotRequest;
    use bevy::state::app::StatesPlugin;
    use kuluu_render::keybinds::Preset;
    use kuluu_render::{
        CameraMode, CameraTransition, ChaseCamera, CursorLockRequest, LockOn, Target,
    };
    use kuluu_snapshot::SelfFishing;
    use tokio::sync::mpsc::{channel, Receiver};

    const TARGET_ID: u32 = 0x0100_0042;

    fn app(with_plugin: bool) -> (App, Receiver<AgentCommand>) {
        app_with_preset(with_plugin, Preset::Standard)
    }

    fn app_with_preset(with_plugin: bool, preset: Preset) -> (App, Receiver<AgentCommand>) {
        let (tx, rx) = channel(16);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .add_message::<bevy::input::keyboard::KeyboardInput>()
            .add_message::<crate::view_native::gamepad_input::PadKeyEvent>()
            .init_state::<AppPhase>()
            .insert_resource(preset.bindings())
            .insert_resource(CommandTx(tx))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<PadPressed>()
            .init_resource::<WorldInputClaim>()
            .init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<InputMode>()
            .init_resource::<AutoRun>()
            .init_resource::<CameraMode>()
            .init_resource::<ChaseCamera>()
            .init_resource::<CursorLockRequest>()
            .init_resource::<LockOn>()
            .init_resource::<CameraTransition>()
            .init_resource::<kuluu_render::cutscene::CutsceneMode>()
            .init_resource::<kuluu_render::combat_stance::RestStance>()
            .init_resource::<kuluu_render::combat_stance::WalkMode>()
            .init_resource::<kuluu_render::hud_hide::HudHidden>()
            .add_message::<bevy::window::WindowCloseRequested>()
            .add_message::<ScreenshotRequest>()
            .add_systems(
                Update,
                handle_input_system.run_if(in_state(AppPhase::InGame)),
            )
            .add_plugins(crate::view_native::target_selection::TargetSelectionPlugin);
        if with_plugin {
            app.add_plugins(FishingInputPlugin);
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        app.world_mut().resource_mut::<Target>().id = Some(TARGET_ID);
        (app, rx)
    }

    fn start_cast(app: &mut App) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_fishing = Some(SelfFishing {
            phase: 1,
            fish_max: 0,
            fish_hp: 0,
            arrow: None,
            size: None,
            fight_flags: None,
        });
    }

    fn press(app: &mut App, key: KeyCode) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release_all();
        keys.clear();
        keys.press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
    }

    #[test]
    fn lost_water_gives_the_fish_up() {
        let (tx, mut rx) = channel(4);
        let mut app = App::new();
        app.insert_resource(CommandTx(tx))
            .add_message::<FishingWaterLost>()
            .add_systems(Update, give_up_dry_fight);
        app.update();
        assert!(fishing_inputs(&mut rx).is_empty());
        app.world_mut().write_message(FishingWaterLost);
        app.update();
        assert_eq!(fishing_inputs(&mut rx), [FishingInput::Cancel]);
    }

    fn fishing_inputs(rx: &mut Receiver<AgentCommand>) -> Vec<FishingInput> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|cmd| match cmd {
                AgentCommand::FishingInput { input } => Some(input),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn plugin_owns_fishing_keys_during_a_cast() {
        let (mut app, mut rx) = app(true);
        start_cast(&mut app);
        press(&mut app, KeyCode::Escape);
        press(&mut app, KeyCode::Enter);
        assert_eq!(
            fishing_inputs(&mut rx),
            [FishingInput::Cancel, FishingInput::Confirm]
        );
        // The claimed Escape did not also clear the target.
        assert_eq!(app.world().resource::<Target>().id, Some(TARGET_ID));
    }

    #[test]
    fn confirm_is_sent_once_while_held_and_precedes_cancel() {
        let (mut app, mut rx) = app(true);
        start_cast(&mut app);
        {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.press(KeyCode::Enter);
            keys.press(KeyCode::Escape);
        }
        app.update();
        assert_eq!(fishing_inputs(&mut rx), [FishingInput::Confirm]);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.update();
        assert!(fishing_inputs(&mut rx).is_empty());
        assert_eq!(app.world().resource::<Target>().id, Some(TARGET_ID));
    }

    #[test]
    fn cleared_snapshot_or_phase_exit_disables_confirm() {
        for leave_phase in [false, true] {
            let (mut app, mut rx) = app(true);
            start_cast(&mut app);
            if leave_phase {
                app.world_mut()
                    .resource_mut::<NextState<AppPhase>>()
                    .set(AppPhase::Launcher);
                app.update();
            } else {
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .self_fishing = None;
            }
            press(&mut app, KeyCode::Enter);
            assert!(fishing_inputs(&mut rx).is_empty());
        }
    }

    fn click(app: &mut App, button: PointerButton, entity: Entity) {
        use bevy::camera::NormalizedRenderTarget;
        use bevy::picking::{
            backend::HitData,
            events::Pointer,
            pointer::{Location, PointerId},
        };

        app.world_mut().resource_mut::<MousePointer>().right_clicked =
            button == PointerButton::Secondary;
        app.world_mut().write_message(PointerClick {
            entity,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: NormalizedRenderTarget::None {
                        width: 1280,
                        height: 720,
                    },
                    position: Vec2::ZERO,
                },
            ),
            button,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            duration: std::time::Duration::ZERO,
            count: 1,
        });
        app.update();
    }

    #[test]
    fn either_click_confirms_in_the_bite_wait_and_neither_in_the_fight() {
        for button in [PointerButton::Primary, PointerButton::Secondary] {
            for (phase, want) in [(BITE_WAIT_PHASE, vec![FishingInput::Confirm]), (1, vec![])] {
                let (mut app, mut rx) = app(true);
                start_cast(&mut app);
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .self_fishing
                    .as_mut()
                    .expect("cast")
                    .phase = phase;
                let water = app.world_mut().spawn_empty().id();
                click(&mut app, button, water);
                assert_eq!(fishing_inputs(&mut rx), want, "{button:?} phase {phase}");
            }
        }
    }

    #[test]
    fn a_click_on_a_window_or_after_a_drag_confirms_nothing() {
        let (mut app, mut rx) = app(true);
        start_cast(&mut app);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_fishing
            .as_mut()
            .expect("cast")
            .phase = BITE_WAIT_PHASE;
        let window = app.world_mut().spawn(ComputedNode::default()).id();
        click(&mut app, PointerButton::Primary, window);
        assert!(fishing_inputs(&mut rx).is_empty());

        let water = app.world_mut().spawn_empty().id();
        app.world_mut()
            .resource_mut::<MousePointer>()
            .left_released_after_drag = true;
        click(&mut app, PointerButton::Primary, water);
        assert!(fishing_inputs(&mut rx).is_empty());
    }

    #[test]
    fn menu_key_opens_nothing_while_the_rod_is_out() {
        use ffxi_proto::decode::animation::{FISHING_FISH, FISHING_START, FISHING_STOP};
        let (mut app, _rx) = app(true);
        let key = app
            .world()
            .resource::<Bindings>()
            .get(Action::OpenMenu)
            .expect("menu key")
            .key;
        for status in [FISHING_START, FISHING_FISH, FISHING_STOP, 0] {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .self_server_status = status;
            press(&mut app, key);
            let menu_open = matches!(app.world().resource::<InputMode>(), InputMode::Menu(_));
            assert_eq!(menu_open, status == 0, "status {status}");
        }
    }

    #[test]
    fn unclaimed_keys_keep_world_behavior_during_a_cast() {
        let (mut app, mut rx) = app(true);
        start_cast(&mut app);
        press(&mut app, KeyCode::Slash);
        assert!(fishing_inputs(&mut rx).is_empty());
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Chat(_)
        ));
    }

    #[test]
    fn no_cast_leaves_world_keys_alone() {
        let (mut app, mut rx) = app(true);
        press(&mut app, KeyCode::Escape);
        assert!(fishing_inputs(&mut rx).is_empty());
        assert_eq!(app.world().resource::<Target>().id, None);
    }

    #[test]
    fn omitting_the_plugin_sends_no_fishing_input() {
        let (mut app, mut rx) = app(false);
        start_cast(&mut app);
        press(&mut app, KeyCode::Escape);
        assert!(fishing_inputs(&mut rx).is_empty());
        assert_eq!(app.world().resource::<Target>().id, None);
    }

    #[test]
    fn injected_compact2_keypad_reels_once_and_releases() {
        use crate::view_native::key_drive::{key_drive_system, KeyDriveQueue, KeyMsg};
        use std::sync::{Arc, Mutex};

        let (mut app, mut rx) = app_with_preset(true, Preset::Compact2);
        app.add_plugins(bevy::input::InputPlugin);
        app.world_mut()
            .spawn((bevy::window::PrimaryWindow, Window::default()));
        let queue = Arc::new(Mutex::new(Vec::new()));
        app.insert_resource(KeyDriveQueue(queue.clone()))
            .add_systems(First, key_drive_system);
        start_cast(&mut app);
        for (name, expected, physical) in [
            ("numpad4", FishingInput::Left, KeyCode::Numpad4),
            ("numpad6", FishingInput::Right, KeyCode::Numpad6),
        ] {
            queue.lock().unwrap().push(KeyMsg::Press(name.into()));
            app.update();
            app.update();
            assert!(app
                .world()
                .resource::<ButtonInput<KeyCode>>()
                .pressed(physical));
            assert_eq!(fishing_inputs(&mut rx), [expected]);
            queue.lock().unwrap().push(KeyMsg::Release(name.into()));
            app.update();
            assert!(!app
                .world()
                .resource::<ButtonInput<KeyCode>>()
                .pressed(physical));
            assert!(fishing_inputs(&mut rx).is_empty());
        }
        assert_eq!(app.world().resource::<Target>().id, Some(TARGET_ID));
    }

    #[test]
    fn compact_presets_reel_on_keypad_and_leave_camera_arrows_unclaimed() {
        for preset in [Preset::Compact1, Preset::Compact2] {
            let (mut app, mut rx) = app_with_preset(true, preset);
            start_cast(&mut app);
            press(&mut app, KeyCode::Numpad4);
            press(&mut app, KeyCode::Numpad6);
            assert_eq!(
                fishing_inputs(&mut rx),
                [FishingInput::Left, FishingInput::Right],
                "{preset:?}"
            );
            for key in [KeyCode::ArrowLeft, KeyCode::ArrowRight] {
                press(&mut app, key);
                assert!(fishing_inputs(&mut rx).is_empty(), "{preset:?} {key:?}");
                assert!(matches!(
                    *app.world().resource::<InputMode>(),
                    InputMode::World
                ));
            }
        }
    }

    #[test]
    fn standard_keypad_reels_and_leaves_camera_arrows_unclaimed() {
        let (mut app, mut rx) = app_with_preset(true, Preset::Standard);
        start_cast(&mut app);
        press(&mut app, KeyCode::Numpad4);
        press(&mut app, KeyCode::Numpad6);
        assert_eq!(
            fishing_inputs(&mut rx),
            [FishingInput::Left, FishingInput::Right]
        );
        for key in [
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
        ] {
            press(&mut app, key);
            assert!(fishing_inputs(&mut rx).is_empty(), "{key:?}");
        }
        assert_eq!(app.world().resource::<Target>().id, Some(TARGET_ID));
    }

    #[test]
    fn custom_fishing_override_replaces_the_compact2_default() {
        let (mut app, mut rx) = app_with_preset(true, Preset::Compact2);
        app.world_mut().resource_mut::<Bindings>().insert(
            Action::FishingReelLeft,
            kuluu_render::KeyBind::new(KeyCode::KeyK),
        );
        start_cast(&mut app);
        press(&mut app, KeyCode::Numpad4);
        assert!(fishing_inputs(&mut rx).is_empty());
        press(&mut app, KeyCode::KeyK);
        assert_eq!(fishing_inputs(&mut rx), [FishingInput::Left]);
    }

    #[test]
    fn compact2_keypad_is_inactive_without_cast_or_plugin() {
        for with_plugin in [false, true] {
            let (mut app, mut rx) = app_with_preset(with_plugin, Preset::Compact2);
            if !with_plugin {
                start_cast(&mut app);
            }
            for key in [KeyCode::Numpad4, KeyCode::Numpad6] {
                press(&mut app, key);
            }
            assert!(fishing_inputs(&mut rx).is_empty());
        }
    }
}
