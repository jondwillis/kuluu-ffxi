use bevy::prelude::*;
use bevy::text::{Font, FontSource, LetterSpacing};

use super::style::text_size;
use super::{equipment_screen, menu_help_bar, network_status, party_frame, status_panel};
use kuluu_render_ui::entity_typography::EntityNameFont;
use kuluu_render_ui::ui_font::UiFont;

#[derive(Clone, Copy, Default)]
pub enum HudFace {
    Regular,
    #[default]
    Oblique,
}

/// Catalogue counter cells, item stack counts, small section headings, compass cardinals and the
/// "Downloading data" label use the selected HUD face, as do the text nodes of the enhanced boxes (cast bar, zone
/// flash, logout countdown, hover card and treasure pool).
#[derive(Component)]
pub struct CatalogueItalic;

pub use kuluu_render_ui::ui_font::{LIST_FONT, MENU_FONT};

/// Menu list labels use [`MENU_FONT`]. The reference menus draw proportional
/// bold oblique labels, and a narrow face keeps the longest command inside
/// the reference pane width.
#[derive(Component)]
pub struct MenuLabelFace;

/// Text the reference draws proportional and upright takes [`LIST_FONT`]: Config page and colour
/// list rows, the Font Colors sample, item and other list rows, the help bar title and hint, chat
/// log lines, the chat composer and unboxed event messages. The entity's text runs take the face
/// with it.
#[derive(Component)]
pub struct ProportionalFace;

/// The components of a list row or heading line in the proportional list face, with the list row
/// letter spacing.
pub(super) fn list_row_face() -> (ProportionalFace, LetterSpacing) {
    (
        ProportionalFace,
        LetterSpacing::Px(text_size::LIST_ROW_TRACKING_PX),
    )
}

#[derive(Resource, Default)]
struct HudFont(Handle<Font>);

#[derive(Resource, Default)]
struct MenuFont(Handle<Font>);

#[derive(Resource, Default)]
struct ListFont(Handle<Font>);

/// Finalize scoped font sources before UI text measurement and layout.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct HudTypographySet;

/// Selects fonts for observed HUD roles without changing their layout metrics.
#[derive(Default)]
pub struct HudTypographyPlugin {
    pub face: HudFace,
}

impl Plugin for HudTypographyPlugin {
    fn build(&self, app: &mut App) {
        let bytes = match self.face {
            HudFace::Regular => kuluu_render_ui::ui_font::DEJAVU_SANS_MONO,
            HudFace::Oblique => kuluu_render_ui::entity_typography::OBLIQUE_FONT,
        };
        app.init_resource::<HudFont>()
            .init_resource::<MenuFont>()
            .init_resource::<ListFont>()
            .add_systems(
                Startup,
                move |mut fonts: ResMut<Assets<Font>>,
                      mut face: ResMut<HudFont>,
                      mut menu: ResMut<MenuFont>,
                      mut list: ResMut<ListFont>| {
                    face.0 = fonts.add(Font::from_bytes(bytes.to_vec()));
                    menu.0 = fonts.add(Font::from_bytes(MENU_FONT.to_vec()));
                    list.0 = fonts.add(Font::from_bytes(LIST_FONT.to_vec()));
                },
            )
            .add_systems(
                PostUpdate,
                apply_role_fonts
                    .run_if(role_fonts_changed)
                    .in_set(HudTypographySet)
                    .before(bevy::ui::UiSystems::Prepare),
            );
    }
}

type ItalicLabels = Or<(
    With<CatalogueItalic>,
    With<party_frame::PartyTitle>,
    With<super::target_panel::TargetTitle>,
    With<network_status::NetPercentLabel>,
    With<network_status::NetworkTitle>,
    With<network_status::NetRatePrefix>,
    With<network_status::NetSendLabel>,
    With<network_status::NetRecvLabel>,
    With<super::vana_clock::VanaClockLabel>,
    With<menu_help_bar::MenuHelpCounter>,
    With<menu_help_bar::MenuHelpCaption>,
)>;

