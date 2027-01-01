//! The caster and target colour stages of routines, held as one typed colour per actor.
//!
//! Opcodes `0x29` (caster) and `0x2A` (target) start a colour task that moves the actor's
//! colour to the stage's RGBA over the stage's frames; 0 frames means at once. The task
//! outlives the routine that started it. A later stage on the same actor replaces it, and the
//! new task starts from the colour the old one had reached. Opcodes `0xA0` and `0xA1` are the
//! same stages with a task that writes its target colour when it is destroyed
//! ([`RoutineActorColour::finishes_on_end`]). The alpha byte scales the body
//! opacity on the reference curve ([`RoutineActorColour::drawn_opacity`]), and
//! [`crate::actor_arrival::BaselineActorFadePlugin`] multiplies it with its own fades.
//! The RGB bytes scale only the ambient lighting term of the body ([`RoutineActorColour::ambient_multiplier`]).
//!
//! Stage `0x88` locks an actor against the colour stages of other routines: such a stage sets no
//! colour, but it still ends the running task, and a finishing stage's own task still writes its
//! target. `0xB1`/`0xB2` write neutral to a defeated actor
//! (docs/charts/effects-routine-colour-stage.md).
//!
//! The event fade 0x6C writes the alpha byte of the same colour, so the later of an event fade and
//! a colour stage owns the opacity and starts from the value the other one left
//! ([`crate::ffxi_actor_render::CutsceneOpacity`], docs/charts/effects-routine-colour-stage.md).
//!
//! The component sits on the wire entity, which survives a look publication that replaces
//! the render root. A publication of another NPC model file ends it, because the reference
//! keeps the colour on the model object and a new model starts neutral
//! (docs/event36-actor-draw-causes-implement-084c-w297-20261225.json). A revival, the entity's
//! removal and a zone teardown also end it. Mount departures keep their own presentation and are
//! not given a colour.
//! Rule sources: `docs/synmob-dead-routine-fade-research-20261211.md` and
//! `docs/actor-colour-tint-reference-observations-20261221.md`,
//! `docs/trove-chest-kesu-fade-static-trace-implement-0e8f-w30-20261224.json` and
//! `docs/actor-colour-start-alpha-reference-observations-implement-0e8f-w36-20261224.json`.

use std::collections::{HashMap, HashSet};

use bevy::prelude::*;
use ffxi_dat::scheduler::StageKind;
use kuluu_snapshot::EntityKind;

use crate::defeat_latch::DeadFromAction;
use crate::ffxi_actor_render::{
    ActorLookPublished, CutsceneOpacity, CutsceneTranspar, FfxiRenderActor, FfxiRenderRoot,
};
use crate::routine_timeline::SchedulerStageEvent;
use crate::scene::mount_actor_rider;
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_gfx::fade_alpha::FadeAlpha;

/// The channel value that leaves an actor's colour unchanged.
const NEUTRAL_CHANNEL: f32 = 128.0;

/// The colour an actor has before any stage ran: the reference builds a model with all four
/// bytes at 0x80.
const INITIAL_COLOUR: [f32; 4] = [NEUTRAL_CHANNEL; 4];

/// The colour alpha, over the neutral byte, from which a routine colour draws the body opaque.
const OPAQUE_FROM_ALPHA: f32 = 0.8;

/// The drawn opacity per unit of colour alpha below [`OPAQUE_FROM_ALPHA`]. The reference drew an
/// opaque chest down to 0.8, stepped to about 0.64 and then fell linearly, in three reveals
/// (docs/trove-chest-fade-same-session-implement-084c-w360-20261225.json). The cause of the step
/// is not known. The near-camera and own-invisible colours use their own gain
/// ([`crate::actor_visibility`]), which their paired records fit.
const FADING_GAIN: f32 = 0.86;

/// The opacity the reference draws for a routine colour alpha of `alpha`, where 1 is the neutral
/// byte 0x80.
fn routine_colour_opacity(alpha: f32) -> f32 {
    if alpha >= OPAQUE_FROM_ALPHA {
        1.0
    } else {
        FADING_GAIN * alpha
    }
}

/// Orders the colour systems: stage consumption, then the colour update.
/// The actor fade composition runs after this set in the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct RoutineColourSystems;

