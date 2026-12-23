//! Config > Misc. > Damage Display: where combat results show, as a semantic policy.
//!
//! The reference gate reads the option live for every decoded result. It looks up the
//! result's message id in the eligibility table at VA `0x1035dae0` ([`MessageDisplayClass`]):
//! - Class 0 (not eligible) never draws a popup and is always logged.
//! - Classes 1, 2 and 3 draw a popup except in Log, and their log line is dropped in Screen.
//!   The rule covers results of 0x028, 0x029 and 0x02D.
//!
//! Observed on the pinned reference (game 30261102_0, baseline profile;
//! docs/damage-display-survey-131d-w61-20261205.json,
//! docs/config-damage-display-paired-observations-survey-67d9-p13-20261205.json,
//! docs/survey-485f-w9-config-paired-observations-20261201.json):
//! - Log prints hit, miss, critical and damage lines and draws no floating popups.
//! - Both prints the lines and draws the popups.
//! - Screen draws the popups and drops the hit, miss, critical and damage lines and the
//!   player's own HP recovery line before they print. "Starts casting" lines stay.
//!
//! The config value stays in [`ConfigFieldValues`]; [`DamageDisplayPolicyPlugin`] publishes
//! [`DamageDisplayPolicy`], and the popup plugin and chat admission read that resource only.
//! A change applies to later results, not to lines or popups already made. The plugin is in
//! the baseline profile; omitting it leaves the mode at Both. Chat Filters still gate
//! the chat lines; popups are then unfiltered.

use bevy::prelude::*;
use kuluu_snapshot::{BattlePacketKind, BattleResultMeta, ChatChannel, ChatLine};

use crate::battle_tables::ELIGIBILITY_CLASSES;
use crate::config_values::{ConfigFieldValues, ConfigKey};

pub const DAMAGE_DISPLAY: ConfigKey = ConfigKey::new("damage_display");
/// The Misc. page opens on Both.
pub const DAMAGE_DISPLAY_INITIAL: u16 = 1;

/// Log modes the legacy Screen fallback drops for lines without result metadata: the
/// player's, a party member's and an outsider's hits and misses (20, 21, 25, 26, 28, 29,
/// 32, 33, 40, 41), the player's HP recovery (31) and another player's (43,
/// docs/party-battle-modes-implement-1462-w22-20261222.json).
const SCREEN_HIDDEN_MODES: [u8; 12] = [20, 21, 25, 26, 28, 29, 31, 32, 33, 40, 41, 43];

/// The reference eligibility class of a battle message id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageDisplayClass {
    /// Class 0: never a popup, always logged.
    None,
    /// Class 1: damage.
    Damage,
    /// Class 2: HP recovery.
    Recovery,
    /// Class 3: miss or evade.
    Miss,
}

impl MessageDisplayClass {
    /// The class of `message_id` from the eligibility table at VA `0x1035dae0`.
    /// Ids outside the 10-bit result message field read as [`Self::None`].
    pub fn of(message_id: u16) -> Self {
        match ELIGIBILITY_CLASSES
            .get(message_id as usize)
            .copied()
            .unwrap_or(0)
        {
            1 => Self::Damage,
            2 => Self::Recovery,
            3 => Self::Miss,
            _ => Self::None,
        }
    }

    /// Whether the reference treats the message as a battle result.
    pub const fn is_eligible(self) -> bool {
        !matches!(self, Self::None)
    }
}

/// Where a combat result shows. The default is the reference's: both.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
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

    /// The legacy log-mode hiding rule for lines without decoded result metadata.
    pub fn hides_legacy_line(self, line: &ChatLine) -> bool {
        self == Self::Screen
            && matches!(
                line.channel,
                ChatChannel::GameMessage { log_mode: Some(mode) }
                    if SCREEN_HIDDEN_MODES.contains(&mode)
            )
    }
}

/// The live Damage Display policy: the stored mode and the per-result gates.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct DamageDisplayPolicy {
    pub mode: DamageDisplayMode,
}

impl DamageDisplayPolicy {
    pub const fn from_mode(mode: DamageDisplayMode) -> Self {
        Self { mode }
    }

    pub fn from_values(values: &ConfigFieldValues) -> Self {
        Self::from_mode(DamageDisplayMode::from_value(
            values.get_or(DAMAGE_DISPLAY, DAMAGE_DISPLAY_INITIAL),
        ))
    }

