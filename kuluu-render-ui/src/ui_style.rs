//! The single style source for the entire HUD: in-game windows (menus, items,
//! shop, trade, dialog…) *and* dev/diagnostic overlays (diagnostics bar,
//! stage bar, network status, mesh debug). Everything takes colors and frames
//! from here so they cannot drift apart; the old `hud::palette` dev-overlay
//! module was folded into `theme` and removed.

use bevy::prelude::*;
use bevy::text::{FontSize, LetterSpacing, LineHeight};

/// Menus draw above the chat stack (which owns the lower-left quadrant), matching
/// the other pop-up windows (quick Commands and quick-action at 20, trade at 25).
pub const WINDOW_Z: i32 = 20;

// Draw order of the root HUD surfaces, back to front. A value is the
// `GlobalZIndex`, then the root's `ZIndex`.
//
// | Value    | Owner                  | Surfaces                                          |
// |----------|------------------------|---------------------------------------------------|
// | (0, n)   | local `ZIndex` or none | full-screen pages, compass, clock, cast and pet   |
// | (18, 0)  | [`CHAT_LOG_Z`]         | chat log                                          |
// | (19, -3) | [`help_bar_layer`]     | menu help bar                                     |
// | (19, -2) | [`target_panel_layer`] | target panel, tab strip of the full-screen log    |
// | (19, -1) | [`command_menu_layer`] | Commands menu, its submenus and command lists     |
// | (19, 0)  | [`HUD_PANEL_Z`]        | chat line, map boxes, pointer into a command menu |
// | (19, 1)  | [`hud_pointer_layer`]  | menu pointer into a map box                       |
// | (19, 2)  | [`party_box_layer`]    | solo, party and alliance boxes                    |
// | (19, 4)  | [`macro_list_layer`]   | Macro Palette book and set lists                  |
// | (20, 0)  | [`window_layer`]       | dialog panel, pop-up windows                      |
// | 21 up    | `WINDOW_Z + n`         | boxes over a window, window pointer, notices      |
//
// The order target panel, command menus, party box, and a command list over the
// chat log and the help bar, are reference observations:
// docs/hud-draw-order-reference-implement-d433-w74-20261225.json. The party box
// over the menu pointer is one too:
// docs/menu-weather-reference-check-implement-d433-w86-20261225.json. So is the
// macro book list over the party box and the target panel:
// docs/w653-observations-implement-084c-w653-20261226.json. The set list shares
// that place by its identical shape. The other places in the table have no
// reference observation.

/// The chat log's layer: one under the HUD panels.
pub const CHAT_LOG_Z: i32 = WINDOW_Z - 2;

/// The global layer of the HUD panels and command menus. A root's `ZIndex`
/// orders them within it.
pub const HUD_PANEL_Z: i32 = WINDOW_Z - 1;

/// The layer of the menu help bar: a command list covers it.
pub const fn help_bar_layer() -> (GlobalZIndex, ZIndex) {
    (GlobalZIndex(HUD_PANEL_Z), ZIndex(-3))
}

/// The layer of the target panel: a command menu covers it.
pub const fn target_panel_layer() -> (GlobalZIndex, ZIndex) {
    (GlobalZIndex(HUD_PANEL_Z), ZIndex(-2))
}

/// The layer of a command menu or command list: over the target panel, under
/// the party box.
pub const fn command_menu_layer() -> (GlobalZIndex, ZIndex) {
    (GlobalZIndex(HUD_PANEL_Z), ZIndex(-1))
}

/// The layer of the party and alliance boxes.
pub const fn party_box_layer() -> (GlobalZIndex, ZIndex) {
    (GlobalZIndex(HUD_PANEL_Z), ZIndex(2))
}

/// The layer of a Macro Palette book or set list: over the party and alliance
/// boxes and the pointer into them.
pub const fn macro_list_layer() -> (GlobalZIndex, ZIndex) {
    (GlobalZIndex(HUD_PANEL_Z), ZIndex(4))
}

/// The layer of the menu pointer that points into a [`HUD_PANEL_Z`] panel with
/// `panel` as its `ZIndex`: just over that panel, so whatever covers the panel
/// covers the pointer.
pub const fn hud_pointer_layer(panel: ZIndex) -> (GlobalZIndex, ZIndex) {
    (GlobalZIndex(HUD_PANEL_Z), ZIndex(panel.0 + 1))
}

/// The layer of the dialog panel and of a pop-up window.
pub const fn window_layer() -> GlobalZIndex {
    GlobalZIndex(WINDOW_Z)
}

/// The share of the scene, in linear light, that shows through an open map.
/// Fitted to 16:9 reference frames of names behind the Map screen and the
/// Conquest map (artifacts implement-2d89/s54).
const MAP_SCENE_SHARE: f32 = 0.02;

/// The zone map image over its dark scrim. Fitted to reference parchment of
/// four zones: near sRGB (110, 95, 65).
pub const MAP_IMAGE_ALPHA: f32 = 0.41;

/// The map sheet of a Region Info page over its dark scrim, under
/// [`theme::REGION_SHEET_TINT`].
pub const REGION_SHEET_ALPHA: f32 = 0.50;

/// The alpha of the black scrim between the scene and a map image, which
/// leaves [`MAP_SCENE_SHARE`] of the scene under an image of `image_alpha`.
pub const fn map_backdrop_alpha(image_alpha: f32) -> f32 {
    1.0 - MAP_SCENE_SHARE / (1.0 - image_alpha)
}

/// One rem of the HUD scale, in logical pixels at UI Scale 1.0. It equals
/// Bevy's default, so text without an explicit size keeps its size. The HUD
/// sets `RemSize` from it once. The UI Scale setting stays on `UiScale`, which
/// scales rem and pixel lengths alike.
pub const ROOT_SIZE: f32 = bevy::text::DEFAULT_REM_SIZE_PX;

/// A length on the HUD scale. One point is one logical pixel at UI Scale 1.0.
///
/// Layout takes [`Length::val`] and text takes the length itself (see
/// [`text_font`]); both resolve against `RemSize`. Code that computes
/// positions from measured node sizes takes [`Length::pt`], which has the
/// unit of those sizes.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Length(f32);

impl Length {
    pub const fn points(points: f32) -> Self {
        Self(points)
    }
    pub const fn pt(self) -> f32 {
        self.0
    }
    /// The length in rem, for APIs that take a rem count, such as grid tracks.
    pub const fn rem(self) -> f32 {
        self.0 / ROOT_SIZE
    }
    pub const fn val(self) -> Val {
        Val::Rem(self.rem())
    }
    pub const fn plus(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
    pub const fn times(self, factor: f32) -> Self {
        Self(self.0 * factor)
    }
}

impl std::ops::Neg for Length {
    type Output = Self;
    fn neg(self) -> Self {
        Self(-self.0)
    }
}

impl From<Length> for bevy::text::FontSize {
    fn from(length: Length) -> Self {
        Self::Rem(length.0 / ROOT_SIZE)
    }
}

/// A layout length of `points` on the HUD scale, resolved against `RemSize`.
pub const fn pt(points: f32) -> Val {
    Length::points(points).val()
}

/// The points of a length built by [`pt`]; tests read placed nodes with it.
#[cfg(any(test, feature = "test-support"))]
pub fn points_of(val: Val) -> Option<f32> {
    match val {
        Val::Rem(rem) => Some(rem * ROOT_SIZE),
        _ => None,
    }
}

/// Spacing and sizes of the baseline HUD grid. The reference lays every panel
/// on one grid: a left column (chat, help bar) and a right column (target,
/// party, network, commands), separated by a narrow gutter and inset from the
/// viewport edges by one margin (docs/hud-reference-baseline.md).
/// `hud::layout` builds the grid from these lengths.
pub mod space {
    use super::{text_size, Length};

