//! Publishes the outlined actors of each frame for [`kuluu_render_gfx::outline_pass`].
//!
//! [`ActorOutlinePlugin`] owns [`ActorOutlines`] and the outline tag of every actor part. An actor
//! is outlined while its model carries an outline list, one of its parts is in view, and
//! [`blur_effect_on`]. Every other actor part has tag zero, so an omitted plugin, a changed
//! setting or a despawn leaves nothing to draw.

use std::collections::HashSet;

use bevy::camera::visibility::VisibilitySystems;
use bevy::prelude::*;
use kuluu_render_core::config_values::ConfigFieldValues;
use kuluu_render_gfx::outline_pass::{
    blur_effect_on, outline_tag, ring_copies, ActorOutlines, MAX_OUTLINED_ACTORS,
};
use kuluu_render_gfx::skinned_ffxi_material::{FfxiInstanceSlot, FfxiSkinRegistry};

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
        let copies = actor
            .outline()
            .filter(|_| enabled && published.len() < MAX_OUTLINED_ACTORS)
            .map(|outline| ring_copies(outline, time.elapsed_secs()))
            .filter(|copies| !copies.is_empty())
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
        let tag = match copies {
            Some(copies) => {
                published.push(copies);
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
