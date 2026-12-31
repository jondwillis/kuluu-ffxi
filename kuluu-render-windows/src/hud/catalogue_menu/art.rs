//! Catalogue appearance, art qualification and prepared line art.
use super::*;

/// Selected native appearance. Missing choices keep the owned catalogue unavailable.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CatalogueAppearance {
    pub body_profile: Option<CatalogueBodyProfile>,
    pub icon_option: Option<CatalogueIconOption>,
}

/// Which selector the Magic and Abilities list rows draw from their records.
/// Icon Type 1 draws each record's generic icon; Icon Type 2 draws its
/// specific icon.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconPresentationStyle {
    TypeOne,
    #[default]
    TypeTwo,
}

impl IconPresentationStyle {
    /// The selector choice this style draws for a row with the configured option.
    pub fn option(self, configured: CatalogueIconOption) -> CatalogueIconOption {
        match self {
            Self::TypeOne => CatalogueIconOption::Primary,
            Self::TypeTwo => configured,
        }
    }
}

/// Select this plugin explicitly; the fixture choice does not describe reference factory defaults.
pub struct CatalogueAppearancePlugin {
    pub theme: CatalogueArtTheme,
    pub appearance: CatalogueAppearance,
}
impl CatalogueAppearancePlugin {
    pub fn matched_october() -> Self {
        Self {
            theme: CatalogueArtTheme(Some(
                CatalogueTheme::from_file_id(14).expect("qualified theme"),
            )),
            appearance: CatalogueAppearance {
                body_profile: Some(CatalogueBodyProfile::NormalFramed),
                icon_option: Some(CatalogueIconOption::Alternate),
            },
        }
    }
}
impl Plugin for CatalogueAppearancePlugin {
    fn build(&self, app: &mut App) {
        assert!(
            !app.world().contains_resource::<CatalogueAppearance>(),
            "catalogue appearance already owned"
        );
        assert!(
            !app.world().contains_resource::<CatalogueArtTheme>(),
            "catalogue theme already owned"
        );
        app.insert_resource(self.appearance)
            .insert_resource(self.theme);
    }
}

/// Selects the observed English face. Omission retains native text compatibility.
pub struct CatalogueOrdinaryTypographyPlugin;
impl Plugin for CatalogueOrdinaryTypographyPlugin {
    fn build(&self, app: &mut App) {
        assert!(
            !app.world()
                .contains_resource::<CatalogueOrdinaryFaceSelection>(),
            "catalogue ordinary face already selected"
        );
        app.insert_resource(CatalogueOrdinaryFaceSelection(Some(
            CatalogueOrdinaryFace::OctoberEnglish,
        )));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CatalogueArtIdentity {
    pub generation: u64,
    pub appearance: CatalogueAppearance,
    pub icon_style: IconPresentationStyle,
    pub ordinary_face: Option<CatalogueOrdinaryFace>,
}

/// Full command metadata row, distinct from English text and outgoing action identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogueCommandMetadataId(pub u16);

/// Shared art/source qualification for publication and painting. This is not per-view GPU readiness.
#[derive(SystemParam)]
pub struct CatalogueArtAccess<'w, 's> {
    pub(super) art: Option<Res<'w, CatalogueArt>>,
    pub(super) ordinary_face: Option<Res<'w, CatalogueOrdinaryFaceSelection>>,
    pub(super) anchor: Option<Res<'w, CatalogueChatAnchor>>,
    pub(super) appearance: Option<Res<'w, CatalogueAppearance>>,
    pub(super) icon_style: Option<Res<'w, IconPresentationStyle>>,
    pub(super) theme: Option<Res<'w, CatalogueArtTheme>>,
    pub(super) item: Option<Res<'w, ItemDatRoot>>,
    pub(super) ui: Option<Res<'w, UiElementDatRoot>>,
    pub(super) body_art: Option<Res<'w, super::super::HudCursorArt>>,
    pub(super) lettering: Option<Res<'w, super::super::HudLettering>>,
    pub(super) runner: Option<Res<'w, ByteSpaceUiAvailable>>,
    pub(super) gate: Option<Res<'w, CataloguePanelGateAvailable>>,
    pub(super) images: Option<Res<'w, Assets<Image>>>,
    pub(super) image_presence:
        Option<Res<'w, kuluu_render_ui::catalogue_art::ImagePresenceRevision>>,
    pub(super) ticks: SystemChangeTick,
    pub(super) glyph_memo: Local<'s, OrdinaryGlyphMemo>,
}

/// Ordinary glyph readiness for one system run.
/// Art and images cannot change while the run holds them, so the run tick is the whole key.
#[derive(Default)]
pub struct OrdinaryGlyphMemo(Mutex<Option<OrdinaryGlyphReadiness>>);
pub(super) struct OrdinaryGlyphReadiness {
    pub(super) run: Tick,
    pub(super) face: CatalogueOrdinaryFace,
    pub(super) ready: [bool; ORDINARY_GLYPH_COUNT],
}
pub(super) const ORDINARY_GLYPH_COUNT: usize = (b'~' - b' ' + 1) as usize;
pub(super) fn ordinary_text(text: &str) -> bool {
    text.chars()
        .all(|character| (' '..='~').contains(&character))
}

/// Page art found by reference. Readiness checks stop here; only painting clones it.
pub(super) struct QualifiedArt<'a> {
    pub(super) art: &'a CatalogueArt,
    pub(super) images: &'a Assets<Image>,
    pub(super) list: Option<&'a PreparedCatalogueElement>,
    pub(super) counter: Option<&'a PreparedCatalogueElement>,
    pub(super) icons: Vec<(MenuRowId, &'a PreparedCatalogueElement)>,
}

/// Every art and image fact that page readiness reads. Equal keys give equal
/// [`CatalogueArtAccess::page_ready`] results for equal pages, so a publisher
/// may skip a frame whose own inputs and this key are unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogueArtPublicationKey {
    pub(super) identity: Option<CatalogueArtIdentity>,
    pub(super) compatibility_viewport: bool,
    pub(super) art_changed: Option<Tick>,
    pub(super) images: Option<ImagePresenceKey>,
}

/// Which images exist. Readiness only asks `Assets::contains`, so content writes
/// must not invalidate it. The length catches same-frame inserts and removals
/// before their asset events are counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ImagePresenceKey {
    Counted {
        len: usize,
        revision: u64,
    },
    /// Without the counter, any change to `Assets<Image>` invalidates.
    Changed(Tick),
}

