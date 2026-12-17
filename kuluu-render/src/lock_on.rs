use bevy::prelude::*;

#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct LockOn {
    pub target_id: Option<u32>,
}

impl LockOn {
    pub fn is_active(&self) -> bool {
        self.target_id.is_some()
    }

    pub fn toggle(&mut self, target_id: Option<u32>) -> ToggleResult {
        match (self.target_id, target_id) {
            (Some(_), _) => {
                self.target_id = None;
                ToggleResult::Cleared
            }
            (None, Some(id)) => {
                self.target_id = Some(id);
                ToggleResult::Locked(id)
            }
            (None, None) => ToggleResult::NoTarget,
        }
    }
}

/// How long a sent `/assist` waits for the server's retarget push before the
/// request lapses. An assistee with no battle target draws no push, and the
/// reference then neither retargets nor locks.
pub const ASSIST_LOCK_WINDOW_SECS: f32 = 3.0;

/// Owns the target lock and the `/assist` lock request.
pub struct LockOnPlugin;

impl Plugin for LockOnPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LockOn>()
            .init_resource::<AssistLockRequest>();
    }
}

/// Armed when `/assist` is sent. The reference locks on to the target it takes
/// from the assistee, so the retarget push that follows turns the lock on.
/// Other retargets (engaging, auto-target after a kill) never lock. The
/// targeting plugin owns the lock; the slash command only arms this request.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct AssistLockRequest {
    expires_at_secs: Option<f32>,
}

impl AssistLockRequest {
    pub fn arm(&mut self, now_secs: f32) {
        self.expires_at_secs = Some(now_secs + ASSIST_LOCK_WINDOW_SECS);
    }

    /// Consumes the request. True when it was armed and still within its window.
    pub fn take_live(&mut self, now_secs: f32) -> bool {
        self.expires_at_secs
            .take()
            .is_some_and(|deadline| now_secs <= deadline)
    }
}

// An active engage goal or a held camera lock pins the main target: ordinary
// targeting input (clear, party-slot, tab-cycle, click-target) cannot move or
// drop it while either is up. The engage goal outlives the camera lock —
// releasing the lock releases the camera only, and the pin holds until
// /disengage takes the goal out of Engaged (research/xim/src/jsMain/kotlin/
// xim/poc/game/PlayerTargetSelector.kt clearTarget — clear, party-slot,
// tab-cycle and click-target all return early while isTargetLocked()). The
// sub-target picker never reaches these call sites: both gate on
// InputMode::World. Losing the entity and zoning still clear it; those are
// not player targeting input.
pub fn suppresses_retarget(engaged: bool, lock: &LockOn) -> bool {
    engaged || lock.is_active()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToggleResult {
    Locked(u32),
    Cleared,
    NoTarget,
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn targetable_entity(id: u32) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Mob,
            name: None,
            pos: kuluu_snapshot::Vec3::default(),
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            name_vis: None,
        }
    }

    #[test]
    fn assist_lock_request_lapses_after_its_window() {
        let mut r = AssistLockRequest::default();
        assert!(!r.take_live(0.0), "unarmed request never locks");
        r.arm(10.0);
        assert!(r.take_live(10.0 + ASSIST_LOCK_WINDOW_SECS));
        assert!(!r.take_live(10.0), "taken request is spent");
        r.arm(10.0);
        assert!(!r.take_live(10.1 + ASSIST_LOCK_WINDOW_SECS));
    }

    #[test]
    fn toggle_locks_then_clears() {
        let mut lo = LockOn::default();
        assert_eq!(lo.toggle(Some(42)), ToggleResult::Locked(42));
        assert!(lo.is_active());
        assert_eq!(lo.toggle(Some(42)), ToggleResult::Cleared);
        assert!(!lo.is_active());
    }

    #[test]
    fn toggle_with_no_target_when_unlocked_is_noop() {
        let mut lo = LockOn::default();
        assert_eq!(lo.toggle(None), ToggleResult::NoTarget);
        assert!(!lo.is_active());
    }

    #[test]
    fn toggle_with_active_lock_always_clears_even_without_target_arg() {
        let mut lo = LockOn { target_id: Some(7) };
        assert_eq!(lo.toggle(None), ToggleResult::Cleared);
        assert!(!lo.is_active());
    }

    #[test]
    fn an_active_lock_suppresses_ordinary_retargeting() {
        let locked = LockOn { target_id: Some(7) };
        assert!(suppresses_retarget(false, &locked));
        assert!(!suppresses_retarget(false, &LockOn::default()));
    }

    #[test]
    fn an_engaged_goal_pins_the_target_without_a_camera_lock() {
        assert!(suppresses_retarget(true, &LockOn::default()));
    }

    #[test]
    fn auto_clear_never_invents_a_camera_lock() {
        let mut scene = crate::snapshot::SceneState::default();
        scene.snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: 42,
            attack_issued: true,
        });
        scene.snapshot.entities = vec![targetable_entity(7), targetable_entity(42)];

        let mut world = World::new();
        world.insert_resource(scene);
        world.insert_resource(crate::scene::Target::default());
        world.insert_resource(LockOn::default());
        world
            .run_system_once(crate::scene::auto_clear_target_system)
            .unwrap();
        // Lock creation belongs to the client's engage input system;
        // auto-clear only drops a lock
        // whose entity is gone or no longer targetable.
        assert_eq!(world.resource::<LockOn>().target_id, None);

        world.resource_mut::<LockOn>().target_id = Some(7);
        world
            .run_system_once(crate::scene::auto_clear_target_system)
            .unwrap();
        assert_eq!(world.resource::<LockOn>().target_id, Some(7));
    }

    /// Another party member's kill (HP 0 under their claim) or the despawn
    /// releases the target and the lock, whoever caused the death.
    #[test]
    fn a_target_another_actor_defeats_releases_target_and_lock() {
        const PARTNER: u32 = 2;
        let mut defeated = targetable_entity(42);
        defeated.hp_pct = Some(0);
        defeated.claim_id = PARTNER;
        defeated.bt_target_id = PARTNER;
        for entities in [vec![defeated], Vec::new()] {
            let mut scene = crate::snapshot::SceneState::default();
            scene.snapshot.entities = entities;
            let mut world = World::new();
            world.insert_resource(scene);
            world.insert_resource(crate::scene::Target { id: Some(42) });
            world.insert_resource(LockOn {
                target_id: Some(42),
            });
            world
                .run_system_once(crate::scene::auto_clear_target_system)
                .unwrap();
            assert_eq!(world.resource::<crate::scene::Target>().id, None);
            assert_eq!(world.resource::<LockOn>().target_id, None);
        }
    }

    /// The own defeat releases the target and the lock (kuluu-next-ewrr.1).
    #[test]
    fn the_own_defeat_releases_target_and_lock() {
        let mut scene = crate::snapshot::SceneState::default();
        scene.snapshot.self_char_id = Some(1);
        scene.snapshot.party = vec![kuluu_snapshot::PartyMember {
            id: 1,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            in_mog_house: false,
        }];
        scene.snapshot.entities = vec![targetable_entity(42)];
        let mut world = World::new();
        world.insert_resource(scene);
        world.insert_resource(crate::scene::Target { id: Some(42) });
        world.insert_resource(LockOn {
            target_id: Some(42),
        });
        world
            .run_system_once(crate::scene::auto_clear_target_system)
            .unwrap();
        assert_eq!(world.resource::<crate::scene::Target>().id, None);
        assert_eq!(world.resource::<LockOn>().target_id, None);
    }
}
