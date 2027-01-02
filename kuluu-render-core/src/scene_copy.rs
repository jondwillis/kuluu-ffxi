//! Draws that sample a copy of the scene drawn so far, placed among the transparent effect draws.
//!
//! The reference copies the scene target at the moment a distortion element draws, so pixels
//! drawn before the element are displaced and effects drawn after it are not
//! (`docs/screen-distortion-research-20261202.md` F6, measured by draw index in
//! `docs/screen-distortion-paired-observations-20261221.json`).
//!
//! Owner and contract:
//! - A pass plugin queues one [`SceneCopyDraw`] per element and view in [`SceneCopyQueue`] during
//!   `RenderSystems::PrepareResources`. The draw carries the view-space depth that Bevy sorts
//!   `Transparent3d` items by, and a [`SceneCopyClass`] whose drawer the plugin registers in
//!   [`SceneCopyDrawers`].
//! - The runner that draws a view's held `Transparent3d` phase places each queued draw with
//!   [`insertion_points`] and [`interleave`], calls the drawer between the item ranges, and marks
//!   the view with [`SceneCopyQueue::mark_placed`].
//! - [`draw_unplaced_scene_copies`] draws every queued draw of a view that no runner placed (an OIT
//!   view, or a profile without the runner) after the stock transparent pass. That is still before
//!   post-processing, nameplates and the interface.
//! - The queue empties in `RenderSystems::Cleanup`, so a draw lives for one frame.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use bevy::core_pipeline::core_3d::main_transparent_pass_3d;
use bevy::core_pipeline::{Core3d, Core3dSystems};
use bevy::prelude::*;
use bevy::render::renderer::{RenderContext, ViewQuery};
use bevy::render::view::ExtractedView;
use bevy::render::{Render, RenderApp, RenderSystems};

use crate::phase_steps::PhaseStep;

/// The kinds of element that draw over a scene copy. Each has one registered drawer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SceneCopyClass {
    /// The 0x22 fan: a copy of the fan's screen box, then the fan drawn shifted over it.
    Fan,
    /// The distortion-model ring (0x24 with the distortion bit): a copy of the whole scene, then
    /// the ring strips drawn over it sampling that copy.
    Ring,
    /// A fading body that bends the scene behind it: a copy of the whole scene. The parts of the
    /// body are phase items that follow at once and sample that copy.
    Body,
}

/// One queued draw over a scene copy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneCopyDraw {
    /// View-space z of the element, the key Bevy sorts `Transparent3d` items by. It is negative in
    /// front of the eye, and a smaller value is farther away.
    pub distance: f32,
    pub class: SceneCopyClass,
    /// The drawer's own index for the element.
    pub index: u32,
}

/// Where a draw landed in the phase: how many items were drawn before it, of how many.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhaseSlot {
    pub before: usize,
    pub items: usize,
}

/// Draws one queued element of a class: the copy and the draw that samples it. Arguments are the
/// render world, the render-world view entity, [`SceneCopyDraw::index`], and the phase slot.
pub type SceneCopyDrawFn = fn(&World, Entity, u32, PhaseSlot, &mut RenderContext);

/// The draws queued this frame, by render-world view entity.
#[derive(Resource, Default)]
pub struct SceneCopyQueue {
    views: HashMap<Entity, Vec<SceneCopyDraw>>,
    placed: Mutex<HashSet<Entity>>,
}

impl SceneCopyQueue {
    pub fn push(&mut self, view: Entity, draw: SceneCopyDraw) {
        self.views.entry(view).or_default().push(draw);
    }

    /// The view's draws in queue order.
    pub fn draws(&self, view: Entity) -> &[SceneCopyDraw] {
        self.views.get(&view).map_or(&[], Vec::as_slice)
    }

    /// Records that a phase runner drew the view's queue, so the fallback skips it.
    pub fn mark_placed(&self, view: Entity) {
        if let Ok(mut placed) = self.placed.lock() {
            placed.insert(view);
        }
    }

    fn is_placed(&self, view: Entity) -> bool {
        self.placed
            .lock()
            .is_ok_and(|placed| placed.contains(&view))
    }

