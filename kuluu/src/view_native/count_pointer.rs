//! The pointer on a count or gil control sends the key that does the same
//! (docs/charts/input-window-pointer.md#count-windows).

use bevy::picking::hover::Hovered;
use bevy::picking::PickingSystems;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use kuluu_render::hud::shop::ShopScreenState;
use kuluu_render::hud::stack_count::{CountButton, CountHold, HeldStep, StackCount};
use kuluu_render::hud::synthesis::SynthesisScreen;
use kuluu_render::hud::trade::TradeState;
use kuluu_render::hud::view_house::ViewHouseScreen;
use kuluu_render::{Action, Bindings, InputMode, MenuKind, MousePointer};

use super::gamepad_input::{emit_pad_key, PadKeyEvent};
use super::held_repeat::FrameClock;

/// The clock of a held button counts 1/60 s ticks. A step repeats on each frame of the 30 FPS
/// reference after the delay.
const TICKS_PER_SEC: f32 = 60.0;
const HOLD_DELAY_TICKS: f32 = 30.0;
const HOLD_STEP_TICKS: f32 = 2.0;

pub struct CountPointerPlugin;

impl Plugin for CountPointerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RetrieveHold>();
        app.add_message::<PadKeyEvent>().add_systems(
            PreUpdate,
            (count_button_system, hold_open_counts)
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

/// The held step of the Recycle Bin's amount selector, whose value is its menu cursor.
#[derive(Resource, Default)]
pub(super) struct RetrieveHold(pub HeldStep);

fn held_input(
    bindings: &Bindings,
    keys: Option<&ButtonInput<KeyCode>>,
    pads: &Query<&Gamepad>,
    left_button: bool,
) -> Option<CountHold> {
    let held = |action, button| {
        keys.is_some_and(|keys| bindings.pressed(action, keys))
            || pads.iter().any(|pad| pad.pressed(button))
    };
    if held(Action::NavUp, GamepadButton::DPadUp) {
        Some(CountHold::Up)
    } else if held(Action::NavDown, GamepadButton::DPadDown) {
        Some(CountHold::Down)
    } else {
        left_button.then_some(CountHold::Button)
    }
}

/// Counts the frame for the count of one window. The window is changed only when its value is.
fn hold_count<R: Resource<Mutability = bevy::ecs::component::Mutable>>(
    owner: Option<ResMut<R>>,
    count: impl FnOnce(&mut R) -> Option<&mut StackCount>,
    hold: Option<CountHold>,
    ticks: u32,
) {
    let Some(mut owner) = owner else {
        return;
    };
    if count(owner.bypass_change_detection()).is_some_and(|count| count.hold(hold, ticks)) {
        owner.set_changed();
    }
}

/// Grows the step of the open count under a held key or button. The steps come in as keys.
fn hold_open_counts(
    pointer: Res<MousePointer>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    pads: Query<&Gamepad>,
    bindings: Res<Bindings>,
    clock: FrameClock,
    mut carry: Local<f32>,
    trade: Option<ResMut<TradeState>>,
    shop: Option<ResMut<ShopScreenState>>,
    storage: Option<ResMut<ViewHouseScreen>>,
    synthesis: Option<ResMut<SynthesisScreen>>,
    mode: Option<ResMut<InputMode>>,
    mut retrieve: ResMut<RetrieveHold>,
) {
    let ticks = clock.ticks(&mut carry);
    let hold = held_input(&bindings, keys.as_deref(), &pads, pointer.left);
    hold_count(trade, |trade| trade.quantity.as_mut(), hold, ticks);
    hold_count(shop, |shop| shop.quantity.as_mut(), hold, ticks);
    hold_count(
        storage,
        |storage| storage.active.as_mut()?.quantity.as_mut(),
        hold,
        ticks,
    );
    hold_count(
        synthesis,
        |synthesis| synthesis.grid.as_mut()?.quantity.as_mut(),
        hold,
        ticks,
    );
    let Some(mut mode) = mode else {
        return;
    };
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    let Some(level) = stack.current_mut() else {
        return;
    };
    let MenuKind::ItemRetrieve { quantity, .. } = level.kind else {
        return;
    };
    let mut count = StackCount::new(quantity);
    count.value = (level.cursor as u32 + 1).min(count.max);
    count.held = retrieve.0;
    let changed = count.hold(hold, ticks);
    retrieve.0 = count.held;
    if changed {
        level.cursor = count.value as usize - 1;
        mode.set_changed();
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
    fn a_held_key_grows_the_step_of_the_open_count() {
        let mut app = App::new();
        app.init_resource::<MousePointer>()
            .init_resource::<Bindings>()
            .init_resource::<Time<Real>>()
            .init_resource::<RetrieveHold>()
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(ShopScreenState {
                quantity: Some(StackCount::new(99)),
                ..default()
            })
            .add_systems(Update, hold_open_counts);
        app.world_mut().resource_mut::<MousePointer>().left = true;
        let mut value = |ticks: u32| {
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(Duration::from_secs(1) * ticks / 60);
            app.world_mut().run_schedule(Update);
            let mut shop = app.world_mut().resource_mut::<ShopScreenState>();
            let count = shop.quantity.as_mut().unwrap();
            count.up();
            count.value
        };
        assert_eq!([value(2), value(58)], [2, 3]);
        // The clock passes 60 ticks: the 3 drops to 1 and the step is 10.
        assert_eq!(value(4), 11);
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
