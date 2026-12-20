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

/// FFXI status effect id of Invisible, as carried in the own status list.
pub const EFFECT_INVISIBLE: u16 = 69;

/// Opacity of the own body under Invisible: model alpha 0x27 over the neutral 0x80, the colour
/// the reference gives the own player at 0x10097491 inside its per-actor pass 0x100973f0
/// (`0x27808080`, other actors get `0x00808080`).
pub const SELF_TRANSLUCENT_OPACITY: f32 = 39.0 / 128.0;

/// How an actor is drawn.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActorVisibility {
    /// Drawn as usual, with its nameplate.
    #[default]
    Shown,
    /// The own character under Invisible: translucent body and shadow kept, no nameplate.
    SelfTranslucent,
    /// Not drawn and no nameplate. Targeting is untouched.
    Hidden,
}

impl ActorVisibility {
    /// The decision for one actor.
    ///
    /// `invisible` is the player-invisibility bit of the entity or, for the own character, an
    /// Invisible status effect. `event_hide` is the running event withholding this character.
    pub fn decide(is_self: bool, invisible: bool, event_hide: bool) -> Self {
        if is_self {
            if invisible {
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

    /// The body opacity this decision gives, multiplied into the actor's composite gain.
    pub fn body_opacity(self) -> f32 {
        match self {
            Self::SelfTranslucent => SELF_TRANSLUCENT_OPACITY,
            Self::Shown | Self::Hidden => 1.0,
        }
    }

    /// Whether the decision changes how the body draws, so the actor needs a composite draw.
    pub fn translucent(self) -> bool {
        self == Self::SelfTranslucent
    }

    /// Whether the nameplate is withheld.
    pub fn hides_nameplate(self) -> bool {
        self != Self::Shown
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
            ActorVisibility::decide(true, false, false),
            ActorVisibility::Shown
        );
        assert_eq!(
            ActorVisibility::decide(true, true, false),
            ActorVisibility::SelfTranslucent
        );
        assert_eq!(
            ActorVisibility::decide(false, true, false),
            ActorVisibility::Hidden
        );
        assert_eq!(
            ActorVisibility::decide(false, false, true),
            ActorVisibility::Hidden
        );
    }

    #[test]
    fn self_keeps_name_rules() {
        let s = ActorVisibility::SelfTranslucent;
        assert!(s.hides_nameplate() && !s.hides_model() && s.translucent());
        assert!(s.body_opacity() < 0.5);
        assert!(!ActorVisibility::Shown.hides_nameplate());
        assert_eq!(ActorVisibility::Shown.body_opacity(), 1.0);
    }
}
