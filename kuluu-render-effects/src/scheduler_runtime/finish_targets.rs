//! Whether an action finish has a target to play on
//! (docs/action-finish-unready-target-static-implement-2d89-w218-20261229.json).

use super::*;
use bevy::ecs::system::SystemParam;
use kuluu_render_actors::ffxi_actor_render::{FfxiRenderRoot, LookChangeGap};
use kuluu_render_core::components::{
    BodylessLook, EntityModel, LookComp, ReplacedLook, WorldEntity,
};
use kuluu_render_core::snapshot::SceneState;

type TargetModel = (
    Option<&'static WorldEntity>,
    Option<Ref<'static, LookComp>>,
    Option<&'static ReplacedLook>,
    Option<&'static EntityModel>,
    Has<FfxiRenderRoot>,
    Has<BodylessLook>,
    Has<LookChangeGap>,
);

/// What an action finish plays when its effect file is ready.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FinishStart {
    Main,
    /// Only the Motion stages of `main`'s first update
    /// ([`ActiveScheduler::opening_motions`]).
    OpeningMotions,
    Nothing,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetState {
    Ready,
    /// The old model is still built, and a look change is to come.
    LookPending,
    NoModel,
}

/// The models a finish's `main` needs when its effect file is ready.
#[derive(SystemParam)]
pub struct FinishTargets<'w, 's> {
    scene: Option<Res<'w, SceneState>>,
    time: Option<Res<'w, Time>>,
    models: Query<'w, 's, TargetModel>,
    unplayed: Option<ResMut<'w, SwinglessRounds>>,
}

impl FinishTargets<'_, '_> {
    /// `main` needs one target with a built model, as in the pinned reference, where a look change
    /// frees the old model first. A finish without one releases its results. When a target still
    /// has its old model, the reference also shows the clip that `main` starts in its first update.
    pub(super) fn admit(
        &mut self,
        caster: (u32, Entity),
        first: Option<Entity>,
        entries: &ActionTargets,
        q_scheds: &Query<&mut ActiveSchedulers>,
    ) -> FinishStart {
        let (caster_id, caster) = caster;
        let mut start = None;
        for target in entries.distinct().chain(first) {
            match self.state(target, caster, q_scheds) {
                TargetState::Ready => return FinishStart::Main,
                TargetState::LookPending => start = Some(FinishStart::OpeningMotions),
                TargetState::NoModel => {
                    start.get_or_insert(FinishStart::Nothing);
                }
            }
        }
        let Some(start) = start else {
            return FinishStart::Main;
        };
        self.mark_unplayed(caster_id);
        start
    }

    /// The finish of `caster_id` starts no routine, so its held results show now.
    pub(super) fn release(&mut self, caster_id: u32) -> FinishStart {
        self.mark_unplayed(caster_id);
        FinishStart::Nothing
    }

    fn mark_unplayed(&mut self, caster_id: u32) {
        if let Some(unplayed) = self.unplayed.as_deref_mut() {
            let now = self.time.as_deref().map_or(0.0, Time::elapsed_secs);
            unplayed.mark_finish(caster_id, now);
        }
    }

    /// An actor that never took a look has no model to wait for. A busy actor keeps its old
    /// model through a look change, and the caster is busy until its finish starts.
    fn state(
        &self,
        target: Entity,
        caster: Entity,
        q_scheds: &Query<&mut ActiveSchedulers>,
    ) -> TargetState {
        let Ok((world, look, replaced, model, root, bodyless, gap)) = self.models.get(target)
        else {
            return TargetState::Ready;
        };
        if target == caster || model.is_none() {
            return TargetState::Ready;
        }
        if gap || !(root || bodyless) {
            return TargetState::NoModel;
        }
        let Some(look) = look else {
            return TargetState::Ready;
        };
        let reported = world.and_then(|world| {
            let entities = &self.scene.as_deref()?.snapshot.entities;
            entities.iter().find(|e| e.id == world.id)?.drawn_look()
        });
        let changes = look.is_changed()
            || reported.is_some_and(|reported| reported != ReplacedLook::source(replaced, &look));
        let holds = !changes
            || q_scheds
                .get(target)
                .is_ok_and(ActiveSchedulers::in_busy_stage);
        if holds {
            TargetState::Ready
        } else {
            TargetState::LookPending
        }
    }
}
