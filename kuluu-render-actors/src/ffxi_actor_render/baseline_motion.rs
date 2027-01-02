//! Baseline request provider: each pose selection change becomes one named motion request on the
//! prepared queue. Routing follows docs/named-motion-request-observations.json and
//! docs/named-motion-source-observations.json. The queue then owns blending, loop counting and
//! completion; nothing registers into the native coordinator.

use super::*;
use ffxi_actor::motion_queue::{
    MotionNodeId, MotionNodeState, MotionQueue, MotionRole, MotionStart,
};
use ffxi_actor::named_motion::{
    route_named_motion, MotionDirectory, MotionResource, MotionSource, NamedMotionPolicy,
    NamedMotionRequest, NamedMotionSources,
};

/// What the provider last asked the queue for, and the resources it asks from.
#[derive(Default)]
pub(super) struct BaselineMotion {
    /// The selection the queue holds: its id and whether the battle set joined the lookup.
    pub(super) requested: Option<(DatId, bool)>,
    /// Whether that request left out the waist role. A selection that keeps its clip but loses
    /// the gate asks again, so the waist takes the clip.
    waist_gated: bool,
    /// The nodes the last request registered, one for each role it resolved.
    nodes: Vec<MotionNodeId>,
    /// Whether the held selection is an idle loop that a hit reaction may replace.
    idle: bool,
    own: Option<ResourceSet>,
    battle: Option<ResourceSet>,
}

/// One clip set as queue resources. `from` keeps the set it was built from, so a replaced set
/// rebuilds its resources.
struct ResourceSet {
    from: Arc<Vec<SkeletonAnimation>>,
    resources: Vec<MotionResource>,
}

impl ResourceSet {
    fn refresh(slot: &mut Option<Self>, clips: &Arc<Vec<SkeletonAnimation>>) {
        if slot
            .as_ref()
            .is_none_or(|set| !Arc::ptr_eq(&set.from, clips))
        {
            *slot = Some(Self {
                from: Arc::clone(clips),
                resources: motion_resources(clips),
            });
        }
    }
}

/// A clip's role is its id's final digit, as the original resolver derives it for requested
/// roles below five. A name ending in a space, such as `idl `, plays on role 0
/// (docs/actor-prop-lantern-paired-observations-implement-1462-w27-20261222.json). Such clips
/// follow the digit clips, so a digit clip of the same name keeps its role. A clip with any
/// other final character is not a queue resource.
fn motion_resources(clips: &[SkeletonAnimation]) -> Vec<MotionResource> {
    let digit_roles = clips
        .iter()
        .filter_map(|clip| Some((clip, clip.id.final_digit()? as usize)));
    let space_roles = clips
        .iter()
        .filter(|clip| clip.id.final_char() == ' ')
        .map(|clip| (clip, 0));
    digit_roles
        .chain(space_roles)
        .filter_map(|(clip, role)| {
            let role = MotionRole::try_from(role).ok()?;
            Some(MotionResource {
                clip: Arc::new(clip.clone()),
                role,
            })
        })
        .collect()
}

/// The resources of `set` that play on the body role.
fn body_resources(set: &[MotionResource]) -> Vec<MotionResource> {
    set.iter()
        .filter(|resource| resource.role.index() == 0)
        .map(|resource| MotionResource {
            clip: Arc::clone(&resource.clip),
            role: resource.role,
        })
        .collect()
}

fn source(resources: &[MotionResource]) -> [MotionDirectory<'_>; 1] {
    [MotionDirectory { resources }]
}

/// The clip rate a selection plays at. As on the native path, the wire's AnimationSpeed
/// (`ActorAnimInputs::playback_rate`) scales only a winning non-idle locomotion clip. Whether the
/// original request carries it as clip speed is not observed yet. A rest or sit clip plays one pass
/// in its stage's time: the reference plays the 14 keys of Hume M's `rx1?` in 93 units
/// (docs/clip-handover-blend-static-implement-084c-w346-20261224.json `also_seen`). A ridden
/// mount scales its idle and gait clips by `mount_clip_rate`
/// (docs/charts/movement-mount-clip-rate.md).
pub(super) fn selection_speed(
    selection: &MotionSelection,
    inputs: &ActorAnimInputs,
    animations: &[SkeletonAnimation],
    mount_clip_rate: f32,
) -> f32 {
    if matches!(selection.tier, PoseTier::Rest) {
        let fitted = selection
            .stage
            .and_then(|stage| stage.fitted_rate(animations));
        fitted.unwrap_or(1.0)
    } else if matches!(selection.tier, PoseTier::Locomotion) {
        let gait = if selection.is_idle {
            1.0
        } else {
            inputs.playback_rate
        };
        gait * mount_clip_rate
    } else {
        1.0
    }
}

