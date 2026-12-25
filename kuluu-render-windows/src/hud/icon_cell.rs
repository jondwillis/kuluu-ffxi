//! Element, rank and info icons laid out inside a line of game text, and the
//! one path that writes a line of coloured text and icons into a text entity's
//! children.
//!
//! The reference draws an icon one full-width cell wide and sets the value
//! against it (docs/element-icon-text-observations.json). A text glyph that
//! large raises the line's ascent and moves its baseline. So an icon is an
//! inline image box instead: one icon cell wide, as tall as the font ascent,
//! and on the baseline. The line keeps the height and baseline of plain text.
//!
//! The chat log rows and every [`crate::hud::tinted_text::TintedText`]
//! consumer write their lines through [`sync_line_runs`].

use ab_glyph::{point, Font as _, FontArc, PxScale};
use bevy::asset::RenderAssetUsages;
use bevy::ecs::query::QueryFilter;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::text::{LetterSpacing, LineHeight, RemSize};

use crate::hud::info_icon::{self, InfoIconCell, INFO_SEGMENT};
use crate::hud::rank_icon::{self, RankIconCell};
use crate::hud::style::theme;
use ffxi_proto::assist_channel::RankIcon;
use kuluu_render_ui::byte_space_ui::ByteSpaceGlyphTint;
use kuluu_render_ui::ui_font::{ElementIcon, DEJAVU_SANS_MONO};

/// One piece of a line of game text: text in a colour, or an element icon.
#[derive(Clone, Debug, PartialEq)]
pub enum LineRun {
    Text(String, Color),
    /// Text that the byte-space pass adds to the pixels under it. Its root
    /// needs [`kuluu_render_ui::byte_space_ui::ByteSpaceUiText`]; the span's
    /// own `TextColor` stays transparent.
    Lit(String, ByteSpaceGlyphTint),
    Icon(ElementIcon),
    Rank(RankIcon),
    Info,
}

impl LineRun {
    /// The run for a coloured segment. A segment that is exactly one
    /// [`ElementIcon::cell`], one rank icon marker or [`INFO_SEGMENT`] is
    /// that icon.
    pub fn from_segment(text: &str, color: Color) -> Self {
        if text == INFO_SEGMENT {
            return Self::Info;
        }
        let mut chars = text.chars();
        if let (Some(ch), None) = (chars.next(), chars.next()) {
            if let Some(rank) = RankIcon::from_marker(ch) {
                return Self::Rank(rank);
            }
        }
        match ElementIcon::from_cell(text) {
            Some(icon) => Self::Icon(icon),
            None => Self::Text(text.to_string(), color),
        }
    }
}

/// An element icon in a text block. [`fit_icon_cells`] keeps its
/// `InlineImage` at the icon cell size of the entity's `TextFont`.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[require(InlineImage)]
pub struct IconCell(pub ElementIcon);

/// An icon cell in an outline stroke copy. It draws in the stroke colour, so it
/// outlines the icon and keeps the copy's layout.
#[derive(Component, Clone, Copy)]
pub struct IconShadow;

/// The white mask of each icon glyph, in [`ElementIcon`] index order. The
/// `InlineImage` colour tints it.
#[derive(Resource)]
pub struct ElementIconImages([Handle<Image>; ffxi_dat::dmsg::ELEMENT_ICON_COUNT as usize]);

impl ElementIconImages {
    fn get(&self, icon: ElementIcon) -> Handle<Image> {
        self.0[icon as usize].clone()
    }
}

/// Adds the icon masks and [`fit_icon_cells`]. Each consumer adds it
/// through [`add_icon_cells`].
pub struct IconCellPlugin;

impl Plugin for IconCellPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreStartup,
            (
                build_icon_images,
                rank_icon::build_rank_images,
                info_icon::build_info_image,
            ),
        )
        .add_systems(
            PostUpdate,
            (
                fit_icon_cells,
                rank_icon::fit_rank_cells,
                info_icon::fit_info_cells,
            )
                .before(bevy::ui::UiSystems::Content),
        );
    }
}

