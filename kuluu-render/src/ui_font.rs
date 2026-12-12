use std::sync::OnceLock;

use ab_glyph::{Font as _, FontArc};
use bevy::prelude::*;
use bevy::text::{Font, FontSource, TextFont};

// DejaVu Sans Mono (DejaVu license — see assets/fonts/DejaVu-LICENSE.txt). Bevy's
// built-in default is a FiraMono *subset* with no geometric shapes / arrows /
// symbols, so glyphs like ▶ render as tofu. This font covers them across the HUD.
pub const DEJAVU_SANS_MONO: &[u8] = include_bytes!("../assets/fonts/DejaVuSansMono.ttf");

#[derive(Resource, Default)]
pub struct UiFont(pub Handle<Font>);

pub fn load_ui_font(mut fonts: ResMut<Assets<Font>>, mut ui_font: ResMut<UiFont>) {
    // Parse errors surface later in the text pipeline under Parley; the
    // unit tests below gate the bundled bytes at build time instead.
    ui_font.0 = fonts.add(Font::from_bytes(DEJAVU_SANS_MONO.to_vec()));
}

pub fn apply_ui_font(
    ui_font: Res<UiFont>,
    entity_font: Option<Res<crate::entity_typography::EntityNameFont>>,
    scopes: Query<(), With<crate::entity_typography::EntityNameScope>>,
    mut q: Query<(&mut TextFont, Option<&ChildOf>), Added<TextFont>>,
) {
    if ui_font.0 == Handle::default() {
        return;
    }
    let ours = FontSource::Handle(ui_font.0.clone());
    for (mut text_font, parent) in &mut q {
        if entity_font.is_some() && parent.is_some_and(|parent| scopes.contains(parent.parent())) {
            continue;
        }
        if text_font.font != ours {
            text_font.font = ours.clone();
        }
    }
}

/// Monochrome stand-ins for the game's coloured element icons, in
/// [`ffxi_dat::dmsg::ELEMENT_ICON_BASE`] order. The bundled font draws each.
const ELEMENT_STAND_INS: [char; ffxi_dat::dmsg::ELEMENT_ICON_COUNT as usize] = [
    '\u{2668}', '\u{2744}', '\u{224B}', '\u{25C6}', '\u{26A1}', '\u{2652}', '\u{263C}', '\u{263D}',
];

pub(crate) fn element_stand_in_at(index: u8) -> Option<char> {
    ELEMENT_STAND_INS.get(usize::from(index)).copied()
}

fn element_stand_in(ch: char) -> Option<char> {
    let index = (ch as u32).checked_sub(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32)?;
    ELEMENT_STAND_INS.get(index as usize).copied()
}

/// `text` with the forms the bundled font lacks replaced by characters it
/// draws. Game text uses these in English lines: an ideographic space
/// becomes two spaces, a full-width ASCII form becomes its ASCII character
/// at single width, an element icon becomes its stand-in symbol, and a
/// katakana middle dot becomes a Latin middle dot.
///
/// A full-width bracket keeps the blank half of its cell as a space: the
/// reference draws `Teleport where?（Southern San d'Oria）` with a gap before
/// the opening parenthesis. A closing bracket that ends the text adds none.
pub fn drawable_text(text: &str) -> std::borrow::Cow<'_, str> {
    const IDEOGRAPHIC_SPACE: char = '\u{3000}';
    const FULL_WIDTH_FORMS: std::ops::RangeInclusive<char> = '\u{FF01}'..='\u{FF5E}';
    const FULL_WIDTH_OFFSET: u32 = 0xFEE0;
    const KATAKANA_MIDDLE_DOT: char = '\u{30FB}';
    const MIDDLE_DOT: char = '\u{00B7}';
    if !text.chars().any(|ch| {
        ch == IDEOGRAPHIC_SPACE
            || ch == KATAKANA_MIDDLE_DOT
            || FULL_WIDTH_FORMS.contains(&ch)
            || element_stand_in(ch).is_some()
    }) {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch == IDEOGRAPHIC_SPACE {
            out.push_str("  ");
        } else if ch == KATAKANA_MIDDLE_DOT {
            out.push(MIDDLE_DOT);
        } else if FULL_WIDTH_FORMS.contains(&ch) {
            let ascii = char::from_u32(ch as u32 - FULL_WIDTH_OFFSET).unwrap_or(ch);
            match ascii {
                '(' | '[' | '{' => {
                    out.push(' ');
                    out.push(ascii);
                }
                ')' | ']' | '}' => {
                    out.push(ascii);
                    out.push(' ');
                }
                _ => out.push(ascii),
            }
        } else if let Some(stand_in) = element_stand_in(ch) {
            out.push(stand_in);
        } else {
            out.push(ch);
        }
    }
    if matches!(
        text.chars().last(),
        Some('\u{FF09}' | '\u{FF3D}' | '\u{FF5D}')
    ) {
        out.pop();
    }
    out.into()
}

struct MonoMetrics {
    advance_em: f32,
    line_em: f32,
}

fn metrics() -> &'static MonoMetrics {
    static METRICS: OnceLock<MonoMetrics> = OnceLock::new();
    METRICS.get_or_init(|| {
        let font = FontArc::try_from_slice(DEJAVU_SANS_MONO)
            .expect("bundled DejaVuSansMono.ttf must parse as a valid TTF for ab_glyph");
        let upem = font
            .units_per_em()
            .expect("bundled DejaVuSansMono.ttf must declare units_per_em");
        MonoMetrics {
            advance_em: font.h_advance_unscaled(font.glyph_id('0')) / upem,
            line_em: font.height_unscaled() / upem,
        }
    })
}

