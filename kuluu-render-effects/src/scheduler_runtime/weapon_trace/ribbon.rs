//! The sections of one ribbon: where they start, how they fade and what they draw.

use std::collections::VecDeque;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::math::Affine3A;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use ffxi_dat::scheduler::{TraceFade, WeaponTraceStage};
use ffxi_dat::weapon_trace::WeaponTrace;
use kuluu_render_core::frame_clock::{RETAIL_FPS, ROUTINE_FPS};

/// Sixtieths of a second in one reference frame. A ribbon ages by frames, not by time.
pub(super) const SIXTIETHS_PER_TICK: f32 = ROUTINE_FPS / RETAIL_FPS;

const COLOR_MAX: f32 = 255.0;
const CURVE_CONTROLS: usize = 3;
const CURVE_STEPS: [f32; 4] = [0.25, 0.5, 0.75, 1.0];
/// The reference ring holds this many sections.
const MAX_SECTIONS: usize = 80;
/// Two neighbours narrower than this end the older one.
const MIN_WIDTH: f32 = 0.005;
/// The untextured additive table draws 2 * colour * factor and 4 * alpha * factor, so this
/// factor leaves the vertex colour as it is.
const UNIT_FACTOR: [f32; 4] = [0.5, 0.5, 0.5, 0.25];

/// One cross line of the ribbon, the outer edge first. It stays where the blade passed.
#[derive(Debug, Clone, Copy)]
struct Section {
    points: [Vec3; 2],
    /// Red, green, blue and alpha in bytes.
    colors: [Vec4; 2],
}

impl Section {
    fn width(&self) -> f32 {
        self.points[0].distance(self.points[1])
    }

    fn shrink(&mut self, outer: f32, inner: f32) {
        let width = self.width();
        if width > 0.0 {
            let inward = (self.points[1] - self.points[0]) / width;
            self.points[0] += inward * outer.min(width);
            self.points[1] -= inward * inner.min(width);
        }
    }

    /// Whether the reference stops drawing between two neighbours.
    fn faded_with(&self, next: &Self) -> bool {
        let colors = || self.colors.iter().chain(&next.colors);
        (self.width() < MIN_WIDTH && next.width() < MIN_WIDTH)
            || colors().map(|color| color.w).sum::<f32>() <= 0.0
            || colors()
                .map(|color| color.truncate().element_sum())
                .sum::<f32>()
                <= 0.0
    }
}

#[derive(Debug)]
pub(super) struct Ribbon {
    path: Arc<WeaponTrace>,
    stage: WeaponTraceStage,
    fade: TraceFade,
    /// Motion frames for each sixtieth of a second.
    speed: f32,
    clock: f32,
    next_sample: usize,
    /// Sixtieths before red, green and blue fade.
    color_hold: f32,
    /// The last edges the curve runs through, oldest first.
    controls: VecDeque<[Vec3; 2]>,
    /// Oldest first.
    sections: VecDeque<Section>,
    drew: bool,
}

impl Ribbon {
    pub(super) fn new(path: Arc<WeaponTrace>, stage: WeaponTraceStage, duration: u32) -> Self {
        let fade = stage.fade();
        Self {
            speed: path.motion_frames() * stage.speed() / duration.max(1) as f32,
            path,
            stage,
            fade,
            clock: 0.0,
            next_sample: 0,
            color_hold: fade.color_hold,
            controls: VecDeque::new(),
            sections: VecDeque::new(),
            drew: false,
        }
    }

    /// One reference frame. `frame` places the samples that this frame takes.
    ///
    /// A sample waits until the next one is due, so the last sample waits for the end of the
    /// series.
    pub(super) fn tick(&mut self, frame: &Affine3A) {
        self.clock += SIXTIETHS_PER_TICK * self.speed;
        let mut took_sample = false;
        while self.next_sample < self.path.samples.len()
            && self.path.sample_frame(self.next_sample + 1) <= self.clock
        {
            let sample = self.path.samples[self.next_sample];
            self.next_sample += 1;
            self.take(
                [sample.outer, sample.inner].map(|at| frame.transform_point3(Vec3::from(at))),
            );
            took_sample = true;
        }
        if !took_sample {
            self.age();
        }
        self.trim();
    }

