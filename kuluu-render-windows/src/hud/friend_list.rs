//! Communication > Friend List (kuluu-next-gw6l). The reference opens three
//! views from a three-row list: To List, Messages and Online Stat. Without a
//! friend service the views show their empty texts. Service-backed lists,
//! requests and delivery are separate discovery.

use bevy::prelude::*;

use crate::hud::chrome::menu_frame;
use crate::hud::list_view;
use crate::hud::menu::DynamicMenu;
use crate::hud::menu_cell_art::{self, MenuCellCursor, FOCUS_TINT};
use crate::hud::menu_list;
use crate::hud::style::{self, space, text_size, theme};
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
/// The reference list pane and the Online Stat. chooser have one width.
const PANE_WIDTH: Val = Val::Rem(23.0);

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
struct FriendPanel;
#[derive(Component)]
struct FriendPanelBody;
#[derive(Component)]
struct FriendChooser;
#[derive(Component)]
struct ChooserChoice(usize);
#[derive(Component)]
struct ChooserMark(usize);
#[derive(Component)]
struct ChooserIcon(usize);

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
    node.width = PANE_WIDTH;
    node.min_height = Val::Rem(15.5);
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            FriendPanel,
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
    node.width = PANE_WIDTH;
    node.flex_direction = FlexDirection::Row;
    node.justify_content = JustifyContent::Center;
    node.column_gap = Val::Rem(2.5);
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
                p.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    min_width: Val::Rem(4.0),
                    ..default()
                })
                .with_children(|c| {
                    // Kuluu-owned stand-in for the reference's choice icons.
                    c.spawn((
                        ChooserIcon(i),
                        MenuCellCursor::Hidden,
                        Node {
                            width: Val::Rem(1.7),
                            height: Val::Rem(1.7),
                            border_radius: BorderRadius::all(Val::Percent(50.0)),
                            ..default()
                        },
                        menu_list::note_icon_fill(theme::TITLE),
                    ))
                    .with_children(menu_cell_art::spawn_list_pointer_anchor);
                    c.spawn((
                        ChooserMark(i),
                        Text::new(""),
                        style::text_font(text_size::BODY.pt()),
                        TextColor(theme::CURSOR),
                    ));
                    c.spawn((
                        ChooserChoice(i),
                        MenuLabelFace,
                        Text::new(status.label()),
                        style::text_font(text_size::BODY.pt()),
                        TextColor(theme::TEXT),
                        style::text_outline(),
                    ));
                });
            }
        });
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
            style::text_font(text_size::BODY.pt()),
            TextColor(color),
        ))
        .id()
}

#[derive(bevy::ecs::system::SystemParam)]
struct FriendNodes<'w, 's> {
    panel: Query<'w, 's, &'static mut Node, (With<FriendPanel>, Without<FriendChooser>)>,
    chooser: Query<'w, 's, &'static mut Node, (With<FriendChooser>, Without<FriendPanel>)>,
    body: Query<'w, 's, Entity, With<FriendPanelBody>>,
    marks: Query<'w, 's, (&'static ChooserMark, &'static mut Text), Without<ChooserChoice>>,
    choices: Query<'w, 's, (&'static ChooserChoice, &'static mut TextColor)>,
    icons: Query<
        'w,
        's,
        (
            &'static ChooserIcon,
            &'static mut BackgroundGradient,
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
    for (icon, mut fill, mut pointer) in icons.iter_mut() {
        let on_cursor = status_view.is_some_and(|(_, cursor)| cursor == icon.0);
        let (color, want) = if on_cursor {
            (FOCUS_TINT, MenuCellCursor::Side)
        } else {
            (theme::TITLE, MenuCellCursor::Hidden)
        };
        let color = menu_list::note_icon_fill(color);
        if *fill != color {
            *fill = color;
        }
        if *pointer != want {
            *pointer = want;
        }
    }
    if let Some((_, cursor)) = status_view {
        for (mark, mut text) in marks.iter_mut() {
            let want = if OnlineStatus::from_index(mark.0) == Some(state.online) {
                "*"
            } else {
                ""
            };
            if text.0 != want {
                text.0 = want.to_string();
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
        (Some((v, _, s)), Some((nv, _, ns))) => {
            v == nv && s.entries == ns.entries && s.messages == ns.messages && s.own_id == ns.own_id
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
    let Some((view, _)) = list_view else {
        return;
    };
    let own_id = state
        .own_id
        .as_deref()
        .unwrap_or(UNREGISTERED_ID)
        .to_string();
    let state = state.clone();
    commands.entity(body).with_children(|p| {
        text_line(p, own_id, theme::MUTED);
        match view {
            FriendView::ToList => {
                if state.entries.is_empty() {
                    text_line(p, EMPTY_LIST_TEXT, EMPTY_TEXT);
                }
                for e in &state.entries {
                    p.spawn(list_view::row_node()).with_children(|row| {
                        text_line(row, format!("{}  {}", e.handle, e.ffxi_id), theme::TEXT);
                    });
                }
            }
            FriendView::Messages => {
                p.spawn(Node {
                    column_gap: Val::Rem(1.2),
                    ..list_view::row_node()
                })
                .with_children(|header| {
                    // The reference opens with the column header selected.
                    let (bar, node, fill, _) = list_view::row_bar();
                    header.spawn((bar, node, fill, Visibility::Inherited));
                    for column in MESSAGE_COLUMNS {
                        text_line(header, column, theme::TEXT);
                    }
                });
                for m in &state.messages {
                    p.spawn(list_view::row_node()).with_children(|row| {
                        text_line(
                            row,
                            format!("{}  {}  {}  {}", m.from, m.to, m.kind, m.date),
                            theme::TEXT,
                        );
                    });
                }
            }
            FriendView::OnlineStat => {}
        }
    });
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
