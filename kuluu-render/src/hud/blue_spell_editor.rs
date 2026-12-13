//! The Blue Magic Set Spells editor, reached through Magic > Blue Magic > Options.
//!
//! The screen shows the numbered slots, the Total Points/Max box, the choice list and a
//! detail pane. `BlueSpellEditorUiPlugin` draws whatever `BlueSpellView` holds while the
//! editor is the open menu level. The client's `MagicMenuPlugin` owns the keys, fills the
//! view from the received selection and learned spells, and sends the set requests.
//! Without the UI plugin the editor opens blank; without the menu plugin it never opens.
//!
//! The status panel is the status sidebar's model, drawn at the left of the slots. The
//! monster-family Type filter window is not drawn yet.

mod model;

use bevy::prelude::*;

use crate::hud::chrome::menu_frame;
use crate::hud::style::{space, text_font, theme, Length};
use crate::input_mode::{InputMode, MenuKind};

pub use model::*;

/// One choice-list row as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceLine {
    pub label: String,
    /// The spell is in a slot now; drawn in the set tint.
    pub set: bool,
    /// Choosing it can change the set; a refused row is drawn faint.
    pub enabled: bool,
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
    pub used: u16,
    pub max: u16,
    pub choices: Vec<ChoiceLine>,
    pub detail: Option<Detail>,
    pub help: String,
}

/// The editor's published view. `None` while the editor is closed or cannot bind.
#[derive(Resource, Default, Clone, Debug, PartialEq)]
pub struct BlueSpellView(pub Option<ViewData>);

/// The help-bar text while the editor is the open menu level.
pub fn help_text(view: &BlueSpellView) -> String {
    view.0
        .as_ref()
        .map(|view| view.help.clone())
        .unwrap_or_default()
}

#[derive(Component)]
struct EditorRoot;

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
        app.init_resource::<BlueSpellView>()
            .add_systems(self.spawn_schedule, spawn_root)
            .add_systems(Update, draw);
    }
}

fn editor_open(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(stack) if stack.current().is_some_and(|l| l.kind == MenuKind::BlueSpells))
}

fn spawn_root(mut commands: Commands) {
    commands.spawn((
        crate::components::InGameEntity,
        EditorRoot,
        GlobalZIndex(crate::hud::style::WINDOW_Z),
        crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::LeftStack),
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
            column_gap: space::GUTTER.val(),
            display: Display::None,
            ..default()
        },
    ));
}

fn draw(
    mode: Res<InputMode>,
    view: Res<BlueSpellView>,
    mut root_q: Query<(Entity, &mut Node), With<EditorRoot>>,
    mut commands: Commands,
    mut shown: Local<Option<ViewData>>,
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
        *shown = None;
        return;
    };
    if shown.as_ref() == Some(data) {
        return;
    }
    node.display = Display::Flex;
    commands.entity(root).despawn_children();
    commands
        .entity(root)
        .with_children(|root| build(root, data));
    *shown = Some(data.clone());
}

const COLUMN_WIDTH: f32 = 152.0;
const SLOT_TILE: f32 = 22.0;

fn label(p: &mut ChildSpawnerCommands, text: impl Into<String>, size: f32, color: Color) {
    p.spawn((
        Text::new(text),
        text_font(Length::points(size)),
        TextColor(color),
    ));
}

fn frame(width: f32) -> impl Bundle {
    frame_parts(width)
}

fn frame_parts(
    width: f32,
) -> (
    Node,
    BackgroundColor,
    (BorderColor, crate::hud::chrome::PanelChrome),
) {
    let (mut node, background, border) = menu_frame();
    node.width = Length::points(width).val();
    node.flex_shrink = 0.0;
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::all(space::GUTTER.plus(space::GUTTER).val());
    (node, background, border)
}

fn build(root: &mut ChildSpawnerCommands, data: &ViewData) {
    root.spawn(Node {
        flex_direction: FlexDirection::Column,
        row_gap: space::GUTTER.val(),
        ..default()
    })
    .with_children(|left| {
        if let Some(status) = &data.status {
            left.spawn(frame(COLUMN_WIDTH * 1.3))
                .with_children(|panel| status_box(panel, status));
        }
        left.spawn(frame(COLUMN_WIDTH * 1.3))
            .with_children(|points| {
                label(points, "Total Points/Max", 10.0, theme::MUTED);
                label(
                    points,
                    format!("{}/{}", data.used, data.max),
                    11.0,
                    theme::TEXT,
                );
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
                lists
                    .spawn(frame(COLUMN_WIDTH))
                    .with_children(|slots| slot_column(slots, data));
                lists
                    .spawn(frame(COLUMN_WIDTH))
                    .with_children(|choices| choice_column(choices, data));
            });
        if data.detail.is_some() {
            let mut detail = frame_parts(COLUMN_WIDTH);
            // Zero base width keeps the wrapped text from widening the lists above it;
            // the minimum width then stretches the pane to the full width of both columns.
            detail.0.width = Length::points(0.0).val();
            detail.0.min_width = Val::Percent(100.0);
            detail.0.flex_shrink = 1.0;
            right
                .spawn(detail)
                .with_children(|detail| detail_box(detail, data));
        }
    });
    if let Some(yes) = data.cursor.prompt {
        root.spawn(frame(COLUMN_WIDTH))
            .with_children(|prompt| prompt_box(prompt, yes));
    }
}

