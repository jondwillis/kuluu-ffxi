use super::*;

pub(super) const FONT_BYTES: &[u8] =
    include_bytes!("../../../kuluu-render/assets/fonts/DejaVuSansCondensed-BoldOblique.ttf");

const CELL_WIDTH: f32 = 8.0;
const CELL_HEIGHT: f32 = 10.0;
const CAP_HEIGHT: f32 = 8.0;
const BASELINE: f32 = 9.0;
/// The dark band around each letter. The reference draws about 2.1 px under and 2.4 px beside a
/// 14 px capital in a 1280x720 window (docs/nameplate-outline-width-20261227.json).
const OUTLINE_UNITS: f32 = 1.3;
/// The share of the name colour that the band shows. The reference draws the band of a white name
/// (38, 38, 38) and that of a cyan name about (24, 38, 38)
/// (docs/nameplate-outline-width-20261227.json).
const OUTLINE_SHADE: f32 = 38.0 / 255.0;
/// The width cut from every upright stroke of the face, half from each side. A unit is 3 px across
/// and 1.7 px down in a 1280x720 window, so the face's 1.8 unit stems draw 5.6 px wide where the
/// reference's draw 3.5 (docs/nameplate-stroke-spacing-20261228.json).
const STEM_TRIM_UNITS: f32 = 0.65;

/// The letters' coverage with `trim` texels, whole or not, taken from the left and right of every
/// stroke. Rows are left alone, so the cap height and the level bars keep their size.
fn narrowed_coverage(coverage: &[u8], width: usize, trim: f32) -> Vec<u8> {
    let whole = trim.floor() as isize;
    let part = trim - whole as f32;
    coverage
        .chunks(width)
        .flat_map(|row| {
            let at = move |x: isize| {
                usize::try_from(x)
                    .ok()
                    .and_then(|x| row.get(x))
                    .map_or(0.0, |&ink| f32::from(ink))
            };
            (0..row.len() as isize).map(move |x| {
                let inside = (-whole..=whole).map(|step| at(x + step));
                let ends = [-1, 1].map(|side| {
                    let near = at(x + side * whole);
                    near + (at(x + side * (whole + 1)) - near) * part
                });
                inside
                    .chain(ends)
                    .fold(f32::from(u8::MAX), f32::min)
                    .round() as u8
            })
        })
        .collect()
}

/// The letters' coverage grown by `reach` texels in every direction, with a one texel soft rim.
/// Only a letter's rim texels grow, since a full texel among full ones adds nothing.
fn grown_coverage(coverage: &[u8], width: usize, reach: f32) -> Vec<u8> {
    let radius = reach.ceil() as isize;
    let brush: Vec<(isize, isize, f32)> = (-radius..=radius)
        .flat_map(|oy| (-radius..=radius).map(move |ox| (ox, oy)))
        .map(|(ox, oy)| (ox, oy, reach + 0.5 - (ox as f32).hypot(oy as f32)))
        .filter(|&(_, _, share)| share > 0.0)
        .map(|(ox, oy, share)| (ox, oy, share.min(1.0)))
        .collect();
    let height = coverage.len() / width;
    let at = |x: isize, y: isize| {
        let inside = x >= 0 && y >= 0 && x < width as isize && y < height as isize;
        inside.then(|| y as usize * width + x as usize)
    };
    let mut grown = coverage.to_vec();
    for (index, &ink) in coverage.iter().enumerate() {
        let (x, y) = ((index % width) as isize, (index / width) as isize);
        let inner = ink == u8::MAX
            && [(-1, 0), (1, 0), (0, -1), (0, 1)]
                .iter()
                .all(|&(ox, oy)| at(x + ox, y + oy).is_some_and(|i| coverage[i] == u8::MAX));
        if ink == 0 || inner {
            continue;
        }
        for &(ox, oy, share) in &brush {
            if let Some(target) = at(x + ox, y + oy) {
                let value = (f32::from(ink) * share).round() as u8;
                grown[target] = grown[target].max(value);
            }
        }
    }
    grown
}

/// Use enough texels for the largest projected axis, including display scaling.
/// All reduced-depth plates share this density to avoid rerasterizing during movement.
pub(super) fn density_for_viewport(viewport: Option<UVec2>) -> u16 {
    let viewport = viewport.unwrap_or(UVec2::new(1280, 720));
    (viewport.max_element() as f32 * NAME_SCREEN_SCALE)
        .ceil()
        .clamp(1.0, 128.0) as u16
}

