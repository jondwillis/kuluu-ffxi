//! Melee swing selection: the routine one BATTLE2 swing plays, and the one travel answer its two
//! consumers share.

use std::collections::HashMap;

use bevy::prelude::*;
use ffxi_actor::actor_state;
use ffxi_dat::datid::DatId;
use ffxi_dat::scheduler::{Scheduler, StageKind};

use kuluu_render_core::snapshot::EVENT_LOG_CAP;

pub mod follow_up_swing;

// research/xim Actor.kt displayAutoAttack: the swing routine is chosen by which limb struck - the
// standing form of it, which is also what a travelling attacker falls back to when its model does
// not carry the direction-of-travel variant `moving_swing_routine` names. No attacker-side crit
// swing exists on purpose: LSB flags the crit only in the VICTIM's result block
// (CBattleEntity::OnAttack sets info CriticalHit + hitDistortion Heavy from one bool;
// vendor/server/src/map/entities/battle_entity.cpp) and this `animation` field is limb-selected,
// never crit-selected - do not re-add a crit variant here.
pub fn swing_routine(animation: ffxi_proto::melee::AttackAnimation) -> Option<[u8; 4]> {
    use ffxi_proto::melee::AttackAnimation;
    Some(match animation {
        AttackAnimation::RightAttack => *b"ati0",
        AttackAnimation::LeftAttack => *b"bti0",
        AttackAnimation::RightKick => *b"cti0",
        AttackAnimation::LeftKick => *b"dti0",
        AttackAnimation::Throw => return None,
    })
}

/// research/xim Actor.kt onAttackMainHand / onAttackSubHand: an attacker that is travelling takes the
/// direction-of-travel routine - `atf0/atl0/atr0/atb0` main hand, `btf0/btl0/btr0/btb0` off-hand - and
/// only a standing attack takes the limb's `ati?`/`bti?`. The H2H kicks have no directional form in
/// xim's selection, so they answer `None` here and keep the limb routine. Whether such a routine is
/// on this model is the caller's question; `real_dat_moving_swings_name_their_clips` pins which clip
/// each one names in the race weapon-motion DAT.
pub fn moving_swing_routine(
    animation: ffxi_proto::melee::AttackAnimation,
    direction: actor_state::Direction,
) -> Option<[u8; 4]> {
    use ffxi_proto::melee::AttackAnimation;
    if direction == actor_state::Direction::None {
        return None;
    }
    Some(match (animation, direction) {
        (AttackAnimation::RightAttack, actor_state::Direction::Forward) => *b"atf0",
        (AttackAnimation::RightAttack, actor_state::Direction::Left) => *b"atl0",
        (AttackAnimation::RightAttack, actor_state::Direction::Right) => *b"atr0",
        (AttackAnimation::RightAttack, actor_state::Direction::Backward) => *b"atb0",
        (AttackAnimation::LeftAttack, actor_state::Direction::Forward) => *b"btf0",
        (AttackAnimation::LeftAttack, actor_state::Direction::Left) => *b"btl0",
        (AttackAnimation::LeftAttack, actor_state::Direction::Right) => *b"btr0",
        (AttackAnimation::LeftAttack, actor_state::Direction::Backward) => *b"btb0",
        _ => return None,
    })
}

/// What the attacker's model says about its swings. The default is a model that carries neither: the
/// draw over `ati?` in digit order.
#[derive(Clone, Copy, Default)]
pub struct SwingModel<'a> {
    /// The model's own routines, which hold the `atk0` voice routine and the eight `at??` picks.
    pub routines: Option<&'a HashMap<DatId, Scheduler>>,
    /// Swing routine names in DAT order, the order the reference enumerates draw candidates in.
    pub dat_order: &'a [DatId],
}

/// The inputs of one swing's pick.
#[derive(Clone, Copy)]
pub struct Swing {
    pub animation: ffxi_proto::melee::AttackAnimation,
    pub travel: actor_state::Direction,
    /// The target's [`bearing_sector`] from the attacker.
    pub sector: usize,
    /// The swing's position in the event log, which each consumer derives identically from its own
    /// drain cursor.
    pub seed: u64,
    pub last_swing: Option<[u8; 4]>,
}

/// One picked swing routine, and whether it becomes the actor's last swing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwingPick {
    pub routine: [u8; 4],
    pub remember: bool,
}

/// The routine one swing takes, answered once so both consumers of a single BATTLE2 melee start agree: this
/// module's arm (which queues the voice routine, its SE subroutines and the damage callback) and the pose pass
/// (`ffxi_actor_render::dispatch_action_overlay`, which poses the body). A live RNG here would arm one swing's
/// sounds over another swing's animation, so every draw is keyed to the swing's seed.
///
/// A standing main-hand swing of a model whose `atk0` holds a [`StageKind::BearingSwing`] stage takes the
/// routine for the target's bearing, and forgets the last swing as the reference does. Other standing swings
/// draw across the limb's carried variants and depend on the actor's previous swing of any limb. Only variants
/// this model carries are candidates (`carried`), so a model with no off-hand routines still gets the limb
/// routine, then `ati0`, rather than nothing.
pub fn swing_routine_for(
    swing: Swing,
    model: SwingModel<'_>,
    carried: &impl Fn([u8; 4]) -> bool,
) -> SwingPick {
    let remembered = |routine| SwingPick {
        routine,
        remember: true,
    };
    // Monster models carry only the forward routine, and the reference plays it on any run
    // (docs/npc-drawn-point-implement-b978-w35-20261222.json).
    let travelling = swing.travel != actor_state::Direction::None;
    for direction in [swing.travel, actor_state::Direction::Forward] {
        if let Some(moving) = moving_swing_routine(swing.animation, direction)
            .filter(|routine| travelling && carried(*routine))
        {
            return remembered(moving);
        }
    }
    if swing.animation == ffxi_proto::melee::AttackAnimation::RightAttack {
        if let Some(routine) = model
            .routines
            .and_then(|routines| bearing_swing_routine(routines, swing.sector, swing.seed))
            .filter(|r| carried(*r))
        {
            return SwingPick {
                routine,
                remember: false,
            };
        }
    }
    remembered(standing_swing_routine(swing, model.dat_order, carried).unwrap_or(*b"ati0"))
}

