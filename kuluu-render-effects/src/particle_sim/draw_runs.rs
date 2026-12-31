//! Which elements of the generators draw in one run, and where each run sorts.
//!
//! The reference puts every element in one table by itself, sorted by view depth plus offset or by
//! a constant key. Elements of one generator that have nothing between them in that order can
//! share a draw. A generator therefore gets one draw for each unbroken run of its elements. An
//! element of another generator breaks a run only when the two can change each other's picture:
//! one of them does more than add, and they overlap in depth and on the screen.
//! Reference observations: `docs/particle-sprite-draw-turns-implement-2d89-w128-20261228.json` and
//! `docs/particle-equal-key-draw-order-static-read-implement-d433-w171-20261226.json`.

use bevy::math::Vec3A;
use bevy::prelude::*;
use ffxi_dat::particle_gen::{ParticleBlend, ParticleGeneratorDef};
use kuluu_render_core::element_sort::{constant_order_key, transparent_sort_bias};
use std::cmp::Ordering;

use super::element_draws::{centre_of, depth_sorted, drawn_origins, SortPoint};
use super::{
    element_reach, generator_bounds, is_axial_camera_billboard, is_batched_sheet, is_lamp_halo_def,
    particle_draw, CameraView, CelestialClock, LiveGenerator, ParticleMeshKind, NO_DAT_ORDER,
};
use crate::ffxi_particle_material::ADDITIVE_BLEND_BYTE_49;

/// The most draws that all runs of one frame add. The nearest breaks take them, and the elements
/// behind the last one stay in one draw for each generator.
pub(super) const MAX_ADDED_DRAWS: usize = 256;
/// The part of the view height that the largest element of a generator has to cover before its
/// draw order is worth more draws: 17 of 1080 lines.
pub(super) const MIN_VIEW_PART: f32 = 1.0 / 64.0;
/// A generator that already takes turns keeps them down to this part of [`MIN_VIEW_PART`].
const KEEP_VIEW_PART: f32 = 0.75;
/// The least distance between the sort keys of two runs. It is above the rounding of the renderer's
/// sums at the largest key, about 1000.
const RUN_KEY_STEP: f32 = 2.5e-4;

/// The camera that the runs are made for.
#[derive(Clone, Copy)]
pub(super) struct RunView {
    pub(super) cam: CameraView,
    /// The cotangent of half the vertical field of view. `None` switches the size limit off.
    pub(super) cot_half_fov: Option<f32>,
}

impl RunView {
    fn to_view(self, world: Vec3) -> Vec3 {
        self.cam.rot.inverse() * (world - self.cam.pos)
    }

    fn depth(self, world: Vec3) -> f32 {
        -self.to_view(world).z
    }
}

/// Whether the draws of `def` only add to the frame.
pub(super) fn only_adds(def: &ParticleGeneratorDef) -> bool {
    def.blend == ParticleBlend::Additive && def.blend_byte != ADDITIVE_BLEND_BYTE_49
}

/// Whether the elements of `g` can draw apart. A mesh with several parts cannot: each part already
/// is one draw of all elements.
pub(super) fn separable(g: &LiveGenerator) -> bool {
    g.template.parts.len() < 2 && orders_elements(g)
}

/// Whether the mesh of `g` holds two or more elements of equal size that sort by view depth.
pub(super) fn orders_elements(g: &LiveGenerator) -> bool {
    g.drawn_elements().len() > 1
        && depth_sorted(g)
        && matches!(
            g.def.mesh_kind,
            ParticleMeshKind::StaticMesh | ParticleMeshKind::SpriteSheet
        )
        && g.footprint.is_none()
        && !is_batched_sheet(&g.def)
        && g.sprite_frames.iter().all(|frame| {
            frame.positions.len() == g.template.positions.len()
                && frame.indices.len() == g.template.indices.len()
        })
}

/// The order of the reference table: the largest key first, and the newest of equal keys first.
pub(super) fn table_order(a: (f32, u64), b: (f32, u64)) -> Ordering {
    b.0.total_cmp(&a.0).then(b.1.cmp(&a.1))
}

/// Whether the elements of `g` lie between depth-sorted elements in the table.
fn in_table(g: &LiveGenerator) -> bool {
    !g.def.distortion_model
        && !g.camera_space
        && !is_lamp_halo_def(&g.def)
        && !g.drawn_elements().is_empty()
        && (depth_sorted(g) || constant_order_key(&g.def).is_some())
}