    pub const MARGIN: Length = Length::points(16.0);
    pub const GUTTER: Length = Length::points(2.0);
    /// Extra room above a form section that stands apart from the one before it.
    pub const SECTION_GAP: Length = MARGIN;
    /// Adjacent detail-badge circles overlap by this much: the reference
    /// draws them one point wider than their pitch.
    pub const BADGE_OVERLAP: Length = Length::points(1.0);
    /// Thickness of the rule under the speaker panel's pinned rows.
    pub const LOG_DIVIDER: Length = Length::points(2.0);
    /// Width of a list's scroll track and thumb (the reference Items and
    /// Config list tracks, kuluu-next-zqlo.31.26).
    pub const SCROLL_BAR_WIDTH: Length = Length::points(6.0);
    /// Top right corner radius of a full-screen log channel tab that shows
    /// its full width.
    pub const LOG_TAB_RADIUS: Length = Length::points(3.0);
    /// Width of a full-screen log channel tab.
    pub const LOG_TAB_WIDTH: Length = Length::points(64.0);
    /// Visible width of a channel tab that the next tab overlaps.
    pub const LOG_TAB_STEP: Length = Length::points(30.0);
    /// Left inset of a channel tab label, clear of the angled corner.
    pub const LOG_TAB_INSET: Length = Length::points(5.0);
    /// Shared bottom edge of the chat stack and the right column. The
    /// reference draws chat input inside the chat frame, so both end 17
    /// points above the viewport bottom (bottom rule at row 702 of 720).
    pub const BOTTOM: Length = Length::points(17.0);
    /// Height of the top row: the menu help bar and the network panel share
    /// it, as the reference Help and Network frames do (rows 16 to 44).
    pub const TOP_ROW: Length = Length::points(29.0);
    /// First free row below the top row. A surface outside the grid regions
    /// anchors under the row with it.
    pub const BELOW_TOP_ROW: Length = MARGIN.plus(TOP_ROW).plus(GUTTER);
    /// Added under [`BELOW_TOP_ROW`] by the Help Desk and storage windows,
    /// whose top rules the reference draws at y 48 of 720.
    pub const WINDOW_TOP_INSET: Length = Length::points(1.0);

    /// Width of the column before the status icons. The reference's engaged
    /// gauge and time-limit box span x 16 to 144 of 1280, and its status icon
    /// row starts at x 144 whether or not either one shows.
    pub const STATUS_SLOT_WIDTH: Length = Length::points(128.0);

    /// Retail stacks the self, target, and party panels in one right-hand
    /// column, so their width, inset, and gap are a shared contract, not
    /// independent tunings. The right-column regions of `hud::layout` stack
    /// them; panels never position themselves relative to each other.
    pub const PANEL_WIDTH: Length = Length::points(112.0);
    pub const PANEL_COLUMN_RIGHT: Length = MARGIN;
    /// From the left margin to the window column beside the status panel.
    pub const LIST_COLUMN_INDENT: Length = PANEL_WIDTH.plus(GUTTER);
    /// The narrow list window at the lower left, such as the Emote List.
    /// Reference window 181 wide at 1280x720.
    pub const NARROW_LIST_WIDTH: Length = Length::points(182.0);
    /// The list window under the help bar: Friend List, Blacklist and the
    /// Linkshell Concierge, the Online Stat. chooser's width, and the Config
    /// Log and Font Colors lists. Reference pane 366 by 250 at 1280x720
    /// (docs/social-window-chrome-reference-observations-implement-084c-w95-20261224.json).
    pub const LIST_PANE_WIDTH: Length = Length::points(366.0);
    pub const LIST_PANE_HEIGHT: Length = Length::points(250.0);
    /// The auto-translate phrase list. Reference window 193 wide at 1280x720
    /// (the stored frame of kuluu-next-zqlo.31.28).
    pub const PHRASE_LIST_WIDTH: Length = Length::points(193.0);
    /// The monster Customization lists and the least height of the instinct
    /// panel under them, both measured on the reference at 1280x720
    /// (the frames of
    /// docs/monstrosity-naming-and-faculties-filters-reference-implement-084c-w77-20261224.json).
    pub const MONSTER_LIST_WIDTH: Length = Length::points(182.0);
    pub const MONSTER_DETAIL_HEIGHT: Length = Length::points(56.0);
    /// Gap between stacked panels, after the title protrusion that a titled
    /// panel keeps as its top margin. With the protrusion this leaves the
    /// reference 4 points between stacked rules.
    pub const PANEL_COLUMN_GAP: Length = Length::points(1.0);

    /// Panel titles sit centered on the top rule. A title node starts this
    /// far above the frame, which centers its glyphs on the rule.
    pub const TITLE_RULE_OFFSET: Length = text_size::RULE_TITLE.times(0.6);
    /// Title glyph height above the rule. A titled panel in a stack takes
    /// this much top margin.
    pub const TITLE_PROTRUSION: Length = text_size::RULE_TITLE.times(0.35);
}

/// Dark stroke around HUD status text. The reference outlines its status
/// glyphs; panel titles straddle the top rule over the scene and names sit on
/// a translucent fill, so the stroke keeps them readable over bright scenes
/// (kuluu-next-q7y.2).
pub const OUTLINE_STROKE: Color = Color::srgb(0.04, 0.04, 0.10);
/// Stroke copies: a solid 1 px ring in eight directions.
pub const OUTLINE_OFFSETS: [(f32, f32); 8] = [
    (-1.0, 0.0),
    (1.0, 0.0),
    (0.0, -1.0),
    (0.0, 1.0),
    (-1.0, -1.0),
    (1.0, -1.0),
    (-1.0, 1.0),
    (1.0, 1.0),
];

/// Dark copy of outlined text, drawn under it at a 1 px offset.
/// `sync_title_strokes` keeps its text equal to the main text's.
#[derive(Component)]
pub struct OutlineStroke;

/// Main text of [`spawn_outlined_smooth`]: its layers stay smoothed whatever the text.
#[derive(Component)]
pub struct SmoothOutline;

/// The stroke copies overlap, so this gives an edge of about half black.
const SMOOTH_STROKE_ALPHA: f32 = 0.35;

/// Spawns outlined text: `container` takes part in layout, eight absolute
/// stroke copies draw first, and the main text carries `main`.
/// Rasterize both layers without smoothing so small status glyphs retain
/// opaque edges against their outline (kuluu-next-cwp).
pub fn spawn_outlined(
    parent: &mut ChildSpawnerCommands,
    container: Node,
    main: impl Bundle,
    text: &str,
    size: impl Into<FontSize>,
    color: Color,
) {
    spawn_outlined_spaced(
        parent,
        container,
        main,
        text,
        size.into(),
        color,
        OutlineSpacing::default(),
    );
}

/// [`spawn_outlined`] for digits of about 10 px, whose thin strokes break up with hard edges:
/// every layer is smoothed, and the ring is lighter than [`OUTLINE_STROKE`].
pub fn spawn_outlined_smooth(
    parent: &mut ChildSpawnerCommands,
    container: Node,
    main: impl Bundle,
    text: &str,
    size: impl Into<FontSize>,
    color: Color,
) {
    spawn_outlined_spaced(
        parent,
        container,
        (main, SmoothOutline),
        text,
        size.into(),
        color,
        OutlineSpacing {
            smooth: true,
            ..default()
        },
    );
}

/// [`spawn_outlined`] with `tracking_px` of letter spacing on every layer.
pub fn spawn_outlined_tracked(
    parent: &mut ChildSpawnerCommands,
    container: Node,
    main: impl Bundle,
    text: &str,
    size: impl Into<FontSize>,
    color: Color,
    tracking_px: f32,
) {
    spawn_outlined_spaced(
        parent,
        container,
        main,
        text,
        size.into(),
        color,
        OutlineSpacing {
            letter_spacing: LetterSpacing::Px(tracking_px),
            ..default()
        },
    );
}

/// [`spawn_outlined`] with the letter spacing of every layer.
fn spawn_outlined_spaced(
    parent: &mut ChildSpawnerCommands,
    container: Node,
    main: impl Bundle,
    text: &str,
    size: FontSize,
    color: Color,
    spacing: OutlineSpacing,
) {
    let hug = places_content_off_origin(&container);
    parent.spawn(container).with_children(|outer| {
        let layers = |outlined: &mut ChildSpawnerCommands| {
            spawn_outline_layers(outlined, main, text, size, color, None, spacing);
        };
        if hug {
            outer.spawn(Node::default()).with_children(layers);
        } else {
            layers(outer);
        }
    });
}

/// The stroke copies are absolute and measure from the container's corner, so
/// a container that aligns or pads its text needs a text-sized node around the
/// layers for them to follow.
fn places_content_off_origin(container: &Node) -> bool {
    !matches!(
        container.justify_content,
        JustifyContent::Default | JustifyContent::Start | JustifyContent::FlexStart
    ) || matches!(
        container.align_items,
        AlignItems::Center | AlignItems::End | AlignItems::FlexEnd
    ) || container.padding != Node::default().padding
}

/// Wraps outlined text to the parent's content width, including unbroken words.
/// All layers share bounds. Keep the container height automatic for vertical growth.
pub fn spawn_outlined_wrapped(
    parent: &mut ChildSpawnerCommands,
    container: Node,
    main: impl Bundle,
    text: &str,
    size: impl Into<FontSize>,
    color: Color,
) {
    spawn_outlined_wrapped_with_line_height(
        parent,
        container,
        main,
        text,
        size,
        color,
        LineHeight::default(),
    );
}

/// Uses the same line height for foreground and outline layers.
pub fn spawn_outlined_wrapped_with_line_height(
    parent: &mut ChildSpawnerCommands,
    mut container: Node,
    main: impl Bundle,
    text: &str,
    size: impl Into<FontSize>,
    color: Color,
    line_height: LineHeight,
) {
    let size = size.into();
    container.width = Val::Percent(100.0);
    container.min_width = Val::Px(0.0);
    container.max_width = Val::Percent(100.0);
    parent.spawn(container).with_children(|outer| {
        outer.spawn(bounded_text_node()).with_children(|outlined| {
            spawn_outline_layers(
                outlined,
                main,
                text,
                size,
                color,
                Some(line_height),
                OutlineSpacing::default(),
            );
        });
    });
}

/// [`spawn_outlined`] with text that wraps to `container`'s width, at a set line height. Later
/// lines hang `indent` logical pixels in from the first. The layers are direct children of
/// `container`, so its automatic width has to be bounded by the parent.
pub fn spawn_outlined_hanging(
    parent: &mut ChildSpawnerCommands,
    container: Node,
    main: impl Bundle,
    text: &str,
    size: impl Into<FontSize>,
    color: Color,
    (line_height, indent): (LineHeight, f32),
) {
    let size = size.into();
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            min_width: Val::ZERO,
            max_width: Val::Percent(100.0),
            flex_shrink: 1.0,
            ..container
        })
        .with_children(|outlined| {
            spawn_outline_layers(
                outlined,
                main,
                text,
                size,
                color,
                Some(line_height),
                OutlineSpacing {
                    continuation_indent: indent,
                    ..default()
                },
            );
        });
}

