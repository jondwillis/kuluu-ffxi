//! Which member the panel shows, without Bevy UI.

use bevy::prelude::*;
use kuluu_render_ui::input_mode::InputMode;
use kuluu_snapshot::{SceneSnapshot, Stage};

use crate::hud::party_frame::{member_out_of_zone, own_party_rows};

/// Trusts, alter egos and fellows are spawned into the dynamic ActIndex range;
/// player characters sit below it.
const FIRST_DYNAMIC_ACT_INDEX: u16 = 0x700;

/// Config > Misc. 3 Party Icon Display, and `/statusparty`. It starts ON.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartyIconDisplay(pub bool);

impl Default for PartyIconDisplay {
    fn default() -> Self {
        Self(true)
    }
}

/// The focus target, which holds the panel ahead of the target. The focus
/// owner writes it; without one the panel follows the target.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PanelFocus(pub Option<u32>);

/// What the panel draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelModel {
    pub name: String,
    pub icons: Vec<u16>,
}

/// The panel for the held member: the member picker's while it is open, else
/// the focus target, else the target.
pub fn panel_model(
    display: PartyIconDisplay,
    mode: Option<&InputMode>,
    focus: PanelFocus,
    target: Option<u32>,
    snap: &SceneSnapshot,
) -> Option<PanelModel> {
    if !display.0 || snap.stage == Stage::Zoning {
        return None;
    }
    let picked = match mode {
        Some(InputMode::Menu(stack)) => stack.party_pick.as_ref(),
        _ => None,
    };
    let (id, focused) = match (picked, focus.0) {
        (Some(pick), _) => (pick.member()?, false),
        (None, Some(focus)) => (focus, true),
        (None, None) => (target?, false),
    };
    if snap.self_char_id == Some(id)
        || !own_party_rows(&snap.party, snap.self_char_id).contains(&id)
    {
        return None;
    }
    let member = snap.party.iter().find(|member| member.id == id)?;
    if member.act_index >= FIRST_DYNAMIC_ACT_INDEX || member_out_of_zone(member, snap) {
        return None;
    }
    let icons = snap
        .party_status_effects
        .iter()
        .find(|effects| effects.id == id)
        .map(|effects| effects.icons.clone())
        .unwrap_or_default();
    let name = member.name.clone().filter(|name| !name.is_empty())?;
    Some(PanelModel {
        name: if focused { format!("<{name}>") } else { name },
        icons,
    })
}