/// The reference list body style a phase draws: highlighted while the list has focus.
pub(super) fn list_body_style(phase: CataloguePhase) -> CatalogueBodyStyle {
    match phase {
        CataloguePhase::Browse
        | CataloguePhase::ManualSource
        | CataloguePhase::ManualDestination => CatalogueBodyStyle::Highlighted,
        CataloguePhase::SortOptions | CataloguePhase::SortConfirmation => {
            CatalogueBodyStyle::Standard
        }
        CataloguePhase::Categories => unreachable!(),
    }
}

impl CatalogueArtAccess<'_, '_> {
    /// True when list and counter bodies come from owned panel chrome, so no body sprite loads.
    pub(super) fn owned_bodies(&self) -> bool {
        self.body_art.as_deref().copied().unwrap_or_default() == super::super::HudCursorArt::Owned
    }
    pub fn publication_key(&self) -> CatalogueArtPublicationKey {
        CatalogueArtPublicationKey {
            identity: self.identity(),
            compatibility_viewport: self.compatibility_viewport(),
            art_changed: self.art.as_ref().map(|art| art.last_changed()),
            images: self
                .images
                .as_ref()
                .map(|images| match self.image_presence.as_deref() {
                    Some(revision) => ImagePresenceKey::Counted {
                        len: images.len(),
                        revision: revision.0,
                    },
                    None => ImagePresenceKey::Changed(images.last_changed()),
                }),
        }
    }
    pub fn identity(&self) -> Option<CatalogueArtIdentity> {
        let art = self.art.as_deref()?;
        let appearance = *self.appearance.as_deref()?;
        appearance.body_profile?;
        appearance.icon_option?;
        let theme = self.theme.as_deref()?.0?;
        let runner = self.runner.as_deref()?;
        self.gate.as_deref()?;
        self.images.as_deref()?;
        if !(runner.core_2d || runner.core_3d)
            || art.selected_theme() != Some(theme)
            || !art.matches_sources(self.item.as_deref()?, self.ui.as_deref()?)
        {
            return None;
        }
        Some(CatalogueArtIdentity {
            generation: art.generation(),
            appearance,
            icon_style: self.icon_style.as_deref().copied().unwrap_or_default(),
            ordinary_face: self.ordinary_face(),
        })
    }
    pub(super) fn owned_lettering(&self) -> bool {
        self.lettering
            .as_deref()
            .is_some_and(|l| *l == super::super::HudLettering::Owned)
    }
    /// None under owned lettering: no glyph art is published, so rows draw as text.
    pub(super) fn ordinary_face(&self) -> Option<CatalogueOrdinaryFace> {
        if self
            .lettering
            .as_deref()
            .is_some_and(|l| *l == super::super::HudLettering::Owned)
        {
            return None;
        }
        self.ordinary_face.as_deref().and_then(|face| face.0)
    }
    pub(super) fn ordinary_line(&self, text: &str, width: f32) -> Option<OrdinaryLineArt> {
        let Some(face) = self.ordinary_face() else {
            return Some(OrdinaryLineArt::Compatibility);
        };
        self.identity()?;
        if self.compatibility_viewport() {
            return Some(OrdinaryLineArt::Compatibility);
        }
        prepare_ordinary_line(
            self.art.as_deref()?,
            self.images.as_deref()?,
            face,
            text,
            width,
        )
    }
    pub(super) fn compatibility_viewport(&self) -> bool {
        self.anchor
            .as_deref()
            .and_then(|anchor| anchor.geometry)
            .is_some_and(|geometry| geometry.viewport != Vec2::new(1280.0, 720.0))
    }
    /// Equals `ordinary_line(text, width).is_some()` for every width, without preparing draw parts.
    /// Publishers check every row each frame, so this path must not clone art.
    pub(super) fn ordinary_line_ready(&self, text: &str) -> bool {
        let Some(face) = self.ordinary_face() else {
            return true;
        };
        if self.identity().is_none() {
            return false;
        }
        if self.compatibility_viewport() || !ordinary_text(text) {
            return true;
        }
        let (Some(art), Some(images)) = (self.art.as_deref(), self.images.as_deref()) else {
            return false;
        };
        let run = self.ticks.this_run();
        let mut memo = self
            .glyph_memo
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let table = match &mut *memo {
            Some(table) if table.run == run && table.face == face => table,
            slot => slot.insert(OrdinaryGlyphReadiness {
                run,
                face,
                ready: std::array::from_fn(|index| {
                    let character = char::from(b' ' + index as u8);
                    art.ordinary_glyph(Some(face), character)
                        .is_ok_and(|glyph| element_present(glyph.element, images))
                }),
            }),
        };
        text.bytes()
            .all(|byte| table.ready[usize::from(byte - b' ')])
    }
    pub fn help_ready(&self, title: &str, hints: &[&str]) -> bool {
        self.ordinary_line_ready(title) && hints.iter().all(|hint| self.ordinary_line_ready(hint))
    }
    pub fn page_ready_with_title(
        &self,
        route: MenuRoute,
        model: &CataloguePage,
        title: &str,
        rows: &[super::super::menu_navigation::MenuProviderRow],
    ) -> bool {
        self.ordinary_line_ready(title) && self.page_ready(route, model, rows)
    }
    /// The record's command kind and the kind it groups under itself.
    pub fn command_kinds(&self, id: CatalogueCommandMetadataId) -> Option<(u8, Option<u8>)> {
        self.identity()?;
        self.art.as_deref()?.command_kinds(CommandOrdinal(id.0))
    }
    /// The record's MP cost and TP cost.
    pub fn command_costs(&self, id: CatalogueCommandMetadataId) -> Option<(u16, u16)> {
        self.identity()?;
        self.art.as_deref()?.command_costs(CommandOrdinal(id.0))
    }
    pub fn command_selectors(
        &self,
        id: CatalogueCommandMetadataId,
    ) -> Option<CatalogueIconSelectors> {
        self.identity()?;
        self.art
            .as_deref()?
            .command_selectors(CommandOrdinal(id.0))
            .ok()
    }
    pub fn page_ready(
        &self,
        route: MenuRoute,
        model: &CataloguePage,
        rows: &[super::super::menu_navigation::MenuProviderRow],
    ) -> bool {
        self.qualify(route, model, rows).is_some()
    }
    /// Checks every page requirement by reference. Publishers call this for every page each frame.
    pub(super) fn qualify(
        &self,
        route: MenuRoute,
        model: &CataloguePage,
        rows: &[super::super::menu_navigation::MenuProviderRow],
    ) -> Option<QualifiedArt<'_>> {
        if matches!(
            model.context,
            CataloguePageContext::WorldMagicCategories
                | CataloguePageContext::WorldAbilityCategories
        ) {
            return None;
        }
        let identity = self.identity()?;
        let art = self.art.as_deref()?;
        if !matches!(route, MenuRoute::Magic | MenuRoute::Abilities) {
            return None;
        }
        let profile = identity.appearance.body_profile;
        let owned = self.owned_bodies();
        let list = if model.phase != CataloguePhase::Categories && !owned {
            let style = list_body_style(model.phase);
            Some(art.body(CatalogueBody::List, Some(style), profile).ok()?)
        } else {
            None
        };
        let counter_lines = counter_lines(model);
        let owned_lettering = self.owned_lettering();
        let counter = if !counter_lines.is_empty() && !owned {
            Some(
                art.body(
                    CatalogueBody::Counter,
                    Some(CatalogueBodyStyle::Standard),
                    profile,
                )
                .ok()?,
            )
        } else {
            None
        };
        let images = self.images.as_deref()?;
        for element in [counter, list].into_iter().flatten() {
            if !element_present(element, images) {
                return None;
            }
        }
        let list_rows = model
            .sort
            .as_ref()
            .map_or(rows, |sort| sort.list_rows.as_slice());
        let mut icons = Vec::new();
        if model.phase != CataloguePhase::Categories {
            let selectors = model.icons.as_ref()?;
            let icon_option = identity.icon_style.option(identity.appearance.icon_option?);
            for row in list_rows {
                let icon = match art.icon(*selectors.get(&row.id)?, Some(icon_option)) {
                    Ok(icon) => icon,
                    // An icon in a material this client cannot draw leaves
                    // its row without an icon. The row and its page stay
                    // usable.
                    Err(
                        kuluu_render_ui::catalogue_art::CatalogueArtError::UnsupportedMaterial(_),
                    ) => continue,
                    Err(_) => return None,
                };
                if !element_present(icon, images) {
                    return None;
                }
                icons.push((row.id, icon));
            }
        }
        if !rows.iter().all(|row| self.ordinary_line_ready(&row.help)) {
            return None;
        }
        if model.phase != CataloguePhase::Categories
            && !list_rows
                .iter()
                .all(|row| self.ordinary_line_ready(&row.label))
        {
            return None;
        }
        if !counter_lines.into_iter().enumerate().all(|(index, line)| {
            prepare_counter_line(art, images, line, index, owned_lettering).is_some()
        }) {
            return None;
        }
        Some(QualifiedArt {
            art,
            images,
            list,
            counter,
            icons,
        })
    }
    /// Prepares owned draw parts for the one projected page being painted.
    pub(super) fn resolve(
        &self,
        route: MenuRoute,
        model: &CataloguePage,
        rows: &[super::super::menu_navigation::MenuProviderRow],
    ) -> Option<ResolvedArt> {
        let qualified = self.qualify(route, model, rows)?;
        let mut ordinary_rows = BTreeMap::new();
        if model.phase != CataloguePhase::Categories {
            for row in model
                .sort
                .as_ref()
                .map_or(rows, |sort| sort.list_rows.as_slice())
            {
                ordinary_rows.insert(row.id, self.ordinary_line(&row.label, 146.0)?);
            }
        }
        let counter_lines = counter_lines(model)
            .into_iter()
            .enumerate()
            .map(|(index, line)| {
                prepare_counter_line(
                    qualified.art,
                    qualified.images,
                    line,
                    index,
                    self.owned_lettering(),
                )
            })
            .collect::<Option<Vec<_>>>()?;
        Some(ResolvedArt {
            icons: qualified
                .icons
                .into_iter()
                .map(|(id, icon)| (id, icon.clone()))
                .collect(),
            counter: qualified.counter.cloned(),
            list: qualified.list.cloned(),
            list_style: (model.phase != CataloguePhase::Categories)
                .then(|| list_body_style(model.phase)),
            counter_lines,
            ordinary_rows,
        })
    }
}
pub(super) fn element_present(element: &PreparedCatalogueElement, images: &Assets<Image>) -> bool {
    !element.parts().is_empty()
        && element
            .parts()
            .iter()
            .all(|part| images.contains(part.prepared.image.id()))
}
pub(super) struct CounterLine {
    pub(super) label: &'static str,
    pub(super) value: String,
    pub(super) glyph_qualified: bool,
}
pub(super) struct PositionedGlyph {
    pub(super) origin: Vec2,
    pub(super) element: PreparedCatalogueElement,
}
pub(super) enum OrdinaryLineArt {
    Glyphs(Vec<PositionedGlyph>),
    Compatibility,
}