/// Text whose role face can differ from the one [`apply_role_fonts`] last gave it. Every role
/// that system reads needs its marker here. New text, new runs and new outline strokes match
/// through their own [`TextFont`].
type RoleFontChanges = Or<(
    Changed<TextFont>,
    (With<TextFont>, Or<(Changed<ChildOf>, Changed<Children>)>),
    Added<super::style::OutlineStroke>,
    Added<MenuLabelFace>,
    Added<super::style::PanelTitle>,
    Added<ProportionalFace>,
    Changed<party_frame::RefRowText>,
    Changed<equipment_screen::EquipText>,
    Added<status_panel::StatusPageTitle>,
    Added<status_panel::StatusPageCell>,
    AddedItalicLabels,
)>;

/// The members of [`ItalicLabels`].
type AddedItalicLabels = Or<(
    Added<CatalogueItalic>,
    Added<party_frame::PartyTitle>,
    Added<super::target_panel::TargetTitle>,
    Added<network_status::NetPercentLabel>,
    Added<network_status::NetworkTitle>,
    Added<network_status::NetRatePrefix>,
    Added<network_status::NetSendLabel>,
    Added<network_status::NetRecvLabel>,
    Added<super::vana_clock::VanaClockLabel>,
    Added<menu_help_bar::MenuHelpCounter>,
    Added<menu_help_bar::MenuHelpCaption>,
)>;

/// The optional inputs of the role faces, kept to notice one that is inserted or removed.
type RoleFontInputs = (
    Option<super::HudLettering>,
    Option<status_panel::StatusPageOpen>,
    [bool; 3],
);

fn role_fonts_changed(
    (hud, menu, list): (Res<HudFont>, Res<MenuFont>, Res<ListFont>),
    entity_face: Option<Res<EntityNameFont>>,
    ui_face: Option<Res<UiFont>>,
    hud_fonts: Option<Res<super::HudFonts>>,
    (lettering, page): (
        Option<Res<super::HudLettering>>,
        Option<Res<status_panel::StatusPageOpen>>,
    ),
    texts: Query<(), RoleFontChanges>,
    mut last: Local<Option<RoleFontInputs>>,
) -> bool {
    let inputs = (
        lettering.as_deref().copied(),
        page.as_deref().copied(),
        [
            entity_face.is_some(),
            ui_face.is_some(),
            hud_fonts.is_some(),
        ],
    );
    last.replace(inputs) != Some(inputs)
        || hud.is_changed()
        || menu.is_changed()
        || list.is_changed()
        || entity_face.is_some_and(|font| font.is_changed())
        || ui_face.is_some_and(|font| font.is_changed())
        || hud_fonts.is_some_and(|fonts| fonts.is_changed())
        || !texts.is_empty()
}

