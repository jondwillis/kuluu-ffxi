use crate::hud::style::pt;
use bevy::picking::hover::Hovered;
use std::collections::HashMap;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
#[cfg(not(feature = "enhanced-buff-timers"))]
use ffxi_dat::map_image::status_timer_hidden_at;
use ffxi_dat::map_image::{status_description_at, status_icon_at, STATUS_ICON_FILE_ID};
use ffxi_dat::DatRoot;

use crate::hud::chrome::grid_cell_colors;
use crate::hud::style::{self, theme};
use kuluu_render_core::snapshot::SceneState;

#[derive(Resource, Default, Clone)]
pub struct StatusIconDatRoot(pub Option<Arc<DatRoot>>);

#[derive(Resource, Default)]
pub struct StatusIconCache {
    dat: Option<Arc<Vec<u8>>>,

    dat_unavailable: bool,

    icons: HashMap<u16, Option<Handle<Image>>>,
}

impl StatusIconCache {
    /// The effect's help text once the ribbon has loaded the status DAT.
    pub fn description(&self, status_id: u16) -> Option<String> {
        status_description_at(self.dat.as_ref()?, status_id)
    }

    /// Whether the effect's record hides its countdown and its expiry pulse.
    #[cfg(not(feature = "enhanced-buff-timers"))]
    fn timer_hidden(&self, status_id: u16) -> bool {
        self.dat
            .as_ref()
            .is_some_and(|dat| status_timer_hidden_at(dat, status_id))
    }

    pub(super) fn ensure(
        &mut self,
        status_id: u16,
        dat_root: &StatusIconDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        if let Some(slot) = self.icons.get(&status_id) {
            return slot.clone();
        }
        let handle = self
            .dat_bytes(dat_root)
            .and_then(|bytes| status_icon_at(&bytes, status_id))
            .map(|img| upload_icon(img, images));
        self.icons.insert(status_id, handle.clone());
        handle
    }

    fn dat_bytes(&mut self, dat_root: &StatusIconDatRoot) -> Option<Arc<Vec<u8>>> {
        if let Some(bytes) = &self.dat {
            return Some(bytes.clone());
        }
        if self.dat_unavailable {
            return None;
        }
        let root = match &dat_root.0 {
            Some(r) => r,
            None => {
                return None;
            }
        };
        let loaded = root
            .resolve(STATUS_ICON_FILE_ID)
            .ok()
            .map(|loc| loc.path_under(root))
            .and_then(|path| std::fs::read(path).ok());
        match loaded {
            Some(bytes) => {
                let arc = Arc::new(bytes);
                self.dat = Some(arc.clone());
                Some(arc)
            }
            None => {
                warn!(
                    "status icons: DAT file_id {STATUS_ICON_FILE_ID} unreadable; numeric fallback"
                );
                self.dat_unavailable = true;
                None
            }
        }
    }
}

fn upload_icon(
    img: ffxi_dat::map_image::GraphicImage,
    images: &mut Assets<Image>,
) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d {
            width: img.width,
            height: img.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        img.rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    images.add(image)
}

fn transparent_placeholder(images: &mut Assets<Image>) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0u8, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    images.add(image)
}

/// Ordering label for the status ribbon updates.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StatusRibbonSet;

/// Owns the status ribbon: its chips, the self-effect countdown, and the
/// chip selection highlight.
///
/// [`StatusTimerDisplay`] and [`StatusIconDatRoot`] stay with the HUD's
/// shared state, because the options menu and the host write them whether
/// or not the ribbon draws. Status cancellation stays with the input owner.
pub struct StatusRibbonPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl StatusRibbonPlugin {
    /// `schedule` spawns the ribbon; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for StatusRibbonPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StatusIconCache>()
            .init_resource::<StatusTimerDisplay>()
            .init_resource::<StatusIconDatRoot>()
            .add_systems(self.spawn_schedule, spawn_status_ribbon)
            .add_systems(
                Update,
                (
                    update_status_ribbon,
                    #[cfg(feature = "enhanced-buff-timers")]
                    timers::update_status_timers.after(update_status_ribbon),
                    #[cfg(not(feature = "enhanced-buff-timers"))]
                    baseline_timer::update_baseline_status_timers.after(update_status_ribbon),
                    update_status_ribbon_selection,
                )
                    .in_set(StatusRibbonSet),
            );
    }
}

#[derive(Component)]
pub struct StatusRibbon;

#[derive(Component)]
pub struct StatusChip {
    pub slot: usize,
}

#[derive(Component)]
pub struct StatusChipFallback;

/// Countdown phase of the effect in one chip. The ribbon derives it from the
/// reconciled expiry and host monotonic time before HUD layout.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChipExpiryPhase(pub ExpiryPhase);

/// What the icon and its countdown do as the effect nears expiry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExpiryPhase {
    /// The icon holds full brightness and keeps its countdown.
    #[default]
    Steady,
    /// The icon pulses while its countdown still shows.
    Flashing,
    /// The icon pulses and the countdown is hidden for the last seconds.
    LabelHidden,
}

/// A chip starts pulsing when this many seconds remain. In the recorded
/// Protect 25 s trial the icon was steady on the "16" label and first dim on
/// the "15" label (11.2 s after the add).
pub const FLASH_REMAINING_SECS: u32 = 15;

/// The countdown hides below this many remaining seconds. In the recorded
/// trial the last label was "6" and the label was gone from the next second.
pub const LABEL_HIDE_REMAINING_SECS: u32 = 6;

/// Period of the pulse, in host monotonic seconds. A sinusoid at this period
/// fits the recorded reference icon brightness with correlation 0.99.
pub const PULSE_PERIOD_SECS: f32 = 0.72;

/// Phase for an icon expiry in local Unix seconds. Zero marks a permanent
/// effect, which stays steady without a countdown.
pub fn expiry_phase(expiry_unix: u32, now_unix: u32) -> ExpiryPhase {
    if expiry_unix == 0 {
        return ExpiryPhase::Steady;
    }
    let remaining = expiry_unix.saturating_sub(now_unix);
    if remaining < LABEL_HIDE_REMAINING_SECS {
        ExpiryPhase::LabelHidden
    } else if remaining <= FLASH_REMAINING_SECS {
        ExpiryPhase::Flashing
    } else {
        ExpiryPhase::Steady
    }
}

