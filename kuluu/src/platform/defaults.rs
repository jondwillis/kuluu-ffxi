//! Defaults that depend on the form factor. Saved user settings always win.

use kuluu_render::graphics_settings::GraphicsSettings;

use super::{FormFactor, PlatformProfile};

/// The Steam Deck panel. Game Mode presents the client at this size.
const DECK_WINDOW_SIZE: (u32, u32) = (1280, 800);

/// Matches the reference launcher's forced 1280x720 window, so paired
/// captures compare like for like.
const DESKTOP_WINDOW_SIZE: (u32, u32) = (1280, 720);

/// The initial window size when `FFXI_WINDOW_SIZE` does not set one.
pub fn default_window_size(profile: &PlatformProfile) -> (u32, u32) {
    match profile.form_factor {
        FormFactor::SteamDeck => DECK_WINDOW_SIZE,
        FormFactor::Desktop | FormFactor::Handheld => DESKTOP_WINDOW_SIZE,
    }
}

/// On a Steam Deck with no saved graphics file, starts in borderless
/// fullscreen. The graphics store then saves that choice like any other.
pub fn apply_form_factor_defaults(
    profile: &PlatformProfile,
    saved: bool,
    settings: &mut GraphicsSettings,
) {
    if saved || profile.form_factor != FormFactor::SteamDeck {
        return;
    }
    settings.fullscreen = true;
    settings.windowed_fullscreen = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck() -> PlatformProfile {
        PlatformProfile {
            form_factor: FormFactor::SteamDeck,
            ..PlatformProfile::default()
        }
    }

    #[test]
    fn deck_without_saved_settings_starts_borderless_fullscreen() {
        let mut settings = GraphicsSettings::default();
        apply_form_factor_defaults(&deck(), false, &mut settings);
        assert!(settings.fullscreen && settings.windowed_fullscreen);
        assert_eq!(default_window_size(&deck()), (1280, 800));
    }

    #[test]
    fn saved_settings_on_a_deck_are_kept() {
        let mut settings = GraphicsSettings::default();
        apply_form_factor_defaults(&deck(), true, &mut settings);
        assert_eq!(settings, GraphicsSettings::default());
    }

    #[test]
    fn desktop_defaults_are_unchanged() {
        let desktop = PlatformProfile::default();
        let mut settings = GraphicsSettings::default();
        apply_form_factor_defaults(&desktop, false, &mut settings);
        assert_eq!(settings, GraphicsSettings::default());
        assert_eq!(default_window_size(&desktop), (1280, 720));
    }
}