/// The eight sector routines, clockwise from the front; a positive turn is toward the attacker's right.
const BEARING_ROUTINES: [[u8; 4]; 8] = [
    *b"atnn", *b"atne", *b"atee", *b"ates", *b"atss", *b"atsw", *b"atww", *b"atwn",
];

/// Below this distance the target has no bearing and counts as in front.
const BEARING_MIN_DISTANCE: f32 = 0.05;

/// The 45 degree sector of the target seen from an attacker at `heading_rad`, as an index into the
/// sector routines; sector 0 is centred on the heading.
pub fn bearing_sector(to_target: Vec3, heading_rad: f32) -> usize {
    if to_target.length() < BEARING_MIN_DISTANCE {
        return 0;
    }
    let turn = to_target.z.atan2(to_target.x) - heading_rad;
    let sector_width = std::f32::consts::TAU / BEARING_ROUTINES.len() as f32;
    (turn / sector_width)
        .round()
        .rem_euclid(BEARING_ROUTINES.len() as f32) as usize
}

/// The `atk0` stage that draws a standing swing and starts it. Only this draw is skipped for an
/// actor with a blocking routine; the eight-way draw ([`StageKind::BearingSwing`]) has no such
/// test (FFXiMain.dll 30261102_0).
const STANDING_SWING_PICK_OPCODE: u8 = 0x24;

/// Whether a model's voice routine picks its swing with the standing draw.
pub fn draws_standing_swing(routines: &HashMap<DatId, Scheduler>) -> bool {
    routines
        .get(&DatId::from_name(b"atk0"))
        .is_some_and(|voice| {
            voice
                .stages
                .iter()
                .any(|t| t.stage.raw_type == STANDING_SWING_PICK_OPCODE)
        })
}

/// The `ati?` routine an eight-way model names for `sector`, or `None` for a model that does not pick by
/// bearing. A sector routine links one swing routine, or several in a random block, of which one is drawn
/// without memory of the last.
fn bearing_swing_routine(
    routines: &HashMap<DatId, Scheduler>,
    sector: usize,
    seed: u64,
) -> Option<[u8; 4]> {
    let voice = routines.get(&DatId::from_name(b"atk0"))?;
    if !voice
        .stages
        .iter()
        .any(|t| t.stage.kind == StageKind::BearingSwing)
    {
        return None;
    }
    let pick = routines.get(&DatId::from_name(BEARING_ROUTINES.get(sector)?))?;
    let links: Vec<_> = pick
        .stages
        .iter()
        .filter(|t| t.stage.kind == StageKind::BlockingSubRoutine)
        .collect();
    let block: Vec<_> = links
        .iter()
        .filter(|t| t.stage.random_group.is_some())
        .collect();
    if block.is_empty() {
        return links.first().map(|t| t.stage.id);
    }
    let index = (swing_draw(seed) % block.len() as u64) as usize;
    Some(block[index].stage.id)
}

