//! Config > Global Auto-Disconnect (kuluu-next-vxne.28).
//!
//! [`IdleDisconnectPlugin`] reads the committed `auto_disconnect` field. It
//! counts idle time from the last [`IdleActivity`] on a monotonic clock. At 60
//! seconds before the limit it prints the warning line. At the limit it prints
//! the execute line, closes the session through the logout flow's final
//! requests, and shows the ending dialog over the live world. A
//! [`SessionEndHold`] keeps the disconnect watcher from tearing the scene down. The dialog ends the process on OK,
//! and only on OK: the reference process waits for it
//! (docs/config-autodisconnect-ending-dialog-implement-1462-w83-20261223.json).
//!
//! A K.O. turns the timer off until the next zone entry, which arms a full
//! period. An accepted raise does not arm it
//! (docs/observation-readings-reference-implement-084c-w468-20261225.json). A
//! change of the field after a raise was not observed; it arms the timer.
//!
//! Activity is a keyboard press or release (not a repeat), a left, right or
//! middle mouse button press, or a gamepad button or axis event. Cursor
//! motion, mouse wheel and received packets do not reset the timer. The rule
//! comes from static research and Unicorn emulation of polcore 1.18.00n
//! (kuluu-next-vxne.9.5); the pinned reference port stubs the slot.
//!
//! The line and dialog texts come from the install's string tables when the
//! install is a measured build, with the observed wording as the fallback.

use bevy::input::gamepad::GamepadEvent;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::{MouseButton, MouseButtonInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;
use ffxi_dat::xistring::{
    format_text, refusal_text, synthesis_result, XiStringTable, FORMAT_TEXT_CLIENTS,
    REFUSAL_TEXT_FILE_ID,
};
use kuluu_render::hud::chrome;
use kuluu_render::hud::config_page::ConfigFieldValuesExt;
use kuluu_render::hud::config_page::{ConfigFieldValues, ConfigKey};
use kuluu_render::hud::layout::{HudPlace, HudRegion};
use kuluu_render::SceneState;
use kuluu_snapshot::Stage as WireStage;

use super::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use super::command_surface::{CommandFeedback, MessageResource};
use super::input::CommandTx;
use super::logout_flow::{send_final_requests, SessionEndHold};
use super::{AppPhase, DatRootRes};

/// Seconds before the limit at which the warning line prints.
pub const WARNING_LEAD_SECS: f64 = 60.0;

/// The observed dialog wording, used when no measured install table is open.
const ENDING_FALLBACK: &str = "There was no input within set time, so the program\nautomatically disconnected itself from the game server.\nNow ending FINAL FANTASY XI and returning to PlayOnline.";

/// Accepted keyboard, mouse button or gamepad input. Writers send it in
/// [`IdleDisconnectSet::Accept`].
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdleActivity;

/// Orders the idle timer: input acceptance, then deadline evaluation.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdleDisconnectSet {
    Accept,
    Evaluate,
}

/// The minutes the field value selects: 10 to 60 in steps of 10, `None` for OFF.
pub fn idle_minutes(value: u16) -> Option<u32> {
    (value <= 5).then(|| (u32::from(value) + 1) * 10)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Counting,
    /// The execute line is out and the session is closing.
    Ending,
}

/// The zone visit and field value of the last K.O. frame. While it is held, the
/// timer is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KoHold {
    zone_generation: u64,
    value: u16,
}

/// The idle timer. Times are seconds of `Time<Real>`.
#[derive(Resource, Debug)]
pub struct IdleDisconnect {
    last_activity: f64,
    warned: bool,
    phase: Phase,
    /// OK was clicked on the ending dialog.
    acknowledged: bool,
    /// An event session is open. The count holds until it closes.
    in_event: bool,
    ko_hold: Option<KoHold>,
}

impl IdleDisconnect {
    fn new(now: f64) -> Self {
        Self {
            last_activity: now,
            warned: false,
            phase: Phase::Counting,
            acknowledged: false,
            in_event: false,
            ko_hold: None,
        }
    }