/// Icon brightness at `elapsed_secs` of host monotonic time: one full cycle
/// per [`PULSE_PERIOD_SECS`], from 1 down to 0 and back.
pub fn pulse_alpha(elapsed_secs: f32) -> f32 {
    let phase = elapsed_secs.rem_euclid(PULSE_PERIOD_SECS) / PULSE_PERIOD_SECS;
    0.5 + 0.5 * (phase * std::f32::consts::TAU).cos()
}

const MAX_VISIBLE: usize = 32;

/// Reference icon box edge, in HUD points.
const ICON_SIZE_PX: f32 = 24.0;

/// Base gap between chips. The optional `timers` formatter widens their pitch.
const MIN_ICON_GAP_PX: f32 = 2.0;

/// Clearance between two wrapped rows of icons, on top of whatever line the
/// enhanced countdown adds.
const ROW_CLEARANCE_PX: f32 = 2.0;

/// Reference wrap: nine icons fill one row before the ribbon wraps.
pub const ICONS_PER_ROW: usize = 9;

#[cfg(feature = "enhanced-buff-timers")]
use timers::{cell_pitch_px, timer_line_px};

#[cfg(not(feature = "enhanced-buff-timers"))]
fn cell_pitch_px() -> f32 {
    ICON_SIZE_PX + MIN_ICON_GAP_PX
}

#[cfg(not(feature = "enhanced-buff-timers"))]
fn timer_line_px() -> f32 {
    0.0
}

/// The original Timer Display setting (Config > Misc. 3 > Status Icons). It starts ON and
/// `/statustimer` changes it (docs/feature-census-october-status-timer.json). Persistence
/// across sessions is not observed, so the value lasts for the session.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusTimerDisplay(pub bool);

impl Default for StatusTimerDisplay {
    fn default() -> Self {
        Self(true)
    }
}

/// Baseline countdown under a status icon: whole seconds under a minute, then
/// whole minutes, then whole hours.
#[cfg(not(feature = "enhanced-buff-timers"))]
pub mod baseline_timer {
    use super::*;

    #[derive(Component)]
    pub struct BaselineChipTimer;

    const TIMER_FONT_PX: f32 = 10.0;
    /// The italic digits hang just below the icon's lower edge, as the
    /// reference frames show them.
    const TIMER_DROP_PX: f32 = 8.0;
    /// Times shown as whole seconds.
    const SECONDS_RANGE: std::ops::Range<u32> = 1..60;
    /// Times shown as whole minutes with an `m` suffix. The reference shows
    /// "44m" after a GM chocobo, "29m" after a 30-minute rental and "59m" on
    /// one-hour effects, so the minutes round down.
    const MINUTES_RANGE: std::ops::Range<u32> = 60..3600;
    const SECS_PER_HOUR: u32 = 3600;
    /// The reference never prints more than "99h"; longer timers clamp to it.
    const MAX_HOURS_SHOWN: u32 = 99;

    /// The reference still counts a full hour this many seconds after it began: it reads "6h" on
    /// a fresh Signet (21599 s left) and turns from "2h" to "1h" at about 7196 s.
    const HOUR_SLACK_SECS: u32 = 3;

    /// Seconds, then minutes, then whole hours with an `h` suffix. Hours and
    /// minutes round down, apart from [`HOUR_SLACK_SECS`]. The reference shows
    /// "99h" on its longest timers.
    pub fn timer_label(remaining_secs: u32) -> String {
        if SECONDS_RANGE.contains(&remaining_secs) {
            remaining_secs.to_string()
        } else if MINUTES_RANGE.contains(&remaining_secs) {
            format!("{}m", remaining_secs / 60)
        } else if remaining_secs >= SECS_PER_HOUR {
            let hours = remaining_secs.saturating_add(HOUR_SLACK_SECS) / SECS_PER_HOUR;
            format!("{}h", hours.min(MAX_HOURS_SHOWN))
        } else {
            String::new()
        }
    }

    /// The label has no horizontal inset, so the chip's `justify_content` centres it.
    pub(super) fn spawn_chip_timer(chip: &mut ChildSpawnerCommands) {
        style::spawn_outlined_smooth(
            chip,
            Node {
                position_type: PositionType::Absolute,
                bottom: pt(-TIMER_DROP_PX),
                ..default()
            },
            (BaselineChipTimer, crate::hud::typography::CatalogueItalic),
            "",
            TIMER_FONT_PX,
            theme::STATUS_COUNTDOWN,
        );
    }

