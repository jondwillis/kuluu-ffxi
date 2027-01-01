use std::sync::OnceLock;

use ab_glyph::{Font as _, FontArc, PxScale};
use bevy::ecs::component::Mutable;
use bevy::prelude::*;
use bevy::text::{Font, FontSource, TextFont};
use ffxi_proto::assist_channel::RankIcon;

// DejaVu Sans Mono (DejaVu license — see assets/fonts/DejaVu-LICENSE.txt). Bevy's
// built-in default is a FiraMono *subset* with no geometric shapes / arrows /
// symbols, so glyphs like ▶ render as tofu. This font covers them across the HUD.
pub const DEJAVU_SANS_MONO: &[u8] =
    include_bytes!("../../kuluu-render/assets/fonts/DejaVuSansMono.ttf");

/// The proportional bold oblique face of menu list labels.
pub const MENU_FONT: &[u8] =
    include_bytes!("../../kuluu-render/assets/fonts/DejaVuSansCondensed-BoldOblique.ttf");

/// The proportional upright face of list rows, the help bar, chat log lines and unboxed event
/// messages. The reference draws them proportional, and this face keeps most of its frames' line
/// widths within 0.95 to 1.05. It is DejaVu Sans with thicker vertical stems, which the
/// reference's heavier lettering needs; `scripts/embolden_list_face.py` holds the one weight setting.
pub const LIST_FONT: &[u8] = include_bytes!("../../kuluu-render/assets/fonts/KuluuListSans.ttf");

const BOLD_FONT: &[u8] = include_bytes!("../../kuluu-render/assets/fonts/DejaVuSansMono-Bold.ttf");

/// The face of HUD body text. At the [`crate::ui_style::text_size`] roles, bold stems are heavier
/// than the reference lettering (docs/ui-text-weight-measure-implement-084c-w152-20261224.json).
pub const UI_BODY_FONT: &[u8] = DEJAVU_SANS_MONO;

#[derive(Resource, Default)]
pub struct UiFont(pub Handle<Font>);

pub fn load_ui_font(mut fonts: ResMut<Assets<Font>>, mut ui_font: ResMut<UiFont>) {
    // Bevy's own default face is a FiraMono subset without the lenticular brackets, and a new
    // `TextFont` draws it until `apply_ui_font` runs; a span respawned each frame may never be reached.
    fonts
        .insert(AssetId::default(), Font::from_bytes(UI_BODY_FONT.to_vec()))
        .expect("the default font id has no generation to reject");
    // Parse errors surface later in the text pipeline under Parley; the
    // unit tests below gate the bundled bytes at build time instead.
    ui_font.0 = fonts.add(Font::from_bytes(UI_BODY_FONT.to_vec()));
}

/// Selects owned or client-install artwork for HUD roles with both providers.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HudCursorArt {
    #[default]
    Owned,
    ClientDat,
}

/// Selects the source of interface lettering: owned scalable type or client-install glyph art.
///
/// A world without this resource keeps installed glyph art, so presenters assembled without
/// a provider behave as before.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HudLettering {
    #[default]
    Owned,
    ClientDat,
}

/// Run condition for systems that read client glyph bitmaps for interface lettering.
pub fn client_dat_lettering(lettering: Option<Res<HudLettering>>) -> bool {
    lettering.is_none_or(|lettering| *lettering == HudLettering::ClientDat)
}

/// Typographic roles the owned provider publishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontRole {
    Body,
    Title,
    Number,
}

/// Bundled open-licence faces by role. Licences are recorded in `assets/fonts/SOURCES.md`.
#[derive(Resource, Default, Clone, Debug)]
pub struct HudFonts {
    body: Handle<Font>,
    title: Handle<Font>,
    number: Handle<Font>,
}

impl HudFonts {
    /// Whether the faces were published, so a second pass leaves them alone.
    pub fn is_published(&self) -> bool {
        self.body != Handle::default()
    }

    /// Publishes the body, title and number faces. Numbers share the body face.
    pub fn publish(&mut self, body: Handle<Font>, title: Handle<Font>) {
        self.number = body.clone();
        self.body = body;
        self.title = title;
    }

    pub fn handle(&self, role: FontRole) -> &Handle<Font> {
        match role {
            FontRole::Body => &self.body,
            FontRole::Title => &self.title,
            FontRole::Number => &self.number,
        }
    }
}

/// Owned face for a role, or `None` when the world keeps the installed lettering path.
pub fn owned_font(
    role: FontRole,
    lettering: Option<&HudLettering>,
    fonts: Option<&HudFonts>,
) -> Option<Handle<Font>> {
    if lettering != Some(&HudLettering::Owned) {
        return None;
    }
    let handle = fonts?.handle(role);
    (*handle != Handle::default()).then(|| handle.clone())
}

/// Builds a `TextFont` for a role: the owned face under `HudLettering::Owned`, otherwise the
/// default face, which [`load_ui_font`] makes [`UI_BODY_FONT`].
pub fn hud_text_font(
    role: FontRole,
    size: f32,
    lettering: Option<&HudLettering>,
    fonts: Option<&HudFonts>,
) -> TextFont {
    let mut font = TextFont::from_font_size(size);
    if let Some(handle) = owned_font(role, lettering, fonts) {
        font.font = bevy::text::FontSource::Handle(handle);
    }
    font
}

/// The body face: the owned role font under `HudLettering::Owned`, else the bundled default.
fn body_source(
    ui_font: &UiFont,
    lettering: Option<&HudLettering>,
    fonts: Option<&HudFonts>,
) -> Option<FontSource> {
    owned_font(FontRole::Body, lettering, fonts)
        .or_else(|| (ui_font.0 != Handle::default()).then(|| ui_font.0.clone()))
        .map(FontSource::Handle)
}