#[allow(clippy::too_many_arguments)]
fn apply_role_fonts(
    face: Res<HudFont>,
    (menu, list): (Res<MenuFont>, Res<ListFont>),
    (menu_labels, list_rows): (
        Query<Entity, Or<(With<MenuLabelFace>, With<super::style::PanelTitle>)>>,
        Query<Entity, With<ProportionalFace>>,
    ),
    entity_face: Option<Res<EntityNameFont>>,
    ui_face: Option<Res<UiFont>>,
    owned_faces: (
        Option<Res<super::HudLettering>>,
        Option<Res<super::HudFonts>>,
    ),
    page: Option<Res<status_panel::StatusPageOpen>>,
    labels: Query<(Entity, Has<menu_help_bar::MenuHelpCounter>), ItalicLabels>,
    rows: Query<(Entity, &party_frame::RefRowText)>,
    equipment: Query<(Entity, &equipment_screen::EquipText)>,
    job_cells: Query<
        Entity,
        Or<(
            With<status_panel::StatusPageTitle>,
            With<status_panel::StatusPageCell>,
        )>,
    >,
    parents: Query<&ChildOf>,
    children: Query<&Children>,
    outlines: Query<(), With<super::style::OutlineStroke>>,
    mut fonts: Query<&mut TextFont>,
) {
    if face.0 == Handle::default() {
        return;
    }
    let owned = |role| super::owned_font(role, owned_faces.0.as_deref(), owned_faces.1.as_deref());
    let regular = owned(super::FontRole::Body)
        .map(FontSource::Handle)
        .or_else(|| {
            ui_face
                .filter(|font| font.0 != Handle::default())
                .map(|font| FontSource::Handle(font.0.clone()))
        })
        .unwrap_or_else(|| TextFont::default().font);
    let named = entity_face
        .filter(|font| font.0 != Handle::default())
        .map(|font| FontSource::Handle(font.0.clone()))
        .unwrap_or_else(|| regular.clone());
    let italic = FontSource::Handle(face.0.clone());
    let mut select = |entity, source: &FontSource, count_family| {
        if let Ok(mut font) = fonts.get_mut(entity) {
            if font.font != *source {
                font.font = source.clone();
            }
        }
        let Ok(parent) = parents.get(entity) else {
            return;
        };
        let Ok(siblings) = children.get(parent.parent()) else {
            return;
        };
        if count_family || siblings.iter().any(|sibling| outlines.contains(sibling)) {
            for sibling in siblings.iter() {
                if let Ok(mut font) = fonts.get_mut(sibling) {
                    if font.font != *source {
                        font.font = source.clone();
                    }
                }
            }
        }
    };
    for (entity, count_family) in &labels {
        select(entity, &italic, count_family);
    }
    let menu_face =
        FontSource::Handle(owned(super::FontRole::Title).unwrap_or_else(|| menu.0.clone()));
    for entity in &menu_labels {
        select(entity, &menu_face, false);
    }
    let list_face = FontSource::Handle(list.0.clone());
    for entity in &list_rows {
        select(entity, &list_face, false);
        for run in children
            .get(entity)
            .into_iter()
            .flat_map(|runs| runs.iter())
        {
            select(run, &list_face, false);
        }
    }
    for (entity, role) in &rows {
        use party_frame::RefRowText;
        let source = match role {
            RefRowText::Name => &named,
            RefRowText::Hp | RefRowText::Mp | RefRowText::Tp => &italic,
            RefRowText::Zone => &regular,
        };
        select(entity, source, false);
    }
    for (entity, role) in &equipment {
        use equipment_screen::EquipRole;
        let source = match role.0 {
            EquipRole::StatusName => &named,
            EquipRole::StatusJob | EquipRole::StatusSubJob | EquipRole::StorageTitle => &menu_face,
            EquipRole::StatusVital(_)
            | EquipRole::StatusILvl
            | EquipRole::StatusAttr(_)
            | EquipRole::StatusCombat
            | EquipRole::Resistance(_)
            | EquipRole::CellCount(_)
            | EquipRole::StorageCount(_) => &italic,
            EquipRole::CellLabel(_) => &menu_face,
            // The item card's lines keep the face the shared card gives them.
            EquipRole::StorageRow(_) | EquipRole::DetailName | EquipRole::DetailRow(_) => {
                &list_face
            }
            _ => &regular,
        };
        select(entity, source, false);
    }
    // The pages the reference was seen to draw oblique; they share their cells.
    let oblique_page = page.is_some_and(|page| {
        use status_panel::StatusPageOpen;
        matches!(
            *page,
            StatusPageOpen::JobLevels | StatusPageOpen::CombatSkills | StatusPageOpen::CraftSkills
        )
    });
    let job_source = if oblique_page { &italic } else { &regular };
    for entity in &job_cells {
        select(entity, job_source, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::text::LineHeight;
    use kuluu_render_ui::entity_typography::{EntityNameFace, EntityTypographyPlugin};

    fn app(hud: Option<HudFace>, names: Option<EntityNameFace>) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Font>>()
            .init_resource::<UiFont>()
            .add_systems(Startup, kuluu_render_ui::ui_font::load_ui_font)
            .add_systems(Update, kuluu_render_ui::ui_font::apply_ui_font);
        if let Some(face) = hud {
            app.add_plugins(HudTypographyPlugin { face });
        }
        if let Some(face) = names {
            app.add_plugins(EntityTypographyPlugin { face });
        }
        app
    }

    fn font(app: &App, entity: Entity) -> FontSource {
        app.world().get::<TextFont>(entity).unwrap().font.clone()
    }

    fn regular(app: &App) -> FontSource {
        FontSource::Handle(app.world().resource::<UiFont>().0.clone())
    }

    #[test]
    fn standalone_provider_selection_preserves_names_body_text_and_outline_family() {
        for hud in [None, Some(HudFace::Regular), Some(HudFace::Oblique)] {
            for names in [
                None,
                Some(EntityNameFace::Regular),
                Some(EntityNameFace::Oblique),
            ] {
                let mut app = app(hud, names);
                let parent = app.world_mut().spawn(Node::default()).id();
                let title = app
                    .world_mut()
                    .spawn((
                        super::super::target_panel::TargetTitle,
                        Text::new("Target"),
                        TextFont::from_font_size(9.0),
                        ChildOf(parent),
                    ))
                    .id();
                let stroke = app
                    .world_mut()
                    .spawn((
                        super::super::style::OutlineStroke,
                        Text::new("Target"),
                        TextFont::from_font_size(9.0),
                        ChildOf(parent),
                    ))
                    .id();
                let reference_name = app
                    .world_mut()
                    .spawn((
                        party_frame::RefRowText::Name,
                        Text::new("Readability"),
                        TextFont::from_font_size(11.0),
                    ))
                    .id();
                let body = app
                    .world_mut()
                    .spawn((
                        Text::new(crate::hud::item_ui::NO_ITEM_PROMPT),
                        TextFont::from_font_size(14.0),
                    ))
                    .id();
                app.update();
                let title_source = if hud.is_some() {
                    FontSource::Handle(app.world().resource::<HudFont>().0.clone())
                } else {
                    regular(&app)
                };
                let name_source = if hud.is_some() && names.is_some() {
                    FontSource::Handle(app.world().resource::<EntityNameFont>().0.clone())
                } else {
                    regular(&app)
                };
                assert_eq!(font(&app, title), title_source);
                assert_eq!(font(&app, stroke), title_source);
                assert_eq!(font(&app, reference_name), name_source);
                assert_eq!(font(&app, body), regular(&app));
                assert_eq!(
                    app.world().get::<TextFont>(title).unwrap().font_size,
                    9.0.into()
                );
                app.world_mut().despawn(parent);
                app.update();
                assert!(app.world().get_entity(title).is_err());
                assert_eq!(font(&app, body), regular(&app));
            }
        }
    }

    #[test]
    fn shared_job_cells_restore_regular_face_when_another_page_reuses_them() {
        let mut app = app(Some(HudFace::Oblique), None);
        app.insert_resource(status_panel::StatusPageOpen::JobLevels);
        let row = app
            .world_mut()
            .spawn((
                status_panel::StatusPageCell { row: 0, slot: 0 },
                Text::new("Warrior"),
                TextFont::from_font_size(13.0),
                LineHeight::Px(17.0),
            ))
            .id();
        app.update();
        let italic = FontSource::Handle(app.world().resource::<HudFont>().0.clone());
        assert_eq!(font(&app, row), italic);
        for page in [
            status_panel::StatusPageOpen::CombatSkills,
            status_panel::StatusPageOpen::CraftSkills,
        ] {
            app.world_mut().insert_resource(page);
            app.update();
            assert_eq!(font(&app, row), italic, "{page:?}");
        }
        app.world_mut()
            .insert_resource(status_panel::StatusPageOpen::MagicSkills);
        app.update();
        assert_eq!(font(&app, row), regular(&app));
        app.world_mut()
            .insert_resource(status_panel::StatusPageOpen::JobLevels);
        app.update();
        assert_eq!(font(&app, row), italic);
        assert_eq!(
            *app.world().get::<LineHeight>(row).unwrap(),
            LineHeight::Px(17.0)
        );
    }

    #[test]
    fn equipment_slot_labels_take_the_bold_oblique_face() {
        use crate::hud::equipment_screen::{EquipRole, EquipText};
        use kuluu_render_core::equip_slot::EquipmentIndex;
        let mut app = app(Some(HudFace::Oblique), None);
        let label = app
            .world_mut()
            .spawn((
                EquipText(EquipRole::CellLabel(EquipmentIndex::Main)),
                Text::new("Main"),
                TextFont::from_font_size(9.0),
            ))
            .id();
        app.update();
        let bold = FontSource::Handle(app.world().resource::<MenuFont>().0.clone());
        assert_eq!(font(&app, label), bold);
        assert_ne!(font(&app, label), regular(&app));
    }

    #[test]
    fn an_equipment_storage_row_keeps_the_list_face() {
        use crate::hud::equipment_screen::{EquipRole, EquipText};
        let mut app = app(Some(HudFace::Oblique), None);
        let row = app
            .world_mut()
            .spawn((
                EquipText(EquipRole::StorageRow(0)),
                ProportionalFace,
                Text::new("Mog Safe"),
                TextFont::from_font_size(15.0),
            ))
            .id();
        app.update();
        let list = FontSource::Handle(app.world().resource::<ListFont>().0.clone());
        assert_eq!(font(&app, row), list);
    }

    #[test]
    fn the_equipment_item_card_keeps_the_list_face() {
        use crate::hud::equipment_screen::{EquipRole, EquipText};
        use crate::hud::item_screen::detail_card_text;
        let mut app = app(Some(HudFace::Oblique), None);
        let texts = [EquipRole::DetailName, EquipRole::DetailRow(0)].map(|role| {
            app.world_mut()
                .spawn(detail_card_text(EquipText(role)))
                .id()
        });
        app.update();
        let list = FontSource::Handle(app.world().resource::<ListFont>().0.clone());
        for text in texts {
            assert_eq!(font(&app, text), list);
        }
    }

    #[test]
    fn the_equipment_storage_title_takes_the_bold_oblique_face() {
        use crate::hud::equipment_screen::{EquipRole, EquipText};
        let mut app = app(Some(HudFace::Oblique), None);
        let title = app
            .world_mut()
            .spawn((
                EquipText(EquipRole::StorageTitle),
                Text::new("Storage Options"),
                TextFont::from_font_size(11.0),
            ))
            .id();
        app.update();
        let bold = FontSource::Handle(app.world().resource::<MenuFont>().0.clone());
        assert_eq!(font(&app, title), bold);
    }

    #[test]
    fn equipment_stack_counts_take_the_italic_face() {
        use crate::hud::equipment_screen::{EquipRole, EquipText};
        use kuluu_render_core::equip_slot::EquipmentIndex;
        let mut app = app(Some(HudFace::Oblique), None);
        let counts = [
            EquipRole::CellCount(EquipmentIndex::Main),
            EquipRole::StorageCount(0),
        ]
        .map(|role| {
            app.world_mut()
                .spawn((
                    EquipText(role),
                    CatalogueItalic,
                    Text::new("98"),
                    TextFont::from_font_size(11.0),
                ))
                .id()
        });
        app.update();
        let italic = FontSource::Handle(app.world().resource::<HudFont>().0.clone());
        for count in counts {
            assert_eq!(font(&app, count), italic);
        }
    }

    #[test]
    fn role_fonts_run_only_after_a_change_and_catch_late_markers() {
        #[derive(Resource, Default)]
        struct Seen(bool);
        let mut app = app(Some(HudFace::Oblique), None);
        app.init_resource::<Seen>().add_systems(
            PostUpdate,
            role_fonts_changed
                .pipe(|In(changed): In<bool>, mut seen: ResMut<Seen>| seen.0 = changed)
                .after(HudTypographySet),
        );
        let changed = |app: &mut App| {
            app.update();
            app.world().resource::<Seen>().0
        };
        let settle = |app: &mut App| {
            app.update();
            app.update();
            assert!(!changed(app));
        };
        let row = app
            .world_mut()
            .spawn((Text::new("Say"), TextFont::from_font_size(15.0)))
            .id();
        assert!(changed(&mut app));
        assert_eq!(font(&app, row), regular(&app));
        settle(&mut app);

        app.world_mut().entity_mut(row).insert(ProportionalFace);
        assert!(changed(&mut app));
        let list = FontSource::Handle(app.world().resource::<ListFont>().0.clone());
        assert_eq!(font(&app, row), list);
        settle(&mut app);

        app.world_mut()
            .entity_mut(row)
            .remove::<ProportionalFace>()
            .insert(network_status::NetSendLabel);
        assert!(changed(&mut app));
        let italic = FontSource::Handle(app.world().resource::<HudFont>().0.clone());
        assert_eq!(font(&app, row), italic);
        settle(&mut app);

        app.world_mut()
            .entity_mut(row)
            .remove::<network_status::NetSendLabel>()
            .insert(status_panel::StatusPageCell { row: 0, slot: 0 });
        assert!(changed(&mut app));
        assert_eq!(font(&app, row), regular(&app));
        settle(&mut app);

        app.insert_resource(status_panel::StatusPageOpen::JobLevels);
        assert!(changed(&mut app));
        assert_eq!(font(&app, row), italic);
        settle(&mut app);

        app.world_mut()
            .remove_resource::<status_panel::StatusPageOpen>();
        assert!(changed(&mut app));
        assert_eq!(font(&app, row), regular(&app));
        settle(&mut app);

        app.world_mut().get_mut::<TextFont>(row).unwrap().font = list;
        assert!(changed(&mut app));
        assert_eq!(font(&app, row), regular(&app));
    }

    #[test]
    fn list_rows_take_the_proportional_list_face() {
        let mut app = app(Some(HudFace::Oblique), None);
        let row = app
            .world_mut()
            .spawn((
                ProportionalFace,
                Text::new("Say"),
                TextFont::from_font_size(15.0),
            ))
            .id();
        app.update();
        let list = FontSource::Handle(app.world().resource::<ListFont>().0.clone());
        assert_eq!(font(&app, row), list);
        assert_ne!(font(&app, row), regular(&app));
    }

    #[test]
    fn a_proportional_text_gives_its_runs_the_list_face() {
        let mut app = app(Some(HudFace::Oblique), None);
        let line = app
            .world_mut()
            .spawn((
                ProportionalFace,
                Text::new("Say"),
                TextFont::from_font_size(15.0),
            ))
            .id();
        let run = app
            .world_mut()
            .spawn((
                TextSpan::new(" text"),
                TextFont::from_font_size(15.0),
                ChildOf(line),
            ))
            .id();
        app.update();
        let list = FontSource::Handle(app.world().resource::<ListFont>().0.clone());
        assert_eq!(font(&app, run), list);
        assert_ne!(font(&app, run), regular(&app));
    }

    #[test]
    fn oblique_face_preserves_shared_hud_width_and_line_measurements() {
        use ab_glyph::{Font as _, FontArc};
        let regular = FontArc::try_from_slice(kuluu_render_ui::ui_font::DEJAVU_SANS_MONO).unwrap();
        let italic =
            FontArc::try_from_slice(kuluu_render_ui::entity_typography::OBLIQUE_FONT).unwrap();
        assert_eq!(regular.units_per_em(), italic.units_per_em());
        assert_eq!(regular.height_unscaled(), italic.height_unscaled());
        for ch in (' '..='~').chain(std::iter::once('…')) {
            assert_ne!(italic.glyph_id(ch).0, 0);
            assert_eq!(
                regular.h_advance_unscaled(regular.glyph_id(ch)),
                italic.h_advance_unscaled(italic.glyph_id(ch))
            );
        }
    }

    #[test]
    fn capacity_pair_is_italic_without_inheriting_into_help_body() {
        let mut app = app(Some(HudFace::Oblique), None);
        let counter_group = app.world_mut().spawn(Node::default()).id();
        let numerator = app
            .world_mut()
            .spawn((
                menu_help_bar::MenuHelpCounter,
                Text::new("6"),
                TextFont::from_font_size(10.0),
                ChildOf(counter_group),
            ))
            .id();
        let capacity = app
            .world_mut()
            .spawn((
                Text::new("/30"),
                TextFont::from_font_size(10.0),
                ChildOf(counter_group),
            ))
            .id();
        let body = app
            .world_mut()
            .spawn((
                menu_help_bar::MenuHelpHint,
                Text::new(crate::hud::item_ui::NO_ITEM_PROMPT),
                TextFont::from_font_size(14.0),
            ))
            .id();
        app.update();
        let italic = FontSource::Handle(app.world().resource::<HudFont>().0.clone());
        assert_eq!(font(&app, numerator), italic);
        assert_eq!(font(&app, capacity), italic);
        assert_eq!(font(&app, body), regular(&app));
    }

    #[test]
    fn late_update_widgets_receive_their_face_before_ui_preparation() {
        #[derive(Resource, Default)]
        struct Seen(bool);
        let mut app = app(Some(HudFace::Oblique), None);
        app.init_resource::<Seen>().add_systems(
            Update,
            (|mut commands: Commands| {
                commands.spawn((
                    network_status::NetSendLabel,
                    Text::new("12345"),
                    TextFont::from_font_size(11.0),
                ));
            })
            .after(kuluu_render_ui::ui_font::apply_ui_font),
        );
        app.add_systems(
            PostUpdate,
            (|face: Res<HudFont>,
              labels: Query<&TextFont, With<network_status::NetSendLabel>>,
              mut seen: ResMut<Seen>| {
                seen.0 = labels
                    .iter()
                    .all(|font| font.font == FontSource::Handle(face.0.clone()))
                    && !labels.is_empty();
            })
            .after(HudTypographySet)
            .before(bevy::ui::UiSystems::Prepare),
        );
        app.update();
        assert!(app.world().resource::<Seen>().0);
    }
    #[test]
    fn catalogue_roles_are_oblique_without_restyling_body_or_help_siblings() {
        let mut app = app(Some(HudFace::Oblique), None);
        let parent = app.world_mut().spawn(Node::default()).id();
        let role = |world: &mut World, label: &str| {
            world
                .spawn((
                    CatalogueItalic,
                    Text::new(label),
                    TextFont::from_font_size(11.0),
                    ChildOf(parent),
                ))
                .id()
        };
        let label = role(app.world_mut(), "Next");
        let value = role(app.world_mut(), "1092:15");
        let heading = role(app.world_mut(), "Options");
        let row = app
            .world_mut()
            .spawn((
                Text::new("Cure"),
                TextFont::from_font_size(14.0),
                ChildOf(parent),
            ))
            .id();
        let help = app
            .world_mut()
            .spawn((
                menu_help_bar::MenuHelpHint,
                Text::new("Select target of spell."),
                TextFont::from_font_size(14.0),
                ChildOf(parent),
            ))
            .id();
        app.update();
        let italic = FontSource::Handle(app.world().resource::<HudFont>().0.clone());
        for entity in [label, value, heading] {
            assert_eq!(font(&app, entity), italic);
            assert!(!app
                .world()
                .entity(entity)
                .contains::<menu_help_bar::MenuHelpCounter>());
        }
        for entity in [row, help] {
            assert_eq!(font(&app, entity), regular(&app));
        }
        assert_eq!(
            app.world().get::<TextFont>(value).unwrap().font_size,
            TextFont::from_font_size(11.0).font_size
        );
    }
}
