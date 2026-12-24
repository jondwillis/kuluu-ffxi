//! Publishes the outlined actors of each frame for [`kuluu_render_gfx::outline_pass`].
//!
//! [`ActorOutlinePlugin`] owns [`ActorOutlines`] and the outline tag of every actor part. An actor
//! is outlined while its model carries an outline list, one of its parts is in view, and
//! [`blur_effect_on`]. Every other actor part has tag zero, so an omitted plugin, a changed
//! setting or a despawn leaves nothing to draw.
//!
//! [`OutlinedActors`] tells the fade owner ([`crate::actor_arrival`]) which bodies stay solid while
//! they fade. The fade alpha comes back through the composite gain of the actor's parts.

use std::collections::HashSet;

use bevy::camera::visibility::VisibilitySystems;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use ffxi_dat::fixed_light::ModelOutline;
use kuluu_render_core::config_values::ConfigFieldValues;
use kuluu_render_gfx::outline_pass::{
    blur_effect_on, outline_tag, ring_copies, ActorOutline, ActorOutlines, MAX_OUTLINED_ACTORS,
};
use kuluu_render_gfx::skinned_ffxi_material::{FfxiInstanceSlot, FfxiSkinRegistry};

use crate::actor_arrival::DEPARTED_GAIN;
use crate::ffxi_actor_render::FfxiRenderActor;

/// Baseline owner of the actor outlines.
pub struct ActorOutlinePlugin;

impl Plugin for ActorOutlinePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActorOutlines>().add_systems(
            PostUpdate,
            publish_actor_outlines.after(VisibilitySystems::CheckVisibility),
        );
    }
}

/// The outline list of `actor`, when it lists a copy to draw.
fn drawable_outline(actor: &FfxiRenderActor) -> Option<&ModelOutline> {
    actor.outline().filter(|outline| !outline.ring().is_empty())
}

/// The actors whose outline is drawn, wherever they stand.
#[derive(SystemParam)]
pub(crate) struct OutlinedActors<'w, 's> {
    actors: Query<'w, 's, &'static FfxiRenderActor>,
    config: Option<Res<'w, ConfigFieldValues>>,
    owner: Option<Res<'w, ActorOutlines>>,
}

impl OutlinedActors<'_, '_> {
    pub(crate) fn contains(&self, actor_root: Entity) -> bool {
        self.owner.is_some()
            && blur_effect_on(self.config.as_deref())
            && self
                .actors
                .get(actor_root)
                .is_ok_and(|actor| drawable_outline(actor).is_some())
    }
}

/// The alpha of an actor's body under its fade, or `None` when the fade hides it.
fn body_alpha(registry: &FfxiSkinRegistry, actor: &FfxiRenderActor) -> Option<f32> {
    let gain = actor
        .instance_slots()
        .first()
        .map_or(0.0, |&slot| registry.instance(slot).composite_gain);
    // Zero is the gain of an actor that carries no fade.
    if gain == 0.0 {
        return Some(1.0);
    }
    (gain > DEPARTED_GAIN).then_some(gain.min(1.0))
}

fn publish_actor_outlines(
    time: Res<Time>,
    config: Option<Res<ConfigFieldValues>>,
    actors: Query<&FfxiRenderActor>,
    parts: Query<(&FfxiInstanceSlot, &ViewVisibility)>,
    registry: Option<ResMut<FfxiSkinRegistry>>,
    mut outlines: ResMut<ActorOutlines>,
) {
    let Some(mut registry) = registry else {
        return;
    };
    let enabled = blur_effect_on(config.as_deref());
    let mut in_view: Option<HashSet<u32>> = None;
    let mut published = Vec::new();
    for actor in &actors {
        let outline = drawable_outline(actor)
            .filter(|_| enabled && published.len() < MAX_OUTLINED_ACTORS)
            .and_then(|outline| {
                Some(ActorOutline {
                    copies: ring_copies(outline, time.elapsed_secs_wrapped()),
                    body_alpha: body_alpha(&registry, actor)?,
                })
            })
            .filter(|_| {
                let in_view = in_view.get_or_insert_with(|| {
                    parts
                        .iter()
                        .filter(|(_, visibility)| visibility.get())
                        .map(|(slot, _)| slot.0)
                        .collect()
                });
                actor.instance_slots().iter().any(|s| in_view.contains(s))
            });
        let tag = match outline {
            Some(outline) => {
                published.push(outline);
                outline_tag(published.len() - 1)
            }
            None => 0.0,
        };
        for &slot in actor.instance_slots() {
            registry.set_instance_outline_tag(slot, tag);
        }
    }
    outlines.set_if_neq(ActorOutlines(published));
}

#[cfg(test)]
mod tests;
