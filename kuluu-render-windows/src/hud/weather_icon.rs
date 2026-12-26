//! Weather indicator drawn from Kuluu-owned shapes inside the compass panel.
//!
//! The reference shows icons only, at the upper left of the compass: a single
//! weather draws one icon and its double draws two. Fine weather and fog draw
//! none. There is no text label in the baseline profile; a text presenter
//! would have to replace [`update_weather_icon`] as an explicit enhancement.

use crate::hud::style::pt;
use bevy::prelude::*;
use kuluu_snapshot::Weather;

use kuluu_render_core::snapshot::SceneState;

const ICON_SIZE_PX: f32 = 16.0;
const ICON_GAP_PX: f32 = 0.0;
/// Offset of the icon row from the compass panel's upper left corner.
const ICON_OFFSET_LEFT_PX: f32 = 4.0;
const ICON_OFFSET_TOP_PX: f32 = -11.0;
const MAX_ICONS: usize = 2;
/// Side of the drop's square as a fraction of the cell. Turned on its corner it
/// draws `side` wide and `side * (1 + sqrt 2) / 2` tall, the reference drop's
/// proportion within the 0.9 tolerance.
const DROP_SIDE: f32 = 0.8;
/// Rounded bands of the wind funnel, top to tail, as left, top, width and height
/// fractions of the cell. Each overlaps the next, so they read as one tornado.
const FUNNEL_BANDS: [[f32; 4]; 5] = [
    [0.03, 0.03, 0.94, 0.25],
    [0.16, 0.25, 0.75, 0.22],
    [0.28, 0.44, 0.63, 0.22],
    [0.31, 0.62, 0.50, 0.19],
    [0.06, 0.78, 0.63, 0.19],
];
/// Strokes of the branched bolt as start, end and thickness in fractions of the
/// cell: the diagonal trunk, a fork with its twig to the upper right, and a spur
/// below. The trunk's round ends reach the cell's edges, so the bolt draws the
/// cell's full width and height.
const BOLT_STROKES: [([f32; 2], [f32; 2], f32); 4] = [
    ([0.03, 0.03], [0.97, 0.97], 0.22),
    ([0.56, 0.56], [0.92, 0.08], 0.14),
    ([0.68, 0.40], [0.60, 0.06], 0.12),
    ([0.42, 0.42], [0.36, 0.94], 0.12),
];

const fn rgb(red: f32, green: f32, blue: f32) -> Color {
    Color::Srgba(Srgba {
        red,
        green,
        blue,
        alpha: 1.0,
    })
}

/// The element a weather belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherElement {
    Fire,
    Ice,
    Wind,
    Earth,
    Lightning,
    Water,
    Light,
    Dark,
}

/// The drawn shape of an element icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherGlyph {
    Orb,
    Drop,
    Bolt,
    Gem,
    Funnel,
}

impl WeatherElement {
    pub fn glyph(self) -> WeatherGlyph {
        match self {
            Self::Water => WeatherGlyph::Drop,
            Self::Lightning => WeatherGlyph::Bolt,
            Self::Wind => WeatherGlyph::Funnel,
            Self::Earth => WeatherGlyph::Gem,
            _ => WeatherGlyph::Orb,
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::Fire => rgb(0.96, 0.50, 0.14),
            Self::Ice => rgb(0.55, 0.58, 0.95),
            Self::Wind => rgb(0.20, 0.80, 0.68),
            Self::Earth => rgb(0.92, 0.76, 0.18),
            Self::Lightning => rgb(0.66, 0.30, 0.86),
            Self::Water => rgb(0.18, 0.70, 0.74),
            Self::Light => rgb(0.92, 0.92, 0.94),
            Self::Dark => rgb(0.58, 0.28, 0.68),
        }
    }
}

/// Marks the row that holds the icons.
#[derive(Component)]
pub struct WeatherIconPanel;