/// The colour task an actor carries, on its wire entity.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct RoutineActorColour {
    /// The colour when the task started, in the DAT byte scale (128 is neutral).
    pub from: [f32; 4],
    /// The colour the task moves to.
    pub to: [u8; 4],
    /// Task length in routine frames. 0 means the colour changes at once.
    pub frames: u16,
    /// Routine frames since the task started.
    pub elapsed_frames: f32,
    /// The actor was dead when the task started. A revival then ends the task.
    pub set_while_dead: bool,
    /// Destroying the task writes `to`, so a cut fade jumps to its target.
    pub finishes_on_end: bool,
}

impl RoutineActorColour {
    pub fn starting(from: [f32; 4], to: [u8; 4], frames: u16, set_while_dead: bool) -> Self {
        Self {
            from,
            to,
            frames,
            elapsed_frames: 0.0,
            set_while_dead,
            finishes_on_end: false,
        }
    }

    /// This task with the finish-on-end flag of its stage.
    pub fn finishing_on_end(self, finishes_on_end: bool) -> Self {
        Self {
            finishes_on_end,
            ..self
        }
    }

    /// The colour the actor keeps when this task is destroyed now.
    pub fn colour_on_end(&self) -> [f32; 4] {
        if self.finishes_on_end {
            self.to.map(f32::from)
        } else {
            self.current()
        }
    }

    /// This task destroyed: a settled task that holds [`RoutineActorColour::colour_on_end`].
    pub fn ended(&self) -> Self {
        let colour = self.colour_on_end();
        Self::starting(
            colour,
            colour.map(|byte| byte as u8),
            0,
            self.set_while_dead,
        )
    }

    /// The colour of a model built for a special spawn: neutral RGB at alpha 0, so the body is
    /// not drawn until a routine stage fades it in (docs/avatar-summon-arrival-spec-20261221.md).
    pub fn transparent() -> Self {
        const CLEAR: [u8; 4] = [128, 128, 128, 0];
        Self::starting(CLEAR.map(f32::from), CLEAR, 0, false)
    }

    /// The colour alpha moves to an event fade: this task ends on the RGB it reached and leaves
    /// the opacity alone. Returns the alpha it had reached.
    pub fn hand_over_alpha(&mut self) -> f32 {
        let alpha = self.alpha();
        let [red, green, blue, _] = self.current();
        let colour = [red, green, blue, NEUTRAL_CHANNEL];
        *self = Self::starting(
            colour,
            colour.map(|byte| byte as u8),
            0,
            self.set_while_dead,
        );
        alpha
    }

    /// The colour now, in the DAT byte scale. Each byte truncates to an integer.
    pub fn current(&self) -> [f32; 4] {
        let progress = if self.frames == 0 {
            1.0
        } else {
            (self.elapsed_frames / f32::from(self.frames)).clamp(0.0, 1.0)
        };
        std::array::from_fn(|i| {
            (self.from[i] + (f32::from(self.to[i]) - self.from[i]) * progress).floor()
        })
    }

    /// The multiplier of the body ambient lighting term: the RGB bytes over 128.
    pub fn ambient_multiplier(&self) -> Vec3 {
        let colour = self.current();
        Vec3::new(colour[0], colour[1], colour[2]) / NEUTRAL_CHANNEL
    }

    /// The colour alpha over the neutral byte, at most 1. It is not yet the drawn opacity.
    pub fn alpha(&self) -> f32 {
        (self.current()[3] / NEUTRAL_CHANNEL).clamp(0.0, 1.0)
    }

    /// The opacity the reference draws for this colour: 0 is invisible, 1 is the model's own.
    /// It is the composite gain as it stands, in both blends.
    pub fn drawn_opacity(&self) -> f32 {
        routine_colour_opacity(self.alpha())
    }

    /// The composite gain of this colour. It takes no linear-light exponent: a fading chest
    /// drawn with one stayed further above the reference frames
    /// (docs/trove-chest-kesu-fade-kuluu-check-implement-0e8f-w37-20261224.json).
    pub fn fade_alpha(&self) -> FadeAlpha {
        FadeAlpha::same(self.drawn_opacity())
    }

    /// Whether the task has ended on a colour that changes nothing: neutral RGB at full
    /// opacity. The actor then draws as it does with no task, so it needs no composite.
    pub fn settled_unchanged(&self) -> bool {
        self.elapsed_frames >= f32::from(self.frames)
            && self.alpha() >= 1.0
            && self.ambient_multiplier() == Vec3::ONE
    }