/// The blend of a base pick (idle, walk, run, battle stance) over clips that still play, in queue
/// units of 1/60 s. PCs and NPCs share it
/// (docs/clip-handover-blend-static-implement-084c-w346-20261224.json `rule`).
const BASE_PICK_BLEND: f32 = 16.0;

/// The slots a played-out clip counts on for a base pick: the legs and the upper body. Whether the
/// waist slot counts too is not observed; the recorded traces hold no clip on it.
const PLAYED_OUT_SLOTS: usize = 2;

/// Whether a clip has played its last loop. A clip on its last loop counts as played out on the
/// frame its window ends, also when the queue still has a step of it to play.
fn played_out(node: &MotionNodeState, one_pass_ended: bool) -> bool {
    node.remaining_loops < 0 || (one_pass_ended && node.remaining_loops == 1)
}

/// Whether a base pick of `clip` over a playing clip starts in phase with it. A corpse pose starts
/// on its first key, as the `dead` routine stage it stands in for does. The jump exclusion comes
/// from a static reading and no trace covers it. It has no effect here today: a jump plays as an
/// action.
fn starts_in_phase(clip: DatId) -> bool {
    clip != actor_state::corpse_pose_id() && !clip.as_str().starts_with("jmp")
}

/// The blend a base pick of `clip` comes in over, and where it starts. Once a slot has played its
/// clip out, the pick starts on its first key over the larger transition-out of the slots, where 0
/// is a cut. Over playing clips it takes [`BASE_PICK_BLEND`] and the phase of the clip it replaces.
/// `window_ended_from` is the first slot whose one-pass window ran out this frame.
fn base_pick_blend(
    queue: &MotionQueue,
    clip: DatId,
    window_ended_from: Option<usize>,
) -> (f32, MotionStart) {
    let newest: Vec<_> = (0..PLAYED_OUT_SLOTS)
        .filter_map(|slot| {
            let role = MotionRole::try_from(slot).expect("body role");
            Some((slot, queue.nodes(role).last()?))
        })
        .collect();
    let first_key = MotionStart::KeyClock(0.0);
    let window_ended = |slot: usize| window_ended_from.is_some_and(|first| slot >= first);
    if newest
        .iter()
        .any(|(slot, node)| played_out(node, window_ended(*slot)))
    {
        let outgoing = newest.iter().map(|(_, node)| node.outgoing_duration);
        (outgoing.fold(0.0, f32::max), first_key)
    } else if starts_in_phase(clip) {
        (BASE_PICK_BLEND, MotionStart::Aligned)
    } else {
        (BASE_PICK_BLEND, first_key)
    }
}

/// The named request for one selection. A pose that a routine's Motion stage asks for blends in
/// and out over the times that stage authors
/// (docs/clip-handover-blend-static-implement-084c-w346-20261224.json `rule.stage_in`), and an
/// action's stage also sets its clip rate. The caller sets the blend and start of a base pick
/// ([`base_pick_blend`]); every other selection keeps the request defaults, because the original
/// application's durations for them are not observed yet. One-shot selections play a
/// single finite pass and hold on completion; loops request zero, the queue's endless count.
pub(super) fn selection_request(
    selection: &MotionSelection,
    action: Option<&ActionPlayback>,
    speed: f32,
) -> NamedMotionRequest {
    let mut request = NamedMotionRequest::new(selection.id);
    request.loops = selection
        .finite_loops(action)
        .map_or(0, |loops| loops.min(i8::MAX as u32) as i32);
    request.speed = speed;
    if let Some(action) = action {
        // An action counts skeleton frames; the queue counts the routine units a stage authors.
        let units = kuluu_render_core::frame_clock::SKELETON_FRAME_DIVISOR;
        request.incoming_duration = action.transition_in.max(0.0) * units;
        request.outgoing_duration = action.transition_out.max(0.0) * units;
        request.clip_range = action.clip_range;
        if let Some(rate) = action.authored_rate {
            request.speed = rate;
        }
    } else if let Some(stage) = selection.stage {
        request.incoming_duration = stage.blend.incoming.routine_units();
        request.outgoing_duration = stage.blend.outgoing.routine_units();
    }
    request
}

