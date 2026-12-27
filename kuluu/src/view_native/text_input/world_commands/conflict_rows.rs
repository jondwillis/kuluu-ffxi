//! In a Conflict match the self action list carries Quarry and Scout or Sprint
//! in place of Trade (docs/packet-inject-batch2-paired-observations-survey-b64a-w8-20261226.json
//! case B).

use super::*;
use kuluu_render::hud::commands_context::ConflictPick;

/// Turns the Conflict rows on. Omitting it leaves the self list as it is
/// outside a match.
pub(crate) struct ConflictSelfCommandsPlugin;

impl Plugin for ConflictSelfCommandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConflictSelfRows>();
    }
}

#[derive(Resource, Default)]
pub(super) struct ConflictSelfRows;

/// The second Conflict row, or `None` outside a match. Scout needs a Petra in
/// hand; with none the row is Sprint.
pub(super) fn pick(snapshot: &kuluu_snapshot::SceneSnapshot) -> Option<ConflictPick> {
    let me = snapshot.self_char_id?;
    let allegiance = snapshot
        .entities
        .iter()
        .find(|entity| entity.id == me)?
        .char_flags
        .allegiance;
    crate::view_native::slash_commands::in_conflict(allegiance).then_some(
        if snapshot.self_conflict.petra_count > 0 {
            ConflictPick::Scout
        } else {
            ConflictPick::Sprint
        },
    )
}

/// Keeps the open list's Conflict rows in step with the match. The cursor
/// stays on its command, so Enter does not send another one.
pub(super) fn refresh(mode: &mut InputMode, pick: Option<ConflictPick>) {
    let outdated = owned_stack(mode)
        .and_then(|stack| stack.commands)
        .is_some_and(|context| context.conflict != pick);
    let Some(stack) = owned_stack_mut(mode).filter(|_| outdated) else {
        return;
    };
    if let Some(context) = stack.commands.as_mut() {
        let before = command_rows(context);
        context.conflict = pick;
        let after = command_rows(context);
        if let Some(root) = stack.levels.iter_mut().find(|level| level.kind == ROOT) {
            root.cursor = before
                .get(root.cursor)
                .and_then(|old| after.iter().position(|row| row.command == old.command))
                .unwrap_or(root.cursor)
                .min(after.len().saturating_sub(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture::*;
    use super::*;
    use WorldCommand as C;

    fn set_match(app: &mut App, allegiance: u8, petra: i32) {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_conflict.petra_count = petra;
        scene
            .snapshot
            .entities
            .iter_mut()
            .find(|entity| entity.id == SELF)
            .unwrap()
            .char_flags
            .allegiance = allegiance;
        app.update();
    }

    fn rows(tail: [C; 3]) -> Vec<C> {
        [C::UNTARGETED.as_slice(), &tail].concat()
    }

    #[test]
    fn the_self_list_follows_the_match_and_the_petra_count() {
        let (mut app, _rx) = commands_app();
        app.add_plugins(ConflictSelfCommandsPlugin);
        set_match(&mut app, 3, 3);
        open_on(&mut app, Some(SELF));
        assert_eq!(listed(&app), rows([C::Quarry, C::Scout, C::Check]));
        set_match(&mut app, 3, 0);
        assert_eq!(listed(&app), rows([C::Quarry, C::Sprint, C::Check]));
        set_match(&mut app, 0, 0);
        assert_eq!(
            listed(&app),
            [C::UNTARGETED.as_slice(), &[C::Trade, C::Check]].concat()
        );
    }

    #[test]
    fn the_cursor_stays_on_check_when_the_match_starts_or_ends() {
        let (mut app, _rx) = commands_app();
        app.add_plugins(ConflictSelfCommandsPlugin);
        open_on(&mut app, Some(SELF));
        let at = listed(&app).iter().position(|row| *row == C::Check);
        let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
            panic!("the list is open");
        };
        stack.current_mut().unwrap().cursor = at.unwrap();
        for allegiance in [3, 0] {
            set_match(&mut app, allegiance, 3);
            let cursor = stack_cursor(&app);
            assert_eq!(listed(&app)[cursor], C::Check);
        }
    }

    fn stack_cursor(app: &App) -> usize {
        stack(app).unwrap().current().unwrap().cursor
    }

    #[test]
    fn each_conflict_row_sends_its_action_on_the_player() {
        for (row, petra, wanted) in [
            (C::Quarry, 3, ActionKind::Quarry),
            (C::Scout, 3, ActionKind::Scout),
            (C::Sprint, 0, ActionKind::Sprint),
        ] {
            let (mut app, mut rx) = commands_app();
            app.add_plugins(ConflictSelfCommandsPlugin);
            set_match(&mut app, 3, petra);
            open_on(&mut app, Some(SELF));
            choose(&mut app, row);
            let Ok(AgentCommand::Action {
                target_id, kind, ..
            }) = rx.try_recv()
            else {
                panic!("{row:?} sends one action");
            };
            assert_eq!((target_id, kind.action_id()), (SELF, wanted.action_id()));
            assert!(rx.try_recv().is_err());
        }
    }
}