    fn clear(&mut self) {
        self.views.clear();
        if let Ok(placed) = self.placed.get_mut() {
            placed.clear();
        }
    }
}

/// The drawer of each class.
#[derive(Resource, Default)]
pub struct SceneCopyDrawers(HashMap<SceneCopyClass, SceneCopyDrawFn>);

impl SceneCopyDrawers {
    pub fn register(&mut self, class: SceneCopyClass, draw: SceneCopyDrawFn) {
        self.0.insert(class, draw);
    }

    /// Runs the drawer of `draw`'s class. A class with no drawer draws nothing.
    pub fn draw(
        &self,
        world: &World,
        view: Entity,
        draw: &SceneCopyDraw,
        slot: PhaseSlot,
        ctx: &mut RenderContext,
    ) {
        if let Some(drawer) = self.0.get(&draw.class) {
            drawer(world, view, draw.index, slot, ctx);
        }
    }
}

/// For each queued draw, the index of the phase item it draws before, paired with its index in
/// `draws`, in draw order.
///
/// `item_distances` are the sorted phase's keys, ascending (back to front). A draw goes before
/// the first item nearer to the eye than it, so the items at its depth or behind it are in its
/// copy. Draws at the same place keep back-to-front order, and queue order breaks ties.
pub fn insertion_points(item_distances: &[f32], draws: &[SceneCopyDraw]) -> Vec<(usize, usize)> {
    let mut points: Vec<(usize, usize)> = draws
        .iter()
        .enumerate()
        .map(|(n, draw)| {
            let at = item_distances.partition_point(|d| *d <= draw.distance);
            (at, n)
        })
        .collect();
    points.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(draws[a.1].distance.total_cmp(&draws[b.1].distance))
            .then(a.1.cmp(&b.1))
    });
    points
}

/// One step of a phase drawn with scene-copy draws among its items.
#[derive(Debug, PartialEq, Eq)]
pub enum InterleavedStep {
    Phase(PhaseStep),
    /// The queued draw at this index of the view's [`SceneCopyQueue::draws`].
    SceneCopy(usize),
}

/// Splits `steps` at `points` (from [`insertion_points`]) and puts each scene-copy draw at its
/// place. A run is split in two when a draw falls inside it; no item moves.
pub fn interleave(steps: Vec<PhaseStep>, points: &[(usize, usize)]) -> Vec<InterleavedStep> {
    let mut out = Vec::with_capacity(steps.len() + 2 * points.len());
    let mut next = points.iter().peekable();
    for step in steps {
        let (range, rebuild): (_, fn(std::ops::Range<usize>) -> PhaseStep) = match step {
            PhaseStep::Ordinary(range) => (range, PhaseStep::Ordinary),
            PhaseStep::ByteSpace(range) => (range, PhaseStep::ByteSpace),
        };
        let mut start = range.start;
        while let Some(&&(at, draw)) = next.peek() {
            if at >= range.end {
                break;
            }
            if start < at {
                out.push(InterleavedStep::Phase(rebuild(start..at)));
                start = at;
            }
            out.push(InterleavedStep::SceneCopy(draw));
            next.next();
        }
        if start < range.end {
            out.push(InterleavedStep::Phase(rebuild(start..range.end)));
        }
    }
    out.extend(next.map(|&(_, draw)| InterleavedStep::SceneCopy(draw)));
    out
}

/// Core3d boundaries of the scene-copy draws.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SceneCopySet {
    /// After every transparent phase runner, inside the main pass.
    Fallback,
}

/// Owns [`SceneCopyQueue`], [`SceneCopyDrawers`] and the fallback draw. Each pass plugin that
/// queues draws adds it; repeated adds are ignored.
pub struct SceneCopyPlugin;

impl Plugin for SceneCopyPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<SceneCopyQueue>()
            .init_resource::<SceneCopyDrawers>()
            .configure_sets(
                Core3d,
                SceneCopySet::Fallback
                    .after(main_transparent_pass_3d)
                    .in_set(Core3dSystems::MainPass),
            )
            .add_systems(
                Render,
                clear_scene_copy_queue.in_set(RenderSystems::Cleanup),
            )
            .add_systems(
                Core3d,
                draw_unplaced_scene_copies.in_set(SceneCopySet::Fallback),
            );
    }

    fn is_unique(&self) -> bool {
        false
    }
}

