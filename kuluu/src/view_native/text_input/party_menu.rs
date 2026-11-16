//! Acts on the Party row the player chose.
//!
//! The menu input records the row's intent on the menu stack. This owner
//! sends the party command, prints the setting line and moves the menu.

use bevy::prelude::*;
use kuluu_render::hud::party_menu::{PartyIntent, PartyRole};
use kuluu_render::input_mode::{InputMode, MenuKind};
use kuluu_session::state::AgentCommand;

use crate::view_native::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use crate::view_native::command_surface::{CommandFeedback, MessageResource};
use crate::view_native::input::CommandTx;

/// The notice "Current setting: Your treasure is being pooled.".
const NOTICE_TREASURE_POOLED: u16 = 0;

/// Sends party commands for the Party submenu rows.
pub struct PartyMenuActionsPlugin;

impl Plugin for PartyMenuActionsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<CommandFeedbackEmitted>().add_systems(
            Update,
            apply_party_request
                .after(super::text_input_system)
                .after(super::mouse_nav_dispatch_system)
                .before(CommandFeedbackSet),
        );
    }
}

/// The resources are optional so a composition without the menu or the
/// session keeps running; the request then waits on the stack.
fn apply_party_request(
    mode: Option<ResMut<InputMode>>,
    scene: Option<Res<kuluu_render::SceneState>>,
    cmd_tx: Option<Res<CommandTx>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    let (Some(mut mode), Some(scene)) = (mode, scene) else {
        return;
    };
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    if stack.party_request.is_none() {
        return;
    }
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let Some(intent) = stack.party_request.take() else {
        return;
    };
    let send = |command: AgentCommand| {
        cmd_tx
            .as_ref()
            .is_some_and(|tx| tx.0.try_send(command).is_ok())
    };
    match intent {
        PartyIntent::Unobserved => {}
        // The menu returns to Commands only when the command left the client.
        PartyIntent::Leave => {
            if send(AgentCommand::PartyLeave) {
                stack.pop();
            }
        }
        PartyIntent::Disband => {
            if send(AgentCommand::PartyBreakup) {
                stack.pop();
            }
        }
        PartyIntent::Distribution => {
            // The reference printed this notice in each observed party. A
            // party with the other method was not observed.
            feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
                MessageResource::Notices,
                NOTICE_TREASURE_POOLED,
            )));
            if PartyRole::of(&scene.snapshot) == PartyRole::Leader {
                stack.push(MenuKind::PartyDistribution);
            }
        }
        PartyIntent::DistributionMethod => {
            stack.pop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::input_mode::MenuStack;
    use kuluu_snapshot::PartyMember;

    fn member(id: u32, leader: bool) -> PartyMember {
        PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: leader,
            is_alliance_leader: false,
            party_no: 0,
            in_mog_house: false,
        }
    }

    struct Trial {
        app: App,
        rx: tokio::sync::mpsc::Receiver<AgentCommand>,
    }

    /// A party of two with the own character as leader or member, the Party
    /// rows open and `intent` chosen.
    fn trial(leader: bool, intent: PartyIntent) -> Trial {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let mut app = App::new();
        app.add_message::<CommandFeedbackEmitted>()
            .insert_resource(CommandTx(tx))
            .add_systems(Update, apply_party_request);
        let mut scene = kuluu_render::SceneState::default();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.party = vec![member(1, leader), member(2, !leader)];
        let role = PartyRole::of(&scene.snapshot);
        app.insert_resource(scene);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(role));
        stack.party_request = Some(intent);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        Trial { app, rx }
    }

    fn top(app: &App) -> MenuKind {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => stack.current().unwrap().kind,
            other => panic!("menu closed: {other:?}"),
        }
    }

    fn notices(app: &mut App) -> Vec<CommandFeedback> {
        app.world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .map(|CommandFeedbackEmitted(feedback)| feedback)
            .collect()
    }

    #[test]
    fn a_member_leaves_and_a_leader_disbands_at_once() {
        let mut member = trial(false, PartyIntent::Leave);
        assert!(matches!(member.rx.try_recv(), Ok(AgentCommand::PartyLeave)));
        assert_eq!(top(&member.app), MenuKind::Root);

        let mut leader = trial(true, PartyIntent::Disband);
        assert!(matches!(
            leader.rx.try_recv(),
            Ok(AgentCommand::PartyBreakup)
        ));
        assert_eq!(top(&leader.app), MenuKind::Root);
    }

    #[test]
    fn distribution_prints_the_setting_and_only_the_leader_gets_the_method_list() {
        let pooled =
            CommandFeedback::game_message(MessageResource::Notices, NOTICE_TREASURE_POOLED);

        let mut member = trial(false, PartyIntent::Distribution);
        assert_eq!(notices(&mut member.app), std::slice::from_ref(&pooled));
        assert_eq!(top(&member.app), MenuKind::Party(PartyRole::Member));
        assert!(member.rx.try_recv().is_err());

        let mut leader = trial(true, PartyIntent::Distribution);
        assert_eq!(notices(&mut leader.app), [pooled]);
        assert_eq!(top(&leader.app), MenuKind::PartyDistribution);

        // A method row returns to the Party rows and sends nothing.
        if let InputMode::Menu(stack) = &mut *leader.app.world_mut().resource_mut::<InputMode>() {
            stack.party_request = Some(PartyIntent::DistributionMethod);
        }
        leader.app.update();
        assert_eq!(top(&leader.app), MenuKind::Party(PartyRole::Leader));
        assert!(notices(&mut leader.app).is_empty());
        assert!(leader.rx.try_recv().is_err());
    }
}
