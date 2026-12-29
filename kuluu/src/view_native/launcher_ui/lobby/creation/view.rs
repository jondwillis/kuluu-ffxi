//! The creation screen: a stage's rows over the character preview, the stat
//! block at the left, the race title at the top right and the help bar. The
//! nation stage has its text in the middle and a crest at the top right.

use bevy::ecs::system::EntityCommands;
use bevy::feathers::theme::ThemedText;
use bevy::picking::events::PointerClick;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::ValueChange;
use kuluu_render::hud::style::{space, text_size, theme, Length};
use kuluu_render::input_hints::HintText;

use super::super::cursor_row::{self, AnswerLabel, AnswerPointer, AnswerRow};
use super::super::help_bar;
use super::super::question_box;
use super::super::text::{label, lobby_entry, proportional_at};
use super::crest;
use super::input::confirm;
use super::model::{self, CreationStage};
use super::requests::{CreationRefusal, CreationWorlds, LobbyRequest, PASS_DIGITS};
use super::CreationFlow;
use crate::view_native::launcher_backdrop::nation::NationBackdrop;
use crate::view_native::launcher_ui::async_work::{
    spawn_progress_content, CHECK_BAR_FILL, PROGRESS_BOX_WIDTH_PX,
};
use crate::view_native::launcher_ui::char_create::{name_entry, NAME_MAX_LETTERS};
use crate::view_native::launcher_ui::char_create_preview::PreviewStyle;
use crate::view_native::launcher_ui::common::{
    spawn_static_panel, CommitSendsEnter, DefaultFocusTarget,
};
use crate::view_native::launcher_ui::lobby_dialog::{dialog_text, PendingLobbyNotice};
use crate::view_native::launcher_ui::{CharCreateForm, LauncherState};
use crate::view_native::widgets::text_field::text_field;
use crate::view_native::widgets::{TextField, TextFieldDisplay, TextFieldProps};
use crate::view_native::DatRootRes;

/// The screen for one visit to [`LauncherState::CharCreate`].
#[derive(Component)]
pub(super) struct CreationRoot;

/// The content of one stage, rebuilt when the stage changes.
#[derive(Component)]
pub(super) struct StageContent;

#[derive(Component)]
pub(super) struct StageRow(u8);

#[derive(Component)]
pub(super) struct StatText;

/// The header line naming the highlighted world on the world stage.
#[derive(Component)]
pub(super) struct WorldHeader;

#[derive(Component)]
pub(super) struct SummaryText;

#[derive(Component)]
pub(super) struct RaceTitle;

/// The "Not specified." line shown while no pass is typed.
#[derive(Component)]
pub(super) struct PassHint;

/// The progress or refusal box over the stage.
#[derive(Component)]
pub(super) struct BoxRoot;

/// The filled part of the name-check bar.
#[derive(Component)]
pub(super) struct NameCheckProgressFill;

/// The line of the name-check progress box.
#[derive(Component)]
struct NameCheckProgressLine;

/// The heading of the chosen nation.
#[derive(Component)]
pub(super) struct NationHeading;

/// The history of the chosen nation.
#[derive(Component)]
pub(super) struct NationText;

const NAME_HELP_FILE_ID: u32 = 46;
const NAME_HELP_ENTRY: usize = 4;
const NAME_HELP_FALLBACK: &str = "Please enter a name (or press the numeric keypad's + key to have a \
     name auto-generated for you). Names over 8 letters long will be truncated in some game windows, \
     so short names are recommended.";
const CHECKING: (usize, &str) = (
    ffxi_dat::xistring::lobby_text::CHECKING_NAME_AND_PASS,
    "Checking name and Gold World Pass.",
);
const PASS_EMPTY: (usize, &str) = (61, "Not specified.");

