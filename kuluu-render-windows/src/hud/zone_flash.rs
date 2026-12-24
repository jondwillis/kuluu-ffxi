use crate::hud::style::pt;
use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;
use bevy::ui::{BackgroundGradient, Gradient};
use kuluu_snapshot::MyRoom;

use super::chrome::{apply_panel_chrome, ChromeLayer, PanelChrome, PANEL_EDGE};
use super::typography::CatalogueItalic;
use crate::hud::style::{self, space, text_size, theme};
use kuluu_render_core::snapshot::SceneState;

#[derive(Resource)]
pub struct ZoneNameResolver(pub Box<dyn Fn(u16) -> Option<&'static str> + Send + Sync>);

impl ZoneNameResolver {
    pub fn new<F>(f: F) -> Self
    where
        F: Fn(u16) -> Option<&'static str> + Send + Sync + 'static,
    {
        Self(Box::new(f))
    }

    /// Names read from the install's area-name table (ROM/97/53.DAT), the
    /// source the Area line uses, so a name keeps its apostrophe ("Southern
    /// San d'Oria"). A zone the table does not name ("none") or an install
    /// without the table falls back to `fallback`.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn from_dat(
        root: Option<&ffxi_dat::DatRoot>,
        fallback: fn(u16) -> Option<&'static str>,
    ) -> Self {
        let names = root
            .and_then(ffxi_dat::zone_short_names::read_zone_names)
            .unwrap_or_default();
        let areas = root
            .map(ffxi_dat::zone_short_names::read_area_names)
            .unwrap_or_default();
        Self::from_names(fill_unnamed(names, areas), fallback)
    }

    /// The resolver over an already-read name table.
    pub fn from_names(names: Vec<String>, fallback: fn(u16) -> Option<&'static str>) -> Self {
        // One leak per zone for the process lifetime: the resolver hands out
        // `&'static str` and the table is read once at startup.
        let names: Vec<Option<&'static str>> = names
            .into_iter()
            .map(|n| {
                let n = n.trim();
                (!n.is_empty() && n != "none" && n != "unknown")
                    .then(|| &*Box::leak(n.to_string().into_boxed_str()))
            })
            .collect();
        Self::new(move |zone| {
            names
                .get(usize::from(zone))
                .copied()
                .flatten()
                .or_else(|| fallback(zone))
        })
    }
}

/// `names` with each unnamed entry taken from `areas`, the table that also
/// names zones above 255 ("Escha - Zi'Tah").
fn fill_unnamed(mut names: Vec<String>, areas: Vec<String>) -> Vec<String> {
    if areas.len() > names.len() {
        names.resize(areas.len(), String::new());
    }
    for (name, area) in names.iter_mut().zip(areas) {
        if matches!(name.trim(), "" | "none" | "unknown") {
            *name = area;
        }
    }
    names
}

#[cfg(test)]
mod resolver_tests {
    use super::*;

    #[test]
    fn dat_names_keep_the_apostrophe_and_unnamed_zones_fall_back() {
        let resolver = ZoneNameResolver::from_names(
            vec![
                "unknown".into(),
                "Southern San d'Oria".into(),
                "none".into(),
            ],
            |zone| (zone == 2).then_some("Fallback_Zone"),
        );
        assert_eq!((resolver.0)(1), Some("Southern San d'Oria"));
        assert_eq!((resolver.0)(2), Some("Fallback_Zone"));
        assert_eq!((resolver.0)(0), None);
        assert_eq!((resolver.0)(900), None);
    }
}

/// Shows a centred zone name banner at zone entry. The reference has no such
/// banner, so only enhanced profiles select it.
pub struct ZoneFlashPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl ZoneFlashPlugin {
    /// `schedule` spawns the banner; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for ZoneFlashPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ZoneFlashState>()
            .add_systems(self.spawn_schedule, spawn_zone_flash)
            .add_systems(
                Update,
                (
                    update_zone_flash,
                    fade_zone_flash_chrome.after(apply_panel_chrome),
                )
                    .chain(),
            );
    }
}

#[derive(Resource, Default, Debug)]
pub struct ZoneFlashState {
    pub last_zone_id: Option<u16>,
    pub last_myroom: Option<MyRoom>,
    pub since_change: Option<f32>,
}

const HOLD_SECS: f32 = 1.5;
const FADE_SECS: f32 = 1.0;
const TOTAL_SECS: f32 = HOLD_SECS + FADE_SECS;

// research/xim resource/table/ZoneTables.kt first: inside the Mog House the
// reference banner (unverified lead) shows the floor name instead of the zone-name table entry.
const MOG_HOUSE_1F_NAME: &str = "Mog House 1F";
const MOG_HOUSE_2F_NAME: &str = "Mog House 2F";

pub fn mog_house_display_name(myroom: MyRoom) -> &'static str {
    if myroom.sub_map == ffxi_proto::decode::ServerLoginMyroom::SUB_MAP_2F {
        MOG_HOUSE_2F_NAME
    } else {
        MOG_HOUSE_1F_NAME
    }
}