fn clear_scene_copy_queue(mut queue: ResMut<SceneCopyQueue>) {
    queue.clear();
}

/// Draws a view's queue back to front after the transparent pass, when no runner placed it.
pub fn draw_unplaced_scene_copies(
    world: &World,
    view: ViewQuery<&ExtractedView>,
    queue: Res<SceneCopyQueue>,
    drawers: Res<SceneCopyDrawers>,
    mut ctx: RenderContext,
) {
    let view_entity = view.entity();
    let draws = queue.draws(view_entity);
    if draws.is_empty() || queue.is_placed(view_entity) {
        return;
    }
    for (_, n) in insertion_points(&[], draws) {
        drawers.draw(
            world,
            view_entity,
            &draws[n],
            PhaseSlot::default(),
            &mut ctx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fan(distance: f32, index: u32) -> SceneCopyDraw {
        SceneCopyDraw {
            distance,
            class: SceneCopyClass::Fan,
            index,
        }
    }

    /// A draw sits after every item at its depth or behind it, and before every nearer item.
    #[test]
    fn a_draw_goes_before_the_first_nearer_item() {
        let items = [-9.0, -6.0, -4.0, -4.0, -2.0];
        let draws = [fan(-4.0, 0), fan(-10.0, 1), fan(-1.0, 2), fan(-5.0, 3)];
        assert_eq!(
            insertion_points(&items, &draws),
            vec![(0, 1), (2, 3), (4, 0), (5, 2)]
        );
    }

    /// Two draws at one place keep back-to-front order, then queue order.
    #[test]
    fn draws_at_one_place_go_back_to_front() {
        let items = [-9.0, -1.0];
        let draws = [fan(-3.0, 0), fan(-5.0, 1), fan(-3.0, 2)];
        assert_eq!(
            insertion_points(&items, &draws),
            vec![(1, 1), (1, 0), (1, 2)]
        );
    }

    /// The ordering contract: items behind a draw are drawn before it, so its copy holds them;
    /// items in front are drawn after it, so it does not displace them. A run of byte-space
    /// items splits around a draw and no item changes place.
    #[test]
    fn interleave_draws_items_behind_first_and_nearer_items_after() {
        let steps = vec![
            PhaseStep::Ordinary(0..2),
            PhaseStep::ByteSpace(2..5),
            PhaseStep::Ordinary(5..6),
        ];
        let points = [(1, 0), (3, 1), (3, 2), (6, 3)];
        assert_eq!(
            interleave(steps, &points),
            vec![
                InterleavedStep::Phase(PhaseStep::Ordinary(0..1)),
                InterleavedStep::SceneCopy(0),
                InterleavedStep::Phase(PhaseStep::Ordinary(1..2)),
                InterleavedStep::Phase(PhaseStep::ByteSpace(2..3)),
                InterleavedStep::SceneCopy(1),
                InterleavedStep::SceneCopy(2),
                InterleavedStep::Phase(PhaseStep::ByteSpace(3..5)),
                InterleavedStep::Phase(PhaseStep::Ordinary(5..6)),
                InterleavedStep::SceneCopy(3),
            ]
        );
    }

    #[test]
    fn an_empty_phase_still_draws_every_queued_draw() {
        let points = insertion_points(&[], &[fan(-2.0, 0), fan(-8.0, 1)]);
        assert_eq!(
            interleave(Vec::new(), &points),
            vec![InterleavedStep::SceneCopy(1), InterleavedStep::SceneCopy(0)]
        );
    }

    #[test]
    fn the_queue_lives_for_one_frame() {
        let mut queue = SceneCopyQueue::default();
        let view = Entity::from_raw_u32(7).unwrap();
        queue.push(view, fan(-1.0, 0));
        queue.mark_placed(view);
        assert!(queue.is_placed(view));
        assert_eq!(queue.draws(view).len(), 1);
        queue.clear();
        assert!(!queue.is_placed(view));
        assert!(queue.draws(view).is_empty());
    }
}
