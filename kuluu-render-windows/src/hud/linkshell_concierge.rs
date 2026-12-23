//! The linkshell concierge's recruitment list (event 0x71 0x40), from the
//! observed frame in
//! docs/linkshell-concierge-listing-paired-observations-20261206-w275.json: a
//! titled list of name, language letter and members-left columns in slot
//! order, with a language filter box at the top right.

use bevy::prelude::*;

use crate::hud::style::{self, space, text_size, theme};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, ListCursor};
use kuluu_snapshot::{ConciergeLanguageView, ConciergeListingRow};

pub const TITLE: &str = "Linkshells Seeking Members";
pub const HELP_TITLE: &str = "Linkshell";
pub const HELP_HINT: &str = "Select a Linkshell, Pearlsack, or Linkpearl.";
const FILTER_TITLE: &str = "Languages";

/// The language filter rows, in the order the box lists them.
pub const FILTER_ROWS: [(&str, Option<ConciergeLanguageView>); 4] = [
    ("View All", None),
    ("Japanese J", Some(ConciergeLanguageView::Japanese)),
    ("English E", Some(ConciergeLanguageView::English)),
    ("Other", Some(ConciergeLanguageView::Other)),
];

/// The listed rows the filter lets through, in slot order.
pub fn visible_rows(rows: &[ConciergeListingRow], filter: usize) -> Vec<&ConciergeListingRow> {
    let wanted = FILTER_ROWS.get(filter).and_then(|(_, language)| *language);
    rows.iter()
        .filter(|row| wanted.is_none() || row.language == wanted)
        .collect()
}

fn language_letter(language: Option<ConciergeLanguageView>) -> &'static str {
    match language {
        Some(ConciergeLanguageView::Japanese) => "J",
        Some(ConciergeLanguageView::English) => "E",
        Some(ConciergeLanguageView::Other) | None => "",
    }
}

/// The colour of the linkshell's icon.
fn shell_color(rgba4444: u16) -> Color {
    let channel = |shift: u16| ((rgba4444 >> shift) & 0xF) as u8 * 17;
    Color::srgb_u8(channel(0), channel(4), channel(8))
}

#[derive(Component)]
struct ListPanel;
#[derive(Component)]
struct ListBody;
#[derive(Component)]
struct FilterPanel;
#[derive(Component)]
struct FilterBody;

/// Draws the list and its filter box while an event's list window is open.
/// Omitting it leaves the window with no presentation.
pub struct LinkshellConciergePlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl LinkshellConciergePlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for LinkshellConciergePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(self.spawn_schedule, spawn_panels)
            .add_systems(Update, update_panels);
    }
}

fn spawn_panels(mut commands: Commands) {
    let (mut node, bg, border) = style::window_frame();
    node.position_type = PositionType::Absolute;
    node.top = space::BELOW_TOP_ROW.val();
    node.left = space::MARGIN.val();
    node.width = Val::Rem(19.0);
    node.min_height = Val::Rem(12.5);
    node.display = Display::None;
    spawn_panel(&mut commands, node, bg, border, ListPanel, ListBody);

    let (mut node, bg, border) = style::window_frame();
    node.position_type = PositionType::Absolute;
    node.top = space::BELOW_TOP_ROW.val();
    node.right = space::MARGIN.val();
    node.min_width = Val::Rem(8.0);
    node.display = Display::None;
    spawn_panel(&mut commands, node, bg, border, FilterPanel, FilterBody);
}

fn spawn_panel(
    commands: &mut Commands,
    node: Node,
    bg: BackgroundColor,
    border: BorderColor,
    panel: impl Component,
    body: impl Component,
) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            panel,
            crate::hud::chrome::PanelChrome::PLAIN,
            node,
            bg,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                body,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Rem(0.2),
                    width: Val::Percent(100.0),
                    ..default()
                },
            ));
        });
}

fn text(value: impl Into<String>, color: Color) -> impl Bundle {
    (
        Text::new(value),
        style::text_font(text_size::BODY.pt()),
        TextColor(color),
    )
}

fn row_node() -> Node {
    Node {
        align_items: AlignItems::Center,
        column_gap: Val::Rem(0.4),
        padding: UiRect::horizontal(Val::Rem(0.3)),
        ..default()
    }
}

