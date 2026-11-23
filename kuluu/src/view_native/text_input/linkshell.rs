//! Publishes the Linkshell item list, its item actions, the naming form and the Link List.
//!
//! Opening a Link List page asks the search server for the equipped shell's
//! members. The page shows the answer to that request only; a reopen asks
//! again, and an answer for a closed page or another shell is dropped.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use kuluu_render::hud::linkshell::{
    member_key, LinkshellItemView, LinkshellMemberView, LinkshellNamingForm, LinkshellPage,
    LinkshellPresentationReady, LinkshellScreen, NamingField, COLOUR_LEVEL_MAX, NAME_LETTER_LIMIT,
};
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render::input_mode::ChatBuffer;
use kuluu_render::{Action, Bindings, InputMode, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{LinkshellRosterState, SceneSnapshot, Stage};

use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::{KeyEventStreams, WorldKeyClaims};
use crate::view_native::gamepad_input::PadKeyEvent;
use crate::view_native::input::{handle_input_system, CommandTx};
use crate::view_native::AppPhase;

const OWNER: MenuProviderId = MenuProviderId("native-linkshell");

pub struct LinkshellMenuPlugin;

impl Plugin for LinkshellMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Linkshell, OWNER)
            .expect("Linkshell requires one route owner");
        app.init_resource::<WorldKeyClaims>()
            .init_resource::<LinkshellNamingForm>()
            .init_resource::<RosterQuery>()
            .add_message::<ProviderMenuAction>()
            .add_message::<KeyboardInput>()
            .add_message::<PadKeyEvent>()
            .add_systems(
                Update,
                (
                    request_roster.before(publish),
                    publish.in_set(MenuNavigationSet::Providers),
                    naming_keys
                        .after(handle_input_system)
                        .before(super::text_input_system),
                    apply_actions.in_set(NativeProviderMenuSet::Effects),
                    publish_prompt.after(NativeProviderMenuSet::Effects),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut form: ResMut<LinkshellNamingForm>,
    mut query: ResMut<RosterQuery>,
    prompt: Option<ResMut<YesNoPrompt>>,
) {
    if let Some(mut prompt) = prompt {
        clear_own_prompt(&mut prompt);
    }
    providers.clear_route(MenuRoute::Linkshell);
    *form = LinkshellNamingForm::default();
    query.active = None;
}

fn is_own_question(text: &str) -> bool {
    text == DROP_QUESTION || text == SWITCH_QUESTION
}

fn clear_own_prompt(prompt: &mut YesNoPrompt) {
    if prompt
        .0
        .as_ref()
        .is_some_and(|(text, _)| is_own_question(text))
    {
        prompt.0 = None;
    }
}

/// Shows the open discard or switch question in the shared Yes | No window.
fn publish_prompt(mode: Option<Res<InputMode>>, prompt: Option<ResMut<YesNoPrompt>>) {
    let Some(mut prompt) = prompt else {
        return;
    };
    let want = mode.as_deref().and_then(|mode| {
        let InputMode::Menu(stack) = mode else {
            return None;
        };
        let level = stack.current()?;
        let text = match LinkshellPage::of(level.kind)? {
            LinkshellPage::DropConfirm(_) => DROP_QUESTION,
            LinkshellPage::SwitchConfirm(..) => SWITCH_QUESTION,
            _ => return None,
        };
        Some((text.to_owned(), level.cursor.min(1)))
    });
    match want {
        Some(want) => {
            if prompt.0.as_ref() != Some(&want) {
                prompt.0 = Some(want);
            }
        }
        None => clear_own_prompt(&mut prompt),
    }
}

/// The Link List query the open page waits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActiveQuery {
    index: u8,
    shell_id: u32,
    request: u64,
}

#[derive(Resource, Default)]
struct RosterQuery {
    last_request: u64,
    active: Option<ActiveQuery>,
}

/// The linkshell id of a named item: the first word of its item data.
fn shell_id(row: &HeldRow) -> Option<u32> {
    let bytes = row.metadata.as_ref()?;
    Some(u32::from_le_bytes(bytes[..4].try_into().ok()?))
}

/// The item index of the Link List page on top of the menu, if one is.
fn open_roster_index(mode: &InputMode) -> Option<u8> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    match LinkshellPage::of(stack.current()?.kind)? {
        LinkshellPage::Members(index) | LinkshellPage::MemberActions(index, _) => Some(index),
        _ => None,
    }
}