/// Whether a selection's request leaves out the waist role (role 2). The reference closes it for
/// a routine's Motion stage on a non-PC actor in stance 1
/// ([`ffxi_actor::actor_state::SpecialPose::stance`]). Paired runs flipped it both ways between
/// stance 0 (open) and 1 (closed). Stances 2 and 3 stay open by a static read alone: the model
/// build of game 30261102_0 (0x1008f740) loads the NPC motion set for stance 1 only.
/// Idle and hold selections keep every role.
pub(super) fn waist_gated_selection(
    selection: &MotionSelection,
    action: Option<&ActionPlayback>,
    stance_gates_waist: bool,
    stance: u8,
) -> bool {
    const NPC_MOTION_STANCE: u8 = 1;
    stance_gates_waist
        && stance == NPC_MOTION_STANCE
        && action.is_some()
        && matches!(selection.tier, PoseTier::Action)
}

/// Whether the actor's own set supplies only the body role. An actor on a weapon's battle set
/// plays its idle on the body alone: the battle sets ship no `idl?`, and the reference leaves the
/// upper body on its last clip (docs/base-pick-replay-implement-1462-w91-20261223.json). A turn at
/// rest plays its idle on both slots
/// (docs/engage-turn-slot-1-rule-implement-084c-w721-20261226.json).
fn plays_body_only(selection: &MotionSelection, has_battle_set: bool) -> bool {
    selection.in_battle && has_battle_set && selection.id == DatId::from_str("idl?")
}

/// Empties the upper-body and waist slots of a one-shot that has played out over a held gait or
/// stance.
/// The queue keeps a completed body node until a request covers the body, and an upper-body clip
/// that completes after the gait was asked for would hold its last frame until the next gait
/// change. The reference empties the slot when the clip ends
/// (docs/npc-drawn-point-implement-b978-w35-20261222.json `swing_while_running.remaining`).
fn drop_played_out_layers(queue: &mut MotionQueue, gait_nodes: &[MotionNodeId]) {
    for index in 1..3 {
        let role = MotionRole::try_from(index).expect("body role");
        let played_out = queue
            .nodes(role)
            .last()
            .is_some_and(|node| node.remaining_loops < 0 && !gait_nodes.contains(&node.id));
        if played_out {
            queue.clear_role(role);
        }
    }
}

