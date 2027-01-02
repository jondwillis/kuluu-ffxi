//! The Celestite windows: the slot list of one alter ego type (`fe_equip`), the
//! owned list (`fe_inven`) and the item pane under them. The owner fills
//! [`TrustAscensionPanelView`]; this plugin draws it and removes it when the
//! view is empty. The reference windows are described in
//! docs/trust-ascension-research-20261202.md, F4.

use crate::hud::window_pane::mark_waiting;
use bevy::prelude::*;

use super::chrome;
use super::item_dat_root::{ItemDatRoot, ItemIconCache};
use super::item_screen::CoversCompassClock;
use super::list_view::{self, ScrollGripKey};
use super::style::{self, space, text_size, theme, Length};
use super::tinted_text::{add_tinted_text, TintedText};
use crate::hud::window_effect::WindowIdentity;

const ROW_HEIGHT: Length = Length::points(16.0);
const PANE_WIDTH: Length = Length::points(183.0);
const PANE_PADDING: Length = Length::points(4.0);
const BADGE_WIDTH: Length = Length::points(32.0);
/// Rows the reference's list window holds; the slot window matches its height.
const PANE_ROWS: f32 = 11.0;
/// Two description lines.
const PREVIEW_ROWS: f32 = 2.0;
const ICON_SIDE: Length = Length::points(12.0);
const LIST_GRIP: ScrollGripKey = ScrollGripKey("trust-ascension-celestite");

/// The first row and the cursor row of the Celestite list after the pointer scrolled it.
pub fn scrolled_by_pointer(
    drag: &mut list_view::ScrollGripDrag,
    (top, row): (usize, usize),
    total: usize,
    page: usize,
) -> Option<(usize, usize)> {
    drag.page_for_own_cursor(LIST_GRIP, top, row, total, page)
}

/// The badge of an open slot, drawn in Kuluu's own art.
const BADGE_FILL: Color = Color::Srgba(Srgba::new(0.16, 0.22, 0.45, 0.95));
const BADGE_EDGE: Color = Color::Srgba(Srgba::new(0.55, 0.68, 1.0, 1.0));
/// Behind a cursor row. The text keeps its own tone.
const CURSOR_FILL: Color = Color::Srgba(Srgba::new(1.0, 0.44, 0.69, 0.3));
/// The list tones, from the reference's half-scale colours: 0x80804020
/// picked, 0x80509050 equipped and 0x80404040 unusable.
const PICKED: Color = Color::Srgba(Srgba::new(1.0, 0.5, 0.25, 1.0));
const EQUIPPED: Color = Color::Srgba(Srgba::new(0.62, 1.0, 0.62, 1.0));
const UNUSABLE: Color = Color::Srgba(Srgba::new(0.5, 0.5, 0.5, 1.0));

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CelestiteTone {
    #[default]
    Usable,
    Picked,
    Equipped,
    Unusable,
}

/// One slot; a locked slot has neither part, and an open one may lack a badge.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CelestiteSlot {
    pub level: Option<u8>,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CelestiteRow {
    pub item_no: u16,
    pub name: String,
    pub tone: CelestiteTone,
}

/// What the windows show. A view without slots draws nothing.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct TrustAscensionPanelView {
    /// The alter ego type, the slot window's heading.
    pub heading: String,
    pub slots: Vec<CelestiteSlot>,
    /// The list rows on screen.
    pub list: Vec<CelestiteRow>,
    /// The first owned index in [`Self::list`].
    pub list_top: usize,
    /// Rows the owned list holds, on screen or not.
    pub list_total: usize,
    /// Marked while either window holds the keys.
    pub slot_cursor: Option<usize>,
    /// Marked only while the list holds the keys.
    pub list_cursor: Option<usize>,
    pub item_description: String,
}

#[derive(Component)]
struct Surface(TrustAscensionPanelView);

/// The systems that draw [`TrustAscensionPanelView`]. Its writer runs before this set.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct TrustAscensionPanelSystems;

pub struct TrustAscensionPanelPlugin;