/// Sends one roster query each time a Link List page opens for an equipped
/// shell. The query lives while that page, or a member menu above it, stays open.
fn request_roster(
    scene: Option<Res<SceneState>>,
    mode: Option<Res<InputMode>>,
    command: Option<Res<CommandTx>>,
    mut query: ResMut<RosterQuery>,
) {
    let target = (|| {
        let index = open_roster_index(mode.as_deref()?)?;
        let rows = held_rows(&scene.as_ref()?.snapshot)?;
        let row = rows
            .into_iter()
            .find(|row| row.index == index && row.equipped.is_some())?;
        Some((index, shell_id(&row)?))
    })();
    match roster_step(&query, target) {
        RosterStep::Clear => query.active = None,
        RosterStep::Keep => {}
        RosterStep::Send(next) => {
            let Some(command) = command else {
                return;
            };
            if command
                .0
                .try_send(AgentCommand::LinkshellRoster {
                    shell_id: next.shell_id,
                    request: next.request,
                })
                .is_ok()
            {
                query.last_request = next.request;
                query.active = Some(next);
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum RosterStep {
    /// No Link List page is open for an equipped shell.
    Clear,
    /// The open page already waits on its query.
    Keep,
    Send(ActiveQuery),
}

/// What the open page needs given the shell it shows, as an item index and shell id.
fn roster_step(query: &RosterQuery, target: Option<(u8, u32)>) -> RosterStep {
    let Some((index, shell_id)) = target else {
        return RosterStep::Clear;
    };
    if query
        .active
        .is_some_and(|active| (active.index, active.shell_id) == (index, shell_id))
    {
        return RosterStep::Keep;
    }
    RosterStep::Send(ActiveQuery {
        index,
        shell_id,
        request: query.last_request + 1,
    })
}

/// One answered Link List row with its menu identity.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RosterRow {
    key: u32,
    view: LinkshellMemberView,
    name: String,
    /// The player's own row has no member menu.
    is_self: bool,
}

/// The rows the answer to `query` carries. Nothing shows while the query is
/// in flight or after it failed, and an answer to another query never shows.
fn roster_rows(snapshot: &SceneSnapshot, query: Option<ActiveQuery>) -> Vec<RosterRow> {
    let Some(query) = query else {
        return Vec::new();
    };
    let roster = &snapshot.linkshell_roster;
    if roster.state != LinkshellRosterState::Rows
        || roster.request != query.request
        || roster.shell_id != query.shell_id
    {
        return Vec::new();
    }
    roster
        .rows
        .iter()
        .enumerate()
        .map(|(position, row)| RosterRow {
            key: member_key(row.id, position),
            view: LinkshellMemberView::from_roster(row, snapshot.zone_id),
            name: row.name.clone(),
            is_self: row.id.is_some() && row.id == snapshot.self_char_id,
        })
        .collect()
}

/// A member menu's Tell action. Item actions use the low 16 bits and no high bits.
const TELL_CLASS: u64 = 1 << 32;

/// The chat line a member's Tell opens: a prefix for the player to finish.
fn tell_draft(roster: &[RosterRow], key: u32) -> Option<ChatBuffer> {
    let member = roster.iter().find(|row| row.key == key && !row.is_self)?;
    Some(ChatBuffer::with_prefix(&format!("/tell {} ", member.name)))
}

fn tell_action(key: u32) -> MenuActionId {
    MenuActionId(TELL_CLASS | u64::from(key))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeldKind {
    New,
    Shell,
    Sack,
    Pearl,
}

impl HeldKind {
    fn label(self) -> &'static str {
        match self {
            Self::New => "New Linkshell",
            Self::Shell => "Linkshell",
            Self::Sack => "Pearlsack",
            Self::Pearl => "Linkpearl",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct HeldRow {
    index: u8,
    kind: HeldKind,
    name: Option<String>,
    metadata: Option<[u8; 24]>,
    equipped: Option<usize>,
}

fn held_rows(snapshot: &SceneSnapshot) -> Option<Vec<HeldRow>> {
    let self_id = snapshot.self_char_id.filter(|id| *id != 0)?;
    let receipts = snapshot.held_linkshell_items.as_ref()?;
    let chat = snapshot.self_chat_sources.as_ref()?;
    let inventory = snapshot
        .containers
        .iter()
        .find(|container| container.id == 0)?;
    if snapshot.stage != Stage::InZone
        || !snapshot.inventory_initial_load_complete
        || receipts.self_id != self_id
        || chat.self_id != self_id
        || receipts.zone_generation != snapshot.zone_generation
        || chat.zone_generation != snapshot.zone_generation
        || receipts.epoch != chat.epoch
    {
        return None;
    }
    let mut rows = Vec::new();
    for item in inventory
        .items
        .iter()
        .filter(|item| (512..=515).contains(&item.item_no))
    {
        let kind = match item.item_no {
            512 => HeldKind::New,
            513 => HeldKind::Shell,
            514 => HeldKind::Sack,
            515 => HeldKind::Pearl,
            _ => unreachable!(),
        };
        let (name, metadata) = if item.item_no == 512 {
            (None, None)
        } else {
            let receipt = receipts.items.iter().find(|receipt| {
                receipt.container == item.container
                    && receipt.index == item.index
                    && receipt.item.value.item_number == item.item_no
            })?;
            let bytes = *receipt.item.value.metadata.current_bytes()?;
            (Some(receipt.item.value.name.clone()?), Some(bytes))
        };
        let equipped = chat.linkshells.iter().position(|slot| {
            slot.reference.value.container == item.container
                && slot.reference.value.index == item.index
                && item.index != 0
        });
        rows.push(HeldRow {
            index: item.index,
            kind,
            name,
            metadata,
            equipped,
        });
    }
    rows.sort_by_key(|row| row.index);
    Some(rows)
}

fn empty_inventory_ready(snapshot: &SceneSnapshot) -> bool {
    let Some(self_id) = snapshot.self_char_id.filter(|id| *id != 0) else {
        return false;
    };
    let Some(receipts) = &snapshot.held_linkshell_items else {
        return false;
    };
    let Some(chat) = &snapshot.self_chat_sources else {
        return false;
    };
    let Some(inventory) = snapshot
        .containers
        .iter()
        .find(|container| container.id == 0)
    else {
        return false;
    };
    snapshot.stage == Stage::InZone
        && snapshot.inventory_initial_load_complete
        && receipts.self_id == self_id
        && receipts.zone_generation == snapshot.zone_generation
        && receipts.epoch == chat.epoch
        && receipts.items.iter().all(|item| item.container != 0)
        && chat.self_id == self_id
        && chat.zone_generation == snapshot.zone_generation
        && chat
            .linkshells
            .iter()
            .all(|slot| slot.reference.value.index == 0)
        && inventory
            .items
            .iter()
            .all(|item| !(512..=515).contains(&item.item_no))
}

/// The linkshell group an item belongs to: its item data without the item-type byte.
fn group(row: &HeldRow) -> Option<([u8; 8], [u8; 15])> {
    let bytes = row.metadata.as_ref()?;
    Some((bytes[..8].try_into().ok()?, bytes[9..].try_into().ok()?))
}

/// The group colour of a named item: red, green and blue levels from 0 to 15.
fn colour_levels(row: &HeldRow) -> Option<[u8; 3]> {
    let bytes = row.metadata.as_ref()?;
    let colour = u16::from_le_bytes([bytes[6], bytes[7]]);
    Some([0, 4, 8].map(|shift| (colour >> shift & 0xF) as u8))
}

/// Whether an item is equipped in linkshell slot No.1 (`0`) or No.2 (`1`).
fn occupied(rows: &[HeldRow], slot: usize) -> bool {
    rows.iter().any(|row| row.equipped == Some(slot))
}

/// An item whose group already has an equipped item cannot be selected.
/// An unopened shell cannot be selected while No.1 holds an item.
fn selectable(row: &HeldRow, rows: &[HeldRow]) -> bool {
    if row.kind == HeldKind::New {
        return !occupied(rows, 0);
    }
    row.equipped.is_some()
        || !rows.iter().any(|other| {
            other.index != row.index
                && other.equipped.is_some()
                && group(other).is_some()
                && group(other) == group(row)
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ItemAction {
    SetOne = 1,
    SetTwo,
    Unequip,
    CreatePearl,
    Drop,
    DropYes,
    SwitchOne,
    SwitchTwo,
    No,
}

impl ItemAction {
    const ALL: [Self; 9] = [
        Self::SetOne,
        Self::SetTwo,
        Self::Unequip,
        Self::CreatePearl,
        Self::Drop,
        Self::DropYes,
        Self::SwitchOne,
        Self::SwitchTwo,
        Self::No,
    ];

    fn id(self, index: u8) -> MenuActionId {
        MenuActionId(u64::from(self as u8) << 8 | u64::from(index))
    }

    fn decode(id: MenuActionId) -> Option<(Self, u8)> {
        let action = Self::ALL
            .into_iter()
            .find(|action| u64::from(*action as u8) == id.0 >> 8)?;
        Some((action, (id.0 & 0xFF) as u8))
    }
}

const EQUIP_HELP: &str = "Activate Linkshell item and participate in its chat channel.";
const DROP_QUESTION: &str = "Dispose of this item?";
const SWITCH_QUESTION: &str = "Switch to this linkshell group?";
const DROP_HELP: &str = "Dispose of this linkshell.";

fn action_row(id: u64, label: &str, help: &str, action: MenuRowAction) -> MenuProviderRow {
    MenuProviderRow {
        id: MenuRowId(id),
        label: label.into(),
        help: help.into(),
        enabled: true,
        action,
    }
}

/// The action menu of one item. Its rows depend on the item's name and equipped slot.
fn action_rows(row: &HeldRow) -> Vec<MenuProviderRow> {
    let index = row.index;
    let domain = |action: ItemAction, label: &str, help: &str| {
        action_row(
            action as u64,
            label,
            help,
            MenuRowAction::Domain(action.id(index)),
        )
    };
    let drop = || domain(ItemAction::Drop, "Drop", DROP_HELP);
    let link_list = || {
        action_row(
            100,
            "Link List",
            "Display members currently linked to this group.",
            MenuRowAction::OpenPage(LinkshellPage::Members(index).id()),
        )
    };
    match (row.kind, row.equipped) {
        (HeldKind::New, _) => vec![
            action_row(
                101,
                "Name Link.",
                "Give a name to your linkshell group.",
                MenuRowAction::OpenPage(LinkshellPage::Naming(index).id()),
            ),
            drop(),
        ],
        (_, None) => vec![
            domain(ItemAction::SetOne, "Set as No.1", EQUIP_HELP),
            domain(ItemAction::SetTwo, "Set as No.2", EQUIP_HELP),
            drop(),
        ],
        (kind, Some(_)) => {
            // The reference shows the equip text for either slot, pearl or shell.
            let mut rows = vec![
                link_list(),
                domain(ItemAction::Unequip, "Unequip", EQUIP_HELP),
            ];
            if kind != HeldKind::Pearl {
                rows.push(domain(
                    ItemAction::CreatePearl,
                    "Create Pearl",
                    "Create a linkpearl.",
                ));
            }
            rows
        }
    }
}

fn page_content(
    title: &str,
    rows: Vec<MenuProviderRow>,
    vertical: MenuVerticalPolicy,
    surface: MenuSurface,
) -> MenuPageContent {
    MenuPageContent {
        title: title.into(),
        rows,
        vertical,
        presentation: MenuPresentation {
            surface,
            retain_root_backdrop: surface == MenuSurface::FeatureOwned,
            counter: None,
        },
    }
}

/// Every page of the route for the held rows, the root page first.
/// `prompt_drawn` tells that the shared Yes | No window draws the questions.
/// Then their pages are feature-owned and side by side with a blank title,
/// which leaves the help bar empty as in the reference.
fn pages(
    rows: &[HeldRow],
    roster: Option<(u8, &[RosterRow])>,
    prompt_drawn: bool,
) -> Vec<(MenuPageId, MenuPageContent)> {
    let root_rows = rows
        .iter()
        .map(|row| MenuProviderRow {
            id: MenuRowId(row.index.into()),
            label: row.kind.label().into(),
            help: "Select a Linkshell, Pearlsack, or Linkpearl.".into(),
            enabled: selectable(row, rows),
            action: MenuRowAction::OpenPage(LinkshellPage::Actions(row.index).id()),
        })
        .collect();
    let mut pages = vec![(
        MenuPageId::ROOT,
        page_content(
            "Linkshell",
            root_rows,
            MenuVerticalPolicy::Clamp,
            MenuSurface::FeatureOwned,
        ),
    )];
    for row in rows {
        let index = row.index;
        pages.push((
            LinkshellPage::Actions(index).id(),
            page_content(
                "Linkshell",
                action_rows(row),
                MenuVerticalPolicy::Wrap,
                MenuSurface::Generic,
            ),
        ));
        if row.kind == HeldKind::New {
            let fields = NamingField::ALL
                .into_iter()
                .enumerate()
                .map(|(id, field)| {
                    action_row(
                        id as u64,
                        field.label(),
                        field.help(),
                        MenuRowAction::ReadOnly,
                    )
                })
                .collect();
            pages.push((
                LinkshellPage::Naming(index).id(),
                page_content(
                    "Linkshell",
                    fields,
                    MenuVerticalPolicy::Clamp,
                    MenuSurface::FeatureOwned,
                ),
            ));
        }
        if row.equipped.is_some() {
            let members = roster
                .filter(|(open, _)| *open == index)
                .map_or(&[][..], |(_, members)| members);
            let member_rows = members
                .iter()
                .map(|member| {
                    let action = if member.is_self {
                        MenuRowAction::ReadOnly
                    } else {
                        MenuRowAction::OpenPage(
                            LinkshellPage::MemberActions(index, member.key).id(),
                        )
                    };
                    action_row(u64::from(member.key), &member.view.jobs, "", action)
                })
                .collect();
            pages.push((
                LinkshellPage::Members(index).id(),
                page_content(
                    "Linkshell",
                    member_rows,
                    MenuVerticalPolicy::Clamp,
                    MenuSurface::FeatureOwned,
                ),
            ));
            for member in members.iter().filter(|member| !member.is_self) {
                pages.push((
                    LinkshellPage::MemberActions(index, member.key).id(),
                    page_content(
                        "Linkshell",
                        vec![action_row(
                            0,
                            "Tell",
                            "Send a chat message directly to this member.",
                            MenuRowAction::Domain(tell_action(member.key)),
                        )],
                        MenuVerticalPolicy::Wrap,
                        MenuSurface::Generic,
                    ),
                ));
            }
        }
        if row.equipped.is_none() {
            let question = |title: &str, yes: ItemAction| {
                let answer = |action: ItemAction, label: &str| {
                    action_row(
                        action as u64,
                        label,
                        "",
                        MenuRowAction::Domain(action.id(index)),
                    )
                };
                let rows = vec![answer(yes, "Yes"), answer(ItemAction::No, "No")];
                if prompt_drawn {
                    page_content(
                        "",
                        rows,
                        MenuVerticalPolicy::SideBySide,
                        MenuSurface::FeatureOwned,
                    )
                } else {
                    page_content(title, rows, MenuVerticalPolicy::Wrap, MenuSurface::Generic)
                }
            };
            pages.push((
                LinkshellPage::DropConfirm(index).id(),
                question(DROP_QUESTION, ItemAction::DropYes),
            ));
            if row.kind != HeldKind::New {
                for (slot, yes) in [ItemAction::SwitchOne, ItemAction::SwitchTwo]
                    .into_iter()
                    .enumerate()
                {
                    if occupied(rows, slot) {
                        pages.push((
                            LinkshellPage::SwitchConfirm(index, slot == 1).id(),
                            question(SWITCH_QUESTION, yes),
                        ));
                    }
                }
            }
        }
    }
    pages
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    presenter: Option<Res<LinkshellPresentationReady>>,
    mut screen: Option<ResMut<LinkshellScreen>>,
    mut providers: ResMut<MenuProviders>,
    query: Res<RosterQuery>,
    prompt: Option<Res<YesNoPrompt>>,
    mut published: Local<Vec<MenuPageId>>,
) {
    let rows = scene
        .as_ref()
        .and_then(|scene| held_rows(&scene.snapshot))
        .filter(|rows| {
            input.is_some()
                && presenter.is_some()
                && screen.is_some()
                && (!rows.is_empty()
                    || scene
                        .as_ref()
                        .is_some_and(|scene| empty_inventory_ready(&scene.snapshot)))
        });
    let Some(rows) = rows else {
        providers.clear_route(MenuRoute::Linkshell);
        published.clear();
        return;
    };
    let roster = scene
        .as_ref()
        .map(|scene| roster_rows(&scene.snapshot, query.active))
        .unwrap_or_default();
    let views: Vec<_> = rows
        .iter()
        .map(|row| LinkshellItemView {
            kind: row.kind.label().to_owned(),
            name: row.name.clone(),
            equipped: row.equipped,
            colour: colour_levels(row),
        })
        .collect();
    let members: Vec<_> = roster.iter().map(|row| row.view.clone()).collect();
    if let Some(screen) = screen.as_deref_mut() {
        if screen.items != views {
            screen.items = views;
        }
        if screen.members != members {
            screen.members = members;
        }
    }
    let pages = pages(
        &rows,
        query.active.map(|active| (active.index, roster.as_slice())),
        prompt.is_some(),
    );
    for page in published.drain(..) {
        if pages.iter().all(|(id, _)| *id != page) {
            providers.clear_page(MenuRoute::Linkshell, page);
        }
    }
    for (page, content) in pages {
        providers
            .publish_presented(MenuRoute::Linkshell, OWNER, page, content)
            .expect("Linkshell owns its pages");
        published.push(page);
    }
}

/// Closes every page above the item list.
fn return_to_list(mode: &mut InputMode) {
    let InputMode::Menu(stack) = mode else {
        return;
    };
    while stack
        .current()
        .and_then(|level| LinkshellPage::of(level.kind))
        .is_some_and(|page| page != LinkshellPage::Root)
    {
        if !stack.pop() {
            break;
        }
    }
}

/// The request an item action sends, if the item's current state allows the action.
fn request(action: ItemAction, row: &HeldRow) -> Option<AgentCommand> {
    let index = row.index;
    match (action, row.kind, row.equipped) {
        (
            ItemAction::SetOne | ItemAction::SetTwo | ItemAction::SwitchOne | ItemAction::SwitchTwo,
            HeldKind::Shell | HeldKind::Sack | HeldKind::Pearl,
            None,
        ) => Some(AgentCommand::LinkshellEquip {
            index,
            second: matches!(action, ItemAction::SetTwo | ItemAction::SwitchTwo),
        }),
        (ItemAction::Unequip, _, Some(slot)) => Some(AgentCommand::LinkshellUnequip {
            index,
            second: slot == 1,
        }),
        (ItemAction::CreatePearl, HeldKind::Shell | HeldKind::Sack, Some(slot)) => {
            Some(AgentCommand::LinkshellCreatePearl { second: slot == 1 })
        }
        (ItemAction::DropYes, _, None) => Some(AgentCommand::DropItem {
            container: 0,
            index,
            quantity: 1,
        }),
        _ => None,
    }
}

fn apply_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    scene: Option<Res<SceneState>>,
    command: Option<Res<CommandTx>>,
    query: Res<RosterQuery>,
    mut mode: Option<ResMut<InputMode>>,
) {
    for action in actions.read() {
        if action.selection.projection.route != MenuRoute::Linkshell
            || providers.resolve(action.selection).is_err()
        {
            continue;
        }
        if action.action.0 & TELL_CLASS != 0 {
            // The draft only fills the chat line; nothing leaves before the player submits it.
            let key = (action.action.0 & u64::from(u32::MAX)) as u32;
            let draft = scene
                .as_ref()
                .and_then(|scene| tell_draft(&roster_rows(&scene.snapshot, query.active), key));
            if let (Some(draft), Some(mode)) = (draft, mode.as_deref_mut()) {
                *mode = InputMode::Chat(draft);
            }
            continue;
        }
        let Some((item_action, index)) = ItemAction::decode(action.action) else {
            continue;
        };
        let Some(mode) = mode.as_deref_mut() else {
            continue;
        };
        let rows = scene
            .as_ref()
            .and_then(|scene| held_rows(&scene.snapshot))
            .unwrap_or_default();
        let question = match item_action {
            ItemAction::Drop => Some(LinkshellPage::DropConfirm(index)),
            ItemAction::SetOne if occupied(&rows, 0) => {
                Some(LinkshellPage::SwitchConfirm(index, false))
            }
            ItemAction::SetTwo if occupied(&rows, 1) => {
                Some(LinkshellPage::SwitchConfirm(index, true))
            }
            _ => None,
        };
        if let Some(question) = question {
            if let InputMode::Menu(stack) = mode {
                stack.push(question.kind());
                // Each question opens on No.
                if let Some(level) = stack.current_mut() {
                    level.cursor = 1;
                }
            }
            continue;
        }
        let row = rows.into_iter().find(|row| row.index == index);
        if let (Some(request), Some(command)) = (
            row.and_then(|row| request(item_action, &row)),
            command.as_ref(),
        ) {
            if command.0.try_send(request).is_err() {
                continue;
            }
        } else if item_action != ItemAction::No {
            continue;
        }
        return_to_list(mode);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FormKey {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
    Letter(char),
    Erase,
}

#[derive(Debug, PartialEq, Eq)]
enum FormOutcome {
    Stay,
    Close,
    Submit,
}

/// Applies one key to the naming form.
fn press(form: &mut LinkshellNamingForm, focus: &mut NamingField, key: FormKey) -> FormOutcome {
    if form.editing {
        match key {
            FormKey::Letter(letter)
                if letter.is_ascii_alphabetic() && form.name.len() < NAME_LETTER_LIMIT =>
            {
                form.name.push(letter);
            }
            FormKey::Erase => {
                form.name.pop();
            }
            FormKey::Confirm | FormKey::Cancel => form.editing = false,
            _ => {}
        }
        return FormOutcome::Stay;
    }
    if let (Some(channel), Some(before)) = (focus.channel(), form.adjusting) {
        let level = &mut form.levels[channel];
        match key {
            FormKey::Left => *level = level.saturating_sub(1),
            FormKey::Right => *level = (*level + 1).min(COLOUR_LEVEL_MAX),
            FormKey::Confirm => form.adjusting = None,
            FormKey::Cancel => {
                *level = before;
                form.adjusting = None;
            }
            _ => {}
        }
        return FormOutcome::Stay;
    }
    const SLIDERS: [NamingField; 3] = [NamingField::Red, NamingField::Green, NamingField::Blue];
    match (*focus, focus.channel(), key) {
        (_, _, FormKey::Cancel) | (NamingField::Cancel, _, FormKey::Confirm) => {
            return FormOutcome::Close
        }
        (NamingField::Ok, _, FormKey::Confirm) if !form.name.is_empty() => {
            return FormOutcome::Submit
        }
        (NamingField::Name, _, FormKey::Confirm) => form.editing = true,
        (NamingField::Name, _, FormKey::Right) => *focus = NamingField::Red,
        (_, Some(channel), FormKey::Up) => *focus = SLIDERS[(channel + 2) % 3],
        (_, Some(channel), FormKey::Down) => *focus = SLIDERS[(channel + 1) % 3],
        (_, Some(_), FormKey::Left) => *focus = NamingField::Name,
        (_, Some(_), FormKey::Right) => *focus = NamingField::Ok,
        (_, Some(channel), FormKey::Confirm) => form.adjusting = Some(form.levels[channel]),
        (NamingField::Ok, _, FormKey::Right) => *focus = NamingField::Cancel,
        (NamingField::Ok, _, FormKey::Left) => *focus = NamingField::Blue,
        (NamingField::Cancel, _, FormKey::Left) => *focus = NamingField::Ok,
        _ => {}
    }
    FormOutcome::Stay
}

/// Text entry takes letters before the navigation bindings, which can use letter keys.
fn form_key(key: &Key, editing: bool, bindings: Option<&Bindings>) -> Option<FormKey> {
    if editing {
        match key {
            Key::Character(text) => {
                let mut letters = text.chars();
                return match (letters.next(), letters.next()) {
                    (Some(letter), None) => Some(FormKey::Letter(letter)),
                    _ => None,
                };
            }
            Key::Backspace => return Some(FormKey::Erase),
            Key::Enter => return Some(FormKey::Confirm),
            Key::Escape => return Some(FormKey::Cancel),
            _ => {}
        }
    }
    let bindings = bindings?;
    [
        (Action::NavUp, FormKey::Up),
        (Action::NavDown, FormKey::Down),
        (Action::NavLeft, FormKey::Left),
        (Action::NavRight, FormKey::Right),
        (Action::NavConfirm, FormKey::Confirm),
        (Action::NavCancel, FormKey::Cancel),
    ]
    .into_iter()
    .find(|(action, _)| bindings.matches_logical(*action, key))
    .map(|(_, form_key)| form_key)
}

fn naming_index(mode: Option<&InputMode>) -> Option<(u8, usize)> {
    let InputMode::Menu(stack) = mode? else {
        return None;
    };
    let level = stack.current()?;
    match LinkshellPage::of(level.kind)? {
        LinkshellPage::Naming(index) => Some((index, level.cursor)),
        _ => None,
    }
}

/// Owns every key while the naming form is open.
fn naming_keys(
    mut events: KeyEventStreams,
    bindings: Option<Res<Bindings>>,
    command: Option<Res<CommandTx>>,
    mut mode: Option<ResMut<InputMode>>,
    mut claims: ResMut<WorldKeyClaims>,
    mut form: ResMut<LinkshellNamingForm>,
) {
    let keys: Vec<_> = events
        .keyboard
        .read()
        .chain(events.pad.read().map(|event| &event.0))
        .filter(|event| event.state == bevy::input::ButtonState::Pressed)
        .map(|event| event.logical_key.clone())
        .collect();
    for key in keys {
        let Some((index, cursor)) = naming_index(mode.as_deref()) else {
            break;
        };
        claims.claim(&key);
        let (Some(mut focus), Some(form_key)) = (
            NamingField::at(cursor),
            form_key(&key, form.editing, bindings.as_deref()),
        ) else {
            continue;
        };
        let outcome = press(&mut form, &mut focus, form_key);
        let Some(mode) = mode.as_deref_mut() else {
            break;
        };
        if let InputMode::Menu(stack) = mode {
            if let Some(level) = stack.current_mut() {
                level.cursor = focus as usize;
            }
        }
        let sent = outcome == FormOutcome::Submit
            && command.as_ref().is_some_and(|command| {
                command
                    .0
                    .try_send(AgentCommand::LinkshellName {
                        index,
                        name: form.name.clone(),
                        rgb: form.levels,
                    })
                    .is_ok()
            });
        if sent || outcome == FormOutcome::Close {
            return_to_list(mode);
        }
    }
    // A reopened form starts empty.
    if naming_index(mode.as_deref()).is_none() && *form != LinkshellNamingForm::default() {
        *form = LinkshellNamingForm::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{
        ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource, ChatSourceValue,
        ContainerView, HeldLinkshellItems, InventoryItem, SelfChatSources,
    };

    fn snapshot() -> SceneSnapshot {
        SceneSnapshot {
            stage: Stage::InZone,
            self_char_id: Some(7),
            zone_generation: 3,
            inventory_initial_load_complete: true,
            containers: vec![ContainerView {
                id: 0,
                capacity: 30,
                items: Vec::new(),
            }],
            self_chat_sources: Some(SelfChatSources {
                self_id: 7,
                zone_generation: 3,
                epoch: 4,
                revision: 0,
                linkshells: std::array::from_fn(|_| ChatLinkshellSource {
                    reference: ChatSourceValue::initialized(ChatLinkshellReference::default()),
                    item: ChatSourceValue::initialized(ChatLinkshellItem::default()),
                }),
                linkshell_bypass: ChatSourceValue::initialized(0),
                unity_affiliation: ChatSourceValue::initialized(0),
                unity_ready: ChatSourceValue::initialized(false),
            }),
            held_linkshell_items: Some(HeldLinkshellItems {
                self_id: 7,
                zone_generation: 3,
                epoch: 4,
                revision: 0,
                items: Vec::new(),
            }),
            ..Default::default()
        }
    }

    #[test]
    fn empty_page_requires_complete_current_inventory_and_receipts() {
        let mut value = snapshot();
        assert!(empty_inventory_ready(&value));
        value.inventory_initial_load_complete = false;
        assert!(!empty_inventory_ready(&value));
        value.inventory_initial_load_complete = true;
        value.held_linkshell_items.as_mut().unwrap().epoch += 1;
        assert!(!empty_inventory_ready(&value));
        value.held_linkshell_items.as_mut().unwrap().epoch -= 1;
        value.containers[0].items.push(InventoryItem {
            container: 0,
            index: 1,
            item_no: 512,
            quantity: 1,
            locked: false,
            unselectable: false,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        });
        assert!(!empty_inventory_ready(&value));
    }
    #[test]
    fn unopened_shell_is_projected_from_current_main_inventory() {
        let mut value = snapshot();
        value.containers[0].items.push(InventoryItem {
            container: 0,
            index: 6,
            item_no: 512,
            quantity: 1,
            locked: false,
            unselectable: false,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        });
        assert_eq!(
            held_rows(&value),
            Some(vec![HeldRow {
                index: 6,
                kind: HeldKind::New,
                name: None,
                metadata: None,
                equipped: None,
            }])
        );
        value.held_linkshell_items.as_mut().unwrap().epoch += 1;
        assert_eq!(held_rows(&value), None);
    }

    #[test]
    fn held_projection_requires_matching_current_named_receipt() {
        let mut value = snapshot();
        value.containers[0].items.push(InventoryItem {
            container: 0,
            index: 7,
            item_no: 513,
            quantity: 1,
            locked: false,
            unselectable: false,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        });
        assert!(held_rows(&value).is_none());
        value.held_linkshell_items.as_mut().unwrap().items.push(
            kuluu_snapshot::HeldLinkshellItem {
                container: 0,
                index: 7,
                item: ChatSourceValue::received(ChatLinkshellItem {
                    item_number: 513,
                    name: Some("Example".into()),
                    metadata: kuluu_snapshot::ChatItemMetadata::Received([1; 24]),
                }),
            },
        );
        assert_eq!(
            held_rows(&value).unwrap()[0].name.as_deref(),
            Some("Example")
        );
        value.held_linkshell_items.as_mut().unwrap().items[0]
            .item
            .value
            .item_number = 515;
        assert!(held_rows(&value).is_none());
        value.held_linkshell_items.as_mut().unwrap().items[0]
            .item
            .value
            .item_number = 513;
        value.zone_generation += 1;
        assert!(held_rows(&value).is_none());
    }

    fn row(index: u8, kind: HeldKind, group: u8, equipped: Option<usize>) -> HeldRow {
        let mut bytes = [0u8; 24];
        bytes[0] = group;
        bytes[8] = match kind {
            HeldKind::Pearl => 3,
            HeldKind::Sack => 2,
            _ => 1,
        };
        HeldRow {
            index,
            kind,
            name: (kind != HeldKind::New).then(|| "Group".into()),
            metadata: (kind != HeldKind::New).then_some(bytes),
            equipped,
        }
    }

    fn labels(row: &HeldRow) -> Vec<(String, String)> {
        action_rows(row)
            .into_iter()
            .map(|row| (row.label, row.help))
            .collect()
    }

    #[test]
    fn equipped_item_disables_other_items_of_its_group() {
        let rows = [
            row(9, HeldKind::Shell, 5, Some(1)),
            row(14, HeldKind::Pearl, 5, None),
            row(15, HeldKind::Pearl, 6, None),
            row(16, HeldKind::New, 0, None),
        ];
        assert_eq!(
            rows.iter()
                .map(|row| selectable(row, &rows))
                .collect::<Vec<_>>(),
            [true, false, true, true]
        );
        let unequipped = [
            row(9, HeldKind::Shell, 5, None),
            row(14, HeldKind::Pearl, 5, None),
        ];
        assert!(unequipped.iter().all(|row| selectable(row, &unequipped)));
    }

    #[test]
    fn action_rows_follow_the_item_state() {
        let pair = |label: &str, help: &str| (label.to_owned(), help.to_owned());
        assert_eq!(
            labels(&row(6, HeldKind::New, 0, None)),
            [
                pair("Name Link.", "Give a name to your linkshell group."),
                pair("Drop", DROP_HELP),
            ]
        );
        for kind in [HeldKind::Shell, HeldKind::Sack, HeldKind::Pearl] {
            assert_eq!(
                labels(&row(6, kind, 1, None)),
                [
                    pair("Set as No.1", EQUIP_HELP),
                    pair("Set as No.2", EQUIP_HELP),
                    pair("Drop", DROP_HELP),
                ]
            );
        }
        let list = pair(
            "Link List",
            "Display members currently linked to this group.",
        );
        for kind in [HeldKind::Shell, HeldKind::Sack] {
            assert_eq!(
                labels(&row(6, kind, 1, Some(0))),
                [
                    list.clone(),
                    pair("Unequip", EQUIP_HELP),
                    pair("Create Pearl", "Create a linkpearl."),
                ]
            );
        }
        assert_eq!(
            labels(&row(6, HeldKind::Pearl, 1, Some(1))),
            [list, pair("Unequip", EQUIP_HELP),]
        );
    }

    /// The inventory of the mixed reference trial (docs/linkshell-observations.md).
    fn mixed(one: Option<u8>, two: Option<u8>) -> Vec<HeldRow> {
        [
            (12, HeldKind::Pearl, 2),
            (13, HeldKind::Sack, 1),
            (14, HeldKind::Shell, 1),
            (15, HeldKind::Shell, 2),
            (16, HeldKind::Pearl, 1),
        ]
        .into_iter()
        .map(|(index, kind, group)| {
            let slot = [one, two].iter().position(|held| *held == Some(index));
            row(index, kind, group, slot)
        })
        .collect()
    }

    #[test]
    fn mixed_inventory_dims_the_groups_that_have_an_equipped_item() {
        let enabled = |rows: Vec<HeldRow>| -> Vec<bool> {
            pages(&rows, None, true)[0]
                .1
                .rows
                .iter()
                .map(|row| row.enabled)
                .collect()
        };
        assert_eq!(enabled(mixed(None, None)), [true; 5]);
        assert_eq!(
            enabled(mixed(Some(14), None)),
            [true, false, true, true, false]
        );
        assert_eq!(
            enabled(mixed(Some(14), Some(15))),
            [false, false, true, true, false]
        );
        assert_eq!(
            enabled(mixed(Some(13), Some(15))),
            [false, true, false, true, false]
        );
        let labels: Vec<_> = pages(&mixed(None, None), None, true)[0]
            .1
            .rows
            .iter()
            .map(|row| row.label.clone())
            .collect();
        assert_eq!(
            labels,
            [
                "Linkpearl",
                "Pearlsack",
                "Linkshell",
                "Linkshell",
                "Linkpearl"
            ]
        );
    }

    #[test]
    fn an_occupied_slot_gets_the_switch_question() {
        let has = |rows: &[HeldRow], page: LinkshellPage| {
            pages(rows, None, true)
                .iter()
                .any(|(id, _)| *id == page.id())
        };
        let rows = mixed(Some(13), None);
        assert!(has(&rows, LinkshellPage::SwitchConfirm(12, false)));
        assert!(!has(&rows, LinkshellPage::SwitchConfirm(12, true)));
        assert!(!has(&rows, LinkshellPage::SwitchConfirm(13, false)));
        assert!(!has(
            &mixed(None, None),
            LinkshellPage::SwitchConfirm(12, false)
        ));
        let question = pages(&rows, None, true)
            .into_iter()
            .find(|(id, _)| *id == LinkshellPage::SwitchConfirm(12, false).id())
            .unwrap()
            .1;
        assert_eq!(question.title, "");
        assert_eq!(question.vertical, MenuVerticalPolicy::SideBySide);
        assert_eq!(question.presentation.surface, MenuSurface::FeatureOwned);
        let generic = pages(&rows, None, false)
            .into_iter()
            .find(|(id, _)| *id == LinkshellPage::SwitchConfirm(12, false).id())
            .unwrap()
            .1;
        assert_eq!(generic.title, SWITCH_QUESTION);
        assert_eq!(generic.vertical, MenuVerticalPolicy::Wrap);
        assert_eq!(
            question.rows[0].action,
            MenuRowAction::Domain(ItemAction::SwitchOne.id(12))
        );
        assert_eq!(
            question.rows[1].action,
            MenuRowAction::Domain(ItemAction::No.id(12))
        );
        assert_eq!(
            request(ItemAction::SwitchOne, &rows[0]),
            Some(AgentCommand::LinkshellEquip {
                index: 12,
                second: false
            })
        );
        assert_eq!(request(ItemAction::No, &rows[0]), None);
    }

    #[test]
    fn an_unopened_shell_waits_while_no1_is_occupied() {
        let mut rows = mixed(Some(14), None);
        rows.push(row(20, HeldKind::New, 0, None));
        let new = rows.len() - 1;
        assert!(!selectable(&rows[new], &rows));
        // Only No.1 is observed to hold it back; unequipping No.1 releases it.
        rows[2].equipped = None;
        rows[3].equipped = Some(1);
        assert!(selectable(&rows[new], &rows));
        rows[3].equipped = None;
        assert!(selectable(&rows[new], &rows));
    }

    #[test]
    fn questions_show_in_the_shared_prompt_and_clear_with_the_page() {
        let mut app = App::new();
        app.init_resource::<YesNoPrompt>();
        let mut stack = kuluu_render::MenuStack::default();
        stack.push(LinkshellPage::DropConfirm(6).kind());
        stack.current_mut().unwrap().cursor = 1;
        app.insert_resource(InputMode::Menu(stack))
            .add_systems(Update, publish_prompt);
        app.update();
        assert_eq!(
            app.world().resource::<YesNoPrompt>().0,
            Some((DROP_QUESTION.to_owned(), 1))
        );
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert_eq!(app.world().resource::<YesNoPrompt>().0, None);
        // Another feature's question stays.
        app.world_mut().resource_mut::<YesNoPrompt>().0 = Some(("Stop?".into(), 0));
        app.update();
        assert!(app.world().resource::<YesNoPrompt>().0.is_some());
    }

    #[test]
    fn group_colour_levels_come_from_the_item_data() {
        let mut pearl = row(12, HeldKind::Pearl, 2, None);
        pearl.metadata.as_mut().unwrap()[6..8].copy_from_slice(&[0x85, 0xF7]);
        assert_eq!(colour_levels(&pearl), Some([5, 8, 7]));
        assert_eq!(colour_levels(&row(6, HeldKind::New, 0, None)), None);
    }

    #[test]
    fn a_pearlsack_equips_and_creates_pearls_like_a_shell() {
        let sack = row(13, HeldKind::Sack, 1, None);
        assert_eq!(
            request(ItemAction::SetOne, &sack),
            Some(AgentCommand::LinkshellEquip {
                index: 13,
                second: false
            })
        );
        assert_eq!(
            request(
                ItemAction::CreatePearl,
                &row(13, HeldKind::Sack, 1, Some(0))
            ),
            Some(AgentCommand::LinkshellCreatePearl { second: false })
        );
    }

    #[test]
    fn actions_send_requests_only_in_a_matching_item_state() {
        let shell = row(12, HeldKind::Shell, 1, None);
        assert_eq!(
            request(ItemAction::SetTwo, &shell),
            Some(AgentCommand::LinkshellEquip {
                index: 12,
                second: true
            })
        );
        assert_eq!(request(ItemAction::Unequip, &shell), None);
        assert_eq!(request(ItemAction::CreatePearl, &shell), None);
        assert_eq!(
            request(ItemAction::DropYes, &shell),
            Some(AgentCommand::DropItem {
                container: 0,
                index: 12,
                quantity: 1
            })
        );
        let equipped = row(12, HeldKind::Shell, 1, Some(1));
        assert_eq!(request(ItemAction::SetOne, &equipped), None);
        assert_eq!(request(ItemAction::DropYes, &equipped), None);
        assert_eq!(
            request(ItemAction::Unequip, &equipped),
            Some(AgentCommand::LinkshellUnequip {
                index: 12,
                second: true
            })
        );
        assert_eq!(
            request(ItemAction::CreatePearl, &equipped),
            Some(AgentCommand::LinkshellCreatePearl { second: true })
        );
        assert_eq!(
            request(
                ItemAction::CreatePearl,
                &row(7, HeldKind::Pearl, 1, Some(0))
            ),
            None
        );
        assert_eq!(
            request(ItemAction::SetOne, &row(7, HeldKind::New, 0, None)),
            None
        );
        for action in ItemAction::ALL {
            assert_eq!(ItemAction::decode(action.id(200)), Some((action, 200)));
        }
    }

    fn presses(
        form: &mut LinkshellNamingForm,
        focus: &mut NamingField,
        keys: &[FormKey],
    ) -> FormOutcome {
        keys.iter()
            .map(|key| press(form, focus, *key))
            .last()
            .unwrap_or(FormOutcome::Stay)
    }

    #[test]
    fn name_entry_takes_twenty_letters_and_keeps_text_on_either_exit() {
        let mut form = LinkshellNamingForm::default();
        let mut focus = NamingField::Name;
        assert_eq!(
            press(&mut form, &mut focus, FormKey::Letter('a')),
            FormOutcome::Stay
        );
        assert!(form.name.is_empty());
        press(&mut form, &mut focus, FormKey::Confirm);
        assert!(form.editing);
        for letter in "Ab1 c".chars().chain(std::iter::repeat_n('z', 30)) {
            press(&mut form, &mut focus, FormKey::Letter(letter));
        }
        assert_eq!(form.name, format!("Abc{}", "z".repeat(17)));
        press(&mut form, &mut focus, FormKey::Erase);
        // Arrow keys do not move the focus during entry.
        press(&mut form, &mut focus, FormKey::Right);
        assert_eq!(focus, NamingField::Name);
        assert_eq!(
            press(&mut form, &mut focus, FormKey::Cancel),
            FormOutcome::Stay
        );
        assert!(!form.editing);
        assert_eq!(form.name.len(), 19);
        press(&mut form, &mut focus, FormKey::Confirm);
        press(&mut form, &mut focus, FormKey::Confirm);
        assert!(!form.editing);
        assert_eq!(form.name.len(), 19);
        assert_eq!(
            press(&mut form, &mut focus, FormKey::Cancel),
            FormOutcome::Close
        );
    }

    #[test]
    fn focus_follows_the_observed_order() {
        use FormKey::{Confirm, Down, Left, Right, Up};
        let mut form = LinkshellNamingForm::default();
        let mut focus = NamingField::Name;
        presses(&mut form, &mut focus, &[Up, Down, Left]);
        assert_eq!(focus, NamingField::Name);
        press(&mut form, &mut focus, Right);
        assert_eq!(focus, NamingField::Red);
        press(&mut form, &mut focus, Up);
        assert_eq!(focus, NamingField::Blue);
        press(&mut form, &mut focus, Down);
        assert_eq!(focus, NamingField::Red);
        press(&mut form, &mut focus, Down);
        assert_eq!(focus, NamingField::Green);
        press(&mut form, &mut focus, Left);
        assert_eq!(focus, NamingField::Name);
        presses(&mut form, &mut focus, &[Right, Down, Down, Right]);
        assert_eq!(focus, NamingField::Ok);
        // OK does nothing without a name.
        assert_eq!(press(&mut form, &mut focus, Confirm), FormOutcome::Stay);
        // Left from OK selects the last slider; Left from Cancel returns to OK.
        press(&mut form, &mut focus, Left);
        assert_eq!(focus, NamingField::Blue);
        press(&mut form, &mut focus, Right);
        assert_eq!(focus, NamingField::Ok);
        press(&mut form, &mut focus, Right);
        assert_eq!(focus, NamingField::Cancel);
        press(&mut form, &mut focus, Left);
        assert_eq!(focus, NamingField::Ok);
        press(&mut form, &mut focus, Right);
        presses(&mut form, &mut focus, &[Right, Up]);
        assert_eq!(focus, NamingField::Cancel);
        assert_eq!(press(&mut form, &mut focus, Confirm), FormOutcome::Close);
        form.name = "Aprobe".into();
        focus = NamingField::Ok;
        assert_eq!(press(&mut form, &mut focus, Confirm), FormOutcome::Submit);
    }

    #[test]
    fn slider_adjustment_keeps_on_confirm_and_reverts_on_cancel() {
        use FormKey::{Cancel, Confirm, Down, Left, Right, Up};
        let mut form = LinkshellNamingForm::default();
        let mut focus = NamingField::Green;
        // Left and Right move the focus until Enter starts the adjustment.
        presses(
            &mut form,
            &mut focus,
            &[Confirm, Left, Left, Left, Up, Down],
        );
        assert_eq!((focus, form.levels), (NamingField::Green, [7, 4, 7]));
        assert_eq!(press(&mut form, &mut focus, Cancel), FormOutcome::Stay);
        assert_eq!((form.levels, form.adjusting), ([7, 7, 7], None));
        let right = [Right; 20];
        press(&mut form, &mut focus, Confirm);
        presses(&mut form, &mut focus, &right);
        press(&mut form, &mut focus, Confirm);
        assert_eq!((form.levels, form.adjusting), ([7, 15, 7], None));
        press(&mut form, &mut focus, Confirm);
        presses(&mut form, &mut focus, &[Left; 20]);
        assert_eq!(form.levels, [7, 0, 7]);
    }

    #[test]
    fn entry_reads_letters_before_navigation_bindings() {
        let letter = Key::Character("w".into());
        assert_eq!(form_key(&letter, true, None), Some(FormKey::Letter('w')));
        assert_eq!(form_key(&Key::Enter, true, None), Some(FormKey::Confirm));
        assert_eq!(form_key(&Key::Escape, true, None), Some(FormKey::Cancel));
        assert_eq!(form_key(&Key::Backspace, true, None), Some(FormKey::Erase));
        assert_eq!(form_key(&letter, false, None), None);
    }

    fn roster_row(id: u32, name: &str, zone: u16) -> kuluu_snapshot::LinkshellRosterRow {
        kuluu_snapshot::LinkshellRosterRow {
            id: Some(id),
            name: name.into(),
            zone: Some(zone),
            jobs: Some((3, 3)),
            levels: Some((99, 49)),
            race: Some(1),
            nation: Some(0),
            nation_rank: Some(1),
            ..Default::default()
        }
    }

    fn answered(shell_id: u32, request: u64) -> SceneSnapshot {
        let mut value = snapshot();
        value.zone_id = Some(100);
        value.linkshell_roster = kuluu_snapshot::LinkshellRosterView {
            state: LinkshellRosterState::Rows,
            shell_id,
            request,
            rows: vec![
                roster_row(12, "Surveytwon", 100),
                roster_row(11, "Surveytwor", 230),
            ],
        };
        value
    }

    fn query(index: u8, shell_id: u32, request: u64) -> ActiveQuery {
        ActiveQuery {
            index,
            shell_id,
            request,
        }
    }

    #[test]
    fn rows_show_only_the_answer_to_the_open_query() {
        let value = answered(5, 2);
        let rows = roster_rows(&value, Some(query(6, 5, 2)));
        let names: Vec<_> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["Surveytwon", "Surveytwor"]);
        assert_eq!(rows[0].view.zone, None, "a member in the player's zone");
        assert_eq!(rows[1].view.zone, Some(230));
        assert_eq!(rows[1].view.jobs, "[WHM99/WHM49]Hum");
        assert!(roster_rows(&value, None).is_empty(), "no page is open");
        assert!(
            roster_rows(&value, Some(query(6, 5, 3))).is_empty(),
            "late answer"
        );
        assert!(
            roster_rows(&value, Some(query(6, 9, 2))).is_empty(),
            "another shell"
        );
        let mut waiting = value;
        waiting.linkshell_roster.state = LinkshellRosterState::Pending;
        assert!(roster_rows(&waiting, Some(query(6, 5, 2))).is_empty());
    }

    #[test]
    fn rows_mark_the_player_and_keep_the_server_order() {
        let mut value = answered(5, 2);
        value.self_char_id = Some(11);
        let rows = roster_rows(&value, Some(query(6, 5, 2)));
        assert_eq!(
            rows.iter().map(|row| row.is_self).collect::<Vec<_>>(),
            [false, true]
        );
    }

    #[test]
    fn a_page_opening_sends_one_query_and_a_reopen_sends_the_next() {
        let mut state = RosterQuery::default();
        assert_eq!(roster_step(&state, None), RosterStep::Clear);
        let RosterStep::Send(first) = roster_step(&state, Some((6, 5))) else {
            panic!("an opening page asks");
        };
        assert_eq!((first.shell_id, first.request), (5, 1));
        state.last_request = first.request;
        state.active = Some(first);
        assert_eq!(roster_step(&state, Some((6, 5))), RosterStep::Keep);
        // Closing the page clears the query; the next opening asks again.
        state.active = None;
        let RosterStep::Send(second) = roster_step(&state, Some((6, 5))) else {
            panic!("a reopened page asks again");
        };
        assert_eq!(second.request, 2);
        // Another shell under the same page replaces the query.
        state.active = Some(second);
        assert!(matches!(
            roster_step(&state, Some((6, 8))),
            RosterStep::Send(next) if next.shell_id == 8
        ));
    }

    #[test]
    fn member_rows_open_a_tell_menu_except_the_players_own() {
        let equipped = [row(6, HeldKind::Shell, 5, Some(0))];
        let mut value = answered(5, 2);
        value.self_char_id = Some(12);
        let roster = roster_rows(&value, Some(query(6, 5, 2)));
        let pages = pages(&equipped, Some((6, roster.as_slice())), true);
        let page = |wanted: MenuPageId| pages.iter().find(|(id, _)| *id == wanted).map(|(_, c)| c);
        let members = page(LinkshellPage::Members(6).id()).unwrap();
        assert_eq!(members.rows.len(), 2);
        assert_eq!(members.rows[0].action, MenuRowAction::ReadOnly);
        assert_eq!(
            members.rows[1].action,
            MenuRowAction::OpenPage(LinkshellPage::MemberActions(6, 11).id())
        );
        assert_eq!(members.rows[1].id, MenuRowId(11));
        let tell = page(LinkshellPage::MemberActions(6, 11).id()).unwrap();
        assert_eq!(tell.rows.len(), 1);
        assert_eq!(tell.rows[0].label, "Tell");
        assert_eq!(
            tell.rows[0].help,
            "Send a chat message directly to this member."
        );
        assert_eq!(tell.rows[0].action, MenuRowAction::Domain(tell_action(11)));
        assert!(page(LinkshellPage::MemberActions(6, 12).id()).is_none());
    }

    #[test]
    fn an_unanswered_list_still_publishes_an_empty_members_page() {
        let equipped = [row(6, HeldKind::Shell, 5, Some(0))];
        let pages = pages(&equipped, None, true);
        let members = pages
            .iter()
            .find(|(id, _)| *id == LinkshellPage::Members(6).id())
            .expect("the page exists so that opening it can ask");
        assert!(members.1.rows.is_empty());
        assert_eq!(shell_id(&equipped[0]), Some(5));
    }

    #[test]
    fn tell_fills_the_chat_line_with_the_member_name_and_nothing_else() {
        let value = answered(5, 2);
        let roster = roster_rows(&value, Some(query(6, 5, 2)));
        let draft = tell_draft(&roster, 11).expect("another member");
        assert_eq!(draft.text, "/tell Surveytwor ");
        assert_eq!(draft.cursor(), draft.text.len());
        assert!(tell_draft(&roster, 99).is_none());
        let mut own = answered(5, 2);
        own.self_char_id = Some(11);
        let roster = roster_rows(&own, Some(query(6, 5, 2)));
        assert!(tell_draft(&roster, 11).is_none());
    }

    #[test]
    fn plugin_publishes_only_with_dependencies_and_clears_on_exit() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        let mut scene = SceneState::default();
        scene.snapshot = snapshot();
        app.insert_resource(scene)
            .insert_resource(ProviderMenuInputAvailable)
            .add_plugins(LinkshellMenuPlugin);
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .is_none());
        app.insert_resource(LinkshellPresentationReady)
            .init_resource::<LinkshellScreen>();
        app.update();
        let page = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .unwrap();
        assert!(page.rows.is_empty());
        assert_eq!(page.presentation.surface, MenuSurface::FeatureOwned);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers[0]
            .items
            .push(InventoryItem {
                container: 0,
                index: 6,
                item_no: 512,
                quantity: 1,
                locked: false,
                unselectable: false,
                charges_remaining: None,
                next_use_vana_ts: None,
                use_delay_end_vana_ts: None,
                ready: None,
                bazaar_price: 0,
            });
        app.update();
        let page = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .unwrap();
        assert_eq!(page.rows[0].label, "New Linkshell");
        assert_eq!(
            page.rows[0].action,
            MenuRowAction::OpenPage(LinkshellPage::Actions(6).id())
        );
        let providers = app.world().resource::<MenuProviders>();
        let page = |page: LinkshellPage| providers.projection(MenuRoute::Linkshell, page.id());
        let actions = page(LinkshellPage::Actions(6)).unwrap();
        assert_eq!(actions.presentation.surface, MenuSurface::Generic);
        assert_eq!(actions.vertical, MenuVerticalPolicy::Wrap);
        let naming = page(LinkshellPage::Naming(6)).unwrap();
        assert_eq!(naming.rows.len(), NamingField::ALL.len());
        assert!(naming.presentation.retain_root_backdrop);
        assert_eq!(
            page(LinkshellPage::DropConfirm(6)).unwrap().rows[1].label,
            "No"
        );
        assert!(page(LinkshellPage::Members(6)).is_none());
        // A named item whose item data has not arrived keeps the route closed.
        let mut sack = app.world().resource::<SceneState>().snapshot.containers[0].items[0].clone();
        sack.index = 7;
        sack.item_no = 514;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers[0]
            .items
            .push(sack);
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .is_none());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers[0]
            .items
            .pop();
        app.update();
        // Pages of a row that left the inventory close with it.
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers[0]
            .items
            .clear();
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        assert!(providers
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .is_some());
        assert!(providers
            .projection(MenuRoute::Linkshell, LinkshellPage::Actions(6).id())
            .is_none());
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::Launcher);
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Linkshell, MenuPageId::ROOT)
            .is_none());
    }
}
