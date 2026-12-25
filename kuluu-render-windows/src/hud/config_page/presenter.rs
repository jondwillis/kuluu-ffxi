//! Draws the open Config page from its field list.
//!
//! The window stands in the left column under the help bar while the Config
//! categories stay at the right. A bulleted heading starts each section.
//! Choice options are pills in one row, with an underline under the applied
//! option. A slider is a track between its Min and Max marks, filled to its
//! level. The page body is rebuilt only when another page opens; cursor,
//! values and grab state restyle the existing nodes.

use bevy::picking::events::{PointerClick, PointerPress};
use bevy::prelude::*;
use bevy::text::LetterSpacing;
use ffxi_dat::MenuTextTable;

use super::list_presenter::spawn_title;
use super::ConfigFieldValuesExt;
use super::ConfigPageIdExt;
use super::{
    open_field_page, open_page, ChoiceOption, ConfigControl, ConfigField, ConfigFieldValues,
    ConfigPageCursors, ConfigPageHelp, ConfigPageId, DisabledConfigRows, LabelPlacement, LabelTint,
    PillSize,
};
use crate::hud::chrome::menu_frame;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_cell_art::{self, MenuCellCursor};
use crate::hud::style::{self, space, text_size, theme, Length};
use crate::hud::typography::MenuLabelFace;
use kuluu_render_ui::input_mode::InputMode;

/// Width of the page window. The reference window spans a little more than a
/// quarter of a 1280 px frame.
const PAGE_WIDTH: Length = Length::points(360.0);
/// Room from the window's left edge to a section bullet.
const HEADING_INDENT: Length = space::MARGIN.plus(MARK_GAP);
/// Room from the window's left edge to a label on its own line.
const SUBLABEL_INDENT: Length = space::MARGIN.times(3.0);
/// Room from the window's left edge to controls.
const CONTROL_INDENT: Length = space::MARGIN.times(5.0);
/// Sections the reference sets apart from the one above by
/// [`space::SECTION_GAP`]; its other sections follow on the row pitch
/// (artifacts/implement-084c-w115/config_global_ref.png).
const SPACED_SECTIONS: &[(ConfigPageId, &str)] = &[(ConfigPageId::Global, "Auto-Disconnect")];
/// How far a label beside a section heading sits below it.
const BESIDE_LABEL_DROP: Length = space::MARGIN.times(0.5);
/// Extra room between the title strip and the first row of a page.
const TITLE_GAP: Length = space::MARGIN.times(0.5);
/// Pages the reference starts close under the title strip, without [`TITLE_GAP`]
/// (artifacts/implement-084c-w87/configpage_ref.png).
const CLOSE_TITLE_PAGES: &[ConfigPageId] = &[ConfigPageId::Gameplay];
/// Room the page rows keep clear of the window's right edge.
const PAGE_RIGHT_PADDING: Length = MARK_GAP.times(2.0);
const BULLET_SIZE: Length = Length::points(7.0);
const ROW_GAP: Length = Length::points(2.0);
const HAIRLINE: Length = Length::points(1.0);
const MARK_GAP: Length = Length::points(4.0);
const LABEL_INSET: Length = Length::points(6.0);
const LABEL_SIZE: Length = Length::points(12.0);
const PILL_WIDTH: Length = Length::points(84.0);
/// Rows of three or more options draw narrower pills on a tighter stride.
const ROW3_PILL_WIDTH: Length = Length::points(62.0);
const ROW3_PILL_GAP: Length = Length::points(33.0);
/// Labels longer than this draw smaller, so a long option such as "Display
/// Name Only" keeps its row inside the window, as in the reference.
const LONG_LABEL_CHARS: usize = 12;
const SMALL_LABEL_SIZE: Length = Length::points(9.0);
/// The reference keeps short pages at this height, blank below the rows.
const PAGE_MIN_HEIGHT: Length = Length::points(248.0);
const NARROW_PILL_WIDTH: Length = Length::points(28.0);
const NARROW_PILL_GAP: Length = space::MARGIN.times(0.75);
const DOT_SIZE: Length = Length::points(13.0);
/// Eight dots fit the window width (Windows > Shared, Window Type).
const DOT_GAP: Length = Length::points(19.0);
const PILL_HEIGHT: Length = Length::points(13.0);
const PILL_GAP: Length = Length::points(28.0);
const UNDERLINE_HEIGHT: Length = Length::points(2.0);
const SLIDER_WIDTH: Length = Length::points(200.0);
const SLIDER_HEIGHT: Length = Length::points(12.0);
const SLIDER_KNOB: Length = Length::points(5.0);
/// Width of the cell left of a slider: the Min mark or a gamma letter.
const SLIDER_MARK_WIDTH: Length = Length::points(24.0);

const PILL_FILL: Color = Color::srgb_u8(102, 110, 168);
/// The reference fills the pill under the cursor orange.
const PILL_FOCUS_FILL: Color = Color::srgb_u8(204, 107, 36);
/// A disabled option keeps the pill's blue hue at about half brightness with
/// grey text; under the cursor it turns dark orange. Measured on the greyed
/// Compact and the dimmed Term Filter row
/// (docs/config-misc4-term-filter-dim-observations-20261220.json).
const DISABLED_FILL: Color = Color::srgb_u8(51, 56, 78);
const DISABLED_TEXT: Color = Color::srgb_u8(150, 150, 178);
const DISABLED_FOCUS_FILL: Color = Color::srgb_u8(44, 29, 17);
const DISABLED_FOCUS_TEXT: Color = Color::srgb_u8(94, 60, 30);
const PILL_EDGE: Color = Color::srgb_u8(41, 46, 87);
const UNDERLINE: Color = Color::srgb_u8(219, 26, 41);
const TRACK_FILL: Color = Color::srgb_u8(51, 59, 107);
const LEVEL_FILL: Color = Color::srgb_u8(168, 201, 255);
const KNOB_FILL: Color = Color::srgb_u8(143, 158, 71);
const BULLET_FILL: Color = Color::srgb_u8(149, 179, 90);
const BULLET_EDGE: Color = Color::srgb_u8(86, 99, 49);