    /// Starts a fresh period. An open event session and a K.O. hold stay.
    fn restart(&mut self, now: f64) {
        let Self {
            in_event, ko_hold, ..
        } = *self;
        *self = Self::new(now);
        self.in_event = in_event;
        self.ko_hold = ko_hold;
    }

    /// Seconds until the limit, or `None` when the field is OFF.
    pub fn remaining(&self, now: f64, value: u16) -> Option<f64> {
        idle_minutes(value).map(|min| self.last_activity + f64::from(min) * 60.0 - now)
    }
}

#[derive(Component)]
struct EndingDialog;

/// Accepts keyboard press or release, a left/right/middle mouse button press,
/// or a gamepad button or axis event. Cursor motion and the wheel do not count.
fn accept_input(
    mut keys: MessageReader<KeyboardInput>,
    mut buttons: MessageReader<MouseButtonInput>,
    mut pads: MessageReader<GamepadEvent>,
    mut out: MessageWriter<IdleActivity>,
) {
    let key = keys.read().any(|k| !k.repeat);
    let button = buttons.read().any(|b| {
        b.state == ButtonState::Pressed
            && matches!(
                b.button,
                MouseButton::Left | MouseButton::Right | MouseButton::Middle
            )
    });
    let pad = pads
        .read()
        .any(|e| matches!(e, GamepadEvent::Button(_) | GamepadEvent::Axis(_)));
    if key || button || pad {
        out.write(IdleActivity);
    }
}

/// Tracks event sessions from the event log. The reference paused the idle
/// period while an event ran and restarted the full period when it ended
/// (kuluu-next-vxne.49), so both ends restart the count.
fn track_event(
    events: Option<Res<kuluu_render::EventLog>>,
    time: Res<Time<Real>>,
    mut seen: Local<u64>,
    mut idle: ResMut<IdleDisconnect>,
) {
    let Some(events) = events else {
        return;
    };
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    let start = (*seen).max(first);
    *seen = total;
    for global in start..total {
        match events.recent[(global - first) as usize] {
            kuluu_snapshot::ViewerEvent::CutsceneStarted { .. } => idle.in_event = true,
            kuluu_snapshot::ViewerEvent::CutsceneEnded => {
                idle.in_event = false;
                if idle.phase == Phase::Counting {
                    idle.restart(time.elapsed_secs_f64());
                }
            }
            _ => {}
        }
    }
}

fn evaluate(
    mut commands: Commands,
    mut activity: MessageReader<IdleActivity>,
    time: Res<Time<Real>>,
    values: Res<ConfigFieldValues>,
    scene: Option<Res<SceneState>>,
    mut idle: ResMut<IdleDisconnect>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    cmd_tx: Option<Res<CommandTx>>,
    dat: Option<Res<DatRootRes>>,
) {
    let now = time.elapsed_secs_f64();
    if idle.phase != Phase::Counting {
        return;
    }
    let in_zone = scene
        .as_ref()
        .is_none_or(|s| s.snapshot.stage == WireStage::InZone);
    let knocked_out = scene
        .as_ref()
        .is_some_and(|s| kuluu_render::hud::death_prompt::is_dead(s));
    let zone_generation = scene.as_ref().map_or(0, |s| s.snapshot.zone_generation);
    let value = values.get(ConfigKey::AUTO_DISCONNECT);
    // The generation also catches a zone change whose Zoning stage no frame saw.
    let new_zone = idle
        .ko_hold
        .is_some_and(|hold| hold.zone_generation != zone_generation);
    if !in_zone || new_zone {
        idle.ko_hold = None;
    }
    if knocked_out {
        idle.ko_hold = Some(KoHold {
            zone_generation,
            value,
        });
    }
    if activity.read().count() > 0 || !in_zone || new_zone || idle.in_event || knocked_out {
        idle.restart(now);
        return;
    }
    if idle.ko_hold.is_some_and(|hold| hold.value == value) {
        return;
    }
    idle.ko_hold = None;
    let Some(remaining) = idle.remaining(now, value) else {
        idle.warned = false;
        return;
    };
    if remaining <= 0.0 {
        tracing::info!(target: "idle_disconnect", "executing auto-disconnect");
        feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
            MessageResource::Results,
            synthesis_result::EXECUTING_AUTO_DISCONNECT as u16,
        )));
        send_final_requests(cmd_tx.as_deref());
        // The scene stays under the dialog until OK or the grace end.
        commands.insert_resource(SessionEndHold);
        let text = ending_text(dat.as_deref());
        spawn_dialog(&mut commands, text);
        idle.phase = Phase::Ending;
    } else if remaining <= WARNING_LEAD_SECS && !idle.warned {
        idle.warned = true;
        tracing::info!(target: "idle_disconnect", remaining, "auto-disconnect warning");
        feedback.write(CommandFeedbackEmitted(CommandFeedback::numbered_message(
            MessageResource::Formats,
            format_text::AUTO_DISCONNECT_WARNING as u16,
            WARNING_LEAD_SECS as u32,
        )));
    } else if remaining > WARNING_LEAD_SECS {
        idle.warned = false;
    }
}

