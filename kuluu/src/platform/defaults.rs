//! Defaults that depend on the form factor. Saved user settings always win.

use bevy::window::WindowResolution;
use kuluu_render::graphics_settings::GraphicsSettings;

use super::{FormFactor, Os, PlatformProfile};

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

/// The initial window, one pixel per unit under gamescope. Gamescope reports a
/// display 100 x 150 mm in size whatever the panel is. winit then derives a scale
/// near 2.6 and opens a 3307 x 2067 window on a 1280 x 800 screen.
pub fn initial_resolution(profile: &PlatformProfile, size: (u32, u32)) -> WindowResolution {
    let resolution = WindowResolution::new(size.0, size.1);
    if profile.gamescope {
        resolution.with_scale_factor_override(1.0)
    } else {
        resolution
    }
}

/// Whether the GPU builds the mesh draw lists. `choice` is `FFXI_GPU_PREPROCESS`:
/// `0` selects the CPU and any other value the GPU.
///
/// The GPU path adds compute dispatches for each view, shadow views included, and
/// wgpu tracks every live buffer for each dispatch. That cost is on the CPU, so it
/// is off where the CPU limits the frame rate: macOS and the Steam Deck.
pub fn gpu_mesh_preprocessing(profile: &PlatformProfile, choice: Option<&str>) -> bool {
    match choice {
        Some(choice) => choice != "0",
        None => profile.os != Os::MacOs && profile.form_factor != FormFactor::SteamDeck,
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
    fn gamescope_does_not_scale_the_window_up() {
        let game_mode = PlatformProfile {
            gamescope: true,
            ..deck()
        };
        let mut resolution = initial_resolution(&game_mode, (1280, 800));
        resolution.set_scale_factor(2.5833);
        assert_eq!(resolution.physical_width(), 1280);
        assert_eq!(resolution.physical_height(), 800);
        let desktop_mode = initial_resolution(&deck(), (1280, 800));
        assert_eq!(desktop_mode.scale_factor_override(), None);
    }

    #[test]
    fn the_cpu_builds_draw_lists_on_a_deck_and_a_mac_unless_overridden() {
        let on = |os, form_factor, choice| {
            let profile = PlatformProfile {
                os,
                form_factor,
                ..PlatformProfile::default()
            };
            gpu_mesh_preprocessing(&profile, choice)
        };
        assert!(!on(Os::Linux, FormFactor::SteamDeck, None));
        assert!(!on(Os::MacOs, FormFactor::Desktop, None));
        assert!(on(Os::Linux, FormFactor::Desktop, None));
        assert!(on(Os::Linux, FormFactor::SteamDeck, Some("1")));
        assert!(!on(Os::Linux, FormFactor::Desktop, Some("0")));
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