    pub fn update_baseline_status_timers(
        state: Res<SceneState>,
        display: Res<StatusTimerDisplay>,
        cache: Res<StatusIconCache>,
        time: Res<Time<Real>>,
        mut chips: Query<(
            Entity,
            &StatusChip,
            &mut ChipExpiryPhase,
            &mut ImageNode,
            &Node,
        )>,
        children: Query<&Children>,
        mut timers: Query<&mut Text, With<BaselineChipTimer>>,
    ) {
        // Status expiries use local Unix seconds, as the enhanced formatter reads them.
        let now = kuluu_snapshot::recast_now_unix();
        let elapsed = time.elapsed_secs();
        let expiries = &state.snapshot.status_icon_expiries;
        for (entity, chip, mut chip_phase, mut image, node) in &mut chips {
            let counts_down = node.display != Display::None
                && state
                    .snapshot
                    .status_icons
                    .get(chip.slot)
                    .is_some_and(|&icon| !cache.timer_hidden(icon));
            let expiry = expiries
                .get(chip.slot)
                .copied()
                .filter(|&expiry| counts_down && expiry != 0);
            let phase = expiry
                .map(|expiry| expiry_phase(expiry, now))
                .unwrap_or(ExpiryPhase::Steady);
            if chip_phase.0 != phase {
                chip_phase.0 = phase;
            }
            let want = expiry
                .filter(|_| display.0 && phase != ExpiryPhase::LabelHidden)
                .map(|expiry| timer_label(expiry.saturating_sub(now)))
                .unwrap_or_default();
            for part in children.iter_descendants(entity) {
                if let Ok(mut text) = timers.get_mut(part) {
                    if **text != want {
                        **text = want.clone();
                    }
                }
            }
            // A chip without a DAT icon keeps its transparent image tint, which
            // the numeric fallback uses.
            if image.color != Color::NONE {
                let want_color =
                    if matches!(phase, ExpiryPhase::Flashing | ExpiryPhase::LabelHidden) {
                        Color::WHITE.with_alpha(pulse_alpha(elapsed))
                    } else {
                        Color::WHITE
                    };
                if image.color != want_color {
                    image.color = want_color;
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use bevy::ecs::system::RunSystemOnce;

        fn chip_timer_texts(world: &mut World) -> Vec<String> {
            let labels: HashMap<Entity, String> = world
                .query_filtered::<(Entity, &Text), With<BaselineChipTimer>>()
                .iter(world)
                .map(|(e, text)| (e, text.0.clone()))
                .collect();
            let mut chips = world.query::<(Entity, &StatusChip)>();
            let mut children = world.query::<&Children>();
            let children = children.query(world);
            let mut by_slot: Vec<(usize, String)> = chips
                .iter(world)
                .map(|(entity, chip)| {
                    let label = children
                        .iter_descendants(entity)
                        .find_map(|part| labels.get(&part).cloned())
                        .expect("every chip carries a countdown label");
                    (chip.slot, label)
                })
                .collect();
            by_slot.sort_by_key(|(slot, _)| *slot);
            by_slot.into_iter().map(|(_, label)| label).collect()
        }

        #[test]
        fn a_countdown_draws_over_the_icon_row_below() {
            let mut app = App::new();
            app.init_resource::<Assets<Image>>();
            app.world_mut()
                .run_system_once(spawn_status_ribbon)
                .unwrap();

            let world = app.world_mut();
            let depth: HashMap<usize, i32> = world
                .query::<(&StatusChip, &ZIndex)>()
                .iter(world)
                .map(|(chip, z)| (chip.slot, z.0))
                .collect();
            assert_eq!(depth.len(), MAX_VISIBLE);
            for slot in ICONS_PER_ROW..MAX_VISIBLE {
                assert!(depth[&(slot - ICONS_PER_ROW)] > depth[&slot]);
            }
        }

        #[test]
        fn the_countdown_is_italic_and_outlined_on_every_side() {
            let mut app = App::new();
            app.init_resource::<Assets<Image>>();
            app.world_mut()
                .run_system_once(spawn_status_ribbon)
                .unwrap();

            let world = app.world_mut();
            let labels: Vec<(Color, Entity)> = world
                .query_filtered::<(&TextColor, &ChildOf), (
                    With<BaselineChipTimer>,
                    With<crate::hud::typography::CatalogueItalic>,
                )>()
                .iter(world)
                .map(|(color, parent)| (color.0, parent.parent()))
                .collect();
            assert_eq!(labels.len(), MAX_VISIBLE);

            let mut strokes = world.query_filtered::<&ChildOf, With<style::OutlineStroke>>();
            for (color, holder) in labels {
                assert_eq!(color, theme::STATUS_COUNTDOWN);
                let around = strokes.iter(world).filter(|c| c.parent() == holder).count();
                assert_eq!(around, style::OUTLINE_OFFSETS.len());
            }
        }

        #[test]
        fn the_label_is_whole_seconds_then_minutes_then_hours() {
            assert_eq!(timer_label(42), "42");
            assert_eq!(timer_label(7), "7");
            assert_eq!(timer_label(0), "");
            assert_eq!(timer_label(60), "1m");
            assert_eq!(timer_label(1799), "29m");
            assert_eq!(timer_label(2699), "44m");
            assert_eq!(timer_label(3599), "59m");
            assert_eq!(timer_label(3600), "1h");
            assert_eq!(timer_label(5400), "1h");
            assert_eq!(timer_label(7196), "1h");
            assert_eq!(timer_label(7197), "2h");
            assert_eq!(timer_label(7200), "2h");
            assert_eq!(timer_label(21_599), "6h", "a fresh Signet");
            assert_eq!(timer_label(356_400), "99h");
            assert_eq!(
                timer_label(kuluu_snapshot::MAX_STATUS_TIMER_SECS),
                "99h",
                "the reference caps the hour display at 99h"
            );
        }

        #[test]
        fn the_phase_switches_at_the_recorded_reference_times() {
            let now = 1_700_000_000;
            // Recorded Protect 25 s trial: steady on the "16" label, first dim
            // on "15"; the last label is "6" and it is gone from the next second.
            assert_eq!(expiry_phase(now + 16, now), ExpiryPhase::Steady);
            assert_eq!(expiry_phase(now + 15, now), ExpiryPhase::Flashing);
            assert_eq!(expiry_phase(now + 7, now), ExpiryPhase::Flashing);
            assert_eq!(expiry_phase(now + 6, now), ExpiryPhase::Flashing);
            assert_eq!(expiry_phase(now + 5, now), ExpiryPhase::LabelHidden);
            assert_eq!(expiry_phase(now + 1, now), ExpiryPhase::LabelHidden);
            assert_eq!(expiry_phase(now, now), ExpiryPhase::LabelHidden);
            assert_eq!(
                expiry_phase(0, now),
                ExpiryPhase::Steady,
                "a permanent effect never pulses"
            );
        }

        #[test]
        fn the_pulse_runs_one_sine_cycle_per_reference_period() {
            assert!((pulse_alpha(0.0) - 1.0).abs() < 1e-5);
            assert!((pulse_alpha(PULSE_PERIOD_SECS / 2.0) - 0.0).abs() < 1e-5);
            assert!((pulse_alpha(PULSE_PERIOD_SECS / 4.0) - 0.5).abs() < 1e-5);
            assert!((pulse_alpha(PULSE_PERIOD_SECS) - 1.0).abs() < 1e-5);
            assert!((pulse_alpha(5.0 * PULSE_PERIOD_SECS + 0.1) - pulse_alpha(0.1)).abs() < 1e-4);
            for step in 0..100 {
                let a = pulse_alpha(step as f32 * 0.01);
                assert!((0.0..=1.0).contains(&a), "alpha {a} out of range");
            }
        }

        fn timer_app() -> App {
            let mut app = App::new();
            app.init_resource::<Assets<Image>>()
                .init_resource::<SceneState>()
                .init_resource::<StatusTimerDisplay>()
                .init_resource::<StatusIconCache>()
                .insert_resource(Time::<Real>::default());
            app.world_mut()
                .run_system_once(spawn_status_ribbon)
                .unwrap();
            for (_, mut node) in app
                .world_mut()
                .query::<(&StatusChip, &mut Node)>()
                .iter_mut(app.world_mut())
            {
                node.display = Display::Flex;
            }
            app
        }

        fn chip_phase(world: &mut World, slot: usize) -> ExpiryPhase {
            world
                .query::<(&StatusChip, &ChipExpiryPhase)>()
                .iter(world)
                .find(|(chip, _)| chip.slot == slot)
                .map(|(_, phase)| phase.0)
                .expect("chip")
        }

        fn chip_alpha(world: &mut World, slot: usize) -> f32 {
            world
                .query::<(&StatusChip, &ImageNode)>()
                .iter(world)
                .find(|(chip, _)| chip.slot == slot)
                .map(|(_, image)| image.color.alpha())
                .expect("chip")
        }

        #[test]
        fn the_countdown_hides_below_six_seconds_while_the_icon_pulses() {
            let now = kuluu_snapshot::recast_now_unix();
            let mut app = timer_app();
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(std::time::Duration::from_secs_f32(PULSE_PERIOD_SECS / 2.0));
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.status_icons = vec![40, 40, 40, 40];
                state.snapshot.status_icon_expiries = vec![now + 150, now + 10, now + 7, now + 5];
            }
            app.world_mut()
                .run_system_once(update_baseline_status_timers)
                .unwrap();

            let texts = chip_timer_texts(app.world_mut());
            assert_eq!(texts[0], "2m");
            assert!(!texts[1].is_empty());
            assert!(!texts[2].is_empty(), "the label shows down to 6 s");
            assert_eq!(texts[3], "", "the label hides below 6 s");
            assert_eq!(chip_phase(app.world_mut(), 0), ExpiryPhase::Steady);
            assert_eq!(chip_phase(app.world_mut(), 1), ExpiryPhase::Flashing);
            assert_eq!(chip_phase(app.world_mut(), 2), ExpiryPhase::Flashing);
            assert_eq!(chip_phase(app.world_mut(), 3), ExpiryPhase::LabelHidden);
            assert_eq!(chip_alpha(app.world_mut(), 0), 1.0);
            assert!(
                chip_alpha(app.world_mut(), 1) < 0.05,
                "half a period in, the icon is at its dimmest"
            );
        }

        #[test]
        fn timer_display_off_hides_labels_but_keeps_the_pulse() {
            let now = kuluu_snapshot::recast_now_unix();
            let mut app = timer_app();
            app.world_mut().resource_mut::<StatusTimerDisplay>().0 = false;
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.status_icons = vec![40, 40];
                state.snapshot.status_icon_expiries = vec![now + 150, now + 10];
            }
            app.world_mut()
                .run_system_once(update_baseline_status_timers)
                .unwrap();
            let texts = chip_timer_texts(app.world_mut());
            assert_eq!(texts[..2], ["", ""]);
            assert_eq!(chip_phase(app.world_mut(), 1), ExpiryPhase::Flashing);
        }

        #[test]
        fn removal_clears_the_phase_and_tint() {
            let now = kuluu_snapshot::recast_now_unix();
            let mut app = timer_app();
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(std::time::Duration::from_secs_f32(PULSE_PERIOD_SECS / 2.0));
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.status_icons = vec![40];
                state.snapshot.status_icon_expiries = vec![now + 10];
            }
            app.world_mut()
                .run_system_once(update_baseline_status_timers)
                .unwrap();
            assert_eq!(chip_phase(app.world_mut(), 0), ExpiryPhase::Flashing);
            assert!(chip_alpha(app.world_mut(), 0) < 0.05);

            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.status_icons.clear();
                state.snapshot.status_icon_expiries.clear();
            }
            for (_, mut node) in app
                .world_mut()
                .query::<(&StatusChip, &mut Node)>()
                .iter_mut(app.world_mut())
            {
                node.display = Display::None;
            }
            app.world_mut()
                .run_system_once(update_baseline_status_timers)
                .unwrap();
            assert_eq!(chip_phase(app.world_mut(), 0), ExpiryPhase::Steady);
            assert_eq!(chip_alpha(app.world_mut(), 0), 1.0);
        }
    }
}