fn ending_text(dat: Option<&DatRootRes>) -> String {
    dat.and_then(DatRootRes::get)
        .filter(|root| FORMAT_TEXT_CLIENTS.contains(&root.profile().name()))
        .and_then(|root| XiStringTable::open(root, REFUSAL_TEXT_FILE_ID))
        .and_then(|table| table.text(refusal_text::AUTO_DISCONNECT_ENDING))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| ENDING_FALLBACK.to_owned())
}

/// Draws the ending dialog over the live world with the in-game window chrome
/// (the centred dialog panel's fill, frame and text styles).
fn spawn_dialog(commands: &mut Commands, text: String) {
    let (_, fill, border) = chrome::menu_frame();
    commands
        .spawn((
            EndingDialog,
            GlobalZIndex(i32::MAX - 8),
            HudPlace::at(HudRegion::Centre),
            chrome::message_box_node(),
            fill,
            border,
        ))
        .with_children(|panel| {
            chrome::spawn_message_text(panel, text);
            chrome::spawn_ok_button(
                panel,
                |_: On<Activate>, mut idle: ResMut<IdleDisconnect>| {
                    idle.acknowledged = true;
                },
            );
        });
}

/// Ends the process on OK (Enter, Space, or a click).
fn end_session(
    idle: Res<IdleDisconnect>,
    keys: Res<ButtonInput<KeyCode>>,
    mut exit: MessageWriter<AppExit>,
) {
    if idle.phase != Phase::Ending {
        return;
    }
    let pressed = idle.acknowledged
        || keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space]);
    if pressed {
        exit.write_default();
    }
}

/// Starts a fresh count when a session starts and drops an unfinished one when it ends.
fn restart_on_enter(time: Res<Time<Real>>, mut idle: ResMut<IdleDisconnect>) {
    if idle.phase == Phase::Counting {
        idle.ko_hold = None;
        idle.restart(time.elapsed_secs_f64());
    }
}

fn clear_on_exit(time: Res<Time<Real>>, mut idle: ResMut<IdleDisconnect>) {
    // An ending dialog outlives the session it closed.
    if idle.phase == Phase::Counting {
        idle.ko_hold = None;
        idle.restart(time.elapsed_secs_f64());
    }
}

/// Owns the idle timer. Without it the field stays stored and nothing counts.
pub struct IdleDisconnectPlugin;