/// The nation headings and history texts of the lobby text table.
fn nation_entries(nation: u8) -> [(usize, &'static str); 2] {
    match nation {
        0 => [(29, "The Kingdom of San d'Oria"), (30, "")],
        1 => [(40, "The Republic of Bastok"), (41, "")],
        _ => [(51, "The Federation of Windurst"), (52, "")],
    }
}

fn help_line(stage: CreationStage, dat: Option<&DatRootRes>) -> String {
    match stage.help() {
        Some(entry) => lobby_entry(dat, entry),
        None => name_help(dat),
    }
}

/// The help line of the name stage, which a forced rename shares.
pub(in super::super) fn name_help(dat: Option<&DatRootRes>) -> String {
    dat.and_then(DatRootRes::get)
        .and_then(|root| ffxi_dat::xistring::XiStringTable::open(root, NAME_HELP_FILE_ID))
        .and_then(|table| table.text(NAME_HELP_ENTRY))
        .unwrap_or_else(|| NAME_HELP_FALLBACK.to_owned())
}

pub(super) fn spawn_root(mut commands: Commands) {
    commands.spawn((CreationRoot, super::super::screen_root()));
}

pub(super) fn despawn_root(mut commands: Commands, roots: Query<Entity, With<CreationRoot>>) {
    for root in &roots {
        commands.entity(root).despawn();
    }
}

/// What the nation stage leaves up under the register confirm.
#[derive(Component)]
pub(super) struct ConfirmRoot;

/// The crest kept over the registration's progress and notice.
#[derive(Component)]
pub(super) struct HeldCrestRoot;

/// The top right corner that holds the chosen nation's crest.
fn spawn_crest_corner(root: &mut ChildSpawnerCommands, nation: u8) {
    root.spawn((
        Node {
            width: Val::Percent(100.0),
            flex_grow: 1.0,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            padding: UiRect::all(space::MARGIN.val()),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|corner| crest::spawn(corner, nation));
}

/// Keeps the chosen nation's crest up with its city: during the registration
/// check, the sign-in after it and the registered notice.
pub(super) fn spawn_held_crest(
    mut commands: Commands,
    state: Res<State<LauncherState>>,
    backdrop: Res<NationBackdrop>,
    notice: Option<Res<PendingLobbyNotice>>,
) {
    let registered = notice.is_some_and(|notice| notice.enters_world());
    let held = *state.get() == LauncherState::CharCreateInFlight || registered;
    let Some(nation) = backdrop.0.filter(|_| held) else {
        return;
    };
    commands
        .spawn((HeldCrestRoot, super::super::screen_root(), Pickable::IGNORE))
        .with_children(|root| spawn_crest_corner(root, nation));
}

pub(super) fn despawn_held_crest(
    mut commands: Commands,
    roots: Query<Entity, With<HeldCrestRoot>>,
) {
    for root in &roots {
        commands.entity(root).despawn();
    }
}

/// The crest and help bar under the confirm's dialog, which takes the rows and
/// text away.
pub(super) fn spawn_confirm_chrome(
    mut commands: Commands,
    flow: Res<CreationFlow>,
    form: Option<Res<CharCreateForm>>,
    dat: Option<Res<DatRootRes>>,
) {
    let Some(form) = form.filter(|_| flow.active) else {
        return;
    };
    let line = help_line(CreationStage::Nation, dat.as_deref());
    commands
        .spawn((ConfirmRoot, super::super::screen_root(), Pickable::IGNORE))
        .with_children(|root| {
            spawn_crest_corner(root, form.nation);
            help_bar::spawn(root, &line);
        });
}

pub(super) fn despawn_confirm_chrome(
    mut commands: Commands,
    roots: Query<Entity, With<ConfirmRoot>>,
) {
    for root in &roots {
        commands.entity(root).despawn();
    }
}

/// Builds the current stage's content under the screen root.
pub(super) fn rebuild_stage(
    mut commands: Commands,
    stage: Res<CreationStage>,
    form: Res<CharCreateForm>,
    dat: Option<Res<DatRootRes>>,
    worlds: Res<CreationWorlds>,
    roots: Query<Entity, With<CreationRoot>>,
    added: Query<(), Added<CreationRoot>>,
    old: Query<Entity, With<StageContent>>,
) {
    let Ok(root) = roots.single() else {
        return;
    };
    let listed = worlds.is_changed() && *stage == CreationStage::World;
    if !stage.is_changed() && !listed && added.is_empty() {
        return;
    }
    for content in &old {
        commands.entity(content).despawn();
    }
    let stage = *stage;
    commands.entity(root).with_children(|root| {
        root.spawn((
            StageContent,
            Node {
                width: Val::Percent(100.0),
                flex_grow: 1.0,
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                padding: UiRect::all(space::MARGIN.val()),
                ..default()
            },
        ))
        .with_children(|body| {
            // The nation stage shows its rows and text alone.
            let character = stage != CreationStage::Nation;
            body.spawn(column(AlignItems::FlexStart))
                .with_children(|left| {
                    spawn_entry(left, stage, &form, &worlds, dat.as_deref());
                    if character {
                        // The reference's world list covers the stat block.
                        if stage != CreationStage::World {
                            left.spawn((StatText, label("")));
                        }
                        left.spawn((SummaryText, label(model::summary(&form))));
                    }
                });
            body.spawn(middle_column(stage)).with_children(|middle| {
                if stage == CreationStage::Nation {
                    middle.spawn((NationHeading, label("")));
                    // The text table breaks its own lines.
                    middle.spawn((NationText, label(""), TextLayout::no_wrap()));
                }
            });
            body.spawn(column(AlignItems::FlexEnd))
                .with_children(|right| {
                    if character {
                        right.spawn((
                            RaceTitle,
                            Text::new(model::race_symbol(form.race)),
                            TextFont {
                                font_size: kuluu_render::hud::style::text_size::TITLE
                                    .times(2.0)
                                    .into(),
                                ..default()
                            },
                            TextColor(Color::WHITE),
                            TextShadow::default(),
                        ));
                    } else {
                        crest::spawn(right, form.nation);
                    }
                });
        });
        root.spawn((
            StageContent,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                ..default()
            },
        ))
        .with_children(|foot| {
            let line = help_line(stage, dat.as_deref());
            if stage == CreationStage::Name {
                help_bar::spawn_scrolling(foot, &line);
            } else {
                help_bar::spawn(foot, &line);
            }
        });
    });
}

fn column(align: AlignItems) -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        flex_basis: Val::Percent(0.0),
        flex_grow: 1.0,
        align_items: align,
        row_gap: space::GUTTER.times(2.0).val(),
        ..default()
    }
}

