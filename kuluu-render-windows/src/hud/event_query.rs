//! Baseline presentation of NPC event frames, from the pinned reference at
//! 1280x720.
//!
//! A message frame draws no window: its text is a chat-log line, and a line
//! that holds for input ends with a prompt marker. A selection frame draws a
//! window at the lower left, just above the chat log, with a title line and
//! three row slots.
//!
//! [`BaselineEventDialogPlugin`] owns those two frame kinds and the event
//! number input bar ([`crate::hud::event_input_bar`]). It narrows
//! [`CentredDialogScope`] so the centred panel keeps only the frame kinds the
//! reference was not observed to present. Input stays with the dialog input
//! owner; this module reads the snapshot frame and the `InputMode::Dialog`
//! cursor and writes presentation only.

use crate::hud::style::pt;
use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::LineHeight;
use bevy::ui_widgets::Button;
use ffxi_dat::menu_text::MenuTextTable;
use kuluu_snapshot::DialogState;

use crate::hud::chat_panel::{ChatPromptLine, HeldChatLine};
use crate::hud::dialog::{
    chat_and_query_frame, mog_house_menu_frame, CentredDialogScope, DialogChoiceButton,
    MogHouseMenuOwned,
};
use crate::hud::event_item_card;
use crate::hud::event_item_help;
use crate::hud::icon_cell::add_icon_cells;
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::list_view::{self, ScrollStep, POINTER_FRAMES, POINTER_FRAME_SECS, POINTER_SIDE};
use crate::hud::state_mark::StateMarkCell;
use crate::hud::style::{self, theme, Length};
use crate::hud::typography::list_row_face;
use crate::hud::HudCursorArt;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHidden;
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::ui_element_atlas::{
    spawn_element_quads, UiAdditiveMaterial, UiElementAtlas, UiElementDatRoot,
};
use kuluu_render_ui::ui_font::StateMark;

/// Row slots the selection window draws. A longer selection scrolls.
pub const QUERY_VISIBLE_ROWS: usize = 3;
/// Row slots the window spawns. The Mog House exit lists draw one more row than other selections.
const QUERY_SLOTS: usize = 4;
/// Rows the exit door's lists show, and the window height that fits them without a scrollbar.
const EXIT_VISIBLE_ROWS: usize = 4;
const EXIT_WINDOW_HEIGHT_PX: f32 = 108.0;

/// Row slots the reference query window draws at once: three for a selection, four for the Mog
/// House exit door's destination list (docs/event-query-window-length-observations-20261218.json,
/// docs/mog-house-exit-destinations-observations-20261215.json).
pub fn visible_rows(dialog: &DialogState) -> usize {
    if dialog.is_exit_destinations() {
        EXIT_VISIBLE_ROWS
    } else {
        QUERY_VISIBLE_ROWS
    }
}

// The selection window in reference pixels on a 720-line frame, scaled with the viewport. The reference body
// starts at the left margin, and its bottom rule is five rows above the chat
// log's top rule. A two-row selection keeps this height. The reference widens the window for long
// content only for its French and German client languages (retail FFXiMain 30261102_0,
// f_1014f8d0), so no row changes this width. Kuluu takes it as the least width and widens for a
// title, so a title its face measures wider is not clipped.
pub(crate) const WINDOW_SIZE: Vec2 = Vec2::new(366.0, 87.0);
/// Rows between the window's box and the chat log's box.
pub(crate) const CHAT_GAP_PX: f32 = 2.0;
/// The window frame's edge; absolute children are placed inside it.
pub(crate) const BORDER_PX: f32 = 1.0;

/// Line box of the title and the rows, the chat log's size and pitch.
const TEXT_PX: f32 = style::text_size::BODY.pt();
pub(crate) const LINE_PX: f32 = 16.0;
/// Top-left of the title's line box from the window's outer corner.
const TITLE_AT: Vec2 = Vec2::new(6.0, 7.0);
/// Left edge of the row labels from the window's outer corner.
const ROW_LEFT_PX: f32 = 28.0;
/// Top of the first row's line box from the window's outer corner.
const FIRST_ROW_TOP_PX: f32 = 27.0;
/// The reference rows sit 20, 41 and 61 px below the title: a 20.5 px pitch on
/// whole pixels.
const ROW_PITCH_PX: f32 = 20.5;
/// The row's pointer target stops short of the scrollbar column. A longer label
/// draws in full, past the window's right border, as the reference neither
/// clips nor narrows a row (retail FFXiMain 30261102_0, f_1014f7f0).
const ROW_WIDTH_PX: f32 = 326.0;
/// The hand's node from the focused row's top-left. The hand's quads hang
/// left of the node, over the window edge.
const POINTER_AT: Vec2 = Vec2::new(0.0, 1.0);

/// Systems that present event frames. Hosts order this set after the system
/// that reconciles `InputMode::Dialog` with the snapshot frame, so the cursor
/// drawn is the one the frame opened on.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EventDialogPresentationSet;

/// Presents message frames in the chat log and selection frames in the
/// lower-left window. Add it for the baseline profile only; without it the
/// centred panel presents every frame.
pub struct BaselineEventDialogPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl BaselineEventDialogPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for BaselineEventDialogPlugin {
    fn build(&self, app: &mut App) {
        list_view::add_scroll_grip(app);
        crate::hud::tinted_text::add_tinted_text(app);
        add_icon_cells(app);
        crate::hud::detail_line_fit::add_detail_line_fit(app);
        crate::hud::dialog::add_dialog_choice_pointer(app);
        app.insert_resource(CentredDialogScope::UnobservedKinds)
            .add_plugins(
                crate::hud::event_subtitle::BaselineEventSubtitlePlugin::new(self.spawn_schedule),
            )
            .add_plugins(
                crate::hud::event_input_bar::BaselineEventInputBarPlugin::new(self.spawn_schedule),
            )
            .add_plugins(crate::hud::event_timer::EventTimerPlugin)
            .add_plugins(crate::hud::event_text_roll::EventTextRollPlugin::new(
                self.spawn_schedule,
            ))
            .add_plugins(crate::hud::chocobet::ChocobetPlugin::new(
                self.spawn_schedule,
            ))
            .init_resource::<ChatPromptLine>()
            .init_resource::<EventQueryViewport>()
            .add_systems(Update, drag_query_bar.before(EventDialogPresentationSet))
            .init_resource::<crate::hud::event_item_help::EventItemHelpPage>()
            .init_resource::<crate::hud::yes_no_prompt::YesNoPrompt>()
            .add_systems(
                self.spawn_schedule,
                (
                    spawn_event_query_window,
                    crate::hud::fish_ranking::spawn_fish_ranking_window,
                ),
            )
            .add_systems(
                Update,
                (
                    publish_prompt_line.before(crate::hud::chat_panel::update_chat_panel),
                    load_event_query_pointer,
                    publish_exit_confirm,
                    update_event_query_window,
                    crate::hud::fish_ranking::update_fish_ranking_window,
                    crate::hud::event_item_help::update_event_item_help,
                    event_item_card::update_event_item_card
                        .before(crate::hud::item_screen::yield_compass_and_clock),
                    animate_event_query_pointer,
                )
                    .chain()
                    .in_set(EventDialogPresentationSet),
            );
    }
}

/// The selection window's root.
#[derive(Component)]
pub struct EventQueryWindow;

#[derive(Component)]
pub struct EventQueryTitle;

/// Coloured runs the title draws at once. A later run stays in the body colour.
const TITLE_RUNS: usize = 3;
/// The title's segments: the text before the first coloured run, then each run and the text after
/// it.
const TITLE_SEGMENTS: usize = TITLE_RUNS * 2 + 1;

/// Segment `.0` of the title, from 1. An odd segment is a coloured run. A prompt without a
/// coloured run draws its whole text in [`EventQueryTitle`], which holds segment 0.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub struct EventQueryTitleSpan(pub usize);

/// One row slot. Its [`DialogChoiceButton`] names the choice it shows now.
#[derive(Component)]
pub struct EventQueryRow {
    pub slot: usize,
}

#[derive(Component)]
pub struct EventQueryRowText {
    pub slot: usize,
}

/// The run of a row label after its text: the item name, then the rest, and
/// the text past an ON or OFF mark. A row without an item draws its whole
/// label in [`EventQueryRowText`].
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum EventQueryRowSpan {
    ItemName(usize),
    Rest(usize),
    AfterMark(usize),
}

/// The box of a row label's ON or OFF mark, between the rest and the text past
/// the mark.
#[derive(Component)]
pub struct EventQueryRowMark {
    pub slot: usize,
}

/// The hand at the focused row.
#[derive(Component)]
pub struct EventQueryPointer;

/// The art provider whose hand the pointer node currently holds.
#[derive(Component)]
struct EventQueryPointerProvider(HudCursorArt);

#[derive(Component)]
struct EventQueryPointerFrame(usize);

#[derive(Component)]
pub struct EventQueryScrollTrack;

#[derive(Component)]
pub struct EventQueryScrollThumb;

/// First choice the window draws. A cursor move of exactly one window is a
/// Left or Right page and moves the window with it; any other move scrolls only
/// as far as the cursor needs. A new selection starts from its first row.
#[derive(Resource, Debug, Default)]
pub struct EventQueryViewport {
    pub start: usize,
    cursor: usize,
    frame: Option<(u32, Option<String>, Vec<String>)>,
}

impl EventQueryViewport {
    fn follow(&mut self, dialog: &DialogState, cursor: usize) {
        let visible = visible_rows(dialog);
        let same = self.frame.as_ref().is_some_and(|(event, prompt, choices)| {
            *event == dialog.event_id && *prompt == dialog.prompt && *choices == dialog.choices
        });
        if !same {
            self.frame = Some((
                dialog.event_id,
                dialog.prompt.clone(),
                dialog.choices.clone(),
            ));
            self.start = 0;
            self.cursor = cursor.min(dialog.choices.len().saturating_sub(1));
        }
        let total = dialog.choices.len();
        let cursor = cursor.min(total.saturating_sub(1));
        if cursor.abs_diff(self.cursor) == visible {
            self.start = if cursor > self.cursor {
                self.start + visible
            } else {
                self.start.saturating_sub(visible)
            };
        }
        self.cursor = cursor;
        if cursor < self.start {
            self.start = cursor;
        } else if cursor >= self.start + visible {
            self.start = cursor + 1 - visible;
        }
        self.start = self.start.min(total.saturating_sub(visible));
    }

    fn clear(&mut self) {
        self.start = 0;
        self.frame = None;
    }
}

/// Choices that a page step of the bar moves the cursor by.
const BAR_PAGE_CHOICES: usize = 3;

