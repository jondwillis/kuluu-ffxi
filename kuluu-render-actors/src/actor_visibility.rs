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

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_gfx::fade_alpha::FadeAlpha;

/// Opacity of the own body while the server flags it invisible: actor colour alpha 0x27 over
/// the neutral 0x80, the value the reference gives the own player.
pub const SELF_TRANSLUCENT_OPACITY: f32 = 39.0 / 128.0;

/// The reference draws an actor colour alpha stronger than its value: frames at near-camera
/// factors 0.63, 0.71 and 0.83 fit display alphas 0.80, 0.89 and 0.98 over a bright backdrop
/// (docs/near-camera-fade-alpha-paired-implement-b978-w38-20261223.json), factors 0.17 to 0.67
/// fit the same gain over a dark one
/// (docs/near-camera-fade-paired-observation-implement-084c-w216-20261224.json), and the own
/// invisible colour 0.305 fits 0.38
/// (docs/own-invisible-body-alpha-paired-implement-c399-w64-20261224.json).
const ACTOR_COLOUR_ALPHA_GAIN: f32 = 1.25;

/// Exponent that approximates a stored-byte blend where the target blends linear light. Without
/// it a dark body over a bright backdrop looks much too faint. It is fitted on one frame pair,
/// the Ancestry Moogle at opacity 0.375
/// (docs/ancestry-moogle-ghost-display-impl-anc-ghost-20261208.json). It draws the actor too
/// solid over a dark backdrop, and no exponent fits both
/// (docs/near-camera-fade-blend-model-implement-084c-w232-20261224.json).
const LINEAR_LIGHT_FADE_EXPONENT: f32 = 0.57;

/// The linear-light blend alpha that approximates a reference opacity.
pub(crate) fn linear_blend_alpha(opacity: f32) -> f32 {
    opacity.powf(LINEAR_LIGHT_FADE_EXPONENT)
}

/// The opacity the reference draws for an actor colour alpha of `alpha`, where 1 is the
/// neutral byte 0x80.
pub(crate) fn actor_colour_opacity(alpha: f32) -> f32 {
    (alpha * ACTOR_COLOUR_ALPHA_GAIN).min(1.0)
}

/// The blend alphas of an actor whose reference colour alpha is `alpha`.
pub(crate) fn actor_colour_blend_alpha(alpha: f32) -> FadeAlpha {
    let opacity = actor_colour_opacity(alpha);
    FadeAlpha {
        stored_bytes: opacity,
        linear_light: linear_blend_alpha(opacity),
    }
}

/// The owners that withhold an actor's model: the server's invisible flag and the event hide of
/// other players. A model that loads for a withheld actor must spawn hidden, because
/// [`crate::scene::apply_invis_flag_system`] can run before it in the same frame.
#[derive(SystemParam)]
pub struct WithheldActors<'w> {
    table: Option<Res<'w, EntityTable>>,
    event_pcs: Option<Res<'w, crate::event_other_pcs::EventOtherPcHide>>,
}

