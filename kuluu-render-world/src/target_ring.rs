//! The pulsing ground ring under the current target. The reference draws no
//! ring; this is a native addition. [`TargetRingPlugin`] makes it selectable:
//! the native baseline profile omits it and the enhanced profile keeps it.

use std::f32::consts::TAU;

use bevy::prelude::*;

use crate::cutscene::CutsceneMode;
use kuluu_render_actors::scene::{BakedActor, Target};
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::entity_table::EntityTable;

const RING_Y_LIFT: f32 = 0.08;

/// Draws the target arrow, ground ring and sub-target cursor on the
/// selected actor after its final transform. It reads [`Target`] and submits
/// no command, so omitting it leaves target selection unchanged.
pub struct TargetRingPlugin;

impl Plugin for TargetRingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            draw_target_ring_system
                .in_set(kuluu_render_core::schedule_sets::ActorPresentationSet::Attachments)
                .after(crate::nameplate_billboard::update_nameplate_billboards_system)
                // A despawned actor loses its ring on the same frame.
                .after(kuluu_render_actors::scene::sync_entities_system)
                .run_if(resource_exists::<kuluu_render_actors::scene::EntityMesh>),
        );
    }
}

const TARGET_RING_RADIUS: f32 = 0.8;

const RING_SEGMENTS: usize = 48;

const RING_RADIUS_FACTOR: f32 = 1.1;
const RADIUS_PER_HEIGHT: f32 = 0.14;

const MAX_GROUND_STEP: f32 = 2.0;

const RING_NEUTRAL_RGB: [f32; 3] = [1.00, 0.82, 0.30];
const RING_ENGAGED_RGB: [f32; 3] = [1.00, 0.16, 0.12];

const RING_GLOW_GAIN: f32 = 5.0;

const RING_PULSE_HZ: f32 = 0.85;
const RING_PULSE_DEPTH: f32 = 0.35;
const RING_BREATH_DEPTH: f32 = 0.04;

const RING_THICKNESS: [f32; 3] = [-0.045, 0.0, 0.045];

const RING_TICKS: usize = 12;
const RING_TICK_LEN: f32 = 0.18;
const RING_SPIN_RATE: f32 = 0.7;

fn engaged_on(table: &EntityTable, target_id: u32) -> bool {
    table.self_id().is_some_and(|sid| {
        table
            .get(sid)
            .is_some_and(|r| r.entity.bt_target_id == target_id)
    })
}

fn ring_pulse(seconds: f32) -> (f32, f32) {
    let phase = (seconds * RING_PULSE_HZ * TAU).sin();
    let brightness = RING_GLOW_GAIN * (1.0 - RING_PULSE_DEPTH * (0.5 - 0.5 * phase));
    let radius_scale = 1.0 + RING_BREATH_DEPTH * phase;
    (brightness, radius_scale)
}

/// What hides the ring while a target is held.
#[derive(bevy::ecs::system::SystemParam)]
pub struct RingGate<'w> {
    cutscene: Option<Res<'w, CutsceneMode>>,
    layout: Option<Res<'w, kuluu_render_core::mog_view_state::MogLayoutView>>,
}

impl RingGate<'_> {
    fn ring_target(&self, target: &Target) -> Option<u32> {
        let layout = self.layout.as_deref().is_some_and(|view| view.active);
        ring_target(target, self.cutscene.as_deref(), layout)
    }
}

/// The actor the ring marks, if any. The reference draws no floor ring while an
/// event runs (docs/event-mog-house-first-talk-observations.json), so an event
/// hides it even when a target is still held. The Mog House Layout view drew
/// no ring or target box over the Moogle
/// (docs/mog-layout-reference-observations-20261216.json).
pub fn ring_target(target: &Target, cutscene: Option<&CutsceneMode>, layout: bool) -> Option<u32> {
    if layout || cutscene.is_some_and(|mode| mode.active) {
        return None;
    }
    target.id
}