/// Text of the install's menu help table. Empty until the host loads it, and
/// on clients whose entry indices are unobserved; the help line is then blank.
#[derive(Resource, Default)]
pub struct ConfigPageText {
    pub help: MenuTextTable,
}

/// Restyles the page after the host wrote values and cursors this frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConfigPagePresenterSet;

/// Spawns the page window in `spawn_schedule` and keeps it current. The
/// window is an `InGameEntity`, so session cleanup removes it.
pub struct ConfigPagePresenterPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl ConfigPagePresenterPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for ConfigPagePresenterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConfigFieldValues>()
            .init_resource::<ConfigPageCursors>()
            .init_resource::<DisabledConfigRows>()
            .init_resource::<ConfigPageHelp>()
            .init_resource::<ConfigPageText>()
            .init_resource::<crate::hud::menu::DynamicMenu>()
            .configure_sets(
                Update,
                ConfigPagePresenterSet.before(crate::hud::menu_help_bar::MenuHelpContentSet),
            )
            .add_message::<ConfigPagePointer>()
            .add_message::<PointerPress>()
            .add_message::<PointerClick>()
            .add_systems(Update, report_config_pointer.in_set(ConfigPagePointerSet))
            .add_plugins(super::ListPagePresenterPlugin::new(self.spawn_schedule))
            .add_systems(self.spawn_schedule, spawn_config_page)
            .add_systems(
                Update,
                (
                    rebuild_config_page,
                    style_config_page,
                    super::keyboard_preview::show_keyboard_preview,
                    style_slider_values,
                    publish_config_help,
                    super::key_assign::present_systems(),
                )
                    .chain()
                    .in_set(ConfigPagePresenterSet),
            );
        super::key_assign::add_systems(app, self.spawn_schedule);
        app.world_mut()
            .resource_mut::<crate::hud::menu::DynamicMenu>()
            .config_pages = true;
    }
}

#[derive(Component)]
pub struct ConfigPageWindow;

/// A slider's knobs and track, the part a pointer grabs.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigSliderTrack {
    pub field: usize,
}

/// What a pointer did to the open page. The host applies it to the page
/// cursor, as it does a key.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigPagePointer {
    /// A completed click on a choice pill.
    Choose { field: usize, option: usize },
    /// A press on a slider track. The reference grabs the slider and keeps
    /// its level.
    Grab { field: usize },
}

/// The system that reads the pointer. A host that consumes
/// [`ConfigPagePointer`] runs after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConfigPagePointerSet;

fn report_config_pointer(
    mode: Res<InputMode>,
    choices: Query<&ConfigOptionCell>,
    tracks: Query<&ConfigSliderTrack>,
    parents: Query<&ChildOf>,
    mut presses: MessageReader<PointerPress>,
    mut clicks: MessageReader<PointerClick>,
    mut out: MessageWriter<ConfigPagePointer>,
) {
    let grabbed = crate::hud::primary_pressed_rows(&mut presses, &tracks, &parents);
    let chosen = crate::hud::primary_clicked_rows(&mut clicks, &choices, &parents);
    if open_field_page(&mode).is_none() {
        return;
    }
    for track in grabbed {
        out.write(ConfigPagePointer::Grab { field: track.field });
    }
    for cell in chosen {
        out.write(ConfigPagePointer::Choose {
            field: cell.field,
            option: cell.option,
        });
    }
}

/// The window body, with the page it was built for.
#[derive(Component, Default)]
struct ConfigPageBody(Option<ConfigPageId>);

#[derive(Component)]
struct ConfigPageTitle;

/// A choice pill.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigOptionCell {
    pub field: usize,
    pub option: usize,
}

/// The label inside a choice pill.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigOptionLabel {
    pub field: usize,
    pub option: usize,
}

#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigOptionUnderline {
    pub field: usize,
    pub option: usize,
}

/// The cell left of a slider track. The pointer hangs from it.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigSliderMark {
    pub field: usize,
}

/// A slider's level as a number, on sliders with value text.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigSliderValue {
    pub field: usize,
}

/// The filled part of a slider track.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigSliderFill {
    pub field: usize,
}

fn spawn_config_page(mut commands: Commands) {
    let (mut node, background, border) = menu_frame();
    node.width = PAGE_WIDTH.val();
    node.min_height = PAGE_MIN_HEIGHT.val();
    node.display = Display::None;
    node.padding = UiRect::axes(Val::ZERO, ROW_GAP.val());
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ConfigPageWindow,
            HudPlace::at(HudRegion::LeftStack),
            crate::hud::item_screen::CoversCompassClock,
            GlobalZIndex(style::WINDOW_Z),
            node,
            background,
            border,
        ))
        .with_children(|window| {
            spawn_title(window, ConfigPageTitle);
            window.spawn((
                ConfigPageBody::default(),
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: ROW_GAP.val(),
                    padding: UiRect::right(PAGE_RIGHT_PADDING.val()),
                    ..default()
                },
            ));
            super::keyboard_preview::spawn(window);
        });
}