/// Scopes the name and all outline layers for entity typography.
pub fn spawn_outlined_entity_name(
    parent: &mut ChildSpawnerCommands,
    mut container: Node,
    main: impl Bundle,
    text: &str,
    size: impl Into<FontSize>,
    color: Color,
    line_height: LineHeight,
) {
    let size = size.into();
    container.width = Val::Percent(100.0);
    container.min_width = Val::Px(0.0);
    container.max_width = Val::Percent(100.0);
    parent.spawn(container).with_children(|outer| {
        outer
            .spawn((
                bounded_text_node(),
                crate::entity_typography::EntityNameScope,
            ))
            .with_children(|outlined| {
                spawn_outline_layers(
                    outlined,
                    main,
                    text,
                    size,
                    color,
                    Some(line_height),
                    OutlineSpacing {
                        letter_spacing: LetterSpacing::Px(0.4),
                        continuation_indent: 4.0,
                        ..default()
                    },
                );
            });
    });
}

fn bounded_text_node() -> Node {
    Node {
        width: Val::Percent(100.0),
        min_width: Val::Px(0.0),
        max_width: Val::Percent(100.0),
        flex_shrink: 1.0,
        ..default()
    }
}

#[derive(Default)]
struct OutlineSpacing {
    letter_spacing: LetterSpacing,
    continuation_indent: f32,
    smooth: bool,
}

/// Outlined text has hard edges unless `smooth` asks otherwise. An underscore at these sizes is
/// about half a pixel thick and would vanish, so text that holds one is smoothed.
fn outlined_smoothing(text: &str, smooth: bool) -> bevy::text::FontSmoothing {
    if smooth || text.contains('_') {
        bevy::text::FontSmoothing::AntiAliased
    } else {
        bevy::text::FontSmoothing::None
    }
}

fn spawn_outline_layers(
    outlined: &mut ChildSpawnerCommands,
    main: impl Bundle,
    text: &str,
    size: FontSize,
    color: Color,
    line_height: Option<LineHeight>,
    spacing: OutlineSpacing,
) {
    let letter_spacing = spacing.letter_spacing;
    let indent = spacing.continuation_indent;
    let smoothing = outlined_smoothing(text, spacing.smooth);
    let stroke_color = if spacing.smooth {
        OUTLINE_STROKE.with_alpha(SMOOTH_STROKE_ALPHA)
    } else {
        OUTLINE_STROKE
    };
    let wrap = line_height.is_some();
    let line_height = line_height.unwrap_or_default();
    let layout = if wrap {
        TextLayout::linebreak(bevy::text::LineBreak::WordOrCharacter)
    } else {
        TextLayout::no_wrap()
    };
    for (dx, dy) in OUTLINE_OFFSETS {
        let mut stroke = outlined.spawn((
            OutlineStroke,
            line_height,
            letter_spacing,
            Text::new(text),
            text_font(size).with_font_smoothing(smoothing),
            TextColor(stroke_color),
            layout,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(dx),
                right: if wrap { Val::Px(-dx) } else { Val::Auto },
                top: Val::Px(dy),
                padding: UiRect::right(Val::Px(indent)),
                ..default()
            },
        ));
        if indent > 0.0 {
            stroke.insert(crate::entity_typography::ContinuationLineIndent(indent));
        }
    }
    let mut foreground = outlined.spawn((
        main,
        line_height,
        letter_spacing,
        Text::new(text),
        text_font(size).with_font_smoothing(smoothing),
        TextColor(color),
        layout,
    ));
    if wrap {
        let mut node = bounded_text_node();
        node.padding.right = Val::Px(indent);
        foreground.insert(node);
    }
    if indent > 0.0 {
        foreground.insert(crate::entity_typography::ContinuationLineIndent(indent));
    }
}

/// The text of a panel title. The typography provider gives it the menu face.
#[derive(Component)]
pub struct PanelTitle;

/// Spawns an outlined panel title, for example in a `chrome::spawn_title_row`.
pub fn spawn_title(holder: &mut ChildSpawnerCommands, marker: impl Bundle, text: &str) {
    spawn_outlined_spaced(
        holder,
        Node::default(),
        (marker, PanelTitle),
        text,
        text_size::RULE_TITLE.into(),
        theme::TEXT,
        OutlineSpacing {
            letter_spacing: LetterSpacing::Px(text_size::RULE_TITLE_TRACKING_PX),
            ..default()
        },
    );
}

/// Copies outlined text to its stroke siblings when it changes, and picks the smoothing of all
/// layers again, because a label can spawn empty and take a name with an underscore later.
pub fn sync_title_strokes(
    mut titles: Query<
        (&Text, &mut TextFont, &ChildOf, Has<SmoothOutline>),
        (Changed<Text>, Without<OutlineStroke>),
    >,
    children: Query<&Children>,
    mut strokes: Query<(&mut Text, &mut TextFont), With<OutlineStroke>>,
) {
    for (text, mut font, parent, smooth) in &mut titles {
        let smoothing = outlined_smoothing(&text.0, smooth);
        let Ok(siblings) = children.get(parent.parent()) else {
            continue;
        };
        for sibling in siblings.iter() {
            let Ok((mut stroke, mut stroke_font)) = strokes.get_mut(sibling) else {
                continue;
            };
            if stroke.0 != text.0 {
                stroke.0 = text.0.clone();
            }
            if stroke_font.font_smoothing != smoothing {
                stroke_font.font_smoothing = smoothing;
            }
            if font.font_smoothing != smoothing {
                font.font_smoothing = smoothing;
            }
        }
    }
}

/// Glyph advance of the HUD font (Bevy's default monospaced face), in ems.
/// Width budgets for truncated labels use it.
pub const MONO_ADVANCE_EM: f32 = 0.6;

/// Reference status-bar colours at 1:1 UI pixels (docs/hud-reference-baseline.md).
/// The gauge art that uses them is in [`kuluu_render_windows::hud::gauge`]. The HP fill stays
/// one colour at every HP level; the HP value text carries the level.
pub mod bar {
    use bevy::prelude::Color;

    pub const HP_FILL: Color = Color::srgb_u8(255, 155, 155);
    /// Dark track of the status sidebar's EXP bar.
    pub const MP_TRACK: Color = Color::srgb_u8(65, 66, 99);

    /// Reference HP gauge rows (8 rows, top highlight to light edge), the
    /// same on the Solo and Target panels.
    pub const HP_FILL_ROWS: [[u8; 3]; 8] = [
        [116, 129, 161],
        [178, 126, 128],
        [255, 160, 160],
        [255, 157, 157],
        [255, 155, 155],
        [255, 150, 152],
        [208, 145, 149],
        [132, 141, 181],
    ];
    pub const HP_TRACK_ROWS: [[u8; 3]; 8] = [
        [121, 137, 167],
        [102, 119, 157],
        [102, 119, 158],
        [130, 139, 173],
        [132, 139, 175],
        [119, 118, 163],
        [84, 94, 143],
        [99, 116, 159],
    ];