fn model_ring_radius(baked: Option<&BakedActor>) -> f32 {
    match baked {
        Some(b) => (b.actor_height * RADIUS_PER_HEIGHT).clamp(0.5, 2.0) * RING_RADIUS_FACTOR,
        None => TARGET_RING_RADIUS,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn draw_target_ring_system(
    target: Res<Target>,
    gate: RingGate,
    table: Res<EntityTable>,
    time: Res<Time>,
    world_q: Query<(
        &Transform,
        &WorldEntity,
        Option<&BakedActor>,
        Option<&kuluu_render_core::components::ActorVisualPosition>,
    )>,
    geom: Option<Res<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>>,
    mut gizmos: Gizmos,
) {
    let ground = |xz: Vec2, ref_y: f32| geom.as_ref().and_then(|g| g.ground_nearest(xz, ref_y));
    let Some(target_id) = gate.ring_target(&target) else {
        return;
    };
    draw_target_ring(target_id, &table, &time, &world_q, &ground, &mut gizmos);
}

#[cfg(target_arch = "wasm32")]
pub fn draw_target_ring_system(
    target: Res<Target>,
    gate: RingGate,
    table: Res<EntityTable>,
    time: Res<Time>,
    world_q: Query<(
        &Transform,
        &WorldEntity,
        Option<&BakedActor>,
        Option<&kuluu_render_core::components::ActorVisualPosition>,
    )>,
    mut gizmos: Gizmos,
) {
    let ground = |_xz: Vec2, _ref_y: f32| None;
    let Some(target_id) = gate.ring_target(&target) else {
        return;
    };
    draw_target_ring(target_id, &table, &time, &world_q, &ground, &mut gizmos);
}

fn draw_target_ring(
    target_id: u32,
    table: &EntityTable,
    time: &Time,
    world_q: &Query<(
        &Transform,
        &WorldEntity,
        Option<&BakedActor>,
        Option<&kuluu_render_core::components::ActorVisualPosition>,
    )>,
    ground: &impl Fn(Vec2, f32) -> Option<f32>,
    gizmos: &mut Gizmos,
) {
    let base = if engaged_on(table, target_id) {
        RING_ENGAGED_RGB
    } else {
        RING_NEUTRAL_RGB
    };

    let t = time.elapsed_secs();
    let (brightness, radius_scale) = ring_pulse(t);
    let color = LinearRgba::rgb(
        base[0] * brightness,
        base[1] * brightness,
        base[2] * brightness,
    );

    for (tr, w, baked, visual) in world_q.iter() {
        let placement = visual.map_or(*tr, |position| position.transform(tr));
        if w.id != target_id {
            continue;
        }
        let radius = model_ring_radius(baked) * radius_scale;
        let center = Vec2::new(placement.translation.x, placement.translation.z);
        let spin = t * RING_SPIN_RATE;
        draw_ground_ring(
            gizmos,
            center,
            placement.translation.y,
            radius,
            color,
            spin,
            ground,
        );
        break;
    }
}

fn draw_ground_ring(
    gizmos: &mut Gizmos,
    center: Vec2,
    ref_y: f32,
    radius: f32,
    color: LinearRgba,
    spin: f32,
    ground: &impl Fn(Vec2, f32) -> Option<f32>,
) {
    let point_at = |angle: f32, r: f32| {
        let xz = center + Vec2::new(angle.cos(), angle.sin()) * r;
        let floor = ground(xz, ref_y).filter(|y| (y - ref_y).abs() <= MAX_GROUND_STEP);
        let y = floor.unwrap_or(ref_y) + RING_Y_LIFT;
        Vec3::new(xz.x, y, xz.y)
    };

    for dr in RING_THICKNESS {
        let r = radius + dr;
        let mut prev = point_at(0.0, r);
        for i in 1..=RING_SEGMENTS {
            let a = (i as f32 / RING_SEGMENTS as f32) * TAU;
            let cur = point_at(a, r);
            gizmos.line(prev, cur, color);
            prev = cur;
        }
    }

    for i in 0..RING_TICKS {
        let a = spin + (i as f32 / RING_TICKS as f32) * TAU;
        let inner = point_at(a, radius - RING_TICK_LEN);
        let outer = point_at(a, radius + RING_TICK_LEN);
        gizmos.line(inner, outer, color);
    }
}

#[cfg(test)]
mod plugin_tests {
    use super::*;

    /// The ring draws only from its plugin, once.
    #[test]
    fn the_plugin_adds_the_one_ring_system() {
        fn count(app: &mut App) -> usize {
            app.world_mut().schedule_scope(Update, |world, schedule| {
                schedule.initialize(world).unwrap();
                schedule
                    .systems()
                    .unwrap()
                    .filter(|(_, system)| {
                        system
                            .name()
                            .as_string()
                            .ends_with("draw_target_ring_system")
                    })
                    .count()
            })
        }
        let mut without = App::new();
        without.init_schedule(Update);
        assert_eq!(count(&mut without), 0);
        let mut with = App::new();
        with.add_plugins(TargetRingPlugin);
        assert_eq!(count(&mut with), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_hides_the_ring_even_with_a_held_target() {
        let target = Target {
            id: Some(17_719_437),
        };
        assert_eq!(ring_target(&target, None, false), Some(17_719_437));
        assert_eq!(
            ring_target(&target, Some(&CutsceneMode::default()), false),
            Some(17_719_437)
        );
        let event = CutsceneMode {
            active: true,
            ..Default::default()
        };
        assert_eq!(ring_target(&target, Some(&event), false), None);
        assert_eq!(ring_target(&Target::default(), None, false), None);
        assert_eq!(ring_target(&target, None, true), None);
    }

    #[test]
    fn ring_pulse_brightness_is_hdr_and_bounded() {
        let lo = RING_GLOW_GAIN * (1.0 - RING_PULSE_DEPTH);
        for i in 0..240 {
            let (b, _) = ring_pulse(i as f32 * 0.05);
            assert!(b > 1.0, "ring glow must stay HDR to bloom (b={b})");
            assert!(
                (lo - 1e-4..=RING_GLOW_GAIN + 1e-4).contains(&b),
                "brightness {b} out of [{lo}, {RING_GLOW_GAIN}]",
            );
        }
    }

    #[test]
    fn ring_pulse_radius_breathes_within_depth() {
        for i in 0..240 {
            let (_, r) = ring_pulse(i as f32 * 0.05);
            assert!((1.0 - RING_BREATH_DEPTH - 1e-4..=1.0 + RING_BREATH_DEPTH + 1e-4).contains(&r));
        }
    }
}