/// The column between the two sides. On the nation stage it is as wide as its
/// longest text line, and the sides share what is left.
fn middle_column(stage: CreationStage) -> Node {
    let node = Node {
        justify_content: JustifyContent::Center,
        ..column(AlignItems::Center)
    };
    if stage != CreationStage::Nation {
        return node;
    }
    Node {
        flex_basis: Val::Auto,
        flex_grow: 0.0,
        flex_shrink: 0.0,
        ..node
    }
}

const PANEL_WIDTH: Length = space::PANEL_WIDTH.times(1.5);

fn panel() -> impl Bundle {
    panel_with(Node {
        width: PANEL_WIDTH.val(),
        ..default()
    })
}

/// The panel of a stage's choices, the reference's narrow one. Its pills stand
/// at the right, which leaves room for the pointer at the left.
fn rows_panel() -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            width: space::PANEL_WIDTH.val(),
            row_gap: space::PANEL_COLUMN_GAP.val(),
            padding: UiRect {
                left: space::GUTTER.val(),
                right: space::GUTTER.times(3.0).val(),
                top: space::GUTTER.times(2.0).val(),
                bottom: space::GUTTER.times(2.0).val(),
            },
            border: UiRect::all(space::PANEL_COLUMN_GAP.val()),
            ..default()
        },
        BackgroundColor(theme::FRAME_BG),
        BorderColor::all(theme::FRAME_EDGE),
    )
}

/// The panel of the name field: at least as wide as [`panel`], and wider when
/// the longest name needs it.
pub(in super::super) fn name_panel() -> impl Bundle {
    panel_with(Node {
        min_width: PANEL_WIDTH.val(),
        ..default()
    })
}

fn panel_with(width: Node) -> impl Bundle {
    (
        Node {
            flex_direction: FlexDirection::Column,
            padding: UiRect::all(space::GUTTER.val()),
            border: UiRect::all(space::PANEL_COLUMN_GAP.val()),
            ..width
        },
        BackgroundColor(theme::FRAME_BG),
        BorderColor::all(theme::FRAME_EDGE),
    )
}

/// The character cells of the name field: the longest name and the caret.
const NAME_FIELD_CELLS: usize = NAME_MAX_LETTERS + 1;

/// The unseen text that holds a name field at [`NAME_FIELD_CELLS`].
#[derive(Component)]
struct NameSizer;

/// Puts the typed name in the lobby text style and holds the field open for
/// the longest one. The unseen run of wide letters is measured by layout, so
/// the width follows the face in use.
pub(in super::super) fn size_name_field(field: &mut EntityCommands) {
    field.insert(name_font()).with_children(|field| {
        field.spawn((
            NameSizer,
            Node {
                flex_shrink: 0.0,
                ..default()
            },
            Text::new("W".repeat(NAME_FIELD_CELLS)),
            name_font(),
            TextLayout::no_wrap(),
            Visibility::Hidden,
            Pickable::IGNORE,
        ));
    });
}

fn name_font() -> TextFont {
    TextFont {
        font_size: kuluu_render::hud::style::text_size::BODY.into(),
        ..default()
    }
}