#[derive(Component)]
pub struct ZoneFlashBanner;

#[derive(Component)]
pub struct ZoneFlashLabel;

/// Opacity of the banner for this frame, from 0 to 1.
#[derive(Component)]
pub struct ZoneFlashAlpha(pub f32);

/// The unfaded paint of one shared chrome node under the banner.
#[derive(Component, Clone)]
struct ChromePaint {
    gradient: Option<BackgroundGradient>,
    image: Option<Color>,
    fill: Option<Color>,
    edge: Option<BorderColor>,
}

pub fn spawn_zone_flash(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ZoneFlashBanner,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(20.0),
                left: Val::Percent(50.0),
                margin: UiRect {
                    left: pt(-150.0),
                    ..default()
                },
                width: pt(300.0),
                padding: UiRect::axes(space::MARGIN.val(), space::GUTTER.times(4.0).val()),
                border: UiRect::all(pt(1.0)),
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            PanelChrome::PLAIN,
            BackgroundColor(Color::NONE),
            BorderColor::all(PANEL_EDGE),
            ZoneFlashAlpha(1.0),
        ))
        .with_children(|p| {
            p.spawn((
                ZoneFlashLabel,
                CatalogueItalic,
                Text::new(""),
                style::text_font(text_size::BODY),
                TextColor(theme::TITLE),
            ));
        });
}

pub fn update_zone_flash(
    state: Res<SceneState>,
    time: Res<Time>,
    resolver: Option<Res<ZoneNameResolver>>,
    mut flash: ResMut<ZoneFlashState>,
    mut banner_q: Query<(&mut Node, &mut ZoneFlashAlpha), With<ZoneFlashBanner>>,
    mut label_q: Query<(&mut Text, &mut TextColor), With<ZoneFlashLabel>>,
) {
    let current_zone = state.snapshot.zone_id;
    let current_myroom = state.snapshot.myroom;

    if current_zone.is_some()
        && (current_zone != flash.last_zone_id || current_myroom != flash.last_myroom)
    {
        flash.last_zone_id = current_zone;
        flash.last_myroom = current_myroom;
        flash.since_change = Some(0.0);
    } else if let Some(t) = flash.since_change.as_mut() {
        *t += time.delta_secs();
    }

    let Ok((mut node, mut banner_alpha)) = banner_q.single_mut() else {
        return;
    };
    let Ok((mut text, mut tc)) = label_q.single_mut() else {
        return;
    };

    let Some(t) = flash.since_change else {
        if node.display != Display::None {
            node.display = Display::None;
        }
        return;
    };

    if t >= TOTAL_SECS {
        if node.display != Display::None {
            node.display = Display::None;
        }
        flash.since_change = None;
        return;
    }

    if node.display != Display::Flex {
        node.display = Display::Flex;
    }

    let zone_id = current_zone.unwrap_or(0);
    let name = match current_myroom {
        Some(myroom) => mog_house_display_name(myroom).to_string(),
        None => resolver
            .as_ref()
            .and_then(|r| (r.0)(zone_id))
            .map(|s| s.replace('_', " "))
            .unwrap_or_else(|| format!("Zone #{zone_id}")),
    };
    if **text != name {
        **text = name;
    }

    let alpha = if t < HOLD_SECS {
        1.0
    } else {
        let fade_t = (t - HOLD_SECS) / FADE_SECS;
        1.0 - fade_t.clamp(0.0, 1.0)
    };
    banner_alpha.0 = alpha;
    tc.0 = faded(theme::TITLE, alpha);
}

type PaintNode = (
    Option<&'static ChromePaint>,
    Option<&'static mut BackgroundGradient>,
    Option<&'static mut ImageNode>,
    Option<&'static mut BackgroundColor>,
    Option<&'static mut BorderColor>,
);

/// Fades the shared chrome with the label. The chrome owner paints its layers
/// once, so the first paint seen on each node is the value at full opacity.
fn fade_zone_flash_chrome(
    mut commands: Commands,
    banner_q: Query<(&ZoneFlashAlpha, &Children), With<ZoneFlashBanner>>,
    layers: Query<(), With<ChromeLayer>>,
    children: Query<&Children>,
    mut paints: Query<PaintNode>,
) {
    let Ok((&ZoneFlashAlpha(alpha), roots)) = banner_q.single() else {
        return;
    };
    let nodes: Vec<Entity> = roots
        .iter()
        .filter(|root| layers.contains(*root))
        .flat_map(|root| std::iter::once(root).chain(children.iter_descendants(root)))
        .collect();
    for entity in nodes {
        let Ok((paint, gradient, image, fill, edge)) = paints.get_mut(entity) else {
            continue;
        };
        let paint = paint.cloned().unwrap_or_else(|| {
            let paint = ChromePaint {
                gradient: gradient.as_deref().cloned(),
                image: image.as_ref().map(|image| image.color),
                fill: fill.as_ref().map(|fill| fill.0),
                edge: edge.as_deref().copied(),
            };
            commands.entity(entity).insert(paint.clone());
            paint
        });
        if let (Some(mut gradient), Some(base)) = (gradient, paint.gradient) {
            let want = faded_gradient(base, alpha);
            if *gradient != want {
                *gradient = want;
            }
        }
        if let (Some(mut image), Some(base)) = (image, paint.image) {
            let want = faded(base, alpha);
            if image.color != want {
                image.color = want;
            }
        }
        if let (Some(mut fill), Some(base)) = (fill, paint.fill) {
            fill.0 = faded(base, alpha);
        }
        if let (Some(mut edge), Some(base)) = (edge, paint.edge) {
            *edge = BorderColor {
                top: faded(base.top, alpha),
                right: faded(base.right, alpha),
                bottom: faded(base.bottom, alpha),
                left: faded(base.left, alpha),
            };
        }
    }
}

