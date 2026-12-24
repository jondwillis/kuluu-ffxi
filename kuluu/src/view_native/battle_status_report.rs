//! Reports the applied battle status to the session, which holds an engage that
//! follows the player's killing blow until the client's battle end.

use bevy::prelude::*;
use kuluu_render::self_battle_status::SelfBattleStatus;

use super::input::CommandTx;
use kuluu_session::state::AgentCommand;

pub fn report_battle_status_system(
    cmd_tx: Res<CommandTx>,
    status: Option<Res<SelfBattleStatus>>,
    mut reported: Local<Option<bool>>,
) {
    let Some(engaged) = status.map(|status| status.engaged()) else {
        return;
    };
    // A full channel leaves `reported` unchanged, so the next frame sends again.
    if *reported != Some(engaged)
        && cmd_tx
            .0
            .try_send(AgentCommand::BattleStatusApplied { engaged })
            .is_ok()
    {
        *reported = Some(engaged);
    }
}