/// The cursor after a step of the bar. It stops at the first and last choice
/// (docs/charts/input-window-pointer.md#event-windows).
fn bar_stepped(step: ScrollStep, cursor: usize, total: usize) -> usize {
    match step {
        ScrollStep::Rows(rows) => cursor.saturating_add_signed(rows),
        ScrollStep::Page { forward: true } => cursor + BAR_PAGE_CHOICES,
        ScrollStep::Page { forward: false } => cursor.saturating_sub(BAR_PAGE_CHOICES),
    }
    .min(total.saturating_sub(1))
}

/// The bar of the choice list: a press on it steps the cursor, and the grip scrolls the rows.
/// The wheel comes in as keys.
fn drag_query_bar(
    state: Res<SceneState>,
    mut mode: ResMut<InputMode>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    mut viewport: ResMut<EventQueryViewport>,
    thumbs: Query<Entity, With<EventQueryScrollThumb>>,
    hud_hidden: Option<Res<HudHidden>>,
    house_menu: Option<Res<MogHouseMenuOwned>>,
) {
    let selection = presented(&state, hud_hidden.as_deref(), house_menu.as_deref())
        .filter(|dialog| !dialog.choices.is_empty());
    let (Some(dialog), Ok(thumb)) = (selection, thumbs.single()) else {
        return;
    };
    let InputMode::Dialog(dialog_cursor) = mode.bypass_change_detection() else {
        return;
    };
    if dialog_cursor.list.in_filter {
        return;
    }
    let total = dialog.choices.len();
    let cursor = (dialog_cursor.cursor as usize).min(total - 1);
    let next = if let Some(step) = drag.bar_step(thumb) {
        let next = bar_stepped(step, cursor, total);
        if next != cursor {
            drag.report_move();
        }
        next
    } else if let Some((start, next)) =
        drag.grip_page(thumb, viewport.start, cursor, total, visible_rows(dialog))
    {
        viewport.start = start;
        viewport.cursor = next;
        next
    } else {
        return;
    };
    if next != cursor {
        dialog_cursor.cursor = next as u32;
        mode.set_changed();
    }
}

/// The frame this plugin presents now, if any. A hidden HUD hides the chat
/// log, so the centred panel owns every frame until the HUD returns.
pub(crate) fn presented<'a>(
    state: &'a SceneState,
    hud_hidden: Option<&HudHidden>,
    house_menu: Option<&MogHouseMenuOwned>,
) -> Option<&'a DialogState> {
    let snap = &state.snapshot;
    snap.dialog.as_ref().filter(|dialog| {
        snap.delivery_box.is_none()
            && !hud_hidden.is_some_and(HudHidden::any)
            && chat_and_query_frame(dialog)
            && !dialog.is_exit_confirm()
            && !mog_house_menu_frame(dialog, house_menu, false)
    })
}

/// The question the exit confirm writes to the shared Yes | No window.
fn exit_confirm_question(dialog: &DialogState) -> String {
    format!(
        "{}: {}",
        dialog.npc_name.as_deref().unwrap_or_default(),
        dialog.prompt.as_deref().unwrap_or_default()
    )
}

/// The question the Layout Remove All confirm asks
/// (docs/mog-layout-reference-observations-20261216.json).
pub const LAYOUT_REMOVE_ALL_QUESTION: &str = "Clear away all furniture?";

/// The question a mannequin's Unequip All confirm asks
/// (docs/mog-house-mannequin-dress-paired-implement-1462-w84-20261223.json).
pub const UNEQUIP_ALL_QUESTION: &str = "Remove all equipment from the mannequin?";

/// Menu label table entries of the Gardening questions: Sow, Dry, Feed,
/// Harvest and Empty Pot.
const GARDENING_SOW_QUESTION: u16 = 48;
const GARDENING_DRY_QUESTION: u16 = 49;
const GARDENING_FEED_QUESTION: u16 = 50;
const GARDENING_HARVEST_QUESTION: u16 = 51;
const GARDENING_EMPTY_QUESTION: u16 = 52;

/// Menu label table entry of the second Remove All question, "Dispose of what
/// is currently growing?".
const LAYOUT_DISPOSE_GROWING_QUESTION: u16 = 53;

/// The question of the Remodel confirm
/// (docs/world-npc-mog-house-paired-observations-20261128.json).
pub const REMODEL_QUESTION: &str = "Make changes?";

/// The question a Mog House Yes | No frame writes to the shared window.
fn yes_no_question(dialog: &DialogState, menu: Option<&MenuTextTable>) -> Option<String> {
    use kuluu_snapshot::MogHouseMenuLevel;
    if dialog.is_exit_confirm() {
        return Some(exit_confirm_question(dialog));
    }
    let entry = match dialog.mog_house_menu_level()? {
        MogHouseMenuLevel::LayoutRemoveAll => return Some(LAYOUT_REMOVE_ALL_QUESTION.to_string()),
        MogHouseMenuLevel::MannequinUnequipAll => return Some(UNEQUIP_ALL_QUESTION.to_string()),
        MogHouseMenuLevel::RemodelConfirm => return Some(REMODEL_QUESTION.to_string()),
        MogHouseMenuLevel::GardeningSowConfirm => GARDENING_SOW_QUESTION,
        MogHouseMenuLevel::GardeningDryConfirm => GARDENING_DRY_QUESTION,
        MogHouseMenuLevel::GardeningFeedConfirm => GARDENING_FEED_QUESTION,
        MogHouseMenuLevel::GardeningHarvestConfirm => GARDENING_HARVEST_QUESTION,
        MogHouseMenuLevel::GardeningEmptyConfirm => GARDENING_EMPTY_QUESTION,
        MogHouseMenuLevel::LayoutDisposeGrowing => LAYOUT_DISPOSE_GROWING_QUESTION,
        _ => return None,
    };
    menu?.get(entry).map(str::to_string)
}

/// Draws the Mog House exit confirm and the Layout Remove All confirm in the
/// shared Yes | No window, with the cursor of the dialog input. The window
/// holds no other question while such a frame is open and clears again when
/// it closes.
fn publish_exit_confirm(
    state: Res<SceneState>,
    mode: Res<InputMode>,
    status_text: Option<Res<crate::hud::status_text::StatusText>>,
    mut prompt: ResMut<crate::hud::yes_no_prompt::YesNoPrompt>,
    mut published: Local<String>,
) {
    let menu = status_text.as_ref().map(|text| &text.menu);
    let want = state.snapshot.dialog.as_ref().and_then(|dialog| {
        let question = yes_no_question(dialog, menu)?;
        let cursor = match mode.dialog_cursor() {
            Some(cursor) => cursor.cursor as usize,
            None => dialog.default_choice.unwrap_or(1) as usize,
        };
        Some((question, cursor.min(1)))
    });
    match want {
        Some(want) => {
            published.clone_from(&want.0);
            if prompt.0.as_ref() != Some(&want) {
                prompt.0 = Some(want);
            }
        }
        None => {
            let own = prompt
                .0
                .as_ref()
                .is_some_and(|(text, _)| *text == *published);
            if own {
                prompt.0 = None;
            }
            published.clear();
        }
    }
}

/// Top of row `slot`'s line box from the window's outer corner.
fn row_top(slot: usize) -> f32 {
    FIRST_ROW_TOP_PX + slot as f32 * ROW_PITCH_PX
}

/// The column of the title and the rows. Its width is the window's content,
/// and its rows draw over the scrollbar when a label runs past it.
fn body_node() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        flex_grow: 1.0,
        flex_shrink: 0.0,
        ..default()
    }
}

fn rows_node() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::FlexStart,
        row_gap: pt(ROW_PITCH_PX - LINE_PX),
        margin: UiRect::left(pt(ROW_LEFT_PX - BORDER_PX)),
        ..default()
    }
}

fn at(offset: Vec2) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: pt(offset.x),
        top: pt(offset.y),
        ..default()
    }
}

/// The title stands in the window's flow, so its measured width sizes the window and leaves the
/// scrollbar its own column. An empty title keeps its line.
fn title_node() -> Node {
    let inset = TITLE_AT - BORDER_PX;
    Node {
        margin: UiRect {
            left: pt(inset.x),
            right: pt(inset.x),
            top: pt(inset.y),
            bottom: pt(FIRST_ROW_TOP_PX - TITLE_AT.y - LINE_PX),
        },
        align_self: AlignSelf::FlexStart,
        height: pt(LINE_PX),
        flex_shrink: 0.0,
        ..default()
    }
}

/// A title or row line, in the proportional list face of the reference's query
/// window. Its spans carry the same face and tracking.
fn line_text(text_px: f32) -> impl Bundle {
    (
        Text::new(String::new()),
        style::text_font(text_px),
        list_row_face(),
        LineHeight::Px(LINE_PX),
        TextColor(theme::TEXT),
        TextLayout::no_wrap(),
    )
}

/// The title line and the row slots.
fn spawn_query_body(body: &mut ChildSpawnerCommands) {
    body.spawn((EventQueryTitle, line_text(TEXT_PX), title_node()))
        .with_children(|title| {
            for segment in 1..TITLE_SEGMENTS {
                title.spawn((
                    EventQueryTitleSpan(segment),
                    TextSpan::default(),
                    style::text_font(TEXT_PX),
                    list_row_face(),
                    TextColor(theme::TEXT),
                ));
            }
        });
    body.spawn(rows_node()).with_children(|rows| {
        for slot in 0..QUERY_SLOTS {
            rows.spawn((
                EventQueryRow { slot },
                DialogChoiceButton {
                    choice: slot as u32,
                },
                Button,
                Hovered::default(),
                Node {
                    width: pt(ROW_WIDTH_PX),
                    height: pt(LINE_PX),
                    flex_shrink: 0.0,
                    ..default()
                },
            ))
            .with_children(|row| {
                row.spawn((EventQueryRowText { slot }, line_text(TEXT_PX)))
                    .with_children(|label| {
                        label.spawn((
                            EventQueryRowSpan::ItemName(slot),
                            TextSpan::default(),
                            style::text_font(TEXT_PX),
                            list_row_face(),
                            TextColor(crate::hud::event_item_help::item_name_color()),
                        ));
                        label.spawn((
                            EventQueryRowSpan::Rest(slot),
                            TextSpan::default(),
                            style::text_font(TEXT_PX),
                            list_row_face(),
                            TextColor(theme::TEXT),
                        ));
                        label.spawn((
                            EventQueryRowMark { slot },
                            StateMarkCell::default(),
                            style::text_font(TEXT_PX),
                            list_row_face(),
                        ));
                        label.spawn((
                            EventQueryRowSpan::AfterMark(slot),
                            TextSpan::default(),
                            style::text_font(TEXT_PX),
                            list_row_face(),
                            TextColor(theme::TEXT),
                        ));
                    });
            });
        }
    });
}

