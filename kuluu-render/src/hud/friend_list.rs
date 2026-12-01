//! Communication > Friend List (kuluu-next-gw6l). The reference opens three
//! views from a three-row list: To List, Messages and Online Stat. Without a
//! friend service the views show their empty texts. Service-backed lists,
//! requests and delivery are separate discovery.

use bevy::prelude::*;

use crate::hud::menu::DynamicMenu;
use crate::hud::style::{self, space, text_size, theme};
use crate::input_mode::{InputMode, MenuKind};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FriendView {
    ToList,
    Messages,
    OnlineStat,
}

impl FriendView {
    /// The Friend List row that opens this view.
    pub const fn row(self) -> usize {
        match self {
            Self::ToList => 0,
            Self::Messages => 1,
            Self::OnlineStat => 2,
        }
    }

    pub const fn from_row(row: usize) -> Option<Self> {
        match row {
            0 => Some(Self::ToList),
            1 => Some(Self::Messages),
            2 => Some(Self::OnlineStat),
            _ => None,
        }
    }
}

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
        app.init_resource::<FriendListState>()
            .init_resource::<DynamicMenu>()
            .add_systems(self.spawn_schedule, spawn_friend_panels)
            .add_systems(Update, update_friend_panels);
        app.world_mut().resource_mut::<DynamicMenu>().friend_list = true;
    }
}

fn spawn_friend_panels(mut commands: Commands) {
    let (mut node, bg, border) = style::window_frame();
    node.position_type = PositionType::Absolute;
    node.top = space::BELOW_TOP_ROW.val();
    node.left = space::MARGIN.val();
    node.width = Val::Rem(23.0);
    node.min_height = Val::Rem(15.5);
    node.row_gap = Val::Rem(0.4);
    node.display = Display::None;
    commands
        .spawn((
            crate::components::InGameEntity,
            FriendPanel,
            crate::hud::chrome::PanelChrome::PLAIN,
            node,
            bg,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                FriendPanelBody,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Rem(0.4),
                    ..default()
                },
            ));
        });

    let (mut node, bg, border) = style::window_frame();
    node.position_type = PositionType::Absolute;
    node.top = space::BELOW_TOP_ROW.val();
    // Abuts the Friend List rows, as the reference chooser does.
    node.right = Val::Rem(12.4);
    node.flex_direction = FlexDirection::Row;
    node.column_gap = Val::Rem(1.5);
    node.padding = UiRect::axes(Val::Rem(1.0), Val::Rem(0.6));
    node.display = Display::None;
    commands
        .spawn((
            crate::components::InGameEntity,
            FriendChooser,
            crate::hud::chrome::PanelChrome::PLAIN,
            node,
            bg,
            border,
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
                        Node {
                            width: Val::Rem(1.7),
                            height: Val::Rem(1.7),
                            border: UiRect::all(Val::Rem(0.12)),
                            border_radius: BorderRadius::all(Val::Percent(50.0)),
                            ..default()
                        },
                        BackgroundColor(theme::CELL_BG),
                        BorderColor::all(theme::FRAME_EDGE),
                    ));
                    c.spawn((
                        ChooserMark(i),
                        Text::new(""),
                        style::text_font(text_size::BODY.pt()),
                        TextColor(theme::CURSOR),
                    ));
                    c.spawn((
                        ChooserChoice(i),
                        Text::new(status.label()),
                        style::text_font(text_size::BODY.pt()),
                        TextColor(theme::TEXT),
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
    icons: Query<'w, 's, (&'static ChooserIcon, &'static mut BorderColor)>,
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
        for (icon, mut border) in icons.iter_mut() {
            let want = BorderColor::all(if icon.0 == cursor {
                theme::CURSOR
            } else {
                theme::FRAME_EDGE
            });
            if *border != want {
                *border = want;
            }
        }
        for (choice, mut color) in choices.iter_mut() {
            let want = if choice.0 == cursor {
                theme::CURSOR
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
                    text_line(p, format!("{}  {}", e.handle, e.ffxi_id), theme::TEXT);
                }
            }
            FriendView::Messages => {
                p.spawn(Node {
                    column_gap: Val::Rem(1.2),
                    ..default()
                })
                .with_children(|h| {
                    for column in MESSAGE_COLUMNS {
                        text_line(h, column, theme::TITLE);
                    }
                });
                for m in &state.messages {
                    text_line(
                        p,
                        format!("{}  {}  {}  {}", m.from, m.to, m.kind, m.date),
                        theme::TEXT,
                    );
                }
            }
            FriendView::OnlineStat => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu::{entries_for, COMM_EMOTE_LIST, COMM_FRIEND_LIST};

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
