//! Target selection contracts: requests, nearest-key mapping, and the Tab cycle order.
//!
//! The plugin's input and apply systems own the messages and the current-target
//! resource. This module holds the typed requests and the pure cycle policy so
//! another selector can replace the baseline without forking the candidate list.

use std::collections::VecDeque;

use bevy::prelude::{Message, Resource, Vec3};
use kuluu_render::input_mode::SubTargetAction;
use kuluu_render::{Action, InputMode};
use kuluu_snapshot::{Entity as WireEntity, EntityKind, Vec3 as WireVec3};

/// Which way a target cycle request walks the shared candidate order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CycleDirection {
    Forward,
    Backward,
}

/// The target a nearest-selection key asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NearestPick {
    /// A row of the own party list, counted from zero: zero is the player.
    PartyRow(usize),
    /// The player, from the F7 key.
    SelfActor,
    /// The nearest on-screen non-player, as F8 and F10 select.
    NearestNpc,
    /// The nearest own-party member ahead of the player in view, as F9 selects.
    NearestPartyMember,
    /// The leader of an allied party window, counted from one: one is F11 and
    /// two is F12.
    AlliedPartyLeader(usize),
    /// Enter with no target: the nearest actor ahead of the player in view.
    Enter,
}

/// What one targeting input asks the target owner to do this frame.
#[derive(Message, Debug, Clone)]
pub enum TargetRequest {
    /// Drop the current target.
    Clear,
    /// Select one known actor, such as the NPC a talk released.
    Select(u32),
    /// Walk the shared Tab candidate order one step.
    Cycle(CycleDirection),
    /// Pick a nearest candidate from a targeting key or Enter.
    Nearest(NearestPick),
    /// Step along the on-screen targets in d-pad direction.
    DpadStep(super::super::dpad_target::TargetStep),
    /// Open the sub-target confirm step for an action, optionally narrowed.
    SubTargetStart {
        action: SubTargetAction,
        filter: Option<u16>,
        return_to: Box<InputMode>,
    },
}

/// The targeting keys in resolution order when several arrive in one frame.
pub const TARGET_KEYS: [Action; 13] = [
    Action::TargetSelf,
    Action::TargetParty2,
    Action::TargetParty3,
    Action::TargetParty4,
    Action::TargetParty5,
    Action::TargetParty6,
    Action::TargetSelfF7,
    Action::TargetNearestNpc,
    Action::ChordTargetNpc,
    Action::TargetNearestNpcF10,
    Action::TargetNearestPartyMember,
    Action::TargetAlliedPartyLeader,
    Action::TargetSecondAlliedPartyLeader,
];

impl NearestPick {
    /// The pick a targeting key makes, or `None` for any other action.
    pub fn from_action(action: Action) -> Option<Self> {
        match action {
            Action::TargetSelf => Some(Self::PartyRow(0)),
            Action::TargetParty2 => Some(Self::PartyRow(1)),
            Action::TargetParty3 => Some(Self::PartyRow(2)),
            Action::TargetParty4 => Some(Self::PartyRow(3)),
            Action::TargetParty5 => Some(Self::PartyRow(4)),
            Action::TargetParty6 => Some(Self::PartyRow(5)),
            Action::TargetSelfF7 => Some(Self::SelfActor),
            Action::TargetNearestNpc | Action::ChordTargetNpc | Action::TargetNearestNpcF10 => {
                Some(Self::NearestNpc)
            }
            Action::TargetNearestPartyMember => Some(Self::NearestPartyMember),
            Action::TargetAlliedPartyLeader => Some(Self::AlliedPartyLeader(1)),
            Action::TargetSecondAlliedPartyLeader => Some(Self::AlliedPartyLeader(2)),
            _ => None,
        }
    }
}

#[derive(Resource, Default)]
pub struct TabCycleStack {
    pub(crate) ids: VecDeque<u32>,

    pub(crate) idle_secs: f32,

    pub(crate) last_emitted: Option<u32>,
}

impl TabCycleStack {
    pub fn pending_len(&self) -> usize {
        self.ids.len()
    }

    pub fn idle_secs(&self) -> f32 {
        self.idle_secs
    }

    /// Drops the cycle cursor without forgetting the current target.
    pub(crate) fn clear(&mut self) {
        self.ids.clear();
    }

    /// Drops the cycle cursor and the remembered target.
    pub(crate) fn reset(&mut self) {
        self.ids.clear();
        self.idle_secs = 0.0;
        self.last_emitted = None;
    }
}