    /// Hard-stop vertical gradient with one band per row.
    pub fn row_bands(rows: &[[u8; 3]]) -> bevy::ui::BackgroundGradient {
        row_bands_with_opacity(rows, 1.0)
    }

    /// [`row_bands`] with one opacity for every row, for a layer that fades
    /// over the layer below it.
    pub fn row_bands_with_opacity(rows: &[[u8; 3]], opacity: f32) -> bevy::ui::BackgroundGradient {
        use bevy::ui::{ColorStop, LinearGradient};
        let n = rows.len() as f32;
        let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        let stops = rows
            .iter()
            .enumerate()
            .flat_map(|(i, [r, g, b])| {
                let color = Color::srgba_u8(*r, *g, *b, alpha);
                [
                    ColorStop::percent(color, i as f32 / n * 100.0),
                    ColorStop::percent(color, (i + 1) as f32 / n * 100.0),
                ]
            })
            .collect();
        LinearGradient::to_bottom(stops).into()
    }

    pub fn rgb([r, g, b]: [u8; 3]) -> Color {
        Color::srgb_u8(r, g, b)
    }

    /// Fills and label colours of the HP, MP and TP panel that shows while
    /// the character is engaged. Each row has its own colour class in the
    /// reference: pink, orange and blue fills behind pink, yellow and blue
    /// labels. The HP fill is [`HP_FILL`].
    pub mod vitals {
        pub const MP_FILL: [u8; 3] = [255, 195, 154];
        /// TP below 1000, and the pulsing base from 1000 to 1999.
        pub const TP_LOW: [u8; 3] = [126, 162, 237];
        /// The layer that grows from 1000 TP and pulses from 2000. Derived
        /// from [`TP_LOW`] with the green and blue parts exchanged, as the
        /// reference tints exchange them; not sampled from a reference frame.
        pub const TP_MIDDLE: [u8; 3] = [126, 202, 197];
        /// The layer that grows from 2000 TP and pulses at 3000. Bright
        /// phase measured as lavender in the paired reference frames.
        pub const TP_HIGH: [u8; 3] = [185, 181, 255];
        /// Steady full bar at exactly 1000 TP: bright cyan, not pulsing.
        pub const TP_FULL_1000: [u8; 3] = [142, 255, 255];
        /// Steady full bar at exactly 2000 TP: pale cyan-white, not pulsing.
        pub const TP_FULL_2000: [u8; 3] = [185, 255, 255];

        pub const HP_LABEL: [u8; 3] = [224, 140, 150];
        pub const MP_LABEL: [u8; 3] = [214, 208, 130];
        pub const TP_LABEL: [u8; 3] = [140, 140, 228];
    }

    /// The reference "white" HP value is a light gray.
    pub const VALUE_WHITE: Color = Color::srgb_u8(224, 224, 224);

    /// HP value color by HP percent, as the reference steps it: white from
    /// 75, yellow from 50, orange from 25, red below. Observed on a party
    /// member at exactly 75, 50 and 25 percent.
    pub fn hp_value_color(pct: u8) -> Color {
        match pct {
            75..=u8::MAX => VALUE_WHITE,
            50..=74 => Color::srgb_u8(230, 220, 120),
            25..=49 => Color::srgb_u8(230, 176, 121),
            _ => Color::srgb_u8(238, 126, 127),
        }
    }
}

/// Shared HUD text roles, sized to reference glyph heights at 1:1 UI pixels
/// (docs/hud-reference-baseline.md, kuluu-next-q7y.5). Panels use these roles
/// instead of picking sizes independently. The bundled faces have capitals of
/// 0.73 em, so a role is its reference cap height over 0.73
/// (docs/ui-size-alignment-paired-implement-084c-w87-20261224.json).
pub mod text_size {
    use super::Length;

    /// Headings and captions inside a panel.
    pub const TITLE: Length = Length::points(11.0);
    /// Panel titles on the top rule ("Solo", "Target", "Help"). The reference
    /// draws them with capitals near 6.5 pixels, so that the first row clears
    /// them.
    pub const RULE_TITLE: Length = Length::points(9.0);
    /// Letter spacing, in logical pixels, of [`RULE_TITLE`] text. It holds
    /// "Commands" near the reference's 58 pixel width.
    pub const RULE_TITLE_TRACKING_PX: f32 = 1.1;
    /// Character names in status panels.
    pub const NAME: Length = Length::points(13.0);
    /// HP, MP, and TP values.
    pub const VALUE: Length = Length::points(12.0);
    /// Secondary labels and readouts.
    pub const SMALL: Length = Length::points(9.0);
    /// Chat log and chat input lines (16 point reference pitch).
    pub const BODY: Length = Length::points(15.0);
    /// Names and values of item list rows.
    pub const LIST: Length = Length::points(15.0);
    /// The lettering of the lobby's small pills: a notice's OK, the "Options"
    /// window rows and the title Config choices. Sized from the reference's
    /// File Slot and OK pills
    /// (docs/lobby-stage4-kuluu-check-implement-084c-w447-20261225.json).
    pub const PILL: Length = Length::points(13.0);
    /// The help bar's name and hint.
    pub const HELP: Length = Length::points(15.0);
    /// Letter spacing, in logical pixels, of [`LIST`] text. It holds its advance
    /// near the reference's narrower proportional lettering.
    pub const NARROW_TRACKING_PX: f32 = -0.6;
    /// The smallest size an item card shrinks to so an authored description line stays on one
    /// row.
    pub const LIST_FIT_MIN: Length = Length::points(12.5);
    /// Letter spacing, in logical pixels, of a list row in the proportional list face at [`LIST`]
    /// size: Config page and colour lists, Currencies, phrase picker and spell or attachment
    /// lists.
    pub const LIST_ROW_TRACKING_PX: f32 = 0.3;
    /// Letter spacing, in logical pixels, of running text in the proportional list face: log
    /// lines, the chat composer, the help bar hint and unboxed event messages. Predicted from the face's advances,
    /// prose lines lay out at 0.95 to 1.04 of the reference; banner lines of `=` and `<` read
    /// 1.08 to 1.09.
    pub const PROSE_TRACKING_PX: f32 = 0.2;
    /// Letter spacing, in logical pixels, of an item row's name and value, which the
    /// proportional list face draws at [`LIST`] size.
    pub const ITEM_TRACKING_PX: f32 = 0.1;
    /// Letter spacing, in logical pixels, of a Config form label in the menu face.
    pub const FORM_TRACKING_PX: f32 = 1.1;
    /// Letter spacing, in logical pixels, of the old monospace composer's [`BODY`] text, whose
    /// cell matched the reference chat cell.
    const CHAT_CELL_TRACKING_PX: f32 = -0.7;
    /// The reference chat cell. Log continuation lines indent by two of them, and the phrase
    /// list starts three of them into the composer.
    pub const CHAT_CELL_PX: f32 = BODY.pt() * super::MONO_ADVANCE_EM + CHAT_CELL_TRACKING_PX;
}

/// The software keyboard window, measured from the reference frame
/// (docs/software-keyboard-window-observations-20261224.json).
pub mod software_keyboard {
    use bevy::prelude::Color;

    use super::Length;

    /// From the last key column to the frame's outer right edge. The record
    /// places the keys from the window's origin and holds no far edge.
    pub const END: Length = Length::points(21.0);
    /// From the last key row to the frame's outer bottom edge.
    pub const FOOT: Length = Length::points(3.0);
    /// The top rule right of the title, which puts the title's end 32 points
    /// inside the frame, after the shared gap between title and rule.
    pub const TITLE_TAIL: Length = Length::points(27.0);

    /// Body colours of the round keys, sampled from the same frame.
    pub const KEY: Color = Color::srgb_u8(121, 124, 170);
    pub const KEY_EDIT: Color = Color::srgb_u8(160, 132, 140);
    pub const KEY_MODE: Color = Color::srgb_u8(138, 188, 148);
    pub const KEY_DIM: Color = Color::srgb_u8(58, 38, 20);
    pub const KEY_DIM_INK: Color = Color::srgb_u8(112, 76, 40);
}

/// Our "blue" window theme: a translucent navy frame with a light steel-blue
/// edge, pale-blue title text, near-white body text, and a golden cursor
/// highlight on the focused row/slot. These are deliberate tunings (unverified lead: reference
/// ships no palette file to scrape), named here per no-magic-numbers.
pub mod theme {
    use bevy::color::palettes::css;
    use bevy::prelude::Color;

