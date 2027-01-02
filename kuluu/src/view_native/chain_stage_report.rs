//! Reports when each action routine's chain effect releases its skillchain result, to the session,
//! which holds the chain's battle line until then (docs/charts/combat-skillchain-number.md).

use std::collections::HashSet;

use bevy::prelude::*;
use ffxi_dat::scheduler::StageKind;
use kuluu_render::combat_popup::releases_chain;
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

/// The actors whose chain effect started and has not released its result.
#[derive(Default)]
pub struct StartedChains(HashSet<u32>);

impl StartedChains {
    /// Whether this stage of `actor_id` releases the result of its chain effect. A release stage
    /// with no additional-effect stage before it belongs to no chain effect.
    fn releases(&mut self, actor_id: u32, kind: StageKind, releases_result: bool) -> bool {
        if releases_result {
            return self.0.remove(&actor_id);
        }
        if kind == StageKind::AdditionalEffect {
            self.0.insert(actor_id);
        }
        false
    }
}

pub fn report_chain_stage_system(
    cmd_tx: Res<CommandTx>,
    mut stages: MessageReader<SchedulerStageEvent>,
    q_id: Query<&WorldEntity>,
    mut started: Local<StartedChains>,
) {
    for ev in stages.read() {
        let Ok(actor) = q_id.get(ev.actor) else {
            continue;
        };
        let stage = &ev.stage.stage;
        if !started.releases(actor.id, stage.kind, releases_chain(stage)) {
            continue;
        }
        // A full channel leaves the line to the session's fallback wait.
        let _ = cmd_tx
            .0
            .try_send(AgentCommand::ChainResultReleased { actor_id: actor.id });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_reports_at_its_result_stage_not_at_its_start() {
        let mut started = StartedChains::default();
        assert!(!started.releases(1, StageKind::AdditionalEffect, false));
        assert!(!started.releases(1, StageKind::DamageCallback, false));
        assert!(!started.releases(2, StageKind::Unknown, true));
        assert!(started.releases(1, StageKind::Unknown, true));
        assert!(!started.releases(1, StageKind::Unknown, true));
    }

    #[test]
    fn a_result_stage_without_a_chain_effect_reports_nothing() {
        let mut started = StartedChains::default();
        assert!(!started.releases(1, StageKind::Unknown, true));
    }
}
