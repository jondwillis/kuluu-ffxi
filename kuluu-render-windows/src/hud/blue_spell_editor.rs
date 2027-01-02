//! The Blue Magic Set Spells editor, reached through Magic > Blue Magic > Options.
//!
//! The screen shows the numbered slots, the Total Points/Max box, the choice list and a
//! detail pane. `BlueSpellEditorUiPlugin` draws whatever `BlueSpellView` holds while the
//! editor is the open menu level. The client's `MagicMenuPlugin` owns the keys, fills the
//! view from the received selection and learned spells, and sends the set requests.
//! Without the UI plugin the editor opens blank; without the menu plugin it never opens.
//!
//! The status panel is the status sidebar's model, drawn at the left of the slots. The
//! Type window lists the monster families at the top right while it is open.
//! Spell icons come from the catalogue art when it is loaded and are left out otherwise.

mod model;

use crate::hud::window_pane::mark_waiting;
use bevy::prelude::*;
use bevy::text::LineHeight;

use ffxi_dat::catalogue_icons::{CatalogueIconOption, CatalogueIconSelectors};

use crate::hud::catalogue_menu::spawn_prepared;
use crate::hud::chrome::{menu_frame, spawn_title_row, TitlePlace};
use crate::hud::item_screen::DETAIL_LINE_PX;
use crate::hud::item_ui::{EQUIPPED, REMOVE_ALL};
use crate::hud::list_view::{self, row_label_layout, ScrollGripKey};
use crate::hud::menu_cell_art::MenuCellArtPlugin;
use crate::hud::menu_field::{self, MenuFieldPlugin};
use crate::hud::menu_list::{
    self, MenuList, MenuListPlugin, MenuListRow, MenuListSet, LIST_PADDING, TITLED_PANE_PADDING,
};
use crate::hud::status_sidebar::IDENTITY_PADDING;
use crate::hud::style::{space, spawn_title, text_font, text_size, theme, Length, PanelTitle};
use crate::hud::window_effect::WindowIdentity;
use crate::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render_ui::catalogue_art::CatalogueArt;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::row_budget::{BudgetFixed, BudgetFrame, RowBudget};
use kuluu_render_ui::ui_layout::HudLayoutSet;

pub use model::*;

/// One choice-list row as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceLine {
    pub label: String,
    /// The spell is in a slot now; drawn in the set tint.
    pub set: bool,
    /// Choosing it can change the set; a refused row is drawn faint.
    pub enabled: bool,
    /// The spell needs a higher Blue Mage level than the bound job has; drawn muted,
    /// as the reference draws these rows light grey and the rest white
    /// (docs/blue-magic-list-followup-paired-observations-implement-0e8f-w64-20261224.json).
    pub above_level: bool,
    pub icon: Option<CatalogueIconSelectors>,
}

/// The detail pane for the highlighted spell.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Detail {
    pub name: String,
    /// "Aquans - Magical" when the spell's family is known.
    pub family: Option<String>,
    pub level: Option<u16>,
    pub mp: Option<u16>,
    pub points: Option<u8>,
    pub description: String,
}

/// Everything one frame of the open editor shows.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewData {
    pub cursor: Cursor,
    /// The character's name, jobs, vitals and attributes. `None` before the first snapshot.
    pub status: Option<crate::hud::status_sidebar::StatusSidebarModel>,
    /// One entry per visible slot: the set spell's name, or `None` when empty.
    pub slots: Vec<Option<String>>,
    /// The icon of each slot's spell, in step with `slots`.
    pub slot_icons: Vec<Option<CatalogueIconSelectors>>,
    pub used: u16,
    pub max: u16,
    pub choices: Vec<ChoiceLine>,
    pub detail: Option<Detail>,
    pub help: String,
}

/// The editor's published view. `None` while the editor is closed or cannot bind.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct BlueSpellView(pub Option<ViewData>);

/// The help-bar title: "Refine by Type" while the Type window is open, else "Blue Magic".
pub fn title_text(view: &BlueSpellView) -> &'static str {
    title(
        view.0
            .as_ref()
            .is_some_and(|view| view.cursor.families.is_some()),
    )
}

/// The help-bar text while the editor is the open menu level.
pub fn help_text(view: &BlueSpellView) -> String {
    view.0
        .as_ref()
        .map(|view| view.help.clone())
        .unwrap_or_default()
}

#[derive(Component)]
struct EditorRoot;

#[derive(Component)]
struct FamilyRoot;

/// The rows of the choice column, which keep the window's height when fewer are listed
/// (docs/set-spells-slot-tints-and-type-filter-paired-observations-implement-0e8f-w95-20261225.json).
#[derive(Component)]
struct ChoiceRows;

/// The pane under the slot and choice columns, drawn with or without a [`Detail`].
#[derive(Component)]
struct DetailPane;

/// Rows the panes draw and page by: [`VISIBLE_ROWS`], or fewer where the chat
/// log leaves less room. The feature that fills [`BlueSpellView`] reads it.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlueSpellPage(pub usize);

impl Default for BlueSpellPage {
    fn default() -> Self {
        Self(VISIBLE_ROWS)
    }
}

pub struct BlueSpellEditorUiPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl BlueSpellEditorUiPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for BlueSpellEditorUiPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MenuFieldPlugin>() {
            app.add_plugins(MenuFieldPlugin);
        }
        if !app.is_plugin_added::<MenuCellArtPlugin>() {
            app.add_plugins(MenuCellArtPlugin);
        }
        list_view::add_scroll_grip(app);
        if !app.is_plugin_added::<MenuListPlugin>() {
            app.add_plugins(MenuListPlugin);
        }
        app.init_resource::<BlueSpellView>()
            .init_resource::<YesNoPrompt>()
            .init_resource::<BlueSpellPage>()
            .add_systems(self.spawn_schedule, (spawn_root, spawn_family_root))
            .add_systems(Update, (draw, publish_prompt).before(MenuListSet))
            .add_systems(Update, publish_page_rows.after(HudLayoutSet));
    }
}

