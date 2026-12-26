use crate::hud::style::pt;
use bevy::prelude::*;

use crate::hud::style::{self, theme};
use kuluu_render_core::vana_time::{
    format_vana_time, moon_phase_label, HostClock, VanaClock, VanaDate, VanaWeekday,
    EARTH_EPOCH_UNIX, EARTH_SECS_PER_VANA_DAY,
};

// Placeholder cell when no map cell is selected: no matching map on native, and
// always on wasm, where crate::minimap (the grid's source) is compiled out
// (kuluu-ehye).
const GRID_CELL_UNKNOWN: &str = "(?-?)";

const FRAMES_GROUP: &str = "menu    frames  ";
const DAY_ORB_BASE_INDEX: usize = 106;
const ORB_SIZE_PX: f32 = 14.0;

#[derive(Resource, Debug, Clone, Copy)]
pub struct VanaClockVisible(pub bool);

impl Default for VanaClockVisible {
    fn default() -> Self {
        Self(true)
    }
}

/// Registers the host wall clock resource that supplies Earth time.
#[derive(Default)]
pub struct HostClockPlugin;

impl Plugin for HostClockPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HostClock>();
    }
}

#[derive(Component)]
pub struct VanaClockPanel;

#[derive(Component)]
pub struct VanaClockLabel;

#[derive(Component)]
pub struct VanaClockOrb;

