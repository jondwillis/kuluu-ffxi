//! What the launcher publishes to the key-drive `world_input` query: the screen, the roster cursor
//! and the delete prompt. It reads nothing that holds a credential.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use super::char_list::{countdown_seconds, DeleteStage};
use super::lobby::RosterReads;
use super::LauncherState;

#[derive(SystemParam)]
pub struct LauncherReads<'w, 's> {
    state: Option<Res<'w, State<LauncherState>>>,
    roster: RosterReads<'w, 's>,
    delete: Option<Res<'w, DeleteStage>>,
    time: Option<Res<'w, Time<Real>>>,
}

impl LauncherReads<'_, '_> {
    /// Null outside the launcher screens. Inside them every key is present, so a golden can
    /// expect a null cursor or delete step.
    pub(crate) fn reading(&self) -> serde_json::Value {
        let Some(state) = self.state.as_deref() else {
            return serde_json::Value::Null;
        };
        let (step, countdown) = match self.delete.as_deref().copied() {
            None => (None, None),
            Some(DeleteStage::Ask) => (Some("ask"), None),
            Some(DeleteStage::Gate) => (Some("gate"), None),
            Some(DeleteStage::Countdown { ends_at }) => (
                Some("countdown"),
                self.time
                    .as_deref()
                    .map(|time| countdown_seconds(ends_at, time.elapsed_secs_f64())),
            ),
        };
        serde_json::json!({
            "state": state.get(),
            "roster": {"cursor": self.roster.cursor_slot()},
            "delete": {"step": step, "countdown": countdown},
        })
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::super::char_list::DeleteStage;
    use super::super::lobby::draw_roster_for_test;
    use super::super::LauncherState;

    /// The launcher screen, roster cursor and delete prompt publish only on the launcher, and
    /// nothing else of the launcher's does.
    #[test]
    fn the_query_publishes_the_launcher_screen_cursor_and_delete_step() {
        use crate::view_native::key_drive::{KeyDrivePlugin, KeyDriveQueue, KeyMsg};
        use crate::view_native::AppPhase;
        use bevy::state::app::StatesPlugin;
        use std::sync::{Arc, Mutex};

        let queue = Arc::new(Mutex::new(Vec::new()));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, KeyDrivePlugin::default()))
            .insert_resource(KeyDriveQueue(queue.clone()))
            .insert_state(AppPhase::Launcher)
            .add_sub_state::<LauncherState>();
        app.update();
        let read = |app: &mut App| {
            let (reply, mut receiver) = tokio::sync::oneshot::channel();
            queue.lock().unwrap().push(KeyMsg::ReadWorldInput(reply));
            app.update();
            receiver.try_recv().unwrap()["launcher"].clone()
        };
        assert_eq!(
            read(&mut app),
            serde_json::json!({
                "state": "login",
                "roster": {"cursor": null},
                "delete": {"step": null, "countdown": null},
            })
        );

        draw_roster_for_test(app.world_mut(), 3);
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::CharDeleteConfirm);
        app.insert_resource(DeleteStage::Gate);
        app.update();
        let gate = read(&mut app);
        assert_eq!(gate["state"], "char_delete_confirm");
        assert_eq!(gate["roster"]["cursor"], 3);
        assert_eq!(gate["delete"]["step"], "gate");

        let now = app.world().resource::<Time<Real>>().elapsed_secs_f64();
        app.insert_resource(DeleteStage::Countdown {
            ends_at: now + 600.0,
        });
        let running = read(&mut app);
        assert_eq!(running["delete"]["step"], "countdown");
        let seconds = running["delete"]["countdown"].as_u64().unwrap();
        assert!((590..=600).contains(&seconds), "{seconds}");

        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        assert!(read(&mut app).is_null());
    }
}