pub fn spawn_status_ribbon(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = transparent_placeholder(&mut images);
    let pitch = cell_pitch_px();
    let icon_gap = pitch - ICON_SIZE_PX;
    let timer_line = timer_line_px();
    let row_width = ICONS_PER_ROW as f32 * pitch;

    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            StatusRibbon,
            kuluu_render_ui::hud_hide::StatusIconCluster,
            crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::StatusIcons),
            Node {
                width: pt(row_width),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::FlexStart,
                align_content: AlignContent::FlexStart,
                column_gap: pt(icon_gap),
                row_gap: pt(timer_line + ROW_CLEARANCE_PX),
                border: UiRect::all(pt(1.0)),
                ..default()
            },
            BorderColor::all(Color::NONE),
        ))
        .with_children(|p| {
            for slot in 0..MAX_VISIBLE {
                p.spawn((
                    StatusChip { slot },
                    ChipExpiryPhase::default(),
                    // A countdown reaches into the icon row below it and draws over those icons.
                    ZIndex((MAX_VISIBLE - slot) as i32),
                    Node {
                        width: pt(ICON_SIZE_PX),
                        height: pt(ICON_SIZE_PX),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::all(pt(1.0)),
                        display: Display::None,
                        ..default()
                    },
                    ImageNode::new(placeholder.clone()),
                    BackgroundColor(Color::NONE),
                    BorderColor::all(Color::NONE),
                    Hovered::default(),
                ))
                .with_children(|chip| {
                    chip.spawn((
                        StatusChipFallback,
                        Text::new(""),
                        style::text_font(10.0),
                        TextColor(theme::TEXT),
                    ));
                    #[cfg(feature = "enhanced-buff-timers")]
                    timers::spawn_chip_timer(chip, pitch);
                    #[cfg(not(feature = "enhanced-buff-timers"))]
                    baseline_timer::spawn_chip_timer(chip);
                });
            }
        });
}

