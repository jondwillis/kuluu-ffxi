//! Melee swing selection: the routine one BATTLE2 swing plays, and the one travel answer its two
//! consumers share.

use bevy::prelude::*;
use ffxi_actor::actor_state;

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

/// The routine one swing takes, answered once so both consumers of a single BATTLE2 melee start agree: this
/// module's arm (which queues the voice routine, its SE subroutines and the damage callback) and the pose pass
/// (`ffxi_actor_render::dispatch_action_overlay`, which poses the body). A live RNG here would arm one swing's
/// sounds over another swing's animation, so the standing draw is keyed to `seed` — the swing's position in the
/// event log, which each consumer derives identically from its own drain cursor.
///
/// Standing swings draw across the limb's carried variants and depend on the actor's previous swing of any limb
/// (`last_swing`), as the reference's pick does. Only variants this model carries are candidates (`carried`), so a
/// model with no off-hand routines still gets the limb routine, then `ati0`, rather than nothing.
pub fn swing_routine_for(
    animation: ffxi_proto::melee::AttackAnimation,
    travel: actor_state::Direction,
    seed: u64,
    last_swing: Option<[u8; 4]>,
    carried: &impl Fn([u8; 4]) -> bool,
) -> [u8; 4] {
    if let Some(moving) = moving_swing_routine(animation, travel).filter(|r| carried(*r)) {
        return moving;
    }
    standing_swing_routine(animation, seed, last_swing, carried).unwrap_or(*b"ati0")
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

/// The limb's standing routine drawn across its authored variants (`ati?`, `bt?`, `ct?`, `dt?`), lowest digit
/// first. An empty candidate set answers `None`, which is where a limb the model does not ship falls through to
/// the caller's fallback.
fn standing_swing_routine(
    animation: ffxi_proto::melee::AttackAnimation,
    seed: u64,
    last_swing: Option<[u8; 4]>,
    carried: &impl Fn([u8; 4]) -> bool,
) -> Option<[u8; 4]> {
    let limb = swing_limb_prefix(animation)?;
    let variants: Vec<[u8; 4]> = (b'0'..=b'9')
        .map(|digit| [limb[0], limb[1], limb[2], digit])
        .filter(|r| carried(*r))
        .collect();
    let first = *variants.first()?;
    if variants.len() == 1 {
        return Some(first);
    }
    // An actor with no previous swing draws over all but the last variant, so its first swing of two variants is
    // always the first. A draw that lands on the previous swing takes the next variant, or the first past the end
    // (docs/melee-swing-selection-rule-implement-ad37-w28-20261216.json).
    let span = variants.len() - usize::from(last_swing.is_none());
    let idx = (swing_draw(seed) % span as u64) as usize;
    if Some(variants[idx]) == last_swing {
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
    last_swing: std::collections::HashMap<u32, [u8; 4]>,
}

/// Actors whose last swing is remembered; a full map resets, so departed actors do not accumulate.
const LAST_SWING_CAP: usize = 256;

impl MeleeTravel {
    /// The swing routine for one melee start: picked on first sight with the actor's previous swing, replayed
    /// to the other consumer, and recorded as that actor's last swing. The last swing outlives engage and
    /// disengage, as the reference keeps it on the actor object.
    pub fn swing_for_event(
        &mut self,
        event_index: u64,
        actor_id: u32,
        pick: impl FnOnce(Option<[u8; 4]>) -> [u8; 4],
    ) -> [u8; 4] {
        if let Some((_, routine)) = self.swings.iter().find(|(index, _)| *index == event_index) {
            return *routine;
        }
        let routine = pick(self.last_swing.get(&actor_id).copied());
        if self.last_swing.len() >= LAST_SWING_CAP && !self.last_swing.contains_key(&actor_id) {
            self.last_swing.clear();
        }
        self.last_swing.insert(actor_id, routine);
        self.swings.push_back((event_index, routine));
        while self.swings.len() > EVENT_LOG_CAP {
            self.swings.pop_front();
        }
        routine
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

/// How an attacker is travelling relative to the thing it attacks. Both consumers reach it through
/// [`melee_travel_for_event`], so it reads motion samples only: `MotionSample::last_pos` is where that
/// entity was rendered, which is what its smoothed velocity moved along. An attacker or victim with no
/// sample answers `Direction::None`, leaving the limb's standing routine.
pub fn swing_travel_direction(
    motion: &crate::combat_stance::EntityMotion,
    attacker_id: u32,
    victim_id: Option<u32>,
) -> actor_state::Direction {
    let (Some(attacker), Some(victim)) = (
        motion.sample(attacker_id),
        victim_id.and_then(|id| motion.sample(id)),
    ) else {
        return actor_state::Direction::None;
    };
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
                swing_routine_for(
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
                swing_routine_for(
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
            swing_routine_for(
                AttackAnimation::RightAttack,
                Direction::Right,
                3,
                None,
                &with_travel
            ),
            *b"atr0",
            "a carried travelling routine must win the pick"
        );

        let standing_only = swing_routine_for(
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
                swing_routine_for(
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
            swing_routine_for(AttackAnimation::RightKick, Direction::None, 7, None, &kicks),
            *b"cti1",
            "the kick draws its own limb, not the main hand"
        );

        let nothing = holds(&[]);
        assert_eq!(
            swing_routine_for(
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
                let pick = swing_routine_for(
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
                .map(|seed| swing_routine_for(animation, Direction::None, seed, last, &has))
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
            *b"ati0"
        });
        assert_eq!(first, *b"ati0");
        assert_eq!(memo.swing_for_event(1, 9, |_| unreachable!()), *b"ati0");
        memo.swing_for_event(2, 9, |last| {
            assert_eq!(last, Some(*b"ati0"));
            *b"ati1"
        });
        memo.swing_for_event(3, 4, |last| {
            assert_eq!(last, None, "another actor has its own last swing");
            *b"ati1"
        });
    }

    fn holds(names: &[[u8; 4]]) -> impl Fn([u8; 4]) -> bool {
        let names = names.to_vec();
        move |r| names.contains(&r)
    }
}