impl WithheldActors<'_> {
    /// Whether the new model of `entity` spawns hidden.
    pub fn hides_model(&self, entity: &WorldEntity) -> bool {
        let Some(table) = self.table.as_deref() else {
            return false;
        };
        let hide = self.event_pcs.as_deref();
        ActorVisibility::decide(
            table.is_self(entity.id),
            table.get(entity.id).is_some_and(|r| r.invis_flag()),
            crate::event_other_pcs::event_withholds(hide, table, entity),
            hide.is_some_and(|hide| hide.self_participates(table)),
        )
        .hides_model()
    }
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
            if event_hide {
                Self::Hidden
            } else if invisible && self_participant {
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

    /// The alphas this decision gives the body, multiplied into the actor's composite gain.
    pub fn body_fade(self) -> FadeAlpha {
        match self {
            Self::SelfTranslucent | Self::SelfTranslucentNamed => {
                actor_colour_blend_alpha(SELF_TRANSLUCENT_OPACITY)
            }
            Self::Shown | Self::Hidden => FadeAlpha::OPAQUE,
        }
    }

    /// The display alpha of [`Self::body_fade`].
    pub fn body_opacity(self) -> f32 {
        self.body_fade().stored_bytes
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

    /// Reference display alphas at the recorded eye distances.
    #[test]
    fn a_near_actor_draws_at_the_recorded_display_alpha() {
        use crate::near_camera_fade::{
            near_camera_factor, NEAR_CAMERA_FADE_FAR, NEAR_CAMERA_FADE_NEAR,
        };
        let drawn = |horizontal| {
            actor_colour_blend_alpha(near_camera_factor(
                horizontal,
                NEAR_CAMERA_FADE_NEAR,
                NEAR_CAMERA_FADE_FAR,
            ))
            .stored_bytes
        };
        for (horizontal, recorded) in [(0.406, 0.83), (0.356, 0.62), (0.306, 0.42), (0.256, 0.21)] {
            let alpha = drawn(horizontal);
            assert!((alpha - recorded).abs() < 0.04, "{horizontal}: {alpha}");
        }
        assert_eq!(drawn(0.2), 0.0);
        assert_eq!(drawn(0.456), 1.0, "opaque before the factor reaches 1");
        assert_eq!(drawn(0.5), 1.0);
    }

    #[test]
    fn the_colour_alpha_gain_scales_the_display_alpha_and_stops_at_opaque() {
        for (alpha, want) in [
            (0.0, 0.0),
            (1.0 / 6.0, 0.208),
            (1.0 / 3.0, 0.417),
            (0.5, 0.625),
            (2.0 / 3.0, 0.833),
            (0.83, 1.0),
            (48.0 / 128.0, 0.469),
        ] {
            let drawn = actor_colour_blend_alpha(alpha).stored_bytes;
            assert!((drawn - want).abs() < 0.001, "{alpha}: {drawn}");
        }
    }

    /// An HDR view without the byte-space target draws `linear_light`. The expected values are
    /// the alphas of the linear-light blend that came before the stored-byte one: exponent 0.57
    /// on the near, event and invisible fades, none on a routine colour
    /// (docs/near-camera-fade-check-implement-084c-w283-20261225.json).
    #[test]
    fn a_view_without_the_byte_space_target_keeps_the_linear_light_alphas() {
        use crate::ffxi_actor_render::CutsceneOpacity;
        use crate::routine_colour::RoutineActorColour;
        let pin = |what: &str, fade: FadeAlpha, stored_bytes: f32, linear_light: f32| {
            assert!(
                (fade.stored_bytes - stored_bytes).abs() < 0.001
                    && (fade.linear_light - linear_light).abs() < 0.001,
                "{what}: {fade:?}"
            );
        };
        for (factor, stored_bytes, linear_light) in [
            (0.5, 0.625, 0.765),
            (1.0 / 3.0, 0.417, 0.607),
            (1.0 / 6.0, 0.208, 0.409),
        ] {
            let fade = actor_colour_blend_alpha(factor);
            pin("near camera", fade, stored_bytes, linear_light);
        }
        let invisible = ActorVisibility::SelfTranslucent.body_fade();
        pin("own invisible body", invisible, 0.381, 0.577);
        for (opacity, stored_bytes, linear_light) in [(0.375, 0.469, 0.572), (0.9, 1.0, 0.942)] {
            let fade = CutsceneOpacity(opacity).fade_alpha();
            pin("event opacity", fade, stored_bytes, linear_light);
        }
        // Colour alpha byte 25 is the routine value 0.168.
        let routine = RoutineActorColour::starting([128.0; 4], [128, 128, 128, 25], 0, false);
        pin("routine colour", routine.fade_alpha(), 0.168, 0.168);
    }

    #[test]
    fn self_keeps_name_rules() {
        let s = ActorVisibility::SelfTranslucent;
        assert!(s.hides_nameplate() && !s.hides_model() && s.translucent());
        assert!((s.body_opacity() - 0.381).abs() < 0.001);
        assert!(!ActorVisibility::Shown.hides_nameplate());
        assert_eq!(ActorVisibility::Shown.body_opacity(), 1.0);
    }

    #[test]
    fn a_withheld_own_character_is_hidden() {
        for (invisible, participant) in [(false, false), (true, false), (true, true)] {
            assert_eq!(
                ActorVisibility::decide(true, invisible, true, participant),
                ActorVisibility::Hidden
            );
        }
    }
}
