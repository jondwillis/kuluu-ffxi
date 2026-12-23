//! The retail icon glyphs the nameplate prefixes to a name, decoded from the
//! `font    fontshp ` shape group and kept as raw RGBA so they can be composited
//! straight into the billboard texture.
//!
//! research/XIClient/src/XIClient/source/Rendering/Active/CXiActorNameDraw.cpp `GetActorNameGlyphData` — the
//! on-screen size of a glyph is its quad's vertex
//! span, not the texture crop, and the crop comes off a separate sheet.

use bevy::prelude::*;
use ffxi_dat::ui_element::{find_ui_element_group, ui_sprite, UiSprite};

use kuluu_render_ui::nameplate_marker::FIRST_GLYPH_CODE;
use kuluu_render_ui::owned_marker_art::{owned_marker_rgba, OWNED_MARKER_SIZE};
use kuluu_render_ui::ui_element_atlas::{read_ui_dats, UiElementDatRoot};

const FONT_SHAPE_GROUP: &str = "font    fontshp ";

/// One icon glyph: the pixels to sample and the on-screen box retail draws them
/// into, in the same glyph units as the name text.
pub struct IconGlyph {
    pub sprite: UiSprite,

    /// `GetActorNameGlyphData` — the drawn size is the quad's vertex span
    /// less one, in glyph units.
    pub width_units: f32,
    pub height_units: f32,

    /// `GetActorNameGlyphData` — the quad's top-left bound, which offsets
    /// the glyph against the text line.
    pub x_offset_units: f32,
    pub y_offset_units: f32,
}

/// The letter cell every icon is sized against. Retail measures both from the
/// same shape group and lays them out in one run, so the only honest way to
/// scale an icon against *our* font is the ratio of the two DAT boxes.
#[derive(Debug, Clone, Copy)]
pub struct LetterCell {
    pub width_units: f32,
    pub height_units: f32,
    pub y_offset_units: f32,
}

/// A capital letter — every A..Z shares one cell in the retail shape group, so
/// any of them measures it.
pub const REFERENCE_LETTER: u8 = b'A';

#[derive(Resource, Default)]
pub struct NameplateIcons {
    glyphs: std::collections::HashMap<u8, IconGlyph>,
    letter_cell: Option<LetterCell>,
    loaded: bool,
    revision: u64,
    includes_letters: bool,
}

impl NameplateIcons {
    /// Advances on every load and invalidation, so cached plates know to re-raster.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    fn invalidate(&mut self) {
        let revision = self.revision.wrapping_add(1);
        *self = Self {
            revision,
            ..Self::default()
        };
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded
    }

    pub fn get(&self, code: u8) -> Option<&IconGlyph> {
        self.glyphs.get(&code)
    }

    /// The retail letter cell the icon boxes are proportioned against.
    pub fn letter_cell(&self) -> Option<LetterCell> {
        self.letter_cell
    }

    /// Whether every character of `text` has a letter glyph in the group, so
    /// the name can be drawn from the game's own cells.
    pub fn spells(&self, text: &str) -> bool {
        self.loaded
            && !text.is_empty()
            && text.bytes().all(|code| {
                (FIRST_GLYPH_CODE..=LAST_LETTER_CODE).contains(&code)
                    && self.glyphs.contains_key(&code)
            })
    }

    pub fn load_from_dat(&mut self, dat_bytes: &[u8], codes: &[u8]) -> bool {
        let Some(group) = find_ui_element_group(dat_bytes, FONT_SHAPE_GROUP) else {
            return false;
        };
        let cell = |code: u8| -> Option<(f32, f32, f32, f32)> {
            let index = usize::from(code - FIRST_GLYPH_CODE);
            let component = group
                .elements
                .get(index)
                .and_then(|e| e.components.first())?;
            let [top_left, top_right, bottom_left, _] = component.positions;
            // `GetActorNameGlyphData` — the drawn box is the vertex span
            // less one.
            Some((
                f32::from(top_right.0 - top_left.0 - 1),
                f32::from(bottom_left.1 - top_left.1 - 1),
                f32::from(top_left.0),
                f32::from(top_left.1),
            ))
        };

        self.includes_letters = codes.contains(&REFERENCE_LETTER);
        self.letter_cell = if self.includes_letters {
            let Some((w, h, _, y)) = cell(REFERENCE_LETTER) else {
                return false;
            };
            Some(LetterCell {
                width_units: w,
                height_units: h,
                y_offset_units: y,
            })
        } else {
            // Marker proportions use the observed cell without reading its letter artwork.
            Some(LetterCell {
                width_units: 8.0,
                height_units: 10.0,
                y_offset_units: 0.0,
            })
        };

        for &code in codes {
            let index = usize::from(code - FIRST_GLYPH_CODE);
            let Some((width_units, height_units, x_offset_units, y_offset_units)) = cell(code)
            else {
                continue;
            };
            let owned = owned_marker_rgba(code).map(|rgba| UiSprite {
                width: OWNED_MARKER_SIZE,
                height: OWNED_MARKER_SIZE,
                rgba,
            });
            let Some(sprite) = owned.or_else(|| ui_sprite(dat_bytes, FONT_SHAPE_GROUP, index))
            else {
                continue;
            };
            self.glyphs.insert(
                code,
                IconGlyph {
                    sprite,
                    width_units,
                    height_units,
                    x_offset_units,
                    y_offset_units,
                },
            );
        }
        self.loaded = !self.glyphs.is_empty();
        self.revision = self.revision.wrapping_add(1);
        self.loaded
    }
}