fn editor_open(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(stack) if stack.current().is_some_and(|l| l.kind == MenuKind::BlueSpells))
}

fn spawn_root(mut commands: Commands) {
    commands.spawn((
        kuluu_render_core::components::InGameEntity,
        EditorRoot,
        crate::hud::item_screen::CoversCompassClock,
        GlobalZIndex(crate::hud::style::WINDOW_Z),
        crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::LeftStack),
        RowBudget::new(VISIBLE_ROWS, list_view::ROW_HEIGHT_PX),
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
            column_gap: space::GUTTER.val(),
            display: Display::None,
            ..default()
        },
    ));
}

fn spawn_family_root(mut commands: Commands) {
    commands.spawn((
        kuluu_render_core::components::InGameEntity,
        FamilyRoot,
        GlobalZIndex(crate::hud::style::WINDOW_Z),
        crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::RightMenus),
        Node {
            flex_direction: FlexDirection::Column,
            display: Display::None,
            ..default()
        },
    ));
}

const REMOVE_ALL_QUESTION: &str = "Remove all set blue magic spells?";

/// Publishes the Remove All question to the shared Yes | No window and clears it
/// when the editor or the question closes.
fn publish_prompt(mode: Res<InputMode>, view: Res<BlueSpellView>, mut prompt: ResMut<YesNoPrompt>) {
    let want = view
        .0
        .as_ref()
        .filter(|_| editor_open(&mode))
        .and_then(|view| view.cursor.prompt)
        .map(|yes| (REMOVE_ALL_QUESTION.to_owned(), usize::from(!yes)));
    match want {
        Some(want) => {
            if prompt.0.as_ref() != Some(&want) {
                prompt.0 = Some(want);
            }
        }
        // Another feature may own the prompt; clear only this question.
        None => {
            if prompt
                .0
                .as_ref()
                .is_some_and(|(text, _)| text == REMOVE_ALL_QUESTION)
            {
                prompt.0 = None;
            }
        }
    }
}

/// Publishes the budget's rows. A redraw leaves the panes without a layout for
/// a frame, and a budget measured then counts no chrome, so it is skipped.
fn publish_page_rows(
    budgets: Query<&RowBudget, With<EditorRoot>>,
    panes: Query<&ComputedNode, With<DetailPane>>,
    mut page: ResMut<BlueSpellPage>,
) {
    let laid = panes.iter().any(|pane| !pane.is_empty());
    if let (true, Ok(budget)) = (laid, budgets.single()) {
        page.set_if_neq(BlueSpellPage(budget.visible()));
    }
}

/// Icon option the catalogue art qualifies; the editor draws the same icons as the lists.
const ICON_OPTION: CatalogueIconOption = CatalogueIconOption::Alternate;

#[derive(Default)]
struct Shown {
    data: Option<ViewData>,
    icons_ready: bool,
}

fn draw(
    mode: Res<InputMode>,
    view: Res<BlueSpellView>,
    art: Option<Res<CatalogueArt>>,
    images: Option<Res<Assets<Image>>>,
    mut root_q: Query<(Entity, &mut Node), With<EditorRoot>>,
    mut family_q: Query<(Entity, &mut Node), (With<FamilyRoot>, Without<EditorRoot>)>,
    mut commands: Commands,
    mut shown: Local<Shown>,
) {
    let Ok((root, mut node)) = root_q.single_mut() else {
        return;
    };
    let data = view.0.as_ref().filter(|_| editor_open(&mode));
    let Some(data) = data else {
        if node.display != Display::None {
            node.display = Display::None;
            commands.entity(root).despawn_children();
        }
        if let Ok((family, mut family_node)) = family_q.single_mut() {
            if family_node.display != Display::None {
                family_node.display = Display::None;
                commands.entity(family).despawn_children();
            }
        }
        *shown = Shown::default();
        return;
    };
    let icons = Icons::new(art.as_deref(), images.as_deref());
    let ready = icons.ready_for(data);
    if shown.data.as_ref() == Some(data) && shown.icons_ready == ready {
        return;
    }
    node.display = Display::Flex;
    commands.entity(root).despawn_children();
    commands
        .entity(root)
        .with_children(|root| build(root, data, &icons));
    if let Ok((family, mut family_node)) = family_q.single_mut() {
        commands.entity(family).despawn_children();
        match data.cursor.families {
            Some(row) => {
                family_node.display = Display::Flex;
                commands
                    .entity(family)
                    .with_children(|window| family_window(window, row));
            }
            None => family_node.display = Display::None,
        }
    }
    shown.data = Some(data.clone());
    shown.icons_ready = ready;
}

/// The catalogue art and images that draw spell icons. Rows draw no icon until both exist.
struct Icons<'a> {
    art: Option<&'a CatalogueArt>,
    images: Option<&'a Assets<Image>>,
}

impl<'a> Icons<'a> {
    fn new(art: Option<&'a CatalogueArt>, images: Option<&'a Assets<Image>>) -> Self {
        Self { art, images }
    }

    fn element(
        &self,
        selectors: CatalogueIconSelectors,
    ) -> Option<&'a kuluu_render_ui::catalogue_art::PreparedCatalogueElement> {
        let element = self.art?.icon(selectors, Some(ICON_OPTION)).ok()?;
        let images = self.images?;
        (!element.parts().is_empty()
            && element
                .parts()
                .iter()
                .all(|part| images.contains(part.prepared.image.id())))
        .then_some(element)
    }

    /// How many of the view's icons can be drawn now; a change redraws the editor.
    fn ready_for(&self, data: &ViewData) -> bool {
        data.slot_icons
            .iter()
            .flatten()
            .chain(data.choices.iter().filter_map(|line| line.icon.as_ref()))
            .all(|&selectors| self.element(selectors).is_some())
    }

    fn spawn(&self, parent: &mut ChildSpawnerCommands, icon: Option<CatalogueIconSelectors>) {
        parent
            .spawn(Node {
                width: Length::points(ICON_BOX).val(),
                height: Length::points(ICON_BOX).val(),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|slot| {
                if let Some(element) = icon.and_then(|icon| self.element(icon)) {
                    spawn_prepared(slot, element, Vec2::ZERO, ICON_TINT, &mut Vec::new());
                }
            });
    }
}

