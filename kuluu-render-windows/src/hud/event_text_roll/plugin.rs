use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;
use kuluu_render_core::dat_root::SharedDatRoot;
use kuluu_render_core::snapshot::SceneState;

use super::model::{EventTextRollEnded, TextRollRun};
use super::view::{draw_text_roll, spawn_text_roll};

/// Draws the event's text roll, moves it by frame time and reports its end.
/// Without it nothing is drawn, and the event's wait ends on the session's deadline.
pub struct EventTextRollPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl EventTextRollPlugin {
    /// `schedule` spawns the roll; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for EventTextRollPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<EventTextRollEnded>()
            .init_resource::<TextRollRun>()
            .add_systems(self.spawn_schedule, spawn_text_roll)
            .add_systems(Update, (advance_text_roll, draw_text_roll).chain());
    }
}

fn advance_text_roll(
    time: Res<Time>,
    state: Res<SceneState>,
    root: Option<Res<SharedDatRoot>>,
    mut run: ResMut<TextRollRun>,
    mut ended: MessageWriter<EventTextRollEnded>,
) {
    let snapshot = &state.snapshot;
    let finished = run.advance(snapshot.event_text_roll, time.delta_secs(), |text_id| {
        let name = snapshot.char_name.as_deref().unwrap_or_default();
        root.as_deref()
            .and_then(SharedDatRoot::get)
            .and_then(|root| ffxi_dat::text_roll::load(root, text_id, name))
            .unwrap_or_default()
    });
    if finished {
        ended.write(EventTextRollEnded);
    }
}