pub fn apply_ui_font(
    ui_font: Res<UiFont>,
    lettering: Option<Res<HudLettering>>,
    hud_fonts: Option<Res<HudFonts>>,
    entity_font: Option<Res<crate::entity_typography::EntityNameFont>>,
    scopes: Query<(), With<crate::entity_typography::EntityNameScope>>,
    mut q: Query<(&mut TextFont, Option<&ChildOf>), Added<TextFont>>,
) {
    let Some(ours) = body_source(&ui_font, lettering.as_deref(), hud_fonts.as_deref()) else {
        return;
    };
    for (mut text_font, parent) in &mut q {
        if entity_font.is_some() && parent.is_some_and(|parent| scopes.contains(parent.parent())) {
            continue;
        }
        if text_font.font != ours {
            text_font.font = ours.clone();
        }
    }
}

/// Moves text already on screen from the previous body face to the current one when the
/// lettering profile or the published fonts change.
pub fn reapply_ui_font_on_profile_change(
    ui_font: Res<UiFont>,
    lettering: Option<Res<HudLettering>>,
    hud_fonts: Option<Res<HudFonts>>,
    entity_font: Option<Res<crate::entity_typography::EntityNameFont>>,
    scopes: Query<(), With<crate::entity_typography::EntityNameScope>>,
    mut q: Query<(&mut TextFont, Option<&ChildOf>)>,
) {
    let changed = lettering.as_ref().is_some_and(|l| l.is_changed())
        || hud_fonts.as_ref().is_some_and(|f| f.is_changed());
    if !changed {
        return;
    }
    let Some(ours) = body_source(&ui_font, lettering.as_deref(), hud_fonts.as_deref()) else {
        return;
    };
    for (mut text_font, parent) in &mut q {
        if entity_font.is_some() && parent.is_some_and(|parent| scopes.contains(parent.parent())) {
            continue;
        }
        if text_font.font != ours {
            text_font.font = ours.clone();
        }
    }
}

/// One of the game's eight element icons, in
/// [`ffxi_dat::dmsg::ELEMENT_ICON_BASE`] order. Decoded game text keeps the
/// icon as one private-use character until the HUD lays the text out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementIcon {
    Fire,
    Ice,
    Wind,
    Earth,
    Lightning,
    Water,
    Light,
    Dark,
}

impl ElementIcon {
    const ALL: [Self; ffxi_dat::dmsg::ELEMENT_ICON_COUNT as usize] = [
        Self::Fire,
        Self::Ice,
        Self::Wind,
        Self::Earth,
        Self::Lightning,
        Self::Water,
        Self::Light,
        Self::Dark,
    ];

    pub fn from_index(index: u8) -> Option<Self> {
        Self::ALL.get(usize::from(index)).copied()
    }

    pub fn from_char(ch: char) -> Option<Self> {
        let index = (ch as u32).checked_sub(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32)?;
        Self::from_index(u8::try_from(index).ok()?)
    }

    /// A symbol the bundled font draws for this element. It stands for the icon
    /// in laid-out text; a HUD line that holds icon boxes draws the icon art
    /// instead.
    pub fn glyph(self) -> char {
        match self {
            Self::Fire => '\u{2668}',
            Self::Ice => '\u{2744}',
            Self::Wind => '\u{224B}',
            Self::Earth => '\u{25C6}',
            Self::Lightning => '\u{26A1}',
            Self::Water => '\u{2652}',
            Self::Light => '\u{263C}',
            Self::Dark => '\u{263D}',
        }
    }

    /// The width of an icon cell in digit advances. The reference advances
    /// 16 px for an icon and 9 px for a digit, and the icon art fills its
    /// cell (docs/element-icon-text-observations.json).
    pub const CELL_DIGITS: f32 = 16.0 / 9.0;

    /// The size of the box that a tinted run lays out for an icon, in ems of
    /// the bundled font: [`Self::CELL_DIGITS`] wide and as tall as the font
    /// ascent. The box sits on the baseline, so it never raises the line.
    pub fn cell_box_em() -> Vec2 {
        let metrics = metrics();
        Vec2::new(Self::CELL_DIGITS * metrics.advance_em, metrics.ascent_em)
    }

    /// The icon whose [`Self::cell`] is exactly `text`.
    pub fn from_cell(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|icon| icon.cell() == text)
    }

    /// The icon as laid-out text: its glyph and a no-break space. The pair
    /// fills one full-width cell, two monospace cells, as an ideographic
    /// space does. The reference advances 16 px for an icon and 9 px for a
    /// digit (docs/element-icon-text-observations.json). The no-break space
    /// also keeps the icon on the same line as the value after it.
    pub fn cell(self) -> String {
        [self.glyph(), NO_BREAK_SPACE].into_iter().collect()
    }
}

/// The game's ON or OFF mark, in the private-use characters of
/// [`ffxi_proto::text`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateMark {
    On,
    Off,
}

impl StateMark {
    pub const ALL: [Self; 2] = [Self::On, Self::Off];

    pub fn from_char(ch: char) -> Option<Self> {
        Self::ALL.into_iter().find(|mark| mark.ch() == ch)
    }

    pub fn ch(self) -> char {
        match self {
            Self::On => ffxi_proto::text::STATE_MARK_ON,
            Self::Off => ffxi_proto::text::STATE_MARK_OFF,
        }
    }