const ICON_BOX: f32 = 16.0;
const ICON_TINT: u32 = 0x8080_8080;

/// The Type window: one pill per family, as the Magic Spells list draws its rows.
fn family_window(window: &mut ChildSpawnerCommands, highlighted: usize) {
    let (mut list, mut node, fill, border) = menu_list::frame();
    let families = MenuList {
        rows: FAMILIES.into_iter().map(MenuListRow::pill).collect(),
        cursor: Some(highlighted),
        focused: true,
        ..default()
    };
    menu_list::present_unspawned(&mut node, &mut list, Some(families));
    menu_list::place_titled_pane(&mut node);
    window
        .spawn((
            WindowIdentity::new("blue-families"),
            list,
            node,
            fill,
            border,
        ))
        .with_children(|panel| {
            box_title(panel, "Magic Spells");
            menu_list::spawn_slots(panel, FAMILIES.len(), |_, _| {});
        });
}

/// A box title on its top rule.
fn box_title(panel: &mut ChildSpawnerCommands, text: &str) {
    spawn_title_row(panel, |row| spawn_title(row, (), text));
}

/// The reference draws the slot list 179 and the spell list 180 wide. The detail pane spans both.
const LIST_WIDTH: Length = Length::points(180.0);
/// Height of the reference Total Points/Max box, in the same frame.
const POINTS_HEIGHT: Length = Length::points(53.0);
/// Width of the violet tile behind a slot number, in the same frame.
const SLOT_TILE: Length = Length::points(16.0);
/// Text lines the detail pane holds with nothing in it. Their height is that of
/// the reference's empty pane, level with the Total Points/Max box.
const DETAIL_MIN_LINES: f32 = 3.0;
const DETAIL_MIN_HEIGHT: Length = Length::points(DETAIL_LINE_PX)
    .times(DETAIL_MIN_LINES)
    .plus(LIST_PADDING.times(2.0));

/// Left indent of the detail pane's description and facts lines under the spell name,
/// about one character as the reference draws it
/// (docs/set-spells-detail-pane-kuluu-check-implement-0e8f-w94-20261225.json).
const DETAIL_INDENT: Length = space::GUTTER.times(6.0);

const SLOT_GRIP: ScrollGripKey = ScrollGripKey("blue_spell_slots");
const CHOICE_GRIP: ScrollGripKey = ScrollGripKey("blue_spell_choices");

/// Scrolls the list that has the keys by the pointer. `rows` counts the spell list.
pub fn scroll_by_pointer(
    cursor: &mut Cursor,
    slots: usize,
    rows: usize,
    drag: &mut list_view::ScrollGripDrag,
) {
    if cursor.families.is_some() || cursor.prompt.is_some() {
        return;
    }
    let page = cursor.rows_shown();
    match cursor.focus {
        Focus::Slots => {
            let (start, slot) = (cursor.slot_offset, cursor.slot);
            if let Some(next) = drag.page_for_own_cursor(SLOT_GRIP, start, slot, slots, page) {
                (cursor.slot_offset, cursor.slot) = next;
            }
        }
        Focus::Choices => {
            let (start, row) = (cursor.row_offset, cursor.row);
            if let Some(next) = drag.page_for_own_cursor(CHOICE_GRIP, start, row, rows, page) {
                (cursor.row_offset, cursor.row) = next;
            }
        }
    }
}

/// Text of the slot numbers and the question box.
fn label(p: &mut ChildSpawnerCommands, text: impl Into<String>, color: Color) {
    p.spawn((
        Text::new(text),
        text_font(text_size::TITLE),
        TextColor(color),
    ));
}

/// Text of a slot or spell row, at the shared list size.
fn list_label(p: &mut ChildSpawnerCommands, text: impl Into<String>, color: Color) {
    p.spawn((
        Text::new(text),
        list_view::list_row_text_style(),
        TextColor(color),
        row_label_layout(),
    ));
}

/// Text of the detail pane: the list rows' face, wrapping at the item detail line pitch.
fn detail_label(p: &mut ChildSpawnerCommands, text: impl Into<String>) {
    p.spawn((
        Text::new(text),
        list_view::list_row_text_style(),
        LineHeight::RelativeToFont(DETAIL_LINE_PX / text_size::LIST.pt()),
        TextColor(theme::LIST_TEXT),
    ));
}

/// One line under the spell name, indented and as wide as the pane.
fn detail_body_line(p: &mut ChildSpawnerCommands, text: impl Into<String>) {
    p.spawn(Node {
        width: Val::Percent(100.0),
        padding: UiRect::left(DETAIL_INDENT.val()),
        ..default()
    })
    .with_children(|line| detail_label(line, text));
}

/// A box of rows. Rows touch, so that their pitch is the shared row height.
fn frame_parts(
    width: Length,
) -> (
    Node,
    BackgroundColor,
    (BorderColor, crate::hud::chrome::PanelChrome),
) {
    let (mut node, background, border) = menu_frame();
    node.width = width.val();
    node.flex_shrink = 0.0;
    node.flex_direction = FlexDirection::Column;
    node.row_gap = Val::ZERO;
    node.padding = UiRect::axes(space::GUTTER.times(2.0).val(), LIST_PADDING.val());
    (node, background, border)
}

/// [`frame_parts`] with room under the title on the top rule.
fn titled_frame(
    width: Length,
) -> (
    Node,
    BackgroundColor,
    (BorderColor, crate::hud::chrome::PanelChrome),
) {
    let mut frame = frame_parts(width);
    frame.0.padding.top = TITLED_PANE_PADDING.val();
    frame
}

/// The points box's title, lettered as the Status window letters its name: the
/// reference draws it larger than a title on a top rule.
fn points_title(row: &mut ChildSpawnerCommands) {
    row.spawn(Node::default()).with_children(|holder| {
        holder.spawn((
            PanelTitle,
            Text::new("Total Points/Max"),
            crate::hud::status_sidebar::status_name_style(),
            TextColor(theme::TEXT),
        ));
    });
}

