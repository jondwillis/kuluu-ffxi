//! Panel chrome owner (kuluu-next-q7y.6).
//!
//! The reference draws HUD panels without side borders: a fading light rule
//! along the top (which stops at a centered title), a light violet rule along
//! the bottom, and a translucent navy fill that darkens downward under 2 px
//! scanlines (docs/hud-reference-baseline.md).
//!
//! Panels opt in with [`PanelChrome`]; [`apply_panel_chrome`] is the only
//! system that writes their fill, frame, and chrome layers. Systems that
//! recolor a frame for state (chat focus, engaged target) take their resting
//! edge from [`PANEL_EDGE`], so they never restore a box frame under the
//! reference chrome.

use crate::hud::style::{self, pt};
use crate::hud::{list_view, menu_list, pixel_shape};
use bevy::asset::RenderAssetUsages;
use bevy::ecs::observer::IntoEntityObserver;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::ui::Gradient;

use crate::hud::style::{space, Length};
use crate::hud::window_pattern::{
    dotted_edge_image, overlay_image, ChromeShape, FrameEdge, WindowPattern, WindowType,
};
use kuluu_render_ui::ui_element_atlas::{UiAdditiveMaterial, UiAlphaMaterial};

/// A measured fill colour from its sRGB bytes and alpha.
const fn fill_colour([r, g, b]: [u8; 3], alpha: f32) -> Color {
    Color::srgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, alpha)
}

/// Measured reference fill: about half opaque under the top rule, near
/// opaque at the bottom. The color is the bright scanline row.
const FILL_RGB: [u8; 3] = [45, 44, 83];
const FILL_TOP: Color = fill_colour(FILL_RGB, 0.55);
const FILL_BOTTOM: Color = fill_colour(FILL_RGB, 1.0);
/// The reference fill is near opaque from about 60% of the panel height down.
const FILL_OPAQUE_AT_PERCENT: f32 = 60.0;
/// The chat log box clears the scene later than other HUD panels: it starts a
/// little more translucent and is opaque only from about 80% down
/// (docs/chat-world-selbina-paired-implement-084c-w544-20261225.json).
const CHAT_LOG_FILL_TOP: Color = fill_colour(FILL_RGB, 0.50);
const CHAT_LOG_FILL_OPAQUE_AT_PERCENT: f32 = 80.0;
/// The chat log while Log Window mode holds it: darker, near opaque under the
/// top rule and opaque from about 30% down
/// (docs/chat-world-selbina-paired-implement-084c-w544-20261225.json).
const LOG_FOCUS_UPPER_RGB: [u8; 3] = [24, 24, 56];
const LOG_FOCUS_TOP: Color = fill_colour(LOG_FOCUS_UPPER_RGB, 0.85);
const LOG_FOCUS_UPPER: Color = fill_colour(LOG_FOCUS_UPPER_RGB, 1.0);
const LOG_FOCUS_UPPER_AT_PERCENT: f32 = 30.0;
const LOG_FOCUS_BOTTOM: Color = fill_colour([35, 33, 89], 1.0);
/// The mark inside the top left corner of a held log: a triangle that points
/// down.
const FOCUS_MARK_COLOUR: Color = fill_colour([162, 147, 143], 1.0);
const FOCUS_MARK_WIDTH: f32 = 8.0;
const FOCUS_MARK_ROWS: u8 = 9;
/// Menu windows (`menu    newtex` under the frames#14 vertex gradient): a
/// dark navy that brightens toward the bottom. It is translucent only in the
/// top 31%, solved from the Items list over two backdrops (kuluu-next-swr).
const MENU_FILL_TOP: Color = Color::srgba(22.0 / 255.0, 22.0 / 255.0, 52.0 / 255.0, 0.73);
const MENU_FILL_OPAQUE: Color = Color::srgb_u8(25, 24, 60);
const MENU_FILL_BOTTOM: Color = Color::srgb_u8(37, 36, 89);
/// Unfocused menu windows (the trade partner box): the same texture under a
/// gray vertex gradient, 0x31414141 to 0x91808080 against the focused
/// 0x61313141 to 0xC0616180. The stops scale the menu fill by that ratio.
const UNFOCUSED_FILL_TOP: Color = Color::srgba(29.0 / 255.0, 29.0 / 255.0, 52.0 / 255.0, 0.37);
const UNFOCUSED_FILL_MID: Color = Color::srgba(33.0 / 255.0, 32.0 / 255.0, 60.0 / 255.0, 0.59);
const UNFOCUSED_FILL_OPAQUE: Color = Color::srgb_u8(46, 45, 84);
const UNFOCUSED_FILL_BOTTOM: Color = Color::srgb_u8(49, 48, 89);
/// Dark scanline row overlay; over the bright row it gives the measured
/// (31, 22, 68) of the reference Solo frame.
const SCANLINE: [u8; 4] = [17, 0, 53, 128];
const TOP_RULE: Color = Color::srgb_u8(196, 196, 200);
const BOTTOM_RULE: Color = Color::srgb_u8(206, 206, 247);
/// Room between a title and the top rule on each side. The reference Solo
/// rule breaks for 34 of 112 px; this room gives the native Solo title about
/// the same break.
const TITLE_RULE_GAP: Length = Length::points(5.0);
/// How far a rule takes to fade out on each side of a label that breaks it, and
/// to fade in from an end of the frame beside such a break.
const RULE_GAP_FADE: Length = Length::points(15.0);
const RULE_GAP_END_FADE: Length = Length::points(16.0);
/// Where a gapped rule is solid again toward its far, left end, as [`rule`].
const RULE_FAR_END_PERCENT: f32 = 96.0;
/// Rule thickness in UI pixels.
const RULE_HEIGHT: f32 = 2.0;

/// A surface in the help bar's place on the top row: the menu help bar, or the zone streaming
/// banner. While one is displayed, panels that follow the help bar take their frame and title.
#[derive(Component, Default)]
pub struct HelpRowSurface;

/// Chrome for one HUD panel root.
#[derive(Component, Clone, Copy, Debug)]
pub struct PanelChrome {
    /// Draw no chrome and no title while no [`HelpRowSurface`] is displayed,
    /// as the reference network readout does.
    pub follows_help_bar: bool,
    /// Tile shift above the top rule, in UI pixels (see `SCANLINE_SHIFT`).
    pub scanline_shift: f32,
    /// Fill gradient stops: colour and position in percent of the height.
    /// Type 1 fill, which is the reference default and keeps its measured
    /// stops; other types derive theirs from `shape`.
    fill: &'static [(Color, f32)],
    shape: ChromeShape,
    applied: Option<(ChromeState, WindowType)>,
    applied_inset: f32,
}