    /// The word the mark shows, which a sink without icon boxes draws.
    pub fn word(self) -> &'static str {
        match self {
            Self::On => "ON",
            Self::Off => "OFF",
        }
    }

    /// The reference OFF mark's width in digit advances: its disc overhangs to about 23 px
    /// against a 9 px digit (docs/dialog-symbol-observations.json nvjp6_ef29_ef2a).
    pub const OFF_CELL_DIGITS: f32 = 23.0 / 9.0;

    /// The mark's width in digit advances. ON takes an icon cell, OFF
    /// [`Self::OFF_CELL_DIGITS`].
    pub fn cell_digits(self) -> f32 {
        match self {
            Self::On => ElementIcon::CELL_DIGITS,
            Self::Off => Self::OFF_CELL_DIGITS,
        }
    }

    /// The box that a tinted run lays out for the mark, in ems of the bundled
    /// font, as tall as [`ElementIcon::cell_box_em`].
    pub fn cell_box_em(self) -> Vec2 {
        let metrics = metrics();
        Vec2::new(self.cell_digits() * metrics.advance_em, metrics.ascent_em)
    }
}

const NO_BREAK_SPACE: char = '\u{00A0}';

/// A piece of game text after [`drawable_runs`]: drawable text, one element
/// icon that the HUD draws in its own colour, one ON or OFF mark, or one mentor
/// rank flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextRun {
    Text(String),
    Element(ElementIcon),
    Mark(StateMark),
    Rank(RankIcon),
}

impl TextRun {
    /// The run as laid-out text. A rank flag has no stand-in glyph and keeps its
    /// marker, so a sink with icon boxes still finds it.
    pub fn drawn(&self) -> std::borrow::Cow<'_, str> {
        match self {
            Self::Text(text) => text.as_str().into(),
            Self::Element(icon) => icon.cell().into(),
            Self::Mark(mark) => mark.word().into(),
            Self::Rank(rank) => rank.marker().to_string().into(),
        }
    }
}

const IDEOGRAPHIC_SPACE: char = '\u{3000}';
const FULL_WIDTH_FORMS: std::ops::RangeInclusive<char> = '\u{FF01}'..='\u{FF5E}';
const KATAKANA_MIDDLE_DOT: char = '\u{30FB}';
const OPEN_LENTICULAR: char = '\u{3010}';
const CLOSE_LENTICULAR: char = '\u{3011}';

/// What stands in for the Japanese row-1 punctuation that the bundled faces lack
/// (Shift-JIS 0x8140..0x81FF). The full-width ASCII forms fold by offset instead.
const PUNCTUATION_FALLBACKS: [(char, &str); 39] = [
    ('\u{3001}', ", "),
    ('\u{3002}', ". "),
    ('\u{309B}', "\""),
    ('\u{309C}', "\u{00B0}"),
    ('\u{FFE3}', "\u{00AF}"),
    ('\u{FFE5}', "\u{00A5}"),
    ('\u{30FD}', "\""),
    ('\u{30FE}', "\""),
    ('\u{309D}', "\""),
    ('\u{309E}', "\""),
    ('\u{3003}', "\""),
    ('\u{4EDD}', "\""),
    ('\u{3005}', "\""),
    ('\u{3006}', "X"),
    ('\u{3007}', "\u{25CB}"),
    ('\u{30FC}', "\u{2015}"),
    ('\u{301C}', "~"),
    ('\u{2025}', ".."),
    ('\u{3014}', "["),
    ('\u{3015}', "]"),
    ('\u{3008}', "<"),
    ('\u{3009}', ">"),
    ('\u{300A}', "\u{00AB}"),
    ('\u{300B}', "\u{00BB}"),
    ('\u{300C}', "\u{2308}"),
    ('\u{300D}', "\u{230B}"),
    ('\u{300E}', "\u{2308}"),
    ('\u{300F}', "\u{230B}"),
    ('\u{203B}', "*"),
    ('\u{3012}', "T"),
    ('\u{3013}', "\u{25A0}"),
    ('\u{2103}', "\u{00B0}C"),
    ('\u{226A}', "\u{00AB}"),
    ('\u{226B}', "\u{00BB}"),
    ('\u{2225}', "||"),
    ('\u{2312}', "\u{25E0}"),
    ('\u{FFE0}', "\u{00A2}"),
    ('\u{FFE1}', "\u{00A3}"),
    ('\u{FFE2}', "\u{00AC}"),
];

fn punctuation_fallback(ch: char) -> Option<&'static str> {
    PUNCTUATION_FALLBACKS
        .iter()
        .find(|(from, _)| *from == ch)
        .map(|&(_, to)| to)
}

fn needs_folding(ch: char) -> bool {
    ch == IDEOGRAPHIC_SPACE
        || ch == KATAKANA_MIDDLE_DOT
        || FULL_WIDTH_FORMS.contains(&ch)
        || ch == OPEN_LENTICULAR
        || ch == CLOSE_LENTICULAR
        || punctuation_fallback(ch).is_some()
        || ElementIcon::from_char(ch).is_some()
        || StateMark::from_char(ch).is_some()
        || ffxi_proto::autotranslate::shown_bracket(ch).is_some()
}

fn push_folded(out: &mut String, ch: char) {
    const FULL_WIDTH_OFFSET: u32 = 0xFEE0;
    const MIDDLE_DOT: char = '\u{00B7}';
    if ch == IDEOGRAPHIC_SPACE {
        out.push_str("  ");
    } else if ch == KATAKANA_MIDDLE_DOT {
        out.push(MIDDLE_DOT);
    } else if ch == OPEN_LENTICULAR {
        if !out.ends_with(NO_BREAK_SPACE) {
            out.push(NO_BREAK_SPACE);
        }
        out.push(ch);
    } else if ch == CLOSE_LENTICULAR {
        out.push(ch);
        out.push(NO_BREAK_SPACE);
    } else if let Some(fallback) = punctuation_fallback(ch) {
        out.push_str(fallback);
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
    } else {
        out.push(ch);
    }
}