/// Where the elements of one generator lie in the table and on the screen.
struct DrawSpan {
    /// The smallest and the largest key of its elements.
    nearest: f32,
    farthest: f32,
    /// The bounding sphere, in view space.
    centre: Vec3,
    radius: f32,
    adds: bool,
}

impl DrawSpan {
    /// The centre and radius of a circle that holds the sphere on the plane one yalm ahead of the
    /// eye. `None` for a sphere that reaches the eye.
    fn on_screen(&self) -> Option<(Vec2, f32)> {
        let depth = -self.centre.z;
        (depth > self.radius).then(|| {
            let at = self.centre.truncate() / depth;
            let reach = self.radius / (depth - self.radius) * (1.0 + at.length());
            (at, reach)
        })
    }

    /// Whether the order between the elements of the two generators can change the picture.
    fn takes_turns_with(&self, other: &Self) -> bool {
        if self.adds && other.adds {
            return false;
        }
        if self.nearest > other.farthest || other.nearest > self.farthest {
            return false;
        }
        match (self.on_screen(), other.on_screen()) {
            (Some((a, a_reach)), Some((b, b_reach))) => a.distance(b) <= a_reach + b_reach,
            _ => true,
        }
    }
}

/// One generator that can take turns.
struct Player {
    generator: usize,
    span: DrawSpan,
    /// The world origin and the birth number of each drawn element.
    elements: Vec<(Vec3, u64)>,
    /// The key that all elements share, for a constant-key generator.
    constant: Option<f32>,
    separable: bool,
    bias: f32,
}

impl Player {
    fn of(
        generator: usize,
        g: &mut LiveGenerator,
        view: RunView,
        clock: &CelestialClock,
    ) -> Option<Self> {
        if !in_table(g) {
            return None;
        }
        let elements: Vec<(Vec3, u64)> = drawn_origins(g, view.cam.pos, clock)
            .into_iter()
            .map(|(at, birth)| (g.entity_world.transform_point(at), birth))
            .collect();
        let (near, far) = elements
            .iter()
            .map(|&(at, _)| view.depth(at))
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), depth| {
                (lo.min(depth), hi.max(depth))
            });
        if near > far {
            return None;
        }
        g.element_draws.large = large_enough(g, near, view, clock);
        if !g.element_draws.large {
            return None;
        }
        let bounds = generator_bounds(g, clock)?;
        let bias = transparent_sort_bias(&g.def, NO_DAT_ORDER);
        let constant = constant_order_key(&g.def);
        Some(Self {
            generator,
            span: DrawSpan {
                nearest: constant.unwrap_or(near - bias),
                farthest: constant.unwrap_or(far - bias),
                centre: view.to_view(g.entity_world.transform_point(bounds.center.into())),
                radius: g.entity_world.radius_vec3a(bounds.half_extents),
                adds: only_adds(&g.def),
            },
            elements,
            constant,
            separable: separable(g),
            bias,
        })
    }

    /// The table entries: one for each element that can draw apart, else one for the generator.
    fn entries(&self, player: usize, view: RunView) -> Vec<Entry> {
        let entry = |at: Vec3, birth: u64, element: usize| Entry {
            key: self.constant.unwrap_or(view.depth(at) - self.bias),
            birth,
            at,
            player,
            element,
        };
        if self.separable {
            return self
                .elements
                .iter()
                .enumerate()
                .map(|(element, &(at, birth))| entry(at, birth, element))
                .collect();
        }
        let newest = self.elements.last().map_or(0, |&(_, birth)| birth);
        centre_of(self.elements.iter().map(|&(at, _)| at))
            .map(|at| entry(at, newest, 0))
            .into_iter()
            .collect()
    }
}

/// Whether the largest element of `g` covers enough of the view height at depth `near`.
fn large_enough(g: &LiveGenerator, near: f32, view: RunView, clock: &CelestialClock) -> bool {
    let Some(cot) = view.cot_half_fov else {
        return true;
    };
    if near <= 0.0 {
        return true;
    }
    let axial = is_axial_camera_billboard(g);
    let reach = g
        .drawn_elements()
        .iter()
        .map(|p| element_reach(g, axial, &particle_draw(g, p, clock)))
        .fold(0.0, f32::max)
        * g.model_fit.abs().max_element();
    let world_reach = g.entity_world.radius_vec3a(Vec3A::splat(reach)) / 3.0_f32.sqrt();
    let limit = if g.element_draws.large {
        MIN_VIEW_PART * KEEP_VIEW_PART
    } else {
        MIN_VIEW_PART
    };
    world_reach * cot / near >= limit
}

