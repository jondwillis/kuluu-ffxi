//! The `research/` and XIM citations in this file record history, not authority.
//! `docs/reference-citation-actors-camera-contracts.json` maps the audited ones to evidence or an open question.

use bevy::prelude::*;
use kuluu_snapshot::SceneSnapshot;

#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct LockOn {
    pub target_id: Option<u32>,
    /// A sub-target cursor left the locked target, so the lock is not in force until the cursor
    /// closes (docs/locked-camera-sub-target-cursor-static-implement-d433-w184-20261226.json).
    pub released_by_cursor: bool,
}

impl LockOn {
    pub fn is_active(&self) -> bool {
        self.target_id.is_some()
    }

    /// The target that camera, facing and movement are locked on now. [`Self::target_id`] keeps
    /// the lock while a sub-target cursor has released it.
    pub fn held_target(&self) -> Option<u32> {
        self.target_id.filter(|_| !self.released_by_cursor)
    }

    /// Follows the sub-target cursor: `open` is whether one is up, `actor` what it is on. The first
    /// actor other than the locked one releases the lock, and only closing the cursor restores it.
    pub fn follow_sub_cursor(&mut self, open: bool, actor: Option<u32>) {
        if !open {
            self.released_by_cursor = false;
        } else if self.target_id.is_some() && actor.is_some_and(|id| Some(id) != self.target_id) {
            self.released_by_cursor = true;
        }
    }

    pub fn toggle(&mut self, target_id: Option<u32>) -> ToggleResult {
        self.released_by_cursor = false;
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

/// Owns the target lock.
pub struct LockOnPlugin;

impl Plugin for LockOnPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LockOn>();
    }
}

/// Whether a server retarget (s2c 0x058) locks on to the actor it names. It needs Config
/// Auto-target, and either the actor's monster flag (Flags1 bit 0 of s2c 0x00D/0x00E) or an
/// allegiance of 8 or 9 (s2c 0x00D, 0x00E, 0x037) on both the player and the actor
/// (docs/charts/targeting-server-retarget-same-frame.md).
pub fn retarget_relocks(
    auto_target: bool,
    monster: bool,
    own_allegiance: u8,
    actor_allegiance: u8,
) -> bool {
    let relocks = |allegiance: u8| matches!(allegiance, 8 | 9);
    auto_target && (monster || (relocks(own_allegiance) && relocks(actor_allegiance)))
}

/// Whether ordinary targeting input (clear, party slot, tab cycle, click) must leave the main
/// target alone. A camera lock pins it. So does an engage goal, but only while the player has a
/// valid main target: without one the reference skips its engaged test and the keys select as
/// usual (docs/charts/targeting-keys-while-engaged.md). The engage goal outlives the camera lock,
/// so releasing the lock leaves that pin. The sub-target cursor has its own path and never asks.
pub fn suppresses_retarget(engaged: bool, has_main_target: bool, lock: &LockOn) -> bool {
    lock.is_active() || (engaged && has_main_target)
}

/// Whether `target` still names an actor that counts as the main target: the player, or an actor
/// that is present and drawn.
pub fn has_main_target(snapshot: &SceneSnapshot, target: Option<u32>) -> bool {
    target.is_some_and(|id| {
        snapshot.self_char_id == Some(id)
            || snapshot
                .entities
                .iter()
                .any(|entity| entity.id == id && !entity.visibility_gated())
    })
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

    fn locked_on(id: u32) -> LockOn {
        let mut lock = LockOn::default();
        lock.toggle(Some(id));
        lock
    }

    #[test]
    fn sub_cursor_off_the_locked_target_releases_the_lock() {
        let mut lock = locked_on(7);
        lock.follow_sub_cursor(true, Some(7));
        assert_eq!(lock.held_target(), Some(7), "the cursor opens on it");
        lock.follow_sub_cursor(true, Some(8));
        assert_eq!((lock.held_target(), lock.target_id), (None, Some(7)));
    }

    #[test]
    fn sub_cursor_back_on_the_locked_target_stays_released() {
        let mut lock = locked_on(7);
        lock.follow_sub_cursor(true, Some(8));
        lock.follow_sub_cursor(true, Some(7));
        assert_eq!(lock.held_target(), None);
    }

    #[test]
    fn closing_the_sub_cursor_restores_the_lock() {
        let mut lock = locked_on(7);
        lock.follow_sub_cursor(true, Some(8));
        lock.follow_sub_cursor(false, None);
        assert_eq!(lock.held_target(), Some(7));
    }

    #[test]
    fn sub_cursor_without_an_actor_or_a_lock_releases_nothing() {
        let mut lock = locked_on(7);
        lock.follow_sub_cursor(true, None);
        assert_eq!(lock.held_target(), Some(7));
        let mut free = LockOn::default();
        free.follow_sub_cursor(true, Some(8));
        free.toggle(Some(8));
        assert_eq!(free.held_target(), Some(8));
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
        let mut lo = LockOn {
            target_id: Some(7),
            ..Default::default()
        };
        assert_eq!(lo.toggle(None), ToggleResult::Cleared);
        assert!(!lo.is_active());
    }

    #[test]
    fn an_active_lock_suppresses_ordinary_retargeting() {
        let locked = LockOn {
            target_id: Some(7),
            ..Default::default()
        };
        assert!(suppresses_retarget(false, false, &locked));
        assert!(!suppresses_retarget(false, true, &LockOn::default()));
    }

    #[test]
    fn an_engaged_goal_pins_the_target_without_a_camera_lock() {
        assert!(suppresses_retarget(true, true, &LockOn::default()));
    }

    #[test]
    fn an_engage_goal_without_a_main_target_leaves_the_keys_free() {
        assert!(!suppresses_retarget(true, false, &LockOn::default()));
    }

    #[test]
    fn a_main_target_is_the_player_or_an_actor_in_the_snapshot() {
        let snapshot = SceneSnapshot {
            self_char_id: Some(1),
            ..Default::default()
        };
        assert!(!has_main_target(&snapshot, None));
        assert!(has_main_target(&snapshot, Some(1)));
        assert!(!has_main_target(&snapshot, Some(7)));
    }

    #[test]
    fn a_server_retarget_locks_only_under_auto_target_on_a_monster_or_allegiance_pair() {
        assert!(retarget_relocks(true, true, 0, 0));
        assert!(!retarget_relocks(false, true, 8, 9));
        assert!(retarget_relocks(true, false, 8, 9));
        assert!(retarget_relocks(true, false, 9, 9));
        assert!(!retarget_relocks(true, false, 1, 8));
        assert!(!retarget_relocks(true, false, 8, 1));
        assert!(!retarget_relocks(true, false, 1, 1));
    }
}