/// The last code of the group's printable ASCII run, which starts at
/// [`FIRST_GLYPH_CODE`].
pub const LAST_LETTER_CODE: u8 = 0x7E;

/// Every glyph a plate can draw: the marker icons and the letter run.
pub(crate) fn plate_codes() -> Vec<u8> {
    let mut codes = marker_codes().to_vec();
    codes.extend(FIRST_GLYPH_CODE..=LAST_LETTER_CODE);
    codes
}

/// Every glyph `nameplate_marker` can emit. Loading is one pass over the shape
/// group, so the set is enumerated rather than faulted in per plate.
pub(crate) fn marker_codes() -> [u8; 32] {
    use kuluu_render_ui::nameplate_marker::glyph::*;
    [
        PLAY_ONLINE,
        LINKDEAD,
        AWAY,
        SEEKING,
        LINKSHELL,
        GM_1,
        GM_4,
        GM_5,
        GM_6,
        GM_7,
        GM_8,
        BAZAAR,
        NEW_PLAYER,
        MENTOR,
        AUTO_PARTY,
        LEVEL_SYNC,
        NATION_SAN_DORIA,
        NATION_BASTOK,
        NATION_WINDURST,
        NATION_BEAUFORT,
        NATION_RABANASTRE,
        BESIEGED_EVEN,
        BESIEGED_ODD,
        MONSTROSITY,
        NPC_INFO,
        JOB_MASTER,
        JOB_MASTER_TAIL,
        FLAMME,
        BELLIGERENT,
        NPC_AWAY_5,
        NPC_AWAY_6,
        NPC_AWAY_7,
    ]
}

pub fn load_nameplate_icons_system(
    mut icons: ResMut<NameplateIcons>,
    dat_root: Res<UiElementDatRoot>,
    lettering: Option<Res<crate::nameplate_billboard::NameplateLettering>>,
) {
    let letters = lettering
        .as_deref()
        .is_some_and(|mode| *mode == crate::nameplate_billboard::NameplateLettering::ShapeGroup);
    if dat_root.is_changed() || (icons.is_loaded() && icons.includes_letters != letters) {
        icons.invalidate();
    }
    if icons.is_loaded() {
        return;
    }
    let Some(root) = dat_root.0.as_ref() else {
        return;
    };
    let codes = if letters {
        plate_codes()
    } else {
        marker_codes().to_vec()
    };
    for (id, bytes) in read_ui_dats(root) {
        if icons.load_from_dat(&bytes, &codes) {
            info!(
                glyphs = icons.glyphs.len(),
                dat = id,
                "loaded retail nameplate icon glyphs"
            );
            return;
        }
    }
}

pub struct NameplateIconsPlugin;