    /// Whether a result may draw a floating popup: only a 0x028 result with an
    /// eligible message class, outside Log.
    pub fn allows_popup(&self, meta: &BattleResultMeta) -> bool {
        meta.packet == BattlePacketKind::Action
            && MessageDisplayClass::of(meta.message_id).is_eligible()
            && self.mode != DamageDisplayMode::Log
    }

    /// Whether a result may print its log line: Screen drops eligible results of
    /// 0x028, 0x029 and 0x02D. Non-eligible ids are always logged.
    pub fn allows_line(&self, meta: &BattleResultMeta) -> bool {
        !(MessageDisplayClass::of(meta.message_id).is_eligible()
            && self.mode == DamageDisplayMode::Screen)
    }

    /// The legacy log-mode rule for a line without decoded result metadata.
    pub fn hides_legacy_line(&self, line: &ChatLine) -> bool {
        self.mode.hides_legacy_line(line)
    }
}

/// Publishes the stored Damage Display option as [`DamageDisplayPolicy`]. Baseline
/// profile. Omitting it leaves the mode at Both; Chat Filters still gate the chat lines.
pub struct DamageDisplayPolicyPlugin;

impl Plugin for DamageDisplayPolicyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DamageDisplayPolicy>()
            .add_systems(First, publish_damage_display_policy);
    }
}