/// Adds [`IconCellPlugin`] unless a consumer already did.
pub fn add_icon_cells(app: &mut App) {
    if !app.is_plugin_added::<IconCellPlugin>() {
        app.add_plugins(IconCellPlugin);
    }
}

/// Mask resolution in pixels per em. The mask is drawn scaled to the cell,
/// so this only bounds how sharp a large UI scale draws the icon.
const MASK_PX_PER_EM: f32 = 48.0;

/// Blank border around the glyph, as a fraction of the cell height. The
/// reference icon ink is 14 to 16 px in a 16 px cell.
const MASK_MARGIN: f32 = 1.0 / 16.0;

fn build_icon_images(mut commands: Commands, images: Option<ResMut<Assets<Image>>>) {
    let Some(mut images) = images else {
        return;
    };
    let font = FontArc::try_from_slice(DEJAVU_SANS_MONO)
        .expect("bundled DejaVuSansMono.ttf must parse as a valid TTF for ab_glyph");
    let handles = std::array::from_fn(|index| {
        let icon = ElementIcon::from_index(index as u8).expect("index is below the icon count");
        let (size, alpha) = icon_mask(&font, icon, MASK_PX_PER_EM);
        let rgba = alpha.into_iter().flat_map(|a| [255, 255, 255, a]).collect();
        images.add(Image::new(
            Extent3d {
                width: size.x,
                height: size.y,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            rgba,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        ))
    });
    commands.insert_resource(ElementIconImages(handles));
}

/// The coverage mask of `icon`'s glyph on a canvas with the aspect of
/// [`ElementIcon::cell_box_em`], `px_per_em` pixels per em. The glyph is
/// scaled to fit inside the margin and centred.
fn icon_mask(font: &FontArc, icon: ElementIcon, px_per_em: f32) -> (UVec2, Vec<u8>) {
    let canvas = (ElementIcon::cell_box_em() * px_per_em).round().as_uvec2();
    let room = canvas.as_vec2() - Vec2::splat(2.0 * MASK_MARGIN * canvas.y as f32);
    let mut alpha = vec![0u8; (canvas.x * canvas.y) as usize];
    let id = font.glyph_id(icon.glyph());
    let Some(probe) = font.outline_glyph(id.with_scale(px_per_em)) else {
        return (canvas, alpha);
    };
    let ink = probe.px_bounds();
    let fit = (room.x / ink.width()).min(room.y / ink.height());
    let Some(sized) = font.outline_glyph(id.with_scale(PxScale::from(px_per_em * fit))) else {
        return (canvas, alpha);
    };
    let ink = sized.px_bounds();
    let origin = (canvas.as_vec2() - Vec2::new(ink.width(), ink.height())) / 2.0;
    let Some(placed) = font.outline_glyph(id.with_scale_and_position(
        PxScale::from(px_per_em * fit),
        point(origin.x - ink.min.x, origin.y - ink.min.y),
    )) else {
        return (canvas, alpha);
    };
    let min = placed.px_bounds().min;
    placed.draw(|x, y, coverage| {
        let (x, y) = (min.x as i64 + i64::from(x), min.y as i64 + i64::from(y));
        if (0..i64::from(canvas.x)).contains(&x) && (0..i64::from(canvas.y)).contains(&y) {
            let at = (y as u32 * canvas.x + x as u32) as usize;
            alpha[at] = alpha[at].max((coverage.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    });
    (canvas, alpha)
}

/// The laid-out size of an icon cell at `font_size` logical pixels.
pub fn cell_size_px(font_size: f32) -> Vec2 {
    ElementIcon::cell_box_em() * font_size
}

/// Keeps each icon's image, tint and box size in step with its
/// [`IconCell`] and `TextFont`. HUD text sizes are pixel or rem lengths.
pub fn fit_icon_cells(
    rem: Option<Res<RemSize>>,
    images: Option<Res<ElementIconImages>>,
    mut cells: Query<(&IconCell, Has<IconShadow>, &TextFont, &mut InlineImage)>,
) {
    let rem = rem.map_or_else(RemSize::default, |rem| *rem);
    for (cell, shadow, font, mut image) in &mut cells {
        let size = cell_size_px(font.font_size.eval(Vec2::ZERO, rem));
        let want = InlineImage {
            color: if shadow {
                kuluu_render_ui::ui_style::OUTLINE_STROKE
            } else {
                theme::element_icon(cell.0)
            },
            image: images
                .as_ref()
                .map_or_else(|| image.image.clone(), |images| images.get(cell.0)),
            width: Some(size.x),
            height: Some(size.y),
            ..*image
        };
        image.set_if_neq(want);
    }
}

/// The font that every child of a run-synced text entity carries.
#[derive(Clone)]
pub struct RunStyle {
    pub font: TextFont,
    pub line_height: LineHeight,
    /// Layout reads letter spacing from each span, not from the text root.
    pub letter_spacing: LetterSpacing,
}

/// The children that [`sync_line_runs`] reads and writes.
pub type RunChild = (
    Option<&'static mut TextSpan>,
    Option<&'static mut TextColor>,
    Option<&'static mut IconCell>,
    Option<&'static mut ByteSpaceGlyphTint>,
    Option<&'static mut RankIconCell>,
    Has<InfoIconCell>,
);

/// Makes the children of `root` that `children` matches draw `runs`, in
/// order: a `TextSpan` for each text run and an [`IconCell`] for each icon.
/// A child that already draws its run's kind is rewritten in place. From the
/// first child of another kind on, the children are replaced. Each new
/// child carries `marker` and `style`.
///
/// With `keep_empty`, a trailing `TextSpan` past the runs is blanked and kept
/// instead of despawned. Bevy rerenders a text root on `Changed<Children>`,
/// and despawning the last child removes `Children` without changing it. A
/// stale layout then draws its old glyphs in the default colour.
pub fn sync_line_runs<F: QueryFilter>(
    commands: &mut Commands,
    root: Entity,
    children: Option<&Children>,
    runs: &[LineRun],
    keep_empty: bool,
    marker: impl Bundle + Clone,
    style: &RunStyle,
    items: &mut Query<RunChild, F>,
) {
    let mut kept = 0;
    let mut replacing = false;
    let mut placeholder = false;
    for child in children.into_iter().flatten() {
        let Ok((text, color, icon, lit, rank, info)) = items.get_mut(*child) else {
            continue;
        };
        if !replacing && kept < runs.len() {
            let reused = match (&runs[kept], text, color, icon, lit, rank) {
                (LineRun::Text(want, tint), Some(mut text), Some(mut color), None, None, _) => {
                    if text.0 != *want {
                        text.0.clone_from(want);
                    }
                    color.set_if_neq(TextColor(*tint));
                    true
                }
                (
                    LineRun::Lit(want, tint),
                    Some(mut text),
                    Some(mut color),
                    None,
                    Some(mut lit),
                    _,
                ) => {
                    if text.0 != *want {
                        text.0.clone_from(want);
                    }
                    color.set_if_neq(TextColor(Color::NONE));
                    lit.set_if_neq(*tint);
                    true
                }
                (LineRun::Icon(want), None, _, Some(mut icon), _, _) => {
                    icon.set_if_neq(IconCell(*want));
                    true
                }
                (LineRun::Rank(want), None, _, None, _, Some(mut rank)) => {
                    rank.set_if_neq(RankIconCell(*want));
                    true
                }
                (LineRun::Info, None, _, None, _, None) => info,
                _ => false,
            };
            if reused {
                kept += 1;
                continue;
            }
            // Later children go too, so the new ones keep the run order.
            commands.entity(*child).despawn();
            replacing = true;
            continue;
        }
        if keep_empty && !replacing {
            if let (Some(mut text), Some(mut color), None) = (text, color, icon) {
                if !text.0.is_empty() {
                    text.0.clear();
                }
                color.set_if_neq(TextColor(theme::TEXT));
                placeholder = true;
                continue;
            }
        }
        commands.entity(*child).despawn();
        replacing = true;
    }
    let mut root = commands.entity(root);
    let style = (
        marker.clone(),
        style.font.clone(),
        style.line_height,
        style.letter_spacing,
    );
    if keep_empty && runs.is_empty() && !placeholder {
        root.with_child((style.clone(), TextSpan::new(""), TextColor(theme::TEXT)));
    }
    for run in &runs[kept..] {
        match run {
            LineRun::Text(text, color) => {
                root.with_child((
                    style.clone(),
                    TextSpan::new(text.clone()),
                    TextColor(*color),
                ));
            }
            LineRun::Lit(text, tint) => {
                root.with_child((
                    style.clone(),
                    TextSpan::new(text.clone()),
                    TextColor(Color::NONE),
                    *tint,
                ));
            }
            LineRun::Icon(icon) => {
                root.with_child((style.clone(), IconCell(*icon)));
            }
            LineRun::Rank(rank) => {
                root.with_child((style.clone(), RankIconCell(*rank)));
            }
            LineRun::Info => {
                root.with_child((style.clone(), InfoIconCell));
            }
        }
    }
}

/// The children of `root` as coloured segments, each icon as its
/// [`ElementIcon::cell`] in its tint.
#[cfg(test)]
pub(crate) fn drawn_runs(world: &World, root: Entity) -> Vec<(String, Color)> {
    let mut out = Vec::new();
    for child in world.get::<Children>(root).into_iter().flatten() {
        if let Some(span) = world.get::<TextSpan>(*child) {
            let color = world.get::<TextColor>(*child).map_or(theme::TEXT, |c| c.0);
            out.push((span.0.clone(), color));
        } else if let Some(icon) = world.get::<IconCell>(*child) {
            out.push((icon.0.cell(), theme::element_icon(icon.0)));
        } else if let Some(rank) = world.get::<RankIconCell>(*child) {
            out.push((rank.0.marker().to_string(), rank_icon::rank_color(rank.0)));
        } else if world.get::<InfoIconCell>(*child).is_some() {
            out.push((INFO_SEGMENT.to_string(), info_icon::INFO_COLOR));
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::hud::style::{self, text_size};
    use bevy::text::TextLayoutInfo;

    /// A UI app that lays text out with the bundled font, at scale 1.
    fn layout_app() -> App {
        use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::input::InputPlugin,
            bevy::picking::PickingPlugin,
            bevy::picking::InteractionPlugin,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
            bevy::image::TextureAtlasPlugin,
            bevy::text::TextPlugin,
            bevy::ui::UiPlugin,
        ));
        crate::hud::tinted_text::add_tinted_text(&mut app);
        app.init_resource::<kuluu_render_ui::ui_font::UiFont>()
            .add_systems(Startup, kuluu_render_ui::ui_font::load_ui_font)
            .add_systems(
                PostUpdate,
                kuluu_render_ui::ui_font::apply_ui_font.before(bevy::ui::UiSystems::Prepare),
            );
        let physical = UVec2::new(1280, 720);
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: physical,
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                viewport: Some(Viewport {
                    physical_size: physical,
                    ..default()
                }),
                ..default()
            },
            bevy::ui::IsDefaultUiCamera,
        ));
        app.finish();
        app.cleanup();
        app
    }

    /// The body font size in logical pixels.
    pub(crate) fn body_px() -> f32 {
        let font = style::text_font(text_size::BODY);
        font.font_size.eval(Vec2::ZERO, RemSize::default())
    }

    /// The left edge of the cell of the glyph at `index`, from the glyph
    /// centre and the monospace advance.
    pub(crate) fn glyph_cell_left(info: &TextLayoutInfo, index: usize) -> Vec2 {
        let glyph = &info.glyphs[index];
        glyph.position - Vec2::new(style::MONO_ADVANCE_EM * body_px() / 2.0, 0.0)
    }

    fn icon_char(index: u8) -> char {
        char::from_u32(u32::from(ffxi_dat::dmsg::ELEMENT_ICON_BASE) + u32::from(index)).unwrap()
    }

    #[test]
    fn an_icon_mask_fills_the_cell_inside_its_margin_and_is_centred() {
        let font = FontArc::try_from_slice(DEJAVU_SANS_MONO).unwrap();
        for index in 0..ffxi_dat::dmsg::ELEMENT_ICON_COUNT as u8 {
            let icon = ElementIcon::from_index(index).unwrap();
            let (size, alpha) = icon_mask(&font, icon, MASK_PX_PER_EM);
            let inked = |x: u32, y: u32| alpha[(y * size.x + x) as usize] > 64;
            let cols: Vec<u32> = (0..size.x)
                .filter(|&x| (0..size.y).any(|y| inked(x, y)))
                .collect();
            let rows: Vec<u32> = (0..size.y)
                .filter(|&y| (0..size.x).any(|x| inked(x, y)))
                .collect();
            let width = cols[cols.len() - 1] - cols[0] + 1;
            let height = rows[rows.len() - 1] - rows[0] + 1;
            // The fit uses the rounded-out pixel bounds, so the ink above
            // the coverage threshold can fall a few pixels short.
            let room = size.as_vec2() * (1.0 - 2.0 * MASK_MARGIN) - 6.0;
            assert!(
                width as f32 >= room.x || height as f32 >= room.y,
                "{icon:?} ink {width}x{height} in {size}"
            );
            let left = cols[0];
            let right = size.x - 1 - cols[cols.len() - 1];
            assert!(left.abs_diff(right) <= 2, "{icon:?} {left} {right}");
        }
    }

    /// A tinted line lays an icon out as one cell, 16/9 of a digit, sets the
    /// value against it, and keeps the line height and baseline of plain text.
    #[test]
    fn a_tinted_icon_is_one_cell_wide_and_keeps_the_line_box() {
        let mut app = layout_app();
        let font = style::text_font(text_size::BODY);
        let line = bevy::text::LineHeight::Px(16.0);
        let tinted = app
            .world_mut()
            .spawn((
                crate::hud::tinted_text::TintedText(format!("{}20 HP\nnext", icon_char(0))),
                font.clone(),
                line,
            ))
            .id();
        let plain = app
            .world_mut()
            .spawn((Text::new("..20 HP\nnext"), font, line))
            .id();
        for _ in 0..4 {
            app.update();
        }
        let world = app.world();
        let tinted = world.get::<TextLayoutInfo>(tinted).unwrap();
        let plain = world.get::<TextLayoutInfo>(plain).unwrap();
        assert_eq!(tinted.inline_boxes.len(), 1);
        let cell = tinted.inline_boxes[0].2;
        let digit = style::MONO_ADVANCE_EM * body_px();
        assert!(
            (cell.width() - digit * ElementIcon::CELL_DIGITS).abs() < 0.6,
            "cell {cell:?} digit {digit}"
        );
        let value = glyph_cell_left(tinted, 0);
        assert!(
            (value.x - cell.max.x).abs() < 0.6,
            "value at {value} after the cell {cell:?}"
        );
        let plain_value = glyph_cell_left(plain, 2);
        assert!((value.y - plain_value.y).abs() < 0.01, "the baseline moved");
        assert_eq!(tinted.size.y, plain.size.y, "the line box grew");
    }

    /// A rewrite with the same run kinds keeps the children; a text without
    /// icons leaves none.
    #[test]
    fn a_rewrite_reuses_children_of_the_same_kind() {
        use crate::hud::tinted_text::TintedText;
        let mut app = layout_app();
        let root = app
            .world_mut()
            .spawn((
                TintedText(format!("a {}1", icon_char(0))),
                TextColor(theme::TEXT),
            ))
            .id();
        app.update();
        let before: Vec<Entity> = app.world().get::<Children>(root).unwrap().to_vec();
        app.world_mut().get_mut::<TintedText>(root).unwrap().0 = format!("a {}2", icon_char(1));
        app.update();
        assert_eq!(app.world().get::<Children>(root).unwrap().to_vec(), before);
        assert_eq!(
            drawn_runs(app.world(), root),
            vec![
                (
                    ElementIcon::Ice.cell(),
                    theme::element_icon(ElementIcon::Ice)
                ),
                ("2".to_string(), theme::TEXT),
            ]
        );
        app.world_mut().get_mut::<TintedText>(root).unwrap().0 = "a 2 b".into();
        app.update();
        assert!(app
            .world()
            .get::<Children>(root)
            .is_none_or(|children| children.is_empty()));
    }
}