fn slot_column(p: &mut ChildSpawnerCommands, data: &ViewData) {
    let cursor = &data.cursor;
    let active = cursor.focus == Focus::Slots;
    for (slot, name) in data
        .slots
        .iter()
        .enumerate()
        .skip(cursor.slot_offset)
        .take(VISIBLE_ROWS)
    {
        let selected = active && slot == cursor.slot;
        p.spawn((
            Node {
                column_gap: space::GUTTER.val(),
                align_items: AlignItems::Center,
                width: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(if selected {
                theme::CURSOR_BG
            } else {
                Color::NONE
            }),
        ))
        .with_children(|line| {
            line.spawn((
                Node {
                    width: Length::points(SLOT_TILE).val(),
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
                    theme::TEXT
                };
                label(tile, format!("{:02}", slot + 1), 11.0, color);
            });
            if let Some(name) = name {
                label(line, name.clone(), 11.0, theme::TEXT);
            }
        });
    }
}

fn choice_column(p: &mut ChildSpawnerCommands, data: &ViewData) {
    let cursor = &data.cursor;
    let active = cursor.focus == Focus::Choices;
    for (row, line) in data
        .choices
        .iter()
        .enumerate()
        .skip(cursor.row_offset)
        .take(VISIBLE_ROWS)
    {
        let selected = active && row == cursor.row;
        p.spawn((
            Node {
                width: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(if selected {
                theme::CURSOR_BG
            } else {
                Color::NONE
            }),
        ))
        .with_children(|entry| {
            let color = if line.set {
                theme::GOOD
            } else if !line.enabled {
                theme::FAINT
            } else {
                theme::TEXT
            };
            label(entry, line.label.clone(), 11.0, color);
        });
    }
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
        label(header, detail.name.clone(), 11.0, theme::TITLE);
        if let Some(family) = &detail.family {
            label(header, format!("({family})"), 11.0, theme::MUTED);
        }
    });
    // Each body line is its own text node, so Bevy wraps it at the pane width on word
    // boundaries and the pane grows with the wrapped line count.
    for line in detail.description.lines() {
        p.spawn(Node {
            width: Val::Percent(100.0),
            padding: UiRect::left(space::GUTTER.val()),
            ..default()
        })
        .with_children(|body| label(body, line.to_string(), 11.0, theme::TEXT));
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
        label(p, facts.join(" "), 11.0, theme::MUTED);
    }
}

fn status_box(
    p: &mut ChildSpawnerCommands,
    status: &crate::hud::status_sidebar::StatusSidebarModel,
) {
    label(p, status.name.clone(), 11.0, theme::TITLE);
    label(p, status.job.clone(), 11.0, theme::TEXT);
    if !status.sub_job.is_empty() {
        label(p, status.sub_job.clone(), 11.0, theme::TEXT);
    }
    for (name, value) in &status.lines {
        p.spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            width: Val::Percent(100.0),
            ..default()
        })
        .with_children(|line| {
            label(line, *name, 11.0, theme::MUTED);
            // A gear or buff bonus follows the base value as "+N" and is drawn green.
            match value.split_once(' ') {
                Some((base, bonus)) if bonus.starts_with('+') => {
                    line.spawn(Node {
                        column_gap: space::GUTTER.val(),
                        ..default()
                    })
                    .with_children(|pair| {
                        label(pair, base, 11.0, theme::TEXT);
                        label(pair, bonus, 11.0, theme::GOOD);
                    });
                }
                _ => label(line, value.clone(), 11.0, theme::TEXT),
            }
        });
    }
}

fn prompt_box(p: &mut ChildSpawnerCommands, yes: bool) {
    label(p, "Remove all set blue magic spells?", 11.0, theme::TITLE);
    p.spawn(Node {
        column_gap: Length::points(12.0).val(),
        ..default()
    })
    .with_children(|answers| {
        for (text, chosen) in [("Yes", yes), ("No", !yes)] {
            let color = if chosen { theme::CURSOR } else { theme::TEXT };
            label(answers, text, 11.0, color);
        }
    });
}