pub fn update_status_ribbon(
    state: Res<SceneState>,
    dat_root: Res<StatusIconDatRoot>,
    mut cache: ResMut<StatusIconCache>,
    mut images: ResMut<Assets<Image>>,
    mut chips: Query<(
        &StatusChip,
        &Children,
        &mut Node,
        &mut ImageNode,
        &mut BackgroundColor,
    )>,
    mut text_q: Query<&mut Text, With<StatusChipFallback>>,
) {
    if !state.dirty {
        return;
    }
    let icons = &state.snapshot.status_icons;

    for (chip, children, mut node, mut image_node, mut bg) in chips.iter_mut() {
        let Some(&icon_id) = icons.get(chip.slot) else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        if node.display == Display::None {
            node.display = Display::Flex;
        }

        match cache.ensure(icon_id, &dat_root, &mut images) {
            Some(handle) => {
                if image_node.image != handle {
                    image_node.image = handle;
                }
                if image_node.color != Color::WHITE {
                    image_node.color = Color::WHITE;
                }
                if bg.0 != Color::NONE {
                    bg.0 = Color::NONE;
                }
                set_fallback_text(children, &mut text_q, "");
            }
            None => {
                if image_node.color.alpha() != 0.0 {
                    image_node.color = Color::NONE;
                }
                // The number stands in for icons only while the status DAT is not
                // loaded. An id without a record draws nothing.
                let (want_bg, label) = if cache.dat.is_some() {
                    (Color::NONE, String::new())
                } else {
                    (grid_cell_colors(false, false).0 .0, icon_id.to_string())
                };
                if bg.0 != want_bg {
                    bg.0 = want_bg;
                }
                set_fallback_text(children, &mut text_q, &label);
            }
        }
    }
}

/// Frames only the selected chip while the ribbon holds the active-window
/// cursor: bright (`CURSOR`) when that buff is player-cancelable, muted
/// otherwise, so the player can see which buffs Confirm will click off. The
/// reference draws no frame around the ribbon itself.
pub fn update_status_ribbon_selection(
    mode: Res<kuluu_render_ui::input_mode::InputMode>,
    state: Res<SceneState>,
    mut chips: Query<(&StatusChip, &mut BorderColor)>,
) {
    use kuluu_render_ui::input_mode::{InputMode, PassiveCursorFocus};

    if !mode.is_changed() && !state.is_changed() {
        return;
    }

    let (focused, cursor) = match &*mode {
        InputMode::PassiveCursor(s) if matches!(s.focus, PassiveCursorFocus::StatusIcons) => {
            (true, s.status_cursor)
        }
        _ => (false, usize::MAX),
    };

    let icons = &state.snapshot.status_icons;
    for (chip, mut border) in chips.iter_mut() {
        let want = if focused && chip.slot == cursor {
            let icon = icons.get(chip.slot).copied().unwrap_or(0);
            if ffxi_vocab::status_effects::is_cancelable(icon) {
                theme::CURSOR
            } else {
                theme::MUTED
            }
        } else {
            Color::NONE
        };
        if border.left != want {
            *border = BorderColor::all(want);
        }
    }
}

fn set_fallback_text(
    children: &Children,
    text_q: &mut Query<&mut Text, With<StatusChipFallback>>,
    want: &str,
) {
    for child in children.iter() {
        if let Ok(mut text) = text_q.get_mut(child) {
            if **text != want {
                **text = want.to_string();
            }
        }
    }
}

/// Optional countdown formatter and wider chip layout.
/// The original October client shows a single self-effect countdown with Timer Display.
/// See `docs/feature-census-october-status-timer.json` for that observation's scope.
/// This feature's multi-effect spacing and long-duration formats remain separate enhancements.
#[cfg(feature = "enhanced-buff-timers")]
pub mod timers {
    use super::*;

    #[derive(Component)]
    pub struct StatusChipTimer;

    const TIMER_FONT_PX: f32 = 8.0;

    /// Blank space kept between two neighbouring countdowns at their widest, so a
    /// full row of long timers still reads as one number per icon.
    const TIMER_LABEL_GAP_PX: f32 = 4.0;

    /// The widest string [`ribbon_timer`] emits, which is what the chip pitch
    /// reserves room for; `ribbon_timer_never_exceeds_reserved_width` pins it.
    const WIDEST_RIBBON_TIMER: &str = "59:59";

    /// Past this many hours even the minutes are noise, and dropping them is what
    /// holds the label inside the reserved width for expiries out at
    /// [`kuluu_snapshot::MAX_STATUS_TIMER_SECS`].
    const COARSE_TIMER_HOURS: u32 = 10;

    /// Countdown text for a 20px chip: seconds are what matter on a 30-second
    /// debuff and noise on a 3-hour food buff, and shedding precision as the
    /// duration grows is what keeps every label inside one chip pitch instead of
    /// running into its neighbour.
    fn ribbon_timer(remaining_secs: u32) -> String {
        let (h, m, s) = (
            remaining_secs / 3600,
            (remaining_secs % 3600) / 60,
            remaining_secs % 60,
        );
        match h {
            0 => format!("{m}:{s:02}"),
            _ if h < COARSE_TIMER_HOURS => format!("{h}h{m:02}"),
            _ => format!("{h}h"),
        }
    }

    /// Horizontal pitch of one chip: wide enough for the icon and for a
    /// full-width countdown centred under it, so neither the art nor the label
    /// can collide with the neighbouring slot.
    pub(super) fn cell_pitch_px() -> f32 {
        let label = kuluu_render_ui::ui_font::text_width_px(WIDEST_RIBBON_TIMER, TIMER_FONT_PX);
        (ICON_SIZE_PX + MIN_ICON_GAP_PX).max(label + TIMER_LABEL_GAP_PX)
    }

    pub(super) fn timer_line_px() -> f32 {
        kuluu_render_ui::ui_font::line_height_px(TIMER_FONT_PX)
    }

