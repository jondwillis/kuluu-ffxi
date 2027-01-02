use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::Result;
use ffxi_nav_recast::RecastNavMesh;
use kuluu_nav::{glam, GridNav, NavMesh};

enum LoadedNav {
    Recast(RecastNavMesh),
    Grid(GridNav),
}

impl NavMesh for LoadedNav {
    fn path(&self, from: glam::Vec3, to: glam::Vec3) -> Option<Vec<glam::Vec3>> {
        match self {
            LoadedNav::Recast(n) => n.path(from, to),
            LoadedNav::Grid(n) => n.path(from, to),
        }
    }
}

impl LoadedNav {
    fn slide_along(&self, from: glam::Vec3, to: glam::Vec3) -> Option<glam::Vec3> {
        match self {
            LoadedNav::Recast(n) => n.slide_along(from, to),
            LoadedNav::Grid(_) => None,
        }
    }
}
use crate::event_bus::EventSender;
use tokio::sync::{broadcast, mpsc};

use crate::fishing::{FishingMachine, FishingOut};
use crate::session::rest_send_gate;
use crate::state::{
    ground_correction_matches, model_radius, ActionKind, AgentCommand, AgentEvent, ChatChannel,
    ChatLine, EntityKind, ReactorGoalSnapshot, SessionState, Vec3, CONTACT_GAP,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReactorProfile {
    #[default]
    Player,
    Agent,
}

impl ReactorProfile {
    fn automates_player_input(self) -> bool {
        matches!(self, Self::Agent)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ReactorConfig {
    pub profile: ReactorProfile,

    pub tick: Duration,

    pub low_hp_threshold: u8,

    pub max_step_per_tick: f32,
}

impl Default for ReactorConfig {
    fn default() -> Self {
        Self {
            profile: ReactorProfile::Player,
            tick: Duration::from_millis(33),
            low_hp_threshold: 25,

            max_step_per_tick: 0.165,
        }
    }
}

impl ReactorConfig {
    pub fn player() -> Self {
        Self::default()
    }

    pub fn agent() -> Self {
        Self {
            profile: ReactorProfile::Agent,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Goal {
    #[default]
    Idle,
    Following {
        target_id: u32,
        distance: f32,
    },

    Engaged {
        target_id: u32,
        attack_issued: bool,
    },

    /// Attack sent (or about to be, on the next tick), server not yet
    /// answered. Promoted to `Engaged` by the accept in `observe_event`,
    /// dropped by the refusal there or by `ENGAGE_ACCEPT_TIMEOUT` in
    /// `tick_goal`.
    Engaging {
        target_id: u32,
        attack_issued: bool,
    },

    Pathing {
        waypoints: Vec<Vec3>,
        idx: usize,
        clamp: bool,
    },

    Banking {
        threshold: u8,
        mog_house_zoneline: u32,
    },
}

fn snapshot_goal(goal: &Goal) -> ReactorGoalSnapshot {
    match goal {
        Goal::Idle => ReactorGoalSnapshot::Idle,
        Goal::Following {
            target_id,
            distance,
        } => ReactorGoalSnapshot::Following {
            target_id: *target_id,
            distance: *distance,
        },
        Goal::Engaged {
            target_id,
            attack_issued,
        } => ReactorGoalSnapshot::Engaged {
            target_id: *target_id,
            attack_issued: *attack_issued,
        },
        Goal::Engaging {
            target_id,
            attack_issued,
        } => ReactorGoalSnapshot::Engaging {
            target_id: *target_id,
            attack_issued: *attack_issued,
        },
        Goal::Pathing { waypoints, idx, .. } => {
            let dest = waypoints.last().copied().unwrap_or(Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            });
            let remaining = waypoints.len().saturating_sub(*idx).max(1) as u32;
            ReactorGoalSnapshot::Pathing {
                x: dest.x,
                y: dest.y,
                z: dest.z,
                waypoints_remaining: remaining,
            }
        }
        Goal::Banking {
            threshold,
            mog_house_zoneline,
        } => ReactorGoalSnapshot::Banking {
            threshold: *threshold,
            mog_house_zoneline: *mog_house_zoneline,
        },
    }
}

/// How long a sent Attack waits for the server's answer before the pending
/// engage is dropped. Both answers leave inside one logic update
/// (vendor/server/src/map/map_constants.h kLogicUpdateInterval): the accept
/// as 0x058 from ai/controllers/player_controller.cpp
/// CPlayerController::Engage, then 0x037 from entities/char_entity.cpp
/// CCharEntity::PostTick behind m_nextUpdateTimer; the refusal as the 0x029
/// from the same Engage. The packet validator
/// (packets/c2s/0x01a_action.cpp, the Attack blockedBy set) drops a blocked
/// Attack with no reply at all, which is the case this bounds. A loaded
/// server's accept can be seconds late, and a goal dropped by then leaves the
/// player fighting with no engaged menu.
const ENGAGE_ACCEPT_TIMEOUT: Duration = Duration::from_secs(10);

/// Chat-log mode of the line the reference prints when /follow ends.
const FOLLOW_CANCEL_LOG_MODE: u8 = 121;

/// Chat-log mode of the line a refused /follow prints (static reading, pin 4cb22de1).
const FOLLOW_REFUSED_LOG_MODE: u8 = 123;

/// [`ffxi_dat::menu_text::ERROR_FOLLOW_REFUSED`] for an install without that table.
const FOLLOW_REFUSED_FALLBACK: &str = "You cannot perform that action on the selected target.";

/// Upper bound on the battle-end engage hold: the client's busy safety timer of
/// 1800 ticks at 60 ticks per second.
const BATTLE_END_HOLD_LIMIT: Duration = Duration::from_secs(30);

/// How long the client holds a crossed zone line before its 0x05E goes out. In
/// the pinned reference the request leaves 1.18-1.54 s after the trigger locks
/// the player, as the screen's fade to black nears full black.
pub const ZONE_LINE_REQUEST_DELAY: Duration = Duration::from_millis(1200);

/// The wait between a stand-up `/sitchair` and its mode 2 request. The reference sent it
/// 3.7 to 4.1 s after the line (docs/action-shorthand-observations.json).
const CHAIR_OFF_DELAY: Duration = Duration::from_millis(3800);

const FIELD_BAG_CONTAINERS: [u8; 4] = [0, 5, 6, 7];

#[derive(Debug, Default)]
pub struct CommandRouting {
    pub forward: Option<AgentCommand>,
    pub derived_events: Vec<AgentEvent>,
}

/// Feedback for a command rejected at the reactor boundary for a NaN or infinite field.
pub fn non_finite_rejection(field: &str) -> AgentEvent {
    AgentEvent::Error {
        message: format!("command rejected: {field} must be a finite number"),
    }
}

impl CommandRouting {
    fn absorbed_with_goal(goal: ReactorGoalSnapshot) -> Self {
        Self {
            forward: None,
            derived_events: vec![AgentEvent::ReactorGoalChanged { goal }],
        }
    }
    fn forward(cmd: AgentCommand) -> Self {
        Self {
            forward: Some(cmd),
            derived_events: Vec::new(),
        }
    }
    fn forward_with_goal(cmd: AgentCommand, goal: ReactorGoalSnapshot) -> Self {
        Self {
            forward: Some(cmd),
            derived_events: vec![AgentEvent::ReactorGoalChanged { goal }],
        }
    }
}

#[derive(Debug, Default)]
pub struct TickOutput {
    pub commands: Vec<AgentCommand>,
    pub derived_events: Vec<AgentEvent>,
}

pub struct Reactor {
    cfg: ReactorConfig,
    state: SessionState,
    goal: Goal,

    self_low_hp_latched: bool,
    party_low_hp_latched: HashMap<u32, bool>,

    nav_cache: Option<(u16, LoadedNav)>,

    dat_root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,

    zoneline_rect_cache: Option<(u16, Vec<ffxi_dat::zone_interaction::ZoneInteraction>)>,

    zoneline_trigger_latched: Option<u32>,

    /// Previous tick's position, the start of the swept-segment trigger test.
    zoneline_prev_pos: Option<Vec3>,

    /// A crossed zone line waiting out [`ZONE_LINE_REQUEST_DELAY`] before its
    /// 0x05E goes out: the line id and the time still to wait.
    zoneline_request: Option<(u32, Duration)>,

    needs_zone_seed: bool,

    /// An event runs, from its trigger to its end. The reference runs no
    /// zone-line check in that span
    /// (docs/event-zone-line-gate-research-implement-9e1d-r17-20261215.json
    /// `q1_event_gate`).
    zoneline_event_gate: bool,

    /// The player moved without walking: a server position set (0x05B or
    /// 0x065) or an event end. The reference copies such a position into
    /// both ends of its swept segment, so the next check tests only the
    /// destination (same document, `q2_sweep_origin`). Event positions need
    /// no flag: the event gate covers them and its end sets this one.
    zoneline_point_test: bool,

    reactor_override: Option<ReactorOverride>,

    target_locked: bool,
    /// Whether the follow leader has been published since /follow began.
    follow_leader_seen: bool,

    /// Time spent in `Goal::Engaging` with the Attack issued, against
    /// `ENGAGE_ACCEPT_TIMEOUT`.
    engage_wait: Duration,

    /// Whether the client last reported an applied engaged status. A host that
    /// reports nothing never holds an engage.
    applied_engaged: bool,
    /// The applied status byte the client last reported. `None` leaves `/heal` and `/sit` to the
    /// session's test of the server's byte.
    applied_status: Option<u8>,
    /// Time since the player's killing blow, while the applied status is still engaged.
    battle_end_hold: Option<Duration>,

    /// The time left until a chair ends with a mode 2 request.
    chair_off: Option<Duration>,

    fishing: FishingMachine,
    fishing_phase_pub: Option<u8>,
    fishing_pending: Vec<AgentCommand>,
}

#[derive(Debug, Clone, Copy)]
pub struct ReactorOverride {
    pub target: Vec3,

    pub heading: u8,

    pub expiry: Instant,
}

impl Reactor {
    pub fn new(cfg: ReactorConfig) -> Self {
        let automates_player_input = cfg.profile.automates_player_input();
        Self {
            cfg,
            state: SessionState::default(),
            goal: Goal::Idle,
            self_low_hp_latched: false,
            party_low_hp_latched: HashMap::new(),
            nav_cache: None,
            dat_root: None,
            zoneline_rect_cache: None,
            zoneline_trigger_latched: None,
            zoneline_prev_pos: None,
            zoneline_request: None,
            needs_zone_seed: false,
            zoneline_event_gate: false,
            zoneline_point_test: false,
            reactor_override: None,
            target_locked: automates_player_input,
            follow_leader_seen: false,
            engage_wait: Duration::ZERO,
            applied_engaged: false,
            applied_status: None,
            battle_end_hold: None,
            chair_off: None,
            fishing: FishingMachine::new(automates_player_input),
            fishing_phase_pub: None,
            fishing_pending: Vec::new(),
        }
    }

    pub fn set_dat_root(&mut self, root: Option<std::sync::Arc<ffxi_dat::DatRoot>>) {
        self.state.item_wording = crate::event_dialog::ItemWording::new(root.clone());
        self.dat_root = root;
    }

    fn in_mog_house(&self) -> bool {
        self.state.self_in_mog_house()
    }

    pub fn current_override(&self) -> Option<ReactorOverride> {
        self.reactor_override
    }

    fn override_active(&mut self) -> bool {
        match self.reactor_override {
            Some(ov) if Instant::now() < ov.expiry => true,
            Some(_) => {
                self.reactor_override = None;
                false
            }
            None => false,
        }
    }

    #[cfg(test)]
    pub fn set_override_for_test(&mut self, target: Vec3, heading: u8, ttl: Duration) {
        self.reactor_override = Some(ReactorOverride {
            target,
            heading,
            expiry: Instant::now() + ttl,
        });
    }

    pub fn current_goal(&self) -> &Goal {
        &self.goal
    }

    #[cfg(test)]
    pub fn set_nav_for_test(&mut self, zone_id: u16, nav: GridNav) {
        self.nav_cache = Some((zone_id, LoadedNav::Grid(nav)));
    }

    fn ensure_nav_loaded(&mut self) -> Option<&LoadedNav> {
        // MH interior is origin-space; the shared-zone-id town navmesh would
        // path through the wrong geometry.
        if self.in_mog_house() {
            return None;
        }
        let zone_id = self.state.zone_id?;
        let cached = matches!(&self.nav_cache, Some((z, _)) if *z == zone_id);
        if !cached {
            self.nav_cache = default_load_navmesh(zone_id).map(|n| (zone_id, n));
        }
        self.nav_cache.as_ref().map(|(_, n)| n)
    }

    fn build_waypoints(&mut self, target: Vec3, force: bool) -> Vec<Vec3> {
        let cur = self.self_pos();
        let nav = self.ensure_nav_loaded();
        if let Some(nav) = nav {
            let from = glam::Vec3::new(cur.x, cur.y, cur.z);
            let to = glam::Vec3::new(target.x, target.y, target.z);
            if let Some(path) = nav.path(from, to) {
                let mut waypoints: Vec<Vec3> = path
                    .into_iter()
                    .map(|v| Vec3 {
                        x: v.x,
                        y: v.y,
                        z: v.z,
                    })
                    .collect();

                if waypoints
                    .first()
                    .is_some_and(|w| horizontal_distance(*w, cur) < self.cfg.max_step_per_tick)
                {
                    waypoints.remove(0);
                }

                let snapped_end_is_target = waypoints.last().is_some_and(|w| {
                    horizontal_distance(*w, target) <= self.cfg.max_step_per_tick * 2.0
                });
                if !snapped_end_is_target {
                    waypoints.push(target);
                }
                if waypoints.is_empty() {
                    waypoints.push(target);
                }
                return waypoints;
            }
            tracing::warn!(
                zone = self.state.zone_id,
                force,
                "navmesh found but produced no path — {}",
                if force {
                    "force-straight-lining"
                } else {
                    "refusing"
                }
            );
        }

        if force {
            vec![target]
        } else {
            Vec::new()
        }
    }

    pub fn observe_event(&mut self, ev: &AgentEvent) -> Vec<AgentEvent> {
        let mut out = self.detect_aggro_edge(ev);

        if let AgentEvent::ForcedMove {
            target,
            duration_ms,
            ..
        } = ev
        {
            self.reactor_override = Some(ReactorOverride {
                target: target.pos,
                heading: target.heading,
                expiry: Instant::now() + Duration::from_millis(*duration_ms as u64),
            });
        }
        if self.killed_engaged_target(ev) {
            self.battle_end_hold = Some(Duration::ZERO);
        }
        let was_attacking = self.state.self_server_status == ffxi_proto::decode::animation::ATTACK;
        self.state.apply_event(ev);

        if matches!(
            ev,
            AgentEvent::ZoneChanged { .. } | AgentEvent::Disconnected { .. }
        ) {
            out.extend(self.revoke_session_bound_work());
        }

        // The accept: vendor/server/src/map/ai/controllers/player_controller.cpp
        // CPlayerController::Engage pushes 0x058 only after its checks and
        // CController::Engage pass, so the pending goal becomes Engaged on it.
        // While engaged the server re-aims the battle target at the new target
        // (ai_container.cpp CAIContainer::Internal_ChangeTarget,
        // SetBattleTargetID) and clears it for a zero target, so the goal must
        // follow the push or it keeps facing the abandoned target. The re-aimed
        // target is already being attacked by the server's continuing attack
        // state, so no fresh Attack action is issued.
        if let AgentEvent::TargetChanged { target_id } = ev {
            let goal = self.goal.clone();
            match (&goal, target_id) {
                (Goal::Engaging { .. }, Some(new)) => {
                    self.goal = Goal::Engaged {
                        target_id: *new,
                        attack_issued: true,
                    };
                    out.push(AgentEvent::ReactorGoalChanged {
                        goal: snapshot_goal(&self.goal),
                    });
                }
                (Goal::Engaged { target_id: old, .. }, Some(new)) if *new != *old => {
                    self.goal = Goal::Engaged {
                        target_id: *new,
                        attack_issued: true,
                    };
                    out.push(AgentEvent::ReactorGoalChanged {
                        goal: snapshot_goal(&self.goal),
                    });
                }
                (Goal::Engaging { .. } | Goal::Engaged { .. }, None)
                    if !self.state.battle_target_stands() =>
                {
                    self.goal = Goal::Idle;
                    out.push(AgentEvent::ReactorGoalChanged {
                        goal: snapshot_goal(&self.goal),
                    });
                }
                _ => {}
            }
        }

        // 0x037 is the byte's authority (state.rs SelfServerStatus); should the
        // 0x058 be missed, the ATTACK byte still promotes the pending engage.
        // Leaving ATTACK ends the engagement the server dropped on its own,
        // such as "You lose sight of": no 0x058 clears the battle target then.
        // Only the transition counts, so an idle status that is still in
        // flight cannot cancel a pending engage.
        if let AgentEvent::SelfServerStatus { status, .. } = ev {
            let attacking = *status == ffxi_proto::decode::animation::ATTACK;
            let changed = match self.goal {
                Goal::Engaging { target_id, .. } if attacking => {
                    self.goal = Goal::Engaged {
                        target_id,
                        attack_issued: true,
                    };
                    true
                }
                Goal::Engaged { .. } if was_attacking && !attacking => {
                    self.goal = Goal::Idle;
                    true
                }
                _ => false,
            };
            if changed {
                out.push(AgentEvent::ReactorGoalChanged {
                    goal: snapshot_goal(&self.goal),
                });
            }
        }

        out.extend(self.check_follow_cancel());

        // A lock that cancels travel intent (Bind) ends /follow when its icon lands. Other locks only
        // suspend the follow step in `tick_goal`.
        if matches!(ev, AgentEvent::SelfStatusEffectsReceived { .. })
            && matches!(self.goal, Goal::Following { .. })
            && self.movement_lock().cancels_travel_intent()
        {
            self.goal = Goal::Idle;
            out.push(AgentEvent::ReactorGoalChanged {
                goal: snapshot_goal(&self.goal),
            });
        }

        // The refusal (the 0x029 MsgBasic from CPlayerController::Engage or
        // entities/char_entity.cpp CCharEntity::applyTargetRestrictions)
        // changes no server state, so the pending goal is dropped; nothing on
        // the client ever read as engaged.
        if matches!(ev, AgentEvent::EngageRefused { .. })
            && matches!(self.goal, Goal::Engaging { .. })
        {
            self.goal = Goal::Idle;
            out.push(AgentEvent::ReactorGoalChanged {
                goal: snapshot_goal(&self.goal),
            });
        }

        // Feed the fishing machine its server-side inputs and publish any resulting phase
        // change / immediate progress. Commands (e.g. the hook check after a bite) queue
        // for the next tick.
        if let AgentEvent::SelfServerStatus { status, .. } = ev {
            self.fishing.on_server_status(*status);
        }
        let fishing_outs = match ev {
            AgentEvent::FishingCast { hook_delay } => {
                self.fishing.on_cast(*hook_delay);
                Vec::new()
            }
            AgentEvent::FishHooked { params } => self.fishing.on_hooked(*params),
            AgentEvent::FishingServerPhase { phase } => {
                self.fishing.on_phase(*phase);
                Vec::new()
            }
            AgentEvent::FishingEnded => {
                self.fishing.on_server_end();
                Vec::new()
            }
            _ => Vec::new(),
        };
        if matches!(
            ev,
            AgentEvent::FishingCast { .. }
                | AgentEvent::FishHooked { .. }
                | AgentEvent::SelfServerStatus { .. }
                | AgentEvent::FishingServerPhase { .. }
                | AgentEvent::FishingEnded
        ) {
            let (cmds, events) = self.translate_fishing(fishing_outs);
            self.fishing_pending.extend(cmds);
            out.extend(events);
        }

        if matches!(ev, AgentEvent::ZoneChanged { .. }) {
            self.needs_zone_seed = true;
        }
        match ev {
            AgentEvent::CutsceneStarted { .. } => self.zoneline_event_gate = true,
            AgentEvent::CutsceneEnded => {
                self.zoneline_event_gate = false;
                self.zoneline_point_test = true;
            }
            AgentEvent::ZoneChanged { .. } | AgentEvent::Disconnected { .. } => {
                self.zoneline_event_gate = false;
            }
            // A walk also arrives as `PositionChanged`, so only a server
            // position set re-seeds the sweep.
            AgentEvent::ForcedMove { .. } => self.zoneline_point_test = true,
            _ => {}
        }

        // Emit (don't just set) the reset: a silent reset left the folded
        // current_goal stuck at Engaged across a death / home-point warp.
        let died = matches!(
            ev,
            AgentEvent::DeathTimerUpdated {
                seconds_until_homepoint: Some(_)
            }
        );
        if died || matches!(ev, AgentEvent::ZoneChanged { .. }) {
            self.battle_end_hold = None;
        }
        if (died || matches!(ev, AgentEvent::ZoneChanged { .. }))
            && !matches!(self.goal, Goal::Idle)
        {
            self.goal = Goal::Idle;
            out.push(AgentEvent::ReactorGoalChanged {
                goal: snapshot_goal(&self.goal),
            });
        }
        out.extend(self.detect_threshold_events(ev));
        out
    }

    /// Whether `ev` is the player's action defeating the engaged target while the
    /// client still shows the engaged status.
    fn killed_engaged_target(&self, ev: &AgentEvent) -> bool {
        let AgentEvent::ActionStarted {
            actor_id,
            target_id: Some(target),
            outcome: Some(outcome),
            ..
        } = ev
        else {
            return false;
        };
        let engaged = match self.goal {
            Goal::Engaged { target_id, .. } | Goal::Engaging { target_id, .. } => Some(target_id),
            _ => None,
        };
        self.applied_engaged
            && outcome.defeated()
            && self.state.char_id == Some(*actor_id)
            && engaged == Some(*target)
    }

    fn detect_aggro_edge(&self, ev: &AgentEvent) -> Vec<AgentEvent> {
        let Some(self_id) = self.state.char_id else {
            return Vec::new();
        };
        let AgentEvent::EntityUpserted { entity, .. } = ev else {
            return Vec::new();
        };
        if entity.id == self_id {
            return Vec::new();
        }

        if matches!(
            entity.kind,
            EntityKind::Pc | EntityKind::Npc | EntityKind::Pet
        ) {
            return Vec::new();
        }
        let now_targeting_self = entity.bt_target_id == self_id;
        if !now_targeting_self {
            return Vec::new();
        }
        let was_targeting_self = self
            .state
            .entities
            .iter()
            .find(|e| e.id == entity.id)
            .map(|prev| prev.bt_target_id == self_id)
            .unwrap_or(false);
        if was_targeting_self {
            return Vec::new();
        }
        vec![AgentEvent::EngagedBy {
            entity_id: entity.id,
        }]
    }

    fn detect_threshold_events(&mut self, ev: &AgentEvent) -> Vec<AgentEvent> {
        let mut out = Vec::new();
        match ev {
            AgentEvent::EntityUpserted { entity, .. } => {
                if Some(entity.id) == self.state.char_id {
                    if let Some(pct) = entity.hp_pct {
                        let now_low = pct < self.cfg.low_hp_threshold;
                        if now_low && !self.self_low_hp_latched {
                            out.push(AgentEvent::LowHp { pct });
                            self.self_low_hp_latched = true;
                        } else if !now_low {
                            self.self_low_hp_latched = false;
                        }
                    }
                }
            }
            AgentEvent::PartyMemberUpdated { member }
            | AgentEvent::PartyListReceived { member }
            | AgentEvent::PartyMemberAdded { member } => {
                let now_low = member.hp_pct < self.cfg.low_hp_threshold;
                let latched = self
                    .party_low_hp_latched
                    .get(&member.id)
                    .copied()
                    .unwrap_or(false);
                if now_low && !latched {
                    out.push(AgentEvent::PartyMemberLowHp {
                        id: member.id,
                        pct: member.hp_pct,
                    });
                    self.party_low_hp_latched.insert(member.id, true);
                } else if !now_low && latched {
                    self.party_low_hp_latched.insert(member.id, false);
                }
            }
            _ => {}
        }
        out
    }

    pub fn handle_command(&mut self, cmd: AgentCommand) -> CommandRouting {
        if let Some(field) = cmd.non_finite_field() {
            return CommandRouting {
                forward: None,
                derived_events: vec![non_finite_rejection(field)],
            };
        }
        match cmd {
            AgentCommand::Follow {
                target_id,
                distance,
            } => {
                // A refused /follow leaves an earlier follow running.
                if self.follow_refused(target_id) {
                    return CommandRouting {
                        forward: None,
                        derived_events: vec![AgentEvent::ChatLine {
                            line: self.follow_refused_line(),
                        }],
                    };
                }
                self.goal = Goal::Following {
                    target_id,
                    distance,
                };
                self.follow_leader_seen = self.entity_target_info(target_id).is_some();
                CommandRouting::absorbed_with_goal(snapshot_goal(&self.goal))
            }
            // The reference ignores an engage between the player's killing blow
            // and battle end, and one of its two runs printed this line
            // (docs/battle-end-reengage-hold-implement-e757-w128-20261220.json).
            AgentCommand::Engage { .. } if self.battle_end_hold.is_some() => CommandRouting {
                forward: None,
                derived_events: vec![AgentEvent::ChatLine {
                    line: ChatLine {
                        spans: Vec::new(),
                        channel: ChatChannel::System,
                        sender: "<client>".into(),
                        text: "You must wait longer to perform that action.".into(),
                        server_ts: 0,
                        relation: None,
                        result: None,
                        battle: None,
                    },
                }],
            },
            AgentCommand::BattleStatusApplied { status } => {
                self.applied_status = Some(status);
                self.applied_engaged = status == ffxi_proto::decode::animation::ATTACK;
                if !self.applied_engaged {
                    self.battle_end_hold = None;
                }
                CommandRouting::default()
            }
            // The reference's handlers test the applied byte, which trails the server's
            // while an action holds the player. A refused request is dropped, not queued
            // (docs/action-wait-ranged-spark-cast-despawn-paired-survey-b64a-w147-20261228.json).
            AgentCommand::Heal { .. }
                if self
                    .applied_status
                    .is_some_and(|status| !rest_send_gate::camp_admitted_at(status)) =>
            {
                CommandRouting::default()
            }
            AgentCommand::Sit { .. }
                if self
                    .applied_status
                    .is_some_and(|status| !rest_send_gate::sit_admitted_at(status)) =>
            {
                CommandRouting::default()
            }
            AgentCommand::Engage { target_id } => {
                // Already engaged, the server treats the Attack as a
                // ChangeTarget (vendor/server/src/map/ai/ai_container.cpp
                // CAIContainer::Internal_Engage, the IsEngaged branch): the
                // weapon is out, the goal re-aims at once and the 0x058
                // re-aim confirms it. From any other goal the engage is a
                // request until the server answers.
                self.goal = if matches!(self.goal, Goal::Engaged { .. }) {
                    Goal::Engaged {
                        target_id,
                        attack_issued: false,
                    }
                } else {
                    self.engage_wait = Duration::ZERO;
                    Goal::Engaging {
                        target_id,
                        attack_issued: false,
                    }
                };
                CommandRouting::absorbed_with_goal(snapshot_goal(&self.goal))
            }
            AgentCommand::SetTargetLock { locked } => {
                self.target_locked = locked;
                CommandRouting::default()
            }
            AgentCommand::PathTo { x, y, z, force } => {
                let target = Vec3 { x, y, z };
                let waypoints = self.build_waypoints(target, force);
                if waypoints.is_empty() {
                    return CommandRouting {
                        forward: None,
                        derived_events: vec![AgentEvent::ChatLine {
                            line: ChatLine::client_diagnostic(format!(
                                "pathto: no walkable route to ({x:.0}, {y:.0}, {z:.0}) — use //pathtoforce or //warp"
                            )),
                        }],
                    };
                }
                let summary = ChatLine::client_diagnostic(format!(
                    "pathto \u{2192} ({x:.0}, {y:.0}, {z:.0}): {} wp{}",
                    waypoints.len(),
                    if force { " [force]" } else { "" }
                ));
                self.goal = Goal::Pathing {
                    waypoints,
                    idx: 0,
                    clamp: !force,
                };
                CommandRouting {
                    forward: None,
                    derived_events: vec![
                        AgentEvent::ReactorGoalChanged {
                            goal: snapshot_goal(&self.goal),
                        },
                        AgentEvent::ChatLine { line: summary },
                    ],
                }
            }
            AgentCommand::Cancel => {
                // Disengage acts on the player, including after target removal
                // has ended the local goal before the server's stance clears.
                let disengage = matches!(self.goal, Goal::Engaged { .. } | Goal::Engaging { .. })
                    || self.state.self_server_status == ffxi_proto::decode::animation::ATTACK;
                self.goal = Goal::Idle;
                if disengage {
                    let target_id = self.state.char_id.unwrap_or(0);
                    let target_index = self
                        .entity_target_info(target_id)
                        .map(|(index, _, _)| index)
                        .unwrap_or(0);
                    return CommandRouting::forward_with_goal(
                        AgentCommand::Action {
                            target_id,
                            target_index,
                            kind: ActionKind::AttackOff,
                        },
                        snapshot_goal(&self.goal),
                    );
                }
                CommandRouting::absorbed_with_goal(snapshot_goal(&self.goal))
            }
            AgentCommand::BankWhenFull {
                threshold,
                mog_house_zoneline,
            } => {
                self.goal = Goal::Banking {
                    threshold,
                    mog_house_zoneline,
                };
                CommandRouting::absorbed_with_goal(snapshot_goal(&self.goal))
            }
            AgentCommand::GroundCorrection {
                zone_id,
                self_id,
                x,
                y,
                z,
                settled,
                ..
            } => {
                if self.state.zone_id != Some(zone_id) || self.state.char_id != Some(self_id) {
                    return CommandRouting::default();
                }
                if self.override_active() {
                    let ov = self.reactor_override.as_mut().unwrap();
                    if !ground_correction_matches(x, y, ov.target.x, ov.target.y) {
                        return CommandRouting::default();
                    }
                    ov.target.z = z;
                    // The override re-sends its target, which would undo the settle.
                    if let Some([to_x, to_y]) = settled {
                        (ov.target.x, ov.target.y) = (to_x, to_y);
                    }
                }
                CommandRouting::forward(cmd)
            }
            AgentCommand::Move { .. } => {
                if self.override_active() {
                    return CommandRouting::default();
                }

                if matches!(self.goal, Goal::Engaged { .. } | Goal::Engaging { .. }) {
                    return CommandRouting::forward(cmd);
                }

                let was_active = !matches!(self.goal, Goal::Idle);
                self.goal = Goal::Idle;
                if was_active {
                    CommandRouting::forward_with_goal(cmd, snapshot_goal(&self.goal))
                } else {
                    CommandRouting::forward(cmd)
                }
            }
            AgentCommand::SitChair { mode: 0, .. } => {
                // Seated: the reference sends the toggle again and ends the chair with a
                // mode 2 request about 3.8 s later (docs/action-shorthand-observations.json).
                self.chair_off =
                    ffxi_proto::decode::animation::chair_index(self.state.self_server_status)
                        .map(|_| CHAIR_OFF_DELAY);
                CommandRouting::forward(cmd)
            }
            AgentCommand::Snapshot => {
                let summary = crate::scene::SceneSummary::from_state(&self.state);
                CommandRouting {
                    forward: Some(AgentCommand::Snapshot),
                    derived_events: vec![AgentEvent::SceneSummary { text: summary.text }],
                }
            }
            AgentCommand::Entities {
                id,
                name,
                kind,
                max_distance,
            } => {
                let filter = crate::entity_query::EntityFilter {
                    id,
                    name,
                    kind,
                    max_distance,
                };
                CommandRouting {
                    forward: None,
                    derived_events: vec![AgentEvent::EntityList {
                        zone_id: self.state.zone_id,
                        entities: crate::entity_query::entity_list(&self.state, &filter),
                    }],
                }
            }
            AgentCommand::Fish => {
                let outs = self.fishing.start();
                self.route_fishing(outs)
            }
            AgentCommand::FishingInput { input } => {
                let outs = self.fishing.input(input);
                self.route_fishing(outs)
            }
            other => CommandRouting::forward(other),
        }
    }

    pub fn tick(&mut self) -> TickOutput {
        self.tick_elapsed(self.cfg.tick)
    }

    /// Advance fishing with measured elapsed time; movement retains its configured step policy.
    pub fn tick_elapsed(&mut self, elapsed: Duration) -> TickOutput {
        // A lost report must not hold engage for good.
        self.battle_end_hold = self
            .battle_end_hold
            .map(|held| held + elapsed)
            .filter(|held| *held < BATTLE_END_HOLD_LIMIT);
        let request = self.advance_zoneline_request(elapsed);
        let mut out = if let Some(out) = self.tick_override() {
            out
        } else {
            let mut out = self.tick_goal();
            if self.zoneline_request.is_none() {
                if let Some(line_id) = self.check_zoneline_trigger() {
                    self.zoneline_request = Some((line_id, ZONE_LINE_REQUEST_DELAY));
                    out.derived_events
                        .push(AgentEvent::ZoneLineEntered { line_id });
                }
            }
            out
        };
        out.commands.extend(request);
        out.commands.extend(self.advance_chair_off(elapsed));
        self.tick_fishing(&mut out, elapsed);
        out
    }

    /// The mode 2 request that ends a chair, once its wait is over.
    fn advance_chair_off(&mut self, elapsed: Duration) -> Option<AgentCommand> {
        let left = self.chair_off?;
        match left.checked_sub(elapsed).filter(|left| !left.is_zero()) {
            Some(left) => {
                self.chair_off = Some(left);
                None
            }
            None => {
                self.chair_off = None;
                Some(AgentCommand::SitChair { mode: 2, chair: 0 })
            }
        }
    }

    /// Advance the fishing mini-game machine and fold its outputs into this tick.
    fn tick_fishing(&mut self, out: &mut TickOutput, elapsed: Duration) {
        let outs = self.fishing.tick_elapsed(elapsed);
        let (cmds, events) = self.translate_fishing(outs);
        out.commands.append(&mut self.fishing_pending);
        out.commands.extend(cmds);
        out.derived_events.extend(events);
    }

    /// Convert the fishing machine's outputs into outgoing commands + published events,
    /// and emit a phase change whenever the machine's view phase moves.
    fn translate_fishing(&mut self, outs: Vec<FishingOut>) -> (Vec<AgentCommand>, Vec<AgentEvent>) {
        let mut cmds = Vec::new();
        let mut events = Vec::new();
        let self_id = self.state.char_id.unwrap_or(0);
        let self_idx = self
            .entity_target_info(self_id)
            .map(|(idx, _, _)| idx)
            .unwrap_or(0);
        for o in outs {
            match o {
                FishingOut::StartCast => cmds.push(AgentCommand::Action {
                    target_id: self_id,
                    target_index: self_idx,
                    kind: ActionKind::Fish,
                }),
                FishingOut::Request { mode, para, para2 } => {
                    cmds.push(AgentCommand::FishingRequest { mode, para, para2 })
                }
                FishingOut::FightStarted { fish } => {
                    events.push(AgentEvent::FishingFightStarted { params: fish })
                }
                FishingOut::Progress { fish_hp, arrow } => {
                    events.push(AgentEvent::FishingProgress { fish_hp, arrow })
                }
            }
        }
        let phase = self.fishing.phase();
        if phase != self.fishing_phase_pub {
            self.fishing_phase_pub = phase;
            events.push(AgentEvent::FishingPhaseChanged { phase });
        }
        (cmds, events)
    }

    /// Route a fishing machine output set through a single [`CommandRouting`] (forwarding
    /// the first command, queueing the rest for the next tick).
    fn route_fishing(&mut self, outs: Vec<FishingOut>) -> CommandRouting {
        let (mut cmds, derived_events) = self.translate_fishing(outs);
        let forward = (!cmds.is_empty()).then(|| cmds.remove(0));
        self.fishing_pending.extend(cmds);
        CommandRouting {
            forward,
            derived_events,
        }
    }

    /// A zone or session boundary ends the previous map connection's forced
    /// movement and fishing. Queued requests are dropped so nothing addressed to
    /// the old connection reaches the new one; the idle phase is published so
    /// presentation and input return to the world.
    fn revoke_session_bound_work(&mut self) -> Vec<AgentEvent> {
        self.reactor_override = None;
        self.zoneline_request = None;
        self.chair_off = None;
        self.fishing.abort();
        self.fishing_pending.clear();
        let (_, events) = self.translate_fishing(Vec::new());
        events
    }

    fn tick_override(&mut self) -> Option<TickOutput> {
        if !self.override_active() {
            return None;
        }
        let ov = self.reactor_override?;
        let cur = self.self_pos();
        let dist = horizontal_distance(cur, ov.target);

        let stepped = if dist <= self.cfg.max_step_per_tick {
            ov.target
        } else {
            step_point(cur, ov.target, self.cfg.max_step_per_tick)
        };
        Some(TickOutput {
            commands: vec![mk_move(stepped, ov.heading)],
            derived_events: Vec::new(),
        })
    }

    /// Counts down a crossed line's wait and returns its 0x05E request once the
    /// wait is over.
    fn advance_zoneline_request(&mut self, elapsed: Duration) -> Option<AgentCommand> {
        let (line_id, remaining) = self.zoneline_request.as_mut()?;
        *remaining = remaining.saturating_sub(elapsed);
        if !remaining.is_zero() {
            return None;
        }
        let line_id = *line_id;
        self.zoneline_request = None;
        Some(AgentCommand::RequestZoneChange { line_id })
    }

    /// The zone line the player has just entered, if any.
    fn check_zoneline_trigger(&mut self) -> Option<u32> {
        let zone_id = self.state.zone_id?;
        if self.zoneline_event_gate {
            return None;
        }
        let player = self.self_pos();
        // The check sweeps from last tick's position to this tick's. A
        // zone-in has no such predecessor (the old zone's coords would sweep
        // across the whole map), and a move that is not a walk is not swept,
        // so either degenerates to a point test for one tick.
        let point_test = std::mem::take(&mut self.zoneline_point_test);
        let prev = if self.needs_zone_seed || point_test {
            player
        } else {
            self.zoneline_prev_pos.unwrap_or(player)
        };
        self.zoneline_prev_pos = Some(player);

        // In the MH the zone id stays the city's: town zonelines would misfire
        // against origin-space coords; exit is menu-driven (zmrq) only.
        if self.in_mog_house() {
            self.zoneline_trigger_latched = None;
            return None;
        }

        let crossed = self.crossed_zoneline(zone_id, prev, player);
        if self.needs_zone_seed {
            self.zoneline_trigger_latched = crossed;
            self.needs_zone_seed = false;
            return None;
        }
        let was = self.zoneline_trigger_latched;
        self.zoneline_trigger_latched = crossed;
        match (was, crossed) {
            (None, Some(line_id)) => Some(line_id),
            (Some(prev), Some(line_id)) if prev != line_id => Some(line_id),
            _ => None,
        }
    }

    /// The zone line a `prev` → `cur` step trips, if any. The retail DAT's RID
    /// rects are the authority; the LSB scrape is only consulted when no install
    /// is configured, and then only as a point test, since its boxes have no
    /// vertical extent to sweep through.
    /// That retail uses these rects as the authority is unverified.
    fn crossed_zoneline(&mut self, zone_id: u16, prev: Vec3, cur: Vec3) -> Option<u32> {
        let rects = self.ensure_zoneline_rects_loaded(zone_id);
        if !rects.is_empty() {
            let (from, to) = (to_native(prev), to_native(cur));
            return rects
                .iter()
                .find(|r: &&ffxi_dat::zone_interaction::ZoneInteraction| r.crossed_by(from, to))
                .map(|r| r.rect_id());
        }
        ffxi_zone::zone_lines_for(zone_id)
            .iter()
            .find(|line| is_inside_lsb_trigger_box(cur, line))
            .map(|line| line.line_id)
    }

    /// Per-zone lazy cache of the DAT zone-line trigger rects, loaded the same
    /// way [`Self::ensure_nav_loaded`] loads nav data. Empty when no DAT root is
    /// configured (callers fall back to the LSB-scraped box).
    fn ensure_zoneline_rects_loaded(
        &mut self,
        zone_id: u16,
    ) -> &[ffxi_dat::zone_interaction::ZoneInteraction] {
        let cached = matches!(&self.zoneline_rect_cache, Some((z, _)) if *z == zone_id);
        if !cached {
            self.zoneline_rect_cache = Some((
                zone_id,
                load_zoneline_rects(self.dat_root.as_deref(), zone_id),
            ));
        }
        self.zoneline_rect_cache
            .as_ref()
            .map(|(_, rects)| rects.as_slice())
            .unwrap_or(&[])
    }

    /// The shared engage tick: drop a dead target, issue the Attack once,
    /// square up while locked.
    fn tick_engage(&mut self, target_id: u32, attack_issued: bool) -> TickOutput {
        let target_alive = self
            .state
            .entities
            .iter()
            .find(|e| e.id == target_id)
            .is_some_and(|e| e.hp_pct != Some(0));
        if !target_alive {
            self.goal = Goal::Idle;
            return TickOutput {
                commands: Vec::new(),
                derived_events: vec![AgentEvent::ReactorGoalChanged {
                    goal: snapshot_goal(&self.goal),
                }],
            };
        }
        let mut commands = Vec::new();
        if !attack_issued {
            if let Some((act_index, _, _)) = self.entity_target_info(target_id) {
                commands.push(AgentCommand::Action {
                    target_id,
                    target_index: act_index,
                    kind: ActionKind::Attack,
                });
                if let Goal::Engaged { attack_issued, .. } | Goal::Engaging { attack_issued, .. } =
                    &mut self.goal
                {
                    *attack_issued = true;
                }
            }
        }
        if self.target_locked {
            if let Some(m) = self.face_entity(target_id) {
                commands.push(m);
            }
        }
        TickOutput {
            commands,
            derived_events: Vec::new(),
        }
    }

    fn tick_goal(&mut self) -> TickOutput {
        match self.goal.clone() {
            Goal::Idle => TickOutput::default(),
            Goal::Following {
                target_id,
                distance,
            } => {
                // A holding lock keeps the follow goal and pursuit resumes once it lifts.
                let commands = if self.movement_lock().holds_in_place() {
                    Vec::new()
                } else {
                    self.step_toward_entity(target_id, distance)
                        .map(|m| vec![m])
                        .unwrap_or_default()
                };
                TickOutput {
                    commands,
                    derived_events: Vec::new(),
                }
            }
            Goal::Engaging {
                target_id,
                attack_issued,
            } => {
                if attack_issued {
                    self.engage_wait += self.cfg.tick;
                    if self.engage_wait >= ENGAGE_ACCEPT_TIMEOUT {
                        self.goal = Goal::Idle;
                        return TickOutput {
                            commands: Vec::new(),
                            derived_events: vec![AgentEvent::ReactorGoalChanged {
                                goal: snapshot_goal(&self.goal),
                            }],
                        };
                    }
                }
                self.tick_engage(target_id, attack_issued)
            }
            Goal::Engaged {
                target_id,
                attack_issued,
            } => self.tick_engage(target_id, attack_issued),
            Goal::Pathing {
                waypoints,
                idx,
                clamp,
            } => {
                if waypoints.get(idx).is_none() {
                    self.goal = Goal::Idle;
                    return TickOutput {
                        commands: Vec::new(),
                        derived_events: vec![AgentEvent::ReactorGoalChanged {
                            goal: snapshot_goal(&self.goal),
                        }],
                    };
                }
                let step = self.effective_step_per_tick();
                if step <= 0.0 {
                    return TickOutput {
                        commands: Vec::new(),
                        derived_events: Vec::new(),
                    };
                }

                let start_pos = self.self_pos();
                let mut cur = start_pos;
                let mut budget = step;
                let mut idx_local = idx;

                let mut heading = 0u8;
                let mut path_done = false;
                loop {
                    let Some(wp) = waypoints.get(idx_local).copied() else {
                        path_done = true;
                        break;
                    };
                    heading = heading_toward(cur, wp);
                    let dist = horizontal_distance(cur, wp);
                    if dist <= budget {
                        cur = wp;
                        budget -= dist;
                        idx_local += 1;
                        if budget <= 0.0 {
                            break;
                        }
                    } else {
                        cur = step_point(cur, wp, budget);
                        break;
                    }
                }

                let on_final_segment = path_done || idx_local + 1 >= waypoints.len();
                if clamp && !on_final_segment {
                    if let Some((_, nav)) = self.nav_cache.as_ref() {
                        let from = glam::Vec3::new(start_pos.x, start_pos.y, start_pos.z);
                        let to = glam::Vec3::new(cur.x, cur.y, cur.z);
                        if let Some(slid) = nav.slide_along(from, to) {
                            cur = Vec3 {
                                x: slid.x,
                                y: slid.y,
                                z: slid.z,
                            };
                        }
                    }
                }

                let mut derived_events = Vec::new();
                if path_done {
                    self.goal = Goal::Idle;
                    derived_events.push(AgentEvent::ReactorGoalChanged {
                        goal: snapshot_goal(&self.goal),
                    });
                } else if idx_local != idx {
                    if let Goal::Pathing { idx: ref mut i, .. } = self.goal {
                        *i = idx_local;
                    }

                    derived_events.push(AgentEvent::ReactorGoalChanged {
                        goal: snapshot_goal(&self.goal),
                    });
                }

                TickOutput {
                    commands: vec![mk_move(cur, heading)],
                    derived_events,
                }
            }
            Goal::Banking {
                threshold,
                mog_house_zoneline,
            } => {
                if !self.state.inventory.all_loaded {
                    return TickOutput::default();
                }
                let any_full = FIELD_BAG_CONTAINERS.iter().any(|id| {
                    self.state
                        .inventory
                        .containers
                        .get(id)
                        .map(|c| c.slots.len() as u8 >= threshold)
                        .unwrap_or(false)
                });
                if !any_full {
                    return TickOutput::default();
                }

                self.goal = Goal::Idle;
                TickOutput {
                    commands: vec![AgentCommand::RequestZoneChange {
                        line_id: mog_house_zoneline,
                    }],
                    derived_events: vec![AgentEvent::ReactorGoalChanged {
                        goal: snapshot_goal(&self.goal),
                    }],
                }
            }
        }
    }

    fn self_pos(&self) -> Vec3 {
        self.state
            .self_position()
            .map(|p| p.pos)
            .unwrap_or_default()
    }

    /// Ends /follow when the leader leaves the entity list. A same-zone jump of
    /// the leader that keeps it published does not end it: the reference kept
    /// following warps up to 49.5 yalms and cancelled at 50, where the server
    /// stops publishing the leader (docs/follow-cancel-observation-20261214.md).
    /// A listed leader that [`Self::follow_refused`] refuses ends it too.
    fn check_follow_cancel(&mut self) -> Vec<AgentEvent> {
        let Goal::Following { target_id, .. } = self.goal else {
            self.follow_leader_seen = false;
            return Vec::new();
        };
        let published = self.entity_target_info(target_id).is_some();
        let cancel = (self.follow_leader_seen && !published) || self.follow_refused(target_id);
        if published {
            self.follow_leader_seen = true;
        }
        if !cancel {
            return Vec::new();
        }
        self.goal = Goal::Idle;
        self.follow_leader_seen = false;
        vec![
            AgentEvent::ReactorGoalChanged {
                goal: snapshot_goal(&self.goal),
            },
            AgentEvent::ChatLine {
                line: ChatLine::plain(
                    ChatChannel::GameMessage {
                        log_mode: Some(FOLLOW_CANCEL_LOG_MODE),
                    },
                    "",
                    "Follow canceled.",
                ),
            },
        ]
    }

    /// An actor the entity list does not hold is not refused.
    fn follow_refused(&self, target_id: u32) -> bool {
        self.state
            .entities
            .iter()
            .find(|e| e.id == target_id)
            .is_some_and(|e| {
                crate::wire_translate::entity_to_wire_in(&self.state, e).follow_refused()
            })
    }

    fn follow_refused_line(&self) -> ChatLine {
        use ffxi_dat::menu_text::{MenuTextTable, ERROR_FOLLOW_REFUSED, ERROR_MESSAGE_FILE_ID};
        let text = self
            .dat_root
            .as_deref()
            .and_then(|root| {
                MenuTextTable::open_from_root(root, ERROR_MESSAGE_FILE_ID)
                    .get(ERROR_FOLLOW_REFUSED)
                    .filter(|text| !text.is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| FOLLOW_REFUSED_FALLBACK.to_string());
        ChatLine::plain(
            ChatChannel::GameMessage {
                log_mode: Some(FOLLOW_REFUSED_LOG_MODE),
            },
            "",
            text,
        )
    }

    fn entity_target_info(&self, target_id: u32) -> Option<(u16, Vec3, EntityKind)> {
        self.state
            .entities
            .iter()
            .find(|e| e.id == target_id)
            .map(|e| (e.act_index, e.pos, e.kind))
    }

    fn step_toward_entity(&self, target_id: u32, min_hold: f32) -> Option<AgentCommand> {
        let (_, target_pos, target_kind) = self.entity_target_info(target_id)?;
        let hold =
            min_hold.max(model_radius(EntityKind::Pc) + model_radius(target_kind) + CONTACT_GAP);
        let cur = self.self_pos();
        let dist = horizontal_distance(cur, target_pos);
        if dist <= hold {
            return None;
        }
        let step = self.effective_step_per_tick();
        if step <= 0.0 {
            return None;
        }
        let step_size = (dist - hold).min(step);
        let stepped = step_point(cur, target_pos, step_size);
        Some(mk_move(stepped, heading_toward(cur, target_pos)))
    }

    /// The status-effect movement lock from the player's published icons.
    fn movement_lock(&self) -> kuluu_snapshot::movement_lock::MovementLock {
        kuluu_snapshot::movement_lock::MovementLock::from_effects(&self.state.status_icons)
            .with_server_freeze(self.state.self_frozen)
    }

    fn effective_step_per_tick(&self) -> f32 {
        let Some(pos) = self.state.self_position() else {
            return self.cfg.max_step_per_tick;
        };
        self.cfg.max_step_per_tick
            * crate::state::move_speed_ratio(pos.speed, self.state.self_mounted())
    }

    fn face_entity(&self, target_id: u32) -> Option<AgentCommand> {
        let (_, target_pos, _) = self.entity_target_info(target_id)?;
        let cur = self.self_pos();
        Some(mk_move(cur, heading_toward(cur, target_pos)))
    }
}

/// Every zone-line trigger the zone DAT declares: retail's own volumes, which
/// `RidManager::InitZonelines` (research/XIClient/src/XIClient/source/World/Zone/Triggers/RidManager.cpp
/// RidManager::InitZonelines) selects the same way — `z`-prefixed with a
/// non-zero dest fourcc.
/// Partial contract: docs/reference-citation-protocol-session-contracts.json.
fn load_zoneline_rects(
    root: Option<&ffxi_dat::DatRoot>,
    zone_id: u16,
) -> Vec<ffxi_dat::zone_interaction::ZoneInteraction> {
    let Some(root) = root else {
        return Vec::new();
    };
    let Some(file_id) = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone_id) else {
        return Vec::new();
    };
    let Ok(loc) = root.resolve(file_id) else {
        return Vec::new();
    };
    let Ok(bytes) = std::fs::read(loc.path_under(root)) else {
        return Vec::new();
    };
    match ffxi_dat::zone_interaction::from_dat(&bytes) {
        Ok(all) => {
            let rects: Vec<_> = all.into_iter().filter(|i| i.is_zone_line()).collect();
            for r in &rects {
                if r.orientation[0] != 0.0 || r.orientation[2] != 0.0 {
                    tracing::warn!(
                        zone_id,
                        rect_id = r.rect_id(),
                        orientation = ?r.orientation,
                        "zone-line rect has non-yaw Euler angles; the trigger volume is yaw-only"
                    );
                }
            }
            tracing::debug!(
                zone_id,
                count = rects.len(),
                "zone-line trigger rects loaded from DAT"
            );
            rects
        }
        Err(e) => {
            tracing::warn!(zone_id, error = %e, "RID parse failed; zone-line triggers fall back to the LSB scrape");
            Vec::new()
        }
    }
}

/// State `Vec3` axes are (x, ground z, vertical y) — the GP_SERV_POS_HEAD wire
/// order — while RID rects are FFXI-native (x, y, z) with y vertical.
fn to_native(p: Vec3) -> [f32; 3] {
    [p.x, p.z, p.y]
}

/// The LSB-scraped fallback box, used only when no retail install is configured.
/// Unverified lead (untracked note 2026-09-18-zone-line-crossing.md): it is not
/// the volume the reference tests. `zone.yaml`'s `at[3]` is the arrival facing
/// at the destination rather than the rect's yaw, and its 2-component `scale`
/// undersizes the real gate and carries no vertical extent at all.
fn is_inside_lsb_trigger_box(player: Vec3, line: &ffxi_zone::ZoneLine) -> bool {
    let dx = player.x - line.from_pos[0];
    let dy = player.y - line.from_pos[1];
    let cos_r = line.rotation.cos();
    let sin_r = line.rotation.sin();

    let local_x = dx * cos_r + dy * sin_r;
    let local_y = -dx * sin_r + dy * cos_r;
    local_x.abs() <= line.scale_x / 2.0 && local_y.abs() <= line.scale_z / 2.0
}

fn horizontal_distance(a: Vec3, b: Vec3) -> f32 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    (dx * dx + dy * dy).sqrt()
}

fn step_point(from: Vec3, to: Vec3, step_size: f32) -> Vec3 {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist <= 1e-3 || step_size >= dist {
        return to;
    }
    let f = step_size / dist;
    // Height interpolates toward the destination rather than freezing at
    // `from.z`: holding it drags a stale height across every /follow, engage
    // approach and override step, which is the reactor half of the wire-z wedge
    // (kuluu-mo4q). The async runtime has no MZB collision (kuluu-render is
    // native-window only), so the destination's height is the best estimate
    // here; `recover_self_ground_system` is the authority whenever the viewer
    // has the zone's floor loaded.
    Vec3 {
        x: from.x + dx * f,
        y: from.y + dy * f,
        z: from.z + (to.z - from.z) * f,
    }
}

fn heading_toward(from: Vec3, to: Vec3) -> u8 {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    if dx.abs() < 1e-3 && dy.abs() < 1e-3 {
        return 0;
    }
    let radians = dy.atan2(dx);
    let raw = radians * -(128.0 / std::f32::consts::PI);

    (raw.round() as i32).rem_euclid(256) as u8
}

fn mk_move(pos: Vec3, heading: u8) -> AgentCommand {
    AgentCommand::Move {
        x: pos.x,
        y: pos.y,
        z: pos.z,
        heading,
    }
}

fn detour_navmesh_path(zone_id: u16) -> Option<PathBuf> {
    let base = if let Ok(custom) = std::env::var("FFXI_NAVMESH_DIR") {
        PathBuf::from(custom)
    } else {
        let cwd = std::env::current_dir().ok()?;
        find_navmesh_dir(&cwd)?
    };
    if let Some(name) = ffxi_zone::zone_name(zone_id) {
        let by_name = base.join(format!("{name}.nav"));
        if by_name.exists() {
            return Some(by_name);
        }
    }
    let by_id = base.join(format!("{zone_id}.nav"));
    if by_id.exists() {
        return Some(by_id);
    }

    Some(by_id)
}

fn find_navmesh_dir(start: &std::path::Path) -> Option<PathBuf> {
    for ancestor in start.ancestors() {
        for sib in ["vendor/server/navmeshes", "research/Phoenix/navmeshes"] {
            let candidate = ancestor.join(sib);
            if candidate.is_dir() {
                return Some(candidate);
            }
        }
    }
    None
}

fn heightmap_png_path(zone_id: u16) -> Option<PathBuf> {
    let base = std::env::var("XDG_CONFIG_HOME")
        .ok()
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(|h| PathBuf::from(h).join(".config"))
        })?;
    Some(
        base.join("kuluu-mcp")
            .join("heightmaps")
            .join(format!("{zone_id}.png")),
    )
}

fn default_load_navmesh(zone_id: u16) -> Option<LoadedNav> {
    if zone_id == 0 {
        return None;
    }

    if let Some(detour_path) = detour_navmesh_path(zone_id) {
        if detour_path.exists() {
            match RecastNavMesh::from_path(&detour_path) {
                Ok(nav) => {
                    tracing::info!(
                        zone_id,
                        path = %detour_path.display(),
                        "navmesh loaded (local Detour)"
                    );
                    return Some(LoadedNav::Recast(nav));
                }
                Err(e) => {
                    tracing::warn!(
                        zone_id,
                        path = %detour_path.display(),
                        error = %e,
                        "local Detour .nav rejected; trying upstream"
                    );
                }
            }
        }
    }

    match RecastNavMesh::for_zone(zone_id) {
        Ok(nav) => {
            tracing::info!(zone_id, "navmesh loaded (xiNavmeshes upstream)");
            return Some(LoadedNav::Recast(nav));
        }
        Err(ffxi_nav_recast::LoadError::NotAvailable(_)) => {
            tracing::debug!(zone_id, "no xiNavmeshes navmesh upstream; trying PNG");
        }
        Err(e) => {
            tracing::warn!(
                zone_id,
                error = %e,
                "xiNavmeshes load failed; trying PNG fallback"
            );
        }
    }

    let png = heightmap_png_path(zone_id)?;
    if !png.exists() {
        return None;
    }
    match GridNav::from_png(&png, 128, glam::Vec2::ZERO, 1.0) {
        Ok(nav) => {
            tracing::info!(
                zone_id,
                path = %png.display(),
                "navmesh loaded (PNG fallback)"
            );
            Some(LoadedNav::Grid(nav))
        }
        Err(e) => {
            tracing::warn!(
                zone_id,
                path = %png.display(),
                error = %e,
                "navmesh PNG load failed — straight-lining"
            );
            None
        }
    }
}

pub async fn run(
    cfg: crate::session::Config,
    mut external_cmd_rx: mpsc::Receiver<AgentCommand>,
    event_tx: EventSender,
    reactor_cfg: ReactorConfig,
) -> Result<()> {
    let (internal_cmd_tx, internal_cmd_rx) = mpsc::channel(64);
    let mut event_rx = event_tx.subscribe();
    let session_event_tx = event_tx.clone();
    let dat_root = cfg.dat_root.clone();
    let mut session_handle =
        tokio::spawn(
            async move { crate::session::run(cfg, internal_cmd_rx, session_event_tx).await },
        );

    let mut reactor = Reactor::new(reactor_cfg);
    reactor.set_dat_root(dat_root);
    let mut tick = tokio::time::interval(reactor_cfg.tick);
    tick.tick().await;
    let mut last_fishing_tick = tokio::time::Instant::now();

    let result = loop {
        tokio::select! {
            biased;
            res = &mut session_handle => {
                break res.map_err(|e| anyhow::anyhow!("session task: {e}")).and_then(|r| r);
            }
            cmd = external_cmd_rx.recv() => match cmd {
                None => {
                    drop(internal_cmd_tx);
                    break (&mut session_handle).await
                        .map_err(|e| anyhow::anyhow!("session task: {e}"))
                        .and_then(|r| r);
                }
                Some(cmd) => {
                    let routing = reactor.handle_command(cmd);
                    for ev in routing.derived_events {
                        let _ = event_tx.send(ev);
                    }
                    if let Some(forward) = routing.forward {
                        if internal_cmd_tx.send(forward).await.is_err() {

                            break (&mut session_handle).await
                                .map_err(|e| anyhow::anyhow!("session task: {e}"))
                                .and_then(|r| r);
                        }
                    }
                }
            },
            ev = event_rx.recv() => match ev {
                Ok(ev) => {
                    for derived in reactor.observe_event(&ev) {
                        let _ = event_tx.send(derived);
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {  }
                Err(broadcast::error::RecvError::Closed) => {
                    break (&mut session_handle).await
                        .map_err(|e| anyhow::anyhow!("session task: {e}"))
                        .and_then(|r| r);
                }
            },
            _ = tick.tick() => {

                let tick_started = std::time::Instant::now();
                let now = tokio::time::Instant::now();
                let elapsed = now.duration_since(last_fishing_tick);
                last_fishing_tick = now;
                let TickOutput { commands, derived_events } = reactor.tick_elapsed(elapsed);
                let cmds_emitted = commands.len();
                for ev in derived_events {
                    let _ = event_tx.send(ev);
                }
                for cmd in commands {
                    if internal_cmd_tx.send(cmd).await.is_err() { break; }
                }
                tracing::trace!(
                    target: "kuluu_session::reactor",
                    elapsed_us = tick_started.elapsed().as_micros() as u64,
                    cmds_emitted,
                    "reactor.tick"
                );
            }
        }
    };

    result
}

#[cfg(test)]
mod tests;