impl PanelChrome {
    pub const PLAIN: Self = Self {
        follows_help_bar: false,
        scanline_shift: SCANLINE_SHIFT,
        fill: &[(FILL_TOP, 0.0), (FILL_BOTTOM, FILL_OPAQUE_AT_PERCENT)],
        shape: ChromeShape::Plain,
        applied: None,
        applied_inset: 0.0,
    };
    /// The chat log windows.
    pub const CHAT_LOG: Self = Self {
        fill: &[
            (CHAT_LOG_FILL_TOP, 0.0),
            (FILL_BOTTOM, CHAT_LOG_FILL_OPAQUE_AT_PERCENT),
        ],
        ..Self::PLAIN
    };
    /// A chat log window that holds the input: in Log Window mode, or as the full-screen log.
    pub const CHAT_LOG_FOCUSED: Self = Self {
        fill: &[
            (LOG_FOCUS_TOP, 0.0),
            (LOG_FOCUS_UPPER, LOG_FOCUS_UPPER_AT_PERCENT),
            (LOG_FOCUS_BOTTOM, 100.0),
        ],
        ..Self::PLAIN
    };
    /// A menu window body rather than a HUD panel.
    pub const MENU: Self = Self {
        fill: &[
            (MENU_FILL_TOP, 0.0),
            (MENU_FILL_OPAQUE, 31.0),
            (MENU_FILL_BOTTOM, 100.0),
        ],
        shape: ChromeShape::Menu,
        ..Self::PLAIN
    };
    /// A menu window body drawn unfocused, which is translucent to 87%.
    pub const MENU_UNFOCUSED: Self = Self {
        fill: &[
            (UNFOCUSED_FILL_TOP, 0.0),
            (UNFOCUSED_FILL_MID, 31.0),
            (UNFOCUSED_FILL_OPAQUE, 87.0),
            (UNFOCUSED_FILL_BOTTOM, 100.0),
        ],
        shape: ChromeShape::MenuUnfocused,
        ..Self::PLAIN
    };
    /// The help bar's reference top rule is two rows tall, so its scanline
    /// period starts one row later than on other panels.
    pub const HELP_BAR: Self = Self {
        scanline_shift: 0.0,
        ..Self::PLAIN
    };
    pub const FOLLOWS_HELP_BAR: Self = Self {
        follows_help_bar: true,
        ..Self::PLAIN
    };
}

impl PanelChrome {
    /// Whether this chrome is a menu window body, the windows that open with
    /// the Window Effect.
    pub(crate) fn is_menu_window(&self) -> bool {
        matches!(self.shape, ChromeShape::Menu | ChromeShape::MenuUnfocused)
    }

    #[cfg(test)]
    pub(crate) fn draws_like(&self, other: &Self) -> bool {
        self.fill == other.fill && self.shape == other.shape
    }

    #[cfg(test)]
    pub(crate) fn lacks_input(&self) -> bool {
        self.shape == ChromeShape::MenuUnfocused
    }

    fn stops(&self, kind: WindowType) -> Vec<(Color, f32)> {
        if kind == WindowType::BlueStripes {
            self.fill.to_vec()
        } else {
            kind.fill_stops(self.shape)
        }
    }

    /// Gamma-encoded mean of the bright and dark scanline rows at `frac` of
    /// the height, ignoring fill translucency.
    fn mean_body(&self, kind: WindowType, frac: f32) -> Vec3 {
        let gamma = |c: Color| {
            let c = c.to_srgba();
            Vec3::new(c.red, c.green, c.blue)
        };
        let stops = self.stops(kind);
        let at = frac * 100.0;
        let bright = match stops.iter().position(|&(_, p)| p >= at) {
            Some(0) => gamma(stops[0].0),
            None => gamma(stops[stops.len() - 1].0),
            Some(i) => {
                let ((a, pa), (b, pb)) = (stops[i - 1], stops[i]);
                gamma(a).lerp(gamma(b), (at - pa) / (pb - pa))
            }
        };
        // The other types' measured colours already average their texture.
        if kind != WindowType::BlueStripes {
            return bright;
        }
        let overlay = Color::srgba_u8(SCANLINE[0], SCANLINE[1], SCANLINE[2], SCANLINE[3]);
        let share = overlay.alpha();
        let linear = |g: Vec3| {
            Vec3::from_array(
                Color::srgb(g.x, g.y, g.z)
                    .to_linear()
                    .to_f32_array_no_alpha(),
            )
        };
        let dark = linear(bright) * (1.0 - share) + linear(gamma(overlay)) * share;
        let dark = Color::linear_rgb(dark.x, dark.y, dark.z);
        (bright + gamma(dark)) / 2.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChromeState {
    Reference,
    Bare,
}

/// Children spawned by the chrome; removed when the state changes.
#[derive(Component)]
pub struct ChromeLayer;

/// The textures the chrome tiles over its fill: the reference scanline tile
/// and one overlay per textured Window Type.
#[derive(Resource)]
pub struct ScanlineTexture {
    scanlines: Handle<Image>,
    overlays: [Option<Handle<Image>>; 8],
    /// Dotted edge tiles per type, laid along x and along y.
    dotted: [Option<(Handle<Image>, Handle<Image>)>; 8],
}

impl ScanlineTexture {
    fn tile(&self, kind: WindowType) -> Option<Handle<Image>> {
        match kind {
            WindowType::BlueStripes => Some(self.scanlines.clone()),
            _ => self.overlays[kind.index()].clone(),
        }
    }

    fn dotted(&self, kind: WindowType) -> Option<(Handle<Image>, Handle<Image>)> {
        self.dotted[kind.index()].clone()
    }
}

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
        let mut images = world.resource_mut::<Assets<Image>>();
        let scanlines = images.add(image);
        let overlays = WindowType::ALL.map(|kind| overlay_image(kind).map(|i| images.add(i)));
        let dotted = WindowType::ALL.map(|kind| match kind.frame_edge() {
            Some(FrameEdge::Dotted(colour)) => Some((
                images.add(dotted_edge_image(colour, true)),
                images.add(dotted_edge_image(colour, false)),
            )),
            _ => None,
        });
        Self {
            scanlines,
            overlays,
            dotted,
        }
    }
}

/// The fill and edge of an item cell under a grid cursor: none without one,
/// filled while it holds a slot, and edged too while the arrows move it.
pub fn grid_cell_colors(here: bool, focused: bool) -> (BackgroundColor, BorderColor) {
    let fill = if here {
        style::theme::CURSOR_BG
    } else {
        style::theme::CELL_BG
    };
    let edge = if here && focused {
        style::theme::CURSOR
    } else {
        style::theme::CELL_EDGE
    };
    (BackgroundColor(fill), BorderColor::all(edge))
}

/// A menu window box under the reference chrome: [`window_frame`]'s node and
/// fill, its border bundled with [`PanelChrome::MENU`] (kuluu-next-zdd.22).
///
/// [`window_frame`]: crate::hud::style::window_frame
pub fn menu_frame() -> (Node, BackgroundColor, (BorderColor, PanelChrome)) {
    let (node, fill, border) = crate::hud::style::window_frame();
    (node, fill, (border, PanelChrome::MENU))
}

/// [`menu_frame`] with the unfocused window body.
pub fn unfocused_menu_frame() -> (Node, BackgroundColor, (BorderColor, PanelChrome)) {
    let (node, fill, border) = crate::hud::style::window_frame();
    (node, fill, (border, PanelChrome::MENU_UNFOCUSED))
}

/// The reference weakens the fill of a menu window while it does not have
/// input, such as under its child menu. Writes only on a change, so the layers
/// are redrawn once.
pub(crate) fn set_menu_input(chrome: &mut Mut<PanelChrome>, has_input: bool) {
    let want = if has_input {
        PanelChrome::MENU
    } else {
        PanelChrome::MENU_UNFOCUSED
    };
    if chrome.shape != want.shape {
        **chrome = want;
    }
}