/// Steps the selection state and, on a selection change, routes the new pose into the prepared
/// queue. Runs before the queue is prepared, so the request takes effect this frame.
pub(super) fn request_baseline_motion(
    actor: &mut FfxiRenderActor,
    elapsed_frames: f32,
    animation_locked: bool,
    name: Option<&str>,
) {
    let selection = select_motion(actor, elapsed_frames, animation_locked, name);
    step_weapon_holds(actor, elapsed_frames);
    if selection.holds_base_pick {
        return;
    }
    let action = actor
        .action
        .as_ref()
        .filter(|action| action.clip_id == selection.id);
    let speed = selection_speed(
        &selection,
        &actor.inputs,
        &actor.animations,
        actor.mount_clip_rate,
    );
    // An action's authored rate holds on every frame, not only on the frame it is asked for.
    let paced = action
        .and_then(|action| action.authored_rate)
        .unwrap_or(speed);
    let key = (selection.id, selection.use_battle);
    let gated = actor.waist_role_closed
        || waist_gated_selection(
            &selection,
            action,
            actor.routine_stance_gates_waist,
            actor.inputs.special.stance,
        );
    let Some(prepared) = actor.prepared_motion.as_mut() else {
        return;
    };
    let hand_back = std::mem::take(&mut actor.event_hand_back)
        && matches!(selection.tier, PoseTier::Locomotion);
    let state = &mut actor.baseline_motion;
    // The event end picks the clip afresh, also when the name is the one the queue holds.
    if !hand_back && state.requested == Some(key) && state.waist_gated == gated {
        // A draw that ends on slot 1 keeps its last frame for the stance to blend from.
        if matches!(selection.tier, PoseTier::Locomotion)
            && !actor.engage_overlay_progress.shared_with_turn()
        {
            drop_played_out_layers(&mut prepared.queue, &state.nodes);
        }
        // A held gait keeps the rate its last pick set.
        if selection.holds_gait {
            return;
        }
        for &node in &state.nodes {
            // A swing held at death stops at its end; a finished pass keeps speed 0.
            if actor.death_holds_action {
                prepared.queue.end_after_current_loop(node);
                continue;
            }
            // A retired node has nothing left to pace.
            let _ = prepared.queue.set_speed(node, paced);
        }
        return;
    }
    let mut request = selection_request(&selection, action, speed);
    if action.is_none() && matches!(selection.tier, PoseTier::Locomotion) {
        let window_ended_from = selection
            .one_pass_ended
            .then_some(usize::from(selection.shared_draw_ended));
        (request.incoming_duration, request.start) =
            base_pick_blend(&prepared.queue, selection.id, window_ended_from);
    }
    // The event end blends over the outgoing clip even when that clip has played out
    // (docs/charts/movement-actor-first-pose.md#event-end-hand-back).
    if hand_back {
        request.incoming_duration = BASE_PICK_BLEND;
        request.start = if starts_in_phase(selection.id) {
            MotionStart::Aligned
        } else {
            MotionStart::KeyClock(0.0)
        };
        for &node in &state.nodes {
            prepared.queue.set_outgoing_duration(node, BASE_PICK_BLEND);
        }
    }
    // The queue counts in the routine units that stage 0x28 authors.
    if let Some(blend) = actor
        .action
        .is_none()
        .then(|| actor.idle_blend.take())
        .flatten()
    {
        request.incoming_duration = blend;
        request.start = MotionStart::KeyClock(0.0);
        for &node in &state.nodes {
            prepared.queue.set_outgoing_duration(node, blend);
        }
    }
    ResourceSet::refresh(&mut state.own, &actor.animations);
    ResourceSet::refresh(&mut state.battle, &actor.battle_clips);
    let mut action_resources = motion_resources(&actor.action_clips);
    let battle = state
        .battle
        .as_ref()
        .map_or(&[][..], |set| &set.resources[..]);
    let own = state.own.as_ref().map_or(&[][..], |set| &set.resources[..]);
    let battle_body: Vec<MotionResource>;
    let battle_directories = if selection.turn_over_draw {
        action_resources = body_resources(&action_resources);
        battle_body = body_resources(battle);
        source(&battle_body)
    } else {
        source(battle)
    };
    let action_directories = source(&action_resources);
    let own_body: Vec<MotionResource>;
    let own_directories =
        if selection.turn_over_draw || plays_body_only(&selection, !battle.is_empty()) {
            own_body = body_resources(own);
            source(&own_body)
        } else {
            source(own)
        };
    // Skill-DAT clips first, then the battle set while it is selected; the actor's own set
    // fills each role neither of them resolves.
    let mut locals = Vec::with_capacity(2);
    if !action_resources.is_empty() {
        locals.push(MotionSource {
            ready: true,
            directories: &action_directories,
        });
    }
    if selection.use_battle {
        locals.push(MotionSource {
            ready: true,
            directories: &battle_directories,
        });
    }
    let sources = NamedMotionSources {
        primary: None,
        locals: &locals,
        fallback: Some(MotionSource {
            ready: true,
            directories: &own_directories,
        }),
        explicit: None,
    };
    let policy = NamedMotionPolicy {
        waist_allowed: !gated,
        ..NamedMotionPolicy::default()
    };
    let outcome = route_named_motion(&mut prepared.queue, &request, &sources, policy);
    if !outcome.errors.is_empty() {
        tracing::warn!(
            world_id = actor.world_id,
            selected = %selection.id.as_str(),
            errors = ?outcome.errors,
            "baseline motion request rejected"
        );
    }
    // A selection no source resolves keeps the previous pose, and asks again next frame.
    if outcome.attempted_roles == 0 {
        actor.event_hand_back = hand_back;
        return;
    }
    state.requested = Some(key);
    state.waist_gated = gated;
    state.nodes = outcome.registered;
    state.idle = selection.is_idle && action.is_none();
    actor.current_clip = Some(key);
    if matches!(selection.tier, PoseTier::Locomotion) {
        actor.locomotion_starts = actor.locomotion_starts.wrapping_add(1);
    }
}