/// One drawn part of an icon slot; the update shows the parts of one glyph.
#[derive(Component)]
pub struct WeatherIconPart {
    slot: usize,
    glyph: WeatherGlyph,
}

/// The element and icon count for a weather, or `None` when none is drawn.
pub fn weather_icons(w: Weather) -> Option<(WeatherElement, usize)> {
    use WeatherElement::*;
    match w {
        Weather::None | Weather::Sunshine | Weather::Clouds | Weather::Fog => None,
        Weather::HotSpell => Some((Fire, 1)),
        Weather::HeatWave => Some((Fire, 2)),
        Weather::Snow => Some((Ice, 1)),
        Weather::Blizzards => Some((Ice, 2)),
        Weather::Wind => Some((Wind, 1)),
        Weather::Gales => Some((Wind, 2)),
        Weather::DustStorm => Some((Earth, 1)),
        Weather::SandStorm => Some((Earth, 2)),
        Weather::Thunder => Some((Lightning, 1)),
        Weather::Thunderstorms => Some((Lightning, 2)),
        Weather::Rain => Some((Water, 1)),
        Weather::Squall => Some((Water, 2)),
        Weather::Auroras => Some((Light, 1)),
        Weather::StellarGlare => Some((Light, 2)),
        Weather::Gloom => Some((Dark, 1)),
        Weather::Darkness => Some((Dark, 2)),
    }
}

fn part(slot: usize, glyph: WeatherGlyph, node: Node, rotate_deg: f32) -> impl Bundle {
    (
        WeatherIconPart { slot, glyph },
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            ..node
        },
        BackgroundColor(Color::WHITE),
        UiTransform::from_rotation(Rot2::degrees(rotate_deg)),
        bevy::picking::Pickable::IGNORE,
    )
}

fn frac(left: f32, top: f32, width: f32, height: f32) -> Node {
    Node {
        left: Val::Percent(left * 100.0),
        top: Val::Percent(top * 100.0),
        width: Val::Percent(width * 100.0),
        height: Val::Percent(height * 100.0),
        ..default()
    }
}

/// Spawns the icon row at the upper left of the compass panel.
pub fn spawn_weather_icon_as_child(p: &mut ChildSpawnerCommands) {
    p.spawn((
        WeatherIconPanel,
        Node {
            position_type: PositionType::Absolute,
            left: pt(ICON_OFFSET_LEFT_PX),
            top: pt(ICON_OFFSET_TOP_PX),
            flex_direction: FlexDirection::Row,
            column_gap: pt(ICON_GAP_PX),
            display: Display::None,
            ..default()
        },
        bevy::picking::Pickable::IGNORE,
    ))
    .with_children(|row| {
        for slot in 0..MAX_ICONS {
            row.spawn((
                Node {
                    width: pt(ICON_SIZE_PX),
                    height: pt(ICON_SIZE_PX),
                    ..default()
                },
                bevy::picking::Pickable::IGNORE,
            ))
            .with_children(|cell| {
                for (glyph, node, rotate) in glyph_parts() {
                    cell.spawn(part(slot, glyph, node, rotate));
                }
            });
        }
    });
}

/// A rounded square with one sharp corner, which the glyph's 45 degree turn
/// points up. Placed so that the point and the round end are centred in the cell.
fn drop_node() -> Node {
    let above_center = DROP_SIDE * std::f32::consts::FRAC_1_SQRT_2;
    let below_center = DROP_SIDE / 2.0;
    let center = (1.0 - above_center - below_center) / 2.0 + above_center;
    Node {
        border_radius: BorderRadius {
            top_left: pt(0.0).into(),
            top_right: Val::Percent(50.0).into(),
            bottom_right: Val::Percent(50.0).into(),
            bottom_left: Val::Percent(50.0).into(),
        },
        ..frac(
            (1.0 - DROP_SIDE) / 2.0,
            center - DROP_SIDE / 2.0,
            DROP_SIDE,
            DROP_SIDE,
        )
    }
}