/// Switches a chat log window between its resting and held fill. Writes only on
/// a change, so the layers are redrawn once.
pub(super) fn set_log_focus(chrome: &mut Mut<PanelChrome>, focused: bool) {
    let want = if focused {
        PanelChrome::CHAT_LOG_FOCUSED
    } else {
        PanelChrome::CHAT_LOG
    };
    if chrome.fill != want.fill {
        **chrome = want;
    }
}

/// Switches a menu window between its focused and unfocused body. Writes only
/// on a change, so the layers are redrawn once.
pub(super) fn set_menu_focus(chrome: &mut Mut<PanelChrome>, focused: bool) {
    let want = if focused {
        PanelChrome::MENU
    } else {
        PanelChrome::MENU_UNFOCUSED
    };
    if chrome.shape != want.shape {
        **chrome = want;
    }
}

/// The mark [`spawn_focus_mark`] adds. Its owner shows it while the panel has
/// input.
#[derive(Component)]
pub struct FocusMark;

/// Adds a hidden [`FocusMark`] inside the panel's top left corner, under the
/// top rule.
pub(super) fn spawn_focus_mark(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            FocusMark,
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                ..default()
            },
            Visibility::Hidden,
        ))
        .with_children(|mark| {
            pixel_shape::spawn_shape(
                mark,
                FOCUS_MARK_WIDTH,
                f32::from(FOCUS_MARK_ROWS),
                &pixel_shape::apex_triangle(FOCUS_MARK_WIDTH, FOCUS_MARK_ROWS, false),
                FOCUS_MARK_COLOUR,
            );
        });
}

/// The width of a message box in percent of the screen, from the reference
/// ending dialog and connection-lost box (512 of 1280 pixels for both).
pub const MESSAGE_BOX_WIDTH_VW: f32 = 40.0;

/// The least height of a message box in percent of the screen height, from the
/// reference ending dialog and connection-lost box (208 of 720 pixels for both).
/// A longer message grows the box.
pub const MESSAGE_BOX_MIN_HEIGHT_VH: f32 = 29.0;

/// The node of a message box: a centred block of text over its OK button.
/// Fill it with [`spawn_message_text`] and then [`spawn_ok_button`].
pub fn message_box_node() -> Node {
    Node {
        width: Val::Vw(MESSAGE_BOX_WIDTH_VW),
        min_height: Val::Vh(MESSAGE_BOX_MIN_HEIGHT_VH),
        padding: UiRect::axes(Val::Vw(0.8), Val::Vh(1.4)),
        border: UiRect::all(Val::Vw(0.07)),
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Center,
        row_gap: Val::Vh(1.2),
        ..default()
    }
}

/// A message box's text. It stands centred in the room above the OK button.
/// The reference centres the block and aligns its lines left, so pass the whole
/// message as one string.
pub fn spawn_message_text(panel: &mut ChildSpawnerCommands, message: impl Into<String>) {
    panel.spawn((
        Text::new(message),
        crate::hud::style::text_font(13.0),
        TextColor(crate::hud::style::theme::TEXT),
        Node {
            margin: UiRect::vertical(Val::Auto),
            ..default()
        },
    ));
}

/// The width of a dialog's OK button in percent of the screen, from the
/// reference ending dialog (88 of 1280 pixels).
const OK_BUTTON_WIDTH_VW: f32 = 7.0;

/// A dialog's OK button: the shared pill and pointer at the lower right, as the
/// reference message boxes draw it. `on_ok` observes the pill.
pub fn spawn_ok_button<M>(
    panel: &mut ChildSpawnerCommands,
    on_ok: impl IntoEntityObserver<M> + Clone,
) {
    panel
        .spawn((
            menu_list::pill_button("OK", true),
            Node {
                width: Val::Vw(OK_BUTTON_WIDTH_VW),
                align_self: AlignSelf::FlexEnd,
                flex_direction: FlexDirection::Column,
                ..default()
            },
        ))
        .with_children(|list| {
            menu_list::spawn_slots(list, 1, |slot, _| {
                slot.observe(on_ok.clone());
            });
        });
}

/// Resting frame edge for panels that recolor their frame for state. The
/// reference chrome draws its edge with layers, so the border stays clear.
pub const PANEL_EDGE: Color = Color::NONE;

/// The components that put a HUD panel under `chrome`. [`apply_panel_chrome`] draws the
/// fill and frame with layers, so the node's own colours stay clear.
pub fn panel_frame(chrome: PanelChrome) -> (PanelChrome, BackgroundColor, BorderColor) {
    (
        chrome,
        BackgroundColor(Color::NONE),
        BorderColor::all(PANEL_EDGE),
    )
}

/// [`window_frame`]'s node under the plain HUD panel chrome, for a panel that
/// lays itself out from the window node.
///
/// [`window_frame`]: crate::hud::style::window_frame
pub fn hud_frame() -> (Node, (PanelChrome, BackgroundColor, BorderColor)) {
    let (node, ..) = crate::hud::style::window_frame();
    (node, panel_frame(PanelChrome::PLAIN))
}

/// The fill and edge of a plate that hides what is under it. The minimap, the
/// keyboard preview backing and the party invitation sign use it.
pub fn opaque_plate() -> (BackgroundColor, BorderColor) {
    (
        BackgroundColor(style::theme::OPAQUE_FRAME_BG),
        BorderColor::all(style::theme::FRAME_EDGE),
    )
}

/// The corners of a [`mark_badge`]: a full circle when `round`.
pub fn mark_radius(round: bool) -> BorderRadius {
    if round {
        BorderRadius::MAX
    } else {
        BorderRadius::all(Length::points(3.0).val())
    }
}

/// A small rounded mark with a frame edge, such as a party member's emblem or
/// a search result's mark. Its content is centred.
pub fn mark_badge(size: Length, fill: Color) -> (Node, BackgroundColor, BorderColor) {
    (
        Node {
            width: size.val(),
            height: size.val(),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(Length::points(1.0).val()),
            border_radius: mark_radius(false),
            ..default()
        },
        BackgroundColor(fill),
        BorderColor::all(style::theme::FRAME_EDGE),
    )
}

fn desired(chrome: &PanelChrome, help_visible: bool) -> ChromeState {
    if chrome.follows_help_bar && !help_visible {
        ChromeState::Bare
    } else {
        ChromeState::Reference
    }
}

/// Opacity of a surface that holds at full strength for `hold` seconds, then
/// fades out linearly over `fade` seconds.
pub(crate) fn hold_fade_alpha(elapsed: f32, hold: f32, fade: f32) -> f32 {
    1.0 - ((elapsed - hold) / fade).clamp(0.0, 1.0)
}

/// The full-strength paint of one node while [`fade_paint`] dims it.
#[derive(Component, Clone)]
pub(crate) struct UnfadedPaint {
    gradient: Option<BackgroundGradient>,
    image: Option<Color>,
    fill: Option<Color>,
    edge: Option<BorderColor>,
    text: Option<Color>,
    shadow: Option<Color>,
}

pub(crate) type FadePaint = (
    Option<&'static UnfadedPaint>,
    Option<&'static mut BackgroundGradient>,
    Option<&'static mut ImageNode>,
    Option<&'static mut BackgroundColor>,
    Option<&'static mut BorderColor>,
    Option<&'static mut TextColor>,
    Option<&'static mut TextShadow>,
);