    /// Whether the body is not drawn at all.
    pub fn hides_body(&self) -> bool {
        self.alpha() <= 0.0
    }

    /// Whether the actor's effects stop drawing with the body. A living actor's effects do
    /// not follow its routine colour: the sparkle of model 2423 stays drawn while its `pop0`
    /// routine holds the actor at alpha 0 (burst capture,
    /// docs/sparkle-routine-paired-observations-implement-b978-w41-20261222.json). That a
    /// corpse's effects go with its body is inferred, not observed.
    pub fn hides_effects(&self) -> bool {
        self.set_while_dead && self.hides_body()
    }
}

/// A running `0x88` stage, on its wire entity. The colour stages of every other routine task do
/// nothing to the actor while it lasts, a sub-routine of the locking routine included.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct RoutineColourLock {
    pub routine_instance: u64,
    /// The task of the lock stage within `routine_instance`
    /// ([`ffxi_dat::scheduler::SchedulerStage::routine_call`]).
    pub routine_call: u32,
    pub remaining_frames: f32,
}

impl RoutineColourLock {
    /// Whether the lock blocks the colour stage of `ev`. The root routine and each routine a
    /// link starts are separate tasks, and only the task that took the lock passes it.
    pub(crate) fn blocks(&self, ev: &SchedulerStageEvent) -> bool {
        (self.routine_instance, self.routine_call)
            != (ev.identity.routine_instance, ev.stage.stage.routine_call)
    }
}

/// The server status of the actor, which the neutral reset reads.
fn server_status(
    table: Option<&EntityTable>,
    world: &WorldEntity,
    root: Option<&FfxiRenderRoot>,
    actors: &Query<&FfxiRenderActor>,
) -> Option<u8> {
    root.and_then(|root| actors.get(root.0).ok())
        .map(FfxiRenderActor::server_status)
        .or_else(|| Some(table?.get(world.id)?.entity.animation))
}

