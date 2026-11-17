//! Publishes the Linkshell item list, its item actions, the naming form and the Link List.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use kuluu_render::hud::linkshell::{
    LinkshellItemView, LinkshellMemberView, LinkshellNamingForm, LinkshellPage,
    LinkshellPresentationReady, LinkshellScreen, NamingField, COLOUR_LEVEL_MAX, NAME_LETTER_LIMIT,
};
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::{Action, Bindings, InputMode, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{SceneSnapshot, Stage};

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
            .add_message::<ProviderMenuAction>()
            .add_message::<KeyboardInput>()
            .add_message::<PadKeyEvent>()
            .add_systems(
                Update,
                (
                    publish.in_set(MenuNavigationSet::Providers),
                    naming_keys
                        .after(handle_input_system)
                        .before(super::text_input_system),
                    apply_actions.in_set(NativeProviderMenuSet::Effects),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

fn reset(mut providers: ResMut<MenuProviders>, mut form: ResMut<LinkshellNamingForm>) {
    providers.clear_route(MenuRoute::Linkshell);
    *form = LinkshellNamingForm::default();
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
fn selectable(row: &HeldRow, rows: &[HeldRow]) -> bool {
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
        (kind, Some(slot)) => {
            // The reference shows the equip text for slot No.1 and this text for slot No.2.
            let help = if slot == 0 {
                EQUIP_HELP
            } else {
                "Deactivate Linkshell item and quit its chat channel."
            };
            let mut rows = vec![link_list(), domain(ItemAction::Unequip, "Unequip", help)];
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

/// The player's own Link List row. The support job stays blank until its source is known.
fn own_member(snapshot: &SceneSnapshot) -> Option<LinkshellMemberView> {
    let self_id = snapshot.self_char_id?;
    let name = snapshot
        .entities
        .iter()
        .find(|entity| entity.id == self_id)?
        .name
        .clone()?;
    let job = ffxi_vocab::job_names::abbrev(snapshot.main_job.into())?;
    let level = snapshot.job_levels.get(usize::from(snapshot.main_job))?;
    Some(LinkshellMemberView {
        jobs: format!("[{job}{level}/      ]"),
        name,
    })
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
fn pages(
    rows: &[HeldRow],
    member: Option<&LinkshellMemberView>,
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
        if let (Some(_), Some(member)) = (row.equipped, member) {
            pages.push((
                LinkshellPage::Members(index).id(),
                page_content(
                    "Linkshell",
                    vec![action_row(0, &member.jobs, "", MenuRowAction::ReadOnly)],
                    MenuVerticalPolicy::Clamp,
                    MenuSurface::FeatureOwned,
                ),
            ));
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
                page_content(
                    title,
                    vec![answer(yes, "Yes"), answer(ItemAction::No, "No")],
                    MenuVerticalPolicy::Wrap,
                    MenuSurface::Generic,
                )
            };
            pages.push((
                LinkshellPage::DropConfirm(index).id(),
                question("Dispose of this item?", ItemAction::DropYes),
            ));
            if row.kind != HeldKind::New {
                for (slot, yes) in [ItemAction::SwitchOne, ItemAction::SwitchTwo]
                    .into_iter()
                    .enumerate()
                {
                    if occupied(rows, slot) {
                        pages.push((
                            LinkshellPage::SwitchConfirm(index, slot == 1).id(),
                            question("Switch to this linkshell group?", yes),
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
    let member = scene.as_ref().and_then(|scene| own_member(&scene.snapshot));
    let views: Vec<_> = rows
        .iter()
        .map(|row| LinkshellItemView {
            kind: row.kind.label().to_owned(),
            name: row.name.clone(),
            equipped: row.equipped,
            colour: colour_levels(row),
        })
        .collect();
    let members: Vec<_> = member.iter().cloned().collect();
    if let Some(screen) = screen.as_deref_mut() {
        if screen.items != views {
            screen.items = views;
        }
        if screen.members != members {
            screen.members = members;
        }
    }
    let pages = pages(&rows, member.as_ref());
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
    mut mode: Option<ResMut<InputMode>>,
) {
    for action in actions.read() {
        if action.selection.projection.route != MenuRoute::Linkshell
            || providers.resolve(action.selection).is_err()
        {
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
        // Left from the buttons is not observed. It reverses the observed Right moves.
        (NamingField::Ok, _, FormKey::Left) => *focus = NamingField::Red,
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
            [
                list,
                pair(
                    "Unequip",
                    "Deactivate Linkshell item and quit its chat channel."
                ),
            ]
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
            pages(&rows, None)[0]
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
        let labels: Vec<_> = pages(&mixed(None, None), None)[0]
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
            pages(rows, None).iter().any(|(id, _)| *id == page.id())
        };
        let rows = mixed(Some(13), None);
        assert!(has(&rows, LinkshellPage::SwitchConfirm(12, false)));
        assert!(!has(&rows, LinkshellPage::SwitchConfirm(12, true)));
        assert!(!has(&rows, LinkshellPage::SwitchConfirm(13, false)));
        assert!(!has(
            &mixed(None, None),
            LinkshellPage::SwitchConfirm(12, false)
        ));
        let question = pages(&rows, None)
            .into_iter()
            .find(|(id, _)| *id == LinkshellPage::SwitchConfirm(12, false).id())
            .unwrap()
            .1;
        assert_eq!(question.title, "Switch to this linkshell group?");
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
        press(&mut form, &mut focus, Right);
        assert_eq!(focus, NamingField::Cancel);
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