/// A rounded bar from one point of the cell to another: its node, and the turn
/// in degrees, clockwise, that lays it along that line.
fn stroke(from: [f32; 2], to: [f32; 2], thickness: f32) -> (Node, f32) {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let length = dx.hypot(dy);
    let node = Node {
        border_radius: BorderRadius::MAX,
        ..frac(
            (from[0] + to[0] - length) / 2.0,
            (from[1] + to[1] - thickness) / 2.0,
            length,
            thickness,
        )
    };
    (node, dy.atan2(dx).to_degrees())
}

/// The parts of every glyph, each placed in fractions of its square cell.
fn glyph_parts() -> Vec<(WeatherGlyph, Node, f32)> {
    let mut parts = vec![
        (
            WeatherGlyph::Orb,
            Node {
                border_radius: BorderRadius::MAX,
                // The reference snow orb fills its cell.
                ..frac(0.0, 0.0, 1.0, 1.0)
            },
            0.0,
        ),
        (WeatherGlyph::Drop, drop_node(), 45.0),
        // A square turned on its corner.
        (WeatherGlyph::Gem, frac(0.22, 0.22, 0.56, 0.56), 45.0),
    ];
    parts.extend(FUNNEL_BANDS.map(|[left, top, width, height]| {
        let band = Node {
            border_radius: BorderRadius::MAX,
            ..frac(left, top, width, height)
        };
        (WeatherGlyph::Funnel, band, 0.0)
    }));
    parts.extend(BOLT_STROKES.map(|(from, to, thickness)| {
        let (node, turn) = stroke(from, to, thickness);
        (WeatherGlyph::Bolt, node, turn)
    }));
    parts
}

/// Spawns one element's icon, filling the square cell it is spawned into.
pub(crate) fn spawn_element_icon(cell: &mut ChildSpawnerCommands, element: WeatherElement) {
    for (glyph, node, rotate) in glyph_parts() {
        if glyph == element.glyph() {
            cell.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    ..node
                },
                BackgroundColor(element.color()),
                UiTransform::from_rotation(Rot2::degrees(rotate)),
                bevy::picking::Pickable::IGNORE,
            ));
        }
    }
}