    /// Shield fills of the Conflict scoreboard crests: the three nations, then
    /// the Wyverns, the Griffons and the third Brenner column.
    pub const CONFLICT_CRESTS: [Color; 6] = [
        Color::srgb_u8(191, 41, 41),
        Color::srgb_u8(51, 92, 209),
        Color::srgb_u8(51, 153, 61),
        Color::srgb_u8(41, 133, 204),
        Color::srgb_u8(107, 158, 51),
        Color::srgb_u8(128, 76, 168),
    ];
    pub const CONFLICT_EMBLEM_INK: Color = Color::srgb_u8(245, 240, 219);
    pub const CONFLICT_MATCH_MARK: Color = Color::srgb_u8(245, 204, 76);
    pub const CONFLICT_FLAME_LIT: Color = Color::srgb_u8(222, 48, 36);
    pub const CONFLICT_FLAME_DARK: Color = Color::srgb_u8(92, 60, 76);
    pub const CONFLICT_PETRA: Color = Color::srgb_u8(226, 214, 196);
    pub const CONFLICT_GATE_BREACH: Color = Color::srgb_u8(214, 172, 56);
    /// The Base rows of the Ballista match HUD: the team labels, the two bar
    /// fills, their empty track, the two sides of the share gauge and the
    /// weapon and creature icons.
    pub const BALLISTA_BLUE_LABEL: Color = Color::srgb_u8(122, 170, 255);
    pub const BALLISTA_RED_LABEL: Color = Color::srgb_u8(255, 112, 148);
    pub const BALLISTA_PERCENT_FILL: Color = Color::srgb_u8(250, 160, 168);
    pub const BALLISTA_SECOND_FILL: Color = Color::srgb_u8(190, 232, 160);
    pub const BALLISTA_TRACK: Color = Color::srgb_u8(96, 112, 96);
    pub const BALLISTA_SHARE_BLUE: Color = Color::srgb_u8(74, 104, 188);
    pub const BALLISTA_SHARE_RED: Color = Color::srgb_u8(236, 92, 92);
    pub const BALLISTA_ICON: Color = Color::srgb_u8(198, 190, 180);
    /// The arrows of the Conquest influence tiers, from Minimal to Dominant.
    pub const INFLUENCE_TIER_ARROWS: [Color; 4] = [
        Color::srgb_u8(114, 120, 255),
        Color::srgb_u8(110, 160, 254),
        Color::srgb_u8(211, 191, 191),
        Color::srgb_u8(224, 150, 188),
    ];
    /// The Conquest influence bars: the leading side's track, the other
    /// tracks, their muted fill, and the leading side's dimmed name.
    pub const CONQUEST_LEADER_TRACK: Color = Color::srgb_u8(122, 138, 159);
    pub const CONQUEST_TRACK: Color = Color::srgb_u8(64, 62, 92);
    pub const CONQUEST_TRAILING_FILL: Color = Color::srgb_u8(140, 80, 112);
    pub const CONQUEST_LEADER_NAME: Color = Color::srgb_u8(146, 143, 151);
    /// The reference draws each Region Info map sheet at a fixed two thirds of its stored
    /// brightness, the same outdoors and in a Mog House; the markers and text keep theirs
    /// (docs/paired-readings-implement-d433-w229-20261227.json). An even grey drew the blue
    /// a tenth too dark (docs/stage39-kuluu-check-a-implement-d433-w237-20261227.json).
    pub const REGION_SHEET_TINT: Color = Color::srgb_u8(173, 175, 187);
    /// The dark red emblem and grey-blue square of the beastmen's crest on the
    /// Region Info maps.
    pub const BEASTMEN_INK: Color = Color::srgb_u8(118, 14, 30);
    pub const BEASTMEN_FACE: Color = Color::srgb_u8(110, 116, 130);

    /// The name of a recruitment listing of the linkshell in slot 1.
    pub const WORN_LISTING_NAME: Color = Color::srgb_u8(169, 249, 197);

    /// The countdown digits under a status icon: the reference draws them just under white.
    pub const STATUS_COUNTDOWN: Color = Color::srgb_u8(236, 236, 236);