    /// The label is centred on the chip pitch, not on the icon, so it
    /// overhangs evenly into the gap either side.
    pub(super) fn spawn_chip_timer(chip: &mut ChildSpawnerCommands, pitch: f32) {
        let overhang = (pitch - ICON_SIZE_PX) / 2.0;
        chip.spawn((
            StatusChipTimer,
            Node {
                position_type: PositionType::Absolute,
                bottom: pt(-timer_line_px()),
                left: pt(-overhang),
                width: pt(pitch),
                ..default()
            },
            Text::new(""),
            TextLayout {
                justify: Justify::Center,
                linebreak: LineBreak::NoWrap,
            },
            style::text_font(TIMER_FONT_PX),
            TextColor(theme::TITLE),
        ));
    }

    pub fn update_status_timers(
        state: Res<SceneState>,
        chips: Query<(&StatusChip, &Children)>,
        mut timer_q: Query<&mut Text, With<StatusChipTimer>>,
    ) {
        // Status expiries use local Unix seconds, independent of world-time offsets and lighting holds.
        let now = kuluu_snapshot::recast_now_unix();
        let expiries = &state.snapshot.status_icon_expiries;
        for (chip, children) in chips.iter() {
            let want = expiries
                .get(chip.slot)
                .copied()
                .filter(|&e| e != 0)
                .map(|e| e.saturating_sub(now))
                .filter(|&r| r > 0)
                .map(ribbon_timer)
                .unwrap_or_default();
            for child in children.iter() {
                if let Ok(mut text) = timer_q.get_mut(child) {
                    if **text != want {
                        **text = want.clone();
                    }
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use bevy::ecs::system::RunSystemOnce;

        /// Every countdown the pipeline can deliver has to fit the width the
        /// chip pitch reserves, or neighbouring labels run together.
        #[test]
        fn ribbon_timer_never_exceeds_reserved_width() {
            let reserved = WIDEST_RIBBON_TIMER.chars().count();
            for secs in 1..=kuluu_snapshot::MAX_STATUS_TIMER_SECS {
                let label = ribbon_timer(secs);
                assert!(
                    label.chars().count() <= reserved,
                    "{secs}s renders as {label:?}, wider than {WIDEST_RIBBON_TIMER:?}"
                );
            }
        }

        #[test]
        fn ribbon_timer_drops_seconds_past_the_hour() {
            assert_eq!(ribbon_timer(84), "1:24");
            assert_eq!(ribbon_timer(602), "10:02");
            assert_eq!(ribbon_timer(3599), "59:59");
            assert_eq!(ribbon_timer(3600), "1h00");
            assert_eq!(ribbon_timer(7_245), "2h00");
            assert_eq!(ribbon_timer(10_800), "3h00");
            assert_eq!(ribbon_timer(kuluu_snapshot::MAX_STATUS_TIMER_SECS), "100h");
        }

        #[test]
        fn cell_pitch_fits_the_widest_label_and_the_icon() {
            let pitch = cell_pitch_px();
            let label = kuluu_render_ui::ui_font::text_width_px(WIDEST_RIBBON_TIMER, TIMER_FONT_PX);
            assert!(
                pitch >= label + TIMER_LABEL_GAP_PX,
                "pitch {pitch} leaves no gap between {label}px labels"
            );
            assert!(pitch >= ICON_SIZE_PX + MIN_ICON_GAP_PX, "pitch {pitch}");
            assert!(
                pitch < ICON_SIZE_PX * 2.0,
                "pitch {pitch} orphans the label (centring on the pitch must not push it off its own icon)"
            );
        }

        /// `update_status_timers` reads the clock again after this test does, so
        /// the expiry sits mid-bucket: every remaining time in 2h00..2h01 renders
        /// identically, leaving 30s of slack for wall clock passing in between.
        const MID_BUCKET_REMAINING_SECS: u32 = 2 * 3600 + 30;
        const MID_BUCKET_LABEL: &str = "2h00";

        #[test]
        fn enhanced_build_draws_a_countdown_under_each_chip() {
            let now = kuluu_snapshot::recast_now_unix();
            let mut app = App::new();
            app.init_resource::<Assets<Image>>()
                .init_resource::<SceneState>();
            app.world_mut()
                .run_system_once(spawn_status_ribbon)
                .unwrap();

            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.status_icons = vec![10, 20];
            state.snapshot.status_icon_expiries = vec![now + MID_BUCKET_REMAINING_SECS, 0];
            app.world_mut()
                .run_system_once(update_status_timers)
                .unwrap();

            assert_eq!(
                chip_timer_texts(app.world_mut())[..2],
                [MID_BUCKET_LABEL, ""]
            );
        }

        #[test]
        fn countdown_ignores_held_and_offset_world_time() {
            for held in [false, true] {
                let mut clock = kuluu_render_core::vana_time::VanaClock::anchored_at_hour(12.0);
                if held {
                    clock.freeze(kuluu_render_core::vana_time::ClockHoldOrigin::DebugRow);
                }
                let now = kuluu_snapshot::recast_now_unix();
                let mut app = App::new();
                app.init_resource::<Assets<Image>>()
                    .init_resource::<SceneState>()
                    .insert_resource(clock);
                app.world_mut()
                    .run_system_once(spawn_status_ribbon)
                    .unwrap();
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.status_icons = vec![33, 12, 10, 20];
                state.snapshot.status_icon_expiries =
                    vec![now + MID_BUCKET_REMAINING_SECS, 0, now - 1];

                app.world_mut()
                    .run_system_once(update_status_timers)
                    .unwrap();
                assert_eq!(
                    &chip_timer_texts(app.world_mut())[..4],
                    &[MID_BUCKET_LABEL, "", "", ""],
                    "world clock held={held} must not change local Unix expiries"
                );
            }
        }

        #[test]
        fn countdown_does_not_require_a_world_clock_provider() {
            let now = kuluu_snapshot::recast_now_unix();
            let mut app = App::new();
            app.init_resource::<Assets<Image>>()
                .init_resource::<SceneState>();
            app.world_mut()
                .run_system_once(spawn_status_ribbon)
                .unwrap();
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.snapshot.status_icons = vec![33];
            state.snapshot.status_icon_expiries = vec![now + MID_BUCKET_REMAINING_SECS];
            app.world_mut()
                .run_system_once(update_status_timers)
                .unwrap();
            assert_eq!(chip_timer_texts(app.world_mut())[0], MID_BUCKET_LABEL);
        }

        #[cfg(not(target_arch = "wasm32"))]
        #[test]
        #[ignore = "requires an installed client and GPU; writes a production status countdown capture"]
        fn status_countdown_clock_production_capture() {
            let output = std::env::var("KULUU_CAPTURE_DIR").expect("KULUU_CAPTURE_DIR");
            std::fs::create_dir_all(&output).unwrap();
            let dat = ffxi_dat::archive::open_test_install().expect("installed status icons");
            let mut clock = kuluu_render_core::vana_time::VanaClock::anchored_at_hour(12.0);
            clock.freeze(kuluu_render_core::vana_time::ClockHoldOrigin::DebugRow);
            let mut app = App::new();
            app.add_plugins(
                DefaultPlugins
                    .set(WindowPlugin {
                        primary_window: None,
                        exit_condition: bevy::window::ExitCondition::DontExit,
                        ..default()
                    })
                    .disable::<bevy::winit::WinitPlugin>()
                    .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>(),
            )
            .insert_resource(ClearColor(Color::srgb(0.2, 0.2, 0.2)))
            .insert_resource(StatusIconDatRoot(Some(Arc::new(dat))))
            .init_resource::<StatusIconCache>()
            .init_resource::<SceneState>()
            .insert_resource(clock)
            .add_systems(Startup, spawn_status_ribbon)
            .add_systems(Update, (update_status_ribbon, update_status_timers).chain());
            app.finish();
            app.cleanup();
            let mut image =
                Image::new_target_texture(256, 128, TextureFormat::Rgba8UnormSrgb, None);
            image.texture_descriptor.usage |=
                bevy::render::render_resource::TextureUsages::COPY_SRC;
            let target = app.world_mut().resource_mut::<Assets<Image>>().add(image);
            app.world_mut().spawn((
                Camera2d,
                IsDefaultUiCamera,
                bevy::camera::RenderTarget::Image(target.clone().into()),
            ));
            let mut state = app.world_mut().resource_mut::<SceneState>();
            state.dirty = true;
            state.snapshot.status_icons = vec![33];
            state.snapshot.status_icon_expiries =
                vec![kuluu_snapshot::recast_now_unix() + MID_BUCKET_REMAINING_SECS];
            crate::hud::quantity_capture::capture(
                &mut app,
                &target,
                &format!("{output}/status-countdown.png"),
            );
            println!(
                "rendered countdown labels: {:?}",
                chip_timer_texts(app.world_mut())
            );
        }

        fn chip_timer_texts(world: &mut World) -> Vec<String> {
            let labels: HashMap<Entity, String> = world
                .query_filtered::<(Entity, &Text), With<StatusChipTimer>>()
                .iter(world)
                .map(|(e, text)| (e, text.0.clone()))
                .collect();
            let mut by_slot: Vec<(usize, String)> = world
                .query::<(&StatusChip, &Children)>()
                .iter(world)
                .map(|(chip, children)| {
                    let label = children
                        .iter()
                        .find_map(|child| labels.get(&child).cloned())
                        .expect("every chip carries a countdown label");
                    (chip.slot, label)
                })
                .collect();
            by_slot.sort_by_key(|(slot, _)| *slot);
            by_slot.into_iter().map(|(_, label)| label).collect()
        }
    }
}

/// Enhanced (non-reference) hover tooltip for the status ribbon: shows the buff's
/// name from the scraped status-effect table when the pointer is over a chip.
#[cfg(feature = "enhanced-buff-tooltips")]
pub mod tooltip {
    use super::*;
    use crate::hud::chrome::{panel_frame, PanelChrome};
    use kuluu_render_core::pointer_state::MousePointer;

    #[derive(Component)]
    pub struct BuffTooltip;

    #[derive(Component)]
    pub struct BuffTooltipText;

    const TOOLTIP_OFFSET_PX: Vec2 = Vec2::new(16.0, 16.0);

    /// Draws the hovered chip's effect name beside the pointer.
    pub struct BuffTooltipPlugin {
        spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
    }

    impl BuffTooltipPlugin {
        /// `schedule` spawns the tooltip; the host despawns `InGameEntity` roots.
        pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
            Self {
                spawn_schedule: schedule.intern(),
            }
        }
    }

    impl Plugin for BuffTooltipPlugin {
        fn build(&self, app: &mut App) {
            app.add_systems(self.spawn_schedule, spawn_buff_tooltip)
                .add_systems(Update, update_buff_tooltip.after(StatusRibbonSet));
        }
    }

    pub fn spawn_buff_tooltip(mut commands: Commands) {
        commands
            .spawn((
                kuluu_render_core::components::InGameEntity,
                BuffTooltip,
                Node {
                    position_type: PositionType::Absolute,
                    left: pt(-1000.0),
                    top: pt(-1000.0),
                    padding: UiRect::axes(pt(6.0), pt(3.0)),
                    border: UiRect::all(pt(1.0)),
                    display: Display::None,
                    ..default()
                },
                panel_frame(PanelChrome::PLAIN),
                ZIndex(i32::MAX - 1),
            ))
            .with_children(|p| {
                p.spawn((
                    BuffTooltipText,
                    Text::new(""),
                    style::text_font(12.0),
                    TextColor(theme::TEXT),
                ));
            });
    }

    pub fn update_buff_tooltip(
        state: Res<SceneState>,
        pointer: Res<MousePointer>,
        chips: Query<(Entity, &StatusChip, &Hovered)>,
        pointers: Option<Res<bevy::picking::events::PointerState>>,
        parents: Query<&ChildOf>,
        mut card_q: Query<&mut Node, With<BuffTooltip>>,
        mut text_q: Query<&mut Text, With<BuffTooltipText>>,
    ) {
        let Ok(mut card) = card_q.single_mut() else {
            return;
        };

        let icons = &state.snapshot.status_icons;
        let hovered_icon = chips
            .iter()
            .find(|(entity, _, hovered)| {
                hovered.0
                    || pointers.as_ref().is_some_and(|pointers| {
                        kuluu_render_core::pointer_state::primary_pointer_is_held(
                            *entity, pointers, &parents,
                        )
                    })
            })
            .and_then(|(_, chip, _)| icons.get(chip.slot).copied());

        let name = hovered_icon.and_then(ffxi_vocab::status_names::lookup);
        let Some(name) = name else {
            if card.display != Display::None {
                card.display = Display::None;
            }
            return;
        };

        if card.display == Display::None {
            card.display = Display::Flex;
        }
        if let Some(pos) = pointer.cursor_pos {
            let want_left = pt(pos.x + TOOLTIP_OFFSET_PX.x);
            let want_top = pt(pos.y + TOOLTIP_OFFSET_PX.y);
            if card.left != want_left {
                card.left = want_left;
            }
            if card.top != want_top {
                card.top = want_top;
            }
        }
        if let Ok(mut text) = text_q.single_mut() {
            if text.as_str() != name {
                **text = name.to_string();
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use bevy::ecs::system::RunSystemOnce;

        #[test]
        fn the_tooltip_takes_the_shared_hud_chrome() {
            let mut world = World::new();
            world.run_system_once(spawn_buff_tooltip).unwrap();
            let chrome = world
                .query_filtered::<&PanelChrome, With<BuffTooltip>>()
                .single(&world)
                .unwrap();
            assert!(!chrome.is_menu_window());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn slot_allocation_matches_icon_index() {
        let icons = [10u16, 20, 30];
        for slot in 0..MAX_VISIBLE {
            let got = icons.get(slot).copied();
            let want = match slot {
                0 => Some(10),
                1 => Some(20),
                2 => Some(30),
                _ => None,
            };
            assert_eq!(got, want, "slot {slot}");
        }
    }

    /// A build without `enhanced-buff-timers` reserves no timer space.
    /// Its countdown labels are absolute and overlap the icon edge.
    #[cfg(not(feature = "enhanced-buff-timers"))]
    #[test]
    fn default_build_packs_the_ribbon_tight_under_overlaid_countdowns() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>();
        app.world_mut()
            .run_system_once(spawn_status_ribbon)
            .unwrap();

        let world = app.world_mut();
        let ribbon = world
            .query_filtered::<&Node, With<StatusRibbon>>()
            .iter(world)
            .next()
            .expect("ribbon spawned")
            .clone();
        assert_eq!(ribbon.column_gap, pt(MIN_ICON_GAP_PX));
        assert_eq!(ribbon.row_gap, pt(ROW_CLEARANCE_PX));
        assert_eq!(
            ribbon.width,
            pt(ICONS_PER_ROW as f32 * (ICON_SIZE_PX + MIN_ICON_GAP_PX))
        );
        assert_eq!(
            ribbon.margin,
            UiRect::default(),
            "the HUD slot before the row sets its start"
        );
        assert_eq!(ICONS_PER_ROW, 9, "the reference wraps nine icons per row");
        assert_eq!(ICON_SIZE_PX, 24.0);

        let texts: Vec<Entity> = world
            .query_filtered::<Entity, (With<Text>, Without<style::OutlineStroke>)>()
            .iter(world)
            .collect();
        assert_eq!(
            texts.len(),
            2 * MAX_VISIBLE,
            "a chip holds the icon-id fallback text and one countdown label"
        );
        let holders: Vec<Entity> = world
            .query_filtered::<&ChildOf, With<baseline_timer::BaselineChipTimer>>()
            .iter(world)
            .map(ChildOf::parent)
            .collect();
        assert_eq!(holders.len(), MAX_VISIBLE);
        assert!(holders.iter().all(|&holder| {
            world.get::<Node>(holder).unwrap().position_type == PositionType::Absolute
        }));
        let italic_labels = world
            .query_filtered::<Entity, With<crate::hud::typography::CatalogueItalic>>()
            .iter(world)
            .count();
        assert_eq!(italic_labels, MAX_VISIBLE, "countdowns use the italic face");
    }

    /// The mounted effect (252) is an ordinary status-list entry: the ribbon
    /// shows one chip while it is present and hides it once the server drops it.
    #[test]
    fn mounted_effect_shows_one_chip_until_it_leaves_the_status_list() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<StatusIconDatRoot>()
            .init_resource::<StatusIconCache>()
            .init_resource::<SceneState>();
        app.world_mut()
            .run_system_once(spawn_status_ribbon)
            .unwrap();

        let shown = |world: &mut World| {
            let mut query = world.query::<(&StatusChip, &Node)>();
            query
                .iter(world)
                .filter(|(_, node)| node.display != Display::None)
                .count()
        };

        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.dirty = true;
        state.snapshot.status_icons = vec![252];
        app.world_mut()
            .run_system_once(update_status_ribbon)
            .unwrap();
        assert_eq!(shown(app.world_mut()), 1);

        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.dirty = true;
        state.snapshot.status_icons = Vec::new();
        app.world_mut()
            .run_system_once(update_status_ribbon)
            .unwrap();
        assert_eq!(shown(app.world_mut()), 0);
    }

    #[test]
    fn an_id_without_a_record_draws_no_number() {
        for (dat, label) in [(None, "700"), (Some(Arc::new(Vec::new())), "")] {
            let mut app = App::new();
            app.init_resource::<Assets<Image>>()
                .init_resource::<SceneState>()
                .init_resource::<StatusIconDatRoot>()
                .insert_resource(StatusIconCache { dat, ..default() });
            app.world_mut()
                .run_system_once(spawn_status_ribbon)
                .unwrap();
            {
                let mut state = app.world_mut().resource_mut::<SceneState>();
                state.snapshot.status_icons = vec![700];
                state.dirty = true;
            }
            app.world_mut()
                .run_system_once(update_status_ribbon)
                .unwrap();
            let world = app.world_mut();
            let mut texts = world.query_filtered::<&Text, With<StatusChipFallback>>();
            let shown: Vec<&str> = texts
                .iter(world)
                .map(|text| text.0.as_str())
                .filter(|text| !text.is_empty())
                .collect();
            let expected: Vec<&str> = [label].into_iter().filter(|l| !l.is_empty()).collect();
            assert_eq!(shown, expected);
        }
    }

    #[test]
    fn cache_without_root_does_not_latch() {
        let mut cache = StatusIconCache::default();
        let root = StatusIconDatRoot(None);
        assert!(cache.dat_bytes(&root).is_none());
        assert!(!cache.dat_unavailable, "must retry once root is provided");
    }
}