/// `text` split at its element icons, ON and OFF marks and rank flags, with each other
/// form that the bundled font lacks replaced by characters it draws. Game text
/// uses these in English lines: an ideographic space becomes two spaces, a
/// full-width ASCII form becomes its ASCII character at single width, and a katakana
/// middle dot becomes a Latin middle dot. Other Japanese punctuation takes its
/// [`PUNCTUATION_FALLBACKS`] stand-in; the lenticular brackets are drawn from the
/// bundled faces, each with a no-break space outside it.
///
/// A full-width bracket keeps the blank half of its cell as a space: the
/// reference draws `Teleport where?（Southern San d'Oria）` with a gap before
/// the opening parenthesis. A closing bracket that ends the text adds none.
pub fn drawable_runs(text: &str) -> Vec<TextRun> {
    let mut runs = Vec::new();
    let mut current = String::with_capacity(text.len());
    let mut after_lenticular = false;
    for ch in text.chars() {
        // Folded text already carries the pad that this bracket adds again.
        if std::mem::replace(&mut after_lenticular, ch == CLOSE_LENTICULAR) && ch == NO_BREAK_SPACE
        {
            continue;
        }
        if let Some(icon) = ElementIcon::from_char(ch) {
            if !current.is_empty() {
                runs.push(TextRun::Text(std::mem::take(&mut current)));
            }
            runs.push(TextRun::Element(icon));
        } else if let Some(mark) = StateMark::from_char(ch) {
            if !current.is_empty() {
                runs.push(TextRun::Text(std::mem::take(&mut current)));
            }
            runs.push(TextRun::Mark(mark));
        } else if let Some(rank) = RankIcon::from_marker(ch) {
            if !current.is_empty() {
                runs.push(TextRun::Text(std::mem::take(&mut current)));
            }
            runs.push(TextRun::Rank(rank));
        } else {
            push_folded(&mut current, ch);
        }
    }
    if matches!(
        text.chars().last(),
        Some('\u{FF09}' | '\u{FF3D}' | '\u{FF5D}' | CLOSE_LENTICULAR)
    ) {
        current.pop();
    }
    if !current.is_empty() {
        runs.push(TextRun::Text(current));
    }
    runs
}

/// `text` as one drawable string, for a consumer that draws it in a single
/// colour. Each element icon becomes its untinted [`ElementIcon::cell`], each
/// ON or OFF mark its [`StateMark::word`], and each auto-translate marker its
/// bracket.
pub fn drawable_text(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.chars().any(needs_folding) {
        return text.into();
    }
    let drawn: String = drawable_runs(text).iter().map(TextRun::drawn).collect();
    ffxi_proto::autotranslate::readable(&drawn).into()
}

/// Text that the player types. [`fold_game_text`] leaves it and its spans as
/// typed.
#[derive(Component, Default, Clone, Copy, Debug)]
pub struct TypedText;

/// Folds every drawn [`Text`] and [`TextSpan`] through [`drawable_text`], so no
/// window draws game table text that the bundled faces cannot.
///
/// An owner compares its source string with the folded [`Text`], so it writes
/// the source again on every run. A write of the same source that was folded
/// last time is not reported as a change after this system, so layout does not
/// run again for it. An owner needs no fold of its own.
pub struct GameTextFoldPlugin;

impl Plugin for GameTextFoldPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            fold_game_text.before(bevy::ui::UiSystems::Content),
        );
    }
}

/// The source that [`fold_game_text`] rewrote on this entity. It is empty while
/// the entity holds text that needs no fold.
#[derive(Component)]
struct FoldSource(String);

/// The folded form of `text`, when it differs.
fn folded(text: &str) -> Option<String> {
    match drawable_text(text) {
        std::borrow::Cow::Owned(drawn) if drawn != text => Some(drawn),
        _ => None,
    }
}

fn fold_one<T>(
    commands: &mut Commands,
    entity: Entity,
    mut text: Mut<T>,
    source: Option<Mut<FoldSource>>,
) where
    T: Component<Mutability = Mutable> + std::ops::DerefMut<Target = String>,
{
    let Some(drawn) = folded(&text) else {
        if let Some(mut source) = source {
            source.0.clear();
        }
        return;
    };
    let repeated = match source {
        Some(mut source) => {
            let repeated = !text.is_added() && source.0 == **text;
            if !repeated {
                source.0.clone_from(&**text);
            }
            repeated
        }
        None => {
            commands
                .entity(entity)
                .try_insert(FoldSource(text.to_string()));
            false
        }
    };
    **text = drawn;
    if repeated {
        // Layout ran after this system's last run, so that tick reads as
        // unchanged to it.
        let seen = text.last_run();
        text.set_last_changed(seen);
    }
}

type FoldedTexts<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static mut Text, Option<&'static mut FoldSource>),
    (Changed<Text>, Without<TypedText>),
>;

type FoldedSpans<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut TextSpan,
        Option<&'static mut FoldSource>,
        Option<&'static ChildOf>,
    ),
    // `Without<Text>` keeps this query's `FoldSource` access apart from [`FoldedTexts`].
    (Changed<TextSpan>, Without<Text>, Without<TypedText>),
>;