/// Starts or replaces the colour task of each actor a routine stage names. First ends the task
/// of each actor whose NPC model changed, so a stage of the same update starts from neutral.
pub fn dispatch_routine_colour_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    mut commands: Commands,
    table: Option<Res<EntityTable>>,
    worlds: Query<(&WorldEntity, Option<&FfxiRenderRoot>)>,
    current: Query<&RoutineActorColour>,
    (locks, actors, event_opacities): (
        Query<&RoutineColourLock>,
        Query<&FfxiRenderActor>,
        Query<&CutsceneOpacity>,
    ),
    latched: Query<(), With<DeadFromAction>>,
    published: Option<MessageReader<ActorLookPublished>>,
) {
    let mut replaced: HashSet<Entity> = HashSet::new();
    // A neutral reset ends the colour task but keeps the 0x88 lock, unlike a model change.
    let mut neutral: HashSet<Entity> = HashSet::new();
    if let Some(mut published) = published {
        for look in published.read().filter(|look| look.npc_model_changed) {
            commands
                .entity(look.wire_entity)
                .try_remove::<(RoutineActorColour, RoutineColourLock)>();
            replaced.insert(look.wire_entity);
        }
    }
    let mut started: HashMap<Entity, RoutineActorColour> = HashMap::new();
    let mut locked: HashMap<Entity, RoutineColourLock> = HashMap::new();
    for ev in events.read() {
        let stage = &ev.stage.stage;
        let owner = match stage.kind {
            StageKind::ActorFadeOnCaster
            | StageKind::ActorColourLock
            | StageKind::ActorColourResetCaster => Some(ev.actor),
            StageKind::ActorFadeOnTarget | StageKind::ActorColourResetTarget => ev.target,
            _ => None,
        };
        let Some(owner) = owner else {
            continue;
        };
        let Ok((world, root)) = worlds.get(owner) else {
            continue;
        };
        if mount_actor_rider(world.id).is_some() {
            continue;
        }
        let routine_instance = ev.identity.routine_instance;
        match stage.kind {
            StageKind::ActorColourLock => {
                let lock = RoutineColourLock {
                    routine_instance,
                    routine_call: stage.routine_call,
                    remaining_frames: f32::from(stage.duration_u16()),
                };
                locked.insert(owner, lock);
                continue;
            }
            StageKind::ActorColourResetCaster | StageKind::ActorColourResetTarget => {
                let status = server_status(table.as_deref(), world, root, &actors);
                if !status.is_some_and(ffxi_proto::decode::animation::is_defeated) {
                    continue;
                }
                // A task that still runs writes its own colour over this on its next step.
                let running = started
                    .get(&owner)
                    .or_else(|| current.get(owner).ok())
                    .is_some_and(|task| task.elapsed_frames < f32::from(task.frames));
                if !running {
                    started.remove(&owner);
                    commands.entity(owner).try_remove::<RoutineActorColour>();
                    neutral.insert(owner);
                }
                continue;
            }
            _ => {}
        }
        let Some(to) = stage.actor_fade else {
            continue;
        };
        let lock = locked.get(&owner).or_else(|| {
            (!replaced.contains(&owner))
                .then(|| locks.get(owner).ok())
                .flatten()
        });
        let task = started.get(&owner).copied().or_else(|| {
            (!replaced.contains(&owner) && !neutral.contains(&owner))
                .then(|| current.get(owner).ok().copied())
                .flatten()
        });
        let blocked = lock.is_some_and(|lock| lock.blocks(ev));
        let finishes = stage.finishes_colour_on_end();
        // A blocked stage still ends the colour task that runs, and unless it finishes on end
        // it writes nothing of its own.
        if blocked && !finishes {
            if let Some(task) = task.filter(|t| t.elapsed_frames < f32::from(t.frames)) {
                started.insert(owner, task.ended());
            }
            continue;
        }
        let mut from = task.map_or(INITIAL_COLOUR, |task| task.colour_on_end());
        if !started.contains_key(&owner) {
            if let Ok(event) = event_opacities.get(owner) {
                from[3] = (event.0 * NEUTRAL_CHANNEL).floor();
            }
        }
        let dead = is_dead(table.as_deref(), world, root, &latched);
        let new = RoutineActorColour::starting(from, to, stage.duration_u16(), dead)
            .finishing_on_end(finishes);
        // The blocked task is destroyed on its first update, which writes its target.
        started.insert(owner, if blocked { new.ended() } else { new });
    }
    for (owner, task) in started {
        commands
            .entity(owner)
            .try_remove::<(CutsceneOpacity, CutsceneTranspar)>()
            .try_insert(task);
    }
    for (owner, lock) in locked {
        commands.entity(owner).try_insert(lock);
    }
}

/// The actor is dead by its death latch or by the entity table.
fn is_dead(
    table: Option<&EntityTable>,
    world: &WorldEntity,
    root: Option<&FfxiRenderRoot>,
    latched: &Query<(), With<DeadFromAction>>,
) -> bool {
    root.is_some_and(|root| latched.contains(root.0)) || table_dead(table, world)
}

fn table_dead(table: Option<&EntityTable>, world: &WorldEntity) -> bool {
    world.kind == EntityKind::Mob
        && table
            .and_then(|table| table.get(world.id))
            .is_some_and(|record| record.entity.hp_pct == Some(0))
}

/// Advances every colour task and lock by the frame time. A lock that ends writes neutral.
pub fn tick_routine_colour(
    mut commands: Commands,
    time: Res<Time>,
    mut tasks: Query<&mut RoutineActorColour>,
    mut locks: Query<(Entity, &mut RoutineColourLock)>,
) {
    let frames = time.delta_secs() * ROUTINE_FPS;
    for mut task in &mut tasks {
        if task.elapsed_frames < f32::from(task.frames) {
            task.elapsed_frames += frames;
        }
    }
    for (owner, mut lock) in &mut locks {
        lock.remaining_frames -= frames;
        if lock.remaining_frames > 0.0 {
            continue;
        }
        commands.entity(owner).remove::<RoutineColourLock>();
        // A task that still runs writes its own colour over the neutral one.
        let running = tasks
            .get(owner)
            .is_ok_and(|task| task.elapsed_frames < f32::from(task.frames));
        if !running {
            commands.entity(owner).try_remove::<RoutineActorColour>();
        }
    }
}