/// Draws `nodes` at `alpha` of their own paint. The chrome owner paints its
/// layers once, so the first paint seen under 1.0 is the full-strength value.
/// At 1.0 it is restored and forgotten.
pub(crate) fn fade_paint(
    commands: &mut Commands,
    nodes: impl IntoIterator<Item = Entity>,
    paints: &mut Query<FadePaint>,
    alpha: f32,
) {
    for entity in nodes {
        let Ok((saved, gradient, image, fill, edge, text, shadow)) = paints.get_mut(entity) else {
            continue;
        };
        let paint = match saved {
            Some(paint) => {
                if alpha >= 1.0 {
                    commands.entity(entity).try_remove::<UnfadedPaint>();
                }
                paint.clone()
            }
            None if alpha >= 1.0 => continue,
            None => {
                let paint = UnfadedPaint {
                    gradient: gradient.as_deref().cloned(),
                    image: image.as_ref().map(|image| image.color),
                    fill: fill.as_ref().map(|fill| fill.0),
                    edge: edge.as_deref().copied(),
                    text: text.as_ref().map(|text| text.0),
                    shadow: shadow.as_ref().map(|shadow| shadow.color),
                };
                commands.entity(entity).try_insert(paint.clone());
                paint
            }
        };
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
        if let (Some(mut text), Some(base)) = (text, paint.text) {
            text.0 = faded(base, alpha);
        }
        if let (Some(mut shadow), Some(base)) = (shadow, paint.shadow) {
            shadow.color = faded(base, alpha);
        }
    }
}

pub(crate) fn faded(c: Color, alpha: f32) -> Color {
    c.with_alpha(c.alpha() * alpha)
}

pub(crate) fn faded_gradient(mut gradient: BackgroundGradient, alpha: f32) -> BackgroundGradient {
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

fn rule(color: Color) -> BackgroundGradient {
    let clear = color.with_alpha(0.0);
    LinearGradient::to_right(vec![
        ColorStop::percent(clear, 0.0),
        ColorStop::percent(color, 4.0),
        ColorStop::percent(color, 96.0),
        ColorStop::percent(clear, 100.0),
    ])
    .into()
}

/// A break in an untitled panel's top rule, for a label that another owner
/// draws over the frame. The distances run from the panel's right edge, in
/// points: the label's near side, then its far side. `None` draws the whole
/// rule.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct TopRuleGap(pub Option<[f32; 2]>);

/// The full-width top rule layer of a panel without a title row.
#[derive(Component)]
pub(super) struct TopRuleLayer;

/// [`rule`] broken between `near` and `far` points from the right end, fading
/// out toward the break from both sides.
fn gapped_rule(color: Color, [near, far]: [f32; 2]) -> BackgroundGradient {
    let clear = color.with_alpha(0.0);
    let solid_to = (near - RULE_GAP_FADE.pt()).max(0.0);
    LinearGradient::to_left(vec![
        ColorStop::new(clear, pt(0.0)),
        ColorStop::new(color, pt(solid_to.min(RULE_GAP_END_FADE.pt()))),
        ColorStop::new(color, pt(solid_to)),
        ColorStop::new(clear, pt(near.max(0.0))),
        ColorStop::new(clear, pt(far)),
        ColorStop::new(color, pt(far + RULE_GAP_FADE.pt())),
        ColorStop::percent(color, RULE_FAR_END_PERCENT),
        ColorStop::percent(clear, 100.0),
    ])
    .into()
}

/// Starts a panel's chrome this far below its top, in UI pixels. The space above belongs
/// to a window of its own that stands on the panel.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq)]
pub struct ChromeTopInset(pub f32);

/// Redraws the top rule of each panel with a [`TopRuleGap`] to match it. Runs
/// after [`apply_panel_chrome`], which spawns that rule whole.
pub(super) fn sync_top_rule_gap(
    panels: Query<(&PanelChrome, &TopRuleGap, &Children)>,
    lowered: Query<&Children, With<ChromeLayer>>,
    mut rules: Query<&mut BackgroundGradient, With<TopRuleLayer>>,
) {
    for (chrome, gap, children) in &panels {
        let Some((_, kind)) = chrome.applied else {
            continue;
        };
        let color = kind.rule_colour().unwrap_or(TOP_RULE);
        let want = gap
            .0
            .map_or_else(|| rule(color), |gap| gapped_rule(color, gap));
        let nested = children
            .iter()
            .filter_map(|child| lowered.get(child).ok())
            .flat_map(|layers| layers.iter());
        for child in children.iter().chain(nested) {
            if let Ok(mut gradient) = rules.get_mut(child) {
                gradient.set_if_neq(want.clone());
            }
        }
    }
}

fn title_rule_gradient(color: Color, from: f32, to: f32) -> BackgroundGradient {
    let clear = color.with_alpha(0.0);
    LinearGradient::to_right(vec![
        ColorStop::percent(clear, 0.0),
        ColorStop::percent(color, from),
        ColorStop::percent(color, to),
        ColorStop::percent(clear, 100.0),
    ])
    .into()
}

/// A panel title on the top rule. The row draws the rule on each side of the
/// title, so the rule stops at the title whatever the title's length. The
/// chrome then draws no top rule of its own.
#[derive(Component)]
pub struct TitleRow;

/// One side of the top rule in a [`TitleRow`]. It shows under the reference
/// chrome only.
#[derive(Component)]
pub struct TitleRule {
    from: f32,
    to: f32,
}

/// The full-width top rule of a [`TitleRow`]. A panel with no title shows it
/// instead of the two sides, so the rule has no gap at the centre.
#[derive(Component)]
pub struct TitleRuleFull;

/// Where a title sits on the top rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TitlePlace {
    #[default]
    Centred,
    /// Near the right end, as the reference "Macro" editor title sits.
    RightOfCentre,
    /// A fixed distance from the right end, as the reference help bar's
    /// "Help" sits.
    RightEnd,
    /// Centred, with no rule beside it. A title that nearly fills its frame
    /// leaves rule stubs that read as dashes, and the reference draws none.
    Bare,
}

/// The rule right of a [`TitlePlace::RightEnd`] title, from the reference help
/// bar.
const END_TITLE_RULE_TAIL: Length = Length::points(36.0);

/// How many times longer the left side of the rule is than the right side
/// under [`TitlePlace::RightOfCentre`], from the reference editor frame.
const RIGHT_TITLE_RULE_SHARE: f32 = 10.0;

/// Keeps a stacked box's title, which stands above its frame, clear of the box
/// over it.
pub fn clear_title(node: &mut Node) {
    node.margin.top = space::TITLE_PROTRUSION.val();
}

/// Spawns a [`TitleRow`] in a panel that has [`PanelChrome`]. `title` spawns
/// the title text, for example with `style::spawn_title`. Returns the row
/// entity so a panel can tag it.
pub fn spawn_title_row(
    panel: &mut ChildSpawnerCommands,
    title: impl FnOnce(&mut ChildSpawnerCommands),
) -> Entity {
    spawn_title_row_at(panel, TitlePlace::Centred, title)
}