pub fn spawn_event_query_window(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = crate::hud::item_ui::transparent_placeholder(&mut images);
    let (mut node, fill, chrome) = crate::hud::chrome::menu_frame();
    node.width = Val::Auto;
    node.min_width = pt(WINDOW_SIZE.x);
    node.height = pt(WINDOW_SIZE.y);
    node.margin = UiRect::bottom(pt(CHAT_GAP_PX));
    node.padding = UiRect::ZERO;
    node.flex_direction = FlexDirection::Row;
    node.justify_content = JustifyContent::FlexEnd;
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            EventQueryWindow,
            // The window stands on the chat log and follows its top edge.
            HudPlace::at(HudRegion::AboveChat),
            node,
            fill,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            window
                .spawn((body_node(), ZIndex(1)))
                .with_children(spawn_query_body);
            window.spawn((
                EventQueryPointer,
                at(Vec2::ZERO),
                Visibility::Hidden,
                ZIndex(2),
            ));
            list_view::spawn_scrollbar(window, EventQueryScrollTrack, EventQueryScrollThumb);
            crate::hud::event_item_help::spawn_item_help(window, placeholder);
        });
}

/// Names the event message segment the chat log marks. The reference marks a
/// timed segment as well as one that waits for a confirm, and after an append
/// marks the appended segment alone, which is the line the log holds
/// (docs/event-timed-prompt-marker-reference-implement-084c-w750-20261226.json).
/// A selection and a closed dialog name none. Narration hides the HUD, so no
/// line of it is named.
fn publish_prompt_line(
    state: Res<SceneState>,
    hud_hidden: Option<Res<HudHidden>>,
    house_menu: Option<Res<MogHouseMenuOwned>>,
    mut line: ResMut<ChatPromptLine>,
) {
    let held = presented(&state, hud_hidden.as_deref(), house_menu.as_deref())
        .filter(|dialog| dialog.choices.is_empty())
        .and_then(|dialog| {
            Some(HeldChatLine {
                sender: dialog.npc_name.clone().unwrap_or_default(),
                text: dialog.prompt.clone()?,
                timed: dialog.auto_advance.is_some(),
            })
        });
    if line.0 != held {
        line.0 = held;
    }
}

/// Draws the selected hand under the pointer node and replaces it when the
/// selection changes. The owned hand needs no installed art. The comparison
/// hand fills in once the UI DAT is readable; until then the window still
/// shows its rows.
fn load_event_query_pointer(
    mut commands: Commands,
    selection: Option<Res<HudCursorArt>>,
    atlas: Option<ResMut<UiElementAtlas>>,
    dat_root: Option<Res<UiElementDatRoot>>,
    images: Option<ResMut<Assets<Image>>>,
    mut additive: Option<ResMut<Assets<UiAdditiveMaterial>>>,
    pointers: Query<(Entity, Option<&EventQueryPointerProvider>), With<EventQueryPointer>>,
) {
    let selection = selection.as_deref().copied().unwrap_or_default();
    let stale: Vec<Entity> = pointers
        .iter()
        .filter(|(_, provider)| provider.map(|p| p.0) != Some(selection))
        .map(|(entity, _)| entity)
        .collect();
    if stale.is_empty() {
        return;
    }
    if selection == HudCursorArt::Owned {
        for entity in stale {
            commands
                .entity(entity)
                .despawn_related::<Children>()
                .insert(EventQueryPointerProvider(selection))
                .with_children(|pointer| {
                    pointer
                        .spawn(Node {
                            position_type: PositionType::Absolute,
                            left: Length::points(
                                -2.0 - crate::hud::menu_cell_art::OWNED_POINTER_SIZE.x,
                            )
                            .val(),
                            top: Val::ZERO,
                            width: Length::points(crate::hud::menu_cell_art::OWNED_POINTER_SIZE.x)
                                .val(),
                            height: Length::points(crate::hud::menu_cell_art::OWNED_POINTER_SIZE.y)
                                .val(),
                            ..default()
                        })
                        .with_children(crate::hud::menu_cell_art::spawn_owned_pointer_graphic);
                });
        }
        return;
    }
    let ready = match (&atlas, &dat_root, &images) {
        (Some(_), Some(root), Some(_)) => root.0.is_some(),
        _ => false,
    };
    let (Some(mut atlas), Some(dat_root), Some(mut images), true) =
        (atlas, dat_root, images, ready)
    else {
        // The previous provider's hand goes now; the new one fills in when readable.
        for entity in stale {
            commands
                .entity(entity)
                .despawn_related::<Children>()
                .remove::<EventQueryPointerProvider>();
        }
        return;
    };
    let frames: Option<Vec<_>> = (0..POINTER_FRAMES)
        .map(|i| atlas.ensure_element(POINTER_SIDE, i, &dat_root, &mut images))
        .collect();
    let Some(frames) = frames else {
        return;
    };
    for entity in stale {
        commands
            .entity(entity)
            .despawn_related::<Children>()
            .insert(EventQueryPointerProvider(selection))
            .with_children(|pointer| {
                for (i, quads) in frames.iter().cloned().enumerate() {
                    pointer
                        .spawn((
                            EventQueryPointerFrame(i),
                            at(Vec2::ZERO),
                            Visibility::Hidden,
                        ))
                        .with_children(|frame| {
                            spawn_element_quads(frame, quads, additive.as_deref_mut())
                        });
                }
            });
    }
}

/// The text colour `{SetColor:n}` selects in a selection row. Code 5 is
/// measured in the reference's Ancestry Moogle menu and in Keturah's keyword
/// runs, which draw about RGB 255,79,255. Codes 2 and 3 are the colours of item
/// and key item names (docs/charts/chat-text-control-codes-dropped.md). Other
/// codes are unmeasured, so their runs keep the default colour. A client-local unavailable row draws
/// in the muted text colour, as the reference draws it dim lavender.
fn dialog_text_color(code: u8) -> Option<Color> {
    match code {
        2 => Some(crate::hud::chat_panel::span_color(
            kuluu_snapshot::ChatSpanKind::Item,
            theme::TEXT,
        )),
        5 => Some(theme::TEXT_HIGHLIGHT),
        kuluu_snapshot::CHOICE_RUN_UNAVAILABLE => Some(theme::MUTED),
        3 | kuluu_snapshot::CHOICE_RUN_KEY_ITEM => Some(crate::hud::chat_panel::span_color(
            kuluu_snapshot::ChatSpanKind::KeyItem,
            theme::TEXT,
        )),
        kuluu_snapshot::CHOICE_RUN_OBJECTIVE => Some(crate::hud::chat_panel::span_color(
            kuluu_snapshot::ChatSpanKind::Objective,
            theme::TEXT,
        )),
        _ => None,
    }
}

/// The first run of choice `choice` that has a palette colour, as a byte
/// range of the drawable text of `raw` and its colour. The run offsets index
/// `raw`, and folding a full-width character changes its length, so each
/// offset is mapped. A run past `raw` or off a character boundary is dropped.
fn coloured_run(
    dialog: &DialogState,
    choice: usize,
    raw: &str,
) -> Option<(std::ops::Range<usize>, Color)> {
    dialog
        .choice_colors
        .get(choice)?
        .iter()
        .find_map(|run| drawable_run(raw, run))
}

/// `run`, which indexes `raw`, as a byte range of the drawable text of `raw`, with its colour.
fn drawable_run(
    raw: &str,
    run: &kuluu_snapshot::ChoiceColorRun,
) -> Option<(std::ops::Range<usize>, Color)> {
    let color = dialog_text_color(run.code)?;
    let start = drawable_offset(raw, run.start as usize)?;
    let end = drawable_offset(raw, run.end as usize)?;
    (start < end).then_some((start..end, color))
}

/// The drawable prompt `title` cut at its coloured runs, each segment with its colour. The item
/// the prompt tags draws in the item colour; `colors` are the runs of the raw prompt `raw`, for
/// its key-item names and the colours its event string sets. A run over an earlier one is dropped.
fn title_segments(
    title: &str,
    raw: &str,
    item_run: Option<std::ops::Range<usize>>,
    colors: &[kuluu_snapshot::ChoiceColorRun],
) -> [(String, Color); TITLE_SEGMENTS] {
    let mut runs: Vec<(std::ops::Range<usize>, Color)> = item_run
        .map(|run| (run, event_item_help::item_name_color()))
        .into_iter()
        .collect();
    for (range, color) in colors.iter().filter_map(|run| drawable_run(raw, run)) {
        let overlaps = runs
            .iter()
            .any(|(taken, _)| range.start < taken.end && taken.start < range.end);
        if !overlaps {
            runs.push((range, color));
        }
    }
    runs.sort_by_key(|(range, _)| range.start);
    runs.truncate(TITLE_RUNS);
    let mut segments: [(String, Color); TITLE_SEGMENTS] =
        std::array::from_fn(|_| (String::new(), theme::TEXT));
    let mut from = 0;
    let mut segment = 0;
    for (range, color) in runs {
        segments[segment].0 = title[from..range.start].to_string();
        segments[segment + 1] = (title[range.clone()].to_string(), color);
        from = range.end;
        segment += 2;
    }
    segments[segment].0 = title[from..].to_string();
    segments
}

/// The offset in the drawable text of `raw` of the byte `at` of `raw`.
fn drawable_offset(raw: &str, at: usize) -> Option<usize> {
    // The end marker keeps a trailing full-width bracket's blank cell.
    let prefix = format!("{}.", raw.get(..at)?);
    Some(kuluu_render_ui::ui_font::drawable_text(&prefix).len() - 1)
}

/// The first ON or OFF mark of the row label `raw`, with the byte range of its
/// word in `drawable_text(raw)`.
fn row_mark(raw: &str) -> Option<(std::ops::Range<usize>, StateMark)> {
    let (at, mark) = raw
        .char_indices()
        .find_map(|(at, ch)| Some((at, StateMark::from_char(ch)?)))?;
    let start = drawable_offset(raw, at)?;
    Some((start..start + mark.word().len(), mark))
}

/// `label` cut for its row: the text, the coloured `run`, the text up to the
/// mark's box and the text past it. A mark that does not follow the run stays
/// a word in the text, with no box.
fn row_parts(
    label: &str,
    run: Option<std::ops::Range<usize>>,
    mark: Option<(std::ops::Range<usize>, StateMark)>,
) -> ([String; 4], Option<StateMark>) {
    let after_run = run.as_ref().map_or(0, |run| run.end);
    let mark = mark.filter(|(word, _)| word.start >= after_run);
    let (body, past) = match &mark {
        Some((word, _)) => (&label[..word.start], &label[word.end..]),
        None => (label, ""),
    };
    let parts = match run {
        Some(run) => [
            body[..run.start].to_string(),
            body[run.clone()].to_string(),
            body[run.end..].to_string(),
            past.to_string(),
        ],
        None => [
            body.to_string(),
            String::new(),
            String::new(),
            past.to_string(),
        ],
    };
    (parts, mark.map(|(_, mark)| mark))
}