/// A form label. The reference draws these in the slanted menu lettering, spaced wide.
fn label(text: &str, color: Color) -> impl Bundle {
    (
        sized_label(text, color, LABEL_SIZE),
        LetterSpacing::Px(text_size::FORM_TRACKING_PX),
    )
}

fn sized_label(text: &str, color: Color, size: Length) -> impl Bundle {
    (
        Text::new(text),
        style::text_font(size),
        MenuLabelFace,
        TextColor(color),
        style::text_outline(),
        TextLayout::no_wrap(),
        bevy::picking::Pickable::IGNORE,
    )
}

/// A row whose content starts at the control column.
fn control_row() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        padding: UiRect::left(CONTROL_INDENT.val()),
        ..default()
    }
}

fn spawn_bullet(row: &mut ChildSpawnerCommands) {
    row.spawn((
        Node {
            width: BULLET_SIZE.val(),
            height: BULLET_SIZE.val(),
            border: UiRect::all(HAIRLINE.val()),
            border_radius: BorderRadius::all(Val::Percent(50.0)),
            margin: UiRect::right(MARK_GAP.val()),
            flex_shrink: 0.0,
            ..default()
        },
        BackgroundColor(BULLET_FILL),
        BorderColor::all(BULLET_EDGE),
        bevy::picking::Pickable::IGNORE,
    ));
}

fn tint(tint: LabelTint) -> Color {
    match tint {
        LabelTint::Red => theme::DANGER,
        LabelTint::Green => theme::GOOD,
        LabelTint::Blue => Color::srgb_u8(102, 115, 255),
    }
}

fn spawn_page(body: &mut ChildSpawnerCommands, page: ConfigPageId) {
    let mut index = 0;
    for section in page.page().sections {
        let first = section.fields.first();
        let gap = if SPACED_SECTIONS.contains(&(page, section.heading)) {
            space::SECTION_GAP.val()
        } else {
            Val::ZERO
        };
        // A label beside the heading sits lower than it, so the two read as group and label.
        // The line keeps that drop as room under itself.
        let beside_drop =
            if first.is_some_and(|field| field.placement == LabelPlacement::BesideHeading) {
                BESIDE_LABEL_DROP.val()
            } else {
                Val::ZERO
            };
        body.spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            padding: UiRect::left(HEADING_INDENT.val()),
            margin: UiRect {
                top: gap,
                bottom: beside_drop,
                ..default()
            },
            ..default()
        })
        .with_children(|row| {
            spawn_bullet(row);
            let heading = match first {
                Some(field) if field.placement == LabelPlacement::AfterHeading => {
                    format!("{} : {}", section.heading, field.label)
                }
                _ => section.heading.to_string(),
            };
            let mut heading_node = Node::default();
            if first.is_some_and(|field| field.placement == LabelPlacement::BesideHeading) {
                // The label then starts at the control column.
                heading_node.width = (CONTROL_INDENT.plus(-HEADING_INDENT.plus(BULLET_SIZE)))
                    .plus(Length::points(-4.0))
                    .val();
            }
            row.spawn((heading_node, label(&heading, theme::TEXT)));
            if let Some(field) =
                first.filter(|field| field.placement == LabelPlacement::BesideHeading)
            {
                row.spawn((
                    Node {
                        top: beside_drop,
                        ..default()
                    },
                    label(field.label, theme::TEXT),
                ));
            }
        });
        for field in section.fields {
            spawn_field(body, index, field);
            index += 1;
        }
    }
}

fn spawn_field(body: &mut ChildSpawnerCommands, index: usize, field: &ConfigField) {
    if field.placement == LabelPlacement::OwnLine {
        body.spawn(Node {
            padding: UiRect::left(SUBLABEL_INDENT.val()),
            ..control_row()
        })
        .with_children(|row| {
            row.spawn(label(field.label, theme::TEXT));
            if matches!(field.control, ConfigControl::Slider(s) if s.value_text) {
                row.spawn((
                    ConfigSliderValue { field: index },
                    Node {
                        margin: UiRect::left(PILL_GAP.val()),
                        ..default()
                    },
                    label("", theme::TEXT),
                ));
            }
        });
    }
    match field.control {
        ConfigControl::Choice { options, size, .. } => {
            spawn_pills(body, index, field, options, size, true);
        }
        ConfigControl::Actions(options) => {
            spawn_pills(body, index, field, options, PillSize::Wide, false);
        }
        ConfigControl::Slider(slider) => {
            body.spawn(Node {
                padding: UiRect::left(CONTROL_INDENT.plus(-SLIDER_MARK_WIDTH).val()),
                column_gap: ROW_GAP.val(),
                ..control_row()
            })
            .with_children(|row| {
                let (mark, color) = match (slider.end_marks, slider.label_tint) {
                    (_, Some(t)) => (field.label, tint(t)),
                    (true, None) => ("Min", theme::TEXT),
                    (false, None) => ("", theme::TEXT),
                };
                row.spawn((
                    ConfigSliderMark { field: index },
                    MenuCellCursor::Hidden,
                    Node {
                        width: SLIDER_MARK_WIDTH.val(),
                        border: UiRect::all(HAIRLINE.val()),
                        justify_content: JustifyContent::FlexEnd,
                        ..default()
                    },
                ))
                .with_children(|cell| {
                    menu_cell_art::spawn_pointer_anchor(cell);
                    cell.spawn(label(mark, color));
                });
                spawn_track(row, index);
                if slider.end_marks {
                    row.spawn(label("Max", theme::TEXT));
                }
                if slider.level_labels.is_some() {
                    row.spawn((ConfigSliderValue { field: index }, label("", theme::TEXT)));
                }
            });
        }
    }
}