/// [`spawn_title_row`] with the title at `place`.
pub fn spawn_title_row_at(
    panel: &mut ChildSpawnerCommands,
    place: TitlePlace,
    title: impl FnOnce(&mut ChildSpawnerCommands),
) -> Entity {
    // The left side's share and fade stops, and the right side's share and length.
    // A long left side keeps its fade short.
    let (left_grow, left_from, left_to, right_grow, right_basis) = match place {
        TitlePlace::Centred | TitlePlace::Bare => (1.0, 35.0, 88.0, 1.0, Val::ZERO),
        TitlePlace::RightOfCentre => (RIGHT_TITLE_RULE_SHARE, 35.0, 88.0, 1.0, Val::ZERO),
        TitlePlace::RightEnd => (1.0, 4.0, 96.0, 0.0, END_TITLE_RULE_TAIL.val()),
    };
    // Each side is clear at both ends and solid between `from` and `to`
    // percent of its length. The outer end has the longer fade.
    // A bare title keeps its undisplayed sides, which mark the panel as titled
    // for the chrome.
    let bare = place == TitlePlace::Bare;
    let side_display = if bare { Display::None } else { Display::Flex };
    let side = |margin: UiRect, grow: f32, basis: Val, from: f32, to: f32| {
        (
            TitleRule { from, to },
            Node {
                flex_grow: grow,
                flex_basis: basis,
                height: pt(RULE_HEIGHT),
                margin,
                display: side_display,
                ..default()
            },
            title_rule_gradient(TOP_RULE, from, to),
        )
    };
    let gap = TITLE_RULE_GAP.val();
    panel
        .spawn((
            TitleRow,
            // Over the rows that follow it in the panel.
            ZIndex(1),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                top: (-space::TITLE_RULE_OFFSET).val(),
                // The rule covers the panel's 1 px border, as the chrome
                // layers do.
                left: px(-1),
                right: px(-1),
                align_items: AlignItems::Center,
                justify_content: if bare {
                    JustifyContent::Center
                } else {
                    JustifyContent::Default
                },
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn((
                TitleRuleFull,
                Visibility::Hidden,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    right: px(0),
                    top: px(0),
                    height: pt(RULE_HEIGHT),
                    ..default()
                },
                rule(TOP_RULE),
            ));
            row.spawn(side(
                UiRect::right(gap),
                left_grow,
                Val::ZERO,
                left_from,
                left_to,
            ));
            title(row);
            row.spawn(side(UiRect::left(gap), right_grow, right_basis, 12.0, 65.0));
        })
        .id()
}

/// Side of the picture's plate in [`spawn_picture_title`].
const PICTURE_PLATE: Length = Length::points(32.0);
const PICTURE_INSET: Length = Length::points(8.0);
/// Room between the picture's plate and the title beside it.
const PICTURE_TITLE_GAP: Length = Length::points(24.0);

/// Spawns a title box's content: a picture on a slot plate, and the title
/// beside it. The picture carries `picture` and stays hidden until the caller
/// gives it an image.
pub(super) fn spawn_picture_title(
    panel: &mut ChildSpawnerCommands,
    picture: impl Bundle,
    title: &str,
) {
    panel
        .spawn(Node {
            width: Val::Percent(100.0),
            align_items: AlignItems::Center,
            column_gap: PICTURE_TITLE_GAP.val(),
            padding: UiRect::left(PICTURE_INSET.val()),
            ..default()
        })
        .with_children(|row| {
            let (_, mut plate, face, border) = list_view::slot_plate();
            plate.width = PICTURE_PLATE.val();
            plate.height = PICTURE_PLATE.val();
            row.spawn((plate, face, border)).with_child((
                picture,
                ImageNode::default(),
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    display: Display::None,
                    ..default()
                },
            ));
            style::spawn_outlined(
                row,
                Node::default(),
                (),
                title,
                style::text_size::BODY,
                style::theme::TEXT,
            );
        });
}

/// The lavender of a heading band, from left to right.
const HEADING_BAND_STOPS: [Color; 3] = [
    Color::srgb_u8(108, 101, 150),
    Color::srgb_u8(108, 93, 135),
    Color::srgb_u8(108, 93, 120),
];
const HEADING_BAND_INSET: Length = Length::points(6.0);

/// Marks a heading band.
#[derive(Component)]
pub(super) struct HeadingBand;

/// Spawns a full-width band that heads a page or one of its sections, such as
/// the Status pages' names. `text` supplies the [`Text`] and the owner's marks.
pub(super) fn spawn_heading_band(parent: &mut ChildSpawnerCommands, text: impl Bundle) {
    let [left, middle, right] = HEADING_BAND_STOPS;
    parent
        .spawn((
            HeadingBand,
            Node {
                width: Val::Percent(100.0),
                height: menu_list::ROW_HEIGHT.val(),
                flex_shrink: 0.0,
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(HEADING_BAND_INSET.val()),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_right(vec![
                ColorStop::percent(left, 0.0),
                ColorStop::percent(middle, 50.0),
                ColorStop::percent(right, 100.0),
            ])),
        ))
        .with_child((
            text,
            style::text_font(style::text_size::BODY.pt()),
            TextColor(style::theme::TEXT),
            style::text_outline(),
        ));
}

/// Reference scanline period in UI pixels: two bright rows, two dark rows.
const SCANLINE_PERIOD: f32 = 4.0;
/// Shift of the tile above the panel's top rule. Tile rows 2 and 3 are dark,
/// so dark rows fall 1 and 2 rows (mod 4) below the top rule, as on every
/// reference panel (docs/hud-reference-baseline.md, kuluu-next-tzx).
const SCANLINE_SHIFT: f32 = 1.0;

/// An additive quad drawn over its own backdrop rather than the window fill,
/// such as a choice bar over its shadow. [`sync_additive_body`] keeps the
/// body its owner set.
#[derive(Component)]
pub struct OwnAdditiveBody;

/// Gives each additive quad the mean body behind it, so the shader forms its
/// gamma-space sum against the window fill at the quad's height
/// (kuluu-next-swr). Quads outside a reference-chrome panel keep their body.
#[allow(clippy::type_complexity)]
pub fn sync_additive_body(
    quads: Query<
        (
            Entity,
            &MaterialNode<UiAdditiveMaterial>,
            &UiGlobalTransform,
        ),
        Without<OwnAdditiveBody>,
    >,
    ancestors: Query<&ChildOf>,
    panels: Query<(&PanelChrome, &ComputedNode, &UiGlobalTransform)>,
    mut materials: ResMut<Assets<UiAdditiveMaterial>>,
) {
    for (entity, material, quad) in &quads {
        let Some(body) = mean_body_at(entity, quad, &ancestors, &panels) else {
            continue;
        };
        let unchanged = materials
            .get(&material.0)
            .is_none_or(|m| (m.body - body).abs().max_element() < 0.5 / 255.0);
        if !unchanged {
            if let Some(mut m) = materials.get_mut(&material.0) {
                m.body = body;
            }
        }
    }
}

fn mean_body_at(
    entity: Entity,
    quad: &UiGlobalTransform,
    ancestors: &Query<&ChildOf>,
    panels: &Query<(&PanelChrome, &ComputedNode, &UiGlobalTransform)>,
) -> Option<Vec4> {
    let (chrome, node, panel) = ancestors
        .iter_ancestors(entity)
        .find_map(|parent| panels.get(parent).ok())?;
    let Some((ChromeState::Reference, kind)) = chrome.applied else {
        return None;
    };
    if node.size().y <= 0.0 {
        return None;
    }
    let top = panel.translation.y - node.size().y / 2.0;
    let frac = ((quad.translation.y - top) / node.size().y).clamp(0.0, 1.0);
    Some(chrome.mean_body(kind, frac).extend(1.0))
}

