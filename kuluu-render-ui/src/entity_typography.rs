use std::sync::Arc;

use ab_glyph::FontArc;
use bevy::prelude::*;
use bevy::text::{Font, FontSource, TextLayoutInfo};

pub const OBLIQUE_FONT: &[u8] =
    include_bytes!("../../kuluu-render/assets/fonts/DejaVuSansMono-Oblique.ttf");

/// Scopes child text, including outline copies, to the entity font provider.
#[derive(Component)]
pub struct EntityNameScope;

/// Indents continuation lines of static UI labels after shaping.
/// Reserve matching right padding so the shifted glyphs remain inside their node.
#[derive(Component, Clone, Copy)]
pub struct ContinuationLineIndent(pub f32);

#[derive(Clone, Copy, Default)]
pub enum EntityNameFace {
    Regular,
    #[default]
    Oblique,
}

#[derive(Resource, Default)]
pub struct EntityNameFont(pub Handle<Font>);

#[derive(Resource)]
pub struct BillboardFont(pub Arc<FontArc>);

impl FromWorld for BillboardFont {
    fn from_world(_: &mut World) -> Self {
        let font = FontArc::try_from_slice(crate::ui_font::DEJAVU_SANS_MONO)
            .expect("bundled DejaVuSansMono.ttf must parse as a valid TTF for ab_glyph");
        Self(Arc::new(font))
    }
}

#[derive(Default)]
pub struct EntityTypographyPlugin {
    pub face: EntityNameFace,
}

impl Plugin for EntityTypographyPlugin {
    fn build(&self, app: &mut App) {
        let bytes = match self.face {
            EntityNameFace::Regular => crate::ui_font::DEJAVU_SANS_MONO,
            EntityNameFace::Oblique => OBLIQUE_FONT,
        };
        let billboard = ab_glyph::FontArc::try_from_slice(bytes)
            .expect("bundled entity-name font must parse for billboard rasterization");
        app.insert_resource(BillboardFont(std::sync::Arc::new(billboard)))
            .init_resource::<EntityNameFont>()
            .add_systems(
                Startup,
                move |mut fonts: ResMut<Assets<Font>>, mut face: ResMut<EntityNameFont>| {
                    face.0 = fonts.add(Font::from_bytes(bytes.to_vec()));
                },
            )
            .add_systems(
                Update,
                apply_entity_font.after(crate::ui_font::apply_ui_font),
            )
            .add_systems(
                PostUpdate,
                indent_continuation_lines.after(bevy::ui::widget::text_system),
            );
    }
}

fn apply_entity_font(
    face: Res<EntityNameFont>,
    scopes: Query<(), With<EntityNameScope>>,
    mut texts: Query<(&mut TextFont, &ChildOf)>,
) {
    if face.0 == Handle::default() {
        return;
    }
    let source = FontSource::Handle(face.0.clone());
    for (mut font, parent) in &mut texts {
        if scopes.contains(parent.parent()) && font.font != source {
            font.font = source.clone();
        }
    }
}