fn publish_damage_display_policy(
    values: Option<Res<ConfigFieldValues>>,
    mut policy: ResMut<DamageDisplayPolicy>,
) {
    let Some(values) = values.filter(|v| v.is_changed()) else {
        return;
    };
    let next = DamageDisplayPolicy::from_values(&values);
    policy.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::BattleResultSlot;

    fn line(log_mode: Option<u8>) -> ChatLine {
        ChatLine {
            channel: ChatChannel::GameMessage { log_mode },
            ..Default::default()
        }
    }

    fn meta(packet: BattlePacketKind, message_id: u16) -> BattleResultMeta {
        BattleResultMeta {
            packet,
            message_id,
            source_id: 7,
            target_id: 0x0106_403d,
            slot: BattleResultSlot::Main,
        }
    }

    #[test]
    fn option_values_map_to_modes() {
        assert_eq!(DamageDisplayMode::from_value(0), DamageDisplayMode::Log);
        assert_eq!(DamageDisplayMode::from_value(1), DamageDisplayMode::Both);
        assert_eq!(DamageDisplayMode::from_value(2), DamageDisplayMode::Screen);
        assert_eq!(DamageDisplayPolicy::default().mode, DamageDisplayMode::Both);
    }

    #[test]
    fn eligibility_classes_follow_the_reference_table() {
        for (id, class) in [
            (1, MessageDisplayClass::Damage),
            (2, MessageDisplayClass::Damage),
            (185, MessageDisplayClass::Damage),
            (288, MessageDisplayClass::Damage),
            (302, MessageDisplayClass::Damage),
            (7, MessageDisplayClass::Recovery),
            (24, MessageDisplayClass::Recovery),
            (382, MessageDisplayClass::Recovery),
            (15, MessageDisplayClass::Miss),
            (70, MessageDisplayClass::Miss),
            (354, MessageDisplayClass::Miss),
        ] {
            assert_eq!(MessageDisplayClass::of(id), class, "id {id}");
        }
        for id in [4, 5, 6, 8, 12, 43, 100, 101, 106, 326, 327, 500] {
            assert_eq!(
                MessageDisplayClass::of(id),
                MessageDisplayClass::None,
                "id {id}"
            );
        }
        for id in 0..1024u16 {
            assert_eq!(
                ELIGIBILITY_CLASSES[id as usize] != 0,
                MessageDisplayClass::of(id).is_eligible(),
                "id {id}"
            );
        }
        assert_eq!(MessageDisplayClass::of(1024), MessageDisplayClass::None);
        assert_eq!(MessageDisplayClass::of(u16::MAX), MessageDisplayClass::None);
    }

    #[test]
    fn popup_gate_needs_an_action_result_of_an_eligible_message_outside_log() {
        let policy = |mode| DamageDisplayPolicy::from_mode(mode);
        let hit = meta(BattlePacketKind::Action, 1);
        let miss = meta(BattlePacketKind::Action, 15);
        let recovery = meta(BattlePacketKind::Action, 7);
        let ineligible = meta(BattlePacketKind::Action, 43);
        for result in [hit, miss, recovery] {
            assert!(!policy(DamageDisplayMode::Log).allows_popup(&result));
            assert!(policy(DamageDisplayMode::Both).allows_popup(&result));
            assert!(policy(DamageDisplayMode::Screen).allows_popup(&result));
        }
        for mode in [
            DamageDisplayMode::Log,
            DamageDisplayMode::Both,
            DamageDisplayMode::Screen,
        ] {
            assert!(!policy(mode).allows_popup(&ineligible));
            assert!(!policy(mode).allows_popup(&meta(BattlePacketKind::Message, 1)));
            assert!(!policy(mode).allows_popup(&meta(BattlePacketKind::Message2, 1)));
        }
    }

    #[test]
    fn screen_hides_only_eligible_result_lines_of_the_three_packets() {
        for packet in [
            BattlePacketKind::Action,
            BattlePacketKind::Message,
            BattlePacketKind::Message2,
        ] {
            for id in [1u16, 2, 7, 15, 70, 185, 288, 354] {
                let result = meta(packet, id);
                assert!(
                    !DamageDisplayPolicy::from_mode(DamageDisplayMode::Screen).allows_line(&result),
                    "{packet:?} {id}"
                );
                assert!(DamageDisplayPolicy::from_mode(DamageDisplayMode::Log).allows_line(&result));
                assert!(
                    DamageDisplayPolicy::from_mode(DamageDisplayMode::Both).allows_line(&result)
                );
            }
            for id in [4u16, 43, 50, 52, 65, 327] {
                let result = meta(packet, id);
                assert!(
                    DamageDisplayPolicy::from_mode(DamageDisplayMode::Screen).allows_line(&result),
                    "{packet:?} {id} is always logged"
                );
            }
        }
    }

    #[test]
    fn the_legacy_mode_rule_keeps_meta_less_battle_lines_and_other_lines() {
        for mode in SCREEN_HIDDEN_MODES {
            assert!(DamageDisplayMode::Screen.hides_legacy_line(&line(Some(mode))));
            assert!(!DamageDisplayMode::Log.hides_legacy_line(&line(Some(mode))));
            assert!(!DamageDisplayMode::Both.hides_legacy_line(&line(Some(mode))));
        }
        for mode in [Some(52), Some(50), Some(65), Some(101), None] {
            assert!(!DamageDisplayMode::Screen.hides_legacy_line(&line(mode)));
        }
        assert!(!DamageDisplayMode::Screen.hides_legacy_line(&ChatLine::default()));
    }

    #[test]
    fn the_stored_option_publishes_the_mode_on_change() {
        let mut app = App::new();
        app.add_plugins(DamageDisplayPolicyPlugin);
        app.update();
        assert_eq!(
            app.world().resource::<DamageDisplayPolicy>().mode,
            DamageDisplayMode::Both
        );
        let mut values = ConfigFieldValues::default();
        values.set(DAMAGE_DISPLAY, 2);
        app.insert_resource(values);
        app.update();
        assert_eq!(
            app.world().resource::<DamageDisplayPolicy>().mode,
            DamageDisplayMode::Screen
        );
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(DAMAGE_DISPLAY, 0);
        app.update();
        assert_eq!(
            app.world().resource::<DamageDisplayPolicy>().mode,
            DamageDisplayMode::Log
        );
    }

    #[test]
    fn a_mode_change_applies_to_the_next_result_only() {
        let mut app = App::new();
        app.add_plugins(DamageDisplayPolicyPlugin);
        let mut values = ConfigFieldValues::default();
        values.set(DAMAGE_DISPLAY, 0);
        app.insert_resource(values);
        app.update();
        let result = meta(BattlePacketKind::Action, 1);
        assert!(!app
            .world()
            .resource::<DamageDisplayPolicy>()
            .allows_popup(&result));
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(DAMAGE_DISPLAY, 2);
        app.update();
        let policy = *app.world().resource::<DamageDisplayPolicy>();
        assert!(policy.allows_popup(&result));
        assert!(!policy.allows_line(&result));
    }
}