/// The used and allowed points, the slash spaced as the reference draws it.
fn points_value(used: u16, max: u16) -> String {
    format!("{used}\u{2009}/\u{2009}{max}")
}

fn build(root: &mut ChildSpawnerCommands, data: &ViewData, icons: &Icons) {
    root.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: space::GUTTER.val(),
        margin: UiRect::right(space::GUTTER.val()),
        ..default()
    })
    .with_children(|left| {
        if let Some(status) = &data.status {
            let mut frame = titled_frame(space::PANEL_WIDTH);
            frame.0.padding.left = IDENTITY_PADDING.val();
            frame.0.padding.right = IDENTITY_PADDING.val();
            left.spawn((WindowIdentity::new("blue-status"), frame))
                .with_children(|panel| status_box(panel, status));
        }
        let mut points_frame = titled_frame(space::PANEL_WIDTH);
        points_frame.0.height = POINTS_HEIGHT.val();
        crate::hud::chrome::clear_title(&mut points_frame.0);
        points_frame.0.justify_content = JustifyContent::FlexEnd;
        points_frame.0.align_items = AlignItems::FlexEnd;
        // The reference draws the value above the box's foot.
        points_frame.0.padding.bottom = space::MARGIN.times(0.5).val();
        let points_window = (WindowIdentity::new("blue-points"), points_frame);
        left.spawn(points_window).with_children(|points| {
            // The title fills the box, and the reference draws no rule beside it.
            crate::hud::chrome::spawn_title_row_at(points, TitlePlace::Bare, points_title);
            points.spawn((
                Text::new(points_value(data.used, data.max)),
                crate::hud::status_sidebar::status_name_style(),
                TextColor(theme::TEXT),
            ));
        });
    });
    // The detail pane sits under the slot and choice columns and spans both of them.
    root.spawn(Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Stretch,
        row_gap: space::GUTTER.val(),
        ..default()
    })
    .with_children(|right| {
        right
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: space::GUTTER.val(),
                ..default()
            })
            .with_children(|lists| {
                let mut slots =
                    lists.spawn((WindowIdentity::new("blue-slots"), frame_parts(LIST_WIDTH)));
                mark_waiting(&mut slots, data.cursor.pane_waits(Focus::Slots));
                slots.with_children(|slots| slot_column(slots, data, icons));
                let mut choices = lists.spawn((
                    WindowIdentity::new("blue-choices"),
                    frame_parts(LIST_WIDTH),
                    // Both list boxes are alike; the budget counts one.
                    BudgetFrame,
                ));
                mark_waiting(&mut choices, data.cursor.pane_waits(Focus::Choices));
                choices.with_children(|choices| choice_column(choices, data, icons));
            });
        let mut detail = frame_parts(LIST_WIDTH);
        // Zero base width keeps the wrapped text from widening the lists above it;
        // the minimum width then stretches the pane to the full width of both columns.
        detail.0.width = Length::points(0.0).val();
        detail.0.min_width = Val::Percent(100.0);
        detail.0.min_height = DETAIL_MIN_HEIGHT.val();
        detail.0.flex_shrink = 1.0;
        right
            .spawn((
                DetailPane,
                BudgetFixed(space::GUTTER.pt()),
                WindowIdentity::new("blue-detail"),
                detail,
            ))
            .with_children(|detail| detail_box(detail, data));
    });
}

/// The Type window or the Remove All question holds the cursor.
fn takes_input_elsewhere(cursor: &Cursor) -> bool {
    cursor.families.is_some() || cursor.prompt.is_some()
}

fn slot_column(p: &mut ChildSpawnerCommands, data: &ViewData, icons: &Icons) {
    let cursor = &data.cursor;
    let active = cursor.focus == Focus::Slots;
    // The slot cursor stays lit while the choice list takes input; only the pointer leaves.
    let pointing = active && !takes_input_elsewhere(cursor);
    for (slot, name) in data
        .slots
        .iter()
        .enumerate()
        .skip(cursor.slot_offset)
        .take(cursor.rows_shown())
    {
        let lit = slot == cursor.slot;
        p.spawn(menu_field::cursor_row(lit, lit && pointing))
            .with_children(|line| {
                menu_field::spawn_cursor_row_parts(line, lit);
                line.spawn((
                    Node {
                        width: SLOT_TILE.val(),
                        justify_content: JustifyContent::Center,
                        border_radius: BorderRadius::all(space::GUTTER.val()),
                        ..default()
                    },
                    BackgroundColor(theme::SLOT_TILE),
                ))
                .with_children(|tile| {
                    let color = if slot == cursor.slot {
                        theme::CURSOR
                    } else {
                        theme::LIST_TEXT
                    };
                    label(tile, format!("{:02}", slot + 1), color);
                });
                if let Some(name) = name {
                    icons.spawn(line, data.slot_icons.get(slot).copied().flatten());
                    list_label(line, name.clone(), theme::LIST_TEXT);
                }
            });
    }
    list_view::spawn_docked_page_scrollbar(
        p,
        SLOT_GRIP,
        cursor.slot_offset,
        data.slots.len(),
        cursor.rows_shown(),
    );
}

fn choice_rows(p: &mut ChildSpawnerCommands, data: &ViewData, icons: &Icons, active: bool) {
    let cursor = &data.cursor;
    for (row, line) in data
        .choices
        .iter()
        .enumerate()
        .skip(cursor.row_offset)
        .take(cursor.rows_shown())
    {
        let selected = active && row == cursor.row;
        // The Type row is the list's header, which holds the cursor like any row.
        if row == TYPE_ROW {
            let (state, mut node, fill, edge) = menu_field::cursor_row(false, selected);
            list_view::place_header_label(&mut node);
            p.spawn((state, node, fill, edge)).with_children(|header| {
                list_view::spawn_list_header_parts(
                    header,
                    &list_view::header_label("Type"),
                    selected,
                );
                menu_field::spawn_pointer(header);
            });
            continue;
        }
        // A spell that waits for its slot stays lit; the pointer is on the slots.
        let lit = selected || (cursor.held.is_some() && row == cursor.row);
        p.spawn(menu_field::cursor_row(lit, selected))
            .with_children(|entry| {
                menu_field::spawn_cursor_row_parts(entry, lit);
                icons.spawn(entry, line.icon);
                let color = if row == REMOVE_ALL_ROW {
                    REMOVE_ALL
                } else if line.set {
                    EQUIPPED
                } else if line.above_level {
                    theme::MUTED
                } else if !line.enabled {
                    theme::FAINT
                } else {
                    theme::LIST_TEXT
                };
                list_label(entry, line.label.clone(), color);
            });
    }
}