/// A row of option pills. Choice rows carry an underline under each pill for
/// the applied option; action rows hold no value and have none.
fn spawn_pills(
    body: &mut ChildSpawnerCommands,
    index: usize,
    field: &ConfigField,
    options: &[ChoiceOption],
    size: PillSize,
    underlined: bool,
) {
    let (width, height, gap) = match size {
        PillSize::Wide if options.len() >= 3 => (ROW3_PILL_WIDTH, PILL_HEIGHT, ROW3_PILL_GAP),
        PillSize::Wide => (PILL_WIDTH, PILL_HEIGHT, PILL_GAP),
        PillSize::Narrow => (NARROW_PILL_WIDTH, PILL_HEIGHT, NARROW_PILL_GAP),
        PillSize::Dot => (DOT_SIZE, DOT_SIZE, DOT_GAP),
    };
    let at_control = field.placement == LabelPlacement::AtControl;
    let mut outer = control_row();
    if at_control {
        outer.padding = UiRect::left(HEADING_INDENT.val());
    }
    body.spawn(outer).with_children(|outer| {
        if at_control {
            // The label ends where the options start, at the control column.
            outer
                .spawn((
                    Node {
                        width: CONTROL_INDENT.plus(-HEADING_INDENT).val(),
                        padding: UiRect::right(MARK_GAP.val()),
                        justify_content: JustifyContent::FlexEnd,
                        flex_shrink: 0.0,
                        ..default()
                    },
                    bevy::picking::Pickable::IGNORE,
                ))
                .with_child(label(field.label, theme::TEXT));
        }
        let mut pills = Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: gap.val(),
            ..default()
        };
        if size == PillSize::Wide && options.len() >= 3 {
            // A fixed row width: a grown pill takes space from the gaps, so
            // the last pill keeps its place.
            let count = options.len() as f32;
            pills.width = ROW3_PILL_WIDTH
                .times(count)
                .plus(ROW3_PILL_GAP.times(count - 1.0))
                .val();
            pills.justify_content = JustifyContent::SpaceBetween;
            pills.column_gap = HAIRLINE.val();
        }
        outer.spawn(pills).with_children(|row| {
            spawn_pill_cells(row, index, options, size, (width, height), underlined);
        });
    });
}

/// The pills of one row. A wide pill grows past its width to fit a long
/// label; the underline spans the pill.
fn spawn_pill_cells(
    row: &mut ChildSpawnerCommands,
    index: usize,
    options: &[ChoiceOption],
    size: PillSize,
    (width, height): (Length, Length),
    underlined: bool,
) {
    let wide = size == PillSize::Wide;
    for (option, choice) in options.iter().enumerate() {
        row.spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: HAIRLINE.val(),
            ..default()
        })
        .with_children(|column| {
            column
                .spawn((
                    ConfigOptionCell {
                        field: index,
                        option,
                    },
                    MenuCellCursor::Hidden,
                    Node {
                        min_width: width.val(),
                        height: height.val(),
                        border: UiRect::all(HAIRLINE.val()),
                        border_radius: BorderRadius::all(Val::Percent(50.0)),
                        padding: if wide {
                            UiRect::horizontal(LABEL_INSET.val())
                        } else {
                            UiRect::ZERO
                        },
                        justify_content: if wide {
                            JustifyContent::FlexStart
                        } else {
                            JustifyContent::Center
                        },
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(PILL_FILL),
                    BorderColor::all(PILL_EDGE),
                ))
                .with_children(|pill| {
                    menu_cell_art::spawn_pointer_anchor(pill);
                    let color = if choice.greyed {
                        DISABLED_TEXT
                    } else {
                        theme::TEXT
                    };
                    let size = if choice.label.chars().count() > LONG_LABEL_CHARS {
                        SMALL_LABEL_SIZE
                    } else {
                        LABEL_SIZE
                    };
                    pill.spawn((
                        ConfigOptionLabel {
                            field: index,
                            option,
                        },
                        sized_label(choice.label, color, size),
                    ));
                });
            if underlined {
                column.spawn((
                    ConfigOptionUnderline {
                        field: index,
                        option,
                    },
                    Node {
                        width: Val::Percent(100.0),
                        height: UNDERLINE_HEIGHT.val(),
                        ..default()
                    },
                    BackgroundColor(UNDERLINE),
                    Visibility::Hidden,
                ));
            }
        });
    }
}

fn spawn_track(row: &mut ChildSpawnerCommands, field: usize) {
    let knob = || {
        (
            Node {
                width: SLIDER_KNOB.val(),
                height: SLIDER_HEIGHT.val(),
                flex_shrink: 0.0,
                border_radius: BorderRadius::all(ROW_GAP.val()),
                ..default()
            },
            BackgroundColor(KNOB_FILL),
        )
    };
    row.spawn((
        ConfigSliderTrack { field },
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            ..default()
        },
    ))
    .with_children(|track| {
        track.spawn(knob());
        track
            .spawn((
                Node {
                    width: SLIDER_WIDTH.val(),
                    height: SLIDER_HEIGHT.plus(Length::points(-2.0)).val(),
                    ..default()
                },
                BackgroundColor(TRACK_FILL),
            ))
            .with_child((
                ConfigSliderFill { field },
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..default()
                },
                BackgroundColor(LEVEL_FILL),
            ));
        track.spawn(knob());
    });
}