impl Plugin for TrustAscensionPanelPlugin {
    fn build(&self, app: &mut App) {
        add_tinted_text(app);
        list_view::add_scroll_grip(app);
        app.init_resource::<TrustAscensionPanelView>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .add_systems(
                Update,
                update_surface
                    .in_set(TrustAscensionPanelSystems)
                    .before(chrome::apply_panel_chrome),
            );
    }
}

fn pane(width: Length, rows: f32) -> impl Bundle {
    let (mut node, background, border) = chrome::menu_frame();
    // A floor, not a fixed width: names stay on one line and widen the pane.
    node.min_width = width.val();
    node.min_height = ROW_HEIGHT.times(rows).plus(PANE_PADDING.times(2.0)).val();
    node.flex_direction = FlexDirection::Column;
    node.row_gap = Val::ZERO;
    node.padding = UiRect::all(PANE_PADDING.val());
    (node, background, border)
}

fn line() -> Node {
    Node {
        height: ROW_HEIGHT.val(),
        flex_shrink: 0.0,
        column_gap: space::GUTTER.val(),
        align_items: AlignItems::Center,
        ..default()
    }
}

fn text(value: &str, color: Color) -> impl Bundle {
    (
        Text::new(value.to_string()),
        list_view::row_label_layout(),
        style::text_font(text_size::BODY),
        style::text_outline(),
        TextColor(color),
    )
}

fn update_surface(
    mut commands: Commands,
    view: Res<TrustAscensionPanelView>,
    surfaces: Query<(Entity, &Surface)>,
    dat_root: Res<ItemDatRoot>,
    mut icon_cache: ResMut<ItemIconCache>,
    images: Option<ResMut<Assets<Image>>>,
) {
    let wanted = (!view.slots.is_empty()).then(|| view.clone());
    if surfaces.iter().count() == usize::from(wanted.is_some())
        && surfaces
            .iter()
            .all(|(_, surface)| Some(&surface.0) == wanted.as_ref())
    {
        return;
    }
    for (entity, _) in &surfaces {
        commands.entity(entity).despawn();
    }
    let Some(view) = wanted else {
        return;
    };
    let icons: Vec<Option<Handle<Image>>> = match images {
        Some(mut images) => view
            .list
            .iter()
            .map(|entry| icon_cache.ensure(entry.item_no, &dat_root, &mut images))
            .collect(),
        None => vec![None; view.list.len()],
    };
    commands
        .spawn((
            Surface(view.clone()),
            CoversCompassClock,
            Node {
                position_type: PositionType::Absolute,
                left: space::MARGIN.val(),
                top: space::BELOW_TOP_ROW.val(),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Stretch,
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z),
            kuluu_render_core::components::InGameEntity,
        ))
        .with_children(|root| {
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Stretch,
                ..default()
            })
            .with_children(|row| {
                let on_list = view.list_cursor.is_some();
                let mut slots = row.spawn((
                    WindowIdentity::new("trust-ascension-slots"),
                    pane(PANE_WIDTH, PANE_ROWS),
                ));
                mark_waiting(&mut slots, on_list);
                slots.with_children(|slots| spawn_slots(slots, &view));
                let mut list = row.spawn((
                    WindowIdentity::new("trust-ascension-list"),
                    pane(PANE_WIDTH, PANE_ROWS),
                ));
                mark_waiting(&mut list, !on_list);
                list.with_children(|list| {
                    spawn_list(list, &view, &icons);
                    spawn_list_scrollbar(list, &view);
                });
            });
            root.spawn((
                WindowIdentity::new("trust-ascension-preview"),
                pane(PANE_WIDTH.times(2.0), PREVIEW_ROWS),
            ))
            .with_children(|preview| {
                // The description keeps its own line breaks.
                preview.spawn((
                    TintedText(view.item_description.clone()),
                    style::text_font(text_size::BODY),
                    style::text_outline(),
                    TextColor(theme::TEXT),
                ));
            });
        });
}

fn marked(row: &mut EntityCommands, cursor: bool) {
    if cursor {
        row.insert(BackgroundColor(CURSOR_FILL));
    }
}

