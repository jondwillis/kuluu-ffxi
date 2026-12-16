//! Config > Misc. > Damage Display: where combat results show, as a semantic resource.
//!
//! Observed on the pinned reference (game 30261102_0, baseline profile; docs/damage-display-survey-131d-w61-20261205.json,
//! docs/config-damage-display-paired-observations-survey-67d9-p13-20261205.json):
//! - Log prints hit, miss, critical and damage lines and draws no floating popups.
//! - Both prints the lines and draws the popups.
//! - Screen draws the popups and drops the hit, miss, critical and damage lines and the
//!   player's own HP recovery line before they print. "Starts casting" lines stay.
//!
//! [`DamageDisplayMode`] is the one answer to both questions. The config value stays in
//! [`ConfigFieldValues`]; [`DamageDisplayPlugin`] publishes it here, and the popup plugin and the
//! chat admission read this resource only. A change applies to later results, not to lines or
//! popups already made.

use bevy::prelude::*;
use kuluu_snapshot::{ChatChannel, ChatLine};

use crate::hud::config_page::{ConfigFieldValues, ConfigKey};

pub const DAMAGE_DISPLAY: ConfigKey = ConfigKey::new("damage_display");

/// Log modes of the battle lines Screen drops: the player's, a party member's and an outsider's
/// hits and misses (20, 21, 25, 26, 28, 29, 32, 33, 40, 41) and the player's HP recovery (31).
const SCREEN_HIDDEN_MODES: [u8; 11] = [20, 21, 25, 26, 28, 29, 31, 32, 33, 40, 41];

/// Where a combat result shows. The default is the reference's: both.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum DamageDisplayMode {
    Log,
    #[default]
    Both,
    Screen,
}

impl DamageDisplayMode {
    /// The mode of a stored option value (Log 0, Both 1, Screen 2).
    pub fn from_value(value: u16) -> Self {
        match value {
            0 => Self::Log,
            2 => Self::Screen,
            _ => Self::Both,
        }
    }

    /// Whether floating popups draw.
    pub fn shows_popups(self) -> bool {
        self != Self::Log
    }

    /// Whether `line` is dropped before it prints. Only Screen drops lines, and only the
    /// hit, miss, critical, damage and own-recovery lines.
    pub fn hides_line(self, line: &ChatLine) -> bool {
        self == Self::Screen
            && matches!(
                line.channel,
                ChatChannel::GameMessage { log_mode: Some(mode) }
                    if SCREEN_HIDDEN_MODES.contains(&mode)
            )
    }
}

/// Publishes the stored Damage Display option as [`DamageDisplayMode`]. Baseline profile.
/// Omitting it leaves the mode at Both.
pub struct DamageDisplayPlugin;

impl Plugin for DamageDisplayPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DamageDisplayMode>()
            .add_systems(PreUpdate, publish_damage_display);
    }
}

fn publish_damage_display(
    values: Option<Res<ConfigFieldValues>>,
    mut mode: ResMut<DamageDisplayMode>,
) {
    let Some(values) = values.filter(|v| v.is_changed()) else {
        return;
    };
    let next = DamageDisplayMode::from_value(values.get(DAMAGE_DISPLAY));
    mode.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(log_mode: Option<u8>) -> ChatLine {
        ChatLine {
            channel: ChatChannel::GameMessage { log_mode },
            ..Default::default()
        }
    }

    #[test]
    fn option_values_map_to_modes() {
        assert_eq!(DamageDisplayMode::from_value(0), DamageDisplayMode::Log);
        assert_eq!(DamageDisplayMode::from_value(1), DamageDisplayMode::Both);
        assert_eq!(DamageDisplayMode::from_value(2), DamageDisplayMode::Screen);
    }

    #[test]
    fn only_log_draws_no_popups() {
        assert!(!DamageDisplayMode::Log.shows_popups());
        assert!(DamageDisplayMode::Both.shows_popups());
        assert!(DamageDisplayMode::Screen.shows_popups());
    }

    #[test]
    fn only_screen_drops_battle_lines() {
        for mode in SCREEN_HIDDEN_MODES {
            assert!(DamageDisplayMode::Screen.hides_line(&line(Some(mode))));
            assert!(!DamageDisplayMode::Log.hides_line(&line(Some(mode))));
            assert!(!DamageDisplayMode::Both.hides_line(&line(Some(mode))));
        }
    }

    #[test]
    fn screen_keeps_starts_casting_and_other_lines() {
        for mode in [Some(52), Some(50), Some(65), Some(101), None] {
            assert!(!DamageDisplayMode::Screen.hides_line(&line(mode)));
        }
        assert!(!DamageDisplayMode::Screen.hides_line(&ChatLine::default()));
    }

    #[test]
    fn the_stored_option_publishes_the_mode_on_change() {
        let mut app = App::new();
        app.add_plugins(DamageDisplayPlugin);
        app.update();
        assert_eq!(
            *app.world().resource::<DamageDisplayMode>(),
            DamageDisplayMode::Both
        );
        let mut values = ConfigFieldValues::default();
        values.set(DAMAGE_DISPLAY, 2);
        app.insert_resource(values);
        app.update();
        assert_eq!(
            *app.world().resource::<DamageDisplayMode>(),
            DamageDisplayMode::Screen
        );
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(DAMAGE_DISPLAY, 0);
        app.update();
        assert_eq!(
            *app.world().resource::<DamageDisplayMode>(),
            DamageDisplayMode::Log
        );
    }
}
