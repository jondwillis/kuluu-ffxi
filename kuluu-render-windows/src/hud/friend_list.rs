//! Communication > Friend List (kuluu-next-gw6l). The reference opens three
//! views from a three-row list: To List, Messages and Online Stat. Without a
//! friend service the views show their empty texts. Service-backed lists,
//! requests and delivery are separate discovery.

use bevy::prelude::*;

use crate::hud::chrome::menu_frame;
use crate::hud::list_view;
use crate::hud::menu::DynamicMenu;
use crate::hud::menu_cell_art::{self, MenuCellCursor, FOCUS_TINT};
use crate::hud::pixel_shape;
use crate::hud::style::{self, space, text_size, theme, Length};
use crate::hud::typography::MenuLabelFace;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
pub use kuluu_render_ui::menu_nav::FriendView;

/// Rows of the Friend List menu, in reference order.
pub const FRIEND_LIST_ENTRIES: &[&str] = &["To List", "Messages", "Online Stat."];
pub const TO_LIST_HELP: &str = "Edit Friend List.";
pub const MESSAGES_HELP: &str = "View PlayOnline messages.";
pub const ONLINE_STAT_HELP: &str = "Change your online status.";
pub const EMPTY_LIST_TEXT: &str = "No friends registered.";
pub const HANDLE_TITLE: &str = "Handle";
pub const STATUS_TITLE: &str = "Status";
/// Shown until the service reports the player's own ID.
pub const UNREGISTERED_ID: &str = "FFXI ID:00-0";
pub const MESSAGE_COLUMNS: [&str; 4] = ["From", "To", "Type", "Date"];
/// The reference list text colour for the empty notice.
const EMPTY_TEXT: Color = Color::srgb_u8(255, 160, 200);
const CHOOSER_HEIGHT: Length = Length::points(64.0);
/// The pitch of the chooser's three choices.
const CHOICE_WIDTH: Length = Length::points(104.0);
const CHOICE_ICON: Length = Length::points(32.0);
const CHOICE_TOP: Length = Length::points(7.0);
const CHOICE_GAP: Length = Length::points(4.0);
const STAR_SIZE: f32 = 14.0;
/// The star straddles the lower edge of the choice icon.
const STAR_TOP: Length = Length::points(32.0);
/// Choice glyphs, on the icon's point grid.
const PULSE_SPANS: &[pixel_shape::Span] = &[
    [4.0, 15.0, 6.0, 3.0],
    [9.0, 11.0, 3.0, 6.0],
    [11.0, 7.0, 3.0, 6.0],
    [14.0, 11.0, 3.0, 8.0],
    [16.0, 17.0, 3.0, 8.0],
    [19.0, 15.0, 3.0, 6.0],
    [21.0, 15.0, 7.0, 3.0],
];
const DOT_SPANS: &[pixel_shape::Span] = &[
    [6.0, 14.0, 4.0, 4.0],
    [14.0, 14.0, 4.0, 4.0],
    [22.0, 14.0, 4.0, 4.0],
];
const STAR_SPANS: &[pixel_shape::Span] = &[
    [6.0, 0.0, 2.0, 2.0],
    [5.0, 2.0, 4.0, 2.0],
    [0.0, 4.0, 14.0, 2.0],
    [2.0, 6.0, 10.0, 2.0],
    [3.0, 8.0, 8.0, 2.0],
    [2.0, 10.0, 4.0, 2.0],
    [8.0, 10.0, 4.0, 2.0],
    [1.0, 12.0, 3.0, 2.0],
    [10.0, 12.0, 3.0, 2.0],
];
/// Menu row badge glyphs, on the badge's point grid.
const LIST_BADGE: &[pixel_shape::Span] = &[
    [3.0, 4.0, 2.0, 1.0],
    [6.0, 4.0, 6.0, 1.0],
    [3.0, 7.0, 2.0, 1.0],
    [6.0, 7.0, 6.0, 1.0],
    [3.0, 10.0, 2.0, 1.0],
    [6.0, 10.0, 6.0, 1.0],
];
const MESSAGE_BADGE: &[pixel_shape::Span] = &[
    [4.0, 3.0, 7.0, 1.0],
    [3.0, 4.0, 9.0, 5.0],
    [4.0, 9.0, 7.0, 1.0],
    [5.0, 10.0, 2.0, 1.0],
    [5.0, 11.0, 1.0, 1.0],
];
const PULSE_BADGE: &[pixel_shape::Span] = &[
    [2.0, 7.0, 3.0, 1.0],
    [5.0, 5.0, 1.0, 3.0],
    [6.0, 3.0, 1.0, 3.0],
    [7.0, 4.0, 1.0, 7.0],
    [8.0, 9.0, 1.0, 3.0],
    [9.0, 7.0, 1.0, 3.0],
    [10.0, 7.0, 3.0, 1.0],
];
const DISC_RIM: Length = Length::points(3.0);
/// Disc face, rim and glyph of a chooser icon.
#[derive(Debug, Clone, Copy, PartialEq)]
struct DiscInks {
    face: Color,
    rim: Color,
    glyph: Color,
}
const PLAIN_DISC: DiscInks = DiscInks {
    face: theme::STATUS_DISC,
    rim: Color::srgb_u8(45, 101, 172),
    glyph: Color::srgb_u8(75, 130, 212),
};
/// The same icon under the cursor, where the reference tints every part of it orange.
const CURSOR_DISC: DiscInks = DiscInks {
    face: Color::srgb_u8(242, 170, 120),
    rim: Color::srgb_u8(34, 64, 84),
    glyph: Color::srgb_u8(70, 86, 98),
};
const STAR_COLOR: Color = Color::srgb_u8(230, 196, 70);
/// Message column widths, from the reference column starts (8, 88, 160, 224
/// points into the pane). The last column takes the rest.
const MESSAGE_COLUMN_WIDTHS: [Length; 3] = [
    Length::points(80.0),
    Length::points(72.0),
    Length::points(64.0),
];
const HEADER_INSET: Length = Length::points(8.0);
/// The empty notice stands one row and a half below the cursor row.
const EMPTY_NOTICE_GAP: Length = Length::points(8.0);
const EMPTY_NOTICE_INSET: Length = Length::points(36.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnlineStatus {
    #[default]
    Online,
    Away,
    Invisible,
}

impl OnlineStatus {
    pub const ALL: [Self; 3] = [Self::Online, Self::Away, Self::Invisible];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Online => "Online",
            Self::Away => "Away",
            Self::Invisible => "Invisible",
        }
    }

    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendEntry {
    pub handle: String,
    pub ffxi_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FriendMessage {
    pub from: String,
    pub to: String,
    pub kind: String,
    pub date: String,
}

/// Friend data as the active source publishes it. The default is the
/// observed empty local baseline.
#[derive(Resource, Debug, Clone, Default)]
pub struct FriendListState {
    pub own_id: Option<String>,
    pub entries: Vec<FriendEntry>,
    pub messages: Vec<FriendMessage>,
    pub online: OnlineStatus,
}

/// The badge glyph of a Friend List menu row: a list, a speech balloon, and
/// the pulse line of the online status.
pub(super) fn row_badge(row: usize) -> Option<&'static [pixel_shape::Span]> {
    FriendView::from_row(row).map(|view| match view {
        FriendView::ToList => LIST_BADGE,
        FriendView::Messages => MESSAGE_BADGE,
        FriendView::OnlineStat => PULSE_BADGE,
    })
}

