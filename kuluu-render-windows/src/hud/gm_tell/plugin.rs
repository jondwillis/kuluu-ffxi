use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;
use kuluu_render_core::snapshot::{EventLog, SceneState};
use kuluu_snapshot::ViewerEvent;

use super::model::{GmTellQueue, GmTellReply};
use super::view::{self, GmTellChoiceActivated};
use crate::hud::menu_cell_art::MenuCellArtPlugin;

/// Stages that the input owner orders against.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GmTellSystems {
    /// The queue takes the frame's prompts.
    Feed,
    /// The window shows the queue and the input mode's cursor.
    Present,
}

/// Queues and presents GM tell prompts. The host routes keys and sends each
/// [`GmTellReply`].
pub struct GmTellPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl GmTellPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for GmTellPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MenuCellArtPlugin>() {
            app.add_plugins(MenuCellArtPlugin);
        }
        app.init_resource::<GmTellQueue>()
            .add_message::<GmTellReply>()
            .add_message::<GmTellChoiceActivated>()
            .add_systems(self.spawn_schedule, view::spawn_gm_tell_window)
            .add_systems(
                Update,
                (
                    feed_gm_tell_queue.in_set(GmTellSystems::Feed),
                    (view::gm_tell_pointer_system, view::update_gm_tell_window)
                        .chain()
                        .in_set(GmTellSystems::Present)
                        .after(GmTellSystems::Feed),
                ),
            );
    }
}

/// Takes new prompts from the event log. A zone change drops the held ones.
fn feed_gm_tell_queue(
    events: Res<EventLog>,
    state: Res<SceneState>,
    mut queue: ResMut<GmTellQueue>,
    mut replies: MessageWriter<GmTellReply>,
    mut last_seen: Local<u64>,
    mut zone: Local<Option<u64>>,
) {
    let generation = state.snapshot.zone_generation;
    if zone
        .replace(generation)
        .is_some_and(|old| old != generation)
    {
        queue.clear();
    }
    let new_count =
        (events.pushed_total.saturating_sub(*last_seen)).min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    let skip = events.recent.len() - new_count;
    for event in events.recent.iter().skip(skip) {
        if let ViewerEvent::GmTellPrompt(prompt) = event {
            if let Some(reply) = queue.offer(prompt.clone()) {
                replies.write(reply);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::gm_tell::{GmTellRow, GmTellTitle, GmTellWindow};
    use crate::hud::menu_cell_art::MenuCellCursor;
    use kuluu_render_ui::input_mode::InputMode;
    use kuluu_snapshot::{GmTellOutcome, GmTellPrompt};

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<InputMode>()
            .init_resource::<GmTellQueue>()
            .add_message::<GmTellReply>()
            .add_systems(Startup, view::spawn_gm_tell_window)
            .add_systems(
                Update,
                (feed_gm_tell_queue, view::update_gm_tell_window).chain(),
            );
        app
    }

    fn push(app: &mut App, title: &str) {
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::GmTellPrompt(GmTellPrompt {
                sender: "Gm".into(),
                title: title.into(),
                choices: vec!["Yes".into(), "No".into()],
            }));
    }

    fn shown(app: &mut App) -> Option<(String, usize, usize)> {
        let world = app.world_mut();
        let mut windows = world.query_filtered::<&Node, With<GmTellWindow>>();
        if windows.single(world).unwrap().display == Display::None {
            return None;
        }
        let mut titles = world.query_filtered::<&Text, With<GmTellTitle>>();
        let title = titles.single(world).unwrap().to_string();
        let mut rows = world.query::<(&GmTellRow, &Node, &MenuCellCursor)>();
        let open: Vec<_> = rows
            .iter(world)
            .filter(|(_, node, _)| node.display == Display::Flex)
            .collect();
        let focused = open
            .iter()
            .find(|(_, _, cursor)| **cursor == MenuCellCursor::Side)
            .map(|(row, _, _)| row.choice)?;
        Some((title, open.len(), focused))
    }

    #[test]
    fn the_window_shows_the_front_prompt_in_gm_tell_mode_only() {
        let mut app = app();
        push(&mut app, "Survey");
        app.update();
        assert_eq!(shown(&mut app), None);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::GmTell(1);
        app.update();
        assert_eq!(shown(&mut app), Some(("Survey".into(), 2, 1)));
    }

    #[test]
    fn six_events_fill_four_slots_and_invalidate_two() {
        let mut app = app();
        for i in 1..=6 {
            push(&mut app, &format!("Q{i}"));
        }
        app.update();
        app.update();
        assert_eq!(app.world().resource::<GmTellQueue>().len(), 4);
        let replies: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<GmTellReply>>()
            .drain()
            .map(|reply| (reply.title, reply.outcome))
            .collect();
        assert_eq!(
            replies,
            [
                ("Q5".to_string(), GmTellOutcome::SlotsFull),
                ("Q6".to_string(), GmTellOutcome::SlotsFull)
            ]
        );
    }
}
