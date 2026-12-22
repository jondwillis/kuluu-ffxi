//! Weapon-model effect routines: the glow a weapon DAT starts when its hand draws and stops on
//! sheathe, gated by Config > Misc. 3 Weapon Effect.
//!
//! Observable contract (`docs/weapon-effect-research-20261202.md`, paired trials
//! `docs/config-visuals-decisive-paired-observations-20261202.json`):
//!
//! * The main hand's weapon DAT names `!w01` (drawn), `!w02` (sheathed) and `!w00` (fade). The
//!   sub hand uses `!w11` and `!w12`.
//! * The draw routine starts when the draw motion has finished, with the blade already out: the
//!   reference shows its flash only then. The sheathe routine starts with the sheathe.
//! * Each hand keeps one armed flag. A draw starts the routine only when the hand is armed and
//!   Weapon Effect is ON, and clears the flag either way. A sheathe starts the sheathe routine
//!   when the hand is not armed, and arms it again.
//! * The setting is read at the draw only. OFF leaves a running loop until the sheathe, and ON
//!   again shows nothing until the next draw.
//! * The setting belongs to the observer, so it gates every actor's weapon.
//!
//! The routines carry their model's root, so the model rebuild that follows a weapon swap,
//! unequip or look change ends them with their loops, and a rebuilt model that is still drawn
//! starts them again. Despawn and zone change end them with the owner.
//!
//! [`WeaponEffectPlugin`] owns these routines. The engage machine keeps the draw and sheathe
//! motion and sounds. Omit the plugin and drawing a weapon plays only those.

use bevy::prelude::*;

use crate::scheduler_runtime::{
    enqueue_routine, tick_active_schedulers, ActionTarget, ActiveScheduler, ActiveSchedulers,
    RoutineLookup,
};
use kuluu_render_actors::ffxi_actor_render::FfxiRenderActor;
pub use kuluu_render_actors::weapon_routines::{
    hand_routines, HandRoutines, WeaponEffects, WeaponHand,
};
use kuluu_render_core::config_values::{ConfigFieldValues, ConfigKey};

pub const WEAPON_EFFECT: ConfigKey = ConfigKey::new("weapon_effect");
/// The Misc. 3 page opens on ON.
pub const WEAPON_EFFECT_INITIAL: u16 = 1;

/// The weapon-effect routine `name` from `routines`, resolved against the hand's own assets.
pub fn hand_routine(routines: &HandRoutines, name: &[u8; 4]) -> Option<ActiveScheduler> {
    ActiveScheduler::from_routine(&RoutineLookup::new().with_dat(routines.schedulers()), name)
        .map(|routine| routine.with_assets(routines.assets().clone()))
}

/// What one hand does on a transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandAction {
    None,
    /// Start the draw routine.
    Draw,
    /// End the draw routine's loop and start the sheathe routine.
    Sheathe,
    /// End the draw routine's loop only.
    EndLoop,
}

/// One hand's armed flag and last seen draw state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandState {
    armed: bool,
    drawn: Option<bool>,
}

impl Default for HandState {
    fn default() -> Self {
        Self {
            armed: true,
            drawn: None,
        }
    }
}

impl HandState {
    /// Advances the hand to `drawn`. `setting_on` is the observer's Weapon Effect value now.
    pub fn step(&mut self, drawn: bool, setting_on: bool) -> HandAction {
        let before = self.drawn.replace(drawn);
        if before == Some(drawn) {
            return HandAction::None;
        }
        if drawn {
            let start = std::mem::take(&mut self.armed) && setting_on;
            return if start {
                HandAction::Draw
            } else {
                HandAction::None
            };
        }
        // The first observation of a sheathed hand only arms it.
        if before.is_none() {
            return HandAction::None;
        }
        if self.armed {
            HandAction::EndLoop
        } else {
            self.armed = true;
            HandAction::Sheathe
        }
    }
}

/// Both hands of one actor model.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct WeaponEffectState {
    main: HandState,
    sub: HandState,
}

/// Draws and sheathes the weapon DAT routines. Omit it to leave weapons without their glow.
pub struct WeaponEffectPlugin;

impl Plugin for WeaponEffectPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            run_weapon_effects
                .after(kuluu_render_actors::ffxi_actor_render::tick_live_ffxi_actors)
                .before(tick_active_schedulers),
        );
    }
}

