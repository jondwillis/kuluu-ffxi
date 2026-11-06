//! Storage pointer state uses observed integer rules with a selectable native host clock adapter.

use std::sync::Arc;

use bevy::picking::Pickable;
use bevy::prelude::*;
use ffxi_dat::DatRoot;

use crate::hud::{list_view::POINTER_SIDE, style};
use crate::ui_element_atlas::{UiElementAtlas, UiElementDatRoot, UiElementQuad};

use super::{
    captions, owned_projection, theme, ContainerRow, DynamicMenu, InputMode, MenuKind, MenuPageId,
    MenuRoute, ViewHousePresentationSet, ViewHouseScreen,
};

const FRAMES: usize = 6;
const DIVISOR: i32 = 2;
const PERIOD_UNITS: u64 = DIVISOR as u64 * 1000;

/// Supplies storage-only callbacks without changing world or application pacing.
/// Omitting this constituent leaves the pointer's animation state frozen.
pub struct StoragePointerTimingPlugin;

impl Plugin for StoragePointerTimingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StoragePointerTiming>()
            .init_resource::<StoragePointerClock>()
            .add_systems(Update, publish_timing.before(ViewHousePresentationSet));
    }
}

/// One storage animation callback; factors are integer elapsed units, clamped by the consumer.
#[derive(Debug, Clone, Copy)]
pub struct StoragePointerStep {
    pub ordinal: u64,
    pub factor: i32,
}

/// A provider publishes at most one callback per Update before storage presentation.
/// Ordinals identify callbacks; consumers must not apply the same ordinal twice.
/// Providers clear absent steps each Update and preserve increasing ordinals throughout a menu instance.
#[derive(Resource, Debug, Clone, Copy)]
pub struct StoragePointerClock {
    pub latest_factor: i32,
    pub step: Option<StoragePointerStep>,
}

impl Default for StoragePointerClock {
    fn default() -> Self {
        Self {
            latest_factor: DIVISOR,
            step: None,
        }
    }
}

#[derive(Resource)]
struct StoragePointerTiming {
    previous_ms: Option<u32>,
    delivered_ms: u32,
    elapsed_units: u64,
    deadline_units: u64,
    samples: [f32; 4],
    sample_index: usize,
    ordinal: u64,
    factor: i32,
    step: Option<StoragePointerStep>,
}

impl Default for StoragePointerTiming {
    fn default() -> Self {
        Self {
            previous_ms: None,
            delivered_ms: 0,
            elapsed_units: 0,
            deadline_units: PERIOD_UNITS,
            // Native initialization policy; original startup sample history remains unproven.
            samples: [DIVISOR as f32; 4],
            sample_index: 0,
            ordinal: 0,
            factor: DIVISOR,
            step: None,
        }
    }
}

impl StoragePointerTiming {
    fn sample(&mut self, elapsed_ms: u32) -> i32 {
        let measured_rate = 1000.0_f32 / elapsed_ms.max(1) as f32;
        self.samples[self.sample_index] = 60.0_f32 / measured_rate;
        self.sample_index = (self.sample_index + 1) % self.samples.len();
        let mut sum = 0.0_f32;
        for sample in self.samples {
            sum += sample;
        }
        ((sum / 4.0).trunc() as i32).clamp(DIVISOR, 20)
    }

    fn update(&mut self, now_ms: u32) {
        self.step = None;
        let Some(previous) = self.previous_ms.replace(now_ms) else {
            self.delivered_ms = now_ms;
            return;
        };
        self.elapsed_units += u64::from(now_ms.wrapping_sub(previous)) * 60;
        // One millisecond accommodates quantized timestamps at the nominal callback boundary.
        if self.elapsed_units + 60 < self.deadline_units {
            return;
        }
        // Preserve deadline phase while coalescing missed callbacks into one measured interval.
        let periods = self.elapsed_units.saturating_sub(self.deadline_units) / PERIOD_UNITS + 1;
        self.deadline_units += periods * PERIOD_UNITS;
        self.factor = self.sample(now_ms.wrapping_sub(self.delivered_ms));
        self.delivered_ms = now_ms;
        self.ordinal = self
            .ordinal
            .checked_add(1)
            .expect("pointer clock exhausted");
        self.step = Some(StoragePointerStep {
            ordinal: self.ordinal,
            factor: self.factor,
        });
    }
}