/// The share of a flinch clip that reaches the pose at reaction levels 0 to 3
/// (docs/melee-reaction-motion-20261217.json `strength`).
#[cfg(not(target_arch = "wasm32"))]
const FLINCH_LEVEL_STRENGTH: [f32; 4] = [0.0, 0.25, 0.5, 1.0];

/// What the victim of a reaction does when the hit lands. With the reaction kind it names one
/// clip family, and there is no fallback between families
/// (docs/charts/combat-flinch-clip-family.md).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReactionHit {
    /// Whether the victim's last update moved it.
    pub moving: bool,
    /// Whether the other actor of the stage is behind the victim's heading. A guard or parry
    /// does not read it.
    pub source_behind: bool,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq)]
enum ReactionKind {
    Flinch(ffxi_dat::scheduler::HitSide),
    Defend(ffxi_dat::scheduler::DefendMotion),
}

#[cfg(not(target_arch = "wasm32"))]
impl ReactionKind {
    fn family(self, hit: ReactionHit) -> &'static str {
        use ffxi_dat::scheduler::{DefendMotion, HitSide};
        match self {
            // A moving victim plays the front clip unless the stage itself authors the back.
            Self::Flinch(HitSide::Back) if hit.moving => "dbm?",
            Self::Flinch(_) if hit.moving => "dfm?",
            Self::Flinch(HitSide::Back) => "dbi?",
            Self::Flinch(HitSide::BySource) if hit.source_behind => "dbi?",
            Self::Flinch(_) => "dfi?",
            Self::Defend(DefendMotion::Guard) if hit.moving => "gdm?",
            Self::Defend(DefendMotion::Guard) => "gdi?",
            Self::Defend(DefendMotion::Parry) if hit.moving => "pym?",
            Self::Defend(DefendMotion::Parry) => "pyi?",
        }
    }

    /// The role the request overrides the clip's own with. A still guard or parry keeps the role
    /// of its clip's final digit.
    fn role(self, hit: ReactionHit) -> i32 {
        match self {
            Self::Defend(_) if !hit.moving => 0,
            _ => 5,
        }
    }
}

/// The clip family of a hit reaction and how it blends over the body.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReactionMotion {
    kind: ReactionKind,
    loops: u16,
    /// How far the clip moves the body pose, 0 to 1.
    strength: f32,
    /// Blend times in routine units.
    blend_in: f32,
    blend_out: f32,
}

#[cfg(not(target_arch = "wasm32"))]
impl ReactionMotion {
    /// A flinch at reaction level `level`. A stage too short to author a blend takes the
    /// level's own strength.
    pub fn flinch(
        level: u8,
        blend: Option<ffxi_dat::scheduler::FlinchBlend>,
        loops: u16,
        duration: f32,
    ) -> Self {
        let authored = blend.map_or(1.0, |blend| blend.strength);
        let level = usize::from(level).min(FLINCH_LEVEL_STRENGTH.len() - 1);
        Self {
            kind: ReactionKind::Flinch(blend.map_or_else(Default::default, |blend| blend.side)),
            loops,
            strength: (FLINCH_LEVEL_STRENGTH[level] * authored).clamp(0.0, 1.0),
            blend_in: blend.map_or(0.0, |blend| blend.blend_in.max(0.0)),
            blend_out: duration.max(0.0),
        }
    }