fn weapon_effect_on(values: Option<&ConfigFieldValues>) -> bool {
    values.is_none_or(|v| v.get_or(WEAPON_EFFECT, WEAPON_EFFECT_INITIAL) != 0)
}

fn run_weapon_effects(
    values: Option<Res<ConfigFieldValues>>,
    mut actors: Query<(
        Entity,
        &FfxiRenderActor,
        &ChildOf,
        Option<&mut WeaponEffectState>,
    )>,
    mut scheds: Query<&mut ActiveSchedulers>,
    mut commands: Commands,
) {
    let setting_on = weapon_effect_on(values.as_deref());
    for (entity, actor, parent, state) in actors.iter_mut() {
        let effects = actor.weapon_effects();
        if effects.main.is_none() && effects.sub.is_none() {
            continue;
        }
        let owner = parent.parent();
        let drawn = actor.weapons_fully_drawn();
        let Some(mut state) = state else {
            commands.entity(entity).insert(WeaponEffectState::default());
            continue;
        };
        let state = &mut *state;
        for (hand, hand_state) in [
            (WeaponHand::Main, &mut state.main),
            (WeaponHand::Sub, &mut state.sub),
        ] {
            let action = hand_state.step(drawn, setting_on);
            if action == HandAction::None {
                continue;
            }
            let Some(routines) = effects.hand(hand) else {
                continue;
            };
            if action != HandAction::Draw {
                if let Ok(mut active) = scheds.get_mut(owner) {
                    active.remove_routine_named(&hand.draw_routine());
                }
            }
            let name = match action {
                HandAction::Draw => hand.draw_routine(),
                HandAction::Sheathe => hand.sheathe_routine(),
                _ => continue,
            };
            let Some(routine) = hand_routine(routines, &name) else {
                continue;
            };
            let routine = routine.with_target(Some(owner)).with_model_root(entity);
            enqueue_routine(&mut commands, owner, routine);
            commands
                .entity(owner)
                .try_insert_if_new(actor.action_assets().clone())
                .try_insert_if_new(ActionTarget(None));
        }
    }
}

#[cfg(test)]
#[path = "weapon_effect/plugin_tests.rs"]
mod plugin_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_starts_the_routine_once_and_sheathe_ends_it() {
        let mut hand = HandState::default();
        assert_eq!(hand.step(false, true), HandAction::None);
        assert_eq!(hand.step(true, true), HandAction::Draw);
        assert_eq!(hand.step(true, true), HandAction::None);
        assert_eq!(hand.step(false, true), HandAction::Sheathe);
        assert_eq!(hand.step(true, true), HandAction::Draw);
    }

    #[test]
    fn off_at_draw_shows_nothing_and_on_again_waits_for_the_next_draw() {
        let mut hand = HandState::default();
        hand.step(false, false);
        assert_eq!(hand.step(true, false), HandAction::None);
        assert_eq!(hand.step(true, true), HandAction::None);
        // The sheathe still plays its routine after an OFF draw, then arms the next draw.
        assert_eq!(hand.step(false, true), HandAction::Sheathe);
        assert_eq!(hand.step(true, true), HandAction::Draw);
    }

    #[test]
    fn off_while_drawn_does_not_stop_a_running_loop() {
        let mut hand = HandState::default();
        hand.step(false, true);
        assert_eq!(hand.step(true, true), HandAction::Draw);
        assert_eq!(hand.step(true, false), HandAction::None);
        assert_eq!(hand.step(false, false), HandAction::Sheathe);
    }

    #[test]
    fn a_hand_first_seen_drawn_starts_its_routine_when_on() {
        let mut hand = HandState::default();
        assert_eq!(hand.step(true, true), HandAction::Draw);
        let mut hand = HandState::default();
        assert_eq!(hand.step(true, false), HandAction::None);
    }

    #[test]
    fn hands_name_their_own_routines() {
        assert_eq!(&WeaponHand::Main.draw_routine(), b"!w01");
        assert_eq!(&WeaponHand::Main.sheathe_routine(), b"!w02");
        assert_eq!(&WeaponHand::Sub.draw_routine(), b"!w11");
        assert_eq!(&WeaponHand::Sub.sheathe_routine(), b"!w12");
    }
}