/// The help bar's title box over the To List and Messages views: the FFXI ID
/// on two lines. The box is captioned [`HANDLE_TITLE`].
pub fn handle_box_text(state: &FriendListState) -> String {
    state
        .own_id
        .as_deref()
        .unwrap_or(UNREGISTERED_ID)
        .replacen(' ', "\n", 1)
}

/// Whether the help bar shows the handle box for this level.
pub fn shows_handle_box(kind: MenuKind) -> bool {
    matches!(
        kind,
        MenuKind::FriendView(FriendView::ToList | FriendView::Messages)
    )
}

/// Help-bar title and hint of a Friend List level.
pub fn help_for(kind: MenuKind, cursor: usize) -> (&'static str, String) {
    match kind {
        MenuKind::FriendList => (
            "Friend List",
            match FriendView::from_row(cursor) {
                Some(FriendView::ToList) => TO_LIST_HELP,
                Some(FriendView::Messages) => MESSAGES_HELP,
                Some(FriendView::OnlineStat) => ONLINE_STAT_HELP,
                None => "",
            }
            .to_string(),
        ),
        MenuKind::FriendView(FriendView::OnlineStat) => (
            STATUS_TITLE,
            OnlineStatus::from_index(cursor)
                .unwrap_or_default()
                .label()
                .to_string(),
        ),
        _ => (HANDLE_TITLE, String::new()),
    }
}