pub fn sync_alpha_body(
    quads: Query<(Entity, &MaterialNode<UiAlphaMaterial>, &UiGlobalTransform)>,
    ancestors: Query<&ChildOf>,
    panels: Query<(&PanelChrome, &ComputedNode, &UiGlobalTransform)>,
    mut materials: ResMut<Assets<UiAlphaMaterial>>,
) {
    for (entity, handle, quad) in &quads {
        let Some(body) = mean_body_at(entity, quad, &ancestors, &panels) else {
            continue;
        };
        if let Some(mut material) = materials.get_mut(&handle.0) {
            if (material.body - body).abs().max_element() >= 0.5 / 255.0 {
                material.body = body;
            }
        }
    }
}

/// Width of the bright outer bevel line and the corner radius, in logical
/// pixels. The reference rim reads as a thicker line with softened corners.
const BEVEL_LIGHT_WIDTH: f32 = 3.0;
const BEVEL_RADIUS: f32 = 4.0;

/// A node over the panel and its 1 px border.
fn covering_layer() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(-1),
        right: px(-1),
        top: px(-1),
        bottom: px(-1),
        ..default()
    }
}

/// Chrome children are inserted first, so they draw beneath panel content.
fn layer(node: Node) -> (ChromeLayer, Node) {
    (ChromeLayer, node)
}