fn choice_column(p: &mut ChildSpawnerCommands, data: &ViewData, icons: &Icons) {
    let cursor = &data.cursor;
    let active = cursor.focus == Focus::Choices && !takes_input_elsewhere(cursor);
    let rows = Node {
        flex_direction: FlexDirection::Column,
        min_height: Length::points(list_view::ROW_HEIGHT_PX)
            .times(cursor.rows_shown() as f32)
            .val(),
        ..default()
    };
    p.spawn((ChoiceRows, rows))
        .with_children(|p| choice_rows(p, data, icons, active));
    list_view::spawn_docked_page_scrollbar(
        p,
        CHOICE_GRIP,
        cursor.row_offset,
        data.choices.len(),
        cursor.rows_shown(),
    );
}

fn detail_box(p: &mut ChildSpawnerCommands, data: &ViewData) {
    let Some(detail) = &data.detail else {
        return;
    };
    p.spawn(Node {
        justify_content: JustifyContent::SpaceBetween,
        column_gap: space::GUTTER.val(),
        width: Val::Percent(100.0),
        ..default()
    })
    .with_children(|header| {
        detail_label(header, detail.name.clone());
        if let Some(family) = &detail.family {
            detail_label(header, format!("({family})"));
        }
    });
    // Each body line is its own text node, so Bevy wraps it at the pane width on word
    // boundaries and the pane grows with the wrapped line count.
    for line in detail.description.lines() {
        detail_body_line(p, line.to_string());
    }
    let mut facts = Vec::new();
    if let Some(level) = detail.level {
        facts.push(format!("Lv.{level}"));
    }
    if let Some(mp) = detail.mp {
        facts.push(format!("MP cost {mp}"));
    }
    if let Some(points) = detail.points {
        facts.push(format!("Blue Magic Points {points}"));
    }
    if !facts.is_empty() {
        detail_body_line(p, facts.join("  "));
    }
}

