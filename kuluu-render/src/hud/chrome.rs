//! Panel chrome owner (kuluu-next-q7y.6).
//!
//! The reference draws HUD panels without side borders: a fading light rule
//! along the top (broken behind a centered title), a light violet rule along
//! the bottom, and a translucent navy fill that darkens downward under 2 px
//! scanlines (docs/hud-reference-baseline.md). The box chrome (1 px frame on
//! every side, flat fill) stays available as the explicit "Panel chrome"
//! UI setting.
//!
//! Panels opt in with [`PanelChrome`]; [`apply_panel_chrome`] is the only
//! system that writes their fill, frame, and chrome layers. Systems that
//! recolor a frame for state (chat focus, engaged target) take their resting
//! edge from [`panel_edge`], so they never restore a box frame under the
//! reference chrome.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::hud::menu_help_bar::MenuHelpBar;
use crate::hud::party_frame::PartyFrameSettings;
use crate::hud::style::theme;

/// Measured reference fill: about half opaque under the top rule, near
/// opaque at the bottom. The color is the bright scanline row.
const FILL_TOP: Color = Color::srgba(45.0 / 255.0, 44.0 / 255.0, 83.0 / 255.0, 0.55);
const FILL_BOTTOM: Color = Color::srgba(45.0 / 255.0, 44.0 / 255.0, 83.0 / 255.0, 1.0);
/// The reference fill is near opaque from about 60% of the panel height down.
const FILL_OPAQUE_AT_PERCENT: f32 = 60.0;
/// Menu windows (`menu    newtex` under the frames#14 vertex gradient): a
/// dark navy that brightens and thins toward the bottom, fitted from the
/// Trade list over a bright and a dark backdrop (kuluu-next-naj).
const MENU_FILL_TOP: Color = Color::srgba(20.0 / 255.0, 20.0 / 255.0, 54.0 / 255.0, 0.8);
const MENU_FILL_BOTTOM: Color = Color::srgba(39.0 / 255.0, 39.0 / 255.0, 113.0 / 255.0, 0.68);
/// Dark scanline row overlay; over the bright row it gives the measured
/// (31, 22, 68) of the reference Solo frame.
const SCANLINE: [u8; 4] = [17, 0, 53, 128];
const TOP_RULE: Color = Color::srgb(196.0 / 255.0, 196.0 / 255.0, 200.0 / 255.0);
const BOTTOM_RULE: Color = Color::srgb(206.0 / 255.0, 206.0 / 255.0, 247.0 / 255.0);
/// Share of the top rule left open behind a centered title. The reference
/// Solo rule breaks for 34 of 112 px.
const TITLE_GAP: f32 = 0.30;

/// Chrome for one HUD panel root.
#[derive(Component, Clone, Copy, Debug)]
pub struct PanelChrome {
    /// Break the top rule behind a centered title.
    pub title_gap: bool,
    /// Draw no chrome while the menu help bar is hidden, as the reference
    /// network readout does.
    pub follows_help_bar: bool,
    /// Tile shift above the top rule, in UI pixels (see `SCANLINE_SHIFT`).
    pub scanline_shift: f32,
    /// Fill at the top, at the bottom, and where the bottom colour is reached
    /// (percent of the height).
    fill: (Color, Color, f32),
    applied: Option<ChromeState>,
}

