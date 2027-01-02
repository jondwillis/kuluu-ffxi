//! Owns the Unity route that Status > Unity opens: the Unity menu, the Unity
//! Information page with its Unity chat setting, the Ranking Information
//! lists, the Unity Lists page, and the c2s 0x118 request
//! that the setting sends. Enter on a Unity of the Unity Lists page asks the
//! player search owner for its members, which opens the Search Results window
//! (docs/unity-lists-observations-20261221.json).
//!
//! Also owns [`UnityNames`], the Unity names of the install's menu text. The
//! Chat selector reads them. The reference flow and its packets are in
//! docs/unity-info-observations-20261201.json.

use bevy::prelude::*;
use ffxi_proto::search::{SearchConditionSet, SearchCriterion};
use kuluu_render::hud::menu::DynamicMenu;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::unity_info::{UnityInfoPresentationAvailable, UnityInfoView};
use kuluu_render::{InputMode, MenuKind, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{PlayerSearchScope, Stage};

use super::chat_availability::{ChatAvailabilitySet, SelfChatAvailability, UnityChatPreference};
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::{PlayerSearchSubmit, SearchFilter, SearchList, SearchOrigin};
use crate::view_native::input::CommandTx;
use crate::view_native::{AppPhase, DatRootRes};

const OWNER: MenuProviderId = MenuProviderId("native-unity");

/// The Unity Information page.
pub const INFO_PAGE: MenuPageId = kuluu_render::hud::unity_info::UNITY_INFO_PAGE;
use kuluu_render::hud::unity_info::{LIST_PAGES, LIST_TITLES, RANKING_PAGE};

const RANKING_HEADING: &str = "Ranking Information";

/// The Unity Lists page.
pub(super) const LISTS_PAGE: MenuPageId = MenuPageId(5);
const LISTS_HEADING: &str = "Unity Lists";
const LISTS_HELP: &str = "Select a Unity.";
/// The first row names the player's own Unity, whatever it is.
const OWN_UNITY_LABEL: &str = "Unity";
/// Rows of the Unity Lists page drawn at once. It scrolls one row at a time.
const LISTS_VISIBLE_ROWS: u8 = 5;

/// The menu text entry of "no Unity". Entries 419 to 429 name Unity 1 to 11.
const NO_UNITY_ENTRY: u16 = 418;
const UNITY_COUNT: u8 = 11;
/// What the Unity Information page shows for no Unity. The reference page
/// draws "None" there, not the menu text "No Unity" that the Chat selector uses.
const NO_UNITY_PAGE_NAME: &str = "None";
/// What the ranking rows show with no Unity.
const NO_RANKING: &str = "--";
const PREPARING_LINES: [&str; 2] = ["Preparing data.", "Please wait a moment."];

/// The Unity Information rows. The cursor moves only between the two
/// setting rows.
const ACTIVE_ROW: usize = 6;
const INACTIVE_ROW: usize = 7;
const CURRENT_UNITY_ID: MenuRowId = MenuRowId(10);
const RANKING_ID: MenuRowId = MenuRowId(11);
const PARTIAL_RANKING_ID: MenuRowId = MenuRowId(12);
const PERSONAL_ID: MenuRowId = MenuRowId(13);
const PARTIAL_PERSONAL_ID: MenuRowId = MenuRowId(14);
const CHAT_SETTINGS_ID: MenuRowId = MenuRowId(15);
const ACTIVE_ID: MenuRowId = MenuRowId(16);
const INACTIVE_ID: MenuRowId = MenuRowId(17);
const ACTIVE: MenuActionId = MenuActionId(1);
const INACTIVE: MenuActionId = MenuActionId(0);

/// The reference resends an unanswered setting about once a second.
const RESEND_SECS: f64 = 1.0;
/// A Kuluu bound on sends of one setting. The trace did not show whether the
/// reference stops resending without an answer.
const SEND_LIMIT: u8 = 8;

/// The Unity names of the install: index 0 is the name for no Unity, and
/// indices 1 to 11 name each Unity. Empty when the install's menu text is
/// unavailable.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct UnityNames(pub Vec<String>);

impl UnityNames {
    /// The name of Unity `affiliation`. An affiliation outside 1 to 11 has
    /// the name for no Unity.
    pub fn name(&self, affiliation: u8) -> Option<&str> {
        let index = if (1..=UNITY_COUNT).contains(&affiliation) {
            usize::from(affiliation)
        } else {
            0
        };
        self.0.get(index).map(String::as_str)
    }
}

pub struct UnityMenuPlugin;

impl Plugin for UnityMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Unity, OWNER)
            .expect("Unity requires one route owner");
        app.init_resource::<UnityNames>()
            .init_resource::<UnityChatPreference>()
            .init_resource::<UnityInfoView>()
            .init_resource::<UnityRequest>()
            .init_resource::<InfoCursor>()
            .add_message::<ProviderMenuAction>()
            .add_message::<PlayerSearchSubmit>()
            .add_systems(
                Update,
                load_names.run_if(resource_exists_and_changed::<DatRootRes>),
            )
            .add_systems(
                Update,
                (
                    publish
                        .in_set(MenuNavigationSet::Providers)
                        .after(ChatAvailabilitySet),
                    (apply_actions, settle_cursor, follow_lists)
                        .chain()
                        .in_set(NativeProviderMenuSet::Effects),
                    resend.after(NativeProviderMenuSet::Effects),
                    request_rankings,
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

/// Asks for new rankings each time the Unity menu comes to the front
/// (docs/charts/packet-requests-not-sent.md#unity-and-records). The session sends
/// nothing while the last answer is outstanding.
fn request_rankings(
    mode: Option<Res<InputMode>>,
    cmd_tx: Option<Res<CommandTx>>,
    mut open: Local<bool>,
) {
    if super::provider_menu::root_opened(mode.as_deref(), MenuRoute::Unity, &mut open) {
        if let Some(cmd_tx) = cmd_tx {
            let _ = cmd_tx.0.try_send(AgentCommand::RequestUnityRankings);
        }
    }
}

/// The setting sent and not yet confirmed by an s2c 0x061.
#[derive(Resource, Default)]
struct UnityRequest {
    pending: Option<Pending>,
}

#[derive(Clone, Copy)]
struct Pending {
    active: bool,
    sent_at: f64,
    sends: u8,
}

/// Whether the Unity Information page was open last frame, so that a new
/// open places the cursor on the first setting row.
#[derive(Resource, Default)]
struct InfoCursor {
    open: bool,
}

fn load_names(root: Res<DatRootRes>, mut names: ResMut<UnityNames>) {
    let table = root.get().map(|root| {
        ffxi_dat::MenuTextTable::open_from_root(root, ffxi_dat::menu_text::MENU_LABEL_FILE_ID)
    });
    let loaded = table
        .and_then(|table| {
            (NO_UNITY_ENTRY..=NO_UNITY_ENTRY + u16::from(UNITY_COUNT))
                .map(|entry| table.get(entry).map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        })
        .unwrap_or_default();
    names.set_if_neq(UnityNames(loaded));
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut request: ResMut<UnityRequest>,
    mut cursor: ResMut<InfoCursor>,
) {
    providers.clear_route(MenuRoute::Unity);
    request.pending = None;
    cursor.open = false;
}

fn row(
    id: u64,
    label: String,
    help: &str,
    enabled: bool,
    action: MenuRowAction,
) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id: MenuRowId(id),
        label,
        help: help.into(),
        enabled,
        action,
    }
}

fn page(title: &str, rows: Vec<MenuProviderRow>, surface: MenuSurface) -> MenuPageContent {
    MenuPageContent {
        title: title.into(),
        rows,
        vertical: MenuVerticalPolicy::Clamp,
        presentation: MenuPresentation {
            surface,
            ..default()
        },
    }
}

/// The Unity menu, and the Unity Information page: the current Unity, the
/// ranking rows, and the Unity chat setting. Neither setting is current
/// before the first s2c 0x061.
///
/// With `owned` the information window draws the page and its current-setting
/// orb. Without it the generic list marks the current setting in its label.
///
/// The rows show their values through [`UnityInfoView`].
fn pages(
    name: &str,
    active: Option<bool>,
    owned: bool,
    preparing: bool,
) -> [(MenuPageId, MenuPageContent); 2] {
    let surface = if owned {
        MenuSurface::FeatureOwned
    } else {
        MenuSurface::Generic
    };
    let mut menu = page(
        "Unity",
        vec![
            row(
                1,
                "Unity Info".into(),
                "Display information about your Unity.",
                true,
                MenuRowAction::OpenPage(INFO_PAGE),
            ),
            row(
                2,
                "Ranking Info".into(),
                "Display information about Unity rankings.",
                true,
                MenuRowAction::OpenPage(RANKING_PAGE),
            ),
            row(
                3,
                LISTS_HEADING.into(),
                "Display the members logged in to the designated Unity.",
                true,
                MenuRowAction::OpenPage(LISTS_PAGE),
            ),
        ],
        MenuSurface::Generic,
    );
    menu.vertical = MenuVerticalPolicy::Wrap;
    let info =
        |id: MenuRowId, label: &str| row(id.0, label.into(), "", false, MenuRowAction::ReadOnly);
    let setting = |id, label: &str, current: bool, action| {
        let label = match (owned, current) {
            (true, _) => label.to_owned(),
            (false, true) => format!("\u{25CF} {label}"),
            (false, false) => format!("\u{25CB} {label}"),
        };
        row(id, label, "", true, MenuRowAction::Domain(action))
    };
    // Until the ranking arrays arrive the reference draws two notice lines
    // and three blank lines in place of the five information rows.
    let information = if preparing {
        [
            info(CURRENT_UNITY_ID, PREPARING_LINES[0]),
            info(RANKING_ID, PREPARING_LINES[1]),
            info(PARTIAL_RANKING_ID, ""),
            info(PERSONAL_ID, ""),
            info(PARTIAL_PERSONAL_ID, ""),
        ]
    } else {
        [
            info(CURRENT_UNITY_ID, &format!("Current Unity:  {name}")),
            info(RANKING_ID, "Ranking Results:"),
            info(PARTIAL_RANKING_ID, "Partial Ranking Results:"),
            info(PERSONAL_ID, "Personal Evaluation:"),
            // The reference draws this label without a colon.
            info(PARTIAL_PERSONAL_ID, "Partial Personal Evaluation"),
        ]
    };
    let [first, second, third, fourth, fifth] = information;
    let info_page = page(
        "Information",
        vec![
            first,
            second,
            third,
            fourth,
            fifth,
            info(CHAT_SETTINGS_ID, "Unity chat settings:"),
            setting(ACTIVE_ID.0, "Active", active == Some(true), ACTIVE),
            setting(INACTIVE_ID.0, "Inactive", active == Some(false), INACTIVE),
        ],
        surface,
    );
    [(MenuPageId::ROOT, menu), (INFO_PAGE, info_page)]
}

/// The Ranking Information page and its two lists. Left and Right swap one
/// list for the other. A list whose arrays have not arrived has no rows.
fn ranking_pages(
    info: &kuluu_snapshot::UnityInfoValues,
    names: &UnityNames,
    owned: bool,
) -> [(MenuPageId, MenuPageContent); 3] {
    let surface = if owned {
        MenuSurface::FeatureOwned
    } else {
        MenuSurface::Generic
    };
    let menu = page(
        RANKING_HEADING,
        LIST_TITLES
            .iter()
            .zip(LIST_PAGES)
            .enumerate()
            .map(|(index, (title, list))| {
                row(
                    index as u64 + 1,
                    (*title).into(),
                    "",
                    true,
                    MenuRowAction::OpenPage(list),
                )
            })
            .collect(),
        surface,
    );
    let list = |index: usize| {
        let rows = info
            .ranking(index == 1)
            .unwrap_or_default()
            .into_iter()
            .map(|(unity, standing)| {
                let name = names.name(unity).unwrap_or_default();
                let label = if owned {
                    name.to_owned()
                } else {
                    let rank = rank_text(standing.rank);
                    format!("{rank} {name} {}", pt_text(standing.points))
                };
                row(u64::from(unity), label, "", true, MenuRowAction::ReadOnly)
            })
            .collect();
        let mut content = page(RANKING_HEADING, rows, surface);
        content.vertical = MenuVerticalPolicy::Wrap;
        content.presentation.sideways = Some(LIST_PAGES[1 - index]);
        content
    };
    [
        (RANKING_PAGE, menu),
        (LIST_PAGES[0], list(0)),
        (LIST_PAGES[1], list(1)),
    ]
}

/// The Unity Lists page: the player's own Unity, then each of the eleven
/// Unities. A row's action carries its Unity id. A player with no Unity has no
/// own Unity to search.
fn lists_page(names: &UnityNames, affiliation: u8) -> (MenuPageId, MenuPageContent) {
    let own = (1..=UNITY_COUNT).contains(&affiliation);
    let search = |unity: u8| MenuRowAction::Domain(MenuActionId(u64::from(unity)));
    let first = row(
        1,
        OWN_UNITY_LABEL.into(),
        LISTS_HELP,
        own,
        if own {
            search(affiliation)
        } else {
            MenuRowAction::ReadOnly
        },
    );
    let leaders = (1..=UNITY_COUNT).map(|unity| {
        let label = names.name(unity).unwrap_or_default().to_owned();
        row(u64::from(unity) + 1, label, LISTS_HELP, true, search(unity))
    });
    let mut content = page(
        LISTS_HEADING,
        std::iter::once(first).chain(leaders).collect(),
        MenuSurface::Generic,
    );
    content.vertical = MenuVerticalPolicy::Paged(LISTS_VISIBLE_ROWS);
    content.presentation.untitled_list = true;
    (LISTS_PAGE, content)
}

/// The search for every member of Unity `unity`, in all areas.
fn unity_search(unity: u8) -> PlayerSearchSubmit {
    let mut set = SearchConditionSet::default();
    set.add(SearchCriterion::Unity(unity));
    PlayerSearchSubmit {
        scope: PlayerSearchScope::World,
        origin: SearchOrigin::UnityLists,
        filter: SearchFilter::default(),
        zone: None,
        name: None,
        list: SearchList::Refined(Box::new(set)),
    }
}

/// The rank and points columns of each list, in row order.
fn ranking_columns(info: &kuluu_snapshot::UnityInfoValues) -> [Vec<(String, String)>; 2] {
    [false, true].map(|partial| {
        info.ranking(partial)
            .unwrap_or_default()
            .into_iter()
            .map(|(_, standing)| (rank_text(standing.rank), pt_text(standing.points)))
            .collect()
    })
}

fn rank_text(rank: u32) -> String {
    if rank == 0 {
        NO_RANKING.to_owned()
    } else {
        rank.to_string()
    }
}

fn pt_text(points: u32) -> String {
    format!("{}pt", points.min(MAX_SHOWN_POINTS))
}

/// The most points the page draws.
const MAX_SHOWN_POINTS: u32 = 999_999;

/// The rank and capped points of one list. Rank 0 draws `--` in place of both.
fn standing_text(rank: u32, points: u32) -> String {
    if rank == 0 {
        return NO_RANKING.to_owned();
    }
    format!("{rank}  {}", pt_text(points))
}

/// The value of each information row from the received Unity values.
/// The page draws nothing for a value that has not arrived.
fn info_values(info: &kuluu_snapshot::UnityInfoValues, unity: u8) -> Vec<(MenuRowId, String)> {
    let standing = |partial| {
        if !(1..=UNITY_COUNT).contains(&unity) {
            return Some(NO_RANKING.to_owned());
        }
        info.standing(unity, partial)
            .map(|s| standing_text(s.rank, s.points))
    };
    [
        (RANKING_ID, standing(false)),
        (PARTIAL_RANKING_ID, standing(true)),
        (PERSONAL_ID, info.personal.map(|pt| format!("{pt}pt"))),
        (
            PARTIAL_PERSONAL_ID,
            info.partial_personal.map(|pt| format!("{pt}pt")),
        ),
    ]
    .into_iter()
    .filter_map(|(id, text)| Some((id, text?)))
    .collect()
}

/// Whether the four ranking arrays of s2c 0x063 type 7 have arrived. The
/// reference shows its preparing notice until they have.
fn ranking_received(info: &kuluu_snapshot::UnityInfoValues) -> bool {
    info.members.iter().chain(&info.points).all(Option::is_some)
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    availability: Option<Res<SelfChatAvailability>>,
    preference: Res<UnityChatPreference>,
    names: Res<UnityNames>,
    presenter: Option<Res<UnityInfoPresentationAvailable>>,
    view: Option<ResMut<UnityInfoView>>,
    mut providers: ResMut<MenuProviders>,
) {
    let ready = input.is_some()
        && scene.as_deref().is_some_and(|scene| {
            scene.snapshot.stage == Stage::InZone
                && scene.snapshot.self_char_id.is_some_and(|id| id != 0)
        });
    let affiliation = availability
        .as_deref()
        .and_then(SelfChatAvailability::unity_affiliation);
    let (true, Some(affiliation)) = (ready, affiliation) else {
        providers.clear_route(MenuRoute::Unity);
        return;
    };
    let name = if (1..=UNITY_COUNT).contains(&affiliation) {
        names.name(affiliation).unwrap_or_default()
    } else {
        NO_UNITY_PAGE_NAME
    };
    let preparing = !scene
        .as_deref()
        .is_some_and(|scene| ranking_received(&scene.snapshot.unity_info));
    if let Some(mut view) = view {
        let current = preference
            .0
            .map(|active| if active { ACTIVE_ID } else { INACTIVE_ID });
        let values = scene
            .as_deref()
            .filter(|_| !preparing)
            .map(|scene| info_values(&scene.snapshot.unity_info, affiliation))
            .unwrap_or_default();
        let lists = scene
            .as_deref()
            .map(|scene| ranking_columns(&scene.snapshot.unity_info))
            .unwrap_or_default();
        view.set_if_neq(UnityInfoView {
            current_setting: current,
            values,
            lists,
        });
    }
    let owned = presenter.is_some();
    let info = scene
        .as_deref()
        .map(|scene| scene.snapshot.unity_info.clone())
        .unwrap_or_default();
    for (page, content) in pages(name, preference.0, owned, preparing)
        .into_iter()
        .chain(ranking_pages(&info, &names, owned))
        .chain([lists_page(&names, affiliation)])
    {
        providers
            .publish_presented(MenuRoute::Unity, OWNER, page, content)
            .expect("Unity owns its pages");
    }
}

/// Enter on Active or Inactive sends the setting. The page stays open; the
/// mark moves when the server confirms it with s2c 0x061.
fn apply_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    command: Option<Res<CommandTx>>,
    time: Option<Res<Time>>,
    mut request: ResMut<UnityRequest>,
    mut searches: MessageWriter<PlayerSearchSubmit>,
) {
    for action in actions.read() {
        if action.selection.projection.route != MenuRoute::Unity
            || providers.resolve(action.selection).is_err()
        {
            continue;
        }
        if action.selection.projection.page == LISTS_PAGE {
            if let Ok(unity) = u8::try_from(action.action.0) {
                searches.write(unity_search(unity));
            }
            continue;
        }
        if action.selection.projection.page != INFO_PAGE {
            continue;
        }
        let active = match action.action {
            ACTIVE => true,
            INACTIVE => false,
            _ => continue,
        };
        let now = time.as_deref().map_or(0.0, Time::elapsed_secs_f64);
        let sent = command.as_deref().is_some_and(|command| {
            command
                .0
                .try_send(AgentCommand::SetUnityChat { active })
                .is_ok()
        });
        request.pending = sent.then_some(Pending {
            active,
            sent_at: now,
            sends: 1,
        });
    }
}

