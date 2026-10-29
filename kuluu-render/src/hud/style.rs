//! The single style source for the entire HUD: in-game windows (menus, items,
//! shop, trade, dialog…) *and* dev/diagnostic overlays (diagnostics bar,
//! stage bar, network status, mesh debug). Everything takes colors and frames
//! from here so they cannot drift apart; the old `hud::palette` dev-overlay
//! module was folded into `theme` and removed.

use bevy::prelude::*;

/// Menus draw above the chat stack (which owns the lower-left quadrant), matching
/// the other pop-up windows (target-action / quick-action at 20, trade at 25).
pub const WINDOW_Z: i32 = 20;

/// The baseline HUD grid (kuluu-next-q7y.3). The reference lays every panel on
/// one grid: a left column (chat, help bar) and a right column (target, party,
/// network, commands), separated by a narrow gutter and inset from the
/// viewport edges by one margin (docs/hud-reference-baseline.md). Panels take
/// their anchors from here instead of tuning insets independently.
pub const HUD_MARGIN_PX: f32 = 16.0;
pub const HUD_GUTTER_PX: f32 = 2.0;
/// Shared bottom edge of the chat stack and the right column. The reference
/// draws chat input inside the chat frame, so both end 17 px above the
/// viewport bottom (bottom rule at row 702 of 720).
pub const HUD_BOTTOM_PX: f32 = 17.0;
/// Top row: the menu help bar and the network panel share this height, as the
/// reference Help and Network frames do (rows 16 to 44 at 1:1 UI pixels).
pub const HUD_TOP_ROW_HEIGHT_PX: f32 = 29.0;
/// First free row below the top row, for windows anchored under it.
pub const HUD_TOP_ROW_BOTTOM_PX: f32 = HUD_MARGIN_PX + HUD_TOP_ROW_HEIGHT_PX + HUD_GUTTER_PX;

/// Retail stacks the self, target, and party panels in one right-hand column, so
/// their width, inset, and gap are a shared contract, not independent tunings.
/// `hud::panel_column` owns the stacking; panels never position themselves
/// relative to each other.
/// Reference right-column width at 1:1 UI pixels (kuluu-next-q7y.5).
pub const PANEL_WIDTH_PX: f32 = 112.0;
pub const PANEL_COLUMN_RIGHT_PX: f32 = HUD_MARGIN_PX;
pub const PANEL_COLUMN_BOTTOM_PX: f32 = HUD_BOTTOM_PX;
/// Gap between stacked panels, after any declared title protrusion. With
/// the protrusion this leaves the reference 4 px between stacked rules.
pub const PANEL_COLUMN_GAP_PX: f32 = 1.0;

/// Panel titles sit centered on the top rule (kuluu-next-q7y.5). A title
/// node starts this far above the frame, which centers its glyphs on the rule.
pub const TITLE_RULE_OFFSET_PX: f32 = text_size::TITLE * 0.6;
/// Title glyph height above the rule. Stacked panels reserve this much.
pub const TITLE_PROTRUSION_PX: f32 = text_size::TITLE * 0.35;

/// Dark stroke around HUD status text. The reference outlines its status
/// glyphs; panel titles straddle the top rule over the scene and names sit on
/// a translucent fill, so the stroke keeps them readable over bright scenes
/// (kuluu-next-q7y.2).
pub const OUTLINE_STROKE: Color = Color::srgb(0.04, 0.04, 0.10);
/// Stroke copies: a solid 1 px ring in eight directions.
const OUTLINE_OFFSETS: [(f32, f32); 8] = [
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

/// Spawns outlined text: `container` takes part in layout, eight absolute
/// stroke copies draw first, and the main text carries `main`.
/// Rasterize both layers without smoothing so small status glyphs retain
/// opaque edges against their outline (kuluu-next-cwp).
pub fn spawn_outlined(
    parent: &mut ChildSpawnerCommands,
    container: Node,
    main: impl Bundle,
    text: &str,
    size: f32,
    color: Color,
) {
    parent.spawn(container).with_children(|outlined| {
        for (dx, dy) in OUTLINE_OFFSETS {
            outlined.spawn((
                OutlineStroke,
                Text::new(text),
                text_font(size).with_font_smoothing(bevy::text::FontSmoothing::None),
                TextColor(OUTLINE_STROKE),
                TextLayout::no_wrap(),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(dx),
                    top: Val::Px(dy),
                    ..default()
                },
            ));
        }
        outlined.spawn((
            main,
            Text::new(text),
            text_font(size).with_font_smoothing(bevy::text::FontSmoothing::None),
            TextColor(color),
            TextLayout::no_wrap(),
        ));
    });
}