impl PanelChrome {
    pub const PLAIN: Self = Self {
        title_gap: false,
        follows_help_bar: false,
        scanline_shift: SCANLINE_SHIFT,
        fill: (FILL_TOP, FILL_BOTTOM, FILL_OPAQUE_AT_PERCENT),
        applied: None,
    };
    /// A menu window body rather than a HUD panel.
    pub const MENU: Self = Self {
        fill: (MENU_FILL_TOP, MENU_FILL_BOTTOM, 100.0),
        ..Self::PLAIN
    };
    /// The help bar's reference top rule is two rows tall, so its scanline
    /// period starts one row later than on other panels.
    pub const HELP_BAR: Self = Self {
        scanline_shift: 0.0,
        ..Self::PLAIN
    };
    pub const TITLED: Self = Self {
        title_gap: true,
        ..Self::PLAIN
    };
    pub const FOLLOWS_HELP_BAR: Self = Self {
        follows_help_bar: true,
        ..Self::PLAIN
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChromeState {
    Reference,
    Box,
    Bare,
}

/// Children spawned by the chrome; removed when the state changes.
#[derive(Component)]
pub struct ChromeLayer;

#[derive(Resource)]
pub struct ScanlineTexture(Handle<Image>);

impl FromWorld for ScanlineTexture {
    fn from_world(world: &mut World) -> Self {
        // Two clear rows, then two overlay rows: the reference 4 px period.
        let mut data = vec![0u8; 8];
        data.extend_from_slice(&SCANLINE);
        data.extend_from_slice(&SCANLINE);
        let mut image = Image::new(
            Extent3d {
                width: 1,
                height: SCANLINE_PERIOD as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        // Whole-pixel rows: linear filtering would blur the period.
        image.sampler = bevy::image::ImageSampler::nearest();
        Self(world.resource_mut::<Assets<Image>>().add(image))
    }
}

/// A menu window box under the reference chrome: [`window_frame`]'s node and
/// fill, its border bundled with [`PanelChrome::MENU`] (kuluu-next-zdd.22).
///
/// [`window_frame`]: crate::hud::style::window_frame
pub fn menu_frame() -> (Node, BackgroundColor, (BorderColor, PanelChrome)) {
    let (node, fill, border) = crate::hud::style::window_frame();
    (node, fill, (border, PanelChrome::MENU))
}

/// Resting frame edge for panels that recolor their frame for state.
pub fn panel_edge(settings: &PartyFrameSettings) -> Color {
    if settings.box_chrome {
        theme::FRAME_EDGE
    } else {
        Color::NONE
    }
}

fn desired(chrome: &PanelChrome, settings: &PartyFrameSettings, help_visible: bool) -> ChromeState {
    if settings.box_chrome {
        ChromeState::Box
    } else if chrome.follows_help_bar && !help_visible {
        ChromeState::Bare
    } else {
        ChromeState::Reference
    }
}

fn rule(color: Color, gap: bool) -> BackgroundGradient {
    let clear = color.with_alpha(0.0);
    let stops = if gap {
        let half = (1.0 - TITLE_GAP) / 2.0 * 100.0;
        vec![
            ColorStop::percent(clear, 0.0),
            ColorStop::percent(color, 12.0),
            ColorStop::percent(color, half - 4.0),
            ColorStop::percent(clear, half),
            ColorStop::percent(clear, 100.0 - half),
            ColorStop::percent(color, 100.0 - half + 4.0),
            ColorStop::percent(color, 88.0),
            ColorStop::percent(clear, 100.0),
        ]
    } else {
        vec![
            ColorStop::percent(clear, 0.0),
            ColorStop::percent(color, 4.0),
            ColorStop::percent(color, 96.0),
            ColorStop::percent(clear, 100.0),
        ]
    };
    LinearGradient::to_right(stops).into()
}

/// Reference scanline period in UI pixels: two bright rows, two dark rows.
const SCANLINE_PERIOD: f32 = 4.0;
/// Shift of the tile above the panel's top rule. Tile rows 2 and 3 are dark,
/// so dark rows fall 1 and 2 rows (mod 4) below the top rule, as on every
/// reference panel (docs/hud-reference-baseline.md, kuluu-next-tzx).
const SCANLINE_SHIFT: f32 = 1.0;

/// Chrome children are inserted first, so they draw beneath panel content.
fn layer(node: Node) -> (ChromeLayer, Node) {
    (ChromeLayer, node)
}

#[allow(clippy::type_complexity)]
pub fn apply_panel_chrome(
    mut commands: Commands,
    settings: Res<PartyFrameSettings>,
    scanlines: Res<ScanlineTexture>,
    help: Query<&Node, With<MenuHelpBar>>,
    mut panels: Query<(
        Entity,
        &mut PanelChrome,
        &mut BackgroundColor,
        &mut BorderColor,
        Option<&Children>,
    )>,
    layers: Query<(), With<ChromeLayer>>,
) {
    let help_visible = help.iter().any(|node| node.display != Display::None);
    for (entity, mut chrome, mut fill, mut border, children) in &mut panels {
        let want = desired(&chrome, &settings, help_visible);
        if chrome.applied == Some(want) {
            continue;
        }
        chrome.applied = Some(want);
        for child in children.into_iter().flatten() {
            if layers.contains(*child) {
                commands.entity(*child).despawn();
            }
        }
        match want {
            ChromeState::Box => {
                fill.0 = theme::FRAME_BG;
                *border = BorderColor::all(theme::FRAME_EDGE);
            }
            ChromeState::Bare => {
                fill.0 = Color::NONE;
                *border = BorderColor::all(Color::NONE);
            }
            ChromeState::Reference => {
                fill.0 = Color::NONE;
                // The 1 px border stays for geometry. Layers start 1 px outside
                // the padding box so fill and rules cover the border too.
                *border = BorderColor::all(Color::NONE);
                let backing = commands
                    .spawn((
                        layer(Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(-1.0),
                            right: Val::Px(-1.0),
                            top: Val::Px(-1.0),
                            bottom: Val::Px(-1.0),
                            ..default()
                        }),
                        BackgroundGradient::from(LinearGradient::to_bottom(vec![
                            ColorStop::percent(chrome.fill.0, 0.0),
                            ColorStop::percent(chrome.fill.1, chrome.fill.2),
                        ])),
                    ))
                    .id();
                let scan = commands
                    .spawn((layer(Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(-1.0),
                        right: Val::Px(-1.0),
                        top: Val::Px(-1.0),
                        bottom: Val::Px(-1.0),
                        overflow: Overflow::clip(),
                        ..default()
                    }),))
                    .with_children(|wrapper| {
                        wrapper.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: Val::Px(0.0),
                                right: Val::Px(0.0),
                                top: Val::Px(-chrome.scanline_shift),
                                bottom: Val::Px(0.0),
                                ..default()
                            },
                            ImageNode {
                                image: scanlines.0.clone(),
                                image_mode: NodeImageMode::Tiled {
                                    tile_x: true,
                                    tile_y: true,
                                    stretch_value: 1.0,
                                },
                                ..default()
                            },
                        ));
                    })
                    .id();
                let top = commands
                    .spawn((
                        layer(Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(-1.0),
                            right: Val::Px(-1.0),
                            top: Val::Px(-1.0),
                            height: Val::Px(2.0),
                            ..default()
                        }),
                        rule(TOP_RULE, chrome.title_gap),
                    ))
                    .id();
                let bottom = commands
                    .spawn((
                        layer(Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(-1.0),
                            right: Val::Px(-1.0),
                            bottom: Val::Px(-1.0),
                            height: Val::Px(2.0),
                            ..default()
                        }),
                        rule(BOTTOM_RULE, false),
                    ))
                    .id();
                commands
                    .entity(entity)
                    .insert_children(0, &[backing, scan, top, bottom]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(settings: PartyFrameSettings) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .insert_resource(settings)
            .init_resource::<ScanlineTexture>()
            .add_systems(Update, apply_panel_chrome);
        app
    }