/// Resends an unconfirmed setting once a second, up to [`SEND_LIMIT`] sends.
fn resend(
    preference: Res<UnityChatPreference>,
    command: Option<Res<CommandTx>>,
    time: Option<Res<Time>>,
    mut request: ResMut<UnityRequest>,
) {
    let Some(pending) = request.pending else {
        return;
    };
    if preference.0 == Some(pending.active) || pending.sends >= SEND_LIMIT {
        request.pending = None;
        return;
    }
    let now = time.as_deref().map_or(0.0, Time::elapsed_secs_f64);
    if now - pending.sent_at < RESEND_SECS {
        return;
    }
    let Some(command) = command.as_deref() else {
        request.pending = None;
        return;
    };
    let active = pending.active;
    request.pending = command
        .0
        .try_send(AgentCommand::SetUnityChat { active })
        .is_ok()
        .then_some(Pending {
            active,
            sent_at: now,
            sends: pending.sends + 1,
        });
}

/// Keeps the Unity Information cursor on the setting rows. A new open puts
/// it on Active whatever the current setting is, as the reference does.
fn settle_cursor(mode: Option<ResMut<InputMode>>, mut cursor: ResMut<InfoCursor>) {
    let Some(mut mode) = mode else {
        return;
    };
    let InputMode::Menu(stack) = &mut *mode else {
        cursor.open = false;
        return;
    };
    let Some(level) = stack.current_mut().filter(|level| {
        level.kind
            == MenuKind::Provided {
                route: MenuRoute::Unity,
                page: INFO_PAGE,
            }
    }) else {
        cursor.open = false;
        return;
    };
    let want = if !cursor.open {
        ACTIVE_ROW
    } else {
        level.cursor.clamp(ACTIVE_ROW, INACTIVE_ROW)
    };
    cursor.open = true;
    if level.cursor != want {
        level.cursor = want;
    }
}