/// Laid-out width of `text` at `font_size`, read from the bundled font's own
/// metrics. Exact rather than estimated because the HUD font is monospace, which
/// lets layout reserve room for a label's worst case (a countdown's longest
/// string, say) without a text-pipeline round trip.
pub fn text_width_px(text: &str, font_size: f32) -> f32 {
    text.chars().count() as f32 * metrics().advance_em * font_size
}

/// Fits the bundled monospaced UI face within a single-line width budget.
/// Callers clip text that still exceeds the budget at the minimum size.
pub fn fit_mono_font_size(text: &str, maximum: f32, minimum: f32, width: f32) -> f32 {
    let maximum = maximum.max(1.0);
    let minimum = minimum.clamp(1.0, maximum);
    let natural = text_width_px(text, maximum);
    if natural == 0.0 {
        maximum
    } else {
        (maximum * width.max(0.0) / natural).clamp(minimum, maximum)
    }
}

/// Height of one laid-out line at `font_size` — what a caller must clear to sit
/// something below a single-line label.
pub fn line_height_px(font_size: f32) -> f32 {
    metrics().line_em * font_size
}

#[cfg(test)]
mod tests {
    use super::*;
    use ab_glyph::FontArc;

    #[test]
    fn bundled_font_parses_for_ab_glyph() {
        assert!(FontArc::try_from_slice(DEJAVU_SANS_MONO).is_ok());
    }

    // text_width_px multiplies one advance by the char count, which only holds
    // while the bundled font is monospace across every glyph the HUD measures.
    #[test]
    fn wide_forms_fold_to_characters_the_font_draws() {
        let font = FontArc::try_from_slice(DEJAVU_SANS_MONO).expect("valid ttf");
        assert_eq!(font.glyph_id('\u{3000}').0, 0);
        assert_eq!(font.glyph_id('\u{FF10}').0, 0);
        let folded = drawable_text("\u{3000}Kupo\u{FF5E}\u{FF01} \u{FF11}\u{2605}");
        assert_eq!(folded, "  Kupo~! 1\u{2605}");
        assert!(folded.chars().all(|ch| font.glyph_id(ch).0 != 0));
        let icons: String = (0..ffxi_dat::dmsg::ELEMENT_ICON_COUNT)
            .filter_map(|i| char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32 + i))
            .collect();
        let stand_ins = drawable_text(&icons);
        assert_eq!(stand_ins.chars().count(), 8);
        assert!(stand_ins.chars().all(|ch| font.glyph_id(ch).0 != 0));
        assert_eq!(
            drawable_text("Teleport where?\u{FF08}Southern San d'Oria\u{FF09}"),
            "Teleport where? (Southern San d'Oria)"
        );
        assert_eq!(drawable_text("a\u{FF09}b"), "a) b");
        assert!(matches!(
            drawable_text("plain"),
            std::borrow::Cow::Borrowed("plain")
        ));
    }

    #[test]
    fn katakana_middle_dot_resolves_to_drawable_glyph() {
        let font = FontArc::try_from_slice(DEJAVU_SANS_MONO).expect("valid ttf");
        assert_eq!(font.glyph_id('\u{30FB}').0, 0);
        let drawn = drawable_text("Growth\u{30FB}\u{2605}\u{2606}\u{30FB}");
        assert_eq!(drawn, "Growth\u{00B7}\u{2605}\u{2606}\u{00B7}");
        assert!(drawn.chars().all(|ch| font.glyph_id(ch).0 != 0));
    }

    #[test]
    fn bundled_font_is_monospace_over_hud_glyphs() {
        let font = FontArc::try_from_slice(DEJAVU_SANS_MONO).expect("valid ttf");
        let upem = font.units_per_em().expect("units_per_em");
        let want = font.h_advance_unscaled(font.glyph_id('0')) / upem;
        for ch in ['0', '9', ':', 'h', 'm', 's', 'W', ' ', '…'] {
            let got = font.h_advance_unscaled(font.glyph_id(ch)) / upem;
            assert!(
                (got - want).abs() < f32::EPSILON,
                "'{ch}' advances {got} em, not {want} em"
            );
        }
    }

    #[test]
    fn text_width_scales_with_length_and_size() {
        let one = text_width_px("0", 10.0);
        assert!(one > 0.0);
        assert!((text_width_px("00000", 10.0) - one * 5.0).abs() < 1e-3);
        assert!((text_width_px("0", 20.0) - one * 2.0).abs() < 1e-3);
        assert!(line_height_px(10.0) > 10.0, "line box exceeds the em size");
    }

    #[test]
    fn a_long_item_title_fits_beside_badges_without_growing_short_titles() {
        let name = "Bottle of blazing buffalo vintage";
        let size = fit_mono_font_size(name, 13.0, 10.0, 245.0);
        assert!(size < 13.0 && size > 12.0);
        assert!((text_width_px(name, size) - 245.0).abs() < 0.001);
        assert_eq!(fit_mono_font_size("Warp ring", 13.0, 10.0, 245.0), 13.0);
        assert_eq!(fit_mono_font_size("", 13.0, 10.0, 0.0), 13.0);
        assert_eq!(fit_mono_font_size(name, 13.0, 10.0, 1.0), 10.0);
    }

    #[test]
    fn bundled_font_covers_hud_glyphs_that_tofu_in_firamono() {
        let font = FontArc::try_from_slice(DEJAVU_SANS_MONO).expect("valid ttf");
        // glyph_id 0 is .notdef (tofu). These render as [] in Bevy's default
        // FiraMono subset; the whole point of vendoring DejaVu is to cover them.
        for ch in ['▶', '▸', '»', '→', '↑', '↓', '…', '★'] {
            assert_ne!(
                font.glyph_id(ch).0,
                0,
                "DejaVu Sans Mono must cover U+{:04X} ({ch})",
                ch as u32
            );
        }
    }
}