/// Full-width, centered holder for a panel title on the top rule.
pub fn title_holder() -> Node {
    Node {
        position_type: PositionType::Absolute,
        top: Val::Px(-TITLE_RULE_OFFSET_PX),
        left: Val::Px(0.0),
        right: Val::Px(0.0),
        justify_content: JustifyContent::Center,
        ..default()
    }
}

/// Spawns an outlined panel title inside a [`title_holder`].
pub fn spawn_title(holder: &mut ChildSpawnerCommands, marker: impl Bundle, text: &str) {
    spawn_outlined(
        holder,
        Node::default(),
        marker,
        text,
        text_size::TITLE,
        theme::TEXT,
    );
}

/// Copies outlined text to its stroke siblings when it changes.
pub fn sync_title_strokes(
    titles: Query<(&Text, &ChildOf), (Changed<Text>, Without<OutlineStroke>)>,
    children: Query<&Children>,
    mut strokes: Query<&mut Text, With<OutlineStroke>>,
) {
    for (text, parent) in &titles {
        let Ok(siblings) = children.get(parent.parent()) else {
            continue;
        };
        for sibling in siblings.iter() {
            if let Ok(mut stroke) = strokes.get_mut(sibling) {
                if stroke.0 != text.0 {
                    stroke.0 = text.0.clone();
                }
            }
        }
    }
}

/// Glyph advance of the HUD font (Bevy's default monospaced face), in ems.
/// Width budgets for truncated labels use it.
pub const MONO_ADVANCE_EM: f32 = 0.6;

/// Shared HUD text roles, sized to reference glyph heights at 1:1 UI pixels
/// (docs/hud-reference-baseline.md, kuluu-next-q7y.5). Panels use these roles
/// instead of picking sizes independently.
pub mod text_size {
    /// Panel titles on the top rule ("Solo", "Target", "Help").
    pub const TITLE: f32 = 10.0;
    /// Character names in status panels.
    pub const NAME: f32 = 13.0;
    /// HP, MP, and TP values.
    pub const VALUE: f32 = 12.0;
    /// Secondary labels and readouts.
    pub const SMALL: f32 = 9.0;
    /// Chat log and chat input lines (16 px reference pitch).
    pub const BODY: f32 = 13.0;
}

/// Our "blue" window theme: a translucent navy frame with a light steel-blue
/// edge, pale-blue title text, near-white body text, and a golden cursor
/// highlight on the focused row/slot. These are deliberate tunings (retail
/// ships no palette file to scrape), named here per no-magic-numbers.
pub mod theme {
    use bevy::prelude::Color;

    pub const FRAME_BG: Color = Color::srgba(0.05, 0.07, 0.16, 0.88);
    // Opaque FRAME_BG for map surfaces only: a translucent backing behind the
    // minimap/map image shimmers where the map texture is transparent, because
    // the alpha composites over the live moving 3D scene as the player walks
    // (kuluu-bi1s.1). Opaque backing = static fill, no edge flash.
    pub const MAP_BACKING: Color = Color::srgb(0.05, 0.07, 0.16);
    pub const FRAME_EDGE: Color = Color::srgb(0.60, 0.69, 0.85);
    pub const TITLE: Color = Color::srgb(0.80, 0.89, 1.0);
    pub const TEXT: Color = Color::srgb(0.91, 0.92, 0.95);
    pub const MUTED: Color = Color::srgb(0.58, 0.63, 0.74);
    pub const CURSOR: Color = Color::srgb(1.0, 0.84, 0.36);
    pub const CURSOR_BG: Color = Color::srgba(0.20, 0.28, 0.45, 0.65);
    pub const CELL_BG: Color = Color::srgba(0.10, 0.13, 0.24, 0.85);
    pub const CELL_EDGE: Color = Color::srgb(0.32, 0.38, 0.52);
    pub const DANGER: Color = Color::srgb(0.95, 0.35, 0.35);
    pub const WARN: Color = Color::srgb(1.0, 0.82, 0.30);
    pub const GOOD: Color = Color::srgb(0.45, 0.90, 0.55);
    pub const FAINT: Color = Color::srgb(0.44, 0.48, 0.58);
}

/// The row prefix marking the cursor in every list menu — "> " on the selected
/// row, two spaces otherwise — so the items, main-menu, quick-action and
/// target-action lists all indent identically.
pub fn cursor_prefix(is_cursor: bool) -> &'static str {
    if is_cursor {
        "> "
    } else {
        "  "
    }
}

pub fn text_font(size: f32) -> TextFont {
    TextFont {
        font_size: size.into(),
        ..default()
    }
}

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

    #[derive(Component)]
    struct Title;

    #[test]
    fn title_strokes_follow_the_title_text() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands
                .spawn(title_holder())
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
    }
}
