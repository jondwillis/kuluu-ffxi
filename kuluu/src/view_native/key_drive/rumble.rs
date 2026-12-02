use bevy::{input::gamepad::GamepadRumbleRequest, prelude::*};
use serde::Serialize;
use std::{collections::VecDeque, time::Instant};

const CAPACITY: usize = 256;

#[derive(Serialize)]
struct Sample {
    time_ms: f64,
    gamepad: u64,
    kind: &'static str,
    strong: f32,
    weak: f32,
    duration_ms: f64,
}

#[derive(Resource)]
pub(super) struct Trace {
    start: Instant,
    samples: VecDeque<Sample>,
}

impl Default for Trace {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            samples: VecDeque::new(),
        }
    }
}

impl Trace {
    pub(super) fn len(&self) -> usize {
        self.samples.len()
    }

    pub(super) fn clear(&mut self) {
        self.samples.clear();
    }

    pub(super) fn response(&self) -> serde_json::Value {
        serde_json::json!({"query":"rumble","status":"ok","events":self.samples})
    }

    fn record(&mut self, request: &GamepadRumbleRequest) {
        let (kind, strong, weak, duration_ms) = match request {
            GamepadRumbleRequest::Stop { .. } => ("stop", 0.0, 0.0, 0.0),
            GamepadRumbleRequest::Add {
                intensity,
                duration,
                ..
            } => (
                "add",
                intensity.strong_motor,
                intensity.weak_motor,
                duration.as_secs_f64() * 1000.0,
            ),
        };
        if self.samples.len() == CAPACITY {
            self.samples.pop_front();
        }
        self.samples.push_back(Sample {
            gamepad: request.gamepad().to_bits(),
            time_ms: self.start.elapsed().as_secs_f64() * 1000.0,
            kind,
            strong,
            weak,
            duration_ms,
        });
    }
}

pub(super) fn collect(
    mut trace: ResMut<Trace>,
    mut requests: MessageReader<GamepadRumbleRequest>,
    mut removed: RemovedComponents<Gamepad>,
) {
    if removed.read().count() != 0 {
        trace.clear();
    }
    for request in requests.read() {
        trace.record(request);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{KeyDrivePlugin, KeyMsg, StateQuery};
    use super::*;
    use bevy::input::gamepad::GamepadRumbleIntensity;
    use std::time::Duration;

    #[test]
    fn records_actual_messages_in_order_and_drops_disconnected_history() {
        let mut app = App::new();
        app.add_message::<GamepadRumbleRequest>()
            .init_resource::<Trace>()
            .add_systems(PostUpdate, collect);
        let gamepad = app.world_mut().spawn(Gamepad::default()).id();
        for _ in 0..CAPACITY {
            app.world_mut()
                .write_message(GamepadRumbleRequest::Stop { gamepad });
        }
        app.world_mut().write_message(GamepadRumbleRequest::Add {
            gamepad,
            intensity: GamepadRumbleIntensity {
                strong_motor: 0.7,
                weak_motor: 0.3,
            },
            duration: Duration::from_millis(75),
        });
        app.world_mut()
            .write_message(GamepadRumbleRequest::Stop { gamepad });
        app.update();
        let trace = app.world().resource::<Trace>();
        assert_eq!(trace.len(), CAPACITY);
        let add = &trace.samples[CAPACITY - 2];
        let stop = trace.samples.back().unwrap();
        assert_eq!(
            (add.kind, add.strong, add.weak, add.duration_ms),
            ("add", 0.7, 0.3, 75.0)
        );
        assert_eq!(stop.kind, "stop");
        assert!(stop.time_ms >= add.time_ms);
        app.world_mut().despawn(gamepad);
        app.update();
        assert_eq!(app.world().resource::<Trace>().len(), 0);
    }
    #[test]
    fn rumble_query_requires_a_strict_optional_clear_flag() {
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"rumble"}"#),
            Some(KeyMsg::Query(StateQuery::Rumble(false)))
        ));
        assert!(matches!(
            KeyMsg::from_json_line(r#"{"query":"rumble","clear":true}"#),
            Some(KeyMsg::Query(StateQuery::Rumble(true)))
        ));
        for invalid in [
            r#"{"query":"world_input","clear":false}"#,
            r#"{"query":"rumble","clear":1}"#,
            r#"{"query":"rumble","clear":null}"#,
            r#"{"query":"rumble","clear":false,"clear":true}"#,
            r#"{"query":"rumble","key":"Enter"}"#,
        ] {
            assert!(KeyMsg::from_json_line(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn key_drive_installs_the_motor_tap_only_for_a_configured_listener() {
        let mut disabled = App::new();
        disabled.add_plugins(KeyDrivePlugin::default());
        assert!(!disabled.world().contains_resource::<Trace>());
        let mut enabled = App::new();
        enabled.add_plugins(KeyDrivePlugin {
            listen_addr: Some("127.0.0.1:0".parse().unwrap()),
        });
        assert_eq!(enabled.world().resource::<Trace>().len(), 0);
    }
}