impl Plugin for NameplateIconsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NameplateIcons>().add_systems(
            Update,
            load_nameplate_icons_system
                .before(crate::nameplate_billboard::update_nameplate_billboards_system),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn retail_dats() -> Vec<Vec<u8>> {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return Vec::new();
        };
        read_ui_dats(&root)
            .into_iter()
            .map(|(_, bytes)| bytes)
            .collect()
    }

    #[test]
    fn source_and_provider_changes_invalidate_loaded_glyphs_and_advance_revision() {
        use crate::nameplate_billboard::NameplateLettering;
        let mut app = App::new();
        app.init_resource::<UiElementDatRoot>()
            .insert_resource(NameplateLettering::Owned)
            .add_plugins(NameplateIconsPlugin);
        app.update();
        let seed = |app: &mut App, letters| {
            let mut icons = app.world_mut().resource_mut::<NameplateIcons>();
            icons.loaded = true;
            icons.includes_letters = letters;
            icons.glyphs.insert(
                kuluu_render_ui::nameplate_marker::glyph::NEW_PLAYER,
                IconGlyph {
                    sprite: UiSprite {
                        width: 1,
                        height: 1,
                        rgba: vec![255; 4],
                    },
                    width_units: 15.0,
                    height_units: 15.0,
                    x_offset_units: 0.0,
                    y_offset_units: -2.0,
                },
            );
            icons.revision
        };
        let first = seed(&mut app, false);
        app.update();
        assert!(app.world().resource::<NameplateIcons>().is_loaded());
        assert_eq!(app.world().resource::<NameplateIcons>().revision(), first);
        app.world_mut()
            .insert_resource(NameplateLettering::ShapeGroup);
        app.update();
        let icons = app.world().resource::<NameplateIcons>();
        assert!(!icons.is_loaded());
        assert!(icons.glyphs.is_empty());
        assert!(icons.revision() > first);
        let comparison = seed(&mut app, true);
        app.world_mut().insert_resource(NameplateLettering::Owned);
        app.update();
        let icons = app.world().resource::<NameplateIcons>();
        assert!(!icons.is_loaded());
        assert!(icons.glyphs.is_empty());
        assert!(icons.revision() > comparison);
        let owned = seed(&mut app, false);
        app.world_mut().insert_resource(UiElementDatRoot::default());
        app.update();
        let icons = app.world().resource::<NameplateIcons>();
        assert!(!icons.is_loaded());
        assert!(icons.glyphs.is_empty());
        assert!(icons.revision() > owned);
    }

    /// Gated on a retail install (self-skips). Every marker the selector can
    /// emit must resolve to a real glyph with a positive on-screen box.
    #[test]
    fn real_dat_resolves_every_marker_glyph() {
        let dats = retail_dats();
        if dats.is_empty() {
            return;
        }
        let codes = marker_codes();
        let mut icons = NameplateIcons::default();
        assert!(
            dats.iter().any(|b| icons.load_from_dat(b, &codes)),
            "the font shape group must resolve from the retail UI DATs"
        );

        assert!(!icons.spells("Name"));
        assert!(icons.get(REFERENCE_LETTER).is_none());
        for code in codes {
            let glyph = icons
                .get(code)
                .unwrap_or_else(|| panic!("marker glyph 0x{code:02X} missing"));
            assert!(
                glyph.width_units > 0.0 && glyph.height_units > 0.0,
                "marker glyph 0x{code:02X} has an empty box"
            );
            assert!(
                glyph.sprite.width > 0 && glyph.sprite.height > 0,
                "marker glyph 0x{code:02X} has no pixels"
            );
        }
    }

    /// The explicit comparison provider retains the letter run: an 8-unit capital cell,
    /// a narrower `a`, and a descender that extends the cell downward.
    #[test]
    fn real_dat_resolves_the_letter_run() {
        let dats = retail_dats();
        if dats.is_empty() {
            return;
        }
        let mut icons = NameplateIcons::default();
        let codes = plate_codes();
        assert!(dats.iter().any(|b| icons.load_from_dat(b, &codes)));

        assert!(icons.spells("Home Point #1"));
        assert!(icons.spells("Rabid Wolf, I.M."));
        assert!(!icons.spells(""));
        assert!(!icons.spells("caf\u{e9}"));
        let width = |c: u8| icons.get(c).unwrap().width_units;
        let height = |c: u8| icons.get(c).unwrap().height_units;
        assert_eq!((width(b'S'), height(b'S')), (8.0, 10.0));
        assert_eq!(width(b'a'), 7.0);
        assert_eq!(height(b'g'), 12.0);
    }

    /// The icons are noticeably taller than a text line — retail draws them at
    /// roughly two line heights off the status sheet.
    #[test]
    fn real_dat_icons_are_taller_than_a_text_line() {
        let dats = retail_dats();
        if dats.is_empty() {
            return;
        }
        let mut icons = NameplateIcons::default();
        let codes = marker_codes();
        assert!(dats.iter().any(|b| icons.load_from_dat(b, &codes)));

        let pearl = icons
            .get(kuluu_render_ui::nameplate_marker::glyph::LINKSHELL)
            .unwrap();
        assert!(
            pearl.height_units > crate::nameplate_billboard::NAME_LINE_HEIGHT_UNITS,
            "pearl {} units vs an {} unit line",
            pearl.height_units,
            crate::nameplate_billboard::NAME_LINE_HEIGHT_UNITS
        );
    }
}