/// A Kuluu-owned uniform draw from a swing's event index (splitmix64 finaliser). The reference draws from a
/// process-wide C `rand`; only the distribution is observable, so a keyed hash stands in and lets both
/// consumers of one swing agree without a shared generator.
fn swing_draw(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The limb's standing routine drawn across its authored variants (`ati?`, `bt?`, `ct?`, `dt?`), in
/// `dat_order`, then by digit for variants it does not list. An empty candidate set answers `None`, which is
/// where a limb the model does not ship falls through to the caller's fallback.
fn standing_swing_routine(
    swing: Swing,
    dat_order: &[DatId],
    carried: &impl Fn([u8; 4]) -> bool,
) -> Option<[u8; 4]> {
    let limb = swing_limb_prefix(swing.animation)?;
    let mut variants: Vec<[u8; 4]> = (b'0'..=b'9')
        .map(|digit| [limb[0], limb[1], limb[2], digit])
        .filter(|r| carried(*r))
        .collect();
    variants.sort_by_key(|r| {
        dat_order
            .iter()
            .position(|id| id.0 == *r)
            .unwrap_or(dat_order.len())
    });
    let first = *variants.first()?;
    if variants.len() == 1 {
        return Some(first);
    }
    // An actor with no previous swing draws over all but the last variant, so its first swing of two variants is
    // always the first. A draw that lands on the previous swing takes the next variant, or the first past the end
    // (docs/melee-swing-selection-rule-implement-ad37-w28-20261216.json).
    let span = variants.len() - usize::from(swing.last_swing.is_none());
    let idx = (swing_draw(swing.seed) % span as u64) as usize;
    if Some(variants[idx]) == swing.last_swing {
        return Some(variants.get(idx + 1).copied().unwrap_or(first));
    }
    Some(variants[idx])
}

/// The three letters of a limb's standing routine name (`ati`/`bti`/`cti`/`dti`), digit slot free.
fn swing_limb_prefix(animation: ffxi_proto::melee::AttackAnimation) -> Option<[u8; 3]> {
    use ffxi_proto::melee::AttackAnimation;
    Some(match animation {
        AttackAnimation::RightAttack => *b"ati",
        AttackAnimation::LeftAttack => *b"bti",
        AttackAnimation::RightKick => *b"cti",
        AttackAnimation::LeftKick => *b"dti",
        AttackAnimation::Throw => return None,
    })
}

/// One direction-of-travel answer per BATTLE2 melee start, shared by the two consumers of that event.
/// The scheduler arm and the pose pass drain the action EventLog on opposite sides of the pose pass,
/// and `track_entity_motion_system` re-integrates motion samples between them: measured live on a
/// strafe hold, one swing read velocity 0.0 at one consumer (`Direction::None`, so it posed the
/// standing limb clip) and 0.02 four tenths of a millisecond later at the other (`Right`, so `atr0`'s
/// sounds and damage went over that body). Retail cannot fork — there is one motion state per frame —
/// so kuluu classifies once and replays the answer, keyed on the EventLog index both cursors use.
#[derive(Resource, Default)]
pub struct MeleeTravel {
    answered: std::collections::VecDeque<(u64, actor_state::Direction)>,
    swings: std::collections::VecDeque<(u64, [u8; 4])>,
    swingless: std::collections::VecDeque<(u64, bool)>,
    dropped: std::collections::VecDeque<(u64, bool)>,
    last_swing: std::collections::HashMap<u32, [u8; 4]>,
}

/// The answer for `event_index`: computed on first sight and kept for the other consumer.
fn replayed(
    answers: &mut std::collections::VecDeque<(u64, bool)>,
    event_index: u64,
    answer: impl FnOnce() -> bool,
) -> bool {
    if let Some((_, known)) = answers.iter().find(|(index, _)| *index == event_index) {
        return *known;
    }
    let known = answer();
    answers.push_back((event_index, known));
    while answers.len() > EVENT_LOG_CAP {
        answers.pop_front();
    }
    known
}

/// Actors whose last swing is remembered; a full map resets, so departed actors do not accumulate.
const LAST_SWING_CAP: usize = 256;

impl MeleeTravel {
    /// The swing routine for one melee start: picked on first sight with the actor's previous swing, replayed
    /// to the other consumer, and recorded as that actor's last swing, or clearing it when the pick says so.
    /// The last swing outlives engage and disengage, as the reference keeps it on the actor object.
    pub fn swing_for_event(
        &mut self,
        event_index: u64,
        actor_id: u32,
        pick: impl FnOnce(Option<[u8; 4]>) -> SwingPick,
    ) -> [u8; 4] {
        if let Some((_, routine)) = self.swings.iter().find(|(index, _)| *index == event_index) {
            return *routine;
        }
        let SwingPick { routine, remember } = pick(self.last_swing.get(&actor_id).copied());
        if !remember {
            self.last_swing.remove(&actor_id);
        } else {
            if self.last_swing.len() >= LAST_SWING_CAP && !self.last_swing.contains_key(&actor_id) {
                self.last_swing.clear();
            }
            self.last_swing.insert(actor_id, routine);
        }
        self.swings.push_back((event_index, routine));
        while self.swings.len() > EVENT_LOG_CAP {
            self.swings.pop_front();
        }
        routine
    }

    /// Whether the melee start plays no swing: answered on first sight and replayed, so the pose
    /// pass and the dispatch agree even when the blocking routine ends between them.
    pub fn swingless_for_event(
        &mut self,
        event_index: u64,
        blocked: impl FnOnce() -> bool,
    ) -> bool {
        replayed(&mut self.swingless, event_index, blocked)
    }

    /// Whether the melee start is dropped whole
    /// ([`crate::self_battle_status::SelfBattleStatus::drops_swing`]), answered once as
    /// [`Self::swingless_for_event`] is.
    pub fn dropped_for_event(&mut self, event_index: u64, dropped: impl FnOnce() -> bool) -> bool {
        replayed(&mut self.dropped, event_index, dropped)
    }

    /// Forgets the last swing of every actor `present` rejects. The reference keeps it on the actor object,
    /// which a despawn destroys, so a respawn under the same id starts with none.
    fn forget_departed(&mut self, present: impl Fn(u32) -> bool) {
        self.last_swing.retain(|&id, _| present(id));
    }

    /// The travel bucket for one melee start: classified on first sight and replayed thereafter, so
    /// `swing_routine_for` cannot be handed two different answers for the same swing.
    pub fn for_event(
        &mut self,
        event_index: u64,
        classify: impl FnOnce() -> actor_state::Direction,
    ) -> actor_state::Direction {
        if let Some((_, direction)) = self
            .answered
            .iter()
            .find(|(index, _)| *index == event_index)
        {
            return *direction;
        }
        let direction = classify();
        self.answered.push_back((event_index, direction));
        while self.answered.len() > EVENT_LOG_CAP {
            self.answered.pop_front();
        }
        direction
    }
}

/// Drops the remembered swing of each actor that left the zone list or disappeared.
pub fn forget_departed_swingers(
    state: Res<kuluu_render_core::snapshot::SceneState>,
    mut memo: ResMut<MeleeTravel>,
) {
    if !state.dirty {
        return;
    }
    let self_id = state.snapshot.self_char_id;
    let present: std::collections::HashSet<u32> = state
        .snapshot
        .entities
        .iter()
        .filter(|e| e.status != kuluu_snapshot::status_type::DISAPPEAR)
        .map(|e| e.id)
        .collect();
    memo.forget_departed(|id| Some(id) == self_id || present.contains(&id));
}

/// The travel bucket both consumers of a BATTLE2 melee start must agree on: memoised per EventLog
/// index, and logged with its inputs on the one frame it is classified (a per-consumer line would let
/// two different answers look like one swing).
pub fn melee_travel_for_event(
    memo: &mut MeleeTravel,
    motion: &crate::combat_stance::EntityMotion,
    event_index: u64,
    attacker_id: u32,
    victim_id: Option<u32>,
) -> actor_state::Direction {
    memo.for_event(event_index, || {
        let direction = swing_travel_direction(motion, attacker_id, victim_id);
        let samples = (motion.sample(attacker_id), victim_id.and_then(|id| motion.sample(id)));
        if let (Some(attacker), Some(victim)) = samples {
            tracing::debug!(target: "combat", "COMBAT_TRAVEL actor={} event={} vel=({:.2},{:.2}) bearing=({:.2},{:.2}) bucket={:?}",
                attacker_id,
                event_index,
                attacker.smooth_vx,
                attacker.smooth_vz,
                victim.last_pos.x - attacker.last_pos.x,
                victim.last_pos.z - attacker.last_pos.z,
                direction,
            );
        }
        direction
    })
}

/// The target's [`bearing_sector`] from the attacker's rendered position and heading, the front when
/// either has no motion sample.
pub fn swing_sector(
    motion: &crate::combat_stance::EntityMotion,
    attacker_id: u32,
    victim_id: Option<u32>,
) -> usize {
    let (Some(attacker), Some(victim)) = (
        motion.sample(attacker_id),
        victim_id.and_then(|id| motion.sample(id)),
    ) else {
        return 0;
    };
    bearing_sector(
        victim.last_pos - attacker.last_pos,
        attacker.last_heading_rad,
    )
}

/// The travel an attacker's swing takes. A player answers from
/// [`crate::combat_stance::EntityMotion::player_swing_travel`]. Every other attacker is classified
/// against the thing it attacks: one whose last updates did not move it swings standing at once,
/// whatever its smoothed velocity still holds, and `MotionSample::last_pos` is where that entity was
/// rendered, which is what its smoothed velocity moved along. Such an attacker or its victim with no
/// sample answers `Direction::None`, leaving the limb's standing routine. Both consumers reach it
/// through [`melee_travel_for_event`], so it reads motion state only.
pub fn swing_travel_direction(
    motion: &crate::combat_stance::EntityMotion,
    attacker_id: u32,
    victim_id: Option<u32>,
) -> actor_state::Direction {
    if let Some(travel) = motion.player_swing_travel(attacker_id) {
        return travel;
    }
    let (Some(attacker), Some(victim)) = (
        motion.sample(attacker_id),
        victim_id.and_then(|id| motion.sample(id)),
    ) else {
        return actor_state::Direction::None;
    };
    if motion.stood_still(attacker_id) {
        return actor_state::Direction::None;
    }
    actor_state::movement_direction_toward(
        attacker.smooth_vx,
        attacker.smooth_vz,
        victim.last_pos.x - attacker.last_pos.x,
        victim.last_pos.z - attacker.last_pos.z,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // vendor/server/src/map/attack.h AttackAnimation -> the limb routine
    // research/xim Actor.kt displayAutoAttack enqueues.
    #[test]
    fn swing_routines_follow_lsb_attack_animation_order() {
        use ffxi_proto::melee::AttackAnimation;
        assert_eq!(swing_routine(AttackAnimation::RightAttack), Some(*b"ati0"));
        assert_eq!(swing_routine(AttackAnimation::LeftAttack), Some(*b"bti0"));
        assert_eq!(swing_routine(AttackAnimation::RightKick), Some(*b"cti0"));
        assert_eq!(swing_routine(AttackAnimation::LeftKick), Some(*b"dti0"));
        assert_eq!(swing_routine(AttackAnimation::Throw), None);
    }

    /// research/xim Actor.kt onAttackMainHand / onAttackSubHand: travelling selects the direction of
    /// travel; standing (and the H2H kicks, which have no directional form there) does not.
    #[test]
    fn moving_swings_take_the_direction_of_travel_routine() {
        use ffxi_actor::actor_state::Direction;
        use ffxi_proto::melee::AttackAnimation;

        let name = |n: Option<[u8; 4]>| n.map(|b| String::from_utf8_lossy(&b).into_owned());
        let main = |d| name(moving_swing_routine(AttackAnimation::RightAttack, d));
        let off = |d| name(moving_swing_routine(AttackAnimation::LeftAttack, d));

        assert_eq!(main(Direction::Forward).as_deref(), Some("atf0"));
        assert_eq!(main(Direction::Left).as_deref(), Some("atl0"));
        assert_eq!(main(Direction::Right).as_deref(), Some("atr0"));
        assert_eq!(main(Direction::Backward).as_deref(), Some("atb0"));

        assert_eq!(off(Direction::Forward).as_deref(), Some("btf0"));
        assert_eq!(off(Direction::Left).as_deref(), Some("btl0"));
        assert_eq!(off(Direction::Right).as_deref(), Some("btr0"));
        assert_eq!(off(Direction::Backward).as_deref(), Some("btb0"));

        assert_eq!(
            moving_swing_routine(AttackAnimation::RightAttack, Direction::None),
            None
        );
        assert_eq!(
            moving_swing_routine(AttackAnimation::LeftAttack, Direction::None),
            None
        );
        for d in [
            Direction::Forward,
            Direction::Left,
            Direction::Right,
            Direction::Backward,
        ] {
            assert_eq!(moving_swing_routine(AttackAnimation::RightKick, d), None);
            assert_eq!(moving_swing_routine(AttackAnimation::LeftKick, d), None);
        }
    }

    #[test]
    fn a_monster_running_any_way_swings_its_forward_routine() {
        use ffxi_actor::actor_state::Direction;
        let pick = |travel, carried: &[[u8; 4]]| {
            swing_routine_for(
                Swing {
                    animation: ffxi_proto::melee::AttackAnimation::RightAttack,
                    travel,
                    sector: 0,
                    seed: 0,
                    last_swing: None,
                },
                SwingModel::default(),
                &|name| carried.contains(&name),
            )
            .routine
        };
        let monster = [*b"atf0", *b"ati0"];
        for travel in [Direction::Forward, Direction::Backward, Direction::Left] {
            assert_eq!(pick(travel, &monster), *b"atf0", "{travel:?}");
        }
        assert_eq!(pick(Direction::None, &monster), *b"ati0");
        assert_eq!(pick(Direction::Backward, &[*b"atf0", *b"atb0"]), *b"atb0");
    }

    /// One BATTLE2 melee start is answered once. Captured live on a strafe hold: the scheduler arm and
    /// the pose pass classified the same swing from motion samples four tenths of a millisecond apart,
    /// took `None` and `Right`, and put an `atr0`'s sounds and damage over a standing body.
    #[test]
    fn one_melee_start_gets_one_travel_answer() {
        use ffxi_actor::actor_state::Direction;
        let mut memo = MeleeTravel::default();
        assert_eq!(
            memo.for_event(7, || Direction::Right),
            Direction::Right,
            "first sight classifies"
        );
        assert_eq!(
            memo.for_event(7, || Direction::None),
            Direction::Right,
            "the other consumer replays that answer rather than re-reading motion"
        );
        assert_eq!(
            memo.for_event(8, || Direction::Left),
            Direction::Left,
            "a different start classifies on its own samples"
        );
    }

    #[test]
    fn one_melee_start_gets_one_swingless_answer() {
        let mut memo = MeleeTravel::default();
        assert!(memo.swingless_for_event(7, || true));
        assert!(memo.swingless_for_event(7, || false), "replayed");
        assert!(!memo.swingless_for_event(8, || false));
    }

    #[test]
    fn a_departed_actor_starts_with_no_last_swing() {
        let mut memo = MeleeTravel::default();
        let pick = |routine| SwingPick {
            routine,
            remember: true,
        };
        memo.swing_for_event(1, 5, |_| pick(*b"ati0"));
        memo.forget_departed(|id| id == 5);
        memo.swing_for_event(2, 5, |last| {
            assert_eq!(last, Some(*b"ati0"));
            pick(*b"ati1")
        });
        memo.forget_departed(|id| id != 5);
        memo.swing_for_event(3, 5, |last| {
            assert_eq!(last, None);
            pick(*b"ati0")
        });
    }

    #[test]
    fn retained_melee_batches_replay_without_reclassifying() {
        use ffxi_actor::actor_state::Direction;
        use kuluu_render_core::snapshot::EventLog;

        let mut events = EventLog::default();
        let mut memo = MeleeTravel::default();
        for _ in 0..2 {
            for _ in 0..EVENT_LOG_CAP {
                events.push(kuluu_snapshot::ViewerEvent::ActionStarted {
                    actor_id: 1,
                    action_id: 0,
                    action_kind: ffxi_proto::melee::CATEGORY_BASIC_ATTACK,
                    target_id: None,
                    result: None,
                    animation: None,
                    outcome: None,
                    first_value: None,
                    first_resolution: None,
                });
            }
            assert_eq!(events.recent.len(), EVENT_LOG_CAP);
            for (event_index, _) in events.recent_with_index() {
                assert_eq!(
                    memo.for_event(event_index, || Direction::Right),
                    Direction::Right
                );
            }
            for (event_index, _) in events.recent_with_index() {
                assert_eq!(
                    memo.for_event(event_index, || panic!("retained melee start reclassified")),
                    Direction::Right,
                );
            }
            assert_eq!(memo.answered.len(), EVENT_LOG_CAP);
        }
    }

    /// research/xim Actor.kt onAttackMainHand draws a standing swing over the limb's authored variants; kuluu
    /// keys that draw to the swing's event index so its two consumers (sounds, pose) cannot disagree. The
    /// selection law these pin: candidates are only routines this model carries, a carried travelling routine
    /// wins over any standing draw, and an empty candidate set falls through to `ati0` as it always did.
    #[test]
    fn standing_swing_draws_stay_inside_the_carried_variants() {
        use ffxi_actor::actor_state::Direction;
        use ffxi_proto::melee::AttackAnimation;

        let three = holds(&[*b"ati0", *b"ati1", *b"ati2"]);
        let picks: Vec<[u8; 4]> = (0..6)
            .map(|seed| {
                draw(
                    AttackAnimation::RightAttack,
                    Direction::None,
                    seed,
                    None,
                    &three,
                )
            })
            .collect();
        assert!(
            picks
                .iter()
                .all(|p| matches!(p, b"ati0" | b"ati1" | b"ati2")),
            "drew {picks:?}, outside the carried set"
        );
        let distinct = picks.iter().collect::<std::collections::BTreeSet<_>>();
        assert!(
            distinct.len() >= 2,
            "six standing swings all drew {picks:?}"
        );
        for (seed, pick) in picks.iter().enumerate() {
            assert_eq!(
                *pick,
                draw(
                    AttackAnimation::RightAttack,
                    Direction::None,
                    seed as u64,
                    None,
                    &three
                ),
                "the same seed drew differently"
            );
        }

        let with_travel = holds(&[*b"ati0", *b"ati1", *b"atr0"]);
        assert_eq!(
            draw(
                AttackAnimation::RightAttack,
                Direction::Right,
                3,
                None,
                &with_travel
            ),
            *b"atr0",
            "a carried travelling routine must win the pick"
        );

        let standing_only = draw(
            AttackAnimation::RightAttack,
            Direction::Left,
            1,
            None,
            &three,
        );
        assert!(
            matches!(&standing_only, b"ati0" | b"ati1" | b"ati2"),
            "an uncarried travel direction falls back to the standing draw, got {standing_only:?}"
        );

        let one = holds(&[*b"bti0"]);
        for seed in 0..4 {
            assert_eq!(
                draw(
                    AttackAnimation::LeftAttack,
                    Direction::None,
                    seed,
                    None,
                    &one
                ),
                *b"bti0",
                "a limb with one variant draws it every time"
            );
        }

        let kicks = holds(&[*b"ati0", *b"cti1"]);
        assert_eq!(
            draw(AttackAnimation::RightKick, Direction::None, 7, None, &kicks),
            *b"cti1",
            "the kick draws its own limb, not the main hand"
        );

        let nothing = holds(&[]);
        assert_eq!(
            draw(
                AttackAnimation::LeftAttack,
                Direction::None,
                5,
                None,
                &nothing
            ),
            *b"ati0",
            "an uncarried limb falls through to ati0 exactly as before"
        );
    }

    /// The reference never repeats the previous swing: two carried routines alternate, three never repeat, and
    /// the draw still reaches every routine over many swings.
    #[test]
    fn a_swing_never_repeats_the_previous_one() {
        use ffxi_actor::actor_state::Direction;
        use ffxi_proto::melee::AttackAnimation;

        for carried in [vec![*b"ati0", *b"ati1"], vec![*b"ati0", *b"ati1", *b"ati2"]] {
            let has = holds(&carried);
            let mut last = None;
            let mut seen = std::collections::BTreeSet::new();
            for seed in 0..200 {
                let pick = draw(
                    AttackAnimation::RightAttack,
                    Direction::None,
                    seed,
                    last,
                    &has,
                );
                assert_ne!(Some(pick), last, "repeat at seed {seed}");
                seen.insert(pick);
                last = Some(pick);
            }
            assert_eq!(seen.len(), carried.len(), "{carried:?} drew {seen:?}");
        }
    }

    /// The reference pick (docs/melee-swing-selection-rule-implement-ad37-w28-20261216.json): with no previous
    /// swing the last variant is never drawn, so of two variants the first always opens; a previous swing of
    /// another limb leaves every variant drawable; after `ati0` of three, `ati1` and `ati2` both follow.
    #[test]
    fn the_previous_swing_shapes_the_draw_as_the_reference_does() {
        use ffxi_actor::actor_state::Direction;
        use ffxi_proto::melee::AttackAnimation;

        let picks = |carried: &[[u8; 4]], last: Option<[u8; 4]>| {
            let has = holds(carried);
            let animation = if carried[0][0] == b'b' {
                AttackAnimation::LeftAttack
            } else {
                AttackAnimation::RightAttack
            };
            (0..64)
                .map(|seed| draw(animation, Direction::None, seed, last, &has))
                .collect::<std::collections::BTreeSet<_>>()
        };
        let two = [*b"bti0", *b"bti1"];
        let three = [*b"ati0", *b"ati1", *b"ati2"];
        assert_eq!(picks(&two, None), [*b"bti0"].into());
        assert_eq!(picks(&three, None), [*b"ati0", *b"ati1"].into());
        assert_eq!(picks(&two, Some(*b"ati0")), two.into());
        assert_eq!(picks(&two, Some(*b"bti0")), [*b"bti1"].into());
        assert_eq!(picks(&two, Some(*b"bti1")), [*b"bti0"].into());
        assert_eq!(picks(&three, Some(*b"ati0")), [*b"ati1", *b"ati2"].into());
        assert_eq!(picks(&three, Some(*b"ati2")), [*b"ati0", *b"ati1"].into());
    }

    /// Per-actor last swing, and one pick per melee start shared by both consumers.
    #[test]
    fn the_pick_is_memoised_per_event_and_remembered_per_actor() {
        let mut memo = MeleeTravel::default();
        let first = memo.swing_for_event(1, 9, |last| {
            assert_eq!(last, None);
            drawn(*b"ati0")
        });
        assert_eq!(first, *b"ati0");
        assert_eq!(memo.swing_for_event(1, 9, |_| unreachable!()), *b"ati0");
        memo.swing_for_event(2, 9, |last| {
            assert_eq!(last, Some(*b"ati0"));
            drawn(*b"ati1")
        });
        memo.swing_for_event(3, 4, |last| {
            assert_eq!(last, None, "another actor has its own last swing");
            drawn(*b"ati1")
        });
        memo.swing_for_event(4, 9, |_| SwingPick {
            routine: *b"ati1",
            remember: false,
        });
        memo.swing_for_event(5, 9, |last| {
            assert_eq!(last, None, "an aimed swing forgets the last one");
            drawn(*b"ati0")
        });
    }

    fn draw(
        animation: ffxi_proto::melee::AttackAnimation,
        travel: ffxi_actor::actor_state::Direction,
        seed: u64,
        last_swing: Option<[u8; 4]>,
        carried: &impl Fn([u8; 4]) -> bool,
    ) -> [u8; 4] {
        let swing = Swing {
            animation,
            travel,
            sector: 0,
            seed,
            last_swing,
        };
        swing_routine_for(swing, SwingModel::default(), carried).routine
    }

    fn drawn(routine: [u8; 4]) -> SwingPick {
        SwingPick {
            routine,
            remember: true,
        }
    }

    fn routine(
        name: &[u8; 4],
        stages: &[(StageKind, &[u8; 4], Option<u16>)],
    ) -> (DatId, Scheduler) {
        let mut body = vec![0u8; ffxi_dat::scheduler::SCHEDULER_HEADER_LEN];
        body.extend([0x03, 3, 0, 0, 0, 0, 0, 0, b'x', b'x', b'x', b'x']);
        let template = Scheduler::parse(*name, &body)
            .expect("synthetic routine")
            .stages[0];
        let stages = stages
            .iter()
            .map(|(kind, id, random_group)| {
                let mut timed = template;
                timed.stage.kind = *kind;
                timed.stage.id = **id;
                timed.stage.random_group = *random_group;
                timed
            })
            .collect();
        (
            DatId::from_name(name),
            Scheduler {
                name: *name,
                stages,
            },
        )
    }

    fn eight_way_model() -> HashMap<DatId, Scheduler> {
        let link = StageKind::BlockingSubRoutine;
        [
            routine(b"atk0", &[(StageKind::BearingSwing, b"\0\0\0\0", None)]),
            routine(
                b"atnn",
                &[(link, b"ati0", Some(0)), (link, b"ati1", Some(0))],
            ),
            routine(b"atee", &[(link, b"ati3", None)]),
            routine(b"atww", &[(link, b"ati2", None)]),
        ]
        .into()
    }

    #[test]
    fn an_eight_way_model_swings_by_target_bearing() {
        use ffxi_actor::actor_state::Direction;
        use ffxi_proto::melee::AttackAnimation;

        let routines = eight_way_model();
        let has = holds(&[*b"ati0", *b"ati1", *b"ati2", *b"ati3"]);
        let picks = |sector| {
            (0..20)
                .map(|seed| {
                    let swing = Swing {
                        animation: AttackAnimation::RightAttack,
                        travel: Direction::None,
                        sector,
                        seed,
                        last_swing: Some(*b"ati0"),
                    };
                    let model = SwingModel {
                        routines: Some(&routines),
                        dat_order: &[],
                    };
                    let pick = swing_routine_for(swing, model, &has);
                    assert!(!pick.remember);
                    pick.routine
                })
                .collect::<Vec<_>>()
        };
        let ahead = picks(0);
        assert!(
            ahead.iter().all(|r| r == b"ati0" || r == b"ati1"),
            "{ahead:?}"
        );
        assert!(
            ahead.windows(2).any(|w| w[0] == w[1]) && ahead.contains(b"ati1"),
            "the block draw repeats and reaches every member: {ahead:?}"
        );
        assert_eq!(picks(2), [*b"ati3"; 20]);
        assert_eq!(picks(6), [*b"ati2"; 20]);
    }

    #[test]
    fn bearing_sectors_run_clockwise_from_the_heading() {
        for heading in [0.0_f32, 1.0, -2.5, 6.0] {
            for sector in 0..8 {
                let turn = heading + sector as f32 * std::f32::consts::FRAC_PI_4;
                let to_target = Vec3::new(turn.cos(), 0.0, turn.sin()) * 3.0;
                assert_eq!(bearing_sector(to_target, heading), sector);
            }
        }
        let forward = Vec3::X;
        let right = forward.cross(Vec3::Y);
        assert_eq!(bearing_sector(right, 0.0), 2);
        assert_eq!(bearing_sector(-Vec3::X * 0.04, 0.0), 0);
    }

    /// Draw candidates are enumerated in DAT order, so a model that ships `ati1` first opens on it.
    #[test]
    fn the_first_draw_follows_dat_order() {
        use ffxi_actor::actor_state::Direction;
        use ffxi_proto::melee::AttackAnimation;

        let has = holds(&[*b"ati0", *b"ati1"]);
        let order = [DatId::from_name(b"ati1"), DatId::from_name(b"ati0")];
        let swing = Swing {
            animation: AttackAnimation::RightAttack,
            travel: Direction::None,
            sector: 0,
            seed: 3,
            last_swing: None,
        };
        let model = SwingModel {
            routines: None,
            dat_order: &order,
        };
        assert_eq!(swing_routine_for(swing, model, &has).routine, *b"ati1");
    }

    /// An attacker at `x` with a smoothed velocity of 5 yalm/s toward its victim.
    fn drawn_at(motion: &mut crate::combat_stance::EntityMotion, x: f32, dt: f32) {
        for (id, x, vx) in [(1, x, 5.0), (2, 10.0, 0.0)] {
            motion.by_id.insert(
                id,
                crate::combat_stance::MotionSample {
                    last_pos: Vec3::new(x, 0.0, 0.0),
                    smooth_vx: vx,
                    ..Default::default()
                },
            );
        }
        motion.observe_steps(dt);
    }

    #[test]
    fn a_stopped_attacker_swings_standing_before_its_smoothed_velocity_decays() {
        use ffxi_actor::actor_state::Direction;
        const DT: f32 = 1.0 / 30.0;
        let mut motion = crate::combat_stance::EntityMotion::default();
        for x in [0.0, 0.17, 0.34] {
            drawn_at(&mut motion, x, DT);
        }
        assert_eq!(
            swing_travel_direction(&motion, 1, Some(2)),
            Direction::Forward
        );
        for _ in 0..2 {
            drawn_at(&mut motion, 0.34, DT);
        }
        assert_eq!(swing_travel_direction(&motion, 1, Some(2)), Direction::None);
    }

    #[test]
    fn a_rendered_frame_between_two_movement_steps_is_not_a_stop() {
        use ffxi_actor::actor_state::Direction;
        const DT: f32 = 1.0 / 60.0;
        let mut motion = crate::combat_stance::EntityMotion::default();
        for x in [0.0, 0.17, 0.17, 0.34, 0.34] {
            drawn_at(&mut motion, x, DT);
        }
        assert_eq!(
            swing_travel_direction(&motion, 1, Some(2)),
            Direction::Forward
        );
    }

    const OWN: u32 = 1;
    const MONSTER: u32 = 2;
    const RELAYED: u32 = 3;
    const STEP_YALMS: f32 = 0.17;

    struct Fight {
        app: App,
        actors: std::collections::HashMap<u32, Entity>,
    }

    impl Fight {
        fn new() -> Self {
            use crate::combat_stance as stance;
            use kuluu_render_core::components::{
                CurrRenderPos, IsSelf, PrevRenderPos, WorldEntity,
            };
            use kuluu_snapshot::EntityKind;
            let mut app = App::new();
            app.init_resource::<Time>()
                .init_resource::<kuluu_render_core::snapshot::SceneState>()
                .init_resource::<stance::EntityPrediction>()
                .init_resource::<stance::EntityMotion>()
                .init_resource::<stance::SelfMoveIntent>()
                .insert_resource(stance::MotionProbe::init())
                .add_systems(Update, stance::track_entity_motion_system);
            let actors = [
                (OWN, EntityKind::Pc),
                (MONSTER, EntityKind::Mob),
                (RELAYED, EntityKind::Pc),
            ]
            .into_iter()
            .map(|(id, kind)| {
                let at = Vec3::new(id as f32 * 3.0, 0.0, 0.0);
                let entity = app
                    .world_mut()
                    .spawn((
                        WorldEntity {
                            id,
                            act_index: id as u16,
                            kind,
                        },
                        Transform::from_translation(at),
                    ))
                    .id();
                if id == OWN {
                    app.world_mut().entity_mut(entity).insert((
                        IsSelf,
                        PrevRenderPos(at),
                        CurrRenderPos(at),
                    ));
                }
                (id, entity)
            })
            .collect();
            Self { app, actors }
        }

        fn frame(&mut self) {
            self.app
                .world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 30.0));
            self.app.update();
        }

        fn drive(&mut self, moving: bool, locked: bool, forward: f32, strafe: f32) {
            *self
                .app
                .world_mut()
                .resource_mut::<crate::combat_stance::SelfMoveIntent>() =
                crate::combat_stance::SelfMoveIntent {
                    moving,
                    locked,
                    forward,
                    strafe,
                    ..Default::default()
                };
        }

        /// One reference update that moves `id` sideways by `yalms`.
        fn step(&mut self, id: u32, yalms: f32) {
            use kuluu_render_core::components::{CurrRenderPos, PrevRenderPos};
            let entity = self.actors[&id];
            let mut actor = self.app.world_mut().entity_mut(entity);
            let from = actor.get::<Transform>().unwrap().translation;
            let to = from + Vec3::Z * yalms;
            actor.get_mut::<Transform>().unwrap().translation = to;
            if id == OWN {
                actor.get_mut::<PrevRenderPos>().unwrap().0 = from;
                actor.get_mut::<CurrRenderPos>().unwrap().0 = to;
            }
            self.frame();
        }

        fn travel(&self, id: u32) -> ffxi_actor::actor_state::Direction {
            let motion = self
                .app
                .world()
                .resource::<crate::combat_stance::EntityMotion>();
            let victim = if id == MONSTER { OWN } else { MONSTER };
            swing_travel_direction(motion, id, Some(victim))
        }
    }

    #[test]
    fn a_still_player_and_a_released_one_swing_standing() {
        use ffxi_actor::actor_state::Direction;
        let mut fight = Fight::new();
        fight.frame();
        assert_eq!(fight.travel(OWN), Direction::None);
        assert_eq!(fight.travel(RELAYED), Direction::None);
        fight.drive(true, true, 0.0, 1.0);
        fight.step(OWN, STEP_YALMS);
        fight.drive(false, true, 0.0, 0.0);
        fight.frame();
        assert_eq!(fight.travel(OWN), Direction::None);
    }

    #[test]
    fn a_player_held_against_an_obstacle_swings_standing() {
        use ffxi_actor::actor_state::Direction;
        let mut fight = Fight::new();
        fight.drive(true, true, 0.0, 1.0);
        fight.step(OWN, 0.0);
        assert_eq!(fight.travel(OWN), Direction::None);
    }

    #[test]
    fn a_moving_relayed_player_swings_standing() {
        use ffxi_actor::actor_state::Direction;
        let mut fight = Fight::new();
        for _ in 0..4 {
            fight.step(RELAYED, STEP_YALMS);
        }
        assert_eq!(fight.travel(RELAYED), Direction::None);
    }

    #[test]
    fn a_locked_moving_player_keeps_its_bucket_across_frames_without_a_step() {
        use ffxi_actor::actor_state::Direction;
        for (forward, strafe, bucket) in [
            (1.0, 0.0, Direction::Forward),
            (0.0, 1.0, Direction::Right),
            (0.0, -1.0, Direction::Left),
            (-1.0, 0.0, Direction::Backward),
        ] {
            let mut fight = Fight::new();
            fight.drive(true, true, forward, strafe);
            fight.step(OWN, STEP_YALMS);
            assert_eq!(fight.travel(OWN), bucket);
            for _ in 0..2 {
                fight.frame();
            }
            assert_eq!(fight.travel(OWN), bucket, "{bucket:?}");
        }
    }

    #[test]
    fn an_unlocked_moving_player_swings_forward() {
        use ffxi_actor::actor_state::Direction;
        let mut fight = Fight::new();
        fight.drive(true, false, 1.0, 0.0);
        fight.step(OWN, STEP_YALMS);
        assert_eq!(fight.travel(OWN), Direction::Forward);
    }

    #[test]
    fn a_chasing_monster_swings_by_its_travel() {
        use ffxi_actor::actor_state::Direction;
        let mut fight = Fight::new();
        fight.frame();
        for _ in 0..4 {
            fight.step(MONSTER, STEP_YALMS);
        }
        assert_ne!(fight.travel(MONSTER), Direction::None);
    }

    fn holds(names: &[[u8; 4]]) -> impl Fn([u8; 4]) -> bool {
        let names = names.to_vec();
        move |r| names.contains(&r)
    }
}