fn rebuild_config_page(
    mut commands: Commands,
    mode: Res<InputMode>,
    key_assign: Res<super::KeyAssignView>,
    mut window: Query<&mut Node, With<ConfigPageWindow>>,
    mut body: Query<(Entity, &mut ConfigPageBody, &mut Node), Without<ConfigPageWindow>>,
    mut title: Query<&mut Text, With<ConfigPageTitle>>,
) {
    let open = open_field_page(&mode);
    if let Ok(mut node) = window.single_mut() {
        // A Key Assignment list takes the page's place.
        let want = if open.is_some() && key_assign.list().is_none() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    let Some(page) = open else {
        return;
    };
    let Ok((entity, mut built, mut body_node)) = body.single_mut() else {
        return;
    };
    if built.0 == Some(page) {
        return;
    }
    built.0 = Some(page);
    body_node.padding.top = if CLOSE_TITLE_PAGES.contains(&page) {
        Val::ZERO
    } else {
        TITLE_GAP.val()
    };
    commands.entity(entity).despawn_children();
    commands
        .entity(entity)
        .with_children(|body| spawn_page(body, page));
    if let Ok(mut text) = title.single_mut() {
        text.0 = page.page().title.to_string();
    }
}

fn style_config_page(
    mode: Res<InputMode>,
    values: Res<ConfigFieldValues>,
    cursors: Res<ConfigPageCursors>,
    disabled_rows: Res<DisabledConfigRows>,
    key_assign: Res<super::KeyAssignView>,
    mut options: Query<(&ConfigOptionCell, &mut MenuCellCursor, &mut BackgroundColor)>,
    mut labels: Query<(&ConfigOptionLabel, &mut TextColor)>,
    mut marks: Query<(&ConfigSliderMark, &mut MenuCellCursor), Without<ConfigOptionCell>>,
    mut underlines: Query<(&ConfigOptionUnderline, &mut Visibility)>,
    mut fills: Query<(&ConfigSliderFill, &mut Node)>,
) {
    let Some(page) = open_field_page(&mode) else {
        // A closed page leaves the one pointer to the other windows.
        for (_, mut pointer, _) in &mut options {
            pointer.set_if_neq(MenuCellCursor::Hidden);
        }
        for (_, mut pointer) in &mut marks {
            pointer.set_if_neq(MenuCellCursor::Hidden);
        }
        return;
    };
    let cursor = cursors.get(page);
    // A Key Assignment window holds the pointer; the opening button keeps
    // its highlight under the Default prompt.
    let pointed = !key_assign.is_open();
    let fields: Vec<&ConfigField> = page.page().fields().collect();
    for (cell, mut pointer, mut fill) in &mut options {
        let here = cell.field == cursor.field && cell.option == cursor.option;
        let want = if here && pointed {
            MenuCellCursor::Side
        } else {
            MenuCellCursor::Hidden
        };
        if *pointer != want {
            *pointer = want;
        }
        let want_fill = match (here, option_disabled(&fields, &disabled_rows, cell)) {
            (true, true) => DISABLED_FOCUS_FILL,
            (true, false) => PILL_FOCUS_FILL,
            (false, true) => DISABLED_FILL,
            (false, false) => PILL_FILL,
        };
        if fill.0 != want_fill {
            fill.0 = want_fill;
        }
    }
    for (label, mut color) in &mut labels {
        let cell = ConfigOptionCell {
            field: label.field,
            option: label.option,
        };
        let here = cell.field == cursor.field && cell.option == cursor.option;
        let want = match (here, option_disabled(&fields, &disabled_rows, &cell)) {
            (true, true) => DISABLED_FOCUS_TEXT,
            (false, true) => DISABLED_TEXT,
            (_, false) => theme::TEXT,
        };
        if color.0 != want {
            color.0 = want;
        }
    }
    for (mark, mut pointer) in &mut marks {
        // The reference hides the pointer while a slider is grabbed.
        let want = if mark.field == cursor.field && !cursor.grabbed && pointed {
            MenuCellCursor::Side
        } else {
            MenuCellCursor::Hidden
        };
        if *pointer != want {
            *pointer = want;
        }
    }
    for (line, mut visibility) in &mut underlines {
        let applied = fields
            .get(line.field)
            .is_some_and(|field| match field.control {
                ConfigControl::Choice { options, .. } => options
                    .get(line.option)
                    .is_some_and(|option| values.get(field.key) == option.value),
                ConfigControl::Slider(_) | ConfigControl::Actions(_) => false,
            });
        let want = if applied {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    for (fill, mut node) in &mut fills {
        let Some(field) = fields.get(fill.field) else {
            continue;
        };
        let ConfigControl::Slider(slider) = field.control else {
            continue;
        };
        let level = values.get(field.key).clamp(slider.min, slider.max);
        let span = (slider.max - slider.min).max(1);
        let want = Val::Percent(f32::from(level - slider.min) * 100.0 / f32::from(span));
        if node.width != want {
            node.width = want;
        }
    }
}

/// A greyed option, or any option of a row its owner disabled for now.
fn option_disabled(
    fields: &[&ConfigField],
    disabled_rows: &DisabledConfigRows,
    cell: &ConfigOptionCell,
) -> bool {
    let Some(field) = fields.get(cell.field) else {
        return false;
    };
    disabled_rows.contains(field.key)
        || field
            .control
            .options()
            .and_then(|options| options.get(cell.option))
            .is_some_and(|option| option.greyed)
}

fn style_slider_values(
    mode: Res<InputMode>,
    values: Res<ConfigFieldValues>,
    mut texts: Query<(&ConfigSliderValue, &mut Text)>,
) {
    let Some(page) = open_page(&mode) else {
        return;
    };
    for (value, mut text) in &mut texts {
        let Some(field) = page.page().field(value.field) else {
            continue;
        };
        let level = values.get(field.key);
        let labels = match field.control {
            ConfigControl::Slider(slider) => slider.level_labels,
            _ => None,
        };
        let want = match labels {
            Some(labels) => labels
                .get(usize::from(level))
                .copied()
                .unwrap_or_default()
                .to_string(),
            None => level.to_string(),
        };
        if text.0 != want {
            text.0 = want;
        }
    }
}

fn publish_config_help(
    mode: Res<InputMode>,
    cursors: Res<ConfigPageCursors>,
    text: Res<ConfigPageText>,
    mut help: ResMut<ConfigPageHelp>,
) {
    if open_page(&mode).is_some_and(|page| page.list().is_some()) {
        // The list page's presenter owns the help line.
        return;
    }
    let want = open_field_page(&mode).map(|page| {
        let hint = cursors
            .get(page)
            .help(page.page())
            .and_then(|entry| text.help.get(entry.0))
            .unwrap_or_default()
            .to_string();
        (page.page().category.to_string(), hint)
    });
    if help.0 != want {
        help.0 = want;
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ConfigKey, PageKey, PageOutcome};
    use super::*;
    use crate::hud::typography::MenuLabelFace;
    use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(ConfigPagePresenterPlugin::new(Startup));
        let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
        stack.push(MenuKind::ConfigPage(ConfigPageId::Gameplay));
        app.insert_resource(InputMode::Menu(stack));
        app.world_mut().resource_mut::<ConfigPageText>().help =
            MenuTextTable::from_entries((0..1000).map(|i| format!("help {i}")).collect());
        app.update();
        app.update();
        app
    }

    fn texts(app: &mut App) -> Vec<String> {
        let mut query = app.world_mut().query::<&Text>();
        query.iter(app.world()).map(|t| t.0.clone()).collect()
    }

    fn underlined(app: &mut App) -> Vec<(usize, usize)> {
        let mut query = app
            .world_mut()
            .query::<(&ConfigOptionUnderline, &Visibility)>();
        let mut out: Vec<_> = query
            .iter(app.world())
            .filter(|(_, v)| **v == Visibility::Inherited)
            .map(|(u, _)| (u.field, u.option))
            .collect();
        out.sort();
        out
    }

    #[test]
    fn form_page_labels_take_the_menu_face() {
        let mut app = app();
        let world = app.world_mut();
        let mut texts = world.query::<(&Text, Has<MenuLabelFace>)>();
        for want in ["Game Settings", "Sound Effects Volume", "Max", "Type 1"] {
            assert!(
                texts
                    .iter(world)
                    .any(|(text, menu_face)| text.0 == want && menu_face),
                "{want}"
            );
        }
    }

    /// The node that holds the text node reading `want`.
    fn row_of(app: &mut App, want: &str) -> Node {
        let world = app.world_mut();
        let mut texts = world.query::<(&Text, &ChildOf)>();
        let parent = texts
            .iter(world)
            .find_map(|(text, child)| (text.0 == want).then(|| child.parent()))
            .unwrap_or_else(|| panic!("{want} is drawn"));
        world.get::<Node>(parent).unwrap().clone()
    }

    /// The reference sets "Sound Effects Volume" 8 px under its group title "Sound", so the two
    /// read as group and label (artifacts/implement-084c-w87/configpage_ref.png).
    #[test]
    fn a_label_beside_a_heading_sits_below_it() {
        use crate::hud::style::{points_of, space};
        let mut app = app();
        let world = app.world_mut();
        let mut texts = world.query::<(&Text, &Node, &ChildOf)>();
        let mut find = |want: &str| {
            texts
                .iter(world)
                .find(|(text, ..)| text.0 == want)
                .map(|(_, node, child)| (node.top, child.parent()))
                .unwrap_or_else(|| panic!("{want} is drawn"))
        };
        let (title_top, title_row) = find("Sound");
        let (label_top, label_row) = find("Sound Effects Volume");
        assert_eq!(title_row, label_row);
        assert_eq!(title_top, Val::Auto);
        assert_eq!(label_top, space::MARGIN.times(0.5).val());
        let ratio = points_of(label_top).unwrap() / 8.0;
        assert!((0.9..=1.1).contains(&ratio), "label drop: {ratio}");
        assert_eq!(
            world.get::<Node>(title_row).unwrap().margin.bottom,
            label_top
        );
    }

    /// Indents and the gap above the second section follow the reference Global page
    /// (artifacts/implement-084c-w115/config_global_ref.png): from the window's edge, headings
    /// start about one margin and a bullet in, their labels three margins and the options five.
    #[test]
    fn a_form_page_indents_and_spaces_its_sections_as_the_reference_does() {
        use crate::hud::style::space;
        let mut app = app();
        let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
        stack.push(MenuKind::ConfigPage(ConfigPageId::Global));
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        app.update();

        let first = row_of(&mut app, "Language Filter");
        let second = row_of(&mut app, "Auto-Disconnect");
        let label = row_of(&mut app, "Chat Language Filter");
        let heading_indent = space::MARGIN.plus(Length::points(4.0)).val();
        assert_eq!(first.padding.left, heading_indent);
        assert_eq!(second.padding.left, heading_indent);
        assert_eq!(label.padding.left, space::MARGIN.times(3.0).val());
        assert_eq!(first.margin.top, Val::ZERO);
        assert_eq!(second.margin.top, space::MARGIN.val());

        let world = app.world_mut();
        let pill_rows = world
            .query::<&Node>()
            .iter(world)
            .filter(|node| node.padding.left == space::MARGIN.times(5.0).val())
            .count();
        assert_eq!(pill_rows, 2);
    }

    /// The reference leaves 28 px from the title's centre to the first section heading's on every
    /// form page, and its seven idle-time pills span 272 px
    /// (artifacts/implement-084c-w115/config_global_ref.png, windows_w1_ref.png). Without the room
    /// above the page body the gap laid out at 21.5 px on Global and 20 px on Window 1.
    #[test]
    fn a_form_page_leaves_the_title_room_and_spreads_its_idle_pills() {
        use crate::hud::style::points_of;
        const UNPADDED_GAPS_PX: [f32; 2] = [21.5, 20.0];
        let mut app = app();
        let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
        stack.push(MenuKind::ConfigPage(ConfigPageId::Global));
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        app.update();
        let world = app.world_mut();

        let top = world
            .query_filtered::<&Node, With<ConfigPageBody>>()
            .single(world)
            .unwrap()
            .padding
            .top;
        let top = points_of(top).unwrap_or(0.0);
        for unpadded in UNPADDED_GAPS_PX {
            let ratio = (unpadded + top) / 28.0;
            assert!((0.9..=1.1).contains(&ratio), "title gap: {ratio}");
        }

        // The second Global field is the seven idle times.
        let cells: Vec<(Entity, Val)> = world
            .query::<(Entity, &ConfigOptionCell, &Node)>()
            .iter(world)
            .filter(|(_, cell, _)| cell.field == 1)
            .map(|(entity, _, node)| (entity, node.min_width))
            .collect();
        assert_eq!(cells.len(), 7);
        let column = world.get::<ChildOf>(cells[0].0).unwrap().parent();
        let row = world.get::<ChildOf>(column).unwrap().parent();
        let gap = points_of(world.get::<Node>(row).unwrap().column_gap).unwrap();
        let width = points_of(cells[0].1).unwrap();
        let ratio = (7.0 * width + 6.0 * gap) / 272.0;
        assert!((0.9..=1.1).contains(&ratio), "pill span: {ratio}");
    }

    /// The reference sets the Gameplay page's first heading 19 px below its title's centre, not
    /// the 28 of the other form pages (artifacts/implement-084c-w87/configpage_ref.png). Kuluu
    /// measured 28 with the room above the page body (artifacts/implement-084c-w449/gameplay.png).
    #[test]
    fn the_gameplay_page_starts_close_under_its_title() {
        use crate::hud::style::points_of;
        const PADDED_GAP_PX: f32 = 28.0;
        let mut app = app();
        let body_top = |app: &mut App| {
            let world = app.world_mut();
            let top = world
                .query_filtered::<&Node, With<ConfigPageBody>>()
                .single(world)
                .unwrap()
                .padding
                .top;
            points_of(top).unwrap_or(0.0)
        };
        let gameplay = body_top(&mut app);
        let gap = PADDED_GAP_PX - points_of(TITLE_GAP.val()).unwrap() + gameplay;
        assert!((17.0..=21.0).contains(&gap), "title gap: {gap}");

        // A page opened after it takes the room back.
        for page in [
            ConfigPageId::Global,
            ConfigPageId::Gameplay,
            ConfigPageId::Global,
        ] {
            let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
            stack.push(MenuKind::ConfigPage(page));
            app.insert_resource(InputMode::Menu(stack));
            app.update();
        }
        assert_eq!(body_top(&mut app), points_of(TITLE_GAP.val()).unwrap());
    }

    #[test]
    fn a_form_page_title_takes_the_list_page_title_face() {
        let mut app = app();
        let world = app.world_mut();
        let mut faces = world.query_filtered::<Has<MenuLabelFace>, With<ConfigPageTitle>>();
        assert!(faces.single(world).unwrap());
    }

    #[test]
    fn the_gameplay_page_draws_every_field_from_its_list() {
        let mut app = app();
        let shown = texts(&mut app);
        for want in [
            "Game Settings",
            "Controls : Auto-target during battle",
            "Sound",
            "Sound Effects Volume",
            "Music Volume",
            "Gamma Adjustment",
            "Inventory",
            "Sort",
            "Type",
            "Type 1",
            "Type 2",
            "Min",
            "Max",
        ] {
            assert!(shown.iter().any(|t| t == want), "{want} missing: {shown:?}");
        }
        let mut cells = app.world_mut().query::<&ConfigOptionCell>();
        assert_eq!(
            cells.iter(app.world()).count(),
            6,
            "three choice rows of two"
        );
        let mut fills = app.world_mut().query::<&ConfigSliderFill>();
        assert_eq!(
            fills.iter(app.world()).count(),
            5,
            "two volumes, three gamma"
        );
        assert_eq!(underlined(&mut app), [(0, 0), (6, 1), (7, 0)]);
        assert_eq!(
            app.world().resource::<ConfigPageHelp>().0,
            Some(("Gameplay".into(), "help 155".into()))
        );
    }

    #[test]
    fn edits_round_trip_through_the_values_into_each_widget() {
        let mut app = app();
        // Choice: move to OFF and confirm.
        let outcome = {
            let world = app.world_mut();
            let values = world.resource::<ConfigFieldValues>().clone();
            let mut cursors = world.resource_mut::<ConfigPageCursors>();
            let cursor = cursors.get_mut(ConfigPageId::Gameplay);
            cursor.press(&super::super::pages::GAMEPLAY, &values, PageKey::Right);
            cursor.press(&super::super::pages::GAMEPLAY, &values, PageKey::Confirm)
        };
        let PageOutcome::Edit(edit) = outcome else {
            panic!("{outcome:?}");
        };
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(edit.key, edit.value);
        // Slider: half the music volume.
        app.world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(ConfigKey::MUSIC_VOLUME, 50);
        app.update();
        assert_eq!(underlined(&mut app), [(0, 1), (6, 1), (7, 0)]);
        assert_eq!(
            app.world().resource::<ConfigPageHelp>().0,
            Some(("Gameplay".into(), "help 156".into()))
        );
        let mut fills = app.world_mut().query::<(&ConfigSliderFill, &Node)>();
        let music = fills
            .iter(app.world())
            .find(|(f, _)| f.field == 2)
            .map(|(_, n)| n.width);
        assert_eq!(music, Some(Val::Percent(50.0)));
        let mut cells = app
            .world_mut()
            .query::<(&ConfigOptionCell, &MenuCellCursor)>();
        let pointed: Vec<_> = cells
            .iter(app.world())
            .filter(|(_, c)| **c == MenuCellCursor::Side)
            .map(|(c, _)| (c.field, c.option))
            .collect();
        assert_eq!(pointed, [(0, 1)]);
        let mut fills = app
            .world_mut()
            .query::<(&ConfigOptionCell, &BackgroundColor)>();
        let focused: Vec<_> = fills
            .iter(app.world())
            .filter(|(_, fill)| fill.0 == PILL_FOCUS_FILL)
            .map(|(c, _)| (c.field, c.option))
            .collect();
        assert_eq!(focused, [(0, 1)], "only the cursor pill is filled");
    }

    #[test]
    fn closing_the_page_hides_the_window_and_clears_the_help() {
        let mut app = app();
        app.insert_resource(InputMode::Menu(MenuStack::direct(
            MenuKind::ConfigCategories,
        )));
        app.update();
        let mut window = app
            .world_mut()
            .query_filtered::<&Node, With<ConfigPageWindow>>();
        assert_eq!(window.single(app.world()).unwrap().display, Display::None);
        assert_eq!(app.world().resource::<ConfigPageHelp>().0, None);
    }

    /// Every reference Config page hides the compass and clock; the category
    /// list shows them (docs/config-window2-chat-colour-observations-implement-b978-20261223.json).
    #[test]
    fn an_open_page_covers_the_compass_and_clock() {
        let mut app = app();
        let covers = |app: &mut App| {
            let mut nodes = app
                .world_mut()
                .query_filtered::<&Node, With<crate::hud::item_screen::CoversCompassClock>>();
            nodes
                .iter(app.world())
                .filter(|node| node.display != Display::None)
                .count()
        };
        assert_eq!(covers(&mut app), 1);
        let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
        stack.push(MenuKind::ConfigPage(ConfigPageId::ChatFilters));
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        assert_eq!(covers(&mut app), 1);
        app.insert_resource(InputMode::Menu(MenuStack::direct(
            MenuKind::ConfigCategories,
        )));
        app.update();
        assert_eq!(covers(&mut app), 0);
    }

    fn pill_styles(app: &mut App) -> Vec<((usize, usize), Color, Color)> {
        let mut labels = app.world_mut().query::<(&ConfigOptionLabel, &TextColor)>();
        let texts: Vec<_> = labels
            .iter(app.world())
            .map(|(label, color)| ((label.field, label.option), color.0))
            .collect();
        let mut fills = app
            .world_mut()
            .query::<(&ConfigOptionCell, &BackgroundColor)>();
        let mut out: Vec<_> = fills
            .iter(app.world())
            .map(|(cell, fill)| {
                let at = (cell.field, cell.option);
                let text = texts.iter().find(|(label, _)| *label == at).unwrap().1;
                (at, fill.0, text)
            })
            .collect();
        out.sort_by_key(|(at, ..)| *at);
        out
    }

    #[test]
    fn a_disabled_row_draws_every_option_disabled_and_the_cursor_dark_orange() {
        let mut app = app();
        let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
        stack.push(MenuKind::ConfigPage(ConfigPageId::Misc4));
        app.insert_resource(InputMode::Menu(stack));
        app.world_mut()
            .resource_mut::<ConfigPageCursors>()
            .get_mut(ConfigPageId::Misc4)
            .field = 1;
        app.update();
        let normal = pill_styles(&mut app);
        assert_eq!(normal[1], ((0, 1), PILL_FILL, theme::TEXT));
        assert_eq!(normal[2], ((0, 2), DISABLED_FILL, DISABLED_TEXT), "greyed");
        assert_eq!(normal[3], ((1, 0), PILL_FOCUS_FILL, theme::TEXT));

        app.world_mut()
            .resource_mut::<DisabledConfigRows>()
            .set(ConfigKey::new("term_filter"), true);
        app.update();
        let dimmed = pill_styles(&mut app);
        assert_eq!(dimmed[..3], normal[..3], "Software Keyboard is untouched");
        assert_eq!(
            dimmed[3..],
            [
                ((1, 0), DISABLED_FOCUS_FILL, DISABLED_FOCUS_TEXT),
                ((1, 1), DISABLED_FILL, DISABLED_TEXT),
                ((1, 2), DISABLED_FILL, DISABLED_TEXT),
            ]
        );
        assert_eq!(underlined(&mut app), [(0, 0), (1, 2)], "underline stays");

        app.world_mut()
            .resource_mut::<DisabledConfigRows>()
            .set(ConfigKey::new("term_filter"), false);
        app.update();
        assert_eq!(pill_styles(&mut app), normal);
    }
}
