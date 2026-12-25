//! The one visibility decision of each actor.
//!
//! [`crate::scene::apply_invis_flag_system`] publishes an [`ActorVisibility`] on every wire
//! entity after the entity table and the own status effects reconcile. The model root, the
//! composite colour ([`crate::actor_arrival`]) and the nameplate pass read it. The arrival
//! fade and the routine colour stay separate owners of their own gains and multiply with the
//! opacity this decision gives.
//!
//! The decision itself is data, not a plugin: it lives with the actor integration that
//! publishes it.

use bevy::prelude::*;

/// Opacity of the own body while the server flags it invisible: actor colour alpha 0x27 over
/// the neutral 0x80, the value the reference gives the own player.
pub const SELF_TRANSLUCENT_OPACITY: f32 = 39.0 / 128.0;

/// Exponent that turns a reference actor opacity into the alpha Kuluu blends with.
///
/// The reference blends display-encoded colours and Kuluu blends linear light, so the same
/// alpha looks much fainter in Kuluu. Paired frames of the Ancestry Moogle "Display
/// translucently" row (0x6C value 48, opacity 0.375) fit alpha 0.43 in display values and
/// 0.57 in linear light on the reference, against 0.37 linear in Kuluu
/// (docs/ancestry-moogle-ghost-display-impl-anc-ghost-20261208.json). `0.375^0.57` is 0.57,
/// and the curve keeps 0 and 1 fixed. Only that one value is measured for the exponent;
/// intermediate fade frames and other opacity sources follow the same curve.
const DISPLAY_OPACITY_BLEND_EXPONENT: f32 = 0.57;

/// The reference draws an actor colour alpha stronger than its value: frames at near-camera
/// factors 0.63, 0.71 and 0.83 fit display alphas 0.80, 0.89 and 0.98
/// (docs/near-camera-fade-alpha-paired-implement-b978-w38-20261223.json), and the own
/// invisible colour 0.305 fits 0.38
/// (docs/own-invisible-body-alpha-paired-implement-c399-w64-20261224.json).
const ACTOR_COLOUR_ALPHA_GAIN: f32 = 1.25;

/// The linear-light blend alpha that draws a reference opacity at the reference strength.
pub(crate) fn linear_blend_alpha(opacity: f32) -> f32 {
    opacity.powf(DISPLAY_OPACITY_BLEND_EXPONENT)
}

/// The opacity the reference draws for an actor colour alpha of `alpha`, where 1 is the
/// neutral byte 0x80.
pub(crate) fn actor_colour_opacity(alpha: f32) -> f32 {
    (alpha * ACTOR_COLOUR_ALPHA_GAIN).min(1.0)
}

/// The linear-light blend alpha of an actor whose reference colour alpha is `alpha`.
pub(crate) fn actor_colour_blend_alpha(alpha: f32) -> f32 {
    linear_blend_alpha(actor_colour_opacity(alpha))
}

/// How an actor is drawn.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActorVisibility {
    /// Drawn as usual, with its nameplate.
    #[default]
    Shown,
    /// The own character while invisible (GM hide or the Invisible effect): translucent body
    /// and shadow kept, no nameplate.
    SelfTranslucent,
    /// The invisible own character while it takes part in a running event: the same
    /// translucent body, and the nameplate shows (the reference sets the own-actor participant
    /// flag when the event admits the player, and that flag lifts the plate hide).
    SelfTranslucentNamed,
    /// Not drawn and no nameplate. Targeting is untouched.
    Hidden,
}

impl ActorVisibility {
    /// The decision for one actor.
    ///
    /// `invisible` is the player-invisibility bit of the entity. `event_hide` is the running event withholding this character.
    /// `self_participant` is the own character taking part in the running event.
    pub fn decide(
        is_self: bool,
        invisible: bool,
        event_hide: bool,
        self_participant: bool,
    ) -> Self {
        if is_self {
            if invisible && self_participant {
                Self::SelfTranslucentNamed
            } else if invisible {
                Self::SelfTranslucent
            } else {
                Self::Shown
            }
        } else if invisible || event_hide {
            Self::Hidden
        } else {
            Self::Shown
        }
    }

    /// The blend alpha this decision gives the body, multiplied into the actor's composite gain.
    pub fn body_opacity(self) -> f32 {
        match self {
            Self::SelfTranslucent | Self::SelfTranslucentNamed => {
                actor_colour_blend_alpha(SELF_TRANSLUCENT_OPACITY)
            }
            Self::Shown | Self::Hidden => 1.0,
        }
    }

    /// Whether the decision changes how the body draws, so the actor needs a composite draw.
    pub fn translucent(self) -> bool {
        matches!(self, Self::SelfTranslucent | Self::SelfTranslucentNamed)
    }

    /// Whether the nameplate is withheld.
    pub fn hides_nameplate(self) -> bool {
        matches!(self, Self::SelfTranslucent | Self::Hidden)
    }

    /// Whether the model root is hidden.
    pub fn hides_model(self) -> bool {
        self == Self::Hidden
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_states() {
        assert_eq!(
            ActorVisibility::decide(true, false, false, false),
            ActorVisibility::Shown
        );
        assert_eq!(
            ActorVisibility::decide(true, true, false, false),
            ActorVisibility::SelfTranslucent
        );
        assert_eq!(
            ActorVisibility::decide(false, true, false, false),
            ActorVisibility::Hidden
        );
        assert_eq!(
            ActorVisibility::decide(false, false, true, false),
            ActorVisibility::Hidden
        );
    }

    #[test]
    fn own_participant_under_invisible_shows_the_plate_on_a_translucent_body() {
        let n = ActorVisibility::decide(true, true, false, true);
        assert_eq!(n, ActorVisibility::SelfTranslucentNamed);
        assert!(!n.hides_nameplate() && !n.hides_model() && n.translucent());
        assert_eq!(
            n.body_opacity(),
            ActorVisibility::SelfTranslucent.body_opacity()
        );
        assert_eq!(
            ActorVisibility::decide(true, false, false, true),
            ActorVisibility::Shown
        );
        assert_eq!(
            ActorVisibility::decide(false, true, false, true),
            ActorVisibility::Hidden
        );
    }

    #[test]
    fn self_keeps_name_rules() {
        let s = ActorVisibility::SelfTranslucent;
        assert!(s.hides_nameplate() && !s.hides_model() && s.translucent());
        // 39/128 draws at display alpha 0.38, which is 0.58 in linear light.
        assert!((s.body_opacity() - 0.577).abs() < 0.005);
        assert!(!ActorVisibility::Shown.hides_nameplate());
        assert_eq!(ActorVisibility::Shown.body_opacity(), 1.0);
    }
}
