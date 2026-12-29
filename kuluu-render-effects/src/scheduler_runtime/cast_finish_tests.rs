//! The caster's held cast clip when a spell finish arrives: it waits for the Motion stage of the
//! spell's `main`, and ends at once when `main` reaches none.

use super::caster_link_tests::{end, record, scheduler};
use super::*;
use kuluu_render_actors::ffxi_actor_render::{
    dispatch_action_overlay, test_support::render_actor_with_routines_for_test, ActorDatRoot,
    FfxiRenderActor, SpellSuffixCache, MAGIC_START_CATEGORY,
};
use kuluu_render_core::snapshot::EventLog;

const CASTER: u32 = 1;
const CURE: u32 = 1;
const CURE_ANIMATION: u16 = 0;

fn routine_table(routines: Vec<Scheduler>) -> HashMap<ffxi_dat::datid::DatId, Scheduler> {
    routines
        .into_iter()
        .map(|s| (ffxi_dat::datid::DatId::from_name(&s.name), s))
        .collect()
}

/// Whether the caster still holds its cast clip after the frame that reads a finish whose effect
/// file `main` links the caster's `shwh`, which plays `finish`.
fn holds_cast_clip_after_finish(finish: TimedStage) -> bool {
    let mut app = App::new();
    app.init_resource::<EventLog>()
        .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
        .init_resource::<ActionDatCache>()
        .init_resource::<SpellSuffixCache>()
        .init_resource::<ActorDatRoot>()
        .init_resource::<kuluu_render_actors::melee_swing::MeleeTravel>()
        .init_resource::<kuluu_render_actors::combat_stance::EntityMotion>()
        .add_systems(
            Update,
            (dispatch_action_overlay, dispatch_action_started).chain(),
        );
    let caster = app.world_mut().spawn_empty().id();
    let body = app
        .world_mut()
        .spawn((
            ChildOf(caster),
            render_actor_with_routines_for_test(
                CASTER,
                routine_table(vec![
                    scheduler(
                        *b"cawh",
                        vec![record(StageKind::Motion, 0x05, *b"mw0?", 0), end()],
                    ),
                    scheduler(*b"shwh", vec![finish, end()]),
                ]),
            ),
        ))
        .id();
    app.world_mut()
        .resource_mut::<kuluu_render_actors::scene::TrackedEntities>()
        .by_id
        .insert(CASTER, caster);
    let file = ffxi_vocab::action_anim::spell_file_id(CURE, Some(CURE_ANIMATION)).unwrap();
    app.world_mut().resource_mut::<ActionDatCache>().lru.insert(
        file,
        Arc::new(ParsedActionDat {
            schedulers: vec![scheduler(
                *b"main",
                vec![
                    record(StageKind::BlockingSubRoutine, 0x3C, *b"shwh", 0),
                    end(),
                ],
            )],
            assets: Arc::new(ActionAssets::default()),
            cameras: Default::default(),
            auto_starts: Vec::new(),
            looping_routines: Default::default(),
            prop_model: None,
        }),
    );
    let receive = |app: &mut App, action_kind: u8, action_id: u32, animation: Option<u16>| {
        app.world_mut().resource_mut::<EventLog>().push(
            kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id: CASTER,
                action_id,
                action_kind,
                target_id: Some(CASTER),
                result: None,
                animation,
                outcome: None,
                first_value: None,
                first_resolution: None,
            },
        );
        app.update();
        app.world()
            .get::<FfxiRenderActor>(body)
            .unwrap()
            .cast_posing()
    };
    assert!(receive(
        &mut app,
        MAGIC_START_CATEGORY,
        u32::from_le_bytes(*b"cawh"),
        None
    ));
    receive(
        &mut app,
        ffxi_proto::melee::CATEGORY_MAGIC_FINISH,
        CURE,
        Some(CURE_ANIMATION),
    )
}

#[test]
fn a_finish_that_plays_a_clip_keeps_the_cast_clip_until_it_starts() {
    assert!(holds_cast_clip_after_finish(record(
        StageKind::Motion,
        0x05,
        *b"mw1?",
        0
    )));
}

#[test]
fn a_finish_that_plays_no_clip_ends_the_cast_clip() {
    assert!(!holds_cast_clip_after_finish(record(
        StageKind::Particle,
        0x02,
        *b"burs",
        0
    )));
}

// The reference runs both cast routines with the caster as target. So the stored stop ends the
// casting sound of a spell on another actor, where the `shwh` of the spell's `main` does not.
#[test]
fn a_finish_of_a_spell_on_another_actor_ends_the_casting_sound() {
    const OTHER: u32 = 2;
    let mut app = App::new();
    app.init_resource::<EventLog>()
        .init_resource::<kuluu_render_actors::scene::TrackedEntities>()
        .init_resource::<crate::particle_sim::ParticleSimulator>()
        .init_resource::<SpellSuffixCache>()
        .init_resource::<ActorDatRoot>()
        .add_message::<crate::audio::SfxStop>()
        .add_systems(Update, dispatch_cast_routine_started);
    let caster = app.world_mut().spawn_empty().id();
    let other = app.world_mut().spawn_empty().id();
    app.world_mut().spawn((
        ChildOf(caster),
        render_actor_with_routines_for_test(
            CASTER,
            routine_table(vec![
                scheduler(
                    *b"cawh",
                    vec![record(StageKind::SoundOnCaster, 0x53, *b"gn2s", 0), end()],
                ),
                scheduler(
                    *b"stwh",
                    vec![record(StageKind::ParticleDampen, 0x1E, *b"gn2s", 0), end()],
                ),
            ]),
        ),
    ));
    let mut tracked = app
        .world_mut()
        .resource_mut::<kuluu_render_actors::scene::TrackedEntities>();
    tracked.by_id.insert(CASTER, caster);
    tracked.by_id.insert(OTHER, other);
    let receive = |app: &mut App, action_kind: u8, action_id: u32| {
        app.world_mut().resource_mut::<EventLog>().push(
            kuluu_snapshot::ViewerEvent::ActionStarted {
                actor_id: CASTER,
                action_id,
                action_kind,
                target_id: Some(OTHER),
                result: None,
                animation: None,
                outcome: None,
                first_value: None,
                first_resolution: None,
            },
        );
        app.update();
    };

    receive(&mut app, MAGIC_START_CATEGORY, u32::from_le_bytes(*b"cawh"));
    let scheds = app.world().get::<ActiveSchedulers>(caster).unwrap();
    assert!(scheds.routines.iter().all(|r| r.target == Some(caster)));

    receive(&mut app, ffxi_proto::melee::CATEGORY_MAGIC_FINISH, CURE);
    let stops: Vec<_> = app
        .world()
        .resource::<Messages<crate::audio::SfxStop>>()
        .iter_current_update_messages()
        .map(|stop| stop.0)
        .collect();
    assert_eq!(
        stops,
        [crate::audio::SfxSource {
            owner: caster,
            generator: *b"gn2s",
            target: Some(caster),
        }]
    );
}
