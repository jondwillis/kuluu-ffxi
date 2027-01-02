//! The actor that another actor looks at, which attach mode 26 takes as its target
//! (docs/charts/effects-stages-and-commands-ignored.md, "Attach frames of the rare modes").

use super::*;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::{Target, TrackedEntities};

#[derive(bevy::ecs::system::SystemParam)]
pub struct LookTargets<'w, 's> {
    actors: Query<'w, 's, &'static WorldEntity>,
    scene: Option<Res<'w, SceneState>>,
    tracked: Option<Res<'w, TrackedEntities>>,
    cursor: Option<Res<'w, Target>>,
}

impl LookTargets<'_, '_> {
    /// The own character looks at the cursor target. Every other actor looks at the one that the
    /// server names in its position update.
    pub(super) fn of(&self, actor: Entity) -> Option<Entity> {
        let id = self.actors.get(actor).ok()?.id;
        let snapshot = &self.scene.as_ref()?.snapshot;
        let target = if snapshot.self_char_id == Some(id) {
            self.cursor.as_ref()?.id?
        } else {
            let index = snapshot
                .entities
                .iter()
                .find(|e| e.id == id)
                .map(|e| e.face_target)
                .filter(|index| *index != 0)?;
            snapshot.entities.iter().find(|e| e.act_index == index)?.id
        };
        self.tracked.as_ref()?.by_id.get(&target).copied()
    }
}