/// Ends the task of an actor that was dead when it started and is alive again.
///
/// A replacement render root carries no death latch for a moment, while the entity table
/// still reports the death, so both must agree before the task ends.
pub fn clear_revived_routine_colour(
    mut commands: Commands,
    table: Option<Res<EntityTable>>,
    tasks: Query<(
        Entity,
        &RoutineActorColour,
        &WorldEntity,
        Option<&FfxiRenderRoot>,
    )>,
    latched: Query<(), With<DeadFromAction>>,
) {
    for (wire, task, world, root) in &tasks {
        if task.set_while_dead && !is_dead(table.as_deref(), world, root, &latched) {
            commands.entity(wire).remove::<RoutineActorColour>();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_special_spawn_starts_hidden_and_a_fade_starts_from_alpha_zero() {
        let built = RoutineActorColour::transparent();
        assert!(built.hides_body());
        assert_eq!(built.ambient_multiplier(), Vec3::ONE);
        let mut fade =
            RoutineActorColour::starting(built.current(), [128, 128, 128, 128], 40, false);
        fade.elapsed_frames = 20.0;
        assert!((fade.alpha() - 0.5).abs() < 0.01, "{}", fade.alpha());
    }

    #[test]
    fn only_a_dead_actors_hidden_body_hides_its_effects() {
        const CLEAR: [u8; 4] = [128, 128, 128, 0];
        for dead in [false, true] {
            let task = RoutineActorColour::starting(CLEAR.map(f32::from), CLEAR, 0, dead);
            assert!(task.hides_body());
            assert_eq!(task.hides_effects(), dead);
        }
    }

    /// The reference curve for a linear fade: opaque down to 0.8 of the neutral byte, then 0.86
    /// of it (docs/trove-chest-fade-same-session-implement-084c-w360-20261225.json). The bytes
    /// truncate, so frames 19 and 72 sit just under the values for an unrounded alpha.
    #[test]
    fn a_fade_to_zero_from_the_initial_colour_steps_down_below_four_fifths_alpha() {
        assert_eq!(INITIAL_COLOUR[3], 128.0);
        let mut task = RoutineActorColour::starting(INITIAL_COLOUR, [128, 128, 128, 0], 90, false);
        for (frame, drawn) in [
            (0.0, 1.0),
            (17.0, 1.0),
            (19.0, 0.672),
            (45.0, 0.43),
            (72.0, 0.168),
            (90.0, 0.0),
        ] {
            task.elapsed_frames = frame;
            let got = task.drawn_opacity();
            assert!((got - drawn).abs() < 0.001, "frame {frame}: {got}");
        }
        assert!(task.hides_body());
    }

    #[test]
    fn a_fade_back_to_neutral_settles_unchanged_when_it_ends() {
        const NEUTRAL: [u8; 4] = [128, 128, 128, 128];
        let mut back = RoutineActorColour::starting([128.0, 128.0, 128.0, 0.0], NEUTRAL, 30, false);
        back.elapsed_frames = 29.0;
        assert!(!back.settled_unchanged(), "still translucent");
        back.elapsed_frames = 30.0;
        assert!(back.settled_unchanged());
        assert!(!RoutineActorColour::transparent().settled_unchanged());
        let tinted = RoutineActorColour::starting(INITIAL_COLOUR, [0xF0, 128, 128, 128], 0, false);
        assert!(!tinted.settled_unchanged());
    }

    #[test]
    fn a_colour_stage_scales_the_body_ambient_term() {
        let mut task =
            RoutineActorColour::starting(INITIAL_COLOUR, [0xF0, 0x80, 0x80, 0x80], 52, false);
        task.elapsed_frames = 1.0;
        assert_eq!(
            task.current()[0],
            130.0,
            "each byte truncates to an integer"
        );
        task.elapsed_frames = 52.0;
        let rgb = task.current();
        assert_eq!([rgb[0], rgb[1], rgb[2]], [240.0, 128.0, 128.0]);
        assert!(
            task.ambient_multiplier()
                .abs_diff_eq(Vec3::new(1.875, 1.0, 1.0), 1e-6),
            "{}",
            task.ambient_multiplier()
        );
        let mut neutral =
            RoutineActorColour::starting(INITIAL_COLOUR, [0x80, 0x80, 0x80, 0x80], 52, false);
        neutral.elapsed_frames = 52.0;
        assert_eq!(neutral.ambient_multiplier(), Vec3::ONE);
    }
}
