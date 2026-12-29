//! The Japanese face that text falls back to when its own face lacks a character.
//!
//! The DejaVu faces hold no kana, kanji or half-width katakana. The fallback is a subset of Noto
//! Sans JP (`assets/fonts/SOURCES.md`) that every text reaches through Parley's script fallback,
//! so a `TextFont` keeps its own face for every character that face holds.

use std::sync::{Arc, OnceLock};

use ab_glyph::{Font as _, FontArc};
use bevy::prelude::*;
use bevy::text::{ComputedTextBlock, FontCx};
use bevy::ui::{ContentSize, FixedMeasure, NodeMeasure};
use parley::fontique::{Blob, Collection, FallbackKey, Script};

pub const JAPANESE_FONT: &[u8] =
    include_bytes!("../../kuluu-render/assets/fonts/KuluuJapaneseSans.otf");

/// Registers `face` as the last resort of every text. An empty or unreadable `face` leaves the
/// characters it would draw as missing-glyph boxes and changes nothing else.
pub struct JapaneseFallbackPlugin {
    pub face: &'static [u8],
}

impl Default for JapaneseFallbackPlugin {
    fn default() -> Self {
        Self {
            face: JAPANESE_FONT,
        }
    }
}

impl Plugin for JapaneseFallbackPlugin {
    fn build(&self, app: &mut App) {
        let face = self.face;
        app.add_systems(
            PostUpdate,
            (move |font_cx: Option<ResMut<FontCx>>| {
                if let Some(mut font_cx) = font_cx {
                    keep_fallback(&mut font_cx.bypass_change_detection().collection, face);
                }
            })
            // Bevy clears the collection, fallbacks included, when a font asset goes away, and
            // rebuilds it in this system. Text measured later in the frame must find the face.
            .after(bevy::text::load_font_assets_into_font_collection)
            .before(bevy::ui::UiSystems::Content)
            .before(bevy::text::EditableTextSystems),
        )
        .add_systems(
            PostUpdate,
            empty_text_takes_no_width
                .after(bevy::ui::widget::measure_text_system)
                .in_set(bevy::ui::UiSystems::Content),
        );
    }
}

type NewlyMeasuredLeaf = (Changed<ContentSize>, Without<Children>);

/// Parley shapes a space to give an empty string a line. That space has no face of its own, so it
/// reaches the fallback, which has no space and answers with a one-em missing glyph. This keeps the
/// line's height and takes its width away.
fn empty_text_takes_no_width(
    mut texts: Query<(&Text, &ComputedTextBlock, &mut ContentSize), NewlyMeasuredLeaf>,
) {
    for (text, block, mut content) in &mut texts {
        if text.is_empty() {
            content.set(NodeMeasure::Fixed(FixedMeasure {
                size: Vec2::new(0.0, block.buffer().height().ceil()),
            }));
        }
    }
}

/// Parley adds the Han fallbacks to the query of every script, so this one key also serves kana,
/// and the full-width punctuation that Unicode counts as common to all scripts.
fn fallback_key() -> FallbackKey {
    FallbackKey::new(Script::from_bytes(*b"Hani"), None)
}

fn keep_fallback(collection: &mut Collection, face: &'static [u8]) {
    let key = fallback_key();
    if face.is_empty() || collection.fallback_families(key).next().is_some() {
        return;
    }
    let families = collection.register_fonts(Blob::new(Arc::new(face)), None);
    collection.append_fallbacks(key, families.into_iter().map(|(family, _)| family));
}

/// The advance of `ch` in [`JAPANESE_FONT`], in ems, or `None` when that face lacks it.
pub(crate) fn advance_em(ch: char) -> Option<f32> {
    static FACE: OnceLock<Option<FontArc>> = OnceLock::new();
    let face = FACE
        .get_or_init(|| FontArc::try_from_slice(JAPANESE_FONT).ok())
        .as_ref()?;
    let glyph = face.glyph_id(ch);
    if glyph.0 == 0 {
        return None;
    }
    Some(face.h_advance_unscaled(glyph) / face.units_per_em()?)
}

#[cfg(test)]
mod tests {
    use bevy::text::{load_font_assets_into_font_collection, Font};
    use parley::{FontFamily, LayoutContext, LineHeight, PositionedLayoutItem, StyleProperty};

    use super::*;
    use crate::ui_font::{DEJAVU_SANS_MONO, LIST_FONT, MENU_FONT};

