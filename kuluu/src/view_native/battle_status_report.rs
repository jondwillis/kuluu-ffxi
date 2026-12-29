//! Reports the applied status byte to the session, which holds an engage that follows the
//! player's killing blow until the client's battle end, and refuses `/heal` and `/sit` by it.

use bevy::prelude::*;
use kuluu_render::self_battle_status::SelfBattleStatus;

use super::input::CommandTx;
use kuluu_session::state::AgentCommand;

pub fn report_battle_status_system(
    cmd_tx: Res<CommandTx>,
    status: Option<Res<SelfBattleStatus>>,
    mut reported: Local<Option<u8>>,
) {
    let Some(applied) = status.and_then(|status| status.status()) else {
        return;
    };
    // A full channel leaves `reported` unchanged, so the next frame sends again.
    if *reported != Some(applied)
        && cmd_tx
            .0
            .try_send(AgentCommand::BattleStatusApplied { status: applied })
            .is_ok()
    {
        *reported = Some(applied);
    }
}