/// The byte range in `drawable_text(raw)` of the first element icon in the
/// row label `raw`, with that element's colour. A fewell menu row starts
/// with the icon of its fewell.
fn element_run(raw: &str) -> Option<(std::ops::Range<usize>, Color)> {
    let mut start = 0;
    for run in kuluu_render_ui::ui_font::drawable_runs(raw) {
        let len = run.drawn().len();
        if let kuluu_render_ui::ui_font::TextRun::Element(icon) = run {
            return Some((start..start + len, theme::element_icon(icon)));
        }
        start += len;
    }
    None
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_event_query_window(
    state: Res<SceneState>,
    mode: Res<InputMode>,
    hud_hidden: Option<Res<HudHidden>>,
    house_menu: Option<Res<MogHouseMenuOwned>>,
    mut viewport: ResMut<EventQueryViewport>,
    mut windows: Query<&mut Node, With<EventQueryWindow>>,
    mut titles: Query<&mut Text, (With<EventQueryTitle>, Without<EventQueryRowText>)>,
    mut rows: Query<
        (&EventQueryRow, &mut DialogChoiceButton, &mut Node),
        (
            Without<EventQueryWindow>,
            Without<EventQueryPointer>,
            Without<EventQueryScrollTrack>,
            Without<EventQueryScrollThumb>,
        ),
    >,
    mut labels: Query<(&EventQueryRowText, &mut Text), Without<EventQueryTitle>>,
    (mut spans, mut marks): (
        Query<(&EventQueryRowSpan, &mut TextSpan, &mut TextColor)>,
        Query<(&EventQueryRowMark, &mut StateMarkCell)>,
    ),
    mut title_spans: Query<
        (&EventQueryTitleSpan, &mut TextSpan, &mut TextColor),
        Without<EventQueryRowSpan>,
    >,
    dat_root: Option<Res<ItemDatRoot>>,
    mut item_cache: Option<ResMut<ItemIconCache>>,
    mut pointers: Query<
        (&mut Node, &mut Visibility),
        (
            With<EventQueryPointer>,
            Without<EventQueryWindow>,
            Without<EventQueryScrollTrack>,
            Without<EventQueryScrollThumb>,
        ),
    >,
    mut tracks: Query<
        &mut Node,
        (
            With<EventQueryScrollTrack>,
            Without<EventQueryWindow>,
            Without<EventQueryScrollThumb>,
        ),
    >,
    mut thumbs: Query<
        &mut Node,
        (
            With<EventQueryScrollThumb>,
            Without<EventQueryWindow>,
            Without<EventQueryScrollTrack>,
        ),
    >,
) {
    let selection = presented(&state, hud_hidden.as_deref(), house_menu.as_deref())
        .filter(|dialog| !dialog.choices.is_empty());
    let want_display = if selection.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut window in &mut windows {
        if window.display != want_display {
            window.display = want_display;
        }
    }
    let Some(dialog) = selection else {
        viewport.clear();
        for (_, mut visibility) in &mut pointers {
            visibility.set_if_neq(Visibility::Hidden);
        }
        return;
    };

    let cursor = mode.dialog_cursor().map(|cursor| cursor.cursor as usize);
    viewport.follow(dialog, cursor.unwrap_or(0));
    let start = viewport.start;
    let visible = visible_rows(dialog);
    let height = pt(if visible == EXIT_VISIBLE_ROWS {
        EXIT_WINDOW_HEIGHT_PX
    } else {
        WINDOW_SIZE.y
    });
    for mut window in &mut windows {
        if window.height != height {
            window.height = height;
        }
    }

    let raw_title = dialog.prompt.as_deref().unwrap_or_default();
    let title = kuluu_render_ui::ui_font::drawable_text(raw_title);
    let item_run = dialog.prompt_item_tag.and_then(|item| {
        event_item_help::item_name_run(&title, item, dat_root.as_deref(), item_cache.as_deref_mut())
    });
    let title_parts = title_segments(&title, raw_title, item_run, &dialog.prompt_colors);
    for mut text in &mut titles {
        if text.as_str() != title_parts[0].0 {
            **text = title_parts[0].0.clone();
        }
    }
    for (span, mut text, mut color) in &mut title_spans {
        let (want, want_color) = &title_parts[span.0];
        if text.as_str() != want {
            **text = want.clone();
        }
        color.set_if_neq(TextColor(*want_color));
    }
    for (row, mut button, mut node) in &mut rows {
        let choice = start + row.slot;
        if button.choice != choice as u32 {
            button.choice = choice as u32;
        }
        let want = if choice < dialog.choices.len() && row.slot < visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    // Each slot's label as text, highlighted run, rest and the text past its
    // mark. An item row draws its item's name in the item colour. Another row
    // draws its first run that has a palette colour in that colour.
    let runs: Vec<([String; 4], Color, Option<StateMark>)> = (0..QUERY_SLOTS)
        .map(|slot| {
            let choice = start + slot;
            let raw = dialog
                .choices
                .get(choice)
                .map(String::as_str)
                .unwrap_or_default();
            let label = kuluu_render_ui::ui_font::drawable_text(raw).into_owned();
            let item_run = event_item_help::row_item(dialog, choice)
                .or_else(|| event_item_help::row_tag_item(dialog, choice))
                .and_then(|item| {
                    event_item_help::item_name_run(
                        &label,
                        item,
                        dat_root.as_deref(),
                        item_cache.as_deref_mut(),
                    )
                });
            let (run, color) = match item_run {
                Some(run) => (Some(run), event_item_help::item_name_color()),
                None => coloured_run(dialog, choice, raw)
                    .or_else(|| element_run(raw))
                    .map_or((None, theme::TEXT), |(run, color)| (Some(run), color)),
            };
            let (parts, mark) = row_parts(&label, run, row_mark(raw));
            (parts, color, mark)
        })
        .collect();
    for (label, mut text) in &mut labels {
        let want = &runs[label.slot].0[0];
        if text.as_str() != want {
            **text = want.clone();
        }
    }
    for (span, mut text, mut color) in &mut spans {
        let want = match *span {
            EventQueryRowSpan::ItemName(slot) => &runs[slot].0[1],
            EventQueryRowSpan::Rest(slot) => &runs[slot].0[2],
            EventQueryRowSpan::AfterMark(slot) => &runs[slot].0[3],
        };
        if text.as_str() != want {
            **text = want.clone();
        }
        if let EventQueryRowSpan::ItemName(slot) = *span {
            color.set_if_neq(TextColor(runs[slot].1));
        }
    }
    for (cell, mut mark) in &mut marks {
        mark.set_if_neq(StateMarkCell(runs[cell.slot].2));
    }

    let focused_slot = cursor
        .map(|cursor| cursor.min(dialog.choices.len() - 1))
        .and_then(|cursor| cursor.checked_sub(start))
        .filter(|slot| *slot < visible);
    for (mut node, mut visibility) in &mut pointers {
        let Some(slot) = focused_slot else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let corner = Vec2::new(ROW_LEFT_PX, row_top(slot)) + POINTER_AT - BORDER_PX;
        let (left, top) = (pt(corner.x), pt(corner.y));
        if (node.left, node.top) != (left, top) {
            node.left = left;
            node.top = top;
        }
        visibility.set_if_neq(Visibility::Inherited);
    }

    if let (Ok(mut track), Ok(mut thumb)) = (tracks.single_mut(), thumbs.single_mut()) {
        list_view::apply_scrollbar_page(
            &mut track,
            &mut thumb,
            start,
            dialog.choices.len(),
            visible,
        );
    }
}

/// Steps the hand through its groups at the list pointer's rate.
fn animate_event_query_pointer(
    time: Res<Time>,
    mut frames: Query<(&EventQueryPointerFrame, &mut Visibility)>,
) {
    let step = (time.elapsed_secs() / POINTER_FRAME_SECS) as usize % POINTER_FRAMES;
    for (frame, mut visibility) in &mut frames {
        visibility.set_if_neq(if frame.0 == step {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::chat_panel::{self, ChatRowSpan, PROMPT_MARKER};
    use crate::hud::dialog::{self, DialogPanel};
    use crate::hud::typography::ProportionalFace;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::text::LetterSpacing;
    use kuluu_render_ui::input_mode::DialogCursor;
    use kuluu_snapshot::{ChatChannel, ChatLine, DialogGrid};

    const MENU: [&str; 4] = [
        "Travel to another home point.",
        "Set this as your home point.",
        "Other settings.",
        "On second thought, never mind.",
    ];

    fn message(text: &str) -> DialogState {
        DialogState {
            event_id: 8700,
            npc_name: Some(String::new()),
            prompt: Some(text.into()),
            cancel_armed: true,
            ..default()
        }
    }

    #[test]
    fn the_dispose_question_comes_from_the_menu_table() {
        let table = crate::hud::status_text::test_table(&[(
            LAYOUT_DISPOSE_GROWING_QUESTION,
            "Dispose of what is currently growing?",
        )]);
        let dialog = DialogState {
            npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
            prompt: Some(
                kuluu_snapshot::MogHouseMenuLevel::LayoutDisposeGrowing
                    .prompt()
                    .into(),
            ),
            ..Default::default()
        };
        assert_eq!(
            yes_no_question(&dialog, Some(&table)).as_deref(),
            Some("Dispose of what is currently growing?")
        );
    }

    fn selection(title: &str, choices: &[&str]) -> DialogState {
        DialogState {
            choices: choices.iter().map(|c| c.to_string()).collect(),
            ..message(title)
        }
    }

    /// The centred panel with its systems, plus the baseline owner when
    /// `baseline`, as the native host composes the two profiles.
    fn app(baseline: bool) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<SceneState>()
            .init_resource::<Time>()
            .insert_resource(InputMode::default())
            .add_systems(
                Update,
                (
                    dialog::update_dialog_panel_system,
                    dialog::update_dialog_options_system,
                ),
            );
        if baseline {
            app.add_plugins(BaselineEventDialogPlugin::new(Startup));
        }
        app.world_mut()
            .run_system_once(dialog::spawn_dialog_panel)
            .unwrap();
        app.update();
        app
    }

    fn show(app: &mut App, dialog: Option<DialogState>, cursor: u32) {
        *app.world_mut().resource_mut::<InputMode>() = match dialog {
            Some(_) => InputMode::Dialog(DialogCursor {
                cursor,
                ..default()
            }),
            None => InputMode::World,
        };
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = dialog;
        app.update();
    }

    fn display<C: Component>(app: &mut App) -> Option<Display> {
        let world = app.world_mut();
        world
            .query_filtered::<&Node, With<C>>()
            .iter(world)
            .next()
            .map(|node| node.display)
    }

    fn drawn_rows(app: &mut App) -> Vec<(u32, String)> {
        let world = app.world_mut();
        let mut rows: Vec<(usize, u32, Display)> = world
            .query::<(&EventQueryRow, &DialogChoiceButton, &Node)>()
            .iter(world)
            .map(|(row, button, node)| (row.slot, button.choice, node.display))
            .collect();
        rows.sort_by_key(|row| row.0);
        let mut labels: Vec<(usize, String)> = world
            .query::<(&EventQueryRowText, &Text)>()
            .iter(world)
            .map(|(label, text)| (label.slot, text.0.clone()))
            .collect();
        labels.sort_by_key(|label| label.0);
        rows.into_iter()
            .zip(labels)
            .filter(|((_, _, display), _)| *display != Display::None)
            .map(|((_, choice, _), (_, label))| (choice, label))
            .collect()
    }

    /// Top of the hand's node inside the window, or `None` while it is hidden.
    fn pointer_top(app: &mut App) -> Option<f32> {
        let world = app.world_mut();
        let (node, visibility) = world
            .query_filtered::<(&Node, &Visibility), With<EventQueryPointer>>()
            .single(world)
            .unwrap();
        match (visibility, crate::hud::style::points_of(node.top)) {
            (Visibility::Hidden, _) => None,
            (_, Some(top)) => Some(top),
            _ => panic!("the hand is placed in pixels"),
        }
    }

    fn slot_top(slot: usize) -> f32 {
        row_top(slot) + POINTER_AT.y - BORDER_PX
    }

    #[test]
    fn each_profile_leaves_one_presentation_owner_for_every_frame_kind() {
        let grid = DialogState {
            grid: Some(DialogGrid::default()),
            ..selection("Deliveries", &["Slot 1", "Cancel"])
        };
        let frames = [
            (
                "held message",
                message("You have registered a new home point!"),
            ),
            (
                "timed message",
                DialogState {
                    auto_advance: Some(5),
                    ..message("The year is 1156.")
                },
            ),
            ("selection", selection("What will you do?", &MENU)),
            ("grid", grid),
            (
                "recipient entry",
                DialogState {
                    text_entry: true,
                    npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
                    ..message("Who will you send it to?")
                },
            ),
            (
                "event number entry",
                DialogState {
                    text_entry: true,
                    npc_id: 0x0100_0636,
                    ..message("Enter number:")
                },
            ),
            (
                "event string entry",
                DialogState {
                    text_entry: true,
                    text_max_len: Some(16),
                    npc_id: 0x0100_0636,
                    ..message("Password:")
                },
            ),
            (
                "item marker",
                DialogState {
                    contains_item: true,
                    ..message("Take this potion.")
                },
            ),
            (
                "item selection",
                DialogState {
                    contains_item: true,
                    ..selection("Choose which item?", &["Never mind", "Orvail box key"])
                },
            ),
            (
                "undecoded",
                DialogState {
                    prompt: None,
                    ..message("")
                },
            ),
        ];
        for (baseline, raw_frames) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut app = app(baseline);
            if raw_frames {
                app.add_plugins(dialog::RawEventFrameDiagnosticsPlugin);
            }
            for (kind, frame) in &frames {
                show(&mut app, Some(frame.clone()), 0);
                let panel = display::<DialogPanel>(&mut app) == Some(Display::Flex);
                let window = display::<EventQueryWindow>(&mut app) == Some(Display::Flex);
                // A message has no window: its baseline owner is the chat log.
                let chat_and_query = baseline && chat_and_query_frame(frame);
                // Only the diagnostics plugin draws the raw packet fields.
                let drawable = raw_frames || !dialog::undecoded_frame(frame);
                // The baseline input bar owns event text entry.
                let bar = baseline && frame.event_text_entry();
                assert_eq!(
                    display::<crate::hud::event_input_bar::EventInputBar>(&mut app)
                        == Some(Display::Flex),
                    bar,
                    "{kind}, baseline {baseline}, raw frames {raw_frames}: input bar"
                );
                assert_eq!(
                    panel,
                    !chat_and_query && !bar && drawable,
                    "{kind}, baseline {baseline}, raw frames {raw_frames}: centred panel"
                );
                assert_eq!(
                    window,
                    chat_and_query && !frame.choices.is_empty(),
                    "{kind}, baseline {baseline}, raw frames {raw_frames}: selection window"
                );
            }
            show(&mut app, None, 0);
            assert_eq!(display::<DialogPanel>(&mut app), Some(Display::None));
            assert_ne!(
                display::<EventQueryWindow>(&mut app),
                Some(Display::Flex),
                "a closed dialog leaves no window"
            );
        }
    }

    #[test]
    fn enhanced_profile_spawns_no_baseline_window_and_marks_no_line() {
        let mut app = app(false);
        show(&mut app, Some(selection("What will you do?", &MENU)), 0);
        assert_eq!(display::<EventQueryWindow>(&mut app), None);
        assert!(app.world().get_resource::<ChatPromptLine>().is_none());
    }

    #[test]
    fn baseline_message_frame_draws_no_window_and_names_the_held_line() {
        let mut app = app(true);
        show(
            &mut app,
            Some(message("You have registered a new home point!")),
            0,
        );
        assert_eq!(display::<DialogPanel>(&mut app), Some(Display::None));
        assert_eq!(display::<EventQueryWindow>(&mut app), Some(Display::None));
        assert_eq!(
            app.world().resource::<ChatPromptLine>().0,
            Some(HeldChatLine {
                sender: String::new(),
                text: "You have registered a new home point!".into(),
                timed: false,
            })
        );
    }

    #[test]
    fn hidden_hud_returns_every_frame_to_the_centred_panel() {
        let mut app = app(true);
        app.init_resource::<HudHidden>();
        show(&mut app, Some(selection("What will you do?", &MENU)), 0);
        assert_eq!(display::<EventQueryWindow>(&mut app), Some(Display::Flex));
        app.world_mut().resource_mut::<HudHidden>().cutscene = true;
        app.update();
        assert_eq!(display::<EventQueryWindow>(&mut app), Some(Display::None));
        assert_eq!(display::<DialogPanel>(&mut app), Some(Display::Flex));
        app.world_mut().resource_mut::<HudHidden>().cutscene = false;
        app.update();
        assert_eq!(display::<EventQueryWindow>(&mut app), Some(Display::Flex));
        assert_eq!(display::<DialogPanel>(&mut app), Some(Display::None));
    }

    /// The Ancestry Moogle's "Selected" marker draws magenta, the rest of
    /// its row in the default colour. An unmeasured code keeps the default.
    #[test]
    fn a_key_item_run_draws_in_the_key_item_colour() {
        let color = dialog_text_color(kuluu_snapshot::CHOICE_RUN_KEY_ITEM).expect("palette colour");
        assert_eq!(
            color,
            crate::hud::chat_panel::span_color(kuluu_snapshot::ChatSpanKind::KeyItem, theme::TEXT)
        );
        assert_ne!(Some(color), dialog_text_color(5));
        assert_eq!(dialog_text_color(3), Some(color));
    }

    /// Zone 246 entry 9405 of game 30261102_0 lists its catalysts in colour 2.
    #[test]
    fn a_colour_two_run_draws_in_the_item_colour() {
        assert_eq!(
            dialog_text_color(2),
            Some(crate::hud::chat_panel::span_color(
                kuluu_snapshot::ChatSpanKind::Item,
                theme::TEXT
            ))
        );
    }

    #[test]
    fn coloured_run_gives_the_measured_marker_colour() {
        use kuluu_snapshot::ChoiceColorRun;
        let label = "Galka (male).  Selected";
        let run = |code| ChoiceColorRun {
            start: 15,
            end: 23,
            code,
        };
        let dialog = |code| DialogState {
            choice_colors: vec![vec![run(code)]],
            ..selection("Race?", &[label])
        };
        assert_eq!(
            coloured_run(&dialog(5), 0, label),
            Some((15..23, Color::srgb_u8(255, 79, 255)))
        );
        assert_eq!(coloured_run(&dialog(9), 0, label), None);
        assert_eq!(coloured_run(&dialog(5), 1, label), None);
        assert_eq!(coloured_run(&dialog(5), 0, "short"), None);
    }

    /// Face type rows pad with an ideographic space, which folds to a
    /// one-byte space, so the run must move with it.
    #[test]
    fn coloured_run_follows_a_folded_full_width_space() {
        use kuluu_snapshot::ChoiceColorRun;
        let raw = "Face type 2.\u{3000}Selected";
        let start = raw.find("Selected").unwrap() as u32;
        let dialog = DialogState {
            choice_colors: vec![vec![ChoiceColorRun {
                start,
                end: raw.len() as u32,
                code: 5,
            }]],
            ..selection("Face?", &[raw])
        };
        let (range, _) = coloured_run(&dialog, 0, raw).expect("marker run");
        let label = kuluu_render_ui::ui_font::drawable_text(raw);
        assert_eq!(&label[range], "Selected");
    }

    #[test]
    fn a_preference_row_draws_its_off_mark_after_the_item_name() {
        let raw = format!("Eye drops: {}", StateMark::Off.ch());
        let (parts, mark) = row_parts(
            &kuluu_render_ui::ui_font::drawable_text(&raw),
            Some(0.."Eye drops".len()),
            row_mark(&raw),
        );
        assert_eq!(parts, ["", "Eye drops", ": ", ""].map(String::from));
        assert_eq!(mark, Some(StateMark::Off));
        let (parts, mark) = row_parts("Yes.", None, row_mark("Yes."));
        assert_eq!(parts, ["Yes.", "", "", ""].map(String::from));
        assert_eq!(mark, None);
    }

    #[test]
    fn a_fewell_row_draws_its_element_icon_in_the_element_colour() {
        use kuluu_render_ui::ui_font::{drawable_text, ElementIcon};
        let water = char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32 + 5).unwrap();
        let raw = format!("\u{3000}{water} fewell (12).");
        let (range, color) = element_run(&raw).expect("icon run");
        let label = drawable_text(&raw);
        assert_eq!(&label[range.clone()], ElementIcon::Water.cell());
        assert_eq!(&label[range.end..], " fewell (12).");
        assert_eq!(color, theme::element_icon(ElementIcon::Water));
        assert_eq!(element_run("Yes."), None);
    }

    /// The query window alone, laid out with the bundled font.
    fn laid_out(scale: f32, dialog: DialogState) -> App {
        let mut app = crate::hud::icon_cell::tests::layout_app();
        let mut state = SceneState::default();
        state.snapshot.dialog = Some(dialog);
        app.insert_resource(state)
            .insert_resource(UiScale(scale))
            .insert_resource(InputMode::Dialog(DialogCursor::default()))
            .init_resource::<EventQueryViewport>()
            .add_systems(Startup, spawn_event_query_window)
            .add_systems(Update, update_event_query_window);
        for _ in 0..4 {
            app.update();
        }
        app
    }

    /// The title's and then each drawn row's rectangle, and the window's, in
    /// logical points from the window's corner.
    fn query_rects(app: &mut App, scale: f32) -> (Rect, Vec<Rect>) {
        let world = app.world_mut();
        let window = world
            .query_filtered::<Entity, With<EventQueryWindow>>()
            .single(world)
            .expect("one window");
        let title = world
            .query_filtered::<Entity, With<EventQueryTitle>>()
            .single(world)
            .expect("one title");
        let mut rows: Vec<(usize, Entity)> = world
            .query::<(Entity, &EventQueryRow, &Node)>()
            .iter(world)
            .filter(|(_, _, node)| node.display != Display::None)
            .map(|(entity, row, _)| (row.slot, entity))
            .collect();
        rows.sort_by_key(|row| row.0);
        let rect = |entity: Entity| {
            let computed = world.get::<ComputedNode>(entity).expect("laid out");
            let transform = world
                .get::<bevy::ui::UiGlobalTransform>(entity)
                .expect("laid out");
            Rect::from_center_size(transform.translation / scale, computed.size() / scale)
        };
        let panel = rect(window);
        let lines = std::iter::once(title)
            .chain(rows.into_iter().map(|(_, entity)| entity))
            .map(|entity| {
                let line = rect(entity);
                Rect::from_corners(line.min - panel.min, line.max - panel.min)
            })
            .collect();
        (Rect::from_corners(Vec2::ZERO, panel.size()), lines)
    }

    #[test]
    fn the_title_and_rows_hold_at_each_ui_scale() {
        for scale in [1.0, 1.5, 2.0] {
            let mut app = laid_out(scale, selection("Where to?", &MENU));
            let (panel, lines) = query_rects(&mut app, scale);
            assert_eq!(lines.len(), 1 + QUERY_VISIBLE_ROWS);
            for line in &lines {
                assert!(
                    panel.contains(line.min) && panel.contains(line.max),
                    "scale {scale}: {line:?} outside {panel:?}"
                );
            }
            for pair in lines.windows(2) {
                assert!(
                    pair[1].min.y >= pair[0].max.y - 0.5,
                    "scale {scale}: {pair:?}"
                );
            }
        }
    }

    /// The title and row corners the fixed offsets gave at UI Scale 1.
    #[test]
    fn the_title_and_rows_keep_their_reference_places() {
        let mut app = laid_out(1.0, selection("Where to?", &MENU));
        let (panel, lines) = query_rects(&mut app, 1.0);
        assert_eq!(panel.size(), WINDOW_SIZE);
        let old = [
            Vec2::new(6.0, 7.0),
            Vec2::new(28.0, 27.0),
            Vec2::new(28.0, 48.0),
            Vec2::new(28.0, 68.0),
        ];
        for (line, old) in lines.iter().zip(old) {
            assert!(line.min.abs_diff_eq(old, 1.0), "{line:?} was at {old:?}");
        }
        for row in &lines[1..] {
            assert!(row
                .size()
                .abs_diff_eq(Vec2::new(ROW_WIDTH_PX, LINE_PX), 1.0));
        }
    }

    /// A 15-row item list (Dremi temporary items) takes the same three-row
    /// window and scroll bar as any other selection, not the centred panel.
    #[test]
    fn a_page_step_of_the_bar_moves_three_choices_and_stops_at_the_ends() {
        let page = |forward, cursor| bar_stepped(ScrollStep::Page { forward }, cursor, 8);
        assert_eq!([page(true, 0), page(true, 6)], [3, 7]);
        assert_eq!([page(false, 7), page(false, 2)], [4, 0]);
        let row = |rows, cursor| bar_stepped(ScrollStep::Rows(rows), cursor, 8);
        assert_eq!([row(1, 7), row(-1, 0), row(1, 2)], [7, 0, 3]);
    }

    #[test]
    fn long_item_selection_uses_three_rows_and_a_scroll_bar() {
        let mut app = app(true);
        let names: Vec<String> = (0..15).map(|i| format!("Item {i}")).collect();
        let rows: Vec<&str> = names.iter().map(String::as_str).collect();
        let list = DialogState {
            contains_item: true,
            ..selection("Choose which item?", &rows)
        };
        show(&mut app, Some(list), 0);
        assert_eq!(drawn_rows(&mut app).len(), QUERY_VISIBLE_ROWS);
        assert_eq!(
            display::<EventQueryScrollTrack>(&mut app),
            Some(Display::Flex)
        );
        assert_eq!(display::<DialogPanel>(&mut app), Some(Display::None));
    }

    /// The Times Active rows of the concierge detail are wider than the window.
    /// The reference draws them in full, past the right border
    /// (docs/linkshell-concierge-pick-paired-observation-implement-084c-w294-20261225.json).
    #[test]
    fn a_row_wider_than_the_window_is_not_cut() {
        let mut app = app(true);
        let row = "Times Active (Weekdays): 6:00 p.m. to 11:00 p.m.";
        show(
            &mut app,
            Some(selection("Information for AlphaShell:", &[row])),
            0,
        );
        let world = app.world_mut();
        let overflows: Vec<Overflow> = world
            .query_filtered::<&Node, Or<(With<EventQueryRow>, With<EventQueryWindow>)>>()
            .iter(world)
            .map(|node| node.overflow)
            .collect();
        assert_eq!(overflows, vec![Overflow::visible(); QUERY_SLOTS + 1]);
        let labels: Vec<bevy::text::LineBreak> = world
            .query_filtered::<&TextLayout, With<EventQueryRowText>>()
            .iter(world)
            .map(|layout| layout.linebreak)
            .collect();
        assert_eq!(labels, vec![bevy::text::LineBreak::NoWrap; QUERY_SLOTS]);
    }

    /// A title wider than the rows widens the window: the title stands in the window's flow, so
    /// its text is measured into the window's width, and the fixed width is only the least one.
    #[test]
    fn a_long_title_sizes_the_window() {
        let mut app = app(true);
        show(
            &mut app,
            Some(selection(
                "Which synthesis recipe do you ask about, of all the recipes there are?",
                &["None.", "Ash staves."],
            )),
            0,
        );
        let world = app.world_mut();
        let window = world
            .query_filtered::<&Node, With<EventQueryWindow>>()
            .single(world)
            .expect("one window");
        assert_eq!(window.width, Val::Auto);
        assert_eq!(window.min_width, pt(WINDOW_SIZE.x));
        let title = world
            .query_filtered::<(&Node, &TextLayout), With<EventQueryTitle>>()
            .single(world)
            .expect("one title");
        assert_eq!(title.0.position_type, PositionType::Relative);
        assert_eq!(title.0.flex_shrink, 0.0);
        assert_eq!(title.1.linebreak, bevy::text::LineBreak::NoWrap);
    }

    /// A Magian trial row names its item through a label tag: the name draws
    /// green in log form, and no item card opens. An item-aware query row
    /// still opens its card.
    #[test]
    fn a_tagged_row_colours_its_item_name_without_an_item_card() {
        use crate::hud::event_item_help::{item_name_color, EventItemHelp};
        let name = ffxi_vocab::item_names::lookup(1).expect("built-in name");
        let label = format!("Required item: {}.", name.to_ascii_lowercase());
        let trial = DialogState {
            choices: vec![label.clone(), "View details.".into()],
            choice_item_tags: vec![Some(1), None],
            ..selection("~Trial 3~", &[])
        };
        let mut app = app(true);
        show(&mut app, Some(trial), 0);
        let world = app.world_mut();
        let spans: Vec<(String, Color)> = world
            .query::<(&EventQueryRowSpan, &TextSpan, &TextColor)>()
            .iter(world)
            .filter(|(span, _, _)| matches!(span, EventQueryRowSpan::ItemName(0)))
            .map(|(_, text, color)| (text.0.clone(), color.0))
            .collect();
        assert_eq!(
            spans,
            [(name.to_ascii_lowercase(), item_name_color())],
            "the row's item name draws green in log form"
        );
        assert_eq!(
            display::<EventItemHelp>(&mut app),
            Some(Display::None),
            "a label tag opens no item card"
        );

        let item_query = DialogState {
            choices: vec![label, "View details.".into()],
            item_rows: vec![Some(1), None],
            ..selection("Retrieve an item?", &[])
        };
        show(&mut app, Some(item_query), 0);
        assert_eq!(display::<EventItemHelp>(&mut app), Some(Display::Flex));
    }

    /// A blue Treasure Casket list (event 1001) draws its green item names in
    /// the lower-left choice box. The box works without the item card.
    #[test]
    fn casket_choice_rows_colour_item_names_without_an_item_card() {
        use crate::hud::event_item_card::EventItemCard;
        use crate::hud::event_item_help::item_name_color;
        let casket = DialogState {
            event_id: 1001,
            choices: vec![
                "None of them.".into(),
                "A flask of eye drops.".into(),
                "A bottle of apple juice.".into(),
            ],
            choice_item_tags: vec![None, Some(4150), Some(4423)],
            ..message("Which temporary item will you obtain?")
        };
        let mut app = app(true);
        show(&mut app, Some(casket), 0);
        assert_eq!(display::<EventQueryWindow>(&mut app), Some(Display::Flex));
        assert_eq!(display::<EventItemCard>(&mut app), None);
        let world = app.world_mut();
        let mut spans: Vec<(usize, String, Color)> = world
            .query::<(&EventQueryRowSpan, &TextSpan, &TextColor)>()
            .iter(world)
            .filter_map(|(span, text, color)| match span {
                EventQueryRowSpan::ItemName(slot) if !text.0.is_empty() => {
                    Some((*slot, text.0.clone(), color.0))
                }
                _ => None,
            })
            .collect();
        spans.sort_by_key(|span| span.0);
        assert_eq!(
            spans,
            [
                (1, "flask of eye drops".to_string(), item_name_color()),
                (2, "bottle of apple juice".to_string(), item_name_color()),
            ]
        );
    }

    /// The confirm header names the item through a prompt tag: the item name
    /// draws in the item colour inside the title, and the rest stays white.
    #[test]
    fn a_prompt_item_tag_colours_the_item_name_in_the_title() {
        use crate::hud::event_item_help::item_name_color;
        let name = ffxi_vocab::item_names::lookup(1)
            .expect("built-in name")
            .to_ascii_lowercase();
        let confirm = DialogState {
            prompt_item_tag: Some(1),
            ..selection(
                &format!("Trade for the {name}? (500 Domain Points)"),
                &["Yes.", "No."],
            )
        };
        let mut app = app(true);
        show(&mut app, Some(confirm), 1);
        let world = app.world_mut();
        let title = world
            .query_filtered::<&Text, With<EventQueryTitle>>()
            .single(world)
            .expect("one title")
            .0
            .clone();
        assert_eq!(title, "Trade for the ");
        let span = |world: &mut World, want: usize| {
            world
                .query::<(&EventQueryTitleSpan, &TextSpan, &TextColor)>()
                .iter(world)
                .find(|(span, _, _)| span.0 == want)
                .map(|(_, text, color)| (text.0.clone(), color.0))
                .expect("title span")
        };
        assert_eq!(span(world, 1), (name, item_name_color()));
        assert_eq!(
            span(world, 2),
            ("? (500 Domain Points)".to_string(), theme::TEXT)
        );

        show(
            &mut app,
            Some(selection("Choose a prize?", &["A.", "B."])),
            0,
        );
        let world = app.world_mut();
        let title = world
            .query_filtered::<&Text, With<EventQueryTitle>>()
            .single(world)
            .expect("one title")
            .0
            .clone();
        assert_eq!(title, "Choose a prize?");
        assert_eq!(span(world, 1).0, "");
    }

    /// A key item the title names draws in the key-item colour, with the article and the
    /// question mark in the body colour.
    #[test]
    fn a_key_item_run_colours_the_name_in_the_title() {
        let prompt = "Receive the Shadow Lord phantom gem?";
        let start = prompt.find("Shadow").expect("name") as u32;
        let end = prompt.find('?').expect("question mark") as u32;
        let confirm = DialogState {
            prompt_colors: vec![kuluu_snapshot::ChoiceColorRun {
                start,
                end,
                code: kuluu_snapshot::CHOICE_RUN_KEY_ITEM,
            }],
            ..selection(prompt, &["Yes.", "No."])
        };
        let mut app = app(true);
        show(&mut app, Some(confirm), 1);
        let world = app.world_mut();
        let title = world
            .query_filtered::<&Text, With<EventQueryTitle>>()
            .single(world)
            .expect("one title")
            .0
            .clone();
        assert_eq!(title, "Receive the ");
        let mut spans: Vec<(usize, String, Color)> = world
            .query::<(&EventQueryTitleSpan, &TextSpan, &TextColor)>()
            .iter(world)
            .filter(|(_, text, _)| !text.0.is_empty())
            .map(|(span, text, color)| (span.0, text.0.clone(), color.0))
            .collect();
        spans.sort_by_key(|span| span.0);
        let key_item =
            dialog_text_color(kuluu_snapshot::CHOICE_RUN_KEY_ITEM).expect("palette colour");
        assert_eq!(
            spans,
            [
                (1, "Shadow Lord phantom gem".to_string(), key_item),
                (2, "?".to_string(), theme::TEXT),
            ]
        );
    }

    /// The reference draws the exit door's four destinations in one window with
    /// no scroll bar.
    #[test]
    fn exit_destination_lists_draw_four_rows_without_a_scroll_bar() {
        let mut app = app(true);
        let list = DialogState {
            npc_id: kuluu_snapshot::MH_DOOR_NPC_ID,
            ..selection(
                kuluu_snapshot::MH_EXIT_DESTINATIONS_PROMPT,
                &["Southern.", "Northern.", "Port.", "Mog Garden."],
            )
        };
        show(&mut app, Some(list), 0);
        assert_eq!(drawn_rows(&mut app).len(), EXIT_VISIBLE_ROWS);
        assert_eq!(
            display::<EventQueryScrollTrack>(&mut app),
            Some(Display::None)
        );
    }

    /// A local menu row the character cannot choose draws dim; the event
    /// palette's code 5 keeps its magenta.
    #[test]
    fn an_unavailable_door_row_draws_muted() {
        use kuluu_snapshot::{ChoiceColorRun, CHOICE_RUN_UNAVAILABLE};
        let mut app = app(true);
        let mut list = DialogState {
            npc_id: kuluu_snapshot::MH_DOOR_NPC_ID,
            ..selection(
                kuluu_snapshot::MH_EXIT_DESTINATIONS_PROMPT,
                &[
                    "Stay.",
                    "Leave Mog House.",
                    "Change floors.",
                    "Select an area.",
                ],
            )
        };
        let run = ChoiceColorRun {
            start: 0,
            end: 14,
            code: CHOICE_RUN_UNAVAILABLE,
        };
        list.choice_colors = vec![vec![], vec![], vec![run], vec![]];
        show(&mut app, Some(list), 1);
        let world = app.world_mut();
        let named: Vec<(usize, String, Color)> = world
            .query::<(&EventQueryRowSpan, &TextSpan, &TextColor)>()
            .iter(world)
            .filter_map(|(span, text, color)| match *span {
                EventQueryRowSpan::ItemName(slot) if !text.0.is_empty() => {
                    Some((slot, text.0.clone(), color.0))
                }
                _ => None,
            })
            .collect();
        assert_eq!(named, [(2, "Change floors.".to_string(), theme::MUTED)]);
    }

    #[test]
    fn a_page_move_carries_the_window_and_keeps_the_cursor_slot() {
        let mut app = app(true);
        let menu = selection("Menu", &["r0", "r1", "r2", "r3", "r4", "r5", "r6", "r7"]);
        let labels = |app: &mut App| -> Vec<String> {
            drawn_rows(app)
                .into_iter()
                .map(|(_, label)| label)
                .collect()
        };
        for (cursor, first, slot) in [
            (0, 0, 0),
            (3, 3, 0),
            (6, 5, 1),
            (7, 5, 2),
            (4, 2, 2),
            (1, 0, 1),
            (0, 0, 0),
        ] {
            show(&mut app, Some(menu.clone()), cursor);
            let drawn: Vec<_> = (first..first + 3).map(|i| format!("r{i}")).collect();
            assert_eq!(labels(&mut app), drawn, "cursor {cursor}");
            assert_eq!(
                pointer_top(&mut app),
                Some(slot_top(slot)),
                "cursor {cursor}"
            );
        }
    }

    #[test]
    fn selection_window_draws_three_rows_and_scrolls_with_the_cursor() {
        let mut app = app(true);
        let menu = selection("What will you do?", &MENU);
        let labels = |app: &mut App| -> Vec<String> {
            drawn_rows(app)
                .into_iter()
                .map(|(_, label)| label)
                .collect()
        };

        show(&mut app, Some(menu.clone()), 0);
        assert_eq!(labels(&mut app), MENU[..3]);
        assert_eq!(pointer_top(&mut app), Some(slot_top(0)));
        assert_eq!(
            display::<EventQueryScrollTrack>(&mut app),
            Some(Display::Flex),
            "four rows exceed the three slots"
        );

        show(&mut app, Some(menu.clone()), 2);
        assert_eq!(labels(&mut app), MENU[..3], "the cursor is still drawn");
        assert_eq!(pointer_top(&mut app), Some(slot_top(2)));

        show(&mut app, Some(menu.clone()), 3);
        assert_eq!(labels(&mut app), MENU[1..]);
        assert_eq!(pointer_top(&mut app), Some(slot_top(2)));
        assert_eq!(
            drawn_rows(&mut app)
                .iter()
                .map(|(choice, _)| *choice)
                .collect::<Vec<_>>(),
            [1, 2, 3],
            "a slot answers with the choice it shows"
        );

        show(&mut app, Some(menu.clone()), 1);
        assert_eq!(
            labels(&mut app),
            MENU[1..],
            "the page moves only when needed"
        );
        assert_eq!(pointer_top(&mut app), Some(slot_top(0)));

        show(&mut app, Some(menu), 0);
        assert_eq!(labels(&mut app), MENU[..3]);
    }

    #[test]
    fn two_row_selection_keeps_the_window_height_and_draws_no_scrollbar() {
        let mut app = app(true);
        show(&mut app, Some(selection("What will you do?", &MENU)), 3);
        let confirm = selection("Set this as current home point?", &["Yes.", "No."]);
        show(&mut app, Some(confirm), 1);
        assert_eq!(
            drawn_rows(&mut app),
            [(0, "Yes.".to_string()), (1, "No.".to_string())],
            "a new selection starts from its first row"
        );
        assert_eq!(pointer_top(&mut app), Some(slot_top(1)));
        assert_eq!(
            display::<EventQueryScrollTrack>(&mut app),
            Some(Display::None)
        );
        let world = app.world_mut();
        let window = world
            .query_filtered::<&Node, With<EventQueryWindow>>()
            .single(world)
            .unwrap();
        assert_eq!(window.height, pt(WINDOW_SIZE.y));
    }

    #[test]
    fn the_exit_confirm_draws_in_the_yes_no_window_and_not_the_list() {
        use crate::hud::yes_no_prompt::YesNoPrompt;
        let mut app = app(true);
        let confirm = DialogState {
            npc_id: kuluu_snapshot::MH_DOOR_NPC_ID,
            npc_name: Some("Moogle".into()),
            default_choice: Some(1),
            ..selection(kuluu_snapshot::MH_EXIT_CONFIRM_PROMPT, &["Yes", "No"])
        };
        show(&mut app, Some(confirm.clone()), 1);
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some(("Moogle: Heading outside, kupo?".to_string(), 1))
        );
        assert_eq!(display::<EventQueryWindow>(&mut app), Some(Display::None));
        show(&mut app, Some(confirm), 0);
        assert_eq!(
            app.world()
                .resource::<YesNoPrompt>()
                .0
                .as_ref()
                .map(|p| p.1),
            Some(0)
        );
        show(&mut app, None, 0);
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);
    }

    #[test]
    fn closing_the_dialog_hides_the_window_and_releases_its_state() {
        let mut app = app(true);
        show(&mut app, Some(selection("What will you do?", &MENU)), 3);
        assert_eq!(app.world().resource::<EventQueryViewport>().start, 1);
        show(&mut app, None, 0);
        assert_eq!(display::<EventQueryWindow>(&mut app), Some(Display::None));
        assert_eq!(pointer_top(&mut app), None);
        assert_eq!(app.world().resource::<EventQueryViewport>().start, 0);
        assert_eq!(app.world().resource::<ChatPromptLine>().0, None);
    }

    /// The chat log with the baseline owner, without layout: rows keep their
    /// fallback height.
    fn chat_app() -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<SceneState>()
            .init_resource::<Time>()
            .add_plugins(kuluu_render_core::client_settings::ClientSettingsPlugin)
            .init_resource::<chat_panel::ActiveChatTab>()
            .init_resource::<chat_panel::ChatScroll>()
            .init_resource::<chat_panel::BattleScroll>()
            .init_resource::<chat_panel::DebugScroll>()
            .init_resource::<crate::hud::party_frame::PartyFrameSettings>()
            .insert_resource(InputMode::default())
            .add_plugins(BaselineEventDialogPlugin::new(Startup))
            .add_systems(Startup, |mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(chat_panel::spawn_chat_panels_as_children);
            })
            .add_systems(Update, chat_panel::update_chat_panel);
        app.update();
        // The layout system that sizes the log is absent, so grant its height.
        let world = app.world_mut();
        for mut area in world.query::<&mut chat_panel::ChatArea>().iter_mut(world) {
            area.panel_height = chat_panel::PANEL_MAX_HEIGHT_PX;
        }
        // The clock stands still between updates; this step lets lines logged together
        // all enter the log.
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs(1));
        app
    }

    fn log(app: &mut App, text: &str) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .chat
            .push(ChatLine {
                channel: ChatChannel::Say,
                text: text.into(),
                ..default()
            });
    }

    /// Log text of every row that ends with the marker.
    fn marked_lines(app: &mut App) -> Vec<String> {
        // Spans spawn through commands, so the text settles one update later.
        app.update();
        app.update();
        let world = app.world_mut();
        let mut bodies = world.query_filtered::<&Children, With<chat_panel::ChatRowBody>>();
        let mut spans = world.query_filtered::<&TextSpan, With<ChatRowSpan>>();
        let mut marked = Vec::new();
        for children in bodies.iter(world) {
            let texts: Vec<&str> = children
                .iter()
                .filter_map(|child| spans.get(world, child).ok())
                .map(|span| span.0.as_str())
                .filter(|text| !text.is_empty())
                .collect();
            if let Some((last, line)) = texts.split_last() {
                if *last == PROMPT_MARKER {
                    marked.push(line.concat());
                }
            }
        }
        marked
    }

    #[test]
    fn prompt_marker_ends_only_the_newest_held_line() {
        let mut app = chat_app();
        const HELD: &str = "You have registered a new home point!";
        log(&mut app, HELD);
        log(&mut app, "An unrelated line.");
        log(&mut app, HELD);
        assert!(marked_lines(&mut app).is_empty(), "no dialog, no marker");

        show(&mut app, Some(message(HELD)), 0);
        assert_eq!(marked_lines(&mut app), [HELD], "one marker, on one line");

        show(
            &mut app,
            Some(DialogState {
                auto_advance: Some(5),
                ..message(HELD)
            }),
            0,
        );
        assert_eq!(
            marked_lines(&mut app),
            [HELD],
            "a line that advances on its own clock keeps the marker"
        );

        show(&mut app, Some(message(HELD)), 0);
        assert_eq!(marked_lines(&mut app), [HELD]);
        show(&mut app, Some(selection("What will you do?", &MENU)), 0);
        assert!(
            marked_lines(&mut app).is_empty(),
            "a selection holds no line"
        );

        show(&mut app, Some(message(HELD)), 0);
        show(&mut app, None, 0);
        assert!(
            marked_lines(&mut app).is_empty(),
            "the marker leaves with the dialog"
        );
    }

    /// A timed segment is marked and keeps its whole row; an appended segment
    /// is marked on its own log line.
    #[test]
    fn timed_and_appended_segments_are_marked_on_their_own_lines() {
        let mut app = chat_app();
        const FIRST: &str = "What's be dis?";
        const SECOND: &str = "Take it home wit ya.";
        log(&mut app, FIRST);
        let timed = DialogState {
            auto_advance: Some(2),
            ..message(FIRST)
        };
        show(&mut app, Some(timed), 0);
        assert_eq!(marked_lines(&mut app), [FIRST]);
        let world = app.world_mut();
        let cut = world
            .query_filtered::<&Node, With<chat_panel::ChatRow>>()
            .iter(world)
            .filter(|node| node.max_height != Val::Auto)
            .count();
        assert_eq!(cut, 0, "a timed row is not paged");
        log(&mut app, SECOND);
        show(&mut app, Some(message(&format!("{FIRST}\n{SECOND}"))), 0);
        assert_eq!(marked_lines(&mut app), [SECOND]);
    }

    /// The held row stops after its first page; the confirm that ends the hold shows it whole.
    #[test]
    fn only_the_held_line_is_cut_to_one_page() {
        let mut app = chat_app();
        const HELD: &str = "You have registered a new home point!";
        log(&mut app, "An earlier line.");
        log(&mut app, HELD);
        let cut_rows = |app: &mut App| {
            app.update();
            app.update();
            let world = app.world_mut();
            world
                .query_filtered::<&Node, With<chat_panel::ChatRow>>()
                .iter(world)
                .filter(|node| node.max_height != Val::Auto)
                .count()
        };
        show(&mut app, Some(message(HELD)), 0);
        assert_eq!(cut_rows(&mut app), 1);
        show(&mut app, None, 0);
        assert_eq!(cut_rows(&mut app), 0);
    }

    #[test]
    fn held_message_rows_do_not_idle_out_of_the_log() {
        use std::time::Duration;
        let mut app = chat_app();
        const HELD: &str = "You have registered a new home point!";
        log(&mut app, HELD);
        show(&mut app, Some(message(HELD)), 0);
        let shown = |app: &mut App| -> usize {
            let world = app.world_mut();
            world
                .query::<(&chat_panel::ChatPanel, &chat_panel::ChatPanelDecay)>()
                .iter(world)
                .find(|(panel, _)| panel.kind == chat_panel::ChatKind::Social)
                .map(|(_, decay)| decay.shown_rows)
                .unwrap()
        };
        let idle = |app: &mut App| {
            for _ in 0..4 {
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(Duration::from_secs_f32(chat_panel::ROW_HIDE_SECS));
                app.update();
            }
        };
        idle(&mut app);
        assert_eq!(shown(&mut app), 1, "the held line stays");
        show(&mut app, None, 0);
        idle(&mut app);
        assert_eq!(shown(&mut app), 0, "an answered line idles out as before");
    }

    /// A cutscene event without a message or selection frame, such as the
    /// Selbina ferry arrival, lets the log rows idle out while it runs
    /// (docs/ferry-arrival-log-idle-hide-observations-20261221.json).
    #[test]
    fn a_frameless_cutscene_event_does_not_hold_the_log() {
        use std::time::Duration;
        let mut app = chat_app();
        log(&mut app, "We are now docking in Selbina.");
        let cutscene = DialogState {
            event_id: 202,
            mode: 3,
            ..default()
        };
        show(&mut app, Some(cutscene), 0);
        for _ in 0..4 {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(chat_panel::ROW_HIDE_SECS));
            app.update();
        }
        let world = app.world_mut();
        let shown = world
            .query::<(&chat_panel::ChatPanel, &chat_panel::ChatPanelDecay)>()
            .iter(world)
            .find(|(panel, _)| panel.kind == chat_panel::ChatKind::Social)
            .map(|(_, decay)| decay.shown_rows)
            .unwrap();
        assert_eq!(shown, 0, "the line idles out during the cutscene");
    }

    #[test]
    fn pointer_uses_owned_hand_without_installed_art_and_swaps_providers() {
        let mut app = App::new();
        app.init_resource::<HudCursorArt>()
            .add_systems(Update, load_event_query_pointer);
        let pointer = app.world_mut().spawn(EventQueryPointer).id();
        app.update();
        let frames = |app: &mut App| {
            app.world_mut()
                .query::<&EventQueryPointerFrame>()
                .iter(app.world())
                .count()
        };
        let children = |app: &App| {
            app.world()
                .entity(pointer)
                .get::<Children>()
                .map_or(0, |c| c.len())
        };
        assert_eq!(frames(&mut app), 0, "owned loads no retail frames");
        assert_eq!(children(&app), 1);
        app.update();
        assert_eq!(children(&app), 1, "an unchanged selection keeps its hand");
        *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::ClientDat;
        app.update();
        app.update();
        assert_eq!(
            children(&app),
            0,
            "the owned hand is torn down on selection change"
        );
        assert!(app
            .world()
            .entity(pointer)
            .get::<EventQueryPointerProvider>()
            .is_none());
        *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::Owned;
        app.update();
        assert_eq!(children(&app), 1);
    }

    #[test]
    fn every_query_line_and_run_takes_the_tracked_list_face() {
        let mut app = app(true);
        let world = app.world_mut();
        let faces: Vec<(bool, LetterSpacing)> = world
            .query_filtered::<(Has<ProportionalFace>, &LetterSpacing), Or<(
                With<EventQueryTitle>,
                With<EventQueryTitleSpan>,
                With<EventQueryRowText>,
                With<EventQueryRowSpan>,
            )>>()
            .iter(world)
            .map(|(proportional, spacing)| (proportional, *spacing))
            .collect();
        assert_eq!(faces.len(), TITLE_SEGMENTS + QUERY_SLOTS * 4);
        let tracking = LetterSpacing::Px(style::text_size::LIST_ROW_TRACKING_PX);
        assert!(faces.iter().all(|face| *face == (true, tracking)));
    }

    /// Ink widths of the reference's Elite Adventurer and Erudite Moogle prize
    /// lists at 1280x720. Each row also ends inside the row column, clear of
    /// the scrollbar.
    #[test]
    fn prize_rows_predict_the_reference_widths_and_stay_inside_the_frame() {
        for (line, reference) in [
            ("Purchase which? (100 pt.)", 202.0),
            ("Pinch of pungent powder II x 12: 10 pt.", 310.0),
            ("Pinch of pungent powder III x 12: 10 pt.", 316.0),
            ("Copper A.M.A.N. voucher: 30 pt.", 247.0),
        ] {
            let width = kuluu_render_ui::ui_font::list_text_width_px(line, TEXT_PX)
                + style::text_size::LIST_ROW_TRACKING_PX * line.chars().count() as f32;
            assert!(
                (width / reference - 1.0).abs() <= 0.05,
                "{line}: {width} against {reference}"
            );
            assert!(width <= ROW_WIDTH_PX, "{line}: {width}");
        }
    }

    /// The reference's Eschan droplet row ends inside the window, past the row
    /// column.
    #[test]
    fn the_longest_portal_row_ends_inside_the_window() {
        let line = "Teleport using a clump of eschan droplets.";
        let width = kuluu_render_ui::ui_font::list_text_width_px(line, TEXT_PX)
            + style::text_size::LIST_ROW_TRACKING_PX * line.chars().count() as f32;
        assert!(ROW_LEFT_PX + width <= WINDOW_SIZE.x - BORDER_PX, "{width}");
    }

    #[test]
    fn the_selection_window_works_without_the_centred_panel() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<SceneState>()
            .init_resource::<Time>()
            .insert_resource(InputMode::default())
            .add_plugins(BaselineEventDialogPlugin::new(Startup));
        app.update();
        show(&mut app, Some(selection("Where to?", &MENU)), 0);
        assert_eq!(display::<EventQueryWindow>(&mut app), Some(Display::Flex));
        assert_eq!(display::<DialogPanel>(&mut app), None);
        assert!(app.is_plugin_added::<dialog::DialogChoicePointerPlugin>());
        assert!(!app.is_plugin_added::<dialog::DialogPresentationPlugin>());
    }
}
