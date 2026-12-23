//! The grammar of `/localsettings <name> <value>`: which Config value each form writes.
//! Values, accepted words and clamps were measured on the reference
//! (docs/localsettings-command-observations-20261223.json).

use kuluu_render::hud::config_page::ConfigKey;

use super::config_pages::{CHARACTER_MODELS, CLIPPING_PLANE};

const SHADOWS: ConfigKey = ConfigKey::new("shadows");
const FOOTSTEP_EFFECTS: ConfigKey = ConfigKey::new("footstep_effects");
/// Value 1 is PC Armor Display Static, which `hidearmor on` selects.
pub(super) const PC_ARMOR_DISPLAY: ConfigKey = ConfigKey::new("pc_armor_display");
/// Value 1 is blurring on. No Config page row holds it.
pub(super) const BLUR_EFFECT: ConfigKey = ConfigKey::new("blur_effect");

/// `distance` takes 0 to 10; the Clipping Plane slider takes 0 to 25.
const DISTANCE_MAX: i64 = 10;
const CLIPPING_PLANE_MAX: i64 = 25;
/// The Character Models Displayed slider's range.
const MODELS_RANGE: (i64, i64) = (25, 50);

/// What one typed line asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LocalSetting {
    /// Writes a Config value and prints nothing.
    Field(ConfigKey, u16),
    /// Sets or, with `None`, toggles; prints the state.
    HideArmor(Option<bool>),
    Blur(Option<bool>),
    /// The two-line command error.
    Error,
}

/// `args` is the line after the command word.
pub(super) fn parse(args: &str) -> LocalSetting {
    let mut words = args.split_whitespace();
    let Some(name) = words.next() else {
        return LocalSetting::Error;
    };
    let value = words.next();
    let is = |word: &str, expected: &str| word.eq_ignore_ascii_case(expected);
    let number = |word: &str, low: i64, high: i64| leading_integer(word).clamp(low, high);
    let switch = |value: Option<&str>| match value {
        None => Some(None),
        Some(word) if is(word, "on") => Some(Some(true)),
        Some(word) if is(word, "off") => Some(Some(false)),
        Some(_) => None,
    };
    match (name.to_ascii_lowercase().as_str(), value) {
        ("distance", Some(word)) => {
            let slider = number(word, 0, DISTANCE_MAX) * CLIPPING_PLANE_MAX / DISTANCE_MAX;
            LocalSetting::Field(CLIPPING_PLANE, slider as u16)
        }
        ("charanum", Some(word)) => LocalSetting::Field(
            CHARACTER_MODELS,
            number(word, MODELS_RANGE.0, MODELS_RANGE.1) as u16,
        ),
        ("shadows", Some(word)) if is(word, "high") => LocalSetting::Field(SHADOWS, 0),
        ("shadows", Some(word)) if is(word, "normal") => LocalSetting::Field(SHADOWS, 1),
        ("shadows", Some(word)) if is(word, "off") => LocalSetting::Field(SHADOWS, 2),
        ("footeffect", Some(word)) if is(word, "on") => LocalSetting::Field(FOOTSTEP_EFFECTS, 1),
        ("footeffect", Some(word)) if is(word, "off") => LocalSetting::Field(FOOTSTEP_EFFECTS, 0),
        ("hidearmor", value) => switch(value).map_or(LocalSetting::Error, LocalSetting::HideArmor),
        ("blureffect", value) => switch(value).map_or(LocalSetting::Error, LocalSetting::Blur),
        _ => LocalSetting::Error,
    }
}

/// The reference reads a number as far as the digits go: `2.5` is 2 and `abc` is 0.
fn leading_integer(word: &str) -> i64 {
    let (sign, digits) = match word.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, word.strip_prefix('+').unwrap_or(word)),
    };
    let magnitude = digits
        .bytes()
        .take_while(u8::is_ascii_digit)
        .fold(0_i64, |acc, digit| {
            acc.saturating_mul(10)
                .saturating_add(i64::from(digit - b'0'))
        });
    sign * magnitude
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_scales_and_clamps_onto_the_clipping_slider() {
        for (word, slider) in [
            ("0", 0),
            ("1", 2),
            ("3", 7),
            ("4", 10),
            ("5", 12),
            ("9", 22),
            ("10", 25),
            ("24", 25),
            ("-1", 0),
            ("2.5", 5),
            ("abc", 0),
        ] {
            assert_eq!(
                parse(&format!("distance {word}")),
                LocalSetting::Field(CLIPPING_PLANE, slider),
                "{word}"
            );
        }
    }

    #[test]
    fn charanum_clamps_to_the_models_slider() {
        for (word, models) in [("4", 25), ("30", 30), ("49", 49), ("100", 50), ("abc", 25)] {
            assert_eq!(
                parse(&format!("charanum {word}")),
                LocalSetting::Field(CHARACTER_MODELS, models),
                "{word}"
            );
        }
    }

    #[test]
    fn shadows_and_footsteps_take_only_the_observed_words() {
        assert_eq!(parse("shadows high"), LocalSetting::Field(SHADOWS, 0));
        assert_eq!(parse("shadows normal"), LocalSetting::Field(SHADOWS, 1));
        assert_eq!(parse("shadows off"), LocalSetting::Field(SHADOWS, 2));
        assert_eq!(
            parse("footeffect on"),
            LocalSetting::Field(FOOTSTEP_EFFECTS, 1)
        );
        assert_eq!(
            parse("footeffect off"),
            LocalSetting::Field(FOOTSTEP_EFFECTS, 0)
        );
        for line in [
            "shadows",
            "shadows on",
            "shadows 2",
            "footeffect",
            "footeffect low",
        ] {
            assert_eq!(parse(line), LocalSetting::Error, "{line}");
        }
    }

    #[test]
    fn armor_and_blur_toggle_bare_and_refuse_other_words() {
        assert_eq!(parse("hidearmor"), LocalSetting::HideArmor(None));
        assert_eq!(parse("hidearmor on"), LocalSetting::HideArmor(Some(true)));
        assert_eq!(parse("blureffect off"), LocalSetting::Blur(Some(false)));
        for line in [
            "",
            "hidearmor 1",
            "blureffect banana",
            "distance",
            "charanum",
            "nothing",
        ] {
            assert_eq!(parse(line), LocalSetting::Error, "{line:?}");
        }
    }
}
