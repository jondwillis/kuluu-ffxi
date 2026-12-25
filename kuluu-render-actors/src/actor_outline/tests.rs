use bevy::camera::visibility::SetViewVisibility;
use bevy::prelude::*;
use ffxi_dat::fixed_light::ModelOutline;
use kuluu_render_core::config_values::ConfigFieldValues;
use kuluu_render_gfx::outline_pass::{outline_tag, ActorOutlines, BLUR_EFFECT};
use kuluu_render_gfx::skinned_ffxi_material::{
    FadeAlpha, FfxiInstance, FfxiInstanceSlot, FfxiSkinRegistry,
};

use super::publish_actor_outlines;
use crate::actor_arrival::DEPARTED_GAIN;
use crate::ffxi_actor_render::render_actor_with_outline_for_test;

fn outline() -> ModelOutline {
    let mut payload = vec![0u8; 12];
    payload[1] = 4;
    for _ in 0..4 {
        payload.extend(50.0f32.to_le_bytes());
        payload.extend([0x00, 0x00, 0xff, 0x1e]);
    }
    ModelOutline::parse(&payload).unwrap()
}

fn outline_app() -> App {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<FfxiSkinRegistry>()
        .init_resource::<ActorOutlines>()
        .init_resource::<ConfigFieldValues>()
        .add_systems(Update, publish_actor_outlines);
    app
}

/// Spawns an actor with one part and returns the actor and its instance slot.
fn spawn_actor(app: &mut App, outline: Option<ModelOutline>, in_view: bool) -> (Entity, u32) {
    let slot = app
        .world_mut()
        .resource_mut::<FfxiSkinRegistry>()
        .alloc_instance(FfxiInstance::default());
    let mut part = app
        .world_mut()
        .spawn((FfxiInstanceSlot(slot), ViewVisibility::default()));
    if in_view {
        part.get_mut::<ViewVisibility>().unwrap().set_visible();
    }
    let actor = render_actor_with_outline_for_test(vec![slot], outline);
    (app.world_mut().spawn(actor).id(), slot)
}

fn tag(app: &App, slot: u32) -> f32 {
    app.world()
        .resource::<FfxiSkinRegistry>()
        .instance(slot)
        .outline_tag
}

fn set_gain(app: &mut App, slot: u32, gain: f32) {
    app.world_mut()
        .resource_mut::<FfxiSkinRegistry>()
        .set_instance_composite_gain(slot, FadeAlpha::same(gain));
    app.update();
}

fn published(app: &App) -> usize {
    app.world().resource::<ActorOutlines>().0.len()
}

#[test]
fn each_outlined_actor_in_view_gets_its_own_tag() {
    let mut app = outline_app();
    let (_, plain) = spawn_actor(&mut app, None, true);
    let (_, hidden) = spawn_actor(&mut app, Some(outline()), false);
    let (_, first) = spawn_actor(&mut app, Some(outline()), true);
    let (_, second) = spawn_actor(&mut app, Some(outline()), true);
    app.update();
    assert_eq!(published(&app), 2);
    assert_eq!((tag(&app, plain), tag(&app, hidden)), (0.0, 0.0));
    let mut tags = [tag(&app, first), tag(&app, second)];
    tags.sort_by(f32::total_cmp);
    assert_eq!(tags, [outline_tag(0), outline_tag(1)]);
}

#[test]
fn a_fading_actor_keeps_its_outline_until_its_fade_hides_it() {
    let mut app = outline_app();
    let (_, slot) = spawn_actor(&mut app, Some(outline()), true);
    for (gain, alpha) in [(0.0, 1.0), (0.75, 0.75), (0.01, 0.01), (1.0, 1.0)] {
        set_gain(&mut app, slot, gain);
        assert_eq!(
            app.world().resource::<ActorOutlines>().0[0].body_alpha,
            alpha
        );
        assert_eq!(tag(&app, slot), outline_tag(0));
    }
    set_gain(&mut app, slot, DEPARTED_GAIN);
    assert_eq!((published(&app), tag(&app, slot)), (0, 0.0));
}

#[test]
fn the_setting_and_a_despawn_end_the_outline() {
    let mut app = outline_app();
    let (actor, slot) = spawn_actor(&mut app, Some(outline()), true);
    app.update();
    assert_eq!(published(&app), 1);
    let set = |app: &mut App, value| {
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(BLUR_EFFECT, value);
        app.update();
    };
    set(&mut app, 0);
    assert_eq!((published(&app), tag(&app, slot)), (0, 0.0));
    set(&mut app, 1);
    assert_eq!((published(&app), tag(&app, slot)), (1, outline_tag(0)));
    app.world_mut().despawn(actor);
    app.update();
    assert_eq!(published(&app), 0);
}