#[derive(Component)]
pub(super) struct FriendPanel;
#[derive(Component)]
struct FriendPanelBody;
#[derive(Component)]
struct FriendChooser;
#[derive(Component)]
struct ChooserChoice(usize);
#[derive(Component)]
struct ChooserMark(usize);
#[derive(Component)]
struct PanePointer;
#[derive(Component)]
struct ChooserIcon(usize);

/// The glyph on a chooser icon, recoloured with its disc.
#[derive(Component)]
struct ChooserGlyph(usize);

/// Draws the three views and tells the Communication list to offer the row.
/// Omitting it leaves Emote List as the only Communication row.
pub struct FriendListPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl FriendListPresentationPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for FriendListPresentationPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_cell_art::MenuCellArtPlugin>() {
            app.add_plugins(menu_cell_art::MenuCellArtPlugin);
        }
        app.init_resource::<FriendListState>()
            .init_resource::<DynamicMenu>()
            .add_systems(self.spawn_schedule, spawn_friend_panels)
            .add_systems(Update, update_friend_panels);
        app.world_mut().resource_mut::<DynamicMenu>().friend_list = true;
    }
}

fn spawn_friend_panels(mut commands: Commands) {
    let (mut node, bg, chrome) = menu_frame();
    node.position_type = PositionType::Absolute;
    node.top = space::BELOW_TOP_ROW.val();
    node.left = space::MARGIN.val();
    node.width = space::LIST_PANE_WIDTH.val();
    node.min_height = space::LIST_PANE_HEIGHT.val();
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            FriendPanel,
            crate::hud::item_screen::CoversCompassClock,
            node,
            bg,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                FriendPanelBody,
                Node {
                    flex_direction: FlexDirection::Column,
                    width: Val::Percent(100.0),
                    ..default()
                },
            ));
        });

    let (mut node, bg, chrome) = menu_frame();
    node.position_type = PositionType::Absolute;
    node.top = space::BELOW_TOP_ROW.val();
    // Abuts the Friend List rows, as the reference chooser does.
    node.right = space::MARGIN
        .plus(space::PANEL_WIDTH)
        .plus(space::GUTTER)
        .val();
    node.width = space::LIST_PANE_WIDTH.val();
    node.height = CHOOSER_HEIGHT.val();
    // The choices set their own top inset, and the frame's padding would push their labels onto the
    // bottom edge.
    node.padding = UiRect::ZERO;
    node.flex_direction = FlexDirection::Row;
    node.justify_content = JustifyContent::Center;
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            FriendChooser,
            node,
            bg,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            for (i, status) in OnlineStatus::ALL.into_iter().enumerate() {
                spawn_choice(p, i, status);
            }
        });
}

/// One choice: a Kuluu-owned icon and glyph, the current-choice star over its
/// lower edge, and the label.
fn spawn_choice(parent: &mut ChildSpawnerCommands, i: usize, status: OnlineStatus) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            width: CHOICE_WIDTH.val(),
            padding: UiRect::top(CHOICE_TOP.val()),
            row_gap: CHOICE_GAP.val(),
            ..default()
        })
        .with_children(|c| {
            c.spawn((
                ChooserIcon(i),
                MenuCellCursor::Hidden,
                Node {
                    width: CHOICE_ICON.val(),
                    height: CHOICE_ICON.val(),
                    flex_shrink: 0.0,
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    border: UiRect::all(DISC_RIM.val()),
                    border_radius: BorderRadius::all(Val::Percent(50.0)),
                    ..default()
                },
                BackgroundColor(PLAIN_DISC.face),
                BorderColor::all(PLAIN_DISC.rim),
            ))
            .with_children(|icon| {
                menu_cell_art::spawn_list_pointer_anchor(icon);
                icon.spawn((
                    ChooserGlyph(i),
                    Node {
                        flex_shrink: 0.0,
                        ..default()
                    },
                ))
                .with_children(|glyph| spawn_choice_glyph(glyph, status));
            });
            c.spawn((
                ChooserChoice(i),
                MenuLabelFace,
                Text::new(status.label()),
                style::text_font(text_size::VALUE),
                TextColor(theme::TEXT),
                style::text_outline(),
            ));
            c.spawn((
                ChooserMark(i),
                Node {
                    position_type: PositionType::Absolute,
                    top: STAR_TOP.val(),
                    ..default()
                },
                Visibility::Hidden,
            ))
            .with_children(|mark| {
                pixel_shape::spawn_shape(mark, STAR_SIZE, STAR_SIZE, STAR_SPANS, STAR_COLOR);
            });
        });
}