pub fn spawn_vana_clock_as_child(p: &mut ChildSpawnerCommands) {
    p.spawn((
        VanaClockPanel,
        Node {
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            padding: UiRect::axes(pt(6.0), pt(2.0)),
            border: UiRect::all(pt(1.0)),
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
    ))
    .with_children(|p| {
        p.spawn((
            VanaClockOrb,
            Node {
                width: pt(ORB_SIZE_PX),
                height: pt(ORB_SIZE_PX),
                margin: UiRect::right(pt(4.0)),
                display: Display::None,
                ..default()
            },
            ImageNode::new(Handle::default()),
        ));
        style::spawn_outlined(
            p,
            Node::default(),
            VanaClockLabel,
            "0:00",
            12.0,
            theme::TEXT,
        );
    });
}

fn vana_day_rollover_toast(total_vana_days: u64) -> kuluu_render_core::snapshot::ToastEvent {
    kuluu_render_core::snapshot::ToastEvent::debug(format!(
        "📅 Vana day {} — {}",
        total_vana_days,
        VanaWeekday::from_vana_day(total_vana_days).name(),
    ))
}

pub fn update_vana_clock(
    mut q: Query<&mut Text, With<VanaClockLabel>>,
    mut orb_q: Query<(&mut Node, &mut ImageNode), With<VanaClockOrb>>,
    added_orbs: Query<(), Added<VanaClockOrb>>,
    #[cfg(not(target_arch = "wasm32"))] map_cell: Option<
        Res<crate::minimap::retail::CurrentMapCell>,
    >,
    atlas: Option<ResMut<kuluu_render_ui::ui_element_atlas::UiElementAtlas>>,
    dat_root: Option<Res<kuluu_render_ui::ui_element_atlas::UiElementDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    mut toasts: MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    vana_clock: Res<kuluu_render_core::vana_time::VanaClock>,
    scene: Option<Res<kuluu_render_core::snapshot::SceneState>>,
    tracking: Option<Res<crate::hud::widescan_tracking::WideScanTracking>>,
    mut prev_vana_day: Local<Option<u64>>,
) {
    let Ok(mut text) = q.single_mut() else {
        return;
    };

    let earth_now = vana_clock.earth_unix_secs_now();
    #[cfg(not(target_arch = "wasm32"))]
    let cell = player_grid_cell(map_cell.as_deref());
    #[cfg(target_arch = "wasm32")]
    let cell = Some(GRID_CELL_UNKNOWN.to_string());
    let in_house = scene.is_some_and(|s| s.snapshot.self_in_mog_house());
    let want = clock_label(
        &format_vana_time(earth_now),
        cell.as_deref().filter(|_| !in_house),
        tracking.as_deref().and_then(|t| t.name()),
    );
    if **text != want {
        **text = want;
    }

    let earth_since_vana = earth_now.saturating_sub(EARTH_EPOCH_UNIX);
    let total_vana_days = earth_since_vana / EARTH_SECS_PER_VANA_DAY;
    if *prev_vana_day != Some(total_vana_days) {
        if let Some(prev) = *prev_vana_day {
            if prev != total_vana_days {
                toasts.write(vana_day_rollover_toast(total_vana_days));
            }
        }
    }
    if *prev_vana_day != Some(total_vana_days) || !added_orbs.is_empty() {
        update_day_orb(&mut orb_q, total_vana_days, atlas, dat_root, &mut images);
    }
    *prev_vana_day = Some(total_vana_days);
}

/// The clock line: time, grid cell, then the Wide Scan target's name when one
/// is tracked (docs/wide-scan-tracking-observations-20261120.json). There is no
/// grid cell inside a Mog House, a Rent-a-Room or between zones.
fn clock_label(time: &str, cell: Option<&str>, tracked_name: Option<&str>) -> String {
    let line = match cell {
        Some(cell) => format!("{time} {cell}"),
        None => time.to_string(),
    };
    match tracked_name.filter(|n| !n.is_empty()) {
        Some(name) => format!("{line}  {name}"),
        None => line,
    }
}

fn update_day_orb(
    orb_q: &mut Query<(&mut Node, &mut ImageNode), With<VanaClockOrb>>,
    total_vana_days: u64,
    atlas: Option<ResMut<kuluu_render_ui::ui_element_atlas::UiElementAtlas>>,
    dat_root: Option<Res<kuluu_render_ui::ui_element_atlas::UiElementDatRoot>>,
    images: &mut Assets<Image>,
) {
    let Ok((mut node, mut image_node)) = orb_q.single_mut() else {
        return;
    };
    let (Some(mut atlas), Some(dat_root)) = (atlas, dat_root) else {
        return;
    };
    let index = DAY_ORB_BASE_INDEX + VanaWeekday::from_vana_day(total_vana_days).element_index();
    match atlas.ensure(FRAMES_GROUP, index, &dat_root, images) {
        Some(handle) => {
            image_node.image = handle;
            node.display = Display::Flex;
        }
        None => {
            node.display = Display::None;
        }
    }
}

// Also keyed off Added<VanaClockPanel>: the panel is despawned with the
// BottomLeftStack's InGameEntity on zone change, and the respawned entity must
// pick up a hidden state whose resource change tick has already been consumed.
pub fn apply_vana_clock_visibility(
    visible: Res<VanaClockVisible>,
    added: Query<(), Added<VanaClockPanel>>,
    mut q: Query<&mut Node, With<VanaClockPanel>>,
) {
    if !visible.is_changed() && added.is_empty() {
        return;
    }
    let want = if visible.0 {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in q.iter_mut() {
        if node.display != want {
            node.display = want;
        }
    }
}

/// Log mode the reference prints the Current Time and `/clock` records in.
pub const CURRENT_TIME_LOG_MODE: u8 = 140;
pub const VANA_TIME_LINE_PREFIX: &str = "Vana'diel: ";
pub const EARTH_TIME_LINE_PREFIX: &str = "Earth: ";
/// The moon line starts under the date text, not under the "Vana'diel:" label.
const MOON_LINE_INDENT: &str = "              ";
const EARTH_TIME_FORMAT: &str = "%Y, %b. %-d %-H:%M:%S";

/// The two records the reference prints for Current Time and `/clock`: the
/// Vana'diel date line with its indented moon line, then the Earth time in
/// host local time. Vana'diel and the moon come from one `VanaClock` snapshot;
/// Earth time comes from the host wall clock, not the server-anchored clock.
pub fn current_time_records<Tz: chrono::TimeZone>(
    vana_clock: &VanaClock,
    host: &HostClock,
    tz: &Tz,
) -> [String; 2]
where
    Tz::Offset: std::fmt::Display,
{
    let vana_secs = vana_clock.earth_unix_secs_now();
    let host_secs = host.earth_unix_secs();
    let date = VanaDate::from_earth_unix(vana_secs);
    let (phase, percent) = moon_phase_label(vana_secs);
    let earth = match tz.timestamp_opt(host_secs as i64, 0).single() {
        Some(dt) => dt.format(EARTH_TIME_FORMAT).to_string(),
        None => format!("unix {host_secs}"),
    };
    [
        format!(
            "{VANA_TIME_LINE_PREFIX}{}/{}/{}, {}, {}\n{MOON_LINE_INDENT}{} ({}%)",
            date.year,
            date.month,
            date.day,
            date.weekday.name(),
            format_vana_time(vana_secs),
            phase,
            percent,
        ),
        format!("{EARTH_TIME_LINE_PREFIX}{earth}"),
    ]
}

/// [`current_time_records`] in the host's local time zone.
pub fn current_time_chat_lines(vana_clock: &VanaClock, host: &HostClock) -> [String; 2] {
    current_time_records(vana_clock, host, &chrono::Local)
}

/// The grid cell text. `None` while no zone is selected, such as between zones. A position with
/// no cell in a selected zone reads `(?-?)`, as the reference does.
#[cfg(not(target_arch = "wasm32"))]
fn player_grid_cell(map_cell: Option<&crate::minimap::retail::CurrentMapCell>) -> Option<String> {
    if map_cell.is_some_and(|cell| cell.zone.is_none()) {
        return None;
    }
    Some(
        map_cell
            .and_then(crate::minimap::retail::CurrentMapCell::label)
            .unwrap_or_else(|| GRID_CELL_UNKNOWN.to_string()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use kuluu_render_core::vana_time::{
        ClockHoldOrigin, VANA_BASE_YEAR, VANA_DAYS_PER_MONTH, VANA_DAYS_PER_YEAR,
    };

    #[test]
    fn real_dat_day_orb_reinitializes_after_same_day_hud_recreation() {
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_render_core::snapshot::ToastEvent;
        use kuluu_render_ui::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        fn spawn_clock(mut commands: Commands) {
            commands
                .spawn_empty()
                .with_children(spawn_vana_clock_as_child);
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<UiElementAtlas>()
            .insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))))
            .insert_resource(kuluu_render_core::vana_time::VanaClock::anchored_at_hour(
                12.0,
            ))
            .add_message::<ToastEvent>()
            .add_systems(Update, update_vana_clock);
        app.world_mut().run_system_once(spawn_clock).unwrap();
        app.update();
        let world = app.world_mut();
        let (orb, node, image) = world
            .query_filtered::<(Entity, &Node, &ImageNode), With<VanaClockOrb>>()
            .single(world)
            .unwrap();
        assert_eq!(node.display, Display::Flex);
        let first_orb = orb;
        let first_image = image.image.clone();
        assert_ne!(first_image, Handle::default());
        assert!(world.resource::<Messages<ToastEvent>>().is_empty());
        let panel = world
            .query_filtered::<Entity, With<VanaClockPanel>>()
            .single(world)
            .unwrap();
        world.despawn(panel);
        app.update();
        app.world_mut().run_system_once(spawn_clock).unwrap();
        app.update();
        let world = app.world_mut();
        let (orb, node, image) = world
            .query_filtered::<(Entity, &Node, &ImageNode), With<VanaClockOrb>>()
            .single(world)
            .unwrap();
        assert_ne!(orb, first_orb);
        assert_eq!(node.display, Display::Flex);
        assert_eq!(image.image, first_image);
        assert!(world.resource::<Messages<ToastEvent>>().is_empty());
        world
            .resource_mut::<kuluu_render_core::vana_time::VanaClock>()
            .freeze_at_day_hour_minute(
                1,
                12,
                0,
                kuluu_render_core::vana_time::ClockHoldOrigin::DebugRow,
            );
        app.update();
        assert_eq!(app.world().resource::<Messages<ToastEvent>>().len(), 1);
        app.update();
        assert_eq!(app.world().resource::<Messages<ToastEvent>>().len(), 1);
    }

    #[test]
    fn day_rollover_toast_is_devhud_only() {
        let toast = vana_day_rollover_toast(2);
        assert_eq!(toast.line.text, "📅 Vana day 2 — Watersday");
        assert!(!kuluu_render_core::snapshot::chat_line_visible(
            toast.line.channel,
            false
        ));
        assert!(kuluu_render_core::snapshot::chat_line_visible(
            toast.line.channel,
            true
        ));
    }

    #[test]
    fn day_orb_index_maps_weekday_to_element_sprite() {
        // Firesday->Fire(106), Earthsday->Earth(109), Watersday->Water(111),
        // Windsday->Wind(108), Iceday->Ice(107), Lightningday->Lightning(110),
        // Lightsday->Light(112), Darksday->Dark(113). (Compass.kt drawClock dayOfWeekIndex)
        let expected = [106, 109, 111, 108, 107, 110, 112, 113];
        for (day, want) in expected.iter().enumerate() {
            let weekday = VanaWeekday::from_vana_day(day as u64);
            assert_eq!(DAY_ORB_BASE_INDEX + weekday.element_index(), *want);
        }
    }

    #[test]
    fn player_grid_cell_without_grid_matches_wasm_placeholder() {
        // The wasm build of update_vana_clock substitutes GRID_CELL_UNKNOWN
        // directly (crate::minimap is compiled out there, kuluu-ehye); this pins
        // the native no-grid fallback to the same string so the two targets
        // render identically before a map grid loads.
        assert_eq!(player_grid_cell(None).as_deref(), Some(GRID_CELL_UNKNOWN));
    }

    #[test]
    fn no_grid_cell_is_printed_while_no_zone_is_selected() {
        use crate::minimap::retail::CurrentMapCell;
        assert_eq!(player_grid_cell(Some(&CurrentMapCell::default())), None);
        let no_cell_here = CurrentMapCell {
            zone: Some(100),
            ..Default::default()
        };
        assert_eq!(
            player_grid_cell(Some(&no_cell_here)).as_deref(),
            Some(GRID_CELL_UNKNOWN)
        );
    }

    /// The recorded reference answer is Vana'diel 1517/4/10 Windsday 5:42,
    /// Waxing Gibbous 83%, Earth 2026 Nov 20 15:52:06 local
    /// (docs/slash-command-november-retrial-observations.json). The host clock
    /// is injected and the zone is UTC, so the Earth line is deterministic.
    #[test]
    fn current_time_records_match_the_reference_format() {
        let days = (1517 - VANA_BASE_YEAR) * VANA_DAYS_PER_YEAR + 3 * VANA_DAYS_PER_MONTH + 9;
        // Vana'diel seconds fall between Earth seconds; take the first Earth
        // second that still prints 5:42.
        let vana_at = EARTH_EPOCH_UNIX
            + days * EARTH_SECS_PER_VANA_DAY
            + (5u64 * 3600 + 42 * 60).div_ceil(25);
        let clock = VanaClock::frozen_at_unix(vana_at, ClockHoldOrigin::DebugRow);
        let host = HostClock::pinned(
            chrono::Utc
                .with_ymd_and_hms(2026, 11, 20, 15, 52, 6)
                .unwrap()
                .timestamp() as u64,
        );
        let [vana, earth] = current_time_records(&clock, &host, &chrono::Utc);
        assert_eq!(
            vana,
            "Vana'diel: 1517/4/10, Windsday, 5:42\n              Waxing Gibbous (83%)"
        );
        assert_eq!(earth, "Earth: 2026, Nov. 20 15:52:06");
        assert!(vana.starts_with(VANA_TIME_LINE_PREFIX), "{vana:?}");
        assert!(earth.starts_with(EARTH_TIME_LINE_PREFIX), "{earth:?}");
    }

    /// The Earth line follows the host wall clock even when the server clock is
    /// shifted: a 52-minute Vana'diel offset leaves the Earth time unchanged.
    #[test]
    fn earth_time_ignores_a_server_clock_offset() {
        let host_secs = chrono::Utc
            .with_ymd_and_hms(2026, 11, 11, 23, 1, 48)
            .unwrap()
            .timestamp() as u64;
        let unshifted = VanaClock::frozen_at_unix(host_secs, ClockHoldOrigin::DebugRow);
        let shifted =
            VanaClock::frozen_at_unix(host_secs + 52 * 60 + 46, ClockHoldOrigin::DebugRow);
        let host = HostClock::pinned(host_secs);
        let [base_vana, base_earth] = current_time_records(&unshifted, &host, &chrono::Utc);
        let [shifted_vana, shifted_earth] = current_time_records(&shifted, &host, &chrono::Utc);
        assert_eq!(base_earth, "Earth: 2026, Nov. 11 23:01:48");
        assert_eq!(shifted_earth, base_earth);
        assert_ne!(shifted_vana, base_vana, "game time follows the server");
    }

    #[test]
    fn moon_line_names_last_quarter_as_the_reference_does() {
        // Reference /clock at 1516/8/28, Lightningday, 1:01 printed
        // "Last Quarter Moon (45%)" (docs/command-sweep-20261111.json).
        let days = (1516 - VANA_BASE_YEAR) * VANA_DAYS_PER_YEAR + 7 * VANA_DAYS_PER_MONTH + 27;
        let at = EARTH_EPOCH_UNIX + days * EARTH_SECS_PER_VANA_DAY + 61 * 60 / 25;
        let (phase, percent) = moon_phase_label(at);
        assert_eq!(phase, "Last Quarter Moon");
        assert!((44..=46).contains(&percent), "{percent}");
    }

    /// Every cycle day's name in the reference `/clock` line
    /// (docs/moon-phase-names-reference-implement-3417-w20-20261223.json).
    #[test]
    fn moon_names_change_on_the_reference_cycle_days() {
        use kuluu_render_core::vana_time::{MOON_CYCLE_VANA_DAYS, MOON_PHASE_OFFSET};
        let named_days = [
            ("Full Moon", 0..=2),
            ("Waning Gibbous", 3..=16),
            ("Last Quarter Moon", 17..=23),
            ("Waning Crescent", 24..=37),
            ("New Moon", 38..=44),
            ("Waxing Crescent", 45..=58),
            ("First Quarter Moon", 59..=65),
            ("Waxing Gibbous", 66..=79),
            ("Full Moon", 80..=83),
        ];
        for (name, days) in named_days {
            for cycle_day in days {
                let day = cycle_day + MOON_CYCLE_VANA_DAYS - MOON_PHASE_OFFSET;
                let at = EARTH_EPOCH_UNIX + day * EARTH_SECS_PER_VANA_DAY;
                assert_eq!(moon_phase_label(at).0, name, "cycle day {cycle_day}");
            }
        }
    }

    #[test]
    fn earth_line_formats_a_civil_datetime_in_the_injected_zone() {
        // The Vana'diel epoch is 2001-12-31 15:00:00 UTC (2002-01-01 00:00 JST,
        // vendor/server/src/common/earth_time.h vanadiel_epoch).
        let clock = VanaClock::frozen_at_unix(EARTH_EPOCH_UNIX, ClockHoldOrigin::DebugRow);
        let host = HostClock::pinned(EARTH_EPOCH_UNIX);
        let [_, earth] = current_time_records(&clock, &host, &chrono::Utc);
        assert_eq!(earth, "Earth: 2001, Dec. 31 15:00:00");
    }

    #[test]
    fn current_time_chat_lines_sample_the_local_zone() {
        let clock = kuluu_render_core::vana_time::VanaClock::anchored_at_hour(12.0);
        let [vana, earth] = current_time_chat_lines(&clock, &HostClock::default());
        assert!(vana.starts_with(VANA_TIME_LINE_PREFIX), "{vana:?}");
        assert!(earth.starts_with(EARTH_TIME_LINE_PREFIX), "{earth:?}");
    }

    #[test]
    fn visibility_apply_flips_display_and_covers_respawn() {
        let mut app = App::new();
        app.init_resource::<VanaClockVisible>();
        app.add_systems(Update, apply_vana_clock_visibility);
        let panel = app
            .world_mut()
            .spawn((VanaClockPanel, Node::default()))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<Node>(panel).unwrap().display,
            Display::Flex
        );

        app.world_mut().resource_mut::<VanaClockVisible>().0 = false;
        app.update();
        assert_eq!(
            app.world().get::<Node>(panel).unwrap().display,
            Display::None
        );

        // A zone-change respawn arrives after the resource change tick was
        // consumed; the Added<VanaClockPanel> key must still hide it.
        let respawned = app
            .world_mut()
            .spawn((VanaClockPanel, Node::default()))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<Node>(respawned).unwrap().display,
            Display::None
        );

        app.world_mut().resource_mut::<VanaClockVisible>().0 = true;
        app.update();
        assert_eq!(
            app.world().get::<Node>(panel).unwrap().display,
            Display::Flex
        );
        assert_eq!(
            app.world().get::<Node>(respawned).unwrap().display,
            Display::Flex
        );
    }
}

#[cfg(test)]
mod label_tests {
    use super::clock_label;

    #[test]
    fn the_tracked_name_follows_the_grid_cell() {
        assert_eq!(
            clock_label("19:30", Some("(G-5)"), Some("Forest Hare")),
            "19:30 (G-5)  Forest Hare"
        );
        assert_eq!(clock_label("19:30", Some("(G-5)"), None), "19:30 (G-5)");
        assert_eq!(clock_label("19:30", Some("(G-5)"), Some("")), "19:30 (G-5)");
        assert_eq!(clock_label("19:30", None, None), "19:30");
        assert_eq!(clock_label("19:30", None, Some("Hare")), "19:30  Hare");
    }
}