struct Entry {
    key: f32,
    birth: u64,
    at: Vec3,
    player: usize,
    element: usize,
}

/// The entries that one draw holds, by their places in the table.
struct Run {
    player: usize,
    entries: Vec<usize>,
}

impl Run {
    /// The place that stands for the run. No entry that breaks the run lies between its entries, so
    /// any of them gives the same order.
    fn place(&self) -> usize {
        self.entries[self.entries.len() / 2]
    }
}

/// Splits the sorted table into runs, from the nearest entry to the farthest.
fn find_runs(table: &[Entry], partners: &[Vec<usize>]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut open: Vec<Option<usize>> = vec![None; partners.len()];
    let mut broken = vec![false; partners.len()];
    let mut added = 0;
    for (place, entry) in table.iter().enumerate().rev() {
        let player = entry.player;
        for &partner in &partners[player] {
            broken[partner] = true;
        }
        let was_broken = std::mem::take(&mut broken[player]);
        match open[player] {
            Some(run) if !was_broken || added == MAX_ADDED_DRAWS => runs[run].entries.push(place),
            earlier => {
                added += usize::from(earlier.is_some());
                open[player] = Some(runs.len());
                runs.push(Run {
                    player,
                    entries: vec![place],
                });
            }
        }
    }
    for run in &mut runs {
        run.entries.reverse();
    }
    runs.sort_by_key(Run::place);
    runs
}

/// Finds the runs of the generators that draw in this frame. `drawable` holds their indices; a
/// generator that is off the screen is not one of them. Without a view, each keeps one draw.
pub(super) fn plan(
    generators: &mut [LiveGenerator],
    drawable: &[usize],
    view: Option<RunView>,
    clock: &CelestialClock,
) {
    for g in generators.iter_mut() {
        g.element_draws.turns.clear();
        g.element_draws.runs.clear();
    }
    let Some(view) = view else {
        return;
    };
    let covers = |&index: &usize| {
        let g = &generators[index];
        !only_adds(&g.def) && in_table(g)
    };
    if !drawable.iter().any(covers) || !drawable.iter().any(|&index| separable(&generators[index]))
    {
        return;
    }
    let players: Vec<Player> = drawable
        .iter()
        .filter_map(|&index| Player::of(index, &mut generators[index], view, clock))
        .collect();
    let mut partners: Vec<Vec<usize>> = vec![Vec::new(); players.len()];
    for (a, first) in players.iter().enumerate() {
        for (b, second) in players.iter().enumerate().skip(a + 1) {
            if first.span.takes_turns_with(&second.span) {
                partners[a].push(b);
                partners[b].push(a);
            }
        }
    }
    let mut table: Vec<Entry> = players
        .iter()
        .enumerate()
        .filter(|&(index, _)| !partners[index].is_empty())
        .flat_map(|(index, player)| player.entries(index, view))
        .collect();
    table.sort_by(|a, b| table_order((a.key, a.birth), (b.key, b.birth)));
    let runs = find_runs(&table, &partners);
    // One anchor for all runs: the renderer then rounds its view depth in the same way for each,
    // and a camera that turned since this update moves them together.
    let Some(anchor) = runs.last().map(|run| table[run.place()].at) else {
        return;
    };
    let mut last = f32::NEG_INFINITY;
    for run in runs {
        let player = &players[run.player];
        if player.constant.is_some() {
            continue;
        }
        last = (-table[run.place()].key).max(last + RUN_KEY_STEP);
        let draws = &mut generators[player.generator].element_draws;
        draws.turns.push(SortPoint {
            at: anchor,
            tie: last + view.depth(anchor) - player.bias,
        });
        if player.separable {
            let elements = run.entries.iter().map(|&place| table[place].element);
            draws.runs.push(elements.collect());
        }
    }
    // One run is the whole mesh, which needs no split.
    for player in &players {
        let runs = &mut generators[player.generator].element_draws.runs;
        if runs.len() == 1 {
            runs.clear();
        }
    }
}
