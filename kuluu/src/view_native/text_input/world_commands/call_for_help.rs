//! Right on the Disengage row swaps it for Call for Help and back, unless
//! `/blockhelp` is on.

use super::*;
use crate::view_native::client_options::Switch;

fn blocked(options: Option<&ClientOptions>) -> bool {
    options.is_some_and(|options| options.get(Switch::BlockHelp))
}

/// Right on Disengage or on the Call for Help row in its place.
pub(super) fn swap(stack: &mut MenuStack, options: Option<&ClientOptions>) {
    if blocked(options) {
        return;
    }
    if let Some(context) = stack.commands.as_mut() {
        context.call_for_help = !context.call_for_help;
    }
}

/// Puts Disengage back on the open list when the block turns on or the fight
/// is over.
pub(super) fn reset_when_refused(mode: &mut InputMode, options: Option<&ClientOptions>) {
    let blocked = blocked(options);
    let refused = owned_stack(mode)
        .and_then(|stack| stack.commands)
        .is_some_and(|context| context.call_for_help && (blocked || !context.engaged));
    if let Some(context) = owned_stack_mut(mode)
        .filter(|_| refused)
        .and_then(|stack| stack.commands.as_mut())
    {
        context.call_for_help = false;
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture::*;
    use super::*;
    use WorldCommand as C;

    /// Opens the engaged list and puts the cursor on the Disengage row.
    fn open_on_disengage(app: &mut App) {
        engage(app, MOB);
        open_on(app, Some(MOB));
        let at = listed(app)
            .iter()
            .position(|row| *row == C::Disengage)
            .expect("the engaged list has Disengage");
        let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
            panic!("the list is open");
        };
        stack.current_mut().unwrap().cursor = at;
    }

    fn row_at_cursor(app: &App) -> C {
        listed(app)[stack(app).unwrap().current().unwrap().cursor]
    }

    fn set_block(app: &mut App, on: bool) {
        app.world_mut()
            .resource_mut::<ClientOptions>()
            .set_for_test(Switch::BlockHelp, on);
        app.update();
    }

    #[test]
    fn right_on_disengage_swaps_in_call_for_help_and_confirm_keeps_the_list_open() {
        let (mut app, mut rx) = commands_app();
        open_on_disengage(&mut app);
        key(&mut app, Key::ArrowRight);
        assert_eq!(row_at_cursor(&app), C::CallForHelp);
        assert!(rx.try_recv().is_err(), "the swap sends nothing");
        key(&mut app, Key::Enter);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::Action {
                target_id: SELF,
                kind: ActionKind::Help,
                ..
            })
        ));
        assert!(rx.try_recv().is_err());
        assert_eq!(row_at_cursor(&app), C::CallForHelp, "the list stays open");
        open_on(&mut app, Some(MOB));
        assert!(
            listed(&app).contains(&C::Disengage),
            "a new list is unswapped"
        );
    }

    #[test]
    fn a_second_right_puts_disengage_back() {
        let (mut app, mut rx) = commands_app();
        open_on_disengage(&mut app);
        for expected in [C::CallForHelp, C::Disengage, C::CallForHelp] {
            key(&mut app, Key::ArrowRight);
            assert_eq!(row_at_cursor(&app), expected);
        }
        assert!(rx.try_recv().is_err(), "the swap sends nothing");
    }

    #[test]
    fn blockhelp_keeps_the_disengage_row_and_resets_a_swapped_one() {
        let (mut app, mut rx) = commands_app();
        app.init_resource::<ClientOptions>();
        open_on_disengage(&mut app);
        set_block(&mut app, true);
        key(&mut app, Key::ArrowRight);
        assert_eq!(row_at_cursor(&app), C::Disengage);
        assert!(rx.try_recv().is_err());
        set_block(&mut app, false);
        key(&mut app, Key::ArrowRight);
        assert_eq!(row_at_cursor(&app), C::CallForHelp);
        set_block(&mut app, true);
        assert_eq!(row_at_cursor(&app), C::Disengage);
    }
}