    /// The roster name of a character that must be renamed.
    pub const ROSTER_RENAME_NAME: Color = Color::Srgba(css::YELLOW);
    /// The race change mark left of a roster name.
    pub const ROSTER_RACE_CHANGE_MARK: Color = Color::Srgba(css::GOLD);
    pub const FRAME_BG: Color = Color::srgba(0.05, 0.07, 0.16, 0.88);
    /// Grey plate and dark lettering of the chat composer label tab.
    pub const CHAT_TAB_FILL: Color = Color::Srgba(css::DARK_GRAY);
    pub const CHAT_TAB_TEXT: Color = Color::Srgba(css::BLACK);
    /// A phrase token in the chat draft, and the phrase picker's preview of
    /// the entry under its cursor (kuluu-next-3l5b).
    pub const CHAT_DRAFT_PHRASE: Color = Color::Srgba(css::LIGHT_SKY_BLUE);
    pub const CHAT_DRAFT_PREVIEW: Color = Color::Srgba(css::LIMEGREEN);
    /// The pink text of a list's cursor row where the reference draws no focus bar, sampled
    /// from its Key Items, Emote List, Quests and Magic lists.
    pub const CURSOR_ROW_TEXT: Color = Color::srgb_u8(255, 126, 186);
    /// A question the chat line asks, such as "Friend's Name:".
    pub const CHAT_PROMPT: Color = Color::srgb_u8(147, 206, 255);
    // Opaque FRAME_BG for map surfaces only: a translucent backing behind the
    // minimap/map image shimmers where the map texture is transparent, because
    // the alpha composites over the live moving 3D scene as the player walks
    // (kuluu-bi1s.1). Opaque backing = static fill, no edge flash.
    pub const MAP_BACKING: Color = Color::srgb(0.05, 0.07, 0.16);
    /// Opaque FRAME_BG for any panel that must hide the rows it overlaps.
    pub const OPAQUE_FRAME_BG: Color = MAP_BACKING;
    pub const FRAME_EDGE: Color = Color::srgb(0.60, 0.69, 0.85);
    /// The unfilled track and the thumb of a list scroll bar, sampled from the
    /// reference's RoE, item, equipment set and Config lists
    /// (docs/roe-quests-stage2-kuluu-check-implement-084c-w427-20261225.json,
    /// kuluu-next-zqlo.31.135).
    pub const SCROLL_TRACK: Color = Color::srgb_u8(118, 114, 166);
    pub const SCROLL_THUMB: Color = Color::srgb_u8(255, 222, 228);
    /// The lobby's pill buttons, sampled from the reference: a blue-violet
    /// pill, an orange one with gold lettering on the cursor
    /// (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json).
    pub const PILL_FILL: Color = Color::srgb_u8(112, 112, 164);
    pub const PILL_CURSOR_FILL: Color = Color::srgb_u8(134, 84, 52);
    pub const PILL_CURSOR_TEXT: Color = Color::srgb_u8(255, 204, 100);
    /// The line under the chosen title Config pill, sampled from the reference.
    pub const CHOSEN_MARK: Color = Color::srgb_u8(238, 28, 64);
    /// Channel tabs of the full-screen log, sampled from the reference: light
    /// cells with dark labels, and an orange selected cell.
    pub const LOG_TAB_FILL: Color = Color::srgb_u8(148, 149, 161);
    pub const LOG_TAB_TEXT: Color = Color::srgb_u8(60, 62, 72);
    pub const LOG_TAB_SELECTED_FILL: Color = Color::srgb_u8(143, 89, 18);
    pub const LOG_TAB_SELECTED_TEXT: Color = Color::srgb_u8(47, 0, 0);
    /// The dark corner above a channel tab's angled edge, sampled from the
    /// reference.
    pub const LOG_TAB_NOTCH: Color = Color::srgb_u8(6, 6, 7);
    /// The R, G and B letters beside colour sliders, sampled from the
    /// reference's font colour editor.
    pub const CHANNEL_LETTERS: [Color; 3] = [
        Color::srgb_u8(157, 69, 38),
        Color::srgb_u8(106, 155, 114),
        Color::srgb_u8(108, 106, 167),
    ];
    /// The line between two channel tabs, sampled from the reference.
    pub const LOG_TAB_SEAM: Color = Color::srgb_u8(121, 120, 131);
    /// The rule under the speaker panel's pinned rows, sampled from the reference.
    pub const LOG_DIVIDER: Color = Color::srgb_u8(189, 181, 229);
    /// Search result names of the player and of the player's party, sampled from the reference
    /// result window.
    pub const SEARCH_SELF_NAME: Color = Color::srgb_u8(255, 255, 194);
    pub const SEARCH_PARTY_NAME: Color = Color::srgb_u8(195, 255, 255);
    /// The fill of the "?" mark on a hidden player, and the edge of every row mark.
    pub const SEARCH_HIDDEN_MARK: Color = CURSOR_BG;
    /// Search result mark fills of a seeking player, an auto-party player and an away player.
    pub const SEARCH_SEEK_MARK: Color = Color::srgb_u8(72, 156, 60);
    pub const SEARCH_AUTO_PARTY_MARK: Color = Color::srgb_u8(196, 92, 40);
    pub const SEARCH_AWAY_MARK: Color = Color::srgb_u8(84, 164, 220);
    /// Window titles and panel headings. The reference draws them with no tint.
    pub const TITLE: Color = Color::WHITE;
    /// The name of a list row that something further acts on: a row whose child step is open, a
    /// row Manual move picked, or a lot already cast.
    pub const PICKED_NAME: Color = Color::srgb_u8(255, 140, 102);
    /// The name of a list row whose item is in a synthesis cell.
    pub const SYNTH_PLACED_NAME: Color = Color::srgb_u8(255, 172, 116);
    /// The name of a list row whose item is in a trade cell, pinker than the synthesis one.
    pub const TRADE_PLACED_NAME: Color = Color::srgb_u8(255, 168, 150);
    /// The pet's name over its gauge, sampled from the reference pet box.
    pub const PET_NAME: Color = Color::srgb_u8(194, 255, 255);
    /// The disc of an unfocused Online Status choice, sampled from the reference chooser.
    pub const STATUS_DISC: Color = Color::srgb_u8(241, 255, 255);
    /// The Chevron mark and its star on the Check window, sampled from the reference.
    pub const CHECK_CHEVRON_MARK: Color = Color::srgb_u8(200, 178, 177);
    pub const CHECK_STAR_MARK: Color = Color::srgb_u8(212, 180, 77);
    /// An objective detail title, outside the Records of Eminence log and in
    /// it, from the reference detail frames
    /// (docs/question-roe-stage4-kuluu-check-implement-084c-w448-20261225.json).
    pub const DETAIL_TITLE: Color = Color::WHITE;
    pub const DETAIL_TITLE_IN_LOG: Color = Color::srgb_u8(208, 255, 212);
    pub const TEXT: Color = Color::srgb(0.91, 0.92, 0.95);
    /// Text in the proportional list face: row names, description cards, menu rows and the
    /// help bar. The reference draws it untinted; its smaller panel figures read as [`TEXT`].
    pub const LIST_TEXT: Color = Color::WHITE;
    /// The small mark of a Records of Eminence record that is completed or
    /// claimable: the mean of the reference's shaded dot
    /// (docs/roe-raise-reset-stage6-kuluu-check-implement-084c-w472-20261225.json).
    pub const ROE_DOT: Color = Color::srgb_u8(140, 146, 94);
    /// The name of a placed furnishing in the Layout list
    /// (docs/mog-layout-wall-outline-list-colour-reference-implement-084c-w315-20261224.json).
    pub const PLACED_FURNISHING_TEXT: Color = Color::srgb_u8(176, 242, 205);
    /// The paler shade of [`PLACED_FURNISHING_TEXT`] under the cursor.
    pub const PLACED_FURNISHING_CURSOR_TEXT: Color = Color::srgb_u8(214, 234, 214);
    /// A pill button's label ink. The reference draws it pure white
    /// (docs/ui-pill-label-ink-20261224.json).
    pub const PILL_TEXT: Color = Color::WHITE;
    /// The soft dark edge below and right of a pill label, in place of the
    /// full outline ring of other rows (same record).
    pub const PILL_SHADOW: Color = Color::srgba_u8(10, 10, 26, 115);
    /// The purple city label of the reference Conquest and Campaign maps.
    pub const CITY_LABEL: Color = Color::srgb_u8(180, 164, 255);
    /// The pink beastman stronghold names of the reference Campaign map.
    pub const STRONGHOLD_LABEL: Color = Color::srgb_u8(255, 156, 255);
    /// The gold front names of the same map, sampled from the reference Campaign map.
    pub const FRONT_LABEL: Color = Color::srgb_u8(190, 158, 66);
    /// The pale-blue item usage line, sampled from the reference Erudite
    /// reward card frame.
    pub const TIMER: Color = Color::srgb_u8(166, 255, 255);
    /// The item usage line with no charge left:
    /// docs/countdown-palette-charge-line-placements-paired-implement-d433-w159-20261226.json.
    pub const TIMER_EMPTY: Color = Color::srgb_u8(255, 166, 143);
    /// The extdata summary of an item whose rank is at its cap
    /// (docs/extdata-rain-venture-paired-implement-084c-w673-20261226.json).
    pub const RANK_CAP: Color = Color::srgb_u8(175, 255, 255);
    /// The Wide Scan tracking arrow on the compass rim.
    pub const TRACK_ARROW: Color = Color::Srgba(css::DEEP_SKY_BLUE);
    /// The in-range sub-target arrow: the reference's blue-violet, hue about 247 degrees
    /// (docs/target-expressions-and-font-colour-paired-observations-implement-0e8f-w68-20261224.json).
    pub const SUB_TARGET_ARROW: Color = Color::srgb_u8(110, 98, 200);
    /// A sub-target mark at the pending command's range.
    pub const SUB_TARGET_LIMIT: Color = Color::srgb_u8(208, 196, 72);
    /// The blue-violet label of a greyed pill row, such as Synthesis on the
    /// Root menu in monster form:
    /// docs/disabled-row-text-paired-survey-b64a-w138-20261228.json.
    pub const DISABLED_PILL_TEXT: Color = Color::srgb_u8(192, 195, 255);
    /// The darker label of a greyed list row on a window panel, such as a spell
    /// out of level. One alpha of [`DISABLED_PILL_TEXT`] does not give both
    /// readings, so the two are separate (same record).
    pub const DISABLED_LIST_TEXT: Color = Color::srgb_u8(154, 153, 195);
    pub const MUTED: Color = Color::srgb(0.58, 0.63, 0.74);
    /// A storage row whose furnishing stands on the other floor of the Mog
    /// House: the white of a list row under the reference's dim red.
    pub const OTHER_FLOOR_TEXT: Color = Color::srgb_u8(191, 64, 64);
    /// Neutral grey of the reference status EXP and NEXT Level lines, about (111, 111, 115).
    pub const NEUTRAL_GREY: Color = Color::srgb_u8(111, 111, 115);
    /// The reference's blue for a highlighted line of a status panel, such as
    /// the Level line, sampled at 1:1 UI pixels.
    pub const PANEL_HIGHLIGHT: Color = Color::Srgba(bevy::color::Srgba {
        red: 61.0 / 255.0,
        green: 153.0 / 255.0,
        blue: 203.0 / 255.0,
        alpha: 1.0,
    });
    /// Highlight magenta of `{SetColor:5}` runs: the reference draws the
    /// Ancestry Moogle "Selected" marker and Keturah's "new" and "original"
    /// keywords at about RGB 255,79,255.
    pub const TEXT_HIGHLIGHT: Color = Color::srgb_u8(255, 79, 255);
    pub const COIN_HIGHLIGHT: Color = Color::Srgba(css::KHAKI);
    pub const COIN_FACE: Color = Color::Srgba(css::GOLD);
    pub const COIN_EDGE: Color = Color::Srgba(css::DARK_GOLDENROD);
    /// Objective time-limit text at zero: reference colour 0x60 of a full 0x80.
    pub const OBJECTIVE_EXPIRED: Color = Color::srgb_u8(191, 191, 191);
    /// Objective time-limit text below its warning threshold: reference
    /// colour (0x80, 0x40, 0x40) of a full 0x80.
    pub const OBJECTIVE_WARNING: Color = Color::srgb_u8(255, 128, 128);
    /// Light and dark of the owned scoreboard emblems.
    pub const MARCHLAND_EMBLEM: [Color; 2] =
        [Color::srgb_u8(217, 184, 133), Color::srgb_u8(120, 89, 56)];
    pub const STRONGHOLD_EMBLEM: [Color; 2] =
        [Color::srgb_u8(217, 77, 71), Color::srgb_u8(107, 26, 26)];
    pub const CURSOR: Color = Color::srgb(1.0, 0.84, 0.36);
    /// The red mark of a party row Rearrange picked first.
    pub const PICK_MARK: Color = Color::srgb_u8(222, 48, 36);
    /// The edge, tint and label of the equipment slot under the cursor, from the
    /// reference Equipment window.
    pub const EQUIP_CURSOR: Color = Color::srgb_u8(255, 133, 69);
    /// The Mog House Layout lines: the grid and other wall slots, a refused
    /// footprint, a free cell or the slot under the cursor, and a cell of a
    /// surface that takes the furnishing being placed.
    pub const LAYOUT_GRID: Color = Color::srgb_u8(96, 96, 255);
    pub const LAYOUT_CELL: Color = Color::srgb_u8(96, 96, 96);
    pub const LAYOUT_FREE_CELL: Color = Color::srgb_u8(255, 128, 128);
    pub const LAYOUT_SURFACE_CELL: Color = Color::srgb_u8(96, 255, 96);
    /// The overhead target arrow's shaded and lit halves and its edge.
    pub const TARGET_ARROW_SHADE: Color = Color::Srgba(css::DARK_GOLDENROD);
    pub const TARGET_ARROW_LIGHT: Color = Color::Srgba(css::WHEAT);
    pub const TARGET_ARROW_EDGE: Color = Color::Srgba(css::SADDLE_BROWN);
    pub const CURSOR_BG: Color = Color::srgba(0.20, 0.28, 0.45, 0.65);
    pub const CELL_BG: Color = Color::srgba(0.10, 0.13, 0.24, 0.85);
    /// Violet tile behind a Blue Magic slot number.
    pub const SLOT_TILE: Color = Color::Srgba(css::DARK_SLATE_BLUE);
    pub const CELL_EDGE: Color = Color::srgb(0.32, 0.38, 0.52);
    pub const DANGER: Color = Color::srgb(0.95, 0.35, 0.35);
    pub const WARN: Color = Color::srgb(1.0, 0.82, 0.30);
    pub const GOOD: Color = Color::srgb(0.45, 0.90, 0.55);
    pub const FAINT: Color = Color::srgb(0.44, 0.48, 0.58);
    /// Health readout colours for full, mid and low health.
    pub const HEALTH_HIGH: Color = Color::srgb(0.30, 0.85, 0.30);
    pub const HEALTH_MID: Color = Color::srgb(0.95, 0.75, 0.20);
    pub const HEALTH_LOW: Color = Color::srgb(0.95, 0.20, 0.20);
    /// The network arrows by health band, as the reference draws them at
    /// 60-100, 30-59, 1-29 and 0 percent: reference backbuffer colours
    /// (docs/network-arrow-bands-paired-implement-084c-w526-20261225.json).
    pub const NETWORK_GOOD: Color = Color::srgb_u8(84, 167, 84);
    pub const NETWORK_FAIR: Color = Color::srgb_u8(157, 163, 80);
    pub const NETWORK_POOR: Color = Color::srgb_u8(157, 83, 80);
    pub const NETWORK_DOWN: Color = Color::srgb_u8(157, 83, 80);
    /// The breaks between the dashes the reference draws at 0 percent.
    pub const NETWORK_DOWN_GAP: Color = Color::srgb_u8(87, 43, 44);
    /// The crimson the reference draws over the poor band in the two phases
    /// with its notch at 2-3 and at 0-1 and 8-9 px from the tail. Each pair is
    /// the top and bottom of a vertical gradient
    /// (docs/network-arrow-bands-paired-implement-084c-w526-20261225.json).
    pub const NETWORK_CRIMSON_SHAFT: [Color; 2] =
        [Color::srgb_u8(166, 73, 84), Color::srgb_u8(166, 16, 84)];
    /// The crimson head on a bright tone phase.
    pub const NETWORK_CRIMSON_HEAD_BRIGHT: [Color; 2] =
        [Color::srgb_u8(190, 67, 96), Color::srgb_u8(157, 29, 80)];
    /// The crimson head on a dim tone phase.
    pub const NETWORK_CRIMSON_HEAD_DIM: [Color; 2] =
        [Color::srgb_u8(133, 48, 67), Color::srgb_u8(133, 33, 67)];
    /// The crimson notch.
    pub const NETWORK_CRIMSON_NOTCH: [Color; 2] =
        [Color::srgb_u8(95, 43, 48), Color::srgb_u8(78, 17, 40)];
    /// Fill behind the active numeric field (stack count, digit spinner).
    pub const FIELD_ACTIVE_BG: Color = Color::srgba(0.85, 0.25, 0.35, 0.85);
    /// Tint on an item icon whose delivery slot is already sent: opaque, at
    /// half the staged icon's brightness.
    pub const SENT_ICON_TINT: Color = Color::srgb(0.5, 0.5, 0.5);
    /// The mid tones of the two Search rows the reference sets apart, red for
    /// Monstrosity and olive for Edit Comment.
    pub const PILL_TINT_RED: Color = Color::srgb_u8(150, 62, 70);
    pub const PILL_TINT_OLIVE: Color = Color::srgb_u8(138, 142, 98);