pub fn indent_continuation_lines(
    mut texts: Query<(&ContinuationLineIndent, &mut TextLayoutInfo), Changed<TextLayoutInfo>>,
) {
    for (indent, mut info) in &mut texts {
        if !indent.0.is_finite() || indent.0 <= 0.0 {
            continue;
        }
        let offset = indent.0 * info.scale_factor;
        for glyph in &mut info.glyphs {
            if glyph.line_index > 0 {
                glyph.position.x += offset;
            }
        }
        let first_line = info.run_geometry.first().map(|run| run.bounds);
        for run in &mut info.run_geometry {
            if Some(run.bounds.min.y) > first_line.map(|line| line.min.y) {
                run.bounds.min.x += offset;
                run.bounds.max.x += offset;
            }
        }
        // An inline box sits on its line's baseline, so one on a later line ends
        // below the first line's bottom. Its top can overlap the first line
        // when the line height is under the font's ascent and descent.
        let first_line_bottom = first_line.map_or(f32::INFINITY, |line| line.max.y);
        for (_, _, rect) in &mut info.inline_boxes {
            if rect.max.y > first_line_bottom + 0.5 {
                rect.min.x += offset;
                rect.max.x += offset;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ab_glyph::{Font as _, FontArc};

    #[test]
    fn continuation_indent_tracks_layout_scale_without_accumulating() {
        use bevy::text::{GlyphAtlasInfo, InlineBoxKind, PositionedGlyph, RunGeometry};

        // One box on each of the first two lines. The second starts above the
        // first line's bottom, as an icon does in a tight line height.
        let inline_box = |top: f32, bottom: f32| {
            (
                Entity::PLACEHOLDER,
                InlineBoxKind::InFlow,
                Rect::new(10.0, top, 20.0, bottom),
            )
        };

        let original = TextLayoutInfo {
            scale_factor: 2.0,
            glyphs: (0..3)
                .map(|line_index| PositionedGlyph {
                    position: Vec2::new(5.0, 10.0 + line_index as f32 * 24.0),
                    atlas_info: GlyphAtlasInfo {
                        texture: Handle::<Image>::default().id(),
                        rect: Rect::new(0.0, 0.0, 4.0, 8.0),
                        offset: Vec2::ZERO,
                        is_alpha_mask: true,
                    },
                    section_index: 0,
                    line_index,
                })
                .collect(),
            run_geometry: (0..3)
                .map(|line| RunGeometry {
                    bounds: Rect::new(
                        0.0,
                        line as f32 * 24.0 + 2.0,
                        40.0,
                        (line + 1) as f32 * 24.0 + 2.0,
                    ),
                    ..default()
                })
                .collect(),
            inline_boxes: vec![inline_box(6.0, 20.0), inline_box(24.0, 44.0)],
            ..default()
        };
        let mut app = App::new();
        app.add_systems(PostUpdate, indent_continuation_lines);
        let marked = app
            .world_mut()
            .spawn((ContinuationLineIndent(4.0), original.clone()))
            .id();
        let ordinary = app.world_mut().spawn(original.clone()).id();
        for _ in 0..20 {
            app.update();
            let layout = app.world().get::<TextLayoutInfo>(marked).unwrap();
            assert_eq!(layout.glyphs[0].position.x, 5.0);
            assert_eq!(layout.glyphs[1].position.x, 13.0);
            assert_eq!(layout.glyphs[2].position.x, 13.0);
            assert_eq!(layout.run_geometry[0].bounds.min.x, 0.0);
            assert_eq!(layout.run_geometry[1].bounds.min.x, 8.0);
            assert_eq!(layout.inline_boxes[0].2.min.x, 10.0);
            assert_eq!(layout.inline_boxes[1].2.min.x, 18.0);
            assert_eq!(
                app.world().get::<TextLayoutInfo>(ordinary).unwrap().glyphs[1]
                    .position
                    .x,
                5.0
            );
        }
        let mut reshaped = original;
        reshaped.scale_factor = 1.0;
        app.world_mut().entity_mut(marked).insert(reshaped);
        app.update();
        let layout = app.world().get::<TextLayoutInfo>(marked).unwrap();
        assert_eq!(layout.glyphs[0].position.x, 5.0);
        assert_eq!(layout.glyphs[1].position.x, 9.0);
    }

    #[test]
    fn oblique_face_preserves_entity_name_advances() {
        let regular = FontArc::try_from_slice(crate::ui_font::DEJAVU_SANS_MONO).unwrap();
        let oblique = FontArc::try_from_slice(OBLIQUE_FONT).unwrap();
        assert_eq!(regular.units_per_em(), oblique.units_per_em());
        for ch in "Veridical Conflux Readability Wenzel 0123456789".chars() {
            assert_ne!(oblique.glyph_id(ch).0, 0);
            assert_eq!(
                regular.h_advance_unscaled(regular.glyph_id(ch)),
                oblique.h_advance_unscaled(oblique.glyph_id(ch))
            );
        }
    }

    #[test]
    fn billboard_face_selection_and_omission_preserve_fallback_order() {
        for face in [
            None,
            Some(EntityNameFace::Regular),
            Some(EntityNameFace::Oblique),
        ] {
            for fallback_first in [false, true] {
                let mut app = App::new();
                if fallback_first {
                    app.init_resource::<BillboardFont>();
                }
                if let Some(face) = face {
                    app.add_plugins(EntityTypographyPlugin { face });
                }
                app.init_resource::<BillboardFont>();
                let expected = FontArc::try_from_slice(match face {
                    Some(EntityNameFace::Oblique) => OBLIQUE_FONT,
                    _ => crate::ui_font::DEJAVU_SANS_MONO,
                })
                .unwrap();
                let actual = &app.world().resource::<BillboardFont>().0;
                let bounds = |font: &FontArc| {
                    font.outline_glyph(font.glyph_id('W').with_scale(80.0))
                        .unwrap()
                        .px_bounds()
                };
                assert_eq!(bounds(actual), bounds(&expected));
                assert_eq!(actual.height_unscaled(), expected.height_unscaled());
                assert_eq!(
                    actual.h_advance_unscaled(actual.glyph_id('W')),
                    expected.h_advance_unscaled(expected.glyph_id('W'))
                );
            }
        }
        let regular = FontArc::try_from_slice(crate::ui_font::DEJAVU_SANS_MONO).unwrap();
        let oblique = FontArc::try_from_slice(OBLIQUE_FONT).unwrap();
        let bounds = |font: &FontArc| {
            font.outline_glyph(font.glyph_id('W').with_scale(80.0))
                .unwrap()
                .px_bounds()
        };
        assert_ne!(bounds(&regular), bounds(&oblique));
    }

    #[test]
    fn provider_owns_only_scoped_text_and_can_be_omitted() {
        for enabled in [false, true] {
            let mut app = App::new();
            app.init_resource::<Assets<Font>>()
                .init_resource::<crate::ui_font::UiFont>()
                .add_systems(Startup, crate::ui_font::load_ui_font)
                .add_systems(Update, crate::ui_font::apply_ui_font);
            if enabled {
                app.add_plugins(EntityTypographyPlugin::default());
            }
            let scope = app.world_mut().spawn(EntityNameScope).id();
            let scoped = app
                .world_mut()
                .spawn((TextFont::default(), ChildOf(scope)))
                .id();
            let other = app.world_mut().spawn(TextFont::default()).id();
            app.update();
            let regular = app.world().resource::<crate::ui_font::UiFont>().0.clone();
            assert_eq!(
                app.world().get::<TextFont>(other).unwrap().font,
                FontSource::Handle(regular.clone())
            );
            let expected = if enabled {
                app.world().resource::<EntityNameFont>().0.clone()
            } else {
                regular
            };
            assert_eq!(
                app.world().get::<TextFont>(scoped).unwrap().font,
                FontSource::Handle(expected)
            );
        }
    }
}