/// Scrolls the Unity Lists page one row at a time with its cursor.
fn follow_lists(
    mode: Option<Res<InputMode>>,
    dynamic: Option<ResMut<DynamicMenu>>,
    mut start: Local<usize>,
) {
    let cursor = mode.as_deref().and_then(|mode| match mode {
        InputMode::Menu(stack) => stack
            .current()
            .filter(|level| {
                level.kind
                    == MenuKind::Provided {
                        route: MenuRoute::Unity,
                        page: LISTS_PAGE,
                    }
            })
            .map(|level| level.cursor),
        _ => None,
    });
    let Some(cursor) = cursor else {
        *start = 0;
        return;
    };
    let rows = usize::from(LISTS_VISIBLE_ROWS);
    *start = (*start).min(cursor).max((cursor + 1).saturating_sub(rows));
    if let Some(mut dynamic) = dynamic {
        if dynamic.paged_start != *start {
            dynamic.paged_start = *start;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::menu_navigation::{MenuNavigationPlugin, MenuRowSelection};
    use kuluu_render::MenuStack;
    use kuluu_snapshot::{
        ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource, ChatSourceValue,
        SelfChatSources,
    };

    fn sources(affiliation: u8, preference: u32) -> SelfChatSources {
        SelfChatSources {
            self_id: 7,
            zone_generation: 3,
            epoch: 9,
            revision: 1,
            linkshells: std::array::from_fn(|_| ChatLinkshellSource {
                reference: ChatSourceValue::initialized(ChatLinkshellReference::default()),
                item: ChatSourceValue::initialized(ChatLinkshellItem::default()),
            }),
            linkshell_bypass: ChatSourceValue::initialized(0),
            unity_affiliation: ChatSourceValue::received(affiliation),
            unity_ready: ChatSourceValue::received(true),
            unity_chat_preference: ChatSourceValue::received(preference),
        }
    }

    fn app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(16);
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .insert_resource(CommandTx(tx))
            .insert_resource(ProviderMenuInputAvailable)
            .insert_resource(SceneState::default())
            .insert_resource(InputMode::World)
            .init_resource::<Time>()
            .add_plugins((
                MenuNavigationPlugin,
                super::super::chat_availability::ChatAvailabilityPlugin,
                UnityMenuPlugin,
            ));
        app.configure_sets(
            Update,
            (
                NativeProviderMenuSet::Dispatch,
                NativeProviderMenuSet::Handoff,
                NativeProviderMenuSet::Effects,
                NativeProviderMenuSet::Settle,
            )
                .chain(),
        );
        app.insert_resource(UnityNames(
            ["No Unity", "Pieuje", "Ayame"]
                .into_iter()
                .map(String::from)
                .collect(),
        ));
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = Stage::InZone;
            scene.snapshot.self_char_id = Some(7);
            scene.snapshot.zone_generation = 3;
            scene.snapshot.self_chat_sources = Some(sources(1, 1));
        }
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.update();
        app.update();
        (app, rx)
    }

    fn set_preference(app: &mut App, preference: u32) {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        let source = scene.snapshot.self_chat_sources.as_mut().unwrap();
        source.unity_chat_preference = ChatSourceValue::received(preference);
        source.revision += 1;
    }

    fn info(app: &App) -> kuluu_render::hud::menu_navigation::MenuProjection {
        app.world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Unity, INFO_PAGE)
            .unwrap()
            .clone()
    }

    fn open_info(app: &mut App, cursor: usize) {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        stack.push(MenuKind::Provided {
            route: MenuRoute::Unity,
            page: MenuPageId::ROOT,
        });
        stack.push(MenuKind::Provided {
            route: MenuRoute::Unity,
            page: INFO_PAGE,
        });
        stack.current_mut().unwrap().cursor = cursor;
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
    }

    fn cursor(app: &App) -> usize {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu");
        };
        stack.current().unwrap().cursor
    }

    fn press(app: &mut App, row: usize, action: MenuActionId) {
        let projection = info(app);
        app.world_mut()
            .resource_mut::<Messages<ProviderMenuAction>>()
            .write(ProviderMenuAction {
                selection: MenuRowSelection {
                    projection: projection.key,
                    row: projection.rows[row].id,
                },
                action,
            });
        app.update();
    }

    #[test]
    fn the_unity_pages_show_the_current_unity_and_setting() {
        let (mut app, _rx) = app();
        let values = kuluu_snapshot::UnityInfoValues {
            members: [Some([1; 12]); 2],
            points: [Some([1; 12]); 2],
            ..Default::default()
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .unity_info = values;
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let menu = providers
            .projection(MenuRoute::Unity, MenuPageId::ROOT)
            .unwrap();
        let labels: Vec<_> = menu.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["Unity Info", "Ranking Info", "Unity Lists"]);
        assert_eq!(menu.vertical, MenuVerticalPolicy::Wrap);
        assert_eq!(menu.rows[0].action, MenuRowAction::OpenPage(INFO_PAGE));
        let info = info(&app);
        assert_eq!(info.title, "Information");
        assert_eq!(info.rows[0].label, "Current Unity:  Pieuje");
        assert_eq!(info.rows[ACTIVE_ROW].label, "\u{25CF} Active");
        assert_eq!(info.rows[INACTIVE_ROW].label, "\u{25CB} Inactive");
        assert!(info.rows[..ACTIVE_ROW].iter().all(|row| !row.enabled));
    }

    #[test]
    fn each_ranking_list_holds_the_eleven_unities_with_rank_and_points() {
        let (mut app, _rx) = app();
        app.insert_resource(UnityInfoPresentationAvailable);
        let values = kuluu_snapshot::UnityInfoValues {
            members: [Some([1; 12]); 2],
            points: [Some([1; 12]), Some([2_000_000; 12])],
            ..Default::default()
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .unity_info = values;
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let menu = providers
            .projection(MenuRoute::Unity, RANKING_PAGE)
            .unwrap();
        let labels: Vec<_> = menu.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, LIST_TITLES);
        let partial = providers
            .projection(MenuRoute::Unity, LIST_PAGES[1])
            .unwrap();
        assert_eq!(partial.rows.len(), 11);
        assert_eq!(partial.presentation.sideways, Some(LIST_PAGES[0]));
        let lists = &app.world().resource::<UnityInfoView>().lists;
        assert_eq!(lists[0][10], ("1".to_owned(), "1pt".to_owned()));
        assert_eq!(lists[1][0], ("1".to_owned(), "999999pt".to_owned()));
    }

    #[test]
    fn the_information_window_owns_the_page_and_marks_the_setting_by_view() {
        let (mut app, _rx) = app();
        app.insert_resource(UnityInfoPresentationAvailable);
        set_preference(&mut app, 0);
        app.update();
        let info = info(&app);
        assert_eq!(info.title, "Information");
        assert_eq!(info.presentation.surface, MenuSurface::FeatureOwned);
        assert_eq!(info.rows[ACTIVE_ROW].label, "Active");
        assert_eq!(info.rows[INACTIVE_ROW].label, "Inactive");
        assert_eq!(
            app.world().resource::<UnityInfoView>().current_setting,
            Some(INACTIVE_ID)
        );
    }

    #[test]
    fn the_view_carries_the_received_ranking_and_evaluation_values() {
        let (mut app, _rx) = app();
        app.insert_resource(UnityInfoPresentationAvailable);
        app.update();
        assert!(app.world().resource::<UnityInfoView>().values.is_empty());
        let mut values = kuluu_snapshot::UnityInfoValues {
            personal: Some(2),
            partial_personal: Some(1),
            ..Default::default()
        };
        let mut members = [1u32; 12];
        members[0] = 264;
        let points = |list: [u32; 11]| {
            let mut words = [519u32; 12];
            words[1..].copy_from_slice(&list);
            Some(words)
        };
        values.members = [Some(members); 2];
        values.points = [
            points([3, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41]),
            points([41, 37, 31, 29, 23, 19, 17, 13, 11, 7, 3]),
        ];
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .unity_info = values;
        app.update();
        let shown: Vec<_> = app
            .world()
            .resource::<UnityInfoView>()
            .values
            .iter()
            .map(|(id, text)| (id.0, text.as_str()))
            .collect();
        assert_eq!(
            shown,
            [(11, "11  1pt"), (12, "11  1pt"), (13, "2pt"), (14, "1pt")]
        );
    }

    #[test]
    fn the_page_prepares_data_until_the_ranking_arrays_arrive() {
        let (mut app, _rx) = app();
        app.insert_resource(UnityInfoPresentationAvailable);
        app.update();
        let page = info(&app);
        let labels: Vec<_> = page.rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Preparing data.",
                "Please wait a moment.",
                "",
                "",
                "",
                "Unity chat settings:",
                "Active",
                "Inactive"
            ]
        );
        assert!(app.world().resource::<UnityInfoView>().values.is_empty());
        let values = kuluu_snapshot::UnityInfoValues {
            members: [Some([1; 12]); 2],
            points: [Some([1; 12]); 2],
            ..Default::default()
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .unity_info = values;
        app.update();
        assert!(info(&app).rows[0].label.starts_with("Current Unity:"));
    }

    #[test]
    fn no_unity_shows_none_and_dashes_on_the_ranking_rows() {
        let (mut app, _rx) = app();
        app.insert_resource(UnityInfoPresentationAvailable);
        let values = kuluu_snapshot::UnityInfoValues {
            members: [Some([0; 12]); 2],
            points: [Some([0; 12]); 2],
            ..Default::default()
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .unity_info = values;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_chat_sources = Some(sources(0, 1));
        app.update();
        assert_eq!(info(&app).rows[0].label, "Current Unity:  None");
        let shown: Vec<_> = app
            .world()
            .resource::<UnityInfoView>()
            .values
            .iter()
            .map(|(id, text)| (id.0, text.as_str()))
            .collect();
        assert_eq!(shown, [(11, "--"), (12, "--")]);
    }

    #[test]
    fn points_cap_at_999999_and_an_all_zero_period_draws_dashes() {
        assert_eq!(standing_text(1, 5_000_000), "1  999999pt");
        assert_eq!(standing_text(2, 41), "2  41pt");
        assert_eq!(standing_text(0, 0), "--");
        let values = kuluu_snapshot::UnityInfoValues {
            members: [Some([1; 12]); 2],
            points: [Some([0; 12]); 2],
            ..Default::default()
        };
        let rows = info_values(&values, 3);
        assert_eq!(rows[0].1, "--");
        assert_eq!(rows[1].1, "--");
    }

    #[test]
    fn an_open_starts_on_active_whatever_the_setting_and_the_cursor_stays_on_the_settings() {
        let (mut app, _rx) = app();
        set_preference(&mut app, 0);
        app.update();
        open_info(&mut app, 0);
        assert_eq!(cursor(&app), ACTIVE_ROW);
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            stack.current_mut().unwrap().cursor = 2;
        }
        app.update();
        assert_eq!(cursor(&app), ACTIVE_ROW);
    }

    #[test]
    fn a_setting_sends_once_and_resends_until_the_server_confirms_it() {
        let (mut app, mut rx) = app();
        open_info(&mut app, ACTIVE_ROW);
        press(&mut app, INACTIVE_ROW, INACTIVE);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::SetUnityChat { active: false })
        ));
        assert!(rx.try_recv().is_err());
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f64(RESEND_SECS));
        app.update();
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::SetUnityChat { active: false })
        ));
        set_preference(&mut app, 0);
        app.update();
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f64(RESEND_SECS));
        app.update();
        assert!(rx.try_recv().is_err());
        assert_eq!(info(&app).rows[INACTIVE_ROW].label, "\u{25CF} Inactive");
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("the page stays open");
        };
        assert_eq!(
            stack.current().unwrap().kind,
            MenuKind::Provided {
                route: MenuRoute::Unity,
                page: INFO_PAGE
            }
        );
    }

    #[test]
    fn unity_names_map_unknown_affiliations_to_no_unity() {
        let names = UnityNames(
            ["No Unity", "Pieuje"]
                .into_iter()
                .map(String::from)
                .collect(),
        );
        assert_eq!(names.name(1), Some("Pieuje"));
        assert_eq!(names.name(0), Some("No Unity"));
        assert_eq!(names.name(12), Some("No Unity"));
        assert_eq!(UnityNames::default().name(1), None);
    }

    #[test]
    fn the_route_clears_without_a_ready_unity_receipt() {
        let (mut app, _rx) = app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_chat_sources
            .as_mut()
            .unwrap()
            .unity_ready = ChatSourceValue::initialized(false);
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Unity, MenuPageId::ROOT)
            .is_none());
    }

    #[test]
    fn unity_lists_shows_the_own_unity_then_each_unity_five_rows_at_a_time() {
        let (mut app, _rx) = app();
        app.init_resource::<DynamicMenu>();
        let providers = app.world().resource::<MenuProviders>();
        let lists = providers
            .projection(MenuRoute::Unity, LISTS_PAGE)
            .unwrap()
            .clone();
        assert_eq!(lists.rows.len(), 12);
        assert_eq!(lists.rows[0].label, "Unity");
        assert_eq!(lists.rows[1].label, "Pieuje");
        assert_eq!(lists.rows[0].action, lists.rows[1].action);
        assert!(lists.rows.iter().all(|row| row.help == LISTS_HELP));
        assert_eq!(lists.vertical, MenuVerticalPolicy::Paged(5));
        assert!(lists.presentation.untitled_list);

        let mut stack = MenuStack::root();
        stack.push(MenuKind::Provided {
            route: MenuRoute::Unity,
            page: LISTS_PAGE,
        });
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        for (cursor, start) in [(0, 0), (4, 0), (5, 1), (11, 7), (7, 7), (6, 6)] {
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::Menu(stack) = &mut *mode else {
                panic!("menu");
            };
            stack.current_mut().unwrap().cursor = cursor;
            app.update();
            assert_eq!(app.world().resource::<DynamicMenu>().paged_start, start);
        }
    }

    #[test]
    fn enter_on_a_unity_row_searches_all_areas_for_that_unity() {
        let (mut app, _rx) = app();
        let lists = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Unity, LISTS_PAGE)
            .unwrap()
            .clone();
        app.world_mut()
            .resource_mut::<Messages<ProviderMenuAction>>()
            .write(ProviderMenuAction {
                selection: MenuRowSelection {
                    projection: lists.key,
                    row: lists.rows[2].id,
                },
                action: MenuActionId(2),
            });
        app.update();
        let sent: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<PlayerSearchSubmit>>()
            .drain()
            .collect();
        assert_eq!(sent, [unity_search(2)]);
        assert_eq!(sent[0].scope, PlayerSearchScope::World);
        assert_eq!(sent[0].origin, SearchOrigin::UnityLists);
    }
}