fn status_box(
    p: &mut ChildSpawnerCommands,
    status: &crate::hud::status_sidebar::StatusSidebarModel,
) {
    use crate::hud::status_sidebar::{
        spawn_value_line, status_job_style, status_name_style, value_row_margin,
    };
    box_title(p, "Status");
    p.spawn((
        Text::new(status.name.clone()),
        status_name_style(),
        TextColor(theme::TEXT),
        TextLayout::no_wrap(),
    ));
    let jobs = [
        (&status.job, status.job_emphasis.colour()),
        (&status.sub_job, theme::TEXT),
    ];
    for (line, color) in jobs {
        if !line.is_empty() {
            p.spawn((
                Text::new(line.clone()),
                status_job_style(),
                TextColor(color),
                TextLayout::no_wrap(),
            ));
        }
    }
    for (name, value) in &status.lines {
        spawn_value_line(p, name, value, value_row_margin(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_field::MenuField;
    use crate::hud::menu_list::MenuListSlot;
    use crate::hud::status_sidebar::{status_sidebar_model, JobLineEmphasis};
    use bevy::text::LetterSpacing;

    fn data(cursor: Cursor) -> ViewData {
        ViewData {
            cursor,
            status: None,
            slots: vec![None, None],
            slot_icons: vec![None, None],
            used: 0,
            max: 55,
            choices: ["Type >", "(Remove All)", "Venom Shell"]
                .map(|label| ChoiceLine {
                    label: label.to_owned(),
                    set: false,
                    enabled: true,
                    above_level: false,
                    icon: None,
                })
                .to_vec(),
            detail: None,
            help: String::new(),
        }
    }

    /// The `(lit, pointed)` state of every shared row and plate the editor spawns.
    fn marks(cursor: Cursor) -> Vec<(bool, bool)> {
        let data = data(cursor);
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build(root, &data, &Icons::new(None, None)));
        });
        app.update();
        let mut query = app.world_mut().query::<&MenuField>();
        query
            .iter(app.world())
            .map(|field| (field.lit, field.pointed))
            .collect()
    }

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<super::EditorRoot, _>(
            super::spawn_root,
        );
    }

    #[test]
    fn the_panes_take_the_rows_that_clear_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
        for (window, scale) in cases() {
            let case = format!("{window} x{scale}");
            let mut laid = app(window, scale);
            let mut view = data(Cursor {
                focus: Focus::Choices,
                row: 25,
                row_offset: 16,
                ..default()
            });
            view.slots = vec![None; 20];
            view.slot_icons = vec![None; 20];
            let spell = view.choices[2].clone();
            view.choices.resize(30, spell);
            view.detail = Some(Detail {
                name: "Venom Shell".into(),
                ..default()
            });
            laid.insert_resource(InputMode::Menu(
                kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::BlueSpells),
            ))
            .insert_resource(BlueSpellView(Some(view)))
            .add_plugins(BlueSpellEditorUiPlugin::new(Startup));
            settle(&mut laid);
            let rows = laid.world().resource::<BlueSpellPage>().0;
            // The feature puts the published page on the cursor.
            if let Some(view) = &mut laid.world_mut().resource_mut::<BlueSpellView>().0 {
                view.cursor.shown_rows = Some(rows);
                view.cursor.clamp(20, 30);
            }
            settle(&mut laid);
            assert_eq!(laid.world().resource::<BlueSpellPage>().0, rows, "{case}");
            if scale == 1.0 {
                assert_eq!(rows, VISIBLE_ROWS, "{case}");
            }
            if window.y == 720 && scale == 2.0 {
                assert!(rows < VISIBLE_ROWS, "{case}: {rows}");
            }
            let editor = rects::<With<EditorRoot>>(&mut laid)[0];
            let drawn = rects::<With<MenuField>>(&mut laid);
            assert_eq!(drawn.len(), rows * 2, "{case}");
            assert_rows_clear(
                &mut laid,
                editor,
                &drawn,
                list_view::ROW_HEIGHT_PX * scale,
                &case,
            );
        }
    }

    /// The status and points boxes are a fixed column beside the budgeted
    /// lists.
    #[test]
    fn the_left_column_is_clear_of_the_log_or_may_cover_it() {
        use crate::hud::row_budget_probe::{app, assert_fixed, cases, settle};
        let snapshot = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(7),
            party: vec![kuluu_snapshot::PartyMember {
                id: 7,
                act_index: 0,
                name: Some("Surveythrr".into()),
                hp: 1888,
                mp: 1234,
                tp: 3000,
                hp_pct: 100,
                mp_pct: 100,
                zone_no: 0,
                main_job: 16,
                main_job_lv: 99,
                sub_job: 3,
                sub_job_lv: 59,
                is_party_leader: false,
                is_alliance_leader: false,
                party_no: 0,
                is_level_sync: false,
                in_mog_house: false,
            }],
            stats: Some(kuluu_snapshot::CharStats {
                str_: 120,
                dex: 120,
                vit: 120,
                agi: 120,
                int_: 120,
                mnd: 120,
                chr: 120,
                bonus: [115; 7],
                hp_max: 1888,
                ..Default::default()
            }),
            ..Default::default()
        };
        for (window, scale) in cases() {
            let case = format!("{window} x{scale}");
            let mut laid = app(window, scale);
            let mut view = data(Cursor::default());
            view.status = Some(status_sidebar_model(&snapshot, &Default::default()));
            view.slots = vec![None; 20];
            view.slot_icons = vec![None; 20];
            view.used = 80;
            view.max = 80;
            let spell = view.choices[2].clone();
            view.choices.resize(30, spell);
            view.detail = Some(Detail {
                name: "Venom Shell".into(),
                ..default()
            });
            laid.insert_resource(InputMode::Menu(
                kuluu_render_ui::input_mode::MenuStack::direct(MenuKind::BlueSpells),
            ))
            .insert_resource(BlueSpellView(Some(view)))
            .add_plugins(BlueSpellEditorUiPlugin::new(Startup));
            settle(&mut laid);
            let rows = laid.world().resource::<BlueSpellPage>().0;
            if let Some(view) = &mut laid.world_mut().resource_mut::<BlueSpellView>().0 {
                view.cursor.shown_rows = Some(rows);
                view.cursor.clamp(20, 30);
            }
            assert_fixed::<EditorRoot>(&mut laid, window, scale, Some(2.0), &case);
        }
    }

    #[test]
    fn the_cursor_rows_are_shared_rows_and_the_slot_stays_lit_under_the_choices() {
        let slots = marks(Cursor::default());
        assert_eq!(slots.len(), 5, "two slots, the header and two choices");
        assert_eq!(slots.iter().filter(|m| **m == (true, true)).count(), 1);
        assert_eq!(slots.iter().filter(|m| **m == (false, false)).count(), 4);

        let choices = marks(Cursor {
            focus: Focus::Choices,
            row: 2,
            ..default()
        });
        assert_eq!(choices.iter().filter(|m| **m == (true, false)).count(), 1);
        assert_eq!(choices.iter().filter(|m| **m == (true, true)).count(), 1);
    }

    #[test]
    fn the_boxes_take_the_reference_widths_and_the_rows_the_list_size() {
        let mut view = data(Cursor::default());
        view.status = None;
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build(root, &view, &Icons::new(None, None)));
        });
        app.update();
        let mut boxes = app
            .world_mut()
            .query_filtered::<&Node, With<crate::hud::chrome::PanelChrome>>();
        let boxes: Vec<&Node> = boxes.iter(app.world()).collect();
        let width = |length: Length| boxes.iter().filter(|n| n.width == length.val()).count();
        assert_eq!(width(space::PANEL_WIDTH), 1, "the points box");
        assert_eq!(width(LIST_WIDTH), 2, "the slot and spell lists");
        assert!(boxes.iter().all(|n| n.row_gap == Val::ZERO));
        let mut fonts = app.world_mut().query::<(&Text, &TextFont)>();
        let (_, spell) = fonts
            .iter(app.world())
            .find(|(text, _)| text.0 == "Venom Shell")
            .expect("spell row");
        assert_eq!(spell.font_size, text_size::LIST.into());
    }

    #[test]
    fn one_type_header_leads_a_tinted_remove_all_and_long_lists_take_scroll_bars() {
        let mut view = data(Cursor::default());
        view.slots = vec![None; 20];
        view.slot_icons = vec![None; 20];
        let spell = view.choices[2].clone();
        view.choices.resize(30, spell);
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build(root, &view, &Icons::new(None, None)));
        });
        app.update();
        let mut texts = app.world_mut().query::<(&Text, &TextColor)>();
        let texts: Vec<(String, Color)> = texts
            .iter(app.world())
            .map(|(text, color)| (text.0.clone(), color.0))
            .collect();
        let types = texts.iter().filter(|(text, _)| text.starts_with("Type"));
        assert_eq!(types.count(), 1);
        assert!(texts.contains(&("(Remove All)".to_owned(), REMOVE_ALL)));
        let spells = texts.iter().filter(|(text, _)| text == "Venom Shell");
        assert_eq!(
            spells.count(),
            VISIBLE_ROWS - 2,
            "the header and Remove All"
        );
        let mut grips = app.world_mut().query::<&ScrollGripKey>();
        let mut grips: Vec<&str> = grips.iter(app.world()).map(|key| key.0).collect();
        grips.sort_unstable();
        assert_eq!(grips, [CHOICE_GRIP.0, SLOT_GRIP.0]);
    }

    #[test]
    fn a_scrolled_list_drops_the_type_header() {
        let mut view = data(Cursor {
            focus: Focus::Choices,
            row: 20,
            row_offset: 11,
            ..default()
        });
        let spell = view.choices[2].clone();
        view.choices.resize(30, spell);
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build(root, &view, &Icons::new(None, None)));
        });
        app.update();
        let mut texts = app.world_mut().query::<&Text>();
        let texts: Vec<&str> = texts
            .iter(app.world())
            .map(|text| text.0.as_str())
            .collect();
        assert!(!texts.iter().any(|text| text.starts_with("Type")));
        let spells = texts.iter().filter(|text| **text == "Venom Shell");
        assert_eq!(spells.count(), VISIBLE_ROWS);
    }

    #[test]
    fn the_spell_column_keeps_its_ten_rows_height_under_a_filter() {
        // Unfiltered, a filter with one spell, and a filter with none.
        for (listed, drawn) in [(30, VISIBLE_ROWS), (3, 3), (2, 2)] {
            let mut view = data(Cursor::default());
            let spell = view.choices[2].clone();
            view.choices.resize(listed, spell);
            let mut app = App::new();
            app.add_systems(Update, move |mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(|root| build(root, &view, &Icons::new(None, None)));
            });
            app.update();
            let window = Length::points(list_view::ROW_HEIGHT_PX).times(VISIBLE_ROWS as f32);
            let mut columns = app
                .world_mut()
                .query_filtered::<(&Node, &Children), With<ChoiceRows>>();
            let (column, rows) = columns.single(app.world()).expect("one spell column");
            assert_eq!(column.min_height, window.val(), "{listed}");
            assert_eq!(rows.len(), drawn, "{listed}");
            let height = app.world().get::<Node>(rows[0]).unwrap().height;
            assert_eq!(height, list_view::row_node().height, "{listed}");
        }
    }

    #[test]
    fn slot_and_spell_rows_take_the_proportional_list_face() {
        let mut view = data(Cursor::default());
        view.slots[0] = Some("Maelstrom".to_owned());
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build(root, &view, &Icons::new(None, None)));
        });
        app.update();
        let mut rows = app.world_mut().query::<(
            &Text,
            &LetterSpacing,
            Has<crate::hud::typography::ProportionalFace>,
        )>();
        for name in ["Maelstrom", "Venom Shell", "(Remove All)"] {
            let (_, spacing, proportional) = rows
                .iter(app.world())
                .find(|(text, ..)| text.0 == name)
                .expect(name);
            assert_eq!(
                *spacing,
                LetterSpacing::Px(text_size::LIST_ROW_TRACKING_PX),
                "{name}"
            );
            assert!(proportional, "{name}");
        }
    }

    /// Row widths measured in the reference at 1280x720.
    #[test]
    fn spell_rows_lay_out_near_the_reference_width() {
        for (name, reference) in [
            ("Venom Shell", 94.0),
            ("Metallic Body", 104.0),
            ("Smite of Rage", 109.0),
        ] {
            let width = kuluu_render_ui::ui_font::list_text_width_px(name, text_size::LIST.pt())
                + text_size::LIST_ROW_TRACKING_PX * name.chars().count() as f32;
            assert!(
                (0.9..=1.1).contains(&(width / reference)),
                "{name}: {width}"
            );
        }
    }

    #[test]
    fn a_spell_above_the_job_level_is_drawn_muted() {
        let mut view = data(Cursor::default());
        view.choices[2].above_level = true;
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build(root, &view, &Icons::new(None, None)));
        });
        app.update();
        let mut texts = app.world_mut().query::<(&Text, &TextColor)>();
        let spell = texts
            .iter(app.world())
            .find(|(text, _)| text.0 == "Venom Shell")
            .map(|(_, color)| color.0);
        assert_eq!(spell, Some(theme::MUTED));
    }

    #[test]
    fn the_remove_all_question_takes_the_pointer_with_it() {
        let asked = marks(Cursor {
            prompt: Some(false),
            ..default()
        });
        assert_eq!(asked.len(), 5, "rows only: the question has its own window");
        assert_eq!(asked.iter().filter(|m| m.1).count(), 0);
    }

    #[test]
    fn the_remove_all_question_stands_in_the_shared_question_window() {
        let mut stack = kuluu_render_ui::input_mode::MenuStack::default();
        stack.push(MenuKind::BlueSpells);
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .insert_resource(BlueSpellView(Some(data(Cursor {
                prompt: Some(false),
                ..default()
            }))))
            .init_resource::<YesNoPrompt>()
            .add_systems(Update, publish_prompt);
        app.update();
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some((REMOVE_ALL_QUESTION.to_owned(), 1))
        );
        app.world_mut().resource_mut::<BlueSpellView>().0 = None;
        app.update();
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);
    }

    #[test]
    fn the_detail_pane_stays_with_no_spell_highlighted() {
        let view = data(Cursor::default());
        assert!(view.detail.is_none());
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build(root, &view, &Icons::new(None, None)));
        });
        app.update();
        let mut panes = app
            .world_mut()
            .query_filtered::<(&Node, Option<&Children>), With<DetailPane>>();
        let (pane, children) = panes.single(app.world()).expect("one detail pane");
        assert_eq!(pane.min_height, DETAIL_MIN_HEIGHT.val());
        assert!(children.is_none_or(|children| children.is_empty()));
    }

    #[test]
    fn the_detail_pane_is_white_proportional_and_indents_under_the_name() {
        let mut view = data(Cursor::default());
        view.detail = Some(Detail {
            name: "Screwdriver".to_owned(),
            family: Some("Aquans - Physical".to_owned()),
            level: Some(26),
            mp: Some(21),
            points: Some(3),
            description: "Deals critical damage.\nVIT+1 CHR+1 HP+10".to_owned(),
        });
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build(root, &view, &Icons::new(None, None)));
        });
        app.update();
        let mut query = app.world_mut().query::<(
            &Text,
            &TextColor,
            &ChildOf,
            Has<crate::hud::typography::ProportionalFace>,
        )>();
        let texts: Vec<(String, Color, Entity, bool)> = query
            .iter(app.world())
            .map(|(text, color, of, face)| (text.0.clone(), color.0, of.parent(), face))
            .collect();
        let indented = [
            "Deals critical damage.",
            "VIT+1 CHR+1 HP+10",
            "Lv.26  MP cost 21  Blue Magic Points 3",
        ];
        for line in ["Screwdriver", "(Aquans - Physical)"]
            .into_iter()
            .chain(indented)
        {
            let (_, color, parent, proportional) = texts
                .iter()
                .find(|(text, ..)| text == line)
                .unwrap_or_else(|| panic!("{line}"));
            assert_eq!(*color, theme::LIST_TEXT, "{line}");
            assert!(*proportional, "{line}");
            let left = app.world().get::<Node>(*parent).unwrap().padding.left;
            let expected = if indented.contains(&line) {
                DETAIL_INDENT.val()
            } else {
                UiRect::default().left
            };
            assert_eq!(left, expected, "{line}");
        }
        assert!(DETAIL_INDENT.pt() >= text_size::LIST.pt() / 2.0);
    }

    #[test]
    fn a_capped_job_line_takes_the_status_windows_colour() {
        let mut status = status_sidebar_model(&Default::default(), &Default::default());
        status.job = "Lv99 Blue Mage".to_owned();
        status.sub_job = "Lv37 Black Mage".to_owned();
        status.job_emphasis = JobLineEmphasis::Highlight;
        let mut view = data(Cursor::default());
        view.status = Some(status);
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build(root, &view, &Icons::new(None, None)));
        });
        app.update();
        let mut texts = app.world_mut().query::<(&Text, &TextColor)>();
        let mut colour_of = |line: &str| {
            texts
                .iter(app.world())
                .find(|(text, _)| text.0 == line)
                .map(|(_, color)| color.0)
        };
        assert_eq!(
            colour_of("Lv99 Blue Mage"),
            Some(JobLineEmphasis::Highlight.colour())
        );
        assert_eq!(colour_of("Lv37 Black Mage"), Some(theme::TEXT));
    }

    /// The reference draws this box as the Status window draws its own: slanted
    /// text, attribute values mid-column and no rule beside the points title.
    #[test]
    fn the_status_box_takes_the_status_window_rows_and_the_points_title_no_rule() {
        let mut status = status_sidebar_model(&Default::default(), &Default::default());
        status.name = "Surveyfour".to_owned();
        status.job = "Lv99 Blue Mage".to_owned();
        status.lines = vec![("HP", "9999/9999".to_owned()), ("STR", "79".to_owned())];
        let mut view = data(Cursor::default());
        view.status = Some(status);
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build(root, &view, &Icons::new(None, None)));
        });
        app.update();
        let mut texts =
            app.world_mut()
                .query::<(&Text, &ChildOf, Has<crate::hud::typography::MenuLabelFace>)>();
        for line in [
            "Surveyfour",
            "Lv99 Blue Mage",
            "HP",
            "9999/9999",
            "STR",
            "79",
            "0\u{2009}/\u{2009}55",
        ] {
            assert!(
                texts
                    .iter(app.world())
                    .any(|(text, _, slanted)| text.0 == line && slanted),
                "{line}"
            );
        }
        for (label, width) in [("HP", Val::Auto), ("STR", crate::hud::style::pt(68.0))] {
            let row = texts
                .iter(app.world())
                .find(|(text, ..)| text.0 == label)
                .map(|(_, of, _)| of.parent())
                .expect(label);
            assert_eq!(
                app.world().get::<Node>(row).unwrap().width,
                width,
                "{label}"
            );
        }
        let mut titles = app
            .world_mut()
            .query_filtered::<(&Text, &ChildOf), With<crate::hud::style::PanelTitle>>();
        let holder = titles
            .iter(app.world())
            .find(|(text, _)| text.0 == "Total Points/Max")
            .map(|(_, of)| of.parent())
            .expect("points title");
        let row = app.world().get::<ChildOf>(holder).unwrap().parent();
        let sides: Vec<Display> = app
            .world()
            .get::<Children>(row)
            .unwrap()
            .iter()
            .filter(|child| {
                app.world()
                    .get::<crate::hud::chrome::TitleRule>(*child)
                    .is_some()
            })
            .map(|child| app.world().get::<Node>(child).unwrap().display)
            .collect();
        assert!(sides.iter().all(|display| *display == Display::None));
    }

    /// The reference letters the points title and value as large as the Status window's
    /// name, and spaces the slash.
    #[test]
    fn the_points_box_takes_the_status_name_style() {
        use crate::hud::status_sidebar::status_name_style;
        let view = data(Cursor::default());
        let mut app = App::new();
        app.add_systems(Update, move |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| build(root, &view, &Icons::new(None, None)));
        });
        let named = app.world_mut().spawn(status_name_style()).id();
        app.update();
        let size = app.world().get::<TextFont>(named).unwrap().font_size;
        let mut texts =
            app.world_mut()
                .query::<(&Text, &TextFont, Has<crate::hud::typography::MenuLabelFace>)>();
        for line in ["Total Points/Max", "0\u{2009}/\u{2009}55"] {
            let (_, font, slanted) = texts
                .iter(app.world())
                .find(|(text, ..)| text.0 == line)
                .expect(line);
            assert_eq!(font.font_size, size, "{line}");
            assert!(slanted, "{line}");
        }
    }

    #[test]
    fn the_type_window_is_the_shared_pill_list_in_family_order() {
        let mut app = App::new();
        app.add_systems(Update, |mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(|root| family_window(root, 2));
        });
        app.update();
        let mut lists = app.world_mut().query::<&MenuList>();
        let list = lists.single(app.world()).expect("one family list");
        assert!(list.rows.iter().all(|row| row.pill));
        let labels: Vec<&str> = list.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, FAMILIES);
        assert_eq!((list.cursor, list.focused), (Some(2), true));
        let mut slots = app.world_mut().query::<&MenuListSlot>();
        assert_eq!(slots.iter(app.world()).count(), FAMILIES.len());
    }
}
