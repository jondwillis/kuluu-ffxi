//! The countdown window an event script opens.
//!
//! An untitled box at the upper left with the centred `M:SS` left
//! (docs/event-timer-observations-implement-3417-20261223.json).

use bevy::prelude::*;
use kuluu_render_core::snapshot::EventLog;
use kuluu_snapshot::ViewerEvent;

use super::layout::{HudPlace, HudRegion};
use super::style::{self, theme};

const UNITS_PER_SECOND: f64 = 60.0;

const PANE_WIDTH: style::Length = style::Length::points(128.0);
const PANE_HEIGHT: style::Length = style::Length::points(24.0);

/// Shows the countdown while an event keeps it open. The event's end and a
/// zone change close it.
pub struct EventTimerPlugin;

impl Plugin for EventTimerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EventTimer>().add_systems(
            Update,
            (read_events.run_if(resource_exists::<EventLog>), update_pane).chain(),
        );
    }
}

/// When the open countdown reaches zero, in [`Time::elapsed_secs_f64`].
#[derive(Resource, Debug, Default, PartialEq)]
pub struct EventTimer {
    ends: Option<f64>,
}

impl EventTimer {
    fn apply(&mut self, event: &ViewerEvent, now: f64) {
        match event {
            ViewerEvent::EventTimerSet { units } => {
                self.ends = units.map(|units| now + f64::from(units) / UNITS_PER_SECOND);
            }
            ViewerEvent::CutsceneEnded | ViewerEvent::ZoneChanged { .. } => self.ends = None,
            _ => {}
        }
    }

    fn label(&self, now: f64) -> Option<String> {
        let left = (self.ends? - now).max(0.0) as u64;
        Some(format!("{}:{:02}", left / 60, left % 60))
    }
}

#[derive(Component)]
struct EventTimerPane;

#[derive(Component)]
struct EventTimerText;

fn read_events(
    events: Res<EventLog>,
    time: Res<Time>,
    mut cursor: Local<u64>,
    mut timer: ResMut<EventTimer>,
) {
    let total = events.pushed_total;
    let first = total - events.recent.len() as u64;
    let unread = total - (*cursor).max(first);
    *cursor = total;
    let skip = events.recent.len() - unread as usize;
    for event in events.recent.iter().skip(skip) {
        timer
            .bypass_change_detection()
            .apply(event, time.elapsed_secs_f64());
    }
}

fn update_pane(
    mut commands: Commands,
    time: Res<Time>,
    timer: Res<EventTimer>,
    panes: Query<Entity, With<EventTimerPane>>,
    mut labels: Query<&mut Text, With<EventTimerText>>,
) {
    let Some(label) = timer.label(time.elapsed_secs_f64()) else {
        for pane in &panes {
            commands.entity(pane).despawn();
        }
        return;
    };
    if panes.is_empty() {
        spawn_pane(&mut commands, &label);
        return;
    }
    for mut text in &mut labels {
        if **text != label {
            (**text).clone_from(&label);
        }
    }
}

fn spawn_pane(commands: &mut Commands, label: &str) {
    let (mut node, background, border) = super::chrome::menu_frame();
    node.width = PANE_WIDTH.val();
    node.height = PANE_HEIGHT.val();
    node.align_items = AlignItems::Center;
    node.justify_content = JustifyContent::Center;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            EventTimerPane,
            HudPlace::at(HudRegion::LeftStack).order(-2),
            node,
            background,
            border,
            GlobalZIndex(style::WINDOW_Z + 1),
        ))
        .with_children(|pane| {
            style::spawn_outlined(
                pane,
                Node::default(),
                EventTimerText,
                label,
                style::text_size::BODY,
                theme::TEXT,
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query_filtered::<&Text, With<EventTimerText>>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect()
    }

    #[test]
    fn the_label_counts_whole_seconds_down_to_zero() {
        let mut timer = EventTimer::default();
        assert_eq!(timer.label(0.0), None);
        timer.apply(&ViewerEvent::EventTimerSet { units: Some(3600) }, 10.0);
        assert_eq!(timer.label(10.0).as_deref(), Some("1:00"));
        assert_eq!(timer.label(15.5).as_deref(), Some("0:54"));
        assert_eq!(timer.label(90.0).as_deref(), Some("0:00"));
        timer.apply(&ViewerEvent::EventTimerSet { units: None }, 11.0);
        assert_eq!(timer.label(11.0), None);
    }

    #[test]
    fn the_pane_stays_clear_of_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            laid.add_systems(Startup, |mut commands: Commands| {
                spawn_pane(&mut commands, "59:59");
            });
            settle(&mut laid);
            let pane = rects::<With<EventTimerPane>>(&mut laid)[0];
            assert_rows_clear(&mut laid, pane, &[], 0.0, &format!("{window} x{scale}"));
        }
    }

    #[test]
    fn the_window_follows_the_event() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .add_plugins(EventTimerPlugin);
        app.update();
        assert!(labels(&mut app).is_empty());
        let push = |app: &mut App, event| {
            app.world_mut().resource_mut::<EventLog>().push(event);
            app.update();
            app.update();
        };
        push(&mut app, ViewerEvent::EventTimerSet { units: Some(600) });
        assert_eq!(labels(&mut app), ["0:10"]);
        push(&mut app, ViewerEvent::CutsceneEnded);
        assert!(labels(&mut app).is_empty());
    }
}