    /// The lit tone of an element icon: the brightest ink that the reference
    /// draws for it (docs/element-icon-text-observations.json).
    pub fn element_icon_highlight(icon: crate::ui_font::ElementIcon) -> Color {
        use crate::ui_font::ElementIcon;
        match icon {
            ElementIcon::Fire => Color::srgb_u8(214, 211, 183),
            ElementIcon::Ice => Color::srgb_u8(155, 146, 222),
            ElementIcon::Wind => Color::srgb_u8(101, 172, 168),
            ElementIcon::Earth => Color::srgb_u8(211, 191, 133),
            ElementIcon::Lightning => Color::srgb_u8(213, 208, 221),
            ElementIcon::Water => Color::srgb_u8(155, 202, 209),
            ElementIcon::Light => Color::srgb_u8(214, 211, 221),
            ElementIcon::Dark => Color::srgb_u8(128, 77, 136),
        }
    }

    /// The tint of an element icon in game text. Each value sits between the
    /// median and the brightest ink that the reference draws for that icon
    /// (docs/element-icon-text-observations.json).
    pub fn element_icon(icon: crate::ui_font::ElementIcon) -> Color {
        use crate::ui_font::ElementIcon;
        match icon {
            ElementIcon::Fire => Color::srgb_u8(214, 120, 52),
            ElementIcon::Ice => Color::srgb_u8(140, 132, 220),
            ElementIcon::Wind => Color::srgb_u8(80, 160, 158),
            ElementIcon::Earth => Color::srgb_u8(170, 150, 70),
            ElementIcon::Lightning => Color::srgb_u8(140, 80, 210),
            ElementIcon::Water => Color::srgb_u8(110, 160, 190),
            ElementIcon::Light => Color::srgb_u8(200, 186, 205),
            ElementIcon::Dark => Color::srgb_u8(130, 70, 140),
        }
    }
}

/// The row prefix marking the cursor in every list menu — "> " on the selected
/// row, two spaces otherwise — so the items, main-menu, quick-action and
/// Commands lists all indent identically.
pub fn cursor_prefix(is_cursor: bool) -> &'static str {
    if is_cursor {
        "> "
    } else {
        "  "
    }
}

/// The HUD font at `size`: a [`Length`] of the scale, or logical pixels.
pub fn text_font(size: impl Into<FontSize>) -> TextFont {
    TextFont {
        font_size: size.into(),
        ..default()
    }
}

/// Empty text entity tagged with `marker`; a screen fills it each frame.
/// Callers chain `.insert(..)` for layout such as no-wrap or hidden display.
pub fn spawn_text<'a>(
    parent: &'a mut ChildSpawnerCommands,
    marker: impl Bundle,
    size: f32,
    color: Color,
) -> EntityCommands<'a> {
    parent.spawn((marker, Text::new(""), text_font(size), TextColor(color)))
}

/// Detail rows below the name in the tall item cards (equipment and item
/// screens). The reference card holds 12 lines with the name.
pub const DETAIL_ROWS: usize = 11;
/// Detail rows in the compact cards (auction, check, delivery).
pub const DETAIL_ROWS_COMPACT: usize = 8;

/// Dark one-pixel edge under HUD text. The reference draws status text with a
/// dark outline, which keeps values readable over bright bars and scenes
/// (docs/hud-reference-baseline.md, kuluu-next-q7y.2).
pub fn text_outline() -> TextShadow {
    TextShadow {
        offset: Vec2::splat(1.0),
        color: Color::srgba(0.0, 0.0, 0.0, 0.9),
    }
}