fn fold_game_text(
    mut commands: Commands,
    mut texts: FoldedTexts,
    mut spans: FoldedSpans,
    typed: Query<(), With<TypedText>>,
) {
    for (entity, text, source) in &mut texts {
        fold_one(&mut commands, entity, text, source);
    }
    for (entity, span, source, parent) in &mut spans {
        if parent.is_some_and(|parent| typed.contains(parent.parent())) {
            continue;
        }
        fold_one(&mut commands, entity, span, source);
    }
}

/// `text` split at its element icons, whether it still carries the decoded
/// icon characters or is already [`drawable_text`] output, where each icon
/// is its untinted [`ElementIcon::cell`]. A consumer that draws in several
/// colours takes its runs from here.
pub fn tint_runs(text: &str) -> Vec<TextRun> {
    let mut runs = Vec::new();
    for run in drawable_runs(text) {
        let TextRun::Text(text) = run else {
            runs.push(run);
            continue;
        };
        let mut plain = String::new();
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            let icon = ElementIcon::ALL.into_iter().find(|icon| icon.glyph() == ch);
            match icon {
                Some(icon) if chars.peek() == Some(&NO_BREAK_SPACE) => {
                    chars.next();
                    if !plain.is_empty() {
                        runs.push(TextRun::Text(std::mem::take(&mut plain)));
                    }
                    runs.push(TextRun::Element(icon));
                }
                _ => plain.push(ch),
            }
        }
        if !plain.is_empty() {
            runs.push(TextRun::Text(plain));
        }
    }
    runs
}

/// Rasterizes `text` on one line in the bundled bold face, for pixels that no UI node draws.
/// The capitals are `cap_px` tall and the line is squeezed or spread to `width_px`. `plot`
/// gets each covered pixel relative to the left end of the baseline, with its coverage.
pub fn raster_line(text: &str, cap_px: f32, width_px: f32, mut plot: impl FnMut(i32, i32, f32)) {
    let Ok(font) = FontArc::try_from_slice(BOLD_FONT) else {
        return;
    };
    let Some(cap) = font.outline(font.glyph_id('H')) else {
        return;
    };
    let height = font.height_unscaled();
    let y = cap_px * height / cap.bounds.height().abs();
    let natural: f32 = text
        .chars()
        .map(|ch| font.h_advance_unscaled(font.glyph_id(ch)))
        .sum();
    if natural <= 0.0 {
        return;
    }
    let x = width_px * height / natural;
    let mut pen = 0.0;
    for ch in text.chars() {
        let id = font.glyph_id(ch);
        let glyph = id.with_scale_and_position(PxScale { x, y }, ab_glyph::point(pen, 0.0));
        pen += font.h_advance_unscaled(id) * x / height;
        let Some(outlined) = font.outline_glyph(glyph) else {
            continue;
        };
        let origin = outlined.px_bounds().min;
        outlined.draw(|dx, dy, coverage| {
            plot(
                origin.x as i32 + dx as i32,
                origin.y as i32 + dy as i32,
                coverage,
            );
        });
    }
}