    /// Whether nothing is left to draw and nothing more comes.
    pub(super) fn ended(&self) -> bool {
        let spent = self.next_sample >= self.path.samples.len();
        self.sections.len() < 2 && (self.drew || spent)
    }

    /// The outer point of the newest section, which the reference sorts the ribbon by.
    pub(super) fn newest_outer(&self) -> Option<Vec3> {
        let newest = self.sections.back().filter(|_| self.drawn())?;
        Some(newest.points[0])
    }

    fn drawn(&self) -> bool {
        self.sections.len() >= 2
    }

    fn take(&mut self, edges: [Vec3; 2]) {
        self.controls.push_back(edges);
        if self.controls.len() < CURVE_CONTROLS {
            return;
        }
        let controls = [self.controls[0], self.controls[1], self.controls[2]];
        if self.sections.is_empty() {
            self.push(controls[0]);
        }
        for t in CURVE_STEPS {
            self.push([0, 1].map(|edge| curve(controls.map(|control| control[edge]), t)));
            self.age();
        }
        self.controls.pop_front();
    }

    fn push(&mut self, points: [Vec3; 2]) {
        if self.sections.len() == MAX_SECTIONS {
            self.sections.pop_front();
        }
        self.sections.push_back(Section {
            points,
            colors: [self.stage.outer_color, self.stage.inner_color]
                .map(|color| Vec4::from(color.map(f32::from))),
        });
        self.drew = true;
    }

    /// One ageing step of every section. The reference runs it for each section it adds, and
    /// once in a frame that adds none.
    fn age(&mut self) {
        if self.sections.is_empty() {
            return;
        }
        self.color_hold -= SIXTIETHS_PER_TICK;
        let rgb = if self.color_hold <= 0.0 {
            Vec3::from(self.fade.rgb)
        } else {
            Vec3::ZERO
        };
        let losses = [self.fade.outer_alpha, self.fade.inner_alpha].map(|alpha| rgb.extend(alpha));
        for section in &mut self.sections {
            section.shrink(self.fade.outer_shrink, self.fade.inner_shrink);
            for (color, loss) in section.colors.iter_mut().zip(losses) {
                *color = (*color - loss).clamp(Vec4::ZERO, Vec4::splat(COLOR_MAX));
            }
        }
    }

    fn trim(&mut self) {
        let faded = self
            .sections
            .iter()
            .zip(self.sections.iter().skip(1))
            .filter(|(older, newer)| older.faded_with(newer))
            .count();
        self.sections.drain(..faded);
    }

    /// The triangles in world space, newest first. A ribbon with nothing to draw gives one empty
    /// triangle, because a mesh without vertices cannot be uploaded.
    pub(super) fn mesh(&self) -> Mesh {
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut colors: Vec<[f32; 4]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        if self.drawn() {
            let mut vertex = |at: Vec3, color: Vec4| {
                positions.push(at.to_array());
                colors.push((color / COLOR_MAX).to_array());
            };
            for section in self.sections.iter().rev() {
                let ([outer, inner], [outer_color, inner_color]) = (section.points, section.colors);
                if self.stage.middle_line {
                    vertex(outer.midpoint(inner), outer_color);
                }
                vertex(outer, outer_color);
                vertex(inner, inner_color);
            }
            // (first, second) vertex of each strip inside a section.
            let (stride, strips): (u32, &[(u32, u32)]) = if self.stage.middle_line {
                (3, &[(0, 1), (0, 2)])
            } else {
                (2, &[(0, 1)])
            };
            for newer in (0..self.sections.len() as u32 - 1).map(|section| section * stride) {
                let older = newer + stride;
                for (first, second) in strips {
                    let shared = [newer + second, older + first];
                    indices.extend([newer + first, shared[0], shared[1]]);
                    indices.extend([shared[0], shared[1], older + second]);
                }
            }
        } else {
            positions.resize(3, [0.0; 3]);
            colors.resize(3, [0.0; 4]);
            indices.extend([0, 1, 2]);
        }
        let count = positions.len();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32; 2]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, vec![UNIT_FACTOR; count])
        .with_inserted_indices(Indices::U32(indices))
    }
}

