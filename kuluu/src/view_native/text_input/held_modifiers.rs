//! The held keys and pad triggers that change what Left and Right do in a list
//! (docs/charts/input-window-gamepad.md).

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::view_native::gamepad_input::PadPressed;

const CTRL: [KeyCode; 2] = [KeyCode::ControlLeft, KeyCode::ControlRight];
const ALT: [KeyCode; 2] = [KeyCode::AltLeft, KeyCode::AltRight];

/// What a held modifier turns Left and Right into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SidewaysTurn {
    /// The window's own Left and Right.
    #[default]
    Plain,
    /// One page of the list: a palette trigger or Ctrl.
    Page,
    /// The next or previous container or alter ego type: both triggers, or
    /// Alt. A window without that step pages its list instead.
    Step,
}

impl SidewaysTurn {
    pub(super) fn of(keys: Option<&ButtonInput<KeyCode>>, pad: Option<&PadPressed>) -> Self {
        let held = |pair| keys.is_some_and(|keys| keys.any_pressed(pair));
        if held(ALT) || pad.is_some_and(PadPressed::both_triggers_held) {
            Self::Step
        } else if held(CTRL) || pad.is_some_and(PadPressed::macro_held) {
            Self::Page
        } else {
            Self::Plain
        }
    }

    /// Whether Left and Right page a list that has no step.
    pub(super) fn pages(self) -> bool {
        self != Self::Plain
    }
}

/// The modifier state, for the systems that move a list.
#[derive(SystemParam)]
pub struct HeldModifiers<'w> {
    keys: Option<Res<'w, ButtonInput<KeyCode>>>,
    pad: Option<Res<'w, PadPressed>>,
}

impl HeldModifiers<'_> {
    pub(super) fn sideways(&self) -> SidewaysTurn {
        SidewaysTurn::of(self.keys.as_deref(), self.pad.as_deref())
    }

    /// Whether the button of the item comparison is down: Ctrl, or the left trigger.
    pub(super) fn compares(&self) -> bool {
        let keys = self.keys.as_ref();
        keys.is_some_and(|keys| keys.any_pressed(CTRL))
            || self.pad.as_ref().is_some_and(|pad| pad.ctrl_trigger_held())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(held: &[KeyCode]) -> ButtonInput<KeyCode> {
        let mut keys = ButtonInput::default();
        for key in held {
            keys.press(*key);
        }
        keys
    }

    #[test]
    fn alt_or_both_triggers_step_and_ctrl_or_one_trigger_pages() {
        for (held, turn) in [
            (&[][..], SidewaysTurn::Plain),
            (&[KeyCode::ShiftLeft], SidewaysTurn::Plain),
            (&[KeyCode::ControlRight], SidewaysTurn::Page),
            (&[KeyCode::AltLeft], SidewaysTurn::Step),
            (
                &[KeyCode::ControlLeft, KeyCode::AltRight],
                SidewaysTurn::Step,
            ),
        ] {
            assert_eq!(SidewaysTurn::of(Some(&keys(held)), None), turn, "{held:?}");
        }
        for (triggers, turn) in [
            ([false, false], SidewaysTurn::Plain),
            ([true, false], SidewaysTurn::Page),
            ([false, true], SidewaysTurn::Page),
            ([true, true], SidewaysTurn::Step),
        ] {
            let pad = PadPressed::with_triggers(triggers);
            assert_eq!(SidewaysTurn::of(None, Some(&pad)), turn, "{triggers:?}");
        }
    }
}