pub fn update_weather_icon(
    state: Res<SceneState>,
    mut panel_q: Query<&mut Node, (With<WeatherIconPanel>, Without<WeatherIconPart>)>,
    mut parts: Query<(&WeatherIconPart, &mut Node, &mut BackgroundColor)>,
) {
    if !state.dirty {
        return;
    }
    let weather = state.snapshot.weather.unwrap_or(Weather::None);
    let Ok(mut panel) = panel_q.single_mut() else {
        return;
    };
    let icons = weather_icons(weather);
    let panel_display = if icons.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if panel.display != panel_display {
        panel.display = panel_display;
    }
    for (part, mut node, mut color) in &mut parts {
        let shown = icons
            .filter(|&(element, count)| part.slot < count && element.glyph() == part.glyph)
            .map(|(element, _)| element.color());
        let display = if shown.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if let Some(c) = shown {
            color.0 = c;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fine_weather_family_has_no_icon_and_hides_the_panel() {
        for w in [
            Weather::None,
            Weather::Sunshine,
            Weather::Clouds,
            Weather::Fog,
        ] {
            assert_eq!(weather_icons(w), None, "{w:?}");
        }
    }

    #[test]
    fn single_weathers_draw_one_icon_and_doubles_two() {
        let pairs = [
            (Weather::HotSpell, Weather::HeatWave, WeatherElement::Fire),
            (Weather::Snow, Weather::Blizzards, WeatherElement::Ice),
            (Weather::Wind, Weather::Gales, WeatherElement::Wind),
            (
                Weather::DustStorm,
                Weather::SandStorm,
                WeatherElement::Earth,
            ),
            (
                Weather::Thunder,
                Weather::Thunderstorms,
                WeatherElement::Lightning,
            ),
            (Weather::Rain, Weather::Squall, WeatherElement::Water),
            (
                Weather::Auroras,
                Weather::StellarGlare,
                WeatherElement::Light,
            ),
            (Weather::Gloom, Weather::Darkness, WeatherElement::Dark),
        ];
        for (single, double, element) in pairs {
            assert_eq!(weather_icons(single), Some((element, 1)), "{single:?}");
            assert_eq!(weather_icons(double), Some((element, 2)), "{double:?}");
        }
    }

    #[test]
    fn observed_glyph_classes() {
        assert_eq!(WeatherElement::Water.glyph(), WeatherGlyph::Drop);
        assert_eq!(WeatherElement::Ice.glyph(), WeatherGlyph::Orb);
        assert_eq!(WeatherElement::Lightning.glyph(), WeatherGlyph::Bolt);
        assert_eq!(WeatherElement::Earth.glyph(), WeatherGlyph::Gem);
        assert_eq!(WeatherElement::Wind.glyph(), WeatherGlyph::Funnel);
    }

    #[test]
    fn rain_drop_has_a_point_and_the_reference_proportion() {
        // Reference drop at 1280x720, in fractions of its 16 px cell.
        const REFERENCE_WIDTH: f32 = 12.5 / 16.0;
        const REFERENCE_HEIGHT: f32 = 16.0 / 16.0;

        let (_, node, rotate) = glyph_parts()
            .into_iter()
            .find(|(glyph, ..)| *glyph == WeatherGlyph::Drop)
            .unwrap();
        let (Val::Percent(top), Val::Percent(side)) = (node.top, node.width) else {
            panic!("the drop is placed in fractions of its cell");
        };
        assert_eq!(node.width, node.height);

        let sharp = BorderRadius {
            top_left: pt(0.0).into(),
            ..default()
        }
        .top_left;
        let radius = node.border_radius;
        assert_eq!(radius.top_left, sharp);
        assert_ne!(radius.top_right, sharp);
        assert_eq!(radius.top_right, radius.bottom_right);
        assert_eq!(radius.top_right, radius.bottom_left);
        assert_eq!(rotate, 45.0, "the sharp corner points up");

        let (top, side) = (top / 100.0, side / 100.0);
        let point = top + side / 2.0 - side * std::f32::consts::FRAC_1_SQRT_2;
        let bottom = top + side;
        assert!(point >= 0.0 && bottom <= 1.0, "{point} {bottom}");
        for (drawn, reference) in [(side, REFERENCE_WIDTH), (bottom - point, REFERENCE_HEIGHT)] {
            let ratio = drawn / reference;
            assert!((0.9..=1.1).contains(&ratio), "{drawn} against {reference}");
        }
    }

    fn percent(value: Val) -> f32 {
        let Val::Percent(percent) = value else {
            panic!("the part is placed in fractions of its cell");
        };
        percent / 100.0
    }

    /// Width and height of the box around a glyph's parts, in fractions of the
    /// cell. A part with fully rounded ends is a capsule along its width, and
    /// any other turned part is its turned rectangle.
    fn drawn_size(glyph: WeatherGlyph) -> (f32, f32) {
        let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
        for (_, node, turn) in glyph_parts().into_iter().filter(|part| part.0 == glyph) {
            let size = [percent(node.width), percent(node.height)];
            let center = [
                percent(node.left) + size[0] / 2.0,
                percent(node.top) + size[1] / 2.0,
            ];
            let (sin, cos) = turn.to_radians().sin_cos();
            let half = if node.border_radius == BorderRadius::MAX {
                let radius = size[1] / 2.0;
                let reach = size[0] / 2.0 - radius;
                [reach * cos.abs() + radius, reach * sin.abs() + radius]
            } else {
                [
                    (size[0] * cos.abs() + size[1] * sin.abs()) / 2.0,
                    (size[0] * sin.abs() + size[1] * cos.abs()) / 2.0,
                ]
            };
            for axis in 0..2 {
                min[axis] = min[axis].min(center[axis] - half[axis]);
                max[axis] = max[axis].max(center[axis] + half[axis]);
            }
        }
        (max[0] - min[0], max[1] - min[1])
    }

    #[test]
    fn orb_wind_funnel_and_thunder_bolt_have_the_reference_proportions() {
        // Reference icons at 1280x720, in fractions of their 16 px cell.
        for (glyph, reference) in [
            (WeatherGlyph::Orb, (16.0 / 16.0, 16.0 / 16.0)),
            (WeatherGlyph::Funnel, (15.0 / 16.0, 16.0 / 16.0)),
            (WeatherGlyph::Bolt, (16.0 / 16.0, 16.0 / 16.0)),
        ] {
            let drawn = drawn_size(glyph);
            for ratio in [drawn.0 / reference.0, drawn.1 / reference.1] {
                assert!((0.9..=1.1).contains(&ratio), "{glyph:?} {drawn:?}");
            }
        }
    }

    #[test]
    fn wind_funnel_narrows_downward_to_a_tail_on_the_left() {
        let [upper @ .., tail] = FUNNEL_BANDS;
        for pair in upper.windows(2) {
            assert!(
                pair[1][2] < pair[0][2] && pair[1][1] > pair[0][1],
                "{pair:?}"
            );
        }
        assert!(tail[0] < upper[upper.len() - 1][0]);
    }

    #[test]
    fn bolt_stroke_runs_between_its_ends() {
        let (node, turn) = stroke([0.0, 0.0], [0.6, 0.8], 0.2);
        assert!((percent(node.width) - 1.0).abs() < 1e-5);
        assert!((percent(node.left) + 0.2).abs() < 1e-5);
        assert!((percent(node.top) - 0.3).abs() < 1e-5);
        assert!((turn - 53.130_1).abs() < 1e-3);
    }

    fn app_with_icons() -> App {
        let mut app = App::new();
        app.insert_resource(SceneState::default());
        app.add_systems(Update, update_weather_icon);
        let world = app.world_mut();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut commands = Commands::new(&mut queue, world);
        commands.spawn_empty().with_children(|p| {
            spawn_weather_icon_as_child(p);
        });
        queue.apply(world);
        app
    }

    fn shown(app: &mut App) -> Vec<(usize, WeatherGlyph)> {
        let world = app.world_mut();
        let mut q = world.query::<(&WeatherIconPart, &Node)>();
        let mut got: Vec<_> = q
            .iter(world)
            .filter(|(_, n)| n.display != Display::None)
            .map(|(p, _)| (p.slot, p.glyph))
            .collect();
        got.sort_by_key(|g| g.0);
        got
    }

    fn set(app: &mut App, w: Option<Weather>) {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.weather = w;
        state.dirty = true;
        app.update();
    }

    #[test]
    fn rain_shows_one_drop_blizzards_two_orbs_and_fog_clears_them() {
        let mut app = app_with_icons();
        set(&mut app, Some(Weather::Rain));
        assert_eq!(shown(&mut app), vec![(0, WeatherGlyph::Drop)]);
        set(&mut app, Some(Weather::Blizzards));
        assert_eq!(
            shown(&mut app),
            vec![(0, WeatherGlyph::Orb), (1, WeatherGlyph::Orb)]
        );
        set(&mut app, Some(Weather::Fog));
        assert!(shown(&mut app).is_empty());
        set(&mut app, Some(Weather::Thunder));
        assert_eq!(shown(&mut app), vec![(0, WeatherGlyph::Bolt); 4]);
        set(&mut app, Some(Weather::Wind));
        assert_eq!(shown(&mut app), vec![(0, WeatherGlyph::Funnel); 5]);
        set(&mut app, None);
        assert!(shown(&mut app).is_empty());
    }
}