impl Plugin for IdleDisconnectPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<IdleActivity>()
            .insert_resource(IdleDisconnect::new(0.0))
            .configure_sets(
                Update,
                (IdleDisconnectSet::Accept, IdleDisconnectSet::Evaluate)
                    .chain()
                    .before(CommandFeedbackSet),
            )
            .add_systems(OnEnter(AppPhase::InGame), restart_on_enter)
            .add_systems(OnExit(AppPhase::InGame), clear_on_exit)
            .add_systems(
                Update,
                (
                    accept_input.in_set(IdleDisconnectSet::Accept),
                    track_event.in_set(IdleDisconnectSet::Accept),
                    evaluate
                        .in_set(IdleDisconnectSet::Evaluate)
                        .run_if(in_state(AppPhase::InGame)),
                    end_session.after(IdleDisconnectSet::Evaluate),
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::mouse::MouseWheel;
    use bevy::window::CursorMoved;
    use std::time::Duration;

    fn app(value: u16) -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .init_resource::<Time<Real>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<SceneState>()
            .init_resource::<kuluu_render::EventLog>()
            .add_message::<CommandFeedbackEmitted>()
            .add_message::<KeyboardInput>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<CursorMoved>()
            .add_message::<GamepadEvent>()
            .add_message::<AppExit>()
            .insert_resource(ConfigFieldValues::default())
            .add_plugins(IdleDisconnectPlugin);
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(ConfigKey::AUTO_DISCONNECT, value);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = WireStage::InZone;
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(Duration::ZERO);
        app.update();
        app
    }

    /// Advances the injected clock and runs one frame.
    fn step(app: &mut App, secs: u64) {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .update_with_duration(Duration::from_secs(secs));
        app.update();
    }

    fn lines(app: &mut App) -> Vec<(MessageResource, u16)> {
        let messages = app.world().resource::<Messages<CommandFeedbackEmitted>>();
        let mut cursor = messages.get_cursor();
        let out = cursor
            .read(messages)
            .filter_map(|e| match &e.0 {
                CommandFeedback::GameMessage {
                    resource, index, ..
                } => Some((*resource, *index)),
                _ => None,
            })
            .collect();
        app.world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .clear();
        out
    }

    #[test]
    fn minutes_follow_the_choice_and_off_is_none() {
        assert_eq!(idle_minutes(0), Some(10));
        assert_eq!(idle_minutes(5), Some(60));
        assert_eq!(idle_minutes(6), None);
    }

    #[test]
    fn the_warning_fires_once_at_sixty_seconds_remaining() {
        let mut app = app(0);
        step(&mut app, 539);
        assert!(lines(&mut app).is_empty());
        step(&mut app, 2);
        let out = lines(&mut app);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].1, format_text::AUTO_DISCONNECT_WARNING as u16);
        step(&mut app, 30);
        assert!(lines(&mut app).is_empty(), "the warning prints once");
    }

    /// Puts the own character in the party list with `hp_pct`.
    fn set_hp(app: &mut App, hp_pct: u8) {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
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
    }

    /// A K.O. of 640 s and an accepted raise.
    fn knocked_out_then_raised() -> App {
        let mut app = app(0);
        set_hp(&mut app, 0);
        step(&mut app, 640);
        assert!(lines(&mut app).is_empty(), "no warning while K.O.");
        set_hp(&mut app, 100);
        app
    }

    #[test]
    fn a_raise_does_not_arm_the_timer_again() {
        let mut app = knocked_out_then_raised();
        step(&mut app, 720);
        app.world_mut().write_message(IdleActivity);
        step(&mut app, 1);
        step(&mut app, 720);
        assert!(lines(&mut app).is_empty());
        let world = app.world_mut();
        assert_eq!(world.query::<&EndingDialog>().iter(world).count(), 0);
    }

    #[test]
    fn a_zone_entry_after_a_ko_arms_a_full_period() {
        let mut app = knocked_out_then_raised();
        step(&mut app, 100);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = WireStage::Zoning;
        step(&mut app, 10);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = WireStage::InZone;
        step(&mut app, 539);
        assert!(lines(&mut app).is_empty());
        step(&mut app, 2);
        assert_eq!(lines(&mut app).len(), 1);
    }

    #[test]
    fn a_new_zone_generation_arms_the_timer_without_a_seen_zoning_frame() {
        let mut app = knocked_out_then_raised();
        step(&mut app, 100);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        step(&mut app, 1);
        step(&mut app, 539);
        assert!(lines(&mut app).is_empty());
        step(&mut app, 2);
        assert_eq!(lines(&mut app).len(), 1);
    }

    #[test]
    fn a_config_change_after_a_raise_counts_from_the_raise() {
        let mut app = knocked_out_then_raised();
        step(&mut app, 100);
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(ConfigKey::AUTO_DISCONNECT, 1);
        step(&mut app, 1);
        step(&mut app, 1038);
        assert!(lines(&mut app).is_empty());
        step(&mut app, 2);
        assert_eq!(lines(&mut app).len(), 1);
    }

    #[test]
    fn the_deadline_prints_the_execute_line_and_opens_the_dialog() {
        let mut app = app(0);
        step(&mut app, 541);
        lines(&mut app);
        step(&mut app, 60);
        let out = lines(&mut app);
        assert_eq!(
            out,
            vec![(
                MessageResource::Results,
                synthesis_result::EXECUTING_AUTO_DISCONNECT as u16
            )]
        );
        let world = app.world_mut();
        assert_eq!(world.query::<&EndingDialog>().iter(world).count(), 1);
        assert_eq!(
            world
                .query_filtered::<(), (With<EndingDialog>, With<chrome::PanelChrome>)>()
                .iter(world)
                .count(),
            1,
            "the dialog takes the shared chrome"
        );
        assert_eq!(
            world
                .query_filtered::<&Node, With<EndingDialog>>()
                .single(world)
                .unwrap()
                .width,
            Val::Vw(chrome::MESSAGE_BOX_WIDTH_VW)
        );
        assert!(world.resource::<Messages<AppExit>>().is_empty());
        assert!(world.get_resource::<SessionEndHold>().is_some());
        // The disconnect arrives; the world stays and the phase stays InGame.
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = WireStage::Disconnected;
        step(&mut app, 1);
        assert_eq!(
            *app.world().resource::<State<AppPhase>>().get(),
            AppPhase::InGame
        );
        step(&mut app, 3600);
        assert!(
            app.world().resource::<Messages<AppExit>>().is_empty(),
            "the dialog waits for OK"
        );
    }

    #[test]
    fn ok_on_the_ending_dialog_ends_the_process() {
        let mut app = app(0);
        step(&mut app, 601);
        step(&mut app, 1);
        assert!(app.world().resource::<Messages<AppExit>>().is_empty());
        app.world_mut()
            .resource_mut::<IdleDisconnect>()
            .acknowledged = true;
        step(&mut app, 1);
        assert_eq!(app.world().resource::<Messages<AppExit>>().len(), 1);
    }

    #[test]
    fn activity_resets_the_deadline() {
        let mut app = app(0);
        step(&mut app, 500);
        app.world_mut().write_message(IdleActivity);
        step(&mut app, 1);
        step(&mut app, 100);
        assert!(lines(&mut app).is_empty());
        step(&mut app, 440);
        assert_eq!(
            lines(&mut app).len(),
            1,
            "the warning follows the new start"
        );
    }

    fn key_event(app: &mut App, state: ButtonState, repeat: bool) {
        app.world_mut().write_message(KeyboardInput {
            key_code: bevy::input::keyboard::KeyCode::KeyA,
            logical_key: bevy::input::keyboard::Key::Character("a".into()),
            state,
            text: None,
            repeat,
            window: Entity::PLACEHOLDER,
        });
    }

    fn mouse_button(app: &mut App, button: MouseButton, state: ButtonState) {
        app.world_mut().write_message(MouseButtonInput {
            button,
            state,
            window: Entity::PLACEHOLDER,
        });
    }

    fn cursor_moved(app: &mut App) {
        app.world_mut().write_message(CursorMoved {
            window: Entity::PLACEHOLDER,
            position: Vec2::new(10.0, 20.0),
            delta: None,
        });
    }

    fn mouse_wheel(app: &mut App) {
        app.world_mut().write_message(MouseWheel {
            unit: bevy::input::mouse::MouseScrollUnit::Line,
            x: 0.0,
            y: 1.0,
            window: Entity::PLACEHOLDER,
            phase: bevy::input::touch::TouchPhase::Moved,
        });
    }

    #[test]
    fn cursor_motion_and_wheel_do_not_reset_the_deadline() {
        let mut app = app(0);
        step(&mut app, 530);
        cursor_moved(&mut app);
        mouse_wheel(&mut app);
        step(&mut app, 1);
        step(&mut app, 10);
        assert_eq!(
            lines(&mut app).len(),
            1,
            "the warning stays on the original deadline"
        );
    }

    #[test]
    fn key_release_resets_the_deadline() {
        let mut app = app(0);
        step(&mut app, 530);
        key_event(&mut app, ButtonState::Released, false);
        step(&mut app, 1);
        step(&mut app, 100);
        assert!(lines(&mut app).is_empty());
        step(&mut app, 440);
        assert_eq!(lines(&mut app).len(), 1, "warning 540 s after the release");
    }

    #[test]
    fn key_repeat_does_not_reset_the_deadline() {
        let mut app = app(0);
        step(&mut app, 530);
        key_event(&mut app, ButtonState::Pressed, true);
        step(&mut app, 1);
        step(&mut app, 10);
        assert_eq!(lines(&mut app).len(), 1);
    }

    #[test]
    fn middle_click_resets_the_deadline() {
        let mut app = app(0);
        step(&mut app, 530);
        mouse_button(&mut app, MouseButton::Middle, ButtonState::Pressed);
        step(&mut app, 1);
        step(&mut app, 100);
        assert!(lines(&mut app).is_empty());
        step(&mut app, 440);
        assert_eq!(lines(&mut app).len(), 1, "warning 540 s after the click");
    }

    #[test]
    fn mouse_button_release_does_not_reset_the_deadline() {
        let mut app = app(0);
        step(&mut app, 530);
        mouse_button(&mut app, MouseButton::Left, ButtonState::Released);
        step(&mut app, 1);
        step(&mut app, 10);
        assert_eq!(lines(&mut app).len(), 1);
    }

    #[test]
    fn gamepad_button_resets_the_deadline() {
        let mut app = app(0);
        step(&mut app, 530);
        app.world_mut().write_message(GamepadEvent::Button(
            bevy::input::gamepad::GamepadButtonChangedEvent::new(
                Entity::PLACEHOLDER,
                bevy::input::gamepad::GamepadButton::South,
                ButtonState::Pressed,
                1.0,
            ),
        ));
        step(&mut app, 1);
        step(&mut app, 100);
        assert!(lines(&mut app).is_empty());
        step(&mut app, 440);
        assert_eq!(lines(&mut app).len(), 1);
    }

    fn push(app: &mut App, event: kuluu_snapshot::ViewerEvent) {
        let mut log = app.world_mut().resource_mut::<kuluu_render::EventLog>();
        log.recent.push_back(event);
        log.pushed_total += 1;
    }

    #[test]
    fn an_open_event_suppresses_the_warning_and_the_deadline() {
        let mut app = app(0);
        step(&mut app, 240);
        push(
            &mut app,
            kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 73 },
        );
        step(&mut app, 1);
        step(&mut app, 3600);
        assert!(lines(&mut app).is_empty());
        let world = app.world_mut();
        assert_eq!(world.query::<&EndingDialog>().iter(world).count(), 0);
    }

    #[test]
    fn the_full_period_restarts_when_the_event_ends() {
        let mut app = app(0);
        step(&mut app, 240);
        push(
            &mut app,
            kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 73 },
        );
        step(&mut app, 8);
        push(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        step(&mut app, 1);
        step(&mut app, 530);
        assert!(lines(&mut app).is_empty(), "no warning at the old time");
        step(&mut app, 12);
        assert_eq!(lines(&mut app).len(), 1, "warning 540 s after the end");
    }

    #[test]
    fn off_schedules_nothing() {
        let mut app = app(6);
        step(&mut app, 3600 * 3);
        assert!(lines(&mut app).is_empty());
        let world = app.world_mut();
        assert_eq!(world.query::<&EndingDialog>().iter(world).count(), 0);
    }

    #[test]
    fn leaving_the_zone_restarts_the_count() {
        let mut app = app(0);
        step(&mut app, 500);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = WireStage::Zoning;
        step(&mut app, 100);
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = WireStage::InZone;
        step(&mut app, 1);
        step(&mut app, 400);
        assert!(lines(&mut app).is_empty());
    }

    #[test]
    fn leaving_the_game_phase_clears_an_unfinished_count() {
        let mut app = app(0);
        step(&mut app, 500);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        step(&mut app, 1);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        step(&mut app, 1);
        step(&mut app, 100);
        assert!(lines(&mut app).is_empty());
    }
}
