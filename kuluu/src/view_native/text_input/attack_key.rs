//! The Attack key: the reference engages a targeted monster exactly as a typed
//! `/attack <t>` does, and refuses a targeted NPC
//! (docs/settings-bindings-paired-observations-survey-131d-w239-20261207.json,
//! commands-attack-monster; docs/key-assignment-paired-observations-survey-67d9-p18-20261205.json,
//! commands-attack-key).

use bevy::prelude::*;
use kuluu_render::{SceneState, Target};
use kuluu_snapshot::{EntityKind, ReactorGoal};

use super::engaged_action_menu::EngagedActionMenuOwner;
use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::CommandSurface;
use crate::view_native::engage::{cannot_attack_feedback, AttackKeyPressed};
use crate::view_native::input::{handle_input_system, CommandTx};
use crate::view_native::slash_commands::{
    parse_slash_with, SlashCommandRegistry, SlashFacts, SlashOutcome,
};

/// Answers [`AttackKeyPressed`]. A player, a pet or no target stays silent.
pub(crate) struct AttackKeyPlugin;

impl Plugin for AttackKeyPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<AttackKeyPressed>().add_systems(
            Update,
            attack_key_system
                .after(handle_input_system)
                .before(super::text_input_system)
                .run_if(on_message::<AttackKeyPressed>),
        );
    }
}

fn attack_key_system(
    mut pressed: MessageReader<AttackKeyPressed>,
    cmd_tx: Res<CommandTx>,
    target: Res<Target>,
    state: Res<SceneState>,
    registry: Res<SlashCommandRegistry>,
    surface: Res<CommandSurface>,
    fishing_spot: Option<Res<kuluu_render::fishing_spot::FishingSpot>>,
    mut engaged_menu: Option<ResMut<EngagedActionMenuOwner>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    if pressed.read().count() == 0 {
        return;
    }
    let snapshot = &state.snapshot;
    let Some(entity) = target
        .id
        .and_then(|id| snapshot.entities.iter().find(|e| e.id == id))
    else {
        return;
    };
    if let Some(refusal) = cannot_attack_feedback(entity) {
        feedback.write(CommandFeedbackEmitted(refusal));
        return;
    }
    if entity.kind != EntityKind::Mob {
        return;
    }
    let fishing = fishing_spot.map(|spot| spot.0).unwrap_or_default();
    let battle_target = match snapshot.current_goal {
        Some(ReactorGoal::Engaged { target_id, .. }) => Some(target_id),
        _ => None,
    };
    let outcome = parse_slash_with(
        "/attack <t>",
        &registry,
        &surface,
        &snapshot.entities,
        snapshot.self_pos.pos,
        target.id,
        snapshot.zone_id,
        snapshot.self_char_id,
        &snapshot.party,
        fishing,
        battle_target,
        snapshot.self_pet_targid,
        SlashFacts {
            attack_stance: snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK,
            ..Default::default()
        },
    );
    match outcome {
        SlashOutcome::AttackOnCurrentTarget { target_id } => {
            let engage = kuluu_session::state::AgentCommand::Engage { target_id };
            if cmd_tx.0.try_send(engage).is_ok() {
                if let Some(owner) = engaged_menu.as_deref_mut() {
                    owner.arm_slash(&state, target.id, target_id, fishing.is_ready());
                }
            }
        }
        SlashOutcome::Command(command) => {
            if let Err(e) = cmd_tx.0.try_send(command) {
                tracing::warn!("attack key command dropped: {e}");
            }
        }
        SlashOutcome::Feedback(line) => {
            feedback.write(CommandFeedbackEmitted(line));
        }
        _ => {}
    }
}