fn faded(c: Color, alpha: f32) -> Color {
    c.with_alpha(c.alpha() * alpha)
}

fn faded_gradient(mut gradient: BackgroundGradient, alpha: f32) -> BackgroundGradient {
    for part in &mut gradient.0 {
        // The shared chrome draws linear gradients only.
        if let Gradient::Linear(linear) = part {
            for stop in &mut linear.stops {
                stop.color = faded(stop.color, alpha);
            }
        }
    }
    gradient
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compute_alpha(t: f32) -> f32 {
        if t < HOLD_SECS {
            1.0
        } else if t >= TOTAL_SECS {
            0.0
        } else {
            let fade_t = (t - HOLD_SECS) / FADE_SECS;
            1.0 - fade_t.clamp(0.0, 1.0)
        }
    }

    #[test]
    fn alpha_full_during_hold() {
        assert_eq!(compute_alpha(0.0), 1.0);
        assert_eq!(compute_alpha(HOLD_SECS - 0.001), 1.0);
    }

    #[test]
    fn alpha_starts_fading_after_hold() {
        let mid = HOLD_SECS + FADE_SECS / 2.0;
        let a = compute_alpha(mid);
        assert!(a > 0.4 && a < 0.6, "expected ~0.5, got {a}");
    }

    #[test]
    fn alpha_zero_after_total() {
        assert_eq!(compute_alpha(TOTAL_SECS), 0.0);
        assert_eq!(compute_alpha(TOTAL_SECS + 1.0), 0.0);
    }

    #[test]
    fn only_an_app_with_the_plugin_spawns_the_banner() {
        #[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
        struct Spawn;
        let banners = |app: &mut App| {
            app.world_mut().run_schedule(Spawn);
            let world = app.world_mut();
            world
                .query_filtered::<(), With<ZoneFlashBanner>>()
                .iter(world)
                .count()
        };
        let mut baseline = App::new();
        baseline.init_schedule(Spawn);
        assert_eq!(banners(&mut baseline), 0);
        let mut enhanced = App::new();
        enhanced.init_schedule(Spawn);
        enhanced.add_plugins(ZoneFlashPlugin::new(Spawn));
        assert_eq!(banners(&mut enhanced), 1);
    }

    #[test]
    fn the_box_takes_the_shared_chrome() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.run_system_once(spawn_zone_flash).unwrap();
        assert_eq!(
            world
                .query_filtered::<(), (With<ZoneFlashBanner>, With<PanelChrome>)>()
                .iter(&world)
                .count(),
            1
        );
        assert!(world
            .query::<&BorderColor>()
            .iter(&world)
            .all(|edge| *edge != BorderColor::all(theme::FRAME_EDGE)));
        assert!(world
            .query::<&BackgroundColor>()
            .iter(&world)
            .all(|fill| fill.0 != theme::FRAME_BG));
    }

    #[test]
    fn the_shared_chrome_fades_with_the_banner_and_back() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::ui::{ColorStop, LinearGradient};
        let base: BackgroundGradient = LinearGradient::to_bottom(vec![ColorStop::percent(
            Color::srgba(1.0, 1.0, 1.0, 0.8),
            0.0,
        )])
        .into();
        let mut world = World::new();
        world.run_system_once(spawn_zone_flash).unwrap();
        let banner = world
            .query_filtered::<Entity, With<ZoneFlashBanner>>()
            .single(&world)
            .unwrap();
        let layer = world
            .spawn((ChromeLayer, base.clone(), ChildOf(banner)))
            .id();
        for alpha in [0.5, 1.0] {
            world.get_mut::<ZoneFlashAlpha>(banner).unwrap().0 = alpha;
            world.run_system_once(fade_zone_flash_chrome).unwrap();
            assert_eq!(
                *world.get::<BackgroundGradient>(layer).unwrap(),
                faded_gradient(base.clone(), alpha)
            );
        }
    }

    #[test]
    fn mog_house_name_selects_floor_by_sub_map() {
        assert_eq!(
            mog_house_display_name(MyRoom {
                model: 256,
                sub_map: 0
            }),
            "Mog House 1F"
        );
        assert_eq!(
            mog_house_display_name(MyRoom {
                model: 615,
                sub_map: ffxi_proto::decode::ServerLoginMyroom::SUB_MAP_2F
            }),
            "Mog House 2F"
        );
    }
}