fn spawn_slots(pane: &mut ChildSpawnerCommands, view: &TrustAscensionPanelView) {
    pane.spawn(line()).with_children(|heading| {
        heading.spawn(text(&view.heading, theme::TEXT));
    });
    for (index, slot) in view.slots.iter().enumerate() {
        let mut row = pane.spawn(line());
        marked(&mut row, view.slot_cursor == Some(index));
        row.with_children(|row| {
            let mut badge = row.spawn(Node {
                width: BADGE_WIDTH.val(),
                flex_shrink: 0.0,
                justify_content: JustifyContent::Center,
                ..default()
            });
            if let Some(level) = slot.level {
                badge.insert((BackgroundColor(BADGE_FILL), BorderColor::all(BADGE_EDGE)));
                badge.with_children(|badge| {
                    badge.spawn(text(&format!("Lv{level}"), theme::TEXT));
                });
            }
            row.spawn(text(&slot.name, theme::TEXT));
        });
    }
}

fn spawn_list(
    pane: &mut ChildSpawnerCommands,
    view: &TrustAscensionPanelView,
    icons: &[Option<Handle<Image>>],
) {
    for (index, entry) in view.list.iter().enumerate() {
        let color = match entry.tone {
            CelestiteTone::Usable => theme::TEXT,
            CelestiteTone::Picked => PICKED,
            CelestiteTone::Equipped => EQUIPPED,
            CelestiteTone::Unusable => UNUSABLE,
        };
        let mut row = pane.spawn(line());
        marked(&mut row, view.list_cursor == Some(index));
        row.with_children(|row| {
            let mut icon = row.spawn(Node {
                width: ICON_SIDE.val(),
                height: ICON_SIDE.val(),
                flex_shrink: 0.0,
                ..default()
            });
            if let Some(Some(image)) = icons.get(index) {
                icon.insert(ImageNode::new(image.clone()));
            }
            row.spawn(text(&entry.name, color));
        });
    }
}

fn spawn_list_scrollbar(pane: &mut ChildSpawnerCommands, view: &TrustAscensionPanelView) {
    pane.spawn((list_view::scrollbar_dock(), ZIndex(1)))
        .with_children(|dock| {
            list_view::spawn_page_scrollbar(
                dock,
                Node {
                    width: list_view::scrollbar_track_width(),
                    align_self: AlignSelf::Stretch,
                    ..default()
                },
                list_view::list_bar_colors(),
                LIST_GRIP,
                view.list_top,
                view.list_total,
                view.list.len(),
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::pointer_marks::ScrollGrip;

    fn drawn(view: TrustAscensionPanelView) -> App {
        let mut app = App::new();
        app.add_plugins(TrustAscensionPanelPlugin)
            .insert_resource(view);
        app.update();
        app
    }

    fn view(owned: usize) -> TrustAscensionPanelView {
        TrustAscensionPanelView {
            slots: vec![CelestiteSlot {
                level: Some(1),
                name: "Celestite (Evasion)".into(),
            }],
            list: (0..owned.min(PANE_ROWS as usize))
                .map(|_| CelestiteRow::default())
                .collect(),
            list_total: owned,
            ..default()
        }
    }

    #[test]
    fn a_slot_name_stays_on_one_line() {
        let mut app = drawn(view(1));
        let breaks: Vec<LineBreak> = app
            .world_mut()
            .query::<(&Text, &TextLayout)>()
            .iter(app.world())
            .filter(|(text, _)| text.0 == "Celestite (Evasion)")
            .map(|(_, layout)| layout.linebreak)
            .collect();
        assert_eq!(breaks, [LineBreak::NoWrap]);
    }

    #[test]
    fn an_element_icon_in_the_item_description_draws_as_an_icon_cell() {
        let mut app = drawn(TrustAscensionPanelView {
            item_description: format!("{}+1", ffxi_dat::dmsg::ELEMENT_ICON_BASE),
            ..view(1)
        });
        app.update();
        let cells = app
            .world_mut()
            .query::<&crate::hud::icon_cell::IconCell>()
            .iter(app.world())
            .count();
        assert_eq!(cells, 1);
    }

    #[test]
    fn the_list_has_a_scrollbar_only_above_one_window() {
        let grips = |owned| {
            let mut app = drawn(view(owned));
            app.world_mut()
                .query_filtered::<(), With<ScrollGrip>>()
                .iter(app.world())
                .count()
        };
        assert_eq!(grips(11), 0);
        assert_eq!(grips(12), 1);
    }
}