#[allow(clippy::type_complexity)]
pub fn apply_panel_chrome(
    mut commands: Commands,
    pattern: Option<Res<WindowPattern>>,
    scanlines: Res<ScanlineTexture>,
    help: Query<&Node, With<HelpRowSurface>>,
    mut panels: Query<(
        Entity,
        &mut PanelChrome,
        &mut BackgroundColor,
        &mut BorderColor,
        Option<&Children>,
        Option<&ChromeTopInset>,
    )>,
    layers: Query<(), With<ChromeLayer>>,
    title_rows: Query<&Children, With<TitleRow>>,
    title_rules: Query<&TitleRule>,
    title_full: Query<(), With<TitleRuleFull>>,
) {
    let help_visible = help.iter().any(|node| node.display != Display::None);
    let kind = pattern.map(|p| p.kind).unwrap_or_default();
    for (entity, mut chrome, mut fill, mut border, children, inset) in &mut panels {
        let want = desired(&chrome, help_visible);
        let inset = inset.map_or(0.0, |inset| inset.0);
        if chrome.applied == Some((want, kind)) && chrome.applied_inset == inset {
            continue;
        }
        chrome.applied = Some((want, kind));
        chrome.applied_inset = inset;
        let mut titled = false;
        for child in children.into_iter().flatten() {
            if layers.contains(*child) {
                commands.entity(*child).despawn();
            }
            // The bare chrome hides the title and its rule.
            if title_rows.contains(*child) {
                commands
                    .entity(*child)
                    .insert(if want == ChromeState::Bare {
                        Visibility::Hidden
                    } else {
                        Visibility::Inherited
                    });
            }
            for rule in title_rows.get(*child).into_iter().flatten() {
                // The panel's own title text decides whether the full rule shows.
                if title_full.contains(*rule) {
                    if want == ChromeState::Bare {
                        commands.entity(*rule).insert(Visibility::Hidden);
                    }
                    continue;
                }
                if let Ok(side) = title_rules.get(*rule) {
                    titled = true;
                    let color = kind.rule_colour().unwrap_or(TOP_RULE);
                    commands.entity(*rule).insert((
                        if want == ChromeState::Reference {
                            Visibility::Inherited
                        } else {
                            Visibility::Hidden
                        },
                        title_rule_gradient(color, side.from, side.to),
                    ));
                }
            }
        }
        match want {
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
                        layer(covering_layer()),
                        BackgroundGradient::from(LinearGradient::to_bottom(
                            chrome
                                .stops(kind)
                                .into_iter()
                                .map(|(color, at)| ColorStop::percent(color, at))
                                .collect(),
                        )),
                    ))
                    .id();
                let scan = commands
                    .spawn((layer(Node {
                        overflow: Overflow::clip(),
                        ..covering_layer()
                    }),))
                    .with_children(|wrapper| {
                        let Some(tile) = scanlines.tile(kind) else {
                            return;
                        };
                        wrapper.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                left: px(0),
                                right: px(0),
                                top: pt(-chrome.scanline_shift),
                                bottom: px(0),
                                ..default()
                            },
                            ImageNode {
                                image: tile,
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
                let bottom = commands
                    .spawn((
                        layer(Node {
                            position_type: PositionType::Absolute,
                            left: px(-1),
                            right: px(-1),
                            bottom: px(-1),
                            height: pt(RULE_HEIGHT),
                            ..default()
                        }),
                        rule(kind.rule_colour().unwrap_or(BOTTOM_RULE)),
                    ))
                    .id();
                let mut added = vec![backing, scan, bottom];
                // Types that tint the rules also frame the window in that colour.
                if let Some(edge) = kind.rule_colour() {
                    added.push(
                        commands
                            .spawn((
                                layer(Node {
                                    border: UiRect::all(px(1)),
                                    ..covering_layer()
                                }),
                                BorderColor::all(edge),
                            ))
                            .id(),
                    );
                }
                match kind.frame_edge() {
                    Some(FrameEdge::Bevel { light, shade }) => {
                        added.push(
                            commands
                                .spawn((
                                    layer(Node {
                                        border: UiRect::all(px(BEVEL_LIGHT_WIDTH)),
                                        border_radius: BorderRadius::all(px(BEVEL_RADIUS)),
                                        ..covering_layer()
                                    }),
                                    BorderColor::all(light),
                                ))
                                .id(),
                        );
                        added.push(
                            commands
                                .spawn((
                                    layer(Node {
                                        border: UiRect::all(px(1)),
                                        border_radius: BorderRadius::all(px(BEVEL_RADIUS - 1.0)),
                                        position_type: PositionType::Absolute,
                                        left: px(0),
                                        right: px(0),
                                        top: px(0),
                                        bottom: px(0),
                                        ..default()
                                    }),
                                    BorderColor::all(shade),
                                ))
                                .id(),
                        );
                    }
                    Some(FrameEdge::Dotted(_)) => {
                        if let Some((across, down)) = scanlines.dotted(kind) {
                            let abs = Node {
                                position_type: PositionType::Absolute,
                                ..default()
                            };
                            let strips = [
                                (
                                    across.clone(),
                                    Node {
                                        left: px(-1),
                                        right: px(-1),
                                        top: px(-1),
                                        height: px(1),
                                        ..abs.clone()
                                    },
                                ),
                                (
                                    across,
                                    Node {
                                        left: px(-1),
                                        right: px(-1),
                                        bottom: px(-1),
                                        height: px(1),
                                        ..abs.clone()
                                    },
                                ),
                                (
                                    down.clone(),
                                    Node {
                                        top: px(-1),
                                        bottom: px(-1),
                                        left: px(-1),
                                        width: px(1),
                                        ..abs.clone()
                                    },
                                ),
                                (
                                    down,
                                    Node {
                                        top: px(-1),
                                        bottom: px(-1),
                                        right: px(-1),
                                        width: px(1),
                                        ..abs
                                    },
                                ),
                            ];
                            for (image, node) in strips {
                                added.push(
                                    commands
                                        .spawn((
                                            layer(node),
                                            ImageNode {
                                                image,
                                                image_mode: NodeImageMode::Tiled {
                                                    tile_x: true,
                                                    tile_y: true,
                                                    stretch_value: 1.0,
                                                },
                                                ..default()
                                            },
                                        ))
                                        .id(),
                                );
                            }
                        }
                    }
                    None => {}
                }
                // A title row draws the top rule around its title.
                if !titled {
                    let top = commands
                        .spawn((
                            layer(Node {
                                position_type: PositionType::Absolute,
                                left: pt(-1.0),
                                right: pt(-1.0),
                                top: pt(-1.0),
                                height: pt(RULE_HEIGHT),
                                ..default()
                            }),
                            rule(kind.rule_colour().unwrap_or(TOP_RULE)),
                            TopRuleLayer,
                        ))
                        .id();
                    added.insert(2, top);
                }
                if inset > 0.0 {
                    let lowered = commands
                        .spawn(layer(Node {
                            left: px(0),
                            right: px(0),
                            top: pt(inset),
                            bottom: px(0),
                            ..covering_layer()
                        }))
                        .add_children(&added)
                        .id();
                    added = vec![lowered];
                }
                commands.entity(entity).insert_children(0, &added);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::style::theme;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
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

    #[derive(Component)]
    struct Marked;

    #[test]
    fn a_message_box_keeps_the_reference_height_with_its_text_centred() {
        let reference = 208.0 / 720.0;
        let Val::Vh(height) = message_box_node().min_height else {
            panic!("the height scales with the screen");
        };
        assert!(
            (0.9..=1.1).contains(&(height / 100.0 / reference)),
            "{height}"
        );

        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(message_box_node())
                .with_children(|panel| spawn_message_text(panel, "Line one\nLine two"));
        });
        app.update();
        let mut texts = app.world_mut().query::<(&Text, &Node)>();
        let (text, node) = texts.single(app.world()).unwrap();
        assert_eq!(text.0, "Line one\nLine two");
        assert_eq!(node.margin, UiRect::vertical(Val::Auto));
    }

    #[test]
    fn a_picture_title_hides_its_picture_until_it_has_an_image() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|p| spawn_picture_title(p, Marked, "Title"));
        });
        app.update();
        let mut pictures = app
            .world_mut()
            .query_filtered::<(&Node, &ChildOf), With<Marked>>();
        let (picture, plate) = pictures.single(app.world()).unwrap();
        assert_eq!(picture.display, Display::None);
        let plate = app.world().get::<Node>(plate.parent()).unwrap();
        assert_eq!(plate.width, PICTURE_PLATE.val());
        let mut texts = app.world_mut().query::<&Text>();
        assert!(texts.iter(app.world()).any(|text| text.0 == "Title"));
    }

    #[test]
    fn a_heading_band_spans_its_window_and_holds_its_text() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|p| spawn_heading_band(p, (Marked, Text::new("Profile"))));
        });
        app.update();
        let mut titles = app
            .world_mut()
            .query_filtered::<(&Text, &ChildOf), With<Marked>>();
        let (text, band) = titles.single(app.world()).unwrap();
        assert_eq!(text.0, "Profile");
        let band = app.world().entity(band.parent());
        assert!(band.contains::<HeadingBand>());
        assert_eq!(band.get::<Node>().unwrap().width, Val::Percent(100.0));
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
        let mut app = app();
        let panel = spawn_panel(&mut app, PanelChrome::PLAIN);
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

    fn spawn_titled_panel(app: &mut App) -> Entity {
        let mut commands = app.world_mut().commands();
        commands
            .spawn((
                PanelChrome::PLAIN,
                Node::default(),
                BackgroundColor(theme::FRAME_BG),
                BorderColor::all(theme::FRAME_EDGE),
            ))
            .with_children(|panel| {
                spawn_title_row(panel, |row| {
                    row.spawn(Text::new("Solo"));
                });
            })
            .id()
    }

    #[test]
    fn a_title_right_of_centre_takes_a_longer_left_rule() {
        let mut app = app();
        for place in [TitlePlace::Centred, TitlePlace::RightOfCentre] {
            app.world_mut()
                .commands()
                .spawn(Node::default())
                .with_children(|panel| {
                    spawn_title_row_at(panel, place, |row| {
                        row.spawn(Text::new("Macro"));
                    });
                });
        }
        app.update();
        let world = app.world_mut();
        let mut grows: Vec<f32> = world
            .query_filtered::<&Node, With<TitleRule>>()
            .iter(world)
            .map(|node| node.flex_grow)
            .collect();
        grows.sort_by(f32::total_cmp);
        assert_eq!(grows, [1.0, 1.0, 1.0, RIGHT_TITLE_RULE_SHARE]);
    }

    #[test]
    fn a_title_at_the_right_end_keeps_a_fixed_rule_after_it() {
        let mut app = app();
        app.world_mut()
            .commands()
            .spawn(Node::default())
            .with_children(|panel| {
                spawn_title_row_at(panel, TitlePlace::RightEnd, |row| {
                    row.spawn(Text::new("Help"));
                });
            });
        app.update();
        let world = app.world_mut();
        let mut sides: Vec<(f32, Val)> = world
            .query_filtered::<&Node, With<TitleRule>>()
            .iter(world)
            .map(|node| (node.flex_grow, node.flex_basis))
            .collect();
        sides.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(sides, [(0.0, END_TITLE_RULE_TAIL.val()), (1.0, Val::ZERO)]);
    }

    fn title_rules(app: &mut App) -> Vec<Visibility> {
        let world = app.world_mut();
        world
            .query_filtered::<&Visibility, With<TitleRule>>()
            .iter(world)
            .copied()
            .collect()
    }

    #[test]
    fn a_title_row_draws_the_top_rule_on_both_sides_of_its_title() {
        let mut app = app();
        let panel = spawn_titled_panel(&mut app);
        app.update();
        assert_eq!(
            layer_count(&mut app, panel),
            3,
            "fill, scanlines, bottom rule"
        );
        assert_eq!(title_rules(&mut app), [Visibility::Inherited; 2]);
        let world = app.world_mut();
        let row = world
            .query_filtered::<&Children, With<TitleRow>>()
            .single(world)
            .unwrap();
        let order: Vec<&str> = row
            .iter()
            .map(|child| {
                if world.get::<TitleRuleFull>(child).is_some() {
                    "full"
                } else if world.get::<TitleRule>(child).is_some() {
                    "rule"
                } else {
                    "title"
                }
            })
            .collect();
        assert_eq!(
            order,
            ["full", "rule", "title", "rule"],
            "full rule, rule, title, rule"
        );
    }

    #[test]
    fn a_hud_frame_keeps_the_window_node_and_clears_its_colours() {
        let (node, (chrome, fill, border)) = hud_frame();
        let (window, ..) = crate::hud::style::window_frame();
        assert_eq!(node, window);
        assert!(!chrome.follows_help_bar);
        assert_eq!(fill.0, Color::NONE);
        assert_eq!(border, BorderColor::all(PANEL_EDGE));
    }

    #[test]
    fn a_mark_badge_is_a_centred_square_with_a_frame_edge() {
        let size = Length::points(14.0);
        let (node, fill, border) = mark_badge(size, Color::WHITE);
        assert_eq!((node.width, node.height), (size.val(), size.val()));
        assert_eq!(node.justify_content, JustifyContent::Center);
        assert_eq!(fill.0, Color::WHITE);
        assert_eq!(border, BorderColor::all(style::theme::FRAME_EDGE));
        let (plate_fill, plate_edge) = opaque_plate();
        assert_eq!(plate_fill.0.alpha(), 1.0);
        assert_eq!(plate_edge, border);
    }

    #[test]
    fn a_menu_frame_takes_the_reference_chrome() {
        let mut app = app();
        let panel = app.world_mut().spawn(menu_frame()).id();
        app.update();
        assert_eq!(
            app.world().get::<BackgroundColor>(panel).unwrap().0,
            Color::NONE
        );
        assert_eq!(layer_count(&mut app, panel), 4);
    }

    #[test]
    fn network_chrome_follows_the_help_bar() {
        let mut app = app();
        // The help bar carries its own chrome, as in the HUD.
        let help = app
            .world_mut()
            .spawn((
                HelpRowSurface,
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
    fn a_following_panel_shows_its_title_only_while_framed() {
        let mut app = app();
        let help = app
            .world_mut()
            .spawn((
                HelpRowSurface,
                Node {
                    display: Display::None,
                    ..default()
                },
            ))
            .id();
        let net = spawn_panel(&mut app, PanelChrome::FOLLOWS_HELP_BAR);
        app.world_mut()
            .commands()
            .entity(net)
            .with_children(|panel| {
                spawn_title_row(panel, |_| {});
            });
        let title = |app: &mut App| {
            let world = app.world_mut();
            *world
                .query_filtered::<&Visibility, With<TitleRow>>()
                .single(world)
                .unwrap()
        };
        app.update();
        assert_eq!(
            title(&mut app),
            Visibility::Hidden,
            "idle readout has no title"
        );
        app.world_mut().get_mut::<Node>(help).unwrap().display = Display::Flex;
        app.update();
        app.update();
        assert_eq!(title(&mut app), Visibility::Inherited);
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
    fn menu_body_mean_matches_the_reference_under_the_trade_cells() {
        // Reference r03: (24, 21, 56) about a third of the way down.
        let body = PanelChrome::MENU.mean_body(WindowType::BlueStripes, 0.3) * 255.0;
        let reference = Vec3::new(24.0, 21.0, 56.0);
        assert!((body - reference).abs().max_element() <= 3.0, "{body:?}");
        let bottom = PanelChrome::MENU.mean_body(WindowType::BlueStripes, 1.0) * 255.0;
        assert!(bottom.z > body.z + 10.0, "{bottom:?}");
    }

    fn first_fill_stop(app: &mut App, panel: Entity) -> Color {
        let world = app.world_mut();
        let children = world.get::<Children>(panel).unwrap().to_vec();
        children
            .into_iter()
            .find_map(|child| {
                let gradient = world.get::<BackgroundGradient>(child)?;
                let Gradient::Linear(linear) = &gradient.0[0] else {
                    return None;
                };
                match linear.stops.last()?.color {
                    color if linear.stops.len() > 2 => Some(color),
                    _ => None,
                }
            })
            .expect("a menu fill layer")
    }

    #[test]
    fn a_window_type_change_redraws_every_panel_with_that_pattern() {
        let mut app = app();
        let panel = app.world_mut().spawn(menu_frame()).id();
        app.update();
        let type_one = first_fill_stop(&mut app, panel);
        app.insert_resource(WindowPattern {
            kind: WindowType::Parchment,
            effect: true,
        });
        app.update();
        app.update();
        let parchment = first_fill_stop(&mut app, panel);
        assert_ne!(type_one, parchment);
        assert_eq!(
            layer_count(&mut app, panel),
            // Backing, scanlines, rules, and four dotted edge strips.
            8,
            "the old layers are replaced, not stacked"
        );
        app.insert_resource(WindowPattern::default());
        app.update();
        app.update();
        assert_eq!(first_fill_stop(&mut app, panel), type_one);
    }

    #[test]
    fn bevelled_types_add_two_edge_layers_and_type_one_none() {
        for (kind, layers) in [
            (WindowType::BlueStripes, 4),
            (WindowType::Lavender, 6),
            (WindowType::BlueMarble, 8),
        ] {
            let mut app = app();
            app.insert_resource(WindowPattern { kind, effect: true });
            let panel = app.world_mut().spawn(menu_frame()).id();
            app.update();
            assert_eq!(layer_count(&mut app, panel), layers, "{kind:?}");
        }
    }

    #[test]
    fn a_plain_fill_type_draws_no_overlay_tile() {
        let mut app = app();
        app.insert_resource(WindowPattern {
            kind: WindowType::Lavender,
            effect: true,
        });
        let panel = app.world_mut().spawn(menu_frame()).id();
        app.update();
        let world = app.world_mut();
        let mut tiles = world.query::<&ImageNode>();
        assert_eq!(tiles.iter(world).count(), 0);
        let _ = panel;
    }

    /// The chat log fill is its own: every other HUD panel keeps the shared stops.
    #[test]
    fn only_the_chat_log_takes_the_later_opaque_stop() {
        for chrome in [
            PanelChrome::PLAIN,
            PanelChrome::HELP_BAR,
            PanelChrome::FOLLOWS_HELP_BAR,
        ] {
            assert_eq!(chrome.fill, [(FILL_TOP, 0.0), (FILL_BOTTOM, 60.0)]);
        }
        assert_eq!(
            PanelChrome::CHAT_LOG.fill,
            [(CHAT_LOG_FILL_TOP, 0.0), (FILL_BOTTOM, 80.0)]
        );
    }

    #[test]
    fn a_rule_gap_fades_the_top_rule_out_on_both_sides_and_closes_again() {
        let mut app = app();
        app.add_systems(Update, sync_top_rule_gap.after(apply_panel_chrome));
        let panel = spawn_panel(&mut app, PanelChrome::PLAIN);
        app.world_mut()
            .entity_mut(panel)
            .insert(TopRuleGap(Some([45.0, 70.0])));
        let top_rule = |app: &mut App| {
            app.update();
            let world = app.world_mut();
            world
                .query_filtered::<&BackgroundGradient, With<TopRuleLayer>>()
                .single(world)
                .unwrap()
                .clone()
        };
        assert_eq!(top_rule(&mut app), gapped_rule(TOP_RULE, [45.0, 70.0]));

        app.world_mut().entity_mut(panel).insert(TopRuleGap(None));
        assert_eq!(top_rule(&mut app), rule(TOP_RULE));
    }

    #[test]
    fn a_gapped_rule_is_clear_across_the_label_and_solid_past_the_fades() {
        let BackgroundGradient(parts) = gapped_rule(TOP_RULE, [45.0, 70.0]);
        let [Gradient::Linear(linear)] = parts.as_slice() else {
            panic!("one linear gradient");
        };
        let clear = TOP_RULE.with_alpha(0.0);
        let stops: Vec<(Color, Val)> = linear.stops.iter().map(|s| (s.color, s.point)).collect();
        assert_eq!(
            stops[1..6],
            [
                (TOP_RULE, pt(16.0)),
                (TOP_RULE, pt(30.0)),
                (clear, pt(45.0)),
                (clear, pt(70.0)),
                (TOP_RULE, pt(85.0)),
            ]
        );
    }
}