/// The rows or the text field of `stage`.
fn spawn_entry(
    parent: &mut ChildSpawnerCommands,
    stage: CreationStage,
    form: &CharCreateForm,
    worlds: &CreationWorlds,
    dat: Option<&DatRootRes>,
) {
    if let Some((_, table)) = stage.choices() {
        parent.spawn(rows_panel()).with_children(|list| {
            for &(value, short) in table {
                spawn_pill_row(list, value, model::row_label(stage, value, short));
            }
        });
        return;
    }
    match stage {
        CreationStage::Name => {
            spawn_name_field(parent, &form.name);
            spawn_random_name_callout(parent);
        }
        CreationStage::World => {
            spawn_entered(parent, "Name", &form.name);
            let Some(list) = &worlds.0 else {
                return;
            };
            parent.spawn(panel()).with_children(|header| {
                header.spawn(label("World"));
                header.spawn((WorldHeader, label(&form.world_name)));
            });
            parent.spawn(panel()).with_children(|rows| {
                for (index, world) in list.iter().enumerate() {
                    spawn_world_row(rows, index as u8, world.name.clone());
                }
            });
        }
        CreationStage::Pass => {
            spawn_entered(parent, "Name", &form.name);
            spawn_entered(parent, "World", &form.world_name);
            spawn_pass_field(parent, &form.gold_world_pass, dat);
        }
        _ => {}
    }
}

/// An earlier stage's answer, shown above the current one.
fn spawn_entered(parent: &mut ChildSpawnerCommands, heading: &str, value: &str) {
    parent.spawn(panel()).with_children(|list| {
        list.spawn(label(heading));
        list.spawn(label(value));
    });
}

/// A choice as a pill, its label on one line at the left edge.
fn spawn_pill_row(list: &mut ChildSpawnerCommands, value: u8, text: String) {
    let lettering = (
        proportional_at(text, text_size::PILL, text_size::LIST_ROW_TRACKING_PX),
        TextLayout::no_wrap(),
    );
    let row = cursor_row::spawn_sized(list, cursor_row::small_pill(), lettering, false);
    choose_on_click(row, value);
}

/// A world as a plain text row, which the reference does not draw as a pill.
fn spawn_world_row(list: &mut ChildSpawnerCommands, value: u8, text: String) {
    let mut row = list.spawn((
        Node {
            padding: UiRect::axes(space::MARGIN.val(), space::GUTTER.val()),
            ..default()
        },
        BackgroundColor(Color::NONE),
    ));
    row.with_children(|row| {
        row.spawn((label(text), Pickable::IGNORE));
    });
    choose_on_click(row, value);
}

fn choose_on_click(mut row: EntityCommands, value: u8) {
    row.insert((StageRow(value), Hovered::default())).observe(
        move |_: On<PointerClick>,
              mut stage: ResMut<CreationStage>,
              mut form: ResMut<CharCreateForm>,
              worlds: Res<CreationWorlds>,
              refusal: Res<CreationRefusal>,
              request: Res<LobbyRequest>,
              mut next: ResMut<NextState<LauncherState>>| {
            if refusal.0.is_some() || !request.is_idle() {
                return;
            }
            if let Some((field, _)) = stage.choices() {
                form.set_field(field, value);
            } else if let Some(world) = worlds
                .0
                .as_ref()
                .and_then(|list| list.get(usize::from(value)))
            {
                form.world_name = world.name.clone();
            }
            confirm(&mut stage, &form, &mut next);
        },
    );
}

fn spawn_name_field(parent: &mut ChildSpawnerCommands, name: &str) {
    parent.spawn(name_panel()).with_children(|list| {
        list.spawn(label("Name"));
        let mut field = list.spawn(text_field(TextFieldProps {
            initial: name.to_owned(),
            ..default()
        }));
        field
            .insert((DefaultFocusTarget, CommitSendsEnter))
            .with_children(spawn_field_display);
        size_name_field(&mut field);
        field.observe(
            |ev: On<ValueChange<String>>,
             mut form: ResMut<CharCreateForm>,
             mut fields: Query<&mut TextField>| {
                form.name = filtered_entry(&ev, name_entry(&ev.value), &mut fields);
            },
        );
    });
}

/// The hint under the name field that names the key for a random name.
pub(in super::super) fn spawn_random_name_callout(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                margin: UiRect::left(space::MARGIN.val()),
                padding: UiRect::left(space::GUTTER.val()),
                border: UiRect::left(space::PANEL_COLUMN_GAP.val()),
                ..default()
            },
            BorderColor::all(Color::WHITE),
        ))
        .with_children(|callout| {
            callout.spawn(label("Namingway"));
            callout.spawn(label("Press the ")).with_children(|line| {
                let size = TextFont {
                    font_size: kuluu_render::hud::style::text_size::BODY.into(),
                    ..default()
                };
                line.spawn((
                    HintText::LauncherSecondName,
                    TextSpan::new(HintText::LauncherSecondName.fixed()),
                    size.clone(),
                    TextColor(theme::CURSOR),
                ));
                line.spawn((TextSpan::new(" to"), size, TextColor(Color::WHITE)));
            });
            callout.spawn(label("generate a random name."));
        });
}