/// A framed window panel: translucent navy fill, steel-blue 1px border,
/// column layout. Every game window's outer chrome goes through this.
pub fn window_frame() -> (Node, BackgroundColor, BorderColor) {
    (
        Node {
            padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
            border: UiRect::all(Val::Px(1.0)),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(2.0),
            ..default()
        },
        BackgroundColor(theme::FRAME_BG),
        BorderColor::all(theme::FRAME_EDGE),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_map_alpha_leaves_the_same_share_of_the_scene() {
        assert_eq!((MAP_IMAGE_ALPHA, REGION_SHEET_ALPHA), (0.41, 0.50));
        for image in [MAP_IMAGE_ALPHA, REGION_SHEET_ALPHA] {
            let share = (1.0 - map_backdrop_alpha(image)) * (1.0 - image);
            assert!((share - 0.02).abs() < 1e-6, "{image}: {share}");
        }
    }

    #[test]
    fn wrapped_foreground_and_strokes_share_explicit_line_height() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|parent| {
                spawn_outlined_wrapped_with_line_height(
                    parent,
                    Node::default(),
                    (),
                    "Veridical Conflux",
                    11.0,
                    theme::TEXT,
                    LineHeight::Px(12.0),
                );
            });
        });
        app.update();
        let world = app.world_mut();
        let layers: Vec<_> = world.query::<(&Text, &LineHeight)>().iter(world).collect();
        assert_eq!(layers.len(), 9);
        assert!(layers
            .iter()
            .all(|(text, height)| text.as_str() == "Veridical Conflux"
                && **height == LineHeight::Px(12.0)));
    }

    #[test]
    fn hard_outlined_text_is_smoothed_only_for_an_underscore() {
        use bevy::text::FontSmoothing;
        assert_eq!(
            outlined_smoothing("(ThroneRm_S)", false),
            FontSmoothing::AntiAliased
        );
        assert_eq!(
            outlined_smoothing("(S.SandOria)", false),
            FontSmoothing::None
        );
    }

    #[test]
    fn a_smooth_outline_stays_smoothed_when_its_text_changes() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|holder| {
                spawn_outlined_smooth(holder, Node::default(), Title, "", 10.0, theme::TEXT);
            });
        })
        .add_systems(Update, sync_title_strokes);
        app.update();
        let world = app.world_mut();
        let digits = world
            .query_filtered::<Entity, With<Title>>()
            .single(world)
            .unwrap();
        world.get_mut::<Text>(digits).unwrap().0 = "18m".into();
        app.update();
        let world = app.world_mut();
        let layers: Vec<_> = world
            .query::<(&Text, &TextFont)>()
            .iter(world)
            .map(|(text, font)| (text.0.clone(), font.font_smoothing))
            .collect();
        let smoothed = ("18m".to_owned(), bevy::text::FontSmoothing::AntiAliased);
        assert_eq!(layers, vec![smoothed; OUTLINE_OFFSETS.len() + 1]);
    }

    #[test]
    fn aligned_outlined_text_keeps_its_strokes_in_a_text_sized_node() {
        #[derive(Component)]
        struct Main;
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|parent| {
                spawn_outlined(
                    parent,
                    Node {
                        justify_content: JustifyContent::FlexEnd,
                        min_width: Val::Rem(2.0),
                        ..default()
                    },
                    Main,
                    "6%",
                    11.0,
                    theme::TEXT,
                );
            });
        });
        app.update();
        let world = app.world_mut();
        let holder = world
            .query_filtered::<&ChildOf, With<Main>>()
            .single(world)
            .unwrap()
            .parent();
        assert_eq!(world.get::<Node>(holder), Some(&Node::default()));
        let strokes: Vec<_> = world
            .query_filtered::<&ChildOf, With<OutlineStroke>>()
            .iter(world)
            .map(ChildOf::parent)
            .collect();
        assert_eq!(strokes, [holder; 8]);
    }

    #[test]
    fn a_length_resolves_to_its_points_at_the_root_size() {
        let at = |val: Val, root: f32| {
            let (em, rem) = (bevy::text::EmSize::default(), bevy::text::RemSize(root));
            val.resolve(1.0, 0.0, Vec2::ZERO, em, rem).unwrap()
        };
        let resolve = |val: Val| at(val, ROOT_SIZE);
        for length in [
            space::MARGIN,
            space::GUTTER,
            space::BOTTOM,
            space::TOP_ROW,
            space::PANEL_WIDTH,
            space::PANEL_COLUMN_GAP,
            space::TITLE_RULE_OFFSET,
            space::TITLE_PROTRUSION,
            text_size::TITLE,
            text_size::BODY,
        ] {
            assert!(
                (resolve(length.val()) - length.pt()).abs() < 1e-4,
                "{length:?}"
            );
            let FontSize::Rem(rem) = FontSize::from(length) else {
                panic!("a scale length is a rem font size");
            };
            assert!((rem * ROOT_SIZE - length.pt()).abs() < 1e-4, "{length:?}");
        }
        assert_eq!(space::BELOW_TOP_ROW.pt(), 47.0);
        assert_eq!((-space::MARGIN).val(), Val::Rem(-16.0 / ROOT_SIZE));
        // A larger root size scales every length with it.
        assert!((at(space::MARGIN.val(), 2.0 * ROOT_SIZE) - 32.0).abs() < 1e-4);
    }

    #[test]
    fn text_roles_reach_nine_tenths_of_the_reference_cap_height() {
        use ab_glyph::{Font as _, FontArc};
        let font = FontArc::try_from_slice(crate::ui_font::UI_BODY_FONT).expect("valid ttf");
        let cap = font.outline(font.glyph_id('H')).expect("H outline");
        let cap_em = cap.bounds.height().abs() / font.height_unscaled();
        let cap_em = cap_em * crate::ui_font::line_height_px(1.0);
        for (role, reference_cap) in [
            (text_size::TITLE, 7.0),
            (text_size::RULE_TITLE, 6.5),
            (text_size::BODY, 12.0),
            (text_size::LIST, 12.0),
            (text_size::HELP, 12.0),
        ] {
            let ratio = role.pt() * cap_em / reference_cap;
            assert!((0.9..=1.15).contains(&ratio), "{role:?} {ratio}");
        }
        assert_eq!(text_size::TITLE.pt(), 11.0);
        assert_eq!(text_size::RULE_TITLE.pt(), 9.0);
        assert_eq!(text_size::BODY.pt(), 15.0);
        assert_eq!(text_size::LIST.pt(), 15.0);
        assert_eq!(text_size::HELP.pt(), 15.0);
    }

    #[test]
    fn hp_value_color_steps_at_the_reference_thresholds() {
        assert_eq!(bar::hp_value_color(100), bar::VALUE_WHITE);
        assert_eq!(bar::hp_value_color(75), bar::VALUE_WHITE);
        assert_ne!(bar::hp_value_color(74), bar::VALUE_WHITE);
        assert_eq!(bar::hp_value_color(50), bar::hp_value_color(74));
        assert_ne!(bar::hp_value_color(49), bar::hp_value_color(50));
        assert_eq!(bar::hp_value_color(25), bar::hp_value_color(49));
        assert_ne!(bar::hp_value_color(24), bar::hp_value_color(25));
        assert_eq!(bar::hp_value_color(0), bar::hp_value_color(24));
    }

    #[derive(Component)]
    struct Title;

    #[test]
    fn title_strokes_follow_the_title_text() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|holder| spawn_title(holder, Title, "Solo"));
        })
        .add_systems(Update, sync_title_strokes);
        app.update();
        let world = app.world_mut();
        let title = world
            .query_filtered::<Entity, With<Title>>()
            .single(world)
            .unwrap();
        world.get_mut::<Text>(title).unwrap().0 = "Party".into();
        app.update();
        let world = app.world_mut();
        let strokes: Vec<String> = world
            .query_filtered::<&Text, With<OutlineStroke>>()
            .iter(world)
            .map(|t| t.0.clone())
            .collect();
        assert_eq!(strokes, vec!["Party"; OUTLINE_OFFSETS.len()]);

        for (text, smoothing) in [
            ("Carbu_ncle", bevy::text::FontSmoothing::AntiAliased),
            ("Carbuncle", bevy::text::FontSmoothing::None),
        ] {
            app.world_mut().get_mut::<Text>(title).unwrap().0 = text.into();
            app.update();
            let world = app.world_mut();
            let layers: Vec<_> = world
                .query::<(&Text, &TextFont)>()
                .iter(world)
                .map(|(_, font)| font.font_smoothing)
                .collect();
            assert_eq!(layers, vec![smoothing; OUTLINE_OFFSETS.len() + 1], "{text}");
        }
    }
}