    fn spawn_panel(app: &mut App, chrome: PanelChrome) -> Entity {
        app.world_mut()
            .spawn((
                chrome,
                Node::default(),
                BackgroundColor(theme::FRAME_BG),
                BorderColor::all(theme::FRAME_EDGE),
            ))
            .id()
    }

    fn layer_count(app: &mut App, panel: Entity) -> usize {
        let world = app.world_mut();
        world
            .get::<Children>(panel)
            .map(|c| {
                c.iter()
                    .filter(|e| world.get::<ChromeLayer>(*e).is_some())
                    .count()
            })
            .unwrap_or(0)
    }

    #[test]
    fn reference_chrome_replaces_the_box_frame_with_rules_and_fill() {
        let mut app = app(PartyFrameSettings::default());
        let panel = spawn_panel(&mut app, PanelChrome::TITLED);
        app.update();
        let world = app.world();
        assert_eq!(world.get::<BackgroundColor>(panel).unwrap().0, Color::NONE);
        assert_eq!(world.get::<BorderColor>(panel).unwrap().left, Color::NONE);
        assert_eq!(
            layer_count(&mut app, panel),
            4,
            "fill, scanlines, top rule, bottom rule"
        );
        app.update();
        assert_eq!(
            layer_count(&mut app, panel),
            4,
            "an unchanged state is not reapplied"
        );
    }