fn spawn_pass_field(parent: &mut ChildSpawnerCommands, pass: &str, dat: Option<&DatRootRes>) {
    let empty = lobby_entry(dat, PASS_EMPTY);
    parent.spawn(panel()).with_children(|list| {
        list.spawn(label("Gold World Pass"));
        list.spawn(text_field(TextFieldProps {
            initial: pass.to_owned(),
            ..default()
        }))
        .insert((DefaultFocusTarget, CommitSendsEnter))
        .with_children(spawn_field_display)
        .with_children(|field| {
            // The field is focused from the start, so its own placeholder
            // would never show.
            field.spawn((
                PassHint,
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                label(empty),
                Pickable::IGNORE,
            ));
        })
        .observe(
            |ev: On<ValueChange<String>>,
             mut form: ResMut<CharCreateForm>,
             mut fields: Query<&mut TextField>| {
                form.gold_world_pass = filtered_entry(&ev, pass_entry(&ev.value), &mut fields);
            },
        );
    });
}

/// The pass as entry keeps it: at most ten digits. The reference drops
/// letters as they are typed.
fn pass_entry(typed: &str) -> String {
    typed
        .chars()
        .filter(char::is_ascii_digit)
        .take(PASS_DIGITS)
        .collect()
}

/// Writes the filtered text back to the field, so a dropped character never
/// shows.
pub(in super::super) fn filtered_entry(
    ev: &ValueChange<String>,
    filtered: String,
    fields: &mut Query<&mut TextField>,
) -> String {
    if filtered != ev.value {
        if let Ok(mut field) = fields.get_mut(ev.source) {
            field.cursor = filtered.len();
            field.value = filtered.clone();
        }
    }
    filtered
}

pub(in super::super) fn spawn_field_display(field: &mut ChildSpawnerCommands) {
    field.spawn((
        Node {
            flex_grow: 1.0,
            ..default()
        },
        Text::new(String::new()),
        TextColor(crate::view_native::widgets::BODY_TEXT),
        TextFieldDisplay {
            owner: Entity::PLACEHOLDER,
        },
        ThemedText,
    ));
}