/// The quadratic B-spline of three controls, from the middle of the first two at `t` 0 to the
/// middle of the last two at `t` 1.
fn curve(controls: [Vec3; 3], t: f32) -> Vec3 {
    let rest = 1.0 - t;
    controls[0] * (0.5 * rest * rest) + controls[1] * (t * rest + 0.5) + controls[2] * (0.5 * t * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::weapon_trace::TraceSample;

    const COLOR: [u8; 4] = [100, 100, 100, 64];
    const MOTION_FRAMES: u8 = 30;
    /// One motion frame for each tick.
    const DURATION: u32 = 60;
    const NO_FADE: TraceFade = TraceFade {
        rgb: [0.0; 3],
        outer_alpha: 0.0,
        inner_alpha: 0.0,
        outer_shrink: 0.0,
        inner_shrink: 0.0,
        color_hold: 0.0,
    };

    /// A path that moves one yalm along x for each sample, two yalms wide along y.
    fn path(start: u8, count: usize) -> Arc<WeaponTrace> {
        let samples = (0..count)
            .map(|i| TraceSample {
                outer: [i as f32, 2.0, 0.0],
                inner: [i as f32, 0.0, 0.0],
            })
            .collect();
        Arc::new(WeaponTrace::new(30, start, MOTION_FRAMES, samples))
    }

    fn ribbon(start: u8, count: usize, percent: u16, fade: TraceFade) -> Ribbon {
        let stage = WeaponTraceStage::new(COLOR, COLOR, false, percent, fade);
        Ribbon::new(path(start, count), stage, DURATION)
    }

    fn ticks(ribbon: &mut Ribbon, count: usize) {
        for _ in 0..count {
            ribbon.tick(&Affine3A::IDENTITY);
        }
    }

    /// Ticks until the first sections appear.
    fn first_drawn(mut ribbon: Ribbon) -> usize {
        (1..100)
            .find(|_| {
                ticks(&mut ribbon, 1);
                ribbon.drawn()
            })
            .expect("the ribbon draws")
    }

    #[test]
    fn a_sample_waits_until_the_next_one_is_due() {
        // Sample 2 completes the first curve. Sample 3 is due at frame 8.
        assert_eq!(first_drawn(ribbon(5, 6, 0, NO_FADE)), 8);
        // The last sample goes when the next one would be due.
        let mut three = ribbon(5, 3, 0, NO_FADE);
        ticks(&mut three, 7);
        assert!(!three.drawn() && !three.ended());
        ticks(&mut three, 1);
        assert_eq!(three.sections.len(), 5);
    }

    #[test]
    fn the_percent_scales_the_path_speed() {
        assert_eq!(first_drawn(ribbon(5, 6, 100, NO_FADE)), 8);
        assert_eq!(first_drawn(ribbon(5, 6, 50, NO_FADE)), 16);
    }

    #[test]
    fn the_curve_runs_between_the_middles_of_the_controls() {
        let mut ribbon = ribbon(0, 4, 0, NO_FADE);
        ticks(&mut ribbon, 3);
        let along: Vec<f32> = ribbon.sections.iter().map(|s| s.points[0].x).collect();
        assert_eq!(along, [0.0, 0.75, 1.0, 1.25, 1.5]);
        assert_eq!(ribbon.newest_outer(), Some(Vec3::new(1.5, 2.0, 0.0)));
        ticks(&mut ribbon, 1);
        assert_eq!(ribbon.sections.len(), 9);
        assert_eq!(ribbon.newest_outer(), Some(Vec3::new(2.5, 2.0, 0.0)));
    }

    #[test]
    fn a_section_stays_where_the_actor_was() {
        let mut ribbon = ribbon(0, 3, 0, NO_FADE);
        ticks(&mut ribbon, 3);
        let before = ribbon.sections[0].points;
        ribbon.tick(&Affine3A::from_translation(Vec3::splat(50.0)));
        assert_eq!(ribbon.sections[0].points, before);
    }

    #[test]
    fn alpha_fades_at_once_and_red_green_blue_after_the_hold() {
        let mut ribbon = ribbon(
            0,
            3,
            0,
            TraceFade {
                rgb: [10.0, 20.0, 30.0],
                outer_alpha: 2.0,
                inner_alpha: 4.0,
                color_hold: 12.0,
                ..NO_FADE
            },
        );
        // Four ageing steps go with the four curve sections, which leaves 4 sixtieths of hold.
        ticks(&mut ribbon, 3);
        let oldest = ribbon.sections[0].colors;
        assert_eq!(oldest[0], Vec4::new(100.0, 100.0, 100.0, 56.0));
        assert_eq!(oldest[1].w, 48.0);
        let newest = ribbon.sections[4].colors[0];
        assert_eq!(newest.w, 62.0);
        ticks(&mut ribbon, 1);
        assert_eq!(ribbon.sections[0].colors[0].x, 100.0);
        ticks(&mut ribbon, 1);
        let oldest = ribbon.sections[0].colors;
        assert_eq!(oldest[0], Vec4::new(90.0, 80.0, 70.0, 52.0));
        assert_eq!(oldest[1].truncate(), oldest[0].truncate());
    }

    #[test]
    fn the_edges_close_and_a_closed_ribbon_ends() {
        let mut ribbon = ribbon(
            0,
            3,
            0,
            TraceFade {
                outer_shrink: 0.125,
                inner_shrink: 0.375,
                ..NO_FADE
            },
        );
        ticks(&mut ribbon, 3);
        // The two oldest sections have closed, which ends one of them.
        assert_eq!(ribbon.sections.len(), 4);
        let newest = ribbon.sections[3].points;
        assert_eq!([newest[0].y, newest[1].y], [1.875, 0.375]);
        ticks(&mut ribbon, 20);
        assert!(ribbon.ended());
    }

    #[test]
    fn a_faded_ribbon_ends_from_its_oldest_section() {
        let mut ribbon = ribbon(
            0,
            3,
            0,
            TraceFade {
                outer_alpha: 8.0,
                inner_alpha: 8.0,
                ..NO_FADE
            },
        );
        ticks(&mut ribbon, 3);
        // The oldest sections have alpha 32, 32, 40, 48 and 56 at this point.
        ticks(&mut ribbon, 4);
        assert_eq!(ribbon.sections.len(), 4);
        assert!(!ribbon.ended());
        ticks(&mut ribbon, 3);
        assert!(ribbon.ended());
        assert_eq!(ribbon.newest_outer(), None);
    }

    #[test]
    fn a_path_too_short_to_draw_ends_with_its_samples() {
        let mut ribbon = ribbon(0, 2, 0, NO_FADE);
        ticks(&mut ribbon, 1);
        assert!(!ribbon.ended());
        ticks(&mut ribbon, 1);
        assert!(ribbon.ended());
    }

    #[test]
    fn a_long_path_keeps_the_newest_sections() {
        let mut ribbon = ribbon(0, 40, 0, NO_FADE);
        ticks(&mut ribbon, 40);
        assert_eq!(ribbon.sections.len(), MAX_SECTIONS);
        assert_eq!(ribbon.newest_outer().map(|at| at.x), Some(38.5));
    }

    fn indices(mesh: &Mesh) -> Vec<u32> {
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("the mesh has u32 indices");
        };
        indices.clone()
    }

    #[test]
    fn the_mesh_joins_neighbours_and_a_middle_line_doubles_it() {
        let mut plain = ribbon(0, 3, 0, NO_FADE);
        assert_eq!(plain.mesh().count_vertices(), 3);
        ticks(&mut plain, 3);
        let mesh = plain.mesh();
        assert_eq!(mesh.count_vertices(), 10);
        assert_eq!(indices(&mesh)[..6], [0, 1, 2, 1, 2, 3]);
        assert_eq!(indices(&mesh).len(), 4 * 6);

        let stage = WeaponTraceStage::new(COLOR, COLOR, true, 0, NO_FADE);
        let mut middle = Ribbon::new(path(0, 3), stage, DURATION);
        ticks(&mut middle, 3);
        let mesh = middle.mesh();
        assert_eq!(mesh.count_vertices(), 15);
        assert_eq!(indices(&mesh)[..12], [0, 1, 3, 1, 3, 4, 0, 2, 3, 2, 3, 5]);
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|values| values.as_float3())
            .expect("positions");
        assert_eq!(positions[0], [1.5, 1.0, 0.0]);
    }
}