    #[test]
    fn a_menu_frame_takes_the_reference_chrome() {
        let mut app = app(PartyFrameSettings::default());
        let panel = app.world_mut().spawn(menu_frame()).id();
        app.update();
        assert_eq!(
            app.world().get::<BackgroundColor>(panel).unwrap().0,
            Color::NONE
        );
        assert_eq!(layer_count(&mut app, panel), 4);
    }

    #[test]
    fn box_chrome_selection_restores_the_frame() {
        let mut app = app(PartyFrameSettings::default());
        let panel = spawn_panel(&mut app, PanelChrome::PLAIN);
        app.update();
        app.world_mut()
            .resource_mut::<PartyFrameSettings>()
            .box_chrome = true;
        app.update();
        app.update();
        let world = app.world();
        assert_eq!(
            world.get::<BackgroundColor>(panel).unwrap().0,
            theme::FRAME_BG
        );
        assert_eq!(
            world.get::<BorderColor>(panel).unwrap().left,
            theme::FRAME_EDGE
        );
        assert_eq!(layer_count(&mut app, panel), 0);
    }

    #[test]
    fn network_chrome_follows_the_help_bar() {
        let mut app = app(PartyFrameSettings::default());
        // The help bar carries its own chrome, as in the HUD.
        let help = app
            .world_mut()
            .spawn((
                MenuHelpBar,
                PanelChrome::PLAIN,
                BackgroundColor(theme::FRAME_BG),
                BorderColor::all(theme::FRAME_EDGE),
                Node {
                    display: Display::None,
                    ..default()
                },
            ))
            .id();
        let net = spawn_panel(&mut app, PanelChrome::FOLLOWS_HELP_BAR);
        app.update();
        assert_eq!(
            layer_count(&mut app, net),
            0,
            "idle network readout is unframed"
        );
        app.world_mut().get_mut::<Node>(help).unwrap().display = Display::Flex;
        app.update();
        app.update();
        assert_eq!(layer_count(&mut app, net), 4, "framed while a menu is open");
    }

    #[test]
    fn scanline_dark_rows_sit_one_and_two_rows_below_the_top_rule() {
        // The wrapper starts on the top rule; tile row r draws at r - shift.
        let dark: Vec<f32> = [2.0, 3.0]
            .iter()
            .map(|r| (r - SCANLINE_SHIFT).rem_euclid(SCANLINE_PERIOD))
            .collect();
        assert_eq!(dark, [1.0, 2.0]);
    }

    #[test]
    fn resting_edge_matches_the_selected_chrome() {
        assert_eq!(panel_edge(&PartyFrameSettings::default()), Color::NONE);
        assert_eq!(
            panel_edge(&PartyFrameSettings {
                box_chrome: true,
                ..default()
            }),
            theme::FRAME_EDGE
        );
    }
}