pub(super) fn rasterize(
    font: &FontArc,
    request: &RasterKey,
    icons: &crate::nameplate_icons::NameplateIcons,
) -> PlateImage {
    let text = request.text.as_str();
    let color = request.color;
    let hp_pct = request.hp;
    let markers = request.markers.as_slice();
    let linkshell_tint = request.linkshell_tint;
    let t = f32::from(request.owned_density.max(1));
    let reference = font.glyph_id('A');
    let cap = font
        .outline(reference)
        .expect("bundled font has a capital A");
    let cap_height = (cap.bounds.max.y - cap.bounds.min.y).abs();
    let scale = PxScale {
        x: CELL_WIDTH * t * font.height_unscaled() / font.h_advance_unscaled(reference),
        y: CAP_HEIGHT * t * font.height_unscaled() / cap_height,
    };
    let scaled = font.as_scaled(scale);
    let (mut marks, marker_advance) = icon_run_units(markers, icons);
    let text_start = if marks.is_empty() {
        0.0
    } else {
        marker_advance + 3.0
    };
    let mut pen = text_start * t;
    let mut glyphs = Vec::with_capacity(text.chars().count());
    let mut left = 0.0_f32;
    let mut top = 0.0_f32;
    let mut right = 0.0_f32;
    let mut bottom = CELL_HEIGHT * t;
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        let glyph = ab_glyph::Glyph {
            id,
            scale,
            position: ab_glyph::point(pen, BASELINE * t),
        };
        if let Some(outline) = scaled.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            left = left.min(bounds.min.x);
            top = top.min(bounds.min.y);
            right = right.max(bounds.max.x);
            bottom = bottom.max(bounds.max.y);
            glyphs.push(outline);
        }
        pen += if ch == ' ' {
            3.0 * t
        } else {
            scaled.h_advance(id)
        };
    }
    if markers.contains(&kuluu_render_ui::nameplate_marker::glyph::JOB_MASTER_CROWN) {
        marks.extend(crown_units(pen / t / 2.0, icons));
    }
    for mark in &marks {
        left = left.min(mark.x_units * t);
        top = top.min(mark.y_units * t);
        right = right.max((mark.x_units + mark.width_units) * t);
        bottom = bottom.max((mark.y_units + mark.height_units) * t);
    }
    right = right.max(pen);
    let radius = (OUTLINE_UNITS * t).ceil() as i32;
    let pad = radius as f32 + 1.0;
    let origin = Vec2::new(pad - left.floor(), pad - top.floor());
    let width = (right.ceil() + origin.x + pad).max(1.0) as u32;
    let text_height = (bottom.ceil() + origin.y + pad).max(1.0) as u32;
    let strip = HpStrip {
        gap_px: (0.75 * t).ceil() as u32,
        bar_px: (1.5 * t).ceil().max(2.0) as u32,
    };
    let mut coverage = vec![0u8; (width * text_height) as usize];
    for glyph in glyphs {
        let bounds = glyph.px_bounds();
        glyph.draw(|x, y, alpha| {
            let x = bounds.min.x as i32 + x as i32 + origin.x as i32;
            let y = bounds.min.y as i32 + y as i32 + origin.y as i32;
            if x >= 0 && y >= 0 && x < width as i32 && y < text_height as i32 {
                let index = y as usize * width as usize + x as usize;
                coverage[index] = coverage[index].max((alpha * 255.0).round() as u8);
            }
        });
    }
    let coverage = narrowed_coverage(&coverage, width as usize, STEM_TRIM_UNITS / 2.0 * t);
    let grown = grown_coverage(&coverage, width as usize, OUTLINE_UNITS * t);
    let mut pixels = vec![0u8; (width * (text_height + strip.rows()) * 4) as usize];
    for y in 0..text_height as i32 {
        for x in 0..width as i32 {
            let index = (y as u32 * width + x as u32) as usize;
            let ink = coverage[index];
            let edge = grown[index];
            let ink_coverage = f32::from(ink) / 255.0;
            let band_coverage = (1.0 - ink_coverage) * f32::from(edge) / 255.0;
            let coverage = ink_coverage + band_coverage;
            let alpha = coverage * f32::from(color[3]) / 255.0;
            if alpha == 0.0 {
                continue;
            }
            let shade = (ink_coverage + band_coverage * OUTLINE_SHADE) / coverage;
            let pixel = &mut pixels[index * 4..index * 4 + 4];
            for channel in 0..3 {
                pixel[channel] = (f32::from(color[channel]) * shade).round() as u8;
            }
            pixel[3] = (alpha * 255.0).round() as u8;
        }
    }
    for mark in &marks {
        let Some(glyph) = icons.get(mark.code) else {
            continue;
        };
        blit_icon(
            &mut pixels,
            width,
            text_height,
            &glyph.sprite,
            (origin.x + mark.x_units * t).round() as i32,
            (origin.y + mark.y_units * t).round() as i32,
            (mark.width_units * t).round().max(1.0) as u32,
            (mark.height_units * t).round().max(1.0) as u32,
            icon_tint(mark.code, linkshell_tint),
        );
    }
    PlateImage {
        line_lift_px: -CELL_HEIGHT * t / 2.0,
        name_region: PulseRegion::of_texels(
            Vec2::new(
                origin.x + text_start * t - radius as f32,
                origin.y - radius as f32,
            ),
            Vec2::new(
                origin.x + pen + radius as f32,
                origin.y + CELL_HEIGHT * t + radius as f32,
            ),
            UVec2::new(width, text_height + strip.rows()),
        ),
        ..finish_plate(
            pixels,
            width,
            text_height,
            hp_pct,
            strip,
            origin.y + CELL_HEIGHT * t / 2.0,
            NAME_LINE_HEIGHT_UNITS * t,
            true,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> FontArc {
        FontArc::try_from_slice(FONT_BYTES).unwrap()
    }

    fn request(text: &str, density: u16, color: [u8; 4]) -> RasterKey {
        RasterKey {
            text: text.into(),
            color,
            hp: None,
            markers: Vec::new(),
            linkshell_tint: [0; 4],
            shape_group: false,
            owned_density: density,
            icon_revision: 0,
            font_identity: 0,
        }
    }

    #[test]
    fn lettering_providers_are_exclusive_and_comparison_is_explicit() {
        let mut baseline = App::new();
        baseline.add_plugins(NameplateLetteringPlugins);
        assert_eq!(
            *baseline.world().resource::<NameplateLettering>(),
            NameplateLettering::Owned
        );
        let face = &baseline.world().resource::<OwnedNameplateFont>().0;
        assert!(
            face.h_advance_unscaled(face.glyph_id('i'))
                < face.h_advance_unscaled(face.glyph_id('M'))
        );
        assert!(!baseline.world().contains_resource::<BillboardFont>());
        let mut comparison = App::new();
        comparison.add_plugins(
            NameplateLetteringPlugins
                .build()
                .disable::<BaselineNameplateLetteringPlugin>()
                .add(ClientDatNameplateLetteringPlugin),
        );
        assert_eq!(
            *comparison.world().resource::<NameplateLettering>(),
            NameplateLettering::ShapeGroup
        );
        let conflict = std::panic::catch_unwind(|| {
            let mut app = App::new();
            app.add_plugins((
                BaselineNameplateLetteringPlugin,
                ClientDatNameplateLetteringPlugin,
            ));
        });
        assert!(conflict.is_err());
        let reverse_conflict = std::panic::catch_unwind(|| {
            let mut app = App::new();
            app.add_plugins((
                ClientDatNameplateLetteringPlugin,
                BaselineNameplateLetteringPlugin,
            ));
        });
        assert!(reverse_conflict.is_err());
    }

    #[test]
    fn owned_provider_preserves_explicit_face_and_shared_typography() {
        let shared = BillboardFont::from_world(&mut World::new()).0;
        let selected = Arc::new(font());
        let mut app = App::new();
        app.insert_resource(BillboardFont(shared.clone()))
            .insert_resource(OwnedNameplateFont(selected.clone()))
            .add_plugins(NameplateLetteringPlugins);
        assert!(Arc::ptr_eq(
            &shared,
            &app.world().resource::<BillboardFont>().0
        ));
        assert!(Arc::ptr_eq(
            &selected,
            &app.world().resource::<OwnedNameplateFont>().0
        ));
        let mut comparison = App::new();
        comparison.add_plugins(ClientDatNameplateLetteringPlugin);
        assert!(!comparison.world().contains_resource::<OwnedNameplateFont>());
    }

    #[test]
    fn physical_viewport_density_scales_without_depth_dependent_rebuilds() {
        assert_eq!(density_for_viewport(Some(UVec2::new(1280, 720))), 3);
        assert_eq!(density_for_viewport(Some(UVec2::new(2560, 1440))), 6);
        assert_eq!(density_for_viewport(Some(UVec2::new(5120, 2880))), 12);
    }

    #[test]
    fn owned_lettering_needs_no_client_letter_or_marker_provider() {
        let icons = crate::nameplate_icons::NameplateIcons::default();
        for text in ["Shadecheck", "Isakoth", "Atmacite Refiner", "caf\u{e9}"] {
            for density in [3, 6, 12] {
                let plate = rasterize(&font(), &request(text, density, [255; 4]), &icons);
                assert!(plate.window_shaped);
                assert_eq!(plate.line_px, 8.0 * f32::from(density));
                assert_eq!(plate.line_lift_px, -5.0 * f32::from(density));
                let image = &plate.image;
                let data = image.data.as_ref().unwrap();
                assert!(data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0] == 255 && p[3] == 255));
                for y in 0..image.height() {
                    assert_eq!(data[(y * image.width() * 4 + 3) as usize], 0);
                    assert_eq!(
                        data[((y * image.width() + image.width() - 1) * 4 + 3) as usize],
                        0
                    );
                }
            }
        }
    }

    #[test]
    fn diffuse_opacity_modulates_both_ink_and_outline() {
        let icons = crate::nameplate_icons::NameplateIcons::default();
        for alpha in [0, 64, 128, 255] {
            let plate = rasterize(&font(), &request("Name", 6, [255, 255, 255, alpha]), &icons);
            let data = plate.image.data.as_ref().unwrap();
            assert_eq!(
                data.as_chunks::<4>().0.iter().map(|p| p[3]).max(),
                Some(alpha)
            );
            if alpha == 0 {
                assert!(data.iter().all(|v| *v == 0));
            } else {
                assert!(data
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0] == 38 && p[3] > 0));
            }
        }
    }

    /// The band of a white name is dark grey, and a coloured name tints it.
    #[test]
    fn the_outline_shows_a_share_of_the_name_colour() {
        let icons = crate::nameplate_icons::NameplateIcons::default();
        for (name, band) in [
            ([255, 255, 255, 255], [38, 38, 38]),
            ([160, 255, 255, 255], [24, 38, 38]),
        ] {
            let plate = rasterize(&font(), &request("Name", 6, name), &icons);
            let data = plate.image.data.as_ref().unwrap();
            let darkest = data
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] == 255)
                .min_by_key(|p| p[1])
                .expect("solid band");
            assert_eq!(darkest[..3], band);
        }
    }

    /// Gated on a retail install (self-skips). Loading markers alone, the
    /// job-master run sits above the owned name without widening the plate.
    #[test]
    fn the_job_master_crown_raises_the_owned_plate_without_widening_it() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut icons = crate::nameplate_icons::NameplateIcons::default();
        let codes = crate::nameplate_icons::marker_codes();
        assert!(kuluu_render_ui::ui_element_atlas::read_ui_dats(&root)
            .into_iter()
            .any(|(_, bytes)| icons.load_from_dat(&bytes, &codes)));
        assert!(!icons.spells("Surveythrr"));
        use kuluu_render_ui::nameplate_marker::glyph;
        let plate = |markers: &[u8]| {
            let mut key = request("Surveythrr", 3, [u8::MAX; 4]);
            key.markers = markers.to_vec();
            rasterize(&font(), &key, &icons)
        };
        let bare = plate(&[glyph::BAZAAR]);
        let crowned = plate(&[glyph::BAZAAR, glyph::JOB_MASTER_CROWN]);
        assert_eq!(bare.image.width(), crowned.image.width());
        assert!(crowned.image.height() > bare.image.height());
        assert!(crowned.text_center_y_px > bare.text_center_y_px);
        let alone = plate(&[glyph::JOB_MASTER_CROWN]);
        assert!(alone.image.width() < crowned.image.width());
    }

    /// The cell top is the plate anchor and the cap baseline sits `BASELINE`
    /// units below it, so the empty cell row under the baseline is the only
    /// slack between the glyph bottom and the anchor-relative cell bottom.
    #[test]
    fn the_glyph_baseline_sits_a_fixed_distance_below_the_anchored_cell_top() {
        let icons = crate::nameplate_icons::NameplateIcons::default();
        for density in [3_u16, 6, 12] {
            let t = f32::from(density);
            let plate = rasterize(&font(), &request("HEH", density, [255; 4]), &icons);
            assert_eq!(plate.line_lift_px, -CELL_HEIGHT * t / 2.0);
            // The opaque outline extends the ink below the baseline.
            let outline = (OUTLINE_UNITS * t).ceil();
            let cell_top = plate.text_center_y_px - CELL_HEIGHT * t / 2.0;
            let width = plate.image.width() as usize;
            let data = plate.image.data.as_ref().expect("plate pixels");
            let ink_bottom = (0..plate.image.height() as usize)
                .rev()
                .find(|&y| (0..width).any(|x| data[(y * width + x) * 4 + 3] == u8::MAX))
                .expect("opaque ink") as f32
                + 1.0;
            assert!(
                (ink_bottom - cell_top - BASELINE * t).abs() <= outline + 1.0,
                "baseline {} at density {density}",
                ink_bottom - cell_top
            );
        }
    }

    #[test]
    fn narrowing_takes_the_trim_from_each_side_of_a_stroke() {
        let row = [0, 0, 255, 255, 255, 255, 255, 255, 0, 0];
        for trim in [0.0_f32, 0.5, 1.0, 1.5] {
            let narrowed = narrowed_coverage(&row, row.len(), trim);
            let ink: f32 = narrowed.iter().map(|&v| f32::from(v) / 255.0).sum();
            assert!((ink - (6.0 - 2.0 * trim)).abs() < 0.02, "{ink} at {trim}");
        }
    }

    /// The upright of an 'l' draws about as wide as the reference's 3.5 px at 3 px a unit.
    #[test]
    fn an_upright_stroke_is_as_wide_as_the_reference_draws_it() {
        let icons = crate::nameplate_icons::NameplateIcons::default();
        let plate = rasterize(&font(), &request("l", 12, [255; 4]), &icons);
        let width = plate.image.width() as usize;
        let data = plate.image.data.as_ref().expect("plate pixels");
        let lit: Vec<usize> = data
            .as_chunks::<4>()
            .0
            .chunks(width)
            .map(|row| row.iter().filter(|p| p[0] >= 128).count())
            .filter(|&count| count > 0)
            .collect();
        let units = lit[lit.len() / 2] as f32 / 12.0;
        assert!((1.0..=1.35).contains(&units), "{units} units");
    }

    /// The band under the feet of a flat-bottomed letter keeps its share of the letter height at
    /// every window size.
    #[test]
    fn the_outline_keeps_its_width_in_units_at_every_density() {
        let icons = crate::nameplate_icons::NameplateIcons::default();
        for density in [2_u16, 3, 6, 12] {
            let plate = rasterize(&font(), &request("H", density, [255; 4]), &icons);
            let width = plate.image.width() as usize;
            let data = plate.image.data.as_ref().expect("plate pixels");
            // (light above the band's shade, alpha) down column `x`.
            let column = |x: usize| {
                data.as_chunks::<4>()
                    .0
                    .iter()
                    .skip(x)
                    .step_by(width)
                    .map(|p| {
                        let light = f32::from(p[0]) / 255.0;
                        let ink = ((light - OUTLINE_SHADE) / (1.0 - OUTLINE_SHADE)).max(0.0);
                        (ink, f32::from(p[3]) / 255.0)
                    })
            };
            let last_ink = |x: usize| column(x).rposition(|(light, _)| light > 0.5);
            let foot = (0..width).filter_map(last_ink).max().expect("ink");
            let band = (0..width)
                .filter(|&x| last_ink(x) == Some(foot))
                .map(|x| {
                    column(x)
                        .skip(foot + 1)
                        .map(|(light, alpha)| (1.0 - light) * alpha)
                        .sum::<f32>()
                })
                .fold(0.0_f32, f32::max);
            let units = band / f32::from(density);
            assert!(
                (units - OUTLINE_UNITS).abs() <= 1.0 / f32::from(density),
                "{units} units at density {density}"
            );
        }
    }

    #[test]
    fn projected_dimensions_stay_stable_when_raster_density_doubles() {
        let icons = crate::nameplate_icons::NameplateIcons::default();
        let logical = |density| {
            let plate = rasterize(&font(), &request("Shadecheck", density, [255; 4]), &icons);
            Vec2::new(plate.image.width() as f32, plate.image.height() as f32) / f32::from(density)
        };
        let low = logical(3);
        for density in [6, 12] {
            assert!((logical(density) - low).abs().max_element() < 2.0);
        }
    }
}