fn spawn_choice_glyph(icon: &mut ChildSpawnerCommands, status: OnlineStatus) {
    let size = CHOICE_ICON.pt();
    match status {
        OnlineStatus::Online => {
            pixel_shape::spawn_shape(icon, size, size, PULSE_SPANS, PLAIN_DISC.glyph)
        }
        OnlineStatus::Away => {
            pixel_shape::spawn_shape(icon, size, size, DOT_SPANS, PLAIN_DISC.glyph)
        }
        OnlineStatus::Invisible => {
            icon.spawn((
                Text::new("?"),
                style::text_font(CHOICE_ICON.times(0.75)),
                TextColor(PLAIN_DISC.glyph),
            ));
        }
    }
}

fn open_view(mode: &InputMode) -> Option<(FriendView, usize)> {
    match mode {
        InputMode::Menu(stack) => stack.current().and_then(|l| match l.kind {
            MenuKind::FriendView(view) => Some((view, l.cursor)),
            _ => None,
        }),
        _ => None,
    }
}

fn text_line(parent: &mut ChildSpawnerCommands, text: impl Into<String>, color: Color) -> Entity {
    parent
        .spawn((
            Text::new(text),
            style::text_font(text_size::NAME),
            TextColor(color),
        ))
        .id()
}

#[derive(bevy::ecs::system::SystemParam)]
struct FriendNodes<'w, 's> {
    panel: Query<'w, 's, &'static mut Node, (With<FriendPanel>, Without<FriendChooser>)>,
    chooser: Query<'w, 's, &'static mut Node, (With<FriendChooser>, Without<FriendPanel>)>,
    body: Query<'w, 's, Entity, With<FriendPanelBody>>,
    marks: Query<'w, 's, (&'static ChooserMark, &'static mut Visibility)>,
    choices: Query<'w, 's, (&'static ChooserChoice, &'static mut TextColor)>,
    glyphs: Query<'w, 's, (Entity, &'static ChooserGlyph)>,
    glyph_parts: Query<'w, 's, &'static Children>,
    glyph_fills: Query<'w, 's, &'static mut BackgroundColor, Without<ChooserIcon>>,
    glyph_texts: Query<'w, 's, &'static mut TextColor, Without<ChooserChoice>>,
    icons: Query<
        'w,
        's,
        (
            &'static ChooserIcon,
            &'static mut BackgroundColor,
            &'static mut BorderColor,
            &'static mut MenuCellCursor,
        ),
    >,
}

fn update_friend_panels(
    mut commands: Commands,
    mode: Res<InputMode>,
    state: Res<FriendListState>,
    mut shown: Local<Option<(FriendView, usize, FriendListState)>>,
    mut nodes: FriendNodes,
) {
    let FriendNodes {
        panel,
        chooser,
        body,
        marks,
        choices,
        icons,
        glyphs,
        glyph_parts,
        glyph_fills,
        glyph_texts,
    } = &mut nodes;
    let open = open_view(&mode);
    let list_view = open.filter(|(v, _)| *v != FriendView::OnlineStat);
    let status_view = open.filter(|(v, _)| *v == FriendView::OnlineStat);
    if let Ok(mut node) = panel.single_mut() {
        let want = if list_view.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    if let Ok(mut node) = chooser.single_mut() {
        let want = if status_view.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    let disc_inks = |index: usize| {
        if status_view.is_some_and(|(_, cursor)| cursor == index) {
            (CURSOR_DISC, MenuCellCursor::Side)
        } else {
            (PLAIN_DISC, MenuCellCursor::Hidden)
        }
    };
    for (icon, mut fill, mut rim, mut pointer) in icons.iter_mut() {
        let (inks, want) = disc_inks(icon.0);
        fill.set_if_neq(BackgroundColor(inks.face));
        rim.set_if_neq(BorderColor::all(inks.rim));
        pointer.set_if_neq(want);
    }
    for (root, glyph) in glyphs.iter() {
        let ink = disc_inks(glyph.0).0.glyph;
        for part in glyph_parts.iter_descendants(root) {
            // Every node has a background; only the drawn rectangles take the ink.
            if let Ok(mut fill) = glyph_fills.get_mut(part) {
                if fill.0 != Color::NONE {
                    fill.set_if_neq(BackgroundColor(ink));
                }
            }
            if let Ok(mut text) = glyph_texts.get_mut(part) {
                text.set_if_neq(TextColor(ink));
            }
        }
    }
    if let Some((_, cursor)) = status_view {
        for (mark, mut visibility) in marks.iter_mut() {
            let want = if OnlineStatus::from_index(mark.0) == Some(state.online) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if *visibility != want {
                *visibility = want;
            }
        }
        for (choice, mut color) in choices.iter_mut() {
            let want = if choice.0 == cursor {
                FOCUS_TINT
            } else {
                theme::TEXT
            };
            if color.0 != want {
                color.0 = want;
            }
        }
    }
    let key = list_view.map(|(v, c)| (v, c, (*state).clone()));
    let unchanged = match (&*shown, &key) {
        (Some((v, c, s)), Some((nv, nc, ns))) => {
            v == nv && c == nc && s.entries == ns.entries && s.messages == ns.messages
        }
        (None, None) => true,
        _ => false,
    };
    if unchanged {
        return;
    }
    *shown = key;
    let Ok(body) = body.single() else {
        return;
    };
    commands.entity(body).despawn_children();
    let Some((view, cursor)) = list_view else {
        return;
    };
    let state = state.clone();
    commands.entity(body).with_children(|p| match view {
        FriendView::ToList => {
            if state.entries.is_empty() {
                p.spawn(pointed_row()).with_children(spawn_pane_pointer);
                p.spawn(Node {
                    margin: UiRect::new(
                        EMPTY_NOTICE_INSET.val(),
                        Val::ZERO,
                        EMPTY_NOTICE_GAP.val(),
                        Val::ZERO,
                    ),
                    ..default()
                })
                .with_children(|notice| {
                    text_line(notice, EMPTY_LIST_TEXT, EMPTY_TEXT);
                });
            }
            let cursor = cursor.min(state.entries.len().saturating_sub(1));
            for (i, e) in state.entries.iter().enumerate() {
                let mut node = pointed_row();
                node.padding = UiRect::horizontal(HEADER_INSET.val());
                list_view::spawn_name_row(p, node, i == cursor).with_children(|row| {
                    if i == cursor {
                        spawn_pane_pointer(row);
                    }
                    text_line(row, format!("{}  {}", e.handle, e.ffxi_id), theme::TEXT);
                });
            }
        }
        FriendView::Messages => {
            p.spawn(message_row()).with_children(|header| {
                // The reference opens with the column header selected.
                list_view::spawn_column_header_bar(header, true);
                spawn_pane_pointer(header);
                spawn_message_columns(header, MESSAGE_COLUMNS);
            });
            for m in &state.messages {
                p.spawn(message_row()).with_children(|row| {
                    spawn_message_columns(row, [&m.from, &m.to, &m.kind, &m.date]);
                });
            }
        }
        FriendView::OnlineStat => {}
    });
}

/// A list row that leaves the pane pointer, which hangs outside it, unclipped.
fn pointed_row() -> Node {
    Node {
        overflow: Overflow::visible(),
        ..list_view::row_node()
    }
}

fn message_row() -> Node {
    Node {
        column_gap: Val::ZERO,
        padding: UiRect::left(HEADER_INSET.val()),
        ..pointed_row()
    }
}

/// The shared pointer at the pane's left edge, beside the cursor row.
fn spawn_pane_pointer(row: &mut ChildSpawnerCommands) {
    row.spawn((
        PanePointer,
        MenuCellCursor::Side,
        Node {
            position_type: PositionType::Absolute,
            left: Val::ZERO,
            top: Val::ZERO,
            height: Val::Percent(100.0),
            ..default()
        },
    ))
    .with_children(menu_cell_art::spawn_list_pointer_anchor);
}

fn spawn_message_columns(row: &mut ChildSpawnerCommands, values: [impl AsRef<str>; 4]) {
    for (column, value) in values.iter().enumerate() {
        let node = match MESSAGE_COLUMN_WIDTHS.get(column) {
            Some(width) => Node {
                width: width.val(),
                flex_shrink: 0.0,
                ..default()
            },
            None => Node {
                flex_grow: 1.0,
                ..default()
            },
        };
        row.spawn(node).with_children(|cell| {
            text_line(cell, value.as_ref(), theme::TEXT);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::chrome::PanelChrome;
    use crate::hud::menu::{entries_for, COMM_EMOTE_LIST, COMM_FRIEND_LIST};
    use kuluu_render_ui::input_mode::MenuStack;

    fn view_app(view: FriendView, cursor: usize) -> App {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::FriendView(view));
        if let Some(level) = stack.levels.last_mut() {
            level.cursor = cursor;
        }
        let mut app = App::new();
        app.insert_resource(InputMode::Menu(stack))
            .init_resource::<FriendListState>()
            .add_systems(Startup, spawn_friend_panels)
            .add_systems(Update, update_friend_panels);
        app.update();
        app
    }

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<super::FriendPanel, _>(
            super::spawn_friend_panels,
        );
    }

    #[test]
    fn both_panels_are_menu_windows() {
        let mut app = view_app(FriendView::ToList, 0);
        let mut chromes = app.world_mut().query::<&PanelChrome>();
        let menu: Vec<bool> = chromes
            .iter(app.world())
            .map(PanelChrome::is_menu_window)
            .collect();
        assert_eq!(menu, [true, true]);
    }

    #[test]
    fn the_messages_header_takes_the_shared_row_bar() {
        let mut app = view_app(FriendView::Messages, 0);
        let mut bars = app.world_mut().query::<&list_view::ListRowBar>();
        assert_eq!(bars.iter(app.world()).count(), 1);
    }

    #[test]
    fn the_shared_pointer_follows_the_chooser_cursor() {
        let mut app = view_app(FriendView::OnlineStat, 1);
        let pointed = |app: &mut App| {
            let mut icons = app.world_mut().query::<(&ChooserIcon, &MenuCellCursor)>();
            icons
                .iter(app.world())
                .filter(|(_, pointer)| **pointer == MenuCellCursor::Side)
                .map(|(icon, _)| icon.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(pointed(&mut app), [1]);
        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(pointed(&mut app), [0usize; 0]);
    }

    #[test]
    fn the_cursor_tints_a_chooser_disc_and_its_glyph() {
        let mut app = view_app(FriendView::OnlineStat, 1);
        let world = app.world_mut();
        let mut icons = world.query::<(&ChooserIcon, &BackgroundColor, &BorderColor)>();
        for (icon, face, rim) in icons.iter(world) {
            let inks = if icon.0 == 1 { CURSOR_DISC } else { PLAIN_DISC };
            assert_eq!(face.0, inks.face);
            assert_eq!(*rim, BorderColor::all(inks.rim));
        }
        let mut glyphs = world.query::<(Entity, &ChooserGlyph)>();
        let glyphs: Vec<(Entity, usize)> = glyphs.iter(world).map(|(e, g)| (e, g.0)).collect();
        assert_eq!(glyphs.len(), OnlineStatus::ALL.len());
        for (root, index) in glyphs {
            let inks = if index == 1 { CURSOR_DISC } else { PLAIN_DISC };
            let mut stack = vec![root];
            let mut inked = 0;
            while let Some(entity) = stack.pop() {
                let ink = world
                    .get::<BackgroundColor>(entity)
                    .map(|fill| fill.0)
                    .filter(|fill| *fill != Color::NONE)
                    .or_else(|| world.get::<TextColor>(entity).map(|text| text.0));
                if let Some(ink) = ink {
                    assert_eq!(ink, inks.glyph);
                    inked += 1;
                }
                if let Some(children) = world.get::<Children>(entity) {
                    stack.extend(children.iter());
                }
            }
            assert!(inked > 0);
        }
    }

    fn pane_pointers(app: &mut App) -> usize {
        let mut q = app.world_mut().query::<&PanePointer>();
        q.iter(app.world()).count()
    }

    #[test]
    fn the_pane_pointer_stands_on_one_row_of_each_list_view() {
        // While the menu itself holds the cursor, the pane draws none.
        let mut app = view_app(FriendView::ToList, 0);
        app.insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::FriendList)));
        app.update();
        assert_eq!(pane_pointers(&mut app), 0);
        for view in [FriendView::ToList, FriendView::Messages] {
            let mut app = view_app(view, 0);
            assert_eq!(pane_pointers(&mut app), 1, "{view:?}");
            app.insert_resource(InputMode::World);
            app.update();
            assert_eq!(pane_pointers(&mut app), 0, "{view:?}");
        }
    }

    #[test]
    fn the_list_pane_takes_the_shared_pane_size_and_the_chooser_its_width() {
        let mut app = view_app(FriendView::ToList, 0);
        let mut panels = app.world_mut().query_filtered::<&Node, With<FriendPanel>>();
        let panel = panels.single(app.world()).unwrap();
        assert_eq!(panel.width, space::LIST_PANE_WIDTH.val());
        assert_eq!(panel.min_height, space::LIST_PANE_HEIGHT.val());
        let mut choosers = app
            .world_mut()
            .query_filtered::<&Node, With<FriendChooser>>();
        let chooser = choosers.single(app.world()).unwrap();
        assert_eq!(chooser.width, space::LIST_PANE_WIDTH.val());
        assert_eq!(chooser.padding, UiRect::ZERO, "only CHOICE_TOP insets it");
    }

    #[test]
    fn only_the_current_status_shows_the_star() {
        let mut app = view_app(FriendView::OnlineStat, 2);
        let mut marks = app.world_mut().query::<(&ChooserMark, &Visibility)>();
        let shown: Vec<usize> = marks
            .iter(app.world())
            .filter(|(_, v)| **v == Visibility::Inherited)
            .map(|(mark, _)| mark.0)
            .collect();
        assert_eq!(shown, [0]);
    }

    #[test]
    fn every_friend_list_menu_row_has_its_own_badge() {
        let badges: Vec<_> = (0..FRIEND_LIST_ENTRIES.len())
            .map(|row| row_badge(row).expect("a badge"))
            .collect();
        assert_ne!(badges[0], badges[1]);
        assert_ne!(badges[1], badges[2]);
        assert_eq!(row_badge(FRIEND_LIST_ENTRIES.len()), None);
        let inside = crate::hud::menu_list::BADGE_SIZE.pt();
        assert!(badges
            .iter()
            .flat_map(|glyph| glyph.iter())
            .all(|[x, y, w, h]| x + w <= inside && y + h <= inside));
    }

    #[test]
    fn the_handle_box_splits_the_id_over_two_lines() {
        assert_eq!(
            handle_box_text(&FriendListState::default()),
            "FFXI\nID:00-0"
        );
        assert!(shows_handle_box(MenuKind::FriendView(FriendView::Messages)));
        assert!(!shows_handle_box(MenuKind::FriendView(
            FriendView::OnlineStat
        )));
        assert!(!shows_handle_box(MenuKind::FriendList));
    }

    #[test]
    fn communication_lists_friend_list_first_only_with_its_owner() {
        let mut app = App::new();
        app.add_plugins(FriendListPresentationPlugin::new(Startup));
        let dynamic = app.world().resource::<DynamicMenu>();
        assert_eq!(
            entries_for(MenuKind::Communication, false, dynamic),
            [COMM_FRIEND_LIST, COMM_EMOTE_LIST]
        );
        assert_eq!(
            entries_for(MenuKind::Communication, false, &DynamicMenu::default()),
            [COMM_EMOTE_LIST]
        );
    }

    #[test]
    fn the_online_stat_view_offers_the_three_choices() {
        let dynamic = DynamicMenu::default();
        assert_eq!(
            entries_for(
                MenuKind::FriendView(FriendView::OnlineStat),
                false,
                &dynamic
            ),
            ["Online", "Away", "Invisible"]
        );
        assert_eq!(
            help_for(MenuKind::FriendView(FriendView::OnlineStat), 1),
            (STATUS_TITLE, "Away".to_string())
        );
        assert_eq!(help_for(MenuKind::FriendList, 0).1, TO_LIST_HELP);
    }
}