/// Moves the row highlight, stat block, summary, race title, nation text,
/// pass hint and preview to the current choices.
pub(super) fn redraw(
    stage: Res<CreationStage>,
    form: Res<CharCreateForm>,
    dat: Option<Res<DatRootRes>>,
    worlds: Res<CreationWorlds>,
    refusal: Res<CreationRefusal>,
    mut rows: Query<(&StageRow, &mut BackgroundColor, &Children, Has<AnswerRow>)>,
    mut pointers: Query<&mut Visibility, With<AnswerPointer>>,
    mut labels: Query<&mut TextColor, With<AnswerLabel>>,
    mut texts: ParamSet<(
        Query<&mut Text, With<StatText>>,
        Query<&mut Text, With<SummaryText>>,
        Query<&mut Text, With<RaceTitle>>,
        Query<&mut Text, With<NationText>>,
        Query<&mut Text, With<WorldHeader>>,
        Query<&mut Text, With<NationHeading>>,
    )>,
    mut hints: Query<&mut Visibility, (With<PassHint>, Without<AnswerPointer>)>,
    preview: Option<ResMut<PreviewStyle>>,
    added: Query<(), Added<StageContent>>,
) {
    if !form.is_changed() && added.is_empty() {
        return;
    }
    let chosen = match stage.choices() {
        Some((field, _)) => Some(form.field_selection(field)),
        None => worlds.0.as_ref().and_then(|list| {
            list.iter()
                .position(|world| world.name == form.world_name)
                .map(|at| at as u8)
        }),
    };
    for (row, mut fill, children, pill) in &mut rows {
        let lit = Some(row.0) == chosen;
        if pill {
            cursor_row::paint(lit, fill, children, &mut pointers, &mut labels);
        } else {
            fill.set_if_neq(BackgroundColor(if lit {
                theme::CURSOR_BG
            } else {
                Color::NONE
            }));
        }
    }
    let stats = model::stat_block(form.race, form.job).unwrap_or_default();
    set(
        &mut texts.p0(),
        format!("{}\n\n{stats}", model::stat_heading(form.race)),
    );
    set(&mut texts.p1(), model::summary(&form));
    set(&mut texts.p4(), form.world_name.clone());
    set(&mut texts.p2(), model::race_symbol(form.race).to_owned());
    if let Some(mut preview) = preview {
        preview.set_hidden(*stage == CreationStage::Nation);
    }
    for mut hint in &mut hints {
        // A refused pass is cleared under its box, which the field still shows.
        hint.set_if_neq(if form.gold_world_pass.is_empty() && refusal.0.is_none() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    if *stage == CreationStage::Nation {
        let [heading, history] =
            nation_entries(form.nation).map(|entry| lobby_entry(dat.as_deref(), entry));
        set(&mut texts.p5(), heading);
        set(&mut texts.p3(), history);
    }
}

/// Shows the name-check progress line or the refusal with its OK.
pub(super) fn redraw_box(
    mut commands: Commands,
    request: Res<LobbyRequest>,
    refusal: Res<CreationRefusal>,
    dat: Option<Res<DatRootRes>>,
    roots: Query<Entity, With<CreationRoot>>,
    old: Query<Entity, With<BoxRoot>>,
    added: Query<(), Added<CreationRoot>>,
) {
    if !request.is_changed() && !refusal.is_changed() && added.is_empty() {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let (text, ok) = match &refusal.0 {
        Some(refusal) => (refusal.text.clone(), true),
        None if request.is_checking() => (lobby_entry(dat.as_deref(), CHECKING), false),
        None => return,
    };
    let Ok(root) = roots.single() else {
        return;
    };
    commands.entity(root).with_children(|root| {
        root.spawn((
            BoxRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_children(|screen| {
            if !ok {
                spawn_static_panel(screen, PROGRESS_BOX_WIDTH_PX, |panel| {
                    spawn_progress_content(
                        panel,
                        NameCheckProgressLine,
                        NameCheckProgressFill,
                        text,
                        CHECK_BAR_FILL,
                    );
                });
                return;
            }
            screen
                .spawn(question_box::notice_frame())
                .with_children(|body| {
                    body.spawn(question_box::notice_body(dialog_text(text)));
                    body.spawn(question_box::notice_answers())
                        .with_children(|answers| {
                            cursor_row::spawn_ok(answers, "OK", true)
                                .insert(Hovered::default())
                                .observe(
                                    |_: On<PointerClick>,
                                     mut stage: ResMut<CreationStage>,
                                     mut refusal: ResMut<CreationRefusal>,
                                     mut request: ResMut<LobbyRequest>| {
                                        refusal.dismiss(&mut stage, &mut request);
                                    },
                                );
                        });
                });
        });
    });
}

fn set<F: bevy::ecs::query::QueryFilter>(texts: &mut Query<&mut Text, F>, value: String) {
    for mut text in texts.iter_mut() {
        if text.0 != value {
            text.0 = value.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::text::LineBreak;

    #[test]
    fn the_name_field_is_wide_enough_for_the_longest_name() {
        let mut world = World::new();
        world
            .commands()
            .spawn(Node::default())
            .with_children(|parent| spawn_name_field(parent, ""));
        world.flush();

        let (text, sizer_font, sizer, field) = world
            .query_filtered::<(&Text, &TextFont, &Node, &ChildOf), With<NameSizer>>()
            .single(&world)
            .map(|(text, font, node, parent)| {
                (text.0.clone(), font.clone(), node.clone(), parent.parent())
            })
            .expect("the name field holds its sizer");
        let longest = name_entry(&"W".repeat(NAME_MAX_LETTERS + 1));
        assert_eq!(longest.len(), 15);
        assert!(text.len() > longest.len(), "room for the caret too");
        assert_eq!(sizer.flex_shrink, 0.0);
        let field_font = world.get::<TextFont>(field).expect("a text style");
        assert_eq!(field_font.font_size, sizer_font.font_size);
        assert_eq!(field_font.font_size, name_font().font_size);

        let panel = world.get::<ChildOf>(field).expect("a panel").parent();
        let panel = world.get::<Node>(panel).unwrap();
        assert_eq!(panel.width, Val::Auto, "the content can widen the panel");
        assert_eq!(panel.min_width, PANEL_WIDTH.val());
    }

    /// The table lines themselves come from the install, so this holds the two
    /// layout facts that keep each of them on one line.
    #[test]
    fn no_nation_text_line_can_wrap() {
        for nation in 0..3 {
            let mut world = World::new();
            world.insert_resource(CreationStage::Nation);
            world.insert_resource(CharCreateForm {
                nation,
                ..model::initial_form()
            });
            world.init_resource::<CreationWorlds>();
            world.spawn(CreationRoot);
            world.run_system_once(rebuild_stage).unwrap();
            world.flush();

            let (layout, column) = world
                .query_filtered::<(&TextLayout, &ChildOf), With<NationText>>()
                .single(&world)
                .map(|(layout, child_of)| (layout.linebreak, child_of.parent()))
                .unwrap();
            assert_eq!(layout, LineBreak::NoWrap);
            let column = world.get::<Node>(column).unwrap();
            assert_eq!(
                (column.flex_basis, column.flex_grow, column.flex_shrink),
                (Val::Auto, 0.0, 0.0)
            );
        }
    }

    fn drawn_stats(world: &mut World) -> String {
        world.run_system_once(rebuild_stage).unwrap();
        world.flush();
        world.run_system_once(redraw).unwrap();
        world
            .query_filtered::<&Text, With<StatText>>()
            .single(world)
            .unwrap()
            .0
            .clone()
    }

    #[test]
    fn the_job_cursor_changes_the_drawn_stat_block_and_later_stages_keep_it() {
        let mut world = World::new();
        world.insert_resource(CreationStage::Job);
        world.insert_resource(model::initial_form());
        world.init_resource::<CreationWorlds>();
        world.init_resource::<CreationRefusal>();
        world.spawn(CreationRoot);
        let warrior = "Hume Male\n\nSTR: 8\nDEX: 7\nVIT: 6\nAGI: 7\nINT: 5\nMND: 5\nCHR: 6";
        let monk = "Hume Male\n\nSTR: 7\nDEX: 7\nVIT: 8\nAGI: 5\nINT: 5\nMND: 6\nCHR: 6";
        assert_eq!(drawn_stats(&mut world), warrior);
        model::cycle(
            &mut world.resource_mut::<CharCreateForm>(),
            CreationStage::Job,
            1,
        );
        assert_eq!(drawn_stats(&mut world), monk);
        *world.resource_mut::<CreationStage>() = CreationStage::Name;
        assert_eq!(drawn_stats(&mut world), monk);
    }

    fn redrawn(world: &mut World) {
        world.run_system_once(rebuild_stage).unwrap();
        world.flush();
        world.run_system_once(redraw).unwrap();
    }

    #[test]
    fn the_stage_rows_are_the_lobby_pills_and_the_chosen_one_is_lit() {
        use super::super::super::cursor_row::pill_fills;
        let mut world = World::new();
        world.insert_resource(CreationStage::Job);
        world.insert_resource(model::initial_form());
        world.init_resource::<CreationWorlds>();
        world.init_resource::<CreationRefusal>();
        world.spawn(CreationRoot);
        redrawn(&mut world);

        let rows = CreationStage::Job.choices().unwrap().1.len();
        let mut want = vec![theme::PILL_FILL; rows - 1];
        want.push(theme::PILL_CURSOR_FILL);
        assert_eq!(pill_fills(&mut world), want);

        model::cycle(
            &mut world.resource_mut::<CharCreateForm>(),
            CreationStage::Job,
            1,
        );
        world.run_system_once(redraw).unwrap();
        assert_eq!(pill_fills(&mut world), want, "one lit pill after a move");
    }

    /// The reference starts every pill label at the same left edge
    /// (docs/lobby-reference-frames-implement-084c-w414-20261225.json).
    #[test]
    fn the_stage_pill_labels_start_at_the_left() {
        use super::super::super::cursor_row::AnswerRow;
        let mut world = World::new();
        world.insert_resource(CreationStage::Job);
        world.insert_resource(model::initial_form());
        world.init_resource::<CreationWorlds>();
        world.init_resource::<CreationRefusal>();
        world.spawn(CreationRoot);
        redrawn(&mut world);

        let starts: Vec<JustifyContent> = world
            .query_filtered::<&Node, With<AnswerRow>>()
            .iter(&world)
            .map(|node| node.justify_content)
            .collect();
        assert_eq!(starts.len(), CreationStage::Job.choices().unwrap().1.len());
        assert!(
            starts
                .iter()
                .all(|start| *start == JustifyContent::FlexStart),
            "{starts:?}"
        );
    }

    /// The reference's creation pills are 88 points wide at a 16 point pitch
    /// in a panel 112 wide at 1280x720
    /// (docs/lobby-reference-frames-implement-084c-w414-20261225.json).
    #[test]
    fn the_stage_pills_are_the_small_pills_at_the_reference_pitch() {
        use super::super::super::cursor_row::{AnswerRow, SMALL_PILL_HEIGHT, SMALL_PILL_WIDTH};
        let mut world = World::new();
        world.insert_resource(CreationStage::Job);
        world.insert_resource(model::initial_form());
        world.init_resource::<CreationWorlds>();
        world.init_resource::<CreationRefusal>();
        world.spawn(CreationRoot);
        redrawn(&mut world);

        let rows: Vec<(Node, Entity)> = world
            .query_filtered::<(&Node, &ChildOf), With<AnswerRow>>()
            .iter(&world)
            .map(|(node, parent)| (node.clone(), parent.parent()))
            .collect();
        for (node, _) in &rows {
            assert_eq!(
                (node.width, node.height),
                (SMALL_PILL_WIDTH.val(), SMALL_PILL_HEIGHT.val())
            );
        }
        let panel = world.get::<Node>(rows[0].1).unwrap();
        assert_eq!(panel.width, space::PANEL_WIDTH.val());
        assert_eq!(panel.row_gap, space::PANEL_COLUMN_GAP.val());
    }

    /// The reference draws each creation label on one line in the small
    /// pill lettering, the two-word job names included
    /// (docs/lobby-stage6-kuluu-check-implement-084c-w474-20261225.json).
    #[test]
    fn the_stage_pill_labels_stay_on_one_line_in_the_pill_size() {
        use super::super::super::cursor_row::AnswerLabel;
        let mut world = World::new();
        world.insert_resource(CreationStage::Job);
        world.insert_resource(model::initial_form());
        world.init_resource::<CreationWorlds>();
        world.init_resource::<CreationRefusal>();
        world.spawn(CreationRoot);
        redrawn(&mut world);

        let labels: Vec<(String, TextFont, LineBreak)> = world
            .query_filtered::<(&Text, &TextFont, &TextLayout), With<AnswerLabel>>()
            .iter(&world)
            .map(|(text, font, layout)| (text.0.clone(), font.clone(), layout.linebreak))
            .collect();
        assert_eq!(labels.len(), CreationStage::Job.choices().unwrap().1.len());
        for (text, font, linebreak) in labels {
            assert_eq!(font.font_size, text_size::PILL.into(), "{text}");
            assert_eq!(linebreak, LineBreak::NoWrap, "{text}");
        }
    }

    /// The reference lists the worlds as plain text rows, not pills
    /// (docs/lobby-reference-frames-implement-084c-w414-20261225.json).
    #[test]
    fn the_world_rows_are_plain_rows_with_the_chosen_one_filled() {
        use super::super::super::cursor_row::pill_fills;
        let worlds = ["Kuluuone", "Kuluutwo"];
        let mut world = World::new();
        world.insert_resource(CreationStage::World);
        let mut form = model::initial_form();
        form.world_name = worlds[1].to_owned();
        world.insert_resource(form);
        world.insert_resource(CreationWorlds(Some(
            worlds
                .iter()
                .enumerate()
                .map(|(id, name)| kuluu_session::lobby_client::LobbyWorld {
                    id: id as u32,
                    name: (*name).to_owned(),
                })
                .collect(),
        )));
        world.init_resource::<CreationRefusal>();
        world.spawn(CreationRoot);
        redrawn(&mut world);

        assert!(
            pill_fills(&mut world).is_empty(),
            "no pill on the world stage"
        );
        let mut fills: Vec<(u8, Color)> = world
            .query::<(&StageRow, &BackgroundColor)>()
            .iter(&world)
            .map(|(row, fill)| (row.0, fill.0))
            .collect();
        fills.sort_by_key(|(at, _)| *at);
        assert_eq!(fills, [(0, Color::NONE), (1, theme::CURSOR_BG)]);
    }

    #[test]
    fn the_name_check_box_draws_the_reference_bar_fill() {
        let mut world = World::new();
        world.init_resource::<CreationRefusal>();
        world.insert_resource(LobbyRequest::CheckWanted);
        world.spawn(CreationRoot);
        world.run_system_once(redraw_box).unwrap();
        world.flush();
        let fill = world
            .query_filtered::<&Node, With<NameCheckProgressFill>>()
            .single(&world)
            .expect("one bar fill");
        let Val::Percent(percent) = fill.width else {
            panic!("the fill width is a share of the track");
        };
        assert!(
            (percent - 24.0 / 31.0 * 100.0).abs() < 0.01,
            "the name check waits at 24 of 31 steps, not {percent}%"
        );
    }

    #[test]
    fn a_refusal_box_answers_with_the_lobby_ok_pill() {
        use super::super::super::cursor_row::pill_fills;
        let mut world = World::new();
        let mut form = model::initial_form();
        let refusal = super::super::requests::refusal_box(None, 0, &mut form);
        world.insert_resource(CreationRefusal(Some(refusal)));
        world.init_resource::<LobbyRequest>();
        world.spawn(CreationRoot);
        world.run_system_once(redraw_box).unwrap();
        world.flush();
        assert_eq!(pill_fills(&mut world), [theme::PILL_CURSOR_FILL]);
    }

    #[test]
    fn a_refusal_stands_in_the_shared_notice_box() {
        use super::super::super::question_box::{notice_sizes, reference_notice_size};
        let mut world = World::new();
        let mut form = model::initial_form();
        let refusal = super::super::requests::refusal_box(None, 0, &mut form);
        world.insert_resource(CreationRefusal(Some(refusal)));
        world.init_resource::<LobbyRequest>();
        world.spawn(CreationRoot);
        world.run_system_once(redraw_box).unwrap();
        world.flush();
        assert_eq!(notice_sizes(&mut world), [reference_notice_size()]);
    }
}
