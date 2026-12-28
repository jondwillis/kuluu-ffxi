//! Reports each action routine's additional-effect stage to the session, which holds a chain's
//! battle line until its effect runs.

use bevy::prelude::*;
use ffxi_dat::scheduler::StageKind;
use kuluu_render::components::WorldEntity;
use kuluu_render::scheduler_runtime::SchedulerStageEvent;

use super::input::CommandTx;
use super::AppPhase;
use kuluu_session::state::AgentCommand;

/// Baseline profile. Without this plugin the session prints a chain's line after its own
/// fallback wait; the effect, damage number and HUD are unchanged.
pub struct ChainStageReportPlugin;

impl Plugin for ChainStageReportPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            report_chain_stage_system.run_if(in_state(AppPhase::InGame)),
        );
    }
}

pub fn report_chain_stage_system(
    cmd_tx: Res<CommandTx>,
    mut stages: MessageReader<SchedulerStageEvent>,
    q_id: Query<&WorldEntity>,
) {
    for ev in stages.read() {
        if ev.stage.stage.kind != StageKind::AdditionalEffect {
            continue;
        }
        let Ok(actor) = q_id.get(ev.actor) else {
            continue;
        };
        // A full channel leaves the line to the session's fallback wait.
        let _ = cmd_tx
            .0
            .try_send(AgentCommand::AdditionalEffectReached { actor_id: actor.id });
    }
}