pub fn build_tab_candidates<F>(
    entities: &[WireEntity],
    from: WireVec3,
    self_id: Option<u32>,
    party_ids: &[u32],
    owned_pet_ids: &[u32],
    project: F,
) -> Vec<u32>
where
    F: Fn(Vec3) -> Option<Vec3>,
{
    struct Cand {
        id: u32,
        tier: u8,
        score: f32,
        tie_rank: u8,
    }

    let mut candidates: Vec<Cand> = entities
        .iter()
        .filter(|e| Some(e.id) != self_id)
        .filter(|e| e.is_cycle_candidate())
        .filter_map(|e| {
            let ground = kuluu_render::ffxi_to_bevy(e.pos);
            let mut center_off: Option<f32> = None;
            for h in TAB_SAMPLE_HEIGHTS {
                let Some(ndc) = project(ground + Vec3::Y * h) else {
                    continue;
                };
                if ndc.z < 0.0 || ndc.z > 1.0 {
                    continue;
                }
                if ndc.x.abs() > CYCLE_NDC_X_LIMIT || ndc.y.abs() > CYCLE_NDC_Y_LIMIT {
                    continue;
                }
                let off = ndc.x.abs();
                if center_off.is_none_or(|m| off < m) {
                    center_off = Some(off);
                }
            }
            // The reference's Tab reaches the Mog House exit door from the room
            // centre although it stands behind the default camera, between the
            // Moogle and itself (docs/mog-house-exit-destinations-observations-20261215.json).
            let center_off = if e.id == kuluu_snapshot::MH_DOOR_NPC_ID {
                center_off.unwrap_or(MH_DOOR_OFF_VIEW_NDC)
            } else {
                center_off?
            };

            let dx = e.pos.x - from.x;
            let dy = e.pos.y - from.y;
            let dz = e.pos.z - from.z;
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            let tier = u8::from(party_ids.contains(&e.id) || owned_pet_ids.contains(&e.id));
            Some(Cand {
                id: e.id,
                tier,
                score: dist + NDC_PENALTY_YALMS * center_off,
                tie_rank: match e.kind {
                    EntityKind::Mob => 0,
                    EntityKind::Pc => 1,
                    _ => 2,
                },
            })
        })
        .collect();

    // At an equal score a mob comes first, then a player, then an NPC. Snapshot
    // order must not decide this tie: the session appends a respawned mob after
    // every player already present. The reference chose a Forest Funguar standing
    // on the other player (holy_ii in
    // docs/effects-particle-paired-observations-survey-0a90-w2-20261204.json), and
    // chose the player over the NPC Fulchia at the same point
    // (docs/first-tab-exact-overlap-paired-impl-tab-w51-20261206.json).
    // Only coincident cases are observed; a near tie still orders by score.
    candidates.sort_by(|a, b| {
        a.tier.cmp(&b.tier).then_with(|| {
            a.score
                .partial_cmp(&b.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.tie_rank.cmp(&b.tie_rank))
        })
    });
    candidates.into_iter().map(|c| c.id).collect()
}

#[allow(clippy::too_many_arguments)]
pub fn tab_cycle_next<F>(
    stack: &mut TabCycleStack,
    entities: &[WireEntity],
    from: WireVec3,
    current: Option<u32>,
    self_id: Option<u32>,
    party_ids: &[u32],
    owned_pet_ids: &[u32],
    project: F,
) -> Option<u32>
where
    F: Fn(Vec3) -> Option<Vec3>,
{
    stack
        .ids
        .retain(|id| Some(*id) != current && entities.iter().any(|e| e.id == *id));

    if stack.ids.is_empty() {
        let order =
            build_tab_candidates(entities, from, self_id, party_ids, owned_pet_ids, &project);
        stack.ids = order
            .into_iter()
            .filter(|id| Some(*id) != current)
            .collect();
    }
    let next = stack.ids.pop_front()?;
    stack.idle_secs = 0.0;
    stack.last_emitted = Some(next);
    Some(next)
}

/// The roster and view state a cycle step orders its candidates from.
#[derive(Debug, Clone, Copy)]
pub struct TabCycleView<'a> {
    pub entities: &'a [WireEntity],
    pub from: WireVec3,
    pub current: Option<u32>,
    pub self_id: Option<u32>,
    pub party_ids: &'a [u32],
    pub owned_pet_ids: &'a [u32],
}

/// Walk the shared Tab candidate order one step backwards.
///
/// The candidate list is rebuilt from the same rule as [`tab_cycle_next`], so
/// the reverse direction never forks a second ordering. The remaining forward
/// queue is set to the candidates after the pick, keeping later Tab presses in
/// the same cycle.
pub fn tab_cycle_previous<F>(
    stack: &mut TabCycleStack,
    view: TabCycleView<'_>,
    project: F,
) -> Option<u32>
where
    F: Fn(Vec3) -> Option<Vec3>,
{
    let TabCycleView {
        entities,
        from,
        current,
        self_id,
        party_ids,
        owned_pet_ids,
    } = view;
    let order = build_tab_candidates(entities, from, self_id, party_ids, owned_pet_ids, &project);
    let next = match current.and_then(|id| order.iter().position(|&candidate| candidate == id)) {
        Some(index) if order.len() > 1 => Some(order[(index + order.len() - 1) % order.len()]),
        Some(_) => None,
        None => order.last().copied(),
    }?;
    let picked = order
        .iter()
        .position(|&candidate| candidate == next)
        .unwrap_or(order.len());
    stack.ids = order[picked + 1..].iter().copied().collect();
    stack.idle_secs = 0.0;
    stack.last_emitted = Some(next);
    Some(next)
}

pub(crate) const CYCLE_NDC_X_LIMIT: f32 = 1.1;

pub(crate) const CYCLE_NDC_Y_LIMIT: f32 = 1.6;

pub(crate) const TAB_CYCLE_IDLE_RESET_SECS: f32 = 2.0;

pub(crate) const NDC_PENALTY_YALMS: f32 = 10.0;
/// Screen offset scored for the exit door while it is out of view.
pub(crate) const MH_DOOR_OFF_VIEW_NDC: f32 = 1.0;

pub(crate) const TAB_SAMPLE_HEIGHTS: [f32; 5] = [0.0, 0.5, 1.0, 1.5, 2.0];
