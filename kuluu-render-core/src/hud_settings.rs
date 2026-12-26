//! HUD and chat preferences, apart from the render settings.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::graphics_settings::{
    cycle_slot, cycle_slot_f32, toggle_label, BoolParity, Parity, ParityValue,
};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatLayout {
    #[default]
    Unified,
    Tabbed,
    Vertical,
    SideBySide,
}

impl ChatLayout {
    pub const SLOTS: &[Self] = &[
        Self::Unified,
        Self::Tabbed,
        Self::Vertical,
        Self::SideBySide,
    ];
}

impl ParityValue for ChatLayout {
    fn name(self) -> &'static str {
        match self {
            Self::Unified => "Unified",
            Self::Tabbed => "Tabbed",
            Self::Vertical => "Vertical",
            Self::SideBySide => "Side by side",
        }
    }

    /// The menu tags one unified log as Vanilla and every other arrangement as Enhanced.
    fn parity(self) -> Parity {
        match self {
            Self::Unified => Parity::Vanilla,
            Self::Tabbed | Self::Vertical | Self::SideBySide => Parity::Enhanced,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MinimapRadar {
    #[default]
    Vanilla,
    Enhanced,
}

impl ParityValue for MinimapRadar {
    fn name(self) -> &'static str {
        match self {
            MinimapRadar::Vanilla => "Compass",
            MinimapRadar::Enhanced => "Terrain Map",
        }
    }

    fn parity(self) -> Parity {
        match self {
            MinimapRadar::Vanilla => Parity::Vanilla,
            MinimapRadar::Enhanced => Parity::Enhanced,
        }
    }
}

impl MinimapRadar {
    pub const SLOTS: &[Self] = &[Self::Vanilla, Self::Enhanced];

    pub const fn panel_visible(self) -> bool {
        matches!(self, MinimapRadar::Enhanced)
    }

    pub const fn entity_radar(self) -> bool {
        matches!(self, MinimapRadar::Enhanced)
    }
}

const UI_SCALE_SLOTS: &[f32] = &[0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
pub const MIN_UI_SCALE: f32 = 0.5;
pub const MAX_UI_SCALE: f32 = 2.0;

/// A menu row of [`HudSettings`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudField {
    MinimapRadar,
    UiScale,
    ChatLayout,
    DebugChat,
}

impl HudField {
    pub const fn label(self) -> &'static str {
        match self {
            HudField::MinimapRadar => "Minimap",
            HudField::UiScale => "UI Scale",
            HudField::ChatLayout => "Chat Layout",
            HudField::DebugChat => "Debug Chat",
        }
    }
}

/// The values in effect. The baseline profile replaces a stored Tabbed layout here with
/// Unified; the store keeps the stored choice for the file.
#[derive(Resource, Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct HudSettings {
    pub chat_layout: ChatLayout,
    pub debug_chat: bool,
    /// HUD logical-pixel multiplier. Reference metrics stay fixed across
    /// viewport sizes. Bevy applies display DPI separately.
    pub ui_scale: f32,
    /// Shows mob and pet HP on nameplates: the bar under the billboard plate and the
    /// "{name} {pct}%" suffix of the UI plate. Off by default. The Debug menu sets it. Without
    /// the `enhanced-mob-hp-under` feature the row is absent and this has no effect.
    pub mob_hp_under: bool,
    pub minimap_radar: MinimapRadar,
}

impl Default for HudSettings {
    fn default() -> Self {
        Self {
            chat_layout: ChatLayout::default(),
            debug_chat: false,
            ui_scale: 1.0,
            mob_hp_under: false,
            minimap_radar: MinimapRadar::default(),
        }
    }
}

impl HudSettings {
    pub fn value_label(&self, field: HudField) -> String {
        match field {
            HudField::MinimapRadar => self.minimap_radar.label(),
            HudField::UiScale => format!("{:.0}%", self.ui_scale * 100.0),
            HudField::ChatLayout => self.chat_layout.label(),
            HudField::DebugChat => toggle_label(BoolParity::VanillaOff, self.debug_chat),
        }
    }

    pub fn cycle(&mut self, field: HudField, delta: i32) {
        match field {
            HudField::MinimapRadar => {
                self.minimap_radar =
                    cycle_slot(self.minimap_radar, MinimapRadar::SLOTS, delta).unwrap_or_default();
            }
            HudField::UiScale => {
                self.ui_scale = cycle_slot_f32(self.ui_scale, UI_SCALE_SLOTS, delta);
            }
            HudField::ChatLayout => {
                self.chat_layout =
                    cycle_slot(self.chat_layout, ChatLayout::SLOTS, delta).unwrap_or_default();
            }
            HudField::DebugChat => {
                if delta != 0 {
                    self.debug_chat = !self.debug_chat;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_vanilla_hud() {
        let hud = HudSettings::default();
        assert_eq!(hud.value_label(HudField::MinimapRadar), "Compass (Vanilla)");
        assert_eq!(hud.value_label(HudField::UiScale), "100%");
        assert_eq!(hud.value_label(HudField::ChatLayout), "Unified (Vanilla)");
        assert_eq!(hud.value_label(HudField::DebugChat), "Off (Vanilla)");
        assert!(!hud.mob_hp_under);
        assert!(!hud.minimap_radar.panel_visible());
        assert!(!hud.minimap_radar.entity_radar());
    }

    #[test]
    fn the_minimap_wraps_in_both_directions() {
        let mut hud = HudSettings::default();
        hud.cycle(HudField::MinimapRadar, 1);
        assert_eq!(
            hud.value_label(HudField::MinimapRadar),
            "Terrain Map (Enhanced)"
        );
        assert!(hud.minimap_radar.panel_visible());
        assert!(hud.minimap_radar.entity_radar());
        hud.cycle(HudField::MinimapRadar, 1);
        assert_eq!(hud.minimap_radar, MinimapRadar::Vanilla);
        hud.cycle(HudField::MinimapRadar, -1);
        assert_eq!(hud.minimap_radar, MinimapRadar::Enhanced);
    }

    #[test]
    fn the_chat_layout_cycles_through_every_slot() {
        let mut hud = HudSettings::default();
        for expected in [
            ChatLayout::Tabbed,
            ChatLayout::Vertical,
            ChatLayout::SideBySide,
            ChatLayout::Unified,
        ] {
            hud.cycle(HudField::ChatLayout, 1);
            assert_eq!(hud.chat_layout, expected);
        }
    }

    #[test]
    fn the_scale_slots_span_the_loaded_range() {
        assert_eq!(UI_SCALE_SLOTS.first(), Some(&MIN_UI_SCALE));
        assert_eq!(UI_SCALE_SLOTS.last(), Some(&MAX_UI_SCALE));
    }

    #[test]
    fn labels_name_the_original_client_as_vanilla() {
        let mut hud = HudSettings::default();
        for field in [
            HudField::MinimapRadar,
            HudField::UiScale,
            HudField::ChatLayout,
            HudField::DebugChat,
        ] {
            for _ in 0..UI_SCALE_SLOTS.len() {
                for text in [field.label().to_string(), hud.value_label(field)] {
                    assert!(!text.to_lowercase().contains("retail"), "{text:?}");
                }
                hud.cycle(field, 1);
            }
        }
    }
}
