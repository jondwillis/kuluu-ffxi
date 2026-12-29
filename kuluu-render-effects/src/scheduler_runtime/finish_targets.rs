//! Whether an action finish has a target to play on
//! (docs/action-finish-unready-target-static-implement-2d89-w218-20261229.json).

use super::*;
use bevy::ecs::system::SystemParam;
use kuluu_render_actors::ffxi_actor_render::{FfxiRenderRoot, LookChangeGap};
use kuluu_render_core::components::{BodylessLook, EntityModel, LookComp, WorldEntity};
use kuluu_render_core::snapshot::SceneState;

type TargetModel = (
    Option<&'static WorldEntity>,
    Option<Ref<'static, LookComp>>,
    Option<&'static EntityModel>,
    Has<FfxiRenderRoot>,
    Has<BodylessLook>,
    Has<LookChangeGap>,
);

/// The models a finish's `main` needs when its effect file is ready.
#[derive(SystemParam)]
pub struct FinishTargets<'w, 's> {
    scene: Option<Res<'w, SceneState>>,
    time: Option<Res<'w, Time>>,
    models: Query<'w, 's, TargetModel>,
    unplayed: Option<ResMut<'w, SwinglessRounds>>,
}

impl FinishTargets<'_, '_> {
    /// Whether `main` starts. The pinned reference needs one target with a built model, and a
    /// look change frees the old model first. A finish without one releases its results.
    pub(super) fn admit(
        &mut self,
        caster: (u32, Entity),
        first: Option<Entity>,
        entries: &ActionTargets,
        q_scheds: &Query<&mut ActiveSchedulers>,
    ) -> bool {
        let (caster_id, caster) = caster;
        let mut known = entries.distinct().chain(first).peekable();
        if known.peek().is_none() || known.any(|target| self.ready(target, caster, q_scheds)) {
            return true;
        }
        if let Some(unplayed) = self.unplayed.as_deref_mut() {
            let now = self.time.as_deref().map_or(0.0, Time::elapsed_secs);
            unplayed.mark_finish(caster_id, now);
        }
        false
    }

    /// An actor that never took a look has no model to wait for. A busy actor keeps its old
    /// model through a look change, and the caster is busy until its finish starts.
    fn ready(
        &self,
        target: Entity,
        caster: Entity,
        q_scheds: &Query<&mut ActiveSchedulers>,
    ) -> bool {
        let Ok((world, look, model, root, bodyless, gap)) = self.models.get(target) else {
            return true;
        };
        if target == caster || model.is_none() {
            return true;
        }
        if gap || !(root || bodyless) {
            return false;
        }
        let Some(look) = look else {
            return true;
        };
        let reported = world.and_then(|world| {
            let entities = &self.scene.as_deref()?.snapshot.entities;
            entities.iter().find(|e| e.id == world.id)?.drawn_look()
        });
        let changes = look.is_changed() || reported.is_some_and(|reported| reported != look.0);
        !changes
            || q_scheds
                .get(target)
                .is_ok_and(ActiveSchedulers::in_busy_stage)
    }
}