struct MonoMetrics {
    advance_em: f32,
    ascent_em: f32,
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
            ascent_em: font.ascent_unscaled() / upem,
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

/// Laid-out width of `text` in [`MENU_FONT`] at `font_size`, from the face's
/// glyph advances. It omits kerning.
pub fn menu_text_width_px(text: &str, font_size: f32) -> f32 {
    static FACE: OnceLock<FontArc> = OnceLock::new();
    let face = FACE.get_or_init(|| {
        FontArc::try_from_slice(MENU_FONT).expect("bundled menu face must parse for ab_glyph")
    });
    proportional_width_px(face, text, font_size)
}

/// [`menu_text_width_px`] for [`LIST_FONT`].
pub fn list_text_width_px(text: &str, font_size: f32) -> f32 {
    static FACE: OnceLock<FontArc> = OnceLock::new();
    let face = FACE.get_or_init(|| {
        FontArc::try_from_slice(LIST_FONT).expect("bundled list face must parse for ab_glyph")
    });
    proportional_width_px(face, text, font_size)
}

fn proportional_width_px(face: &FontArc, text: &str, font_size: f32) -> f32 {
    let upem = face
        .units_per_em()
        .expect("bundled proportional faces must declare units_per_em");
    let units: f32 = text
        .chars()
        .map(|ch| {
            let glyph = face.glyph_id(ch);
            let fallback = (glyph.0 == 0)
                .then(|| crate::japanese_font::advance_em(ch))
                .flatten();
            fallback.map_or_else(|| face.h_advance_unscaled(glyph), |em| em * upem)
        })
        .sum();
    units / upem * font_size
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

/// Fits one [`LIST_FONT`] line, drawn with `tracking` pixels after each character, within a width
/// budget. Callers clip text that still exceeds the budget at the minimum size.
pub fn fit_list_font_size(
    text: &str,
    maximum: f32,
    minimum: f32,
    width: f32,
    tracking: f32,
) -> f32 {
    let maximum = maximum.max(1.0);
    let minimum = minimum.clamp(1.0, maximum);
    let per_point = list_text_width_px(text, 1.0);
    if per_point == 0.0 {
        maximum
    } else {
        let room = width.max(0.0) - tracking * text.chars().count() as f32;
        (room / per_point).clamp(minimum, maximum)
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
    fn a_long_list_title_shrinks_until_its_tracked_width_fits() {
        let name = "Adventurer Certificate of Commendation";
        let chars = name.chars().count() as f32;
        let full = list_text_width_px(name, 15.0) + 0.3 * chars;
        assert_eq!(fit_list_font_size(name, 15.0, 10.0, full + 1.0, 0.3), 15.0);
        let size = fit_list_font_size(name, 15.0, 10.0, full * 0.8, 0.3);
        let width = list_text_width_px(name, size) + 0.3 * chars;
        assert!((width - full * 0.8).abs() < 0.01, "{width}");
        assert_eq!(fit_list_font_size(name, 15.0, 10.0, 1.0, 0.3), 10.0);
        assert_eq!(fit_list_font_size("", 15.0, 10.0, 1.0, 0.3), 15.0);
    }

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
        assert_eq!(stand_ins.chars().count(), 16);
        assert!(stand_ins.chars().all(|ch| font.glyph_id(ch).0 != 0));
        assert_eq!(
            drawable_text("Teleport where?\u{FF08}Southern San d'Oria\u{FF09}"),
            "Teleport where? (Southern San d'Oria)"
        );
        assert_eq!(drawable_text("a\u{FF09}b"), "a) b");
        let ranges = drawable_text("MP+15\u{FF5E}30 INT+2\u{FF5E}5");
        assert_eq!(ranges, "MP+15~30 INT+2~5");
        assert!(ranges.chars().all(|ch| font.glyph_id(ch).0 != 0));
        assert!(matches!(
            drawable_text("plain"),
            std::borrow::Cow::Borrowed("plain")
        ));
    }

    #[test]
    fn a_state_mark_is_its_own_run_and_reads_as_its_word() {
        let text = format!("drink: {}", StateMark::Off.ch());
        assert_eq!(
            drawable_runs(&text),
            [
                TextRun::Text("drink: ".to_string()),
                TextRun::Mark(StateMark::Off)
            ]
        );
        assert_eq!(tint_runs(&text), drawable_runs(&text));
        assert_eq!(drawable_text(&text), "drink: OFF");
    }

    #[test]
    fn a_rank_flag_is_its_own_run_and_survives_the_fold() {
        let flag = RankIcon::new(3, 1);
        let text = format!("A {} marker\u{FF01}", flag.marker());
        let runs = [
            TextRun::Text("A ".to_string()),
            TextRun::Rank(flag),
            TextRun::Text(" marker!".to_string()),
        ];
        assert_eq!(drawable_runs(&text), runs);
        assert_eq!(tint_runs(&drawable_text(&text)), runs);
    }

    #[test]
    fn element_icons_decode_to_typed_runs_in_game_order() {
        let icon = |i: u32| char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32 + i).unwrap();
        let text = format!("Total:\u{3000}{}99 {}12\u{FF09}", icon(0), icon(7));
        assert_eq!(
            drawable_runs(&text),
            vec![
                TextRun::Text("Total:  ".into()),
                TextRun::Element(ElementIcon::Fire),
                TextRun::Text("99 ".into()),
                TextRun::Element(ElementIcon::Dark),
                TextRun::Text("12)".into()),
            ]
        );
        let order: Vec<_> = (0..8).map(|i| ElementIcon::from_char(icon(i))).collect();
        assert_eq!(
            order,
            ElementIcon::ALL.map(Some).to_vec(),
            "fire, ice, wind, earth, lightning, water, light, dark"
        );
        assert_eq!(ElementIcon::from_char(icon(8)), None);
        assert_eq!(ElementIcon::from_index(8), None);
        assert_eq!(drawable_runs(""), Vec::new());
    }

    /// An icon fills one full-width cell, as an ideographic space does, and
    /// binds to the value after it so a wrap never splits the pair.
    #[test]
    fn an_element_icon_advances_one_full_width_cell_and_binds_to_its_value() {
        let font = FontArc::try_from_slice(DEJAVU_SANS_MONO).expect("valid ttf");
        let upem = font.units_per_em().expect("units_per_em");
        let digit = font.h_advance_unscaled(font.glyph_id('0')) / upem;
        for icon in ElementIcon::ALL {
            let cell = icon.cell();
            assert_eq!(
                text_width_px(&cell, 10.0),
                text_width_px(&drawable_text("\u{3000}"), 10.0)
            );
            for ch in cell.chars() {
                assert_ne!(font.glyph_id(ch).0, 0, "{icon:?} draws U+{:04X}", ch as u32);
                let advance = font.h_advance_unscaled(font.glyph_id(ch)) / upem;
                assert!(
                    (advance - digit).abs() < f32::EPSILON,
                    "{icon:?} glyph is monospace"
                );
            }
            let code = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32 + icon as u32);
            let raw = format!("{}99", code.unwrap());
            let drawn = drawable_text(&raw);
            assert!(
                !drawn.contains(' '),
                "no breaking space between {icon:?} and its value"
            );
            assert_eq!(drawn, format!("{cell}99"));
        }
    }