    /// A guard or parry pose. It does not read the reaction level.
    pub fn defend(loops: u16, pose: ffxi_dat::scheduler::DefendPose) -> Self {
        Self {
            kind: ReactionKind::Defend(pose.motion),
            loops,
            strength: 1.0,
            blend_in: pose.blend_in.max(0.0),
            blend_out: pose.animation_duration.max(0.0),
        }
    }
}

impl FfxiRenderActor {
    /// Reaction nodes retire on their own roles while the body selection continues.
    /// See docs/melee-reaction-motion-20261217.json.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn request_reaction(&mut self, hit: ReactionHit, motion: ReactionMotion) -> bool {
        let battle_open = !(self.server_search.npc_default_motion && !self.weapons_drawn());
        let Some(prepared) = self.prepared_motion.as_mut() else {
            return false;
        };
        let mut request = NamedMotionRequest::new(DatId::from_str(motion.kind.family(hit)));
        request.role = motion.kind.role(hit);
        request.loops = i32::from(motion.loops.max(1));
        request.influence = motion.strength;
        // The prepared queue advances in half frames, the same units as the stage duration.
        request.incoming_duration = motion.blend_in;
        request.outgoing_duration = motion.blend_out;
        let state = &mut self.baseline_motion;
        ResourceSet::refresh(&mut state.own, &self.animations);
        ResourceSet::refresh(&mut state.battle, &self.battle_clips);
        // A player-race actor without its battle files does not search its base file either,
        // although that file holds `dfm1` and `dbm1`.
        let directories = [&state.battle, &state.own].map(|set| MotionDirectory {
            resources: set
                .as_ref()
                .filter(|_| battle_open)
                .map_or(&[][..], |set| &set.resources[..]),
        });
        let sources = NamedMotionSources {
            primary: None,
            locals: &[],
            fallback: Some(MotionSource {
                ready: true,
                directories: &directories,
            }),
            explicit: None,
        };
        !route_named_motion(
            &mut prepared.queue,
            &request,
            &sources,
            NamedMotionPolicy::default(),
        )
        .registered
        .is_empty()
    }

    /// Whether the baseline provider holds an idle selection, its part of
    /// [`Self::is_pose_idle`]. A queued hit reaction does not ask for it.
    pub(super) fn baseline_pose_idle(&self) -> bool {
        self.baseline_motion.requested.is_some() && self.baseline_motion.idle
    }

    /// Whether the body node the baseline provider last requested has played its finite passes.
    /// None when no baseline request is active.
    pub fn baseline_body_completed(&self) -> Option<bool> {
        let queue = &self.prepared_motion.as_ref()?.queue;
        let body = MotionRole::try_from(0).expect("body role");
        let node = queue
            .nodes(body)
            .find(|node| self.baseline_motion.nodes.contains(&node.id))?;
        Some(node.remaining_loops < 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(name: &str) -> SkeletonAnimation {
        ffxi_dat::skel_anim::parse(DatId::from_str(name), &[])
    }

    fn roles(names: &[&str]) -> Vec<(String, usize)> {
        let clips: Vec<_> = names.iter().copied().map(clip).collect();
        motion_resources(&clips)
            .iter()
            .map(|r| (r.clip.id.as_str().to_owned(), r.role.index()))
            .collect()
    }

    #[test]
    fn a_name_ending_in_a_space_takes_role_zero_after_the_digit_clips() {
        assert_eq!(roles(&["idl "]), [("idl ".to_owned(), 0)]);
        assert_eq!(
            roles(&["ded ", "ded0", "wlk1"]),
            [
                ("ded0".to_owned(), 0),
                ("wlk1".to_owned(), 1),
                ("ded ".to_owned(), 0),
            ]
        );
    }

    #[test]
    fn a_corpse_pose_and_a_jump_start_on_their_first_key() {
        for (clip, in_phase) in [
            ("idl?", true),
            ("wlk?", true),
            ("btl?", true),
            ("cor?", false),
            ("jmp?", false),
        ] {
            assert_eq!(starts_in_phase(DatId::from_str(clip)), in_phase, "{clip}");
        }
    }

    #[test]
    fn other_final_characters_are_not_queue_resources() {
        assert!(roles(&["idl_", "idlb", "idl?"]).is_empty());
    }
}
