//! Fishing mini-game input: while a cast is live, the bound fishing actions
//! become [`AgentCommand::FishingInput`] and claim the frame's world keys, so
//! Enter sets the hook instead of acquiring a target (retail consumes these
//! keys for the mini-game while the rod is out).

use bevy::prelude::*;
use kuluu_render::{Action, Bindings, InputMode, SceneState};
use kuluu_session::state::{AgentCommand, FishingInput};

use super::gamepad_input::PadPressed;
use super::input::{handle_input_system, CommandTx, WorldInputClaim};
use super::AppPhase;

/// Owns manual fishing input. Omitting it leaves fishing keys to their
/// shared world actions; `FishingMachine` and its wire commands stay in the
/// session, and agent-driven fishing is unaffected.
pub struct FishingInputPlugin;

impl Plugin for FishingInputPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            fishing_input_system
                .before(handle_input_system)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

pub fn fishing_input_system(
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<Bindings>,
    pad: Res<PadPressed>,
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    cmd_tx: Res<CommandTx>,
    mut claim: ResMut<WorldInputClaim>,
) {
    if !matches!(*mode, InputMode::World) || scene.snapshot.self_fishing.is_none() {
        return;
    }
    let just = |a: Action| bindings.just_pressed(a, &keys) || pad.just_pressed(a);
    let input = if just(Action::FishingHook) {
        FishingInput::Hook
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
    use crate::view_native::input::{AutoRun, TabCycleStack};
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
        let (tx, rx) = channel(16);
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_state::<AppPhase>()
            .insert_resource(Preset::Standard.bindings())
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
            .init_resource::<TabCycleStack>()
            .init_resource::<kuluu_render::combat_stance::RestStance>()
            .init_resource::<kuluu_render::combat_stance::WalkMode>()
            .init_resource::<kuluu_render::hud_hide::HudHidden>()
            .add_message::<bevy::window::WindowCloseRequested>()
            .add_message::<ScreenshotRequest>()
            .add_systems(
                Update,
                handle_input_system.run_if(in_state(AppPhase::InGame)),
            );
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
            [FishingInput::Cancel, FishingInput::Hook]
        );
        // The claimed Escape did not also clear the target.
        assert_eq!(app.world().resource::<Target>().id, Some(TARGET_ID));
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
}