    /// Every character that code page 932 spells with two bytes, plus the half-width katakana.
    /// The kana and kanji of the game's English text tables are among them.
    fn shift_jis_characters() -> Vec<char> {
        let mut out: Vec<char> = ('\u{FF61}'..='\u{FF9F}').collect();
        for lead in (0x81..=0x9Fu8).chain(0xE0..=0xFC) {
            for trail in 0x40..=0xFCu8 {
                let bytes = [lead, trail];
                let (text, malformed) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(&bytes);
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    // The user-defined area decodes to private use, which no face draws.
                    (Some(ch), None) if !malformed && !('\u{E000}'..='\u{F8FF}').contains(&ch) => {
                        out.push(ch)
                    }
                    _ => {}
                }
            }
        }
        out
    }

    struct Line {
        /// The glyph id and face bytes of each drawn glyph.
        glyphs: Vec<(u32, Vec<u8>)>,
        advances: Vec<f32>,
        baseline: f32,
        height: f32,
    }

    struct Shaper {
        fonts: FontCx,
        layout: LayoutContext<()>,
        primary: String,
    }

    impl Shaper {
        fn new(primary: &'static [u8], fallback: &'static [u8]) -> Self {
            let mut fonts = FontCx::default();
            let families = fonts
                .collection
                .register_fonts(Blob::new(Arc::new(primary)), None);
            let primary = fonts
                .collection
                .family_name(families[0].0)
                .expect("primary family")
                .to_string();
            keep_fallback(&mut fonts.collection, fallback);
            Self {
                fonts,
                layout: LayoutContext::new(),
                primary,
            }
        }

        fn shape(&mut self, text: &str) -> Line {
            let mut builder = self
                .layout
                .ranged_builder(&mut self.fonts.context, text, 1.0, true);
            builder.push_default(StyleProperty::FontFamily(FontFamily::named(&self.primary)));
            builder.push_default(StyleProperty::FontSize(16.0));
            builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(1.2)));
            let mut layout = builder.build(text);
            layout.break_all_lines(None);
            let line = layout.lines().next().expect("one line");
            let mut out = Line {
                glyphs: Vec::new(),
                advances: Vec::new(),
                baseline: line.metrics().baseline,
                height: line.metrics().line_height,
            };
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(run) = item else {
                    continue;
                };
                let face = run.run().font().data.as_ref().to_vec();
                for glyph in run.glyphs() {
                    out.glyphs.push((glyph.id, face.clone()));
                    out.advances.push(glyph.advance);
                }
            }
            out
        }
    }

    #[test]
    fn every_shift_jis_character_resolves_to_a_glyph() {
        let characters = shift_jis_characters();
        assert!(characters.len() > 7_000, "{}", characters.len());
        let mut shaper = Shaper::new(DEJAVU_SANS_MONO, JAPANESE_FONT);
        let missing: Vec<String> = characters
            .into_iter()
            .filter(|ch| {
                let line = shaper.shape(&ch.to_string());
                line.glyphs.is_empty() || line.glyphs.iter().any(|(id, _)| *id == 0)
            })
            .map(|ch| format!("U+{:04X}", ch as u32))
            .collect();
        assert!(missing.is_empty(), "{} missing: {missing:?}", missing.len());
    }

    #[test]
    fn latin_text_keeps_its_face_and_metrics() {
        for primary in [DEJAVU_SANS_MONO, LIST_FONT, MENU_FONT] {
            let mut plain = Shaper::new(primary, &[]);
            let mut with_fallback = Shaper::new(primary, JAPANESE_FONT);
            let latin = "Shadecheck: 1,000 gil\u{2026} \u{2605}";
            let (before, after) = (plain.shape(latin), with_fallback.shape(latin));
            assert!(after.glyphs.iter().all(|(_, face)| face == primary));
            assert!(before.glyphs == after.glyphs);
            assert_eq!(before.advances, after.advances);
            assert_eq!(
                (before.baseline, before.height),
                (after.baseline, after.height)
            );

            let mixed = with_fallback.shape("Ab \u{3042}\u{6F22}\u{FF76}");
            assert!(mixed.glyphs.iter().any(|(_, face)| face == JAPANESE_FONT));
            assert!(mixed.glyphs.iter().all(|(id, _)| *id != 0));
            assert!(
                (mixed.baseline - after.baseline).abs() <= 1.0,
                "{} {}",
                mixed.baseline,
                after.baseline
            );
            assert_eq!(mixed.height, after.height);
        }
    }

    #[test]
    fn a_missing_or_unreadable_face_still_starts() {
        for face in [&[][..], &b"not a font"[..]] {
            let mut app = App::new();
            app.init_resource::<FontCx>()
                .add_plugins(JapaneseFallbackPlugin { face });
            app.update();
            app.update();
            let mut fonts = app.world_mut().resource_mut::<FontCx>();
            assert!(fonts
                .collection
                .fallback_families(fallback_key())
                .next()
                .is_none());
        }
    }

    #[test]
    fn the_fallback_returns_after_a_font_asset_is_removed() {
        let mut app = App::new();
        app.init_resource::<Assets<Font>>()
            .init_resource::<FontCx>()
            .add_systems(PostUpdate, load_font_assets_into_font_collection)
            .add_plugins(JapaneseFallbackPlugin::default());
        let handle = app
            .world_mut()
            .resource_mut::<Assets<Font>>()
            .add(Font::from_bytes(DEJAVU_SANS_MONO.to_vec()));
        app.update();
        app.world_mut()
            .resource_mut::<Assets<Font>>()
            .remove(handle.id());
        app.update();
        let mut fonts = app.world_mut().resource_mut::<FontCx>();
        assert_eq!(
            fonts.collection.fallback_families(fallback_key()).count(),
            1
        );
    }

    #[test]
    fn a_line_of_kana_measures_one_em_a_character() {
        assert_eq!(advance_em('\u{3042}'), Some(1.0));
        assert_eq!(advance_em('\u{FF76}'), Some(0.5));
        assert_eq!(advance_em('\u{E000}'), None);
        let width = crate::ui_font::list_text_width_px("\u{3042}\u{6F22}", 10.0);
        assert!((width - 20.0).abs() < 0.01, "{width}");
    }
}