pub(super) fn prepare_ordinary_line(
    art: &CatalogueArt,
    images: &Assets<Image>,
    face: CatalogueOrdinaryFace,
    text: &str,
    width: f32,
) -> Option<OrdinaryLineArt> {
    // Unsupported alphabets retain native typography; missing supported glyphs do not trigger fallback.
    if !text
        .chars()
        .all(|character| (' '..='~').contains(&character))
    {
        return Some(OrdinaryLineArt::Compatibility);
    }
    let mut pen = 0.0;
    let mut glyphs = Vec::new();
    for character in text.chars() {
        let glyph = art.ordinary_glyph(Some(face), character).ok()?;
        if !element_present(glyph.element, images) {
            return None;
        }
        glyphs.push(PositionedGlyph {
            origin: Vec2::new(pen, 0.0),
            element: glyph.element.clone(),
        });
        pen += glyph.advance;
    }
    if !glyphs.is_empty() && glyph_bounds(&glyphs).max.x > width {
        return Some(OrdinaryLineArt::Compatibility);
    }
    Some(OrdinaryLineArt::Glyphs(glyphs))
}

pub(super) enum CounterLineArt {
    Glyphs(Vec<PositionedGlyph>),
    Compatibility { label: &'static str, value: String },
}
pub(super) fn glyph_bounds(draws: &[PositionedGlyph]) -> Rect {
    let mut bounds = Rect {
        min: Vec2::splat(f32::INFINITY),
        max: Vec2::splat(f32::NEG_INFINITY),
    };
    for draw in draws {
        bounds.min = bounds.min.min(draw.element.bounds().min + draw.origin);
        bounds.max = bounds.max.max(draw.element.bounds().max + draw.origin);
    }
    bounds
}
pub(super) fn prepare_counter_line(
    art: &CatalogueArt,
    images: &Assets<Image>,
    line: CounterLine,
    index: usize,
    owned_lettering: bool,
) -> Option<CounterLineArt> {
    if !line.glyph_qualified || owned_lettering {
        return Some(CounterLineArt::Compatibility {
            label: line.label,
            value: line.value,
        });
    }
    let y = 8.0 + 18.0 * index as f32;
    let mut pen = 105.0;
    let mut values = Vec::new();
    for ch in line.value.chars().rev() {
        let glyph = art.glyph(ch).ok()?;
        if !element_present(glyph.element, images) {
            return None;
        }
        pen -= glyph.advance;
        values.push(PositionedGlyph {
            origin: Vec2::new(pen, y),
            element: glyph.element.clone(),
        });
    }
    pen = 5.0;
    let mut labels = Vec::new();
    for ch in line.label.chars() {
        let glyph = art.glyph(ch).ok()?;
        if !element_present(glyph.element, images) {
            return None;
        }
        labels.push(PositionedGlyph {
            origin: Vec2::new(pen, y),
            element: glyph.element.clone(),
        });
        pen += glyph.advance;
    }
    let value_bounds = glyph_bounds(&values);
    let label_bounds = glyph_bounds(&labels);
    let fits = value_bounds.min.cmpge(Vec2::ZERO).all()
        && value_bounds
            .max
            .cmple(Vec2::new(COUNTER_PANE_WIDTH, COUNTER_PANE_HEIGHT))
            .all()
        && label_bounds.min.cmpge(Vec2::ZERO).all()
        && label_bounds
            .max
            .cmple(Vec2::new(COUNTER_PANE_WIDTH, COUNTER_PANE_HEIGHT))
            .all()
        && label_bounds.max.x <= value_bounds.min.x;
    if !fits {
        return Some(CounterLineArt::Compatibility {
            label: line.label,
            value: line.value,
        });
    }
    values.extend(labels);
    Some(CounterLineArt::Glyphs(values))
}

pub(super) struct ResolvedArt {
    pub(super) icons: BTreeMap<super::super::menu_navigation::MenuRowId, PreparedCatalogueElement>,
    pub(super) counter: Option<PreparedCatalogueElement>,
    pub(super) list: Option<PreparedCatalogueElement>,
    /// Focus style of the list body; used when the owned chrome draws it.
    pub(super) list_style: Option<CatalogueBodyStyle>,
    pub(super) counter_lines: Vec<CounterLineArt>,
    pub(super) ordinary_rows: BTreeMap<super::super::menu_navigation::MenuRowId, OrdinaryLineArt>,
}