/// The name, language and members-left columns of one list line.
fn columns(
    parent: &mut ChildSpawnerCommands,
    name: &str,
    language: &str,
    left: &str,
    color: Color,
) {
    parent.spawn((
        Node {
            flex_grow: 1.0,
            ..default()
        },
        children![text(name.to_string(), color)],
    ));
    for value in [language, left] {
        parent.spawn((
            Node {
                width: Val::Rem(3.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            children![text(value.to_string(), color)],
        ));
    }
}

type ListFilter = (With<ListPanel>, Without<FilterPanel>);
type FilterFilter = (With<FilterPanel>, Without<ListPanel>);

#[derive(PartialEq)]
struct Shown {
    rows: Vec<ConciergeListingRow>,
    cursor: usize,
    list: ListCursor,
}

fn update_panels(
    mut commands: Commands,
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    mut shown: Local<Option<Shown>>,
    mut list: Query<&mut Node, ListFilter>,
    mut filter: Query<&mut Node, FilterFilter>,
    list_body: Query<Entity, With<ListBody>>,
    filter_body: Query<Entity, With<FilterBody>>,
) {
    let open = scene
        .snapshot
        .dialog
        .as_ref()
        .is_some_and(|d| d.concierge_list);
    let want = if open { Display::Flex } else { Display::None };
    for mut node in list.iter_mut() {
        if node.display != want {
            node.display = want;
        }
    }
    for mut node in filter.iter_mut() {
        if node.display != want {
            node.display = want;
        }
    }
    let cursor = match &*mode {
        InputMode::Dialog(cursor) => Some((cursor.cursor as usize, cursor.list)),
        _ => None,
    };
    let next = cursor.filter(|_| open).map(|(cursor, list)| Shown {
        rows: scene.snapshot.concierge_listing.clone(),
        cursor,
        list,
    });
    if *shown == next {
        return;
    }
    let (Ok(list_body), Ok(filter_body)) = (list_body.single(), filter_body.single()) else {
        return;
    };
    *shown = next;
    commands.entity(list_body).despawn_children();
    commands.entity(filter_body).despawn_children();
    let Some(view) = shown.as_ref() else {
        return;
    };
    let rows = visible_rows(&view.rows, view.list.filter);
    let on_row = view.cursor.min(rows.len());
    commands.entity(list_body).with_children(|p| {
        p.spawn(text(TITLE, theme::TITLE));
        let header_on = on_row == 0 && !view.list.in_filter;
        let header_bg = if header_on {
            theme::CURSOR_BG
        } else {
            Color::NONE
        };
        p.spawn((row_node(), BackgroundColor(header_bg)))
            .with_children(|row| columns(row, "Linkshell", "Lang", "Left", theme::TITLE));
        for (i, entry) in rows.iter().enumerate() {
            let on_cursor = i + 1 == on_row && !view.list.in_filter;
            let color = if on_cursor {
                theme::CURSOR
            } else {
                theme::TEXT
            };
            let mut line = p.spawn(row_node());
            if on_cursor {
                line.insert(BackgroundColor(theme::CURSOR_BG));
            }
            line.with_children(|row| {
                row.spawn((
                    Node {
                        width: Val::Rem(0.9),
                        height: Val::Rem(0.9),
                        border_radius: BorderRadius::all(Val::Rem(0.45)),
                        ..default()
                    },
                    BackgroundColor(shell_color(entry.color)),
                ));
                columns(
                    row,
                    &entry.name,
                    language_letter(entry.language),
                    &entry.members_left.to_string(),
                    color,
                );
            });
        }
    });
    commands.entity(filter_body).with_children(|p| {
        p.spawn(text(format!("+ : {FILTER_TITLE}"), theme::TITLE));
        for (i, (label, _)) in FILTER_ROWS.iter().enumerate() {
            let on_cursor = view.list.in_filter && i == view.list.filter_cursor;
            let selected = i == view.list.filter;
            let color = if on_cursor || selected {
                theme::CURSOR
            } else {
                theme::TEXT
            };
            let mut line = p.spawn(row_node());
            if on_cursor {
                line.insert(BackgroundColor(theme::CURSOR_BG));
            }
            line.with_child(text(*label, color));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(slot: u8, language: ConciergeLanguageView) -> ConciergeListingRow {
        ConciergeListingRow {
            slot,
            group_id: u32::from(slot) + 100,
            name: format!("Shell{slot}"),
            color: 0x0FFF,
            language: Some(language),
            members_left: 3,
        }
    }

    #[test]
    fn the_language_filter_keeps_slot_order() {
        let rows = vec![
            row(0, ConciergeLanguageView::English),
            row(1, ConciergeLanguageView::Japanese),
            row(4, ConciergeLanguageView::English),
        ];
        let slots = |filter| {
            visible_rows(&rows, filter)
                .iter()
                .map(|r| r.slot)
                .collect::<Vec<_>>()
        };
        assert_eq!(slots(0), [0, 1, 4]);
        assert_eq!(slots(2), [0, 4]);
        assert_eq!(slots(3), [0u8; 0]);
    }

    #[test]
    fn the_colour_nibbles_are_red_green_blue() {
        assert_eq!(shell_color(0xF0F0), Color::srgb_u8(0, 255, 0));
        assert_eq!(shell_color(0x0FFF), Color::srgb_u8(255, 255, 255));
    }
}
