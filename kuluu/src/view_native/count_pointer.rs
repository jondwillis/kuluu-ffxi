//! The pointer on a count or gil control sends the key that does the same
//! (docs/charts/input-window-pointer.md#count-windows).

use bevy::picking::hover::Hovered;
use bevy::picking::PickingSystems;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use kuluu_render::hud::stack_count::CountButton;
use kuluu_render::{Action, Bindings, MousePointer};

use super::gamepad_input::{emit_pad_key, PadKeyEvent};

/// The clock of a held button counts 1/60 s ticks. A step repeats on each frame of the 30 FPS
/// reference after the delay.
const TICKS_PER_SEC: f32 = 60.0;
const HOLD_DELAY_TICKS: f32 = 30.0;
const HOLD_STEP_TICKS: f32 = 2.0;

pub struct CountPointerPlugin;

impl Plugin for CountPointerPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PadKeyEvent>().add_systems(
            PreUpdate,
            count_button_system
                .after(PickingSystems::Last)
                .after(kuluu_render::mouse::collect_mouse_system),
        );
    }
}

fn key_of(button: CountButton) -> Action {
    match button {
        CountButton::Number => Action::NavConfirm,
        CountButton::More => Action::NavUp,
        CountButton::Fewer => Action::NavDown,
        CountButton::Left => Action::NavLeft,
        CountButton::Right => Action::NavRight,
    }
}

/// A press held on one button, and its ticks up to the next step.
#[derive(Debug, Clone, Copy)]
struct Hold {
    button: Entity,
    ticks: f32,
}

/// A release answers on the button under it, wherever the press was. A press held on the plus or
/// minus arrow repeats.
fn count_button_system(
    pointer: Res<MousePointer>,
    time: Option<Res<Time<Real>>>,
    bindings: Res<Bindings>,
    windows: Query<Entity, With<PrimaryWindow>>,
    buttons: Query<(Entity, &CountButton, &Hovered)>,
    mut hold: Local<Option<Hold>>,
    mut was_down: Local<bool>,
    mut writer: MessageWriter<PadKeyEvent>,
) {
    let released = std::mem::replace(&mut *was_down, pointer.left) && !pointer.left;
    let last = hold.take();
    let Some((entity, button, _)) = buttons.iter().find(|(.., hovered)| hovered.0) else {
        return;
    };
    let Ok(window) = windows.single() else {
        return;
    };
    if released {
        emit_pad_key(&mut writer, window, &bindings, key_of(*button));
        return;
    }
    if !pointer.left {
        return;
    }
    let mut next = last.filter(|hold| hold.button == entity).map_or(
        Hold {
            button: entity,
            ticks: 0.0,
        },
        |hold| Hold {
            ticks: hold.ticks + time.map_or(0.0, |time| time.delta_secs() * TICKS_PER_SEC),
            ..hold
        },
    );
    if next.ticks > HOLD_DELAY_TICKS && matches!(button, CountButton::More | CountButton::Fewer) {
        emit_pad_key(&mut writer, window, &bindings, key_of(*button));
        next.ticks = HOLD_DELAY_TICKS - HOLD_STEP_TICKS;
    }
    *hold = Some(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn app(button: CountButton) -> App {
        let mut app = App::new();
        app.add_message::<PadKeyEvent>()
            .init_resource::<MousePointer>()
            .init_resource::<Bindings>()
            .init_resource::<Time<Real>>()
            .add_systems(Update, count_button_system);
        app.world_mut().spawn(PrimaryWindow);
        app.world_mut().spawn((button, Hovered(true)));
        app
    }

    fn step(app: &mut App, left: bool, ticks: u32) -> Vec<KeyCode> {
        app.world_mut().resource_mut::<MousePointer>().left = left;
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_secs(1) * ticks / 60);
        app.world_mut().run_schedule(Update);
        app.world_mut()
            .resource_mut::<Messages<PadKeyEvent>>()
            .drain()
            .map(|event| event.0.key_code)
            .collect()
    }

    #[test]
    fn a_press_sends_nothing_and_the_release_sends_the_key_of_the_button() {
        let mut keys = Vec::new();
        for button in [
            CountButton::Number,
            CountButton::More,
            CountButton::Fewer,
            CountButton::Left,
            CountButton::Right,
        ] {
            let mut app = app(button);
            assert!(step(&mut app, true, 1).is_empty());
            let sent = step(&mut app, false, 1);
            assert_eq!(sent.len(), 1);
            keys.push(sent[0]);
        }
        let first = keys[0];
        assert!(keys[1..].iter().all(|key| *key != first));
    }

    #[test]
    fn a_held_arrow_repeats_after_the_delay_and_the_number_does_not() {
        for (button, repeats) in [(CountButton::More, 1), (CountButton::Number, 0)] {
            let mut app = app(button);
            step(&mut app, true, 1);
            assert!(step(&mut app, true, 20).is_empty());
            assert_eq!(step(&mut app, true, 11).len(), repeats);
            assert!(step(&mut app, true, 1).is_empty());
            assert_eq!(step(&mut app, true, 2).len(), repeats);
        }
    }
}