    #[test]
    fn tint_runs_split_raw_and_drawn_text_alike() {
        let fire = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32).unwrap();
        let raw = format!("Cost: {fire}5 \u{3000}x");
        let want = vec![
            TextRun::Text("Cost: ".into()),
            TextRun::Element(ElementIcon::Fire),
            TextRun::Text("5   x".into()),
        ];
        assert_eq!(tint_runs(&raw), want);
        assert_eq!(tint_runs(&drawable_text(&raw)), want);
        assert_eq!(
            tint_runs("<\u{2668} STG:3>"),
            vec![TextRun::Text("<\u{2668} STG:3>".into())]
        );
    }

    /// The punctuation and symbols outside ASCII that the English key item,
    /// item, menu, system and event tables hold. Accented letters, kana, kanji
    /// and the element icons are not in the list.
    const GAME_TEXT_SYMBOLS: &str = "\u{A9}\u{D7}\u{F7}\u{153}\u{3A9}\u{3B1}\u{3B2}\u{3B3}\u{3B4}\u{3B5}\u{434}\u{2014}\u{2019}\
        \u{201C}\u{201D}\u{201E}\u{2020}\u{2026}\u{203B}\u{2190}\u{2191}\u{2192}\u{2193}\u{21D2}\
        \u{21D4}\u{221E}\u{222E}\u{226A}\u{226B}\u{2460}\u{25A0}\u{25A1}\u{25B2}\u{25B3}\u{25BC}\
        \u{25BD}\u{25C6}\u{25C7}\u{25CB}\u{25CE}\u{25CF}\u{2605}\u{2606}\u{2640}\u{2642}\u{266A}\
        \u{3000}\u{3001}\u{3002}\u{3005}\u{3007}\u{300C}\u{300D}\u{300E}\u{300F}\u{3010}\u{3011}\
        \u{3014}\u{3015}\u{FF01}\u{FF03}\u{FF05}\u{FF06}\u{FF08}\u{FF09}\u{FF0B}\u{FF0D}\u{FF0F}\
        \u{FF1A}\u{FF1B}\u{FF1C}\u{FF1D}\u{FF1E}\u{FF1F}\u{FF20}\u{FF25}\u{FF3B}\u{FF3D}\u{FF3F}\
        \u{FF40}\u{FF53}\u{FF5E}";

    fn symbols_without_a_glyph(face: &'static [u8]) -> String {
        let font = FontArc::try_from_slice(face).expect("valid ttf");
        GAME_TEXT_SYMBOLS
            .chars()
            .filter(|ch| {
                drawable_text(&ch.to_string())
                    .chars()
                    .any(|drawn| font.glyph_id(drawn).0 == 0)
            })
            .collect()
    }

    #[test]
    fn game_text_symbols_without_a_glyph_are_listed_per_face() {
        // Chat, list and help lines draw with these two.
        assert_eq!(symbols_without_a_glyph(LIST_FONT), "");
        assert_eq!(symbols_without_a_glyph(MENU_FONT), "");
        assert_eq!(
            symbols_without_a_glyph(DEJAVU_SANS_MONO),
            "\u{222E}\u{2460}"
        );
        assert_eq!(symbols_without_a_glyph(BOLD_FONT), "\u{222E}\u{2460}");
    }

    #[test]
    fn every_row_one_punctuation_character_draws_in_every_face() {
        // The oblique face draws no game text and lacks the stars.
        let faces = [DEJAVU_SANS_MONO, MENU_FONT, BOLD_FONT, LIST_FONT];
        let text: String = (0x40..=0xFCu8)
            .filter_map(|trail| {
                let pair = [0x81, trail];
                let (text, malformed) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(&pair);
                (!malformed).then(|| text.into_owned())
            })
            .collect();
        assert!(text.contains(OPEN_LENTICULAR));
        let drawn = drawable_text(&text);
        for face in faces {
            let font = FontArc::try_from_slice(face).expect("valid ttf");
            for ch in drawn.chars() {
                assert_ne!(font.glyph_id(ch).0, 0, "U+{:04X} {ch}", ch as u32);
            }
        }
        assert_eq!(
            drawable_text("a. \u{3010}\u{2605}\u{3011}"),
            "a. \u{00A0}\u{3010}\u{2605}\u{3011}"
        );
    }

    #[test]
    fn a_second_fold_changes_nothing() {
        let icon = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32).unwrap();
        for raw in [
            "a. \u{3010}\u{2605}\u{3011} b".to_string(),
            "\u{3010}a\u{3011}\u{3010}b\u{3011}".to_string(),
            format!("{icon}\u{3010}x\u{3011}{icon}"),
            "\u{3000}Kupo\u{FF5E}\u{FF08}\u{FF11}\u{FF09}".to_string(),
            GAME_TEXT_SYMBOLS.to_string(),
        ] {
            let once = drawable_text(&raw).into_owned();
            assert_eq!(drawable_text(&once), once.as_str(), "{raw:?}");
        }
    }

    /// Every window's text passes this system, so a window that skips the fold
    /// still draws table text with glyphs.
    #[test]
    fn drawn_text_and_spans_are_folded_and_typed_text_is_not() {
        const RAW: &str = "ve\u{FF5E}ry\u{3000}\u{30FB}";
        const DRAWN: &str = "ve~ry  \u{00B7}";
        let mut app = App::new();
        app.add_plugins(GameTextFoldPlugin);
        let world = app.world_mut();
        let shown = world.spawn(Text::new(RAW)).id();
        let span = world.spawn((TextSpan::new(RAW), ChildOf(shown))).id();
        let typed = world.spawn((Text::new(RAW), TypedText)).id();
        let typed_span = world.spawn((TextSpan::new(RAW), ChildOf(typed))).id();
        app.update();
        let world = app.world();
        assert_eq!(world.get::<Text>(shown).unwrap().0, DRAWN);
        assert_eq!(world.get::<TextSpan>(span).unwrap().0, DRAWN);
        assert_eq!(world.get::<Text>(typed).unwrap().0, RAW);
        assert_eq!(world.get::<TextSpan>(typed_span).unwrap().0, RAW);

        app.world_mut().get_mut::<Text>(shown).unwrap().0 = RAW.into();
        app.update();
        assert_eq!(app.world().get::<Text>(shown).unwrap().0, DRAWN);
    }

    /// An owner that compares its source with the folded text writes the source
    /// again on every run. Layout must see one change for each new source.
    #[test]
    fn a_repeated_source_is_not_a_change_after_the_fold() {
        #[derive(Resource)]
        struct Source(&'static str);
        #[derive(Resource, Default)]
        struct Seen {
            texts: usize,
            spans: usize,
        }
        fn write(
            source: Res<Source>,
            mut texts: Query<&mut Text>,
            mut spans: Query<&mut TextSpan>,
        ) {
            for mut text in &mut texts {
                text.0 = source.0.into();
            }
            for mut span in &mut spans {
                if span.0 != source.0 {
                    span.0 = source.0.into();
                }
            }
        }
        fn count(
            mut seen: ResMut<Seen>,
            texts: Query<(), Changed<Text>>,
            spans: Query<(), Changed<TextSpan>>,
        ) {
            seen.texts += texts.iter().count();
            seen.spans += spans.iter().count();
        }
        let mut app = App::new();
        app.add_plugins(GameTextFoldPlugin)
            .insert_resource(Source("a\u{3000}b"))
            .init_resource::<Seen>()
            .add_systems(Update, write)
            .add_systems(Last, count);
        let root = app.world_mut().spawn(Text::new("")).id();
        app.world_mut().spawn((TextSpan::new(""), ChildOf(root)));
        let mut changes_after = |source: &'static str| {
            app.world_mut().resource_mut::<Source>().0 = source;
            *app.world_mut().resource_mut::<Seen>() = Seen::default();
            for _ in 0..3 {
                app.update();
            }
            let seen = app.world().resource::<Seen>();
            (seen.texts, seen.spans)
        };
        assert_eq!(changes_after("a\u{3000}b"), (1, 1));
        assert_eq!(changes_after("a\u{3000}b"), (0, 0));
        assert_eq!(changes_after("c\u{3000}d"), (1, 1));
        // A plain source between two equal folded ones is drawn, so the second
        // folded one is a change again. The plain text itself is not folded, so
        // each of its unconditional writes stays a change.
        assert_eq!(changes_after("plain"), (3, 1));
        assert_eq!(changes_after("c\u{3000}d"), (1, 1));
    }

    #[test]
    fn katakana_middle_dot_resolves_to_drawable_glyph() {
        let font = FontArc::try_from_slice(DEJAVU_SANS_MONO).expect("valid ttf");
        assert_eq!(font.glyph_id('\u{30FB}').0, 0);
        let drawn = drawable_text("Growth\u{30FB}\u{2605}\u{2606}\u{30FB}");
        assert_eq!(drawn, "Growth\u{00B7}\u{2605}\u{2606}\u{00B7}");
        assert!(drawn.chars().all(|ch| font.glyph_id(ch).0 != 0));
    }

    /// The list face is DejaVu Sans with 14 more units on each vertical stem.
    #[test]
    fn the_list_face_thickens_stems_and_keeps_advances_and_heights() {
        let font = FontArc::try_from_slice(LIST_FONT).expect("valid ttf");
        // DejaVu Sans: 'l' is a lone 184 unit stem from x 193, 'H' is 1493 units tall.
        let stem = font.glyph_id('l');
        let bounds = font.outline(stem).expect("outline").bounds;
        assert_eq!(font.h_advance_unscaled(stem), 569.0);
        assert_eq!((bounds.min.x, bounds.max.x), (193.0, 391.0));
        let cap = font.glyph_id('H');
        let bounds = font.outline(cap).expect("outline").bounds;
        assert_eq!(font.h_advance_unscaled(cap), 1540.0);
        assert_eq!(bounds.min.y.abs().max(bounds.max.y.abs()), 1493.0);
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
    fn the_body_face_is_the_regular_weight_and_draws_the_element_icons() {
        assert_eq!(UI_BODY_FONT, DEJAVU_SANS_MONO);
        assert_ne!(UI_BODY_FONT, BOLD_FONT);
        let body = FontArc::try_from_slice(UI_BODY_FONT).expect("valid ttf");
        for index in 0..ffxi_dat::dmsg::ELEMENT_ICON_COUNT as u8 {
            let icon = ElementIcon::from_index(index).expect("icon");
            assert_ne!(body.glyph_id(icon.glyph()).0, 0, "{icon:?}");
        }
    }

    #[test]
    fn a_text_font_with_no_face_of_its_own_draws_the_brackets_and_symbols() {
        let mut app = App::new();
        app.init_resource::<Assets<Font>>()
            .init_resource::<UiFont>()
            .add_systems(Startup, load_ui_font);
        app.update();

        let default = app
            .world()
            .resource::<Assets<Font>>()
            .get(AssetId::default())
            .expect("default face");
        let font = FontArc::try_from_vec(default.data.data().to_vec()).expect("valid ttf");
        let preview = [
            OPEN_LENTICULAR,
            CLOSE_LENTICULAR,
            ffxi_proto::autotranslate::SHOWN_OPEN,
            ffxi_proto::autotranslate::SHOWN_CLOSE,
            '\u{2026}',
            '\u{2605}',
        ];
        for ch in preview
            .into_iter()
            .chain(ElementIcon::ALL.map(ElementIcon::glyph))
        {
            assert_ne!(font.glyph_id(ch).0, 0, "U+{:04X} {ch}", ch as u32);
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
        for ch in ['▶', '▸', '»', '→', '↑', '↓', '↗', '↘', '…', '★'] {
            assert_ne!(
                font.glyph_id(ch).0,
                0,
                "DejaVu Sans Mono must cover U+{:04X} ({ch})",
                ch as u32
            );
        }
    }
}