fn publish_timing(
    time: Option<Res<Time<Real>>>,
    mut timing: ResMut<StoragePointerTiming>,
    mut clock: ResMut<StoragePointerClock>,
) {
    if let Some(time) = time {
        timing.update(time.elapsed().as_millis() as u32);
    } else {
        timing.step = None;
    }
    clock.latest_factor = timing.factor;
    clock.step = timing.step;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Phase {
    countdown: i32,
    next: usize,
    current: usize,
    consumed: Option<u64>,
    bound: bool,
}

impl Default for Phase {
    fn default() -> Self {
        Self {
            countdown: 3,
            next: 0,
            current: 0,
            consumed: None,
            bound: false,
        }
    }
}

impl Phase {
    fn advance(&mut self, factor: i32) {
        self.countdown -= factor.clamp(1, 20);
        if self.countdown < 0 {
            self.current = self.next;
            self.next = (self.next + 1) % FRAMES;
            self.countdown = 3;
        }
    }

    fn update(&mut self, timing: &StoragePointerClock) {
        if !self.bound {
            self.bound = true;
            // Construction binds art zero and performs a setup update before ordinary drawing.
            self.advance(timing.latest_factor);
        }
        if let Some(step) = timing.step {
            if self.consumed != Some(step.ordinal) {
                self.advance(step.factor);
                self.consumed = Some(step.ordinal);
            }
        }
    }
}

#[derive(Resource, Default)]
struct PointerInstance {
    phase: Option<Phase>,
    source: Option<Arc<DatRoot>>,
    epoch: u64,
}

#[derive(Component)]
struct PointerArt {
    owner: Entity,
    frame: usize,
    epoch: u64,
    authored: bool,
}

#[derive(Component)]
struct PointerFallback;

pub(super) fn install(app: &mut App) {
    app.init_resource::<PointerInstance>().add_systems(
        Update,
        update_pointer.after(captions::CaptionPresentationSet),
    );
}

fn retained_menu(mode: Option<&InputMode>) -> bool {
    let Some(InputMode::Menu(stack)) = mode else {
        return false;
    };
    stack.levels.iter().any(|level| {
        level.kind
            == (MenuKind::Provided {
                route: MenuRoute::ViewHouse,
                page: MenuPageId::ROOT,
            })
    })
}

fn load_frames(
    atlas: &mut UiElementAtlas,
    root: &UiElementDatRoot,
    images: &mut Assets<Image>,
) -> Option<Vec<Vec<UiElementQuad>>> {
    (0..FRAMES)
        .map(|frame| {
            let quads = atlas.ensure_element(POINTER_SIDE, frame, root, images)?;
            (quads.len() == 1
                && quads
                    .iter()
                    .all(|quad| !quad.additive && quad.rect == Rect::new(-32.0, -2.0, 0.0, 18.0)))
            .then_some(quads)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn update_pointer(
    mut commands: Commands,
    root: Option<Res<UiElementDatRoot>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    mut images: ResMut<Assets<Image>>,
    timing: Option<Res<StoragePointerClock>>,
    mut instance: ResMut<PointerInstance>,
    mode: Option<Res<InputMode>>,
    dynamic: Option<Res<DynamicMenu>>,
    screen: Res<ViewHouseScreen>,
    rows: Query<(Entity, &ContainerRow)>,
    drawn: Query<(Entity, &PointerArt)>,
) {
    let current = root.as_ref().and_then(|root| root.0.as_ref());
    if !captions::same_source(instance.source.as_ref(), current) {
        instance.source = current.cloned();
        instance.epoch = instance
            .epoch
            .checked_add(1)
            .expect("pointer source exhausted");
    }
    if !retained_menu(mode.as_deref()) {
        instance.phase = None;
    } else if instance.phase.is_none() {
        instance.phase = Some(Phase::default());
    }
    let frames = match (atlas, root.as_deref()) {
        (Some(mut atlas), Some(root)) => load_frames(&mut atlas, root, &mut images),
        _ => None,
    };
    // Host resource restoration resumes the retained phase; original install reload behavior remains unproven.
    if frames.is_some() {
        if let (Some(phase), Some(timing)) = (instance.phase.as_mut(), timing.as_deref()) {
            phase.update(timing);
        }
    }
    let selection = owned_projection(mode.as_deref(), dynamic.as_deref())
        .filter(|_| screen.active.is_none())
        .and_then(|(projection, cursor)| projection.rows.get(cursor).map(|_| cursor));
    let owner = selection.and_then(|cursor| {
        rows.iter()
            .find(|(_, row)| row.slot == cursor)
            .map(|(entity, _)| entity)
    });
    let frame = instance.phase.map_or(0, |phase| phase.current);
    let authored = frames.is_some() && timing.is_some();
    let retain = owner.is_some()
        && drawn.iter().count() == 1
        && drawn.iter().all(|(_, art)| {
            Some(art.owner) == owner
                && art.frame == frame
                && art.epoch == instance.epoch
                && art.authored == authored
        });
    if retain {
        return;
    }
    for (entity, _) in &drawn {
        commands.entity(entity).despawn();
    }
    let Some(owner) = owner else {
        return;
    };
    commands.entity(owner).with_children(|parent| {
        let mut pointer = parent.spawn((
            PointerArt {
                owner,
                frame,
                epoch: instance.epoch,
                authored,
            },
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(if authored { 11.5 } else { 0.0 }),
                top: Val::Px(0.0),
                ..default()
            },
        ));
        if let Some(frames) = frames.filter(|_| authored) {
            pointer.with_children(|parts| {
                for quad in &frames[frame] {
                    parts.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(quad.rect.min.x),
                            top: Val::Px(quad.rect.min.y),
                            width: Val::Px(quad.rect.width()),
                            height: Val::Px(quad.rect.height()),
                            ..default()
                        },
                        quad.transform(),
                        // The shared atlas owns texture alpha; retain its existing modulation unchanged.
                        ImageNode {
                            color: quad.color,
                            ..ImageNode::new(quad.image.clone())
                        },
                        Pickable::IGNORE,
                    ));
                }
            });
        } else {
            pointer.with_children(|fallback| {
                style::spawn_outlined(
                    fallback,
                    Node::default(),
                    (PointerFallback, Pickable::IGNORE),
                    ">",
                    13.0,
                    theme::CURSOR,
                );
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pointer_uses_negative_threshold_and_discards_overshoot() {
        for (factor, dwell) in [(1, 4), (2, 2), (3, 2), (4, 1), (20, 1)] {
            let mut phase = Phase::default();
            for _ in 1..dwell {
                phase.advance(factor);
                assert_eq!(phase.next, 0);
            }
            phase.advance(factor);
            assert_eq!((phase.current, phase.next, phase.countdown), (0, 1, 3));
            for _ in 0..dwell {
                phase.advance(factor);
            }
            assert_eq!((phase.current, phase.next, phase.countdown), (1, 2, 3));
        }
    }

    #[test]
    fn setup_precedes_ordinary_update_and_ordinals_are_consumed_once() {
        let mut timing = StoragePointerTiming::default();
        timing.update(0);
        timing.update(34);
        let clock = StoragePointerClock {
            latest_factor: timing.factor,
            step: timing.step,
        };
        let mut phase = Phase::default();
        phase.update(&clock);
        assert_eq!((phase.current, phase.next, phase.countdown), (0, 1, 3));
        let previous = phase;
        phase.update(&clock);
        assert_eq!(phase, previous);
    }

    #[test]
    fn jitter_and_coalescing_preserve_the_absolute_deadline() {
        let mut timing = StoragePointerTiming::default();
        let mut delivered = 0;
        for frame in 0..=600 {
            timing.update((frame as f64 * 1000.0 / 60.0).round() as u32);
            delivered += usize::from(timing.step.is_some());
        }
        assert_eq!(delivered, 300);
        timing.update(10_350);
        assert!(timing.step.is_some());
        assert_eq!(timing.deadline_units, 622_000);
        timing.update(10_367);
        assert!(timing.step.is_some());
        timing.update(10_368);
        assert!(timing.step.is_none());
    }

    #[test]
    fn wrapping_clock_and_four_sample_smoothing_preserve_factor_contract() {
        let mut timing = StoragePointerTiming::default();
        timing.update(u32::MAX - 20);
        timing.update(13);
        assert_eq!(timing.step.unwrap().factor, 2);
        assert_eq!(timing.sample(1000), 16);
        for _ in 0..3 {
            assert_eq!(timing.sample(1000), 20);
        }
        for _ in 0..4 {
            timing.sample(0);
        }
        assert_eq!(timing.sample(0), 2);
    }

    #[test]
    fn host_rates_deliver_one_measured_callback_without_application_pacing() {
        for (fps, expected, round) in [(20, 200), (30, 300), (60, 300), (144, 300)]
            .into_iter()
            .flat_map(|(fps, expected)| [false, true].map(|round| (fps, expected, round)))
        {
            let mut timing = StoragePointerTiming::default();
            let mut delivered = 0;
            for frame in 0..=fps * 10 {
                let timestamp = f64::from(frame) * 1000.0 / f64::from(fps);
                let timestamp = if round {
                    timestamp.round()
                } else {
                    timestamp.floor()
                };
                timing.update(timestamp as u32);
                delivered += usize::from(timing.step.is_some());
            }
            assert_eq!(delivered, expected, "host FPS {fps}, rounded {round}");
            assert_eq!(timing.factor, if fps == 20 { 3 } else { 2 });
        }
    }

    #[test]
    fn missing_asset_and_timing_providers_keep_one_fallback_and_retained_selection() {
        let mut app = super::super::tests::presented_app(false);
        let world = app.world_mut();
        let mut drawn = world.query::<&PointerArt>();
        let pointers: Vec<_> = drawn.iter(world).collect();
        assert_eq!(pointers.len(), 1);
        assert!(!pointers[0].authored);
        let mut glyphs = world.query_filtered::<&Text, With<PointerFallback>>();
        assert_eq!(glyphs.iter(world).next().unwrap().0, ">");
        assert_eq!(glyphs.iter(world).count(), 1);
        let mut strokes = world.query_filtered::<&Text, With<style::OutlineStroke>>();
        assert_eq!(strokes.iter(world).filter(|text| text.0 == ">").count(), 8);
        let mut labels = world.query_filtered::<&Text, With<super::super::ContainerLabel>>();
        assert_eq!(labels.iter(world).next().unwrap().0, "  Mog Safe");
        assert_eq!(
            world.resource::<PointerInstance>().phase,
            Some(Phase::default())
        );
        world
            .resource_mut::<DynamicMenu>()
            .provider
            .as_mut()
            .unwrap()
            .title = "Header changed".into();
        app.update();
        assert_eq!(
            app.world().resource::<PointerInstance>().phase,
            Some(Phase::default())
        );
        {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                panic!("expected retained menu");
            };
            stack.levels.pop();
        }
        app.update();
        assert!(app.world().resource::<PointerInstance>().phase.is_none());
        let world = app.world_mut();
        let mut drawn = world.query::<&PointerArt>();
        assert_eq!(drawn.iter(world).count(), 0);
    }

    #[test]
    fn hidden_child_rebuild_and_source_loss_preserve_one_instance_phase() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = UiElementDatRoot(Some(Arc::new(root)));
        let mut app = super::super::tests::presented_app(true);
        app.insert_resource(root.clone())
            .init_resource::<UiElementAtlas>()
            .insert_resource(StoragePointerClock {
                latest_factor: 2,
                step: Some(StoragePointerStep {
                    ordinal: 1,
                    factor: 2,
                }),
            });
        app.update();
        let initial = app.world().resource::<PointerInstance>().phase.unwrap();
        assert_eq!(
            (initial.current, initial.next, initial.countdown),
            (0, 1, 3)
        );
        let world = app.world_mut();
        let mut drawn = world.query::<&PointerArt>();
        assert_eq!(drawn.iter(world).count(), 0);
        world.resource_mut::<StoragePointerClock>().step = Some(StoragePointerStep {
            ordinal: 2,
            factor: 2,
        });
        world
            .resource_mut::<DynamicMenu>()
            .provider
            .as_mut()
            .unwrap()
            .title = "Rebuilt header".into();
        app.update();
        let covered = app.world().resource::<PointerInstance>().phase.unwrap();
        assert_eq!(
            (covered.current, covered.next, covered.countdown),
            (0, 1, 1)
        );
        app.world_mut().resource_mut::<UiElementDatRoot>().0 = None;
        app.world_mut().resource_mut::<StoragePointerClock>().step = Some(StoragePointerStep {
            ordinal: 3,
            factor: 2,
        });
        app.update();
        assert_eq!(
            app.world().resource::<PointerInstance>().phase,
            Some(covered)
        );
        app.insert_resource(root);
        app.world_mut().resource_mut::<StoragePointerClock>().step = Some(StoragePointerStep {
            ordinal: 4,
            factor: 2,
        });
        app.world_mut().resource_mut::<ViewHouseScreen>().active = None;
        app.update();
        let resumed = app.world().resource::<PointerInstance>().phase.unwrap();
        assert_eq!(
            (resumed.current, resumed.next, resumed.countdown),
            (1, 2, 3)
        );
        app.world_mut().remove_resource::<StoragePointerClock>();
        app.update();
        assert_eq!(
            app.world().resource::<PointerInstance>().phase,
            Some(resumed)
        );
    }

    #[test]
    fn timing_omission_with_available_assets_uses_outlined_fallback_and_restores_one_owner() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = super::super::tests::presented_app(false);
        app.insert_resource(UiElementDatRoot(Some(Arc::new(root))))
            .init_resource::<UiElementAtlas>();
        app.update();
        let world = app.world_mut();
        let mut art = world.query::<&PointerArt>();
        assert_eq!(art.iter(world).count(), 1);
        assert!(!art.iter(world).next().unwrap().authored);
        let mut glyphs = world.query_filtered::<&Text, With<PointerFallback>>();
        assert_eq!(glyphs.iter(world).count(), 1);
        assert_eq!(glyphs.iter(world).next().unwrap().0, ">");
        let mut strokes = world.query_filtered::<&Text, With<style::OutlineStroke>>();
        assert_eq!(strokes.iter(world).filter(|text| text.0 == ">").count(), 8);
        assert_eq!(
            world.resource::<PointerInstance>().phase,
            Some(Phase::default())
        );
        app.insert_resource(StoragePointerClock {
            latest_factor: 2,
            step: Some(StoragePointerStep {
                ordinal: 1,
                factor: 2,
            }),
        });
        app.update();
        let phase = app.world().resource::<PointerInstance>().phase.unwrap();
        assert_eq!((phase.current, phase.next, phase.countdown), (0, 1, 3));
        let world = app.world_mut();
        let mut art = world.query::<&PointerArt>();
        assert_eq!(art.iter(world).count(), 1);
        assert!(art.iter(world).next().unwrap().authored);
        let mut glyphs = world.query_filtered::<&Text, With<PointerFallback>>();
        assert_eq!(glyphs.iter(world).count(), 0);
        app.world_mut().remove_resource::<StoragePointerClock>();
        app.update();
        assert_eq!(app.world().resource::<PointerInstance>().phase, Some(phase));
        let world = app.world_mut();
        let mut art = world.query::<&PointerArt>();
        assert_eq!(art.iter(world).count(), 1);
        assert!(!art.iter(world).next().unwrap().authored);
        app.insert_resource(StoragePointerClock {
            latest_factor: 2,
            step: Some(StoragePointerStep {
                ordinal: 2,
                factor: 2,
            }),
        });
        app.update();
        let world = app.world_mut();
        let mut art = world.query::<&PointerArt>();
        assert_eq!(art.iter(world).count(), 1);
        assert!(art.iter(world).next().unwrap().authored);
        let mut glyphs = world.query_filtered::<&Text, With<PointerFallback>>();
        assert_eq!(glyphs.iter(world).count(), 0);
        let phase = world.resource::<PointerInstance>().phase.unwrap();
        assert_eq!((phase.current, phase.next, phase.countdown), (0, 1, 1));
    }

    #[test]
    fn authored_pointer_frames_preserve_baked_images_and_geometry() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = UiElementDatRoot(Some(Arc::new(root)));
        let mut atlas = UiElementAtlas::default();
        let mut images = Assets::<Image>::default();
        let frames = load_frames(&mut atlas, &root, &mut images).expect("authored pointer frames");
        assert_eq!(frames.len(), FRAMES);
        for (frame, expected) in frames.iter().enumerate() {
            let actual = atlas
                .ensure_element(POINTER_SIDE, frame, &root, &mut images)
                .unwrap();
            assert_eq!(expected[0].image, actual[0].image);
            assert_eq!(expected[0].color, actual[0].color);
        }
    }
}
