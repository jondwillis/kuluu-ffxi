//! Owns the Bazaar route of the Commands menu: the side menu, Set Prices with
//! its price control and Sell/Cancel answers, Edit Comment, and the session
//! requests that price items and store the comment.
//!
//! The packet order follows the server contract
//! (vendor/server/src/map/packets/c2s/0x10b_bazaar_close.h, 0x10a_bazaar_itemset.h
//! and 0x109_bazaar_open.h): entering Set Prices closes the bazaar to
//! customers, each Sell prices one slot, and leaving with a priced item opens
//! it again. The reference flow is in docs/bazaar-observations.md.

use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use kuluu_render::hud::item_detail::SortOptions;
use kuluu_render::hud::list_view::ListViewport;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::own_bazaar::{
    price_rows, CommentDraft, OwnBazaarPage, OwnBazaarPresentationReady, OwnBazaarScreen,
    PriceAnswer, PriceEntry, PriceRow, PricesViewport, COMMENT_EDIT_HELP, EDIT_COMMENT_HELP,
    MENU_TITLE, PRICES_HELP, SET_PRICES_HELP,
};
use kuluu_render::{Action, Bindings, InputMode, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{SceneSnapshot, Stage};

use super::confirm_box::ConfirmShape;
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::window_cues::{own_price_cue, LevelCues};
use super::{KeyEventStreams, WorldKeyClaims};
use crate::view_native::gamepad_input::PadKeyEvent;
use crate::view_native::input::{handle_input_system, CommandTx, MenuTextFocus};
use crate::view_native::AppPhase;

const OWNER: MenuProviderId = MenuProviderId("native-bazaar");

/// The last own bazaar comment the screen loaded from the snapshot, so a
/// local edit is not overwritten by the same stored value.
#[derive(Resource, Default)]
struct LoadedBazaarMessage(Option<Option<String>>);

pub struct BazaarPlugin;

impl Plugin for BazaarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Bazaar, OWNER)
            .expect("Bazaar requires one route owner");
        app.init_resource::<WorldKeyClaims>()
            .init_resource::<MenuTextFocus>()
            .init_resource::<LoadedBazaarMessage>()
            .add_message::<ProviderMenuAction>()
            .add_message::<KeyboardInput>()
            .add_message::<PadKeyEvent>()
            .add_systems(
                Update,
                (
                    publish.in_set(MenuNavigationSet::Providers),
                    (
                        price_keys,
                        comment_keys,
                        load_stored_comment,
                        hold_comment_focus,
                    )
                        .after(handle_input_system)
                        .before(super::text_input_system),
                    (apply_actions, pricing_requests)
                        .chain()
                        .in_set(NativeProviderMenuSet::Effects),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut focus: ResMut<MenuTextFocus>,
    mut loaded: Option<ResMut<LoadedBazaarMessage>>,
    screen: Option<ResMut<OwnBazaarScreen>>,
) {
    providers.clear_route(MenuRoute::Bazaar);
    focus.0 = false;
    if let Some(loaded) = loaded.as_deref_mut() {
        loaded.0 = None;
    }
    if let Some(mut screen) = screen {
        screen.entry = None;
        screen.rows.clear();
        screen.comment = CommentDraft::default();
    }
}

fn ready(snapshot: &SceneSnapshot) -> bool {
    snapshot.stage == Stage::InZone
        && snapshot.self_char_id.is_some_and(|id| id != 0)
        && snapshot.inventory_initial_load_complete
}

fn row(id: u64, label: &str, help: &str, enabled: bool, action: MenuRowAction) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id: MenuRowId(id),
        label: label.into(),
        help: help.into(),
        enabled,
        action,
    }
}

fn page(
    rows: Vec<MenuProviderRow>,
    vertical: MenuVerticalPolicy,
    surface: MenuSurface,
) -> MenuPageContent {
    MenuPageContent {
        title: MENU_TITLE.into(),
        rows,
        vertical,
        presentation: MenuPresentation {
            surface,
            retain_root_backdrop: false,
            counter: None,
            underlined_row: None,
            retain_route_root: false,
            untitled_list: false,
            sideways: None,
        },
    }
}

/// Every page of the route, the side menu first.
fn pages(rows: &[PriceRow]) -> Vec<(MenuPageId, MenuPageContent)> {
    let side = vec![
        row(
            0,
            "Set Prices",
            SET_PRICES_HELP,
            true,
            MenuRowAction::OpenPage(OwnBazaarPage::Prices.id()),
        ),
        row(
            1,
            "Edit Comment",
            EDIT_COMMENT_HELP,
            true,
            MenuRowAction::OpenPage(OwnBazaarPage::Comment.id()),
        ),
    ];
    let prices = rows
        .iter()
        .map(|price_row| {
            let name = ffxi_vocab::item_names::lookup(price_row.item_no)
                .map(str::to_string)
                .unwrap_or_else(|| format!("Item #{}", price_row.item_no));
            row(
                price_row.index.into(),
                &name,
                PRICES_HELP,
                price_row.eligible,
                MenuRowAction::Domain(MenuActionId(price_row.index.into())),
            )
        })
        .collect();
    let comment = vec![row(
        0,
        "Comment",
        COMMENT_EDIT_HELP,
        true,
        MenuRowAction::ReadOnly,
    )];
    vec![
        (
            OwnBazaarPage::Root.id(),
            // Up and Down on this menu are not observed; the other side menus wrap.
            page(side, MenuVerticalPolicy::Wrap, MenuSurface::Generic),
        ),
        (
            OwnBazaarPage::Prices.id(),
            page(prices, MenuVerticalPolicy::Clamp, MenuSurface::FeatureOwned),
        ),
        (
            OwnBazaarPage::Comment.id(),
            page(
                comment,
                MenuVerticalPolicy::Clamp,
                MenuSurface::FeatureOwned,
            ),
        ),
    ]
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    presenter: Option<Res<OwnBazaarPresentationReady>>,
    sort: Option<Res<SortOptions>>,
    mut screen: Option<ResMut<OwnBazaarScreen>>,
    mut providers: ResMut<MenuProviders>,
) {
    let order = sort
        .as_deref()
        .map_or(&[][..], |sort| sort.order.as_slice());
    let rows = scene
        .as_ref()
        .filter(|scene| ready(&scene.snapshot))
        .filter(|_| input.is_some() && presenter.is_some())
        .map(|scene| price_rows(&scene.snapshot, order));
    let (Some(rows), Some(screen)) = (rows, screen.as_deref_mut()) else {
        providers.clear_route(MenuRoute::Bazaar);
        return;
    };
    if screen.rows != rows {
        screen.rows.clone_from(&rows);
    }
    for (page, content) in pages(&rows) {
        providers
            .publish_presented(MenuRoute::Bazaar, OWNER, page, content)
            .expect("Bazaar owns its pages");
    }
}

/// Enter on a bright Set Prices row opens the price control on its price.
fn apply_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    mut screen: Option<ResMut<OwnBazaarScreen>>,
) {
    for action in actions.read() {
        if action.selection.projection.route != MenuRoute::Bazaar
            || action.selection.projection.page != OwnBazaarPage::Prices.id()
            || providers.resolve(action.selection).is_err()
        {
            continue;
        }
        let Some(screen) = screen.as_deref_mut() else {
            continue;
        };
        let opened = screen
            .rows
            .iter()
            .find(|row| u64::from(row.index) == action.action.0 && row.eligible)
            .map(PriceEntry::open);
        if opened.is_some() {
            screen.entry = opened;
        }
    }
}

/// Sends the requests that bracket Set Prices: one when the list opens, and
/// one when it closes with at least one item on sale.
fn pricing_requests(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    command: Option<Res<CommandTx>>,
    mut screen: Option<ResMut<OwnBazaarScreen>>,
    mut was_pricing: Local<bool>,
) {
    let pricing = matches!(
        OwnBazaarPage::current(mode.as_deref()),
        Some((OwnBazaarPage::Prices, _))
    );
    if pricing == *was_pricing {
        return;
    }
    *was_pricing = pricing;
    if !pricing {
        if let Some(screen) = screen.as_deref_mut() {
            screen.entry = None;
        }
    }
    let on_sale = scene.as_ref().is_some_and(|scene| {
        scene
            .snapshot
            .inventory_main()
            .iter()
            .any(|item| item.bazaar_price > 0)
    });
    if let Some(request) = pricing_request(pricing, on_sale) {
        if let Some(command) = command.as_ref() {
            let _ = command.0.try_send(request);
        }
    }
}

/// The request for an entry into (`true`) or an exit from Set Prices.
fn pricing_request(entered: bool, on_sale: bool) -> Option<AgentCommand> {
    if entered {
        Some(AgentCommand::BeginBazaarPricing)
    } else {
        on_sale.then_some(AgentCommand::OpenOwnBazaar)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavKey {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
}

fn nav_key(key: &Key, bindings: Option<&Bindings>) -> Option<NavKey> {
    let bindings = bindings?;
    [
        (Action::NavUp, NavKey::Up),
        (Action::NavDown, NavKey::Down),
        (Action::NavLeft, NavKey::Left),
        (Action::NavRight, NavKey::Right),
        (Action::NavConfirm, NavKey::Confirm),
        (Action::NavCancel, NavKey::Cancel),
    ]
    .into_iter()
    .find(|(action, _)| bindings.matches_logical(*action, key))
    .map(|(_, nav)| nav)
}

/// What one key does to an open price, as the reference does it
/// (docs/bazaar-observations.md "Price control keys"). Up and Down step the
/// digit under the cursor, Left and Right move that cursor, Enter at 0 takes
/// the price off sale at once, and Enter above 0 asks Sell or Cancel. Returns
/// the request that sets the price.
fn press_price(entry: &mut Option<PriceEntry>, key: NavKey) -> Option<AgentCommand> {
    let open = entry.as_mut()?;
    match (open.answer, key) {
        (None, NavKey::Up) => open.price.up(),
        (None, NavKey::Down) => open.price.down(),
        (None, NavKey::Left) => open.price.left(),
        (None, NavKey::Right) => open.price.right(),
        (None, NavKey::Confirm) if open.price.value == 0 => {
            let request = AgentCommand::SetBazaarPrice {
                index: open.index,
                price: 0,
            };
            *entry = None;
            return Some(request);
        }
        // The answers open on Cancel.
        (None, NavKey::Confirm) => open.answer = Some(PriceAnswer::Cancel),
        (None, NavKey::Cancel) => *entry = None,
        (Some(answer), NavKey::Up | NavKey::Down | NavKey::Left | NavKey::Right) => {
            // Sell stands over Cancel, the `shopsell` box.
            let vertical = matches!(key, NavKey::Up | NavKey::Down);
            let forward = matches!(key, NavKey::Down | NavKey::Right);
            let row = usize::from(answer == PriceAnswer::Cancel);
            open.answer = Some(match ConfirmShape::Stacked.step(row, vertical, forward) {
                0 => PriceAnswer::Sell,
                _ => PriceAnswer::Cancel,
            });
        }
        (Some(PriceAnswer::Sell), NavKey::Confirm) => {
            let request = AgentCommand::SetBazaarPrice {
                index: open.index,
                price: open.price.value,
            };
            *entry = None;
            return Some(request);
        }
        (Some(PriceAnswer::Cancel), NavKey::Confirm) => *entry = None,
        (Some(_), NavKey::Cancel) => *entry = None,
    }
    None
}

fn pressed_keys(events: &mut KeyEventStreams) -> Vec<Key> {
    events
        .keyboard
        .read()
        .chain(events.pad.read().map(|event| &event.0))
        .filter(|event| event.state == bevy::input::ButtonState::Pressed)
        .map(|event| event.logical_key.clone())
        .collect()
}

/// Right and Left move the Set Prices list by a page and keep the cursor on
/// its row of the page, as the Items list does.
fn page_prices(
    mode: &mut InputMode,
    viewport: &mut ListViewport,
    total: usize,
    rows: usize,
    forward: bool,
) {
    let InputMode::Menu(stack) = mode else {
        return;
    };
    if let Some(level) = stack.current_mut() {
        level.cursor = viewport.page_rows_keeping_row(level.cursor, total, rows, forward);
    }
}

/// Owns Right and Left on the price list, and every key while a price or its
/// answers are open.
fn price_keys(
    mut events: KeyEventStreams,
    bindings: Option<Res<Bindings>>,
    command: Option<Res<CommandTx>>,
    mut mode: Option<ResMut<InputMode>>,
    mut claims: ResMut<WorldKeyClaims>,
    mut screen: Option<ResMut<OwnBazaarScreen>>,
    mut viewport: Option<ResMut<PricesViewport>>,
    mut cues: LevelCues,
) {
    let keys = pressed_keys(&mut events);
    let Some(screen) = screen.as_deref_mut() else {
        return;
    };
    if !matches!(
        OwnBazaarPage::current(mode.as_deref()),
        Some((OwnBazaarPage::Prices, _))
    ) {
        return;
    }
    for key in keys {
        let nav = nav_key(&key, bindings.as_deref());
        if screen.entry.is_none() {
            let forward = match nav {
                Some(NavKey::Left) => false,
                Some(NavKey::Right) => true,
                _ => continue,
            };
            if let (Some(mode), Some(viewport)) = (mode.as_deref_mut(), viewport.as_deref_mut()) {
                claims.claim(&key);
                let rows = viewport.rows();
                page_prices(mode, &mut viewport.0, screen.rows.len(), rows, forward);
            }
            continue;
        }
        claims.claim(&key);
        let Some(nav) = nav else {
            continue;
        };
        let before = screen.entry;
        let request = press_price(&mut screen.entry, nav);
        if let (Some(before), Some(bindings)) = (before, bindings.as_deref()) {
            cues.report(own_price_cue(&key, bindings, before, screen.entry));
        }
        if let (Some(request), Some(command)) = (request, &command) {
            let _ = command.0.try_send(request);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CommentKey {
    Letter(char),
    Erase,
    NextLine,
    Close,
}

fn comment_key(key: &Key, bindings: Option<&Bindings>) -> Option<CommentKey> {
    match key {
        Key::Character(text) => {
            let mut letters = text.chars();
            match (letters.next(), letters.next()) {
                (Some(letter), None) => Some(CommentKey::Letter(letter)),
                _ => None,
            }
        }
        Key::Space => Some(CommentKey::Letter(' ')),
        Key::Backspace => Some(CommentKey::Erase),
        Key::Enter => Some(CommentKey::NextLine),
        Key::Escape => Some(CommentKey::Close),
        _ => (nav_key(key, bindings) == Some(NavKey::Cancel)).then_some(CommentKey::Close),
    }
}

/// Owns every key while the comment box is open. Escape keeps the text,
/// stores it and returns to the Bazaar side menu.
fn comment_keys(
    mut events: KeyEventStreams,
    bindings: Option<Res<Bindings>>,
    command: Option<Res<CommandTx>>,
    mut mode: Option<ResMut<InputMode>>,
    mut claims: ResMut<WorldKeyClaims>,
    mut screen: Option<ResMut<OwnBazaarScreen>>,
) {
    let keys = pressed_keys(&mut events);
    let Some(screen) = screen.as_deref_mut() else {
        return;
    };
    for key in keys {
        if !matches!(
            OwnBazaarPage::current(mode.as_deref()),
            Some((OwnBazaarPage::Comment, _))
        ) {
            break;
        }
        claims.claim(&key);
        match comment_key(&key, bindings.as_deref()) {
            Some(CommentKey::Letter(letter)) => screen.comment.type_letter(letter),
            Some(CommentKey::Erase) => screen.comment.erase(),
            Some(CommentKey::NextLine) => screen.comment.next_line(),
            Some(CommentKey::Close) => {
                if let Some(command) = command.as_ref() {
                    let _ = command.0.try_send(AgentCommand::SetBazaarMessage {
                        message: screen.comment.message(),
                    });
                }
                if let Some(InputMode::Menu(stack)) = mode.as_deref_mut() {
                    stack.pop();
                }
            }
            None => {}
        }
    }
}

/// Loads the character's stored bazaar comment (the own s2c 0x0CA sent at
/// zone entry) into the comment box. A value already seen is left alone so a
/// local edit stays until the server sends a new one.
fn load_stored_comment(
    scene: Option<Res<SceneState>>,
    mut loaded: ResMut<LoadedBazaarMessage>,
    mut screen: Option<ResMut<OwnBazaarScreen>>,
) {
    let (Some(scene), Some(screen)) = (scene, screen.as_deref_mut()) else {
        return;
    };
    let want = scene.snapshot.own_bazaar_message.clone();
    if loaded.0 == Some(want.clone()) {
        return;
    }
    loaded.0 = Some(want.clone());
    screen.comment = CommentDraft::from_stored(want.as_deref().unwrap_or(""));
}

/// Keeps keyboard movement off while the comment box is open.
/// The box opens with the caret at the end of line 1.
fn hold_comment_focus(
    mode: Option<Res<InputMode>>,
    mut focus: ResMut<MenuTextFocus>,
    mut screen: Option<ResMut<OwnBazaarScreen>>,
) {
    let typing = matches!(
        OwnBazaarPage::current(mode.as_deref()),
        Some((OwnBazaarPage::Comment, _))
    );
    if focus.0 != typing {
        focus.0 = typing;
        if let Some(screen) = screen.as_deref_mut().filter(|_| typing) {
            screen.comment.caret_line = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::menu_navigation::MenuRowSelection;
    use kuluu_render::input_mode::MenuStack;
    use kuluu_snapshot::{ContainerView, InventoryItem};

    fn item(index: u8, item_no: u16, locked: bool, price: u32) -> InventoryItem {
        InventoryItem {
            container: 0,
            index,
            item_no,
            quantity: 1,
            locked,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: price,
        }
    }

    fn scene(items: Vec<InventoryItem>) -> SceneState {
        let mut scene = SceneState::default();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.self_char_id = Some(9);
        scene.snapshot.inventory_initial_load_complete = true;
        scene.snapshot.containers = vec![ContainerView {
            id: 0,
            capacity: 30,
            items,
        }];
        scene
    }

    fn fixture(presenter: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(32);
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.insert_resource(scene(vec![
            item(1, 16608, true, 0),
            item(2, 4413, false, 0),
        ]))
        .insert_resource(ProviderMenuInputAvailable)
        .insert_resource(CommandTx(tx))
        .insert_resource(InputMode::World)
        .init_resource::<OwnBazaarScreen>()
        .add_plugins(BazaarPlugin);
        if presenter {
            app.insert_resource(OwnBazaarPresentationReady);
        }
        (app, rx)
    }

    #[test]
    fn the_stored_bazaar_comment_loads_and_a_local_edit_stays() {
        let (mut app, _) = fixture(true);
        app.update();
        assert_eq!(
            app.world().resource::<OwnBazaarScreen>().comment,
            CommentDraft::default()
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .own_bazaar_message = Some(format!("{:<40}{:<40}{:<40}", "Survey goods", "", ""));
        app.update();
        let screen = app.world().resource::<OwnBazaarScreen>();
        assert_eq!(screen.comment.lines, ["Survey goods", "", ""]);
        assert_eq!(screen.comment.caret_line, 0);

        app.world_mut()
            .resource_mut::<OwnBazaarScreen>()
            .comment
            .type_letter('!');
        app.update();
        assert_eq!(
            app.world().resource::<OwnBazaarScreen>().comment.lines[0],
            "Survey goods!",
            "the same stored value does not overwrite a local edit"
        );
    }

    #[test]
    fn the_side_menu_lists_set_prices_and_edit_comment_with_their_help() {
        let (mut app, _) = fixture(true);
        app.update();
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let root = providers
            .projection(MenuRoute::Bazaar, MenuPageId::ROOT)
            .expect("side menu");
        assert_eq!(root.title, "Bazaar");
        assert_eq!(
            root.rows
                .iter()
                .map(|row| (row.label.as_str(), row.help.as_str()))
                .collect::<Vec<_>>(),
            [
                ("Set Prices", SET_PRICES_HELP),
                ("Edit Comment", EDIT_COMMENT_HELP)
            ]
        );
        let prices = providers
            .projection(MenuRoute::Bazaar, OwnBazaarPage::Prices.id())
            .expect("prices page");
        assert_eq!(prices.presentation.surface, MenuSurface::FeatureOwned);
        assert_eq!(
            prices
                .rows
                .iter()
                .map(|row| row.enabled)
                .collect::<Vec<_>>(),
            [false, true],
            "the equipped sword is dim"
        );
    }

    #[test]
    fn omitting_the_presenter_leaves_the_route_unpublished() {
        let (mut app, _) = fixture(false);
        app.update();
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Bazaar, MenuPageId::ROOT)
            .is_none());
    }

    #[test]
    fn a_second_route_owner_is_rejected() {
        let mut providers = MenuProviders::default();
        providers.register(MenuRoute::Bazaar, OWNER).unwrap();
        assert!(providers
            .register(MenuRoute::Bazaar, MenuProviderId("other-bazaar"))
            .is_err());
    }

    #[test]
    fn entering_and_leaving_set_prices_brackets_the_price_requests() {
        let (mut app, mut rx) = fixture(true);
        app.update();
        app.update();
        let mut stack = MenuStack::default();
        stack.push(OwnBazaarPage::Root.kind());
        stack.push(OwnBazaarPage::Prices.kind());
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        assert_eq!(rx.try_recv().ok(), Some(AgentCommand::BeginBazaarPricing));

        // Enter on the Apple Pie row opens the control on its price.
        let key = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::Bazaar, OwnBazaarPage::Prices.id())
            .unwrap()
            .key;
        app.world_mut().write_message(ProviderMenuAction {
            selection: MenuRowSelection {
                projection: key,
                row: MenuRowId(2),
            },
            action: MenuActionId(2),
        });
        app.update();
        let entry = app.world().resource::<OwnBazaarScreen>().entry;
        assert_eq!(
            entry.map(|entry| (entry.index, entry.price.value)),
            Some((2, 0))
        );

        // Leaving without a priced item sends nothing more.
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        assert!(rx.try_recv().is_err());
        assert!(app.world().resource::<OwnBazaarScreen>().entry.is_none());
        assert_eq!(
            pricing_request(false, true),
            Some(AgentCommand::OpenOwnBazaar)
        );
    }

    #[test]
    fn right_and_left_page_the_price_list_and_keep_the_cursor_row() {
        let mut stack = MenuStack::default();
        stack.push(OwnBazaarPage::Root.kind());
        stack.push(OwnBazaarPage::Prices.kind());
        stack.current_mut().unwrap().cursor = 3;
        let mut mode = InputMode::Menu(stack);
        let mut viewport = ListViewport::default();
        let mut press = |forward| {
            page_prices(&mut mode, &mut viewport, 35, 10, forward);
            let cursor = OwnBazaarPage::current(Some(&mode)).map(|(_, cursor)| cursor);
            (cursor, viewport.start)
        };
        assert_eq!(press(true), (Some(13), 10));
        assert_eq!(press(true), (Some(23), 20));
        assert_eq!(press(false), (Some(13), 10));
        assert_eq!(press(false), (Some(3), 0));
    }

    #[test]
    fn up_three_times_then_sell_prices_the_row_at_three_gil() {
        let row = PriceRow {
            index: 2,
            item_no: 4413,
            quantity: 1,
            price: 0,
            eligible: true,
        };
        let mut entry = Some(PriceEntry::open(&row));
        for _ in 0..3 {
            assert!(press_price(&mut entry, NavKey::Up).is_none());
        }
        assert!(press_price(&mut entry, NavKey::Confirm).is_none());
        assert_eq!(entry.unwrap().answer, Some(PriceAnswer::Cancel));
        // Cancel under the cursor leaves the price unset.
        let mut cancelled = entry;
        assert!(press_price(&mut cancelled, NavKey::Confirm).is_none());
        assert!(cancelled.is_none());
        // Escape from the answers returns to the list and sends nothing.
        let mut back = entry;
        assert!(press_price(&mut back, NavKey::Cancel).is_none());
        assert!(back.is_none());
        press_price(&mut entry, NavKey::Left);
        press_price(&mut entry, NavKey::Right);
        assert_eq!(entry.unwrap().answer, Some(PriceAnswer::Cancel));
        press_price(&mut entry, NavKey::Up);
        assert_eq!(entry.unwrap().answer, Some(PriceAnswer::Sell));
        assert_eq!(
            press_price(&mut entry, NavKey::Confirm),
            Some(AgentCommand::SetBazaarPrice { index: 2, price: 3 })
        );
        assert!(entry.is_none());
    }

    #[test]
    fn the_price_keys_work_on_digits_and_zero_takes_the_price_off_sale() {
        let row = |price| PriceRow {
            index: 9,
            item_no: 4112,
            quantity: 12,
            price,
            eligible: true,
        };
        // Left moves the cursor to the tens digit, so Up adds 10.
        let mut entry = Some(PriceEntry::open(&row(0)));
        press_price(&mut entry, NavKey::Left);
        press_price(&mut entry, NavKey::Up);
        press_price(&mut entry, NavKey::Up);
        assert_eq!(entry.unwrap().price.value, 20);
        press_price(&mut entry, NavKey::Right);
        press_price(&mut entry, NavKey::Down);
        assert_eq!(entry.unwrap().price.value, 19);
        // Escape drops the value and sends nothing.
        assert!(press_price(&mut entry, NavKey::Cancel).is_none());
        assert!(entry.is_none());
        // Enter on a priced row starts at its price; at 0 it removes the price
        // at once, with no Sell and Cancel answers.
        let mut entry = Some(PriceEntry::open(&row(3)));
        assert_eq!(entry.unwrap().price.value, 3);
        press_price(&mut entry, NavKey::Right);
        assert_eq!(entry.unwrap().price.value, 0, "Right on ones returns to 0");
        assert_eq!(
            press_price(&mut entry, NavKey::Confirm),
            Some(AgentCommand::SetBazaarPrice { index: 9, price: 0 })
        );
        assert!(entry.is_none());
    }

    #[test]
    fn escape_stores_the_padded_comment_and_returns_to_the_side_menu() {
        let (mut app, mut rx) = fixture(true);
        let mut stack = MenuStack::default();
        stack.push(OwnBazaarPage::Root.kind());
        stack.push(OwnBazaarPage::Comment.kind());
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
        app.update();
        assert!(
            app.world().resource::<MenuTextFocus>().0,
            "typed letters must not walk the character"
        );
        let press = |app: &mut App, key: Key| {
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::KeyA,
                logical_key: key,
                state: bevy::input::ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            app.update();
        };
        for letter in ["S", "u", "r", "v", "e", "y"] {
            press(&mut app, Key::Character(letter.into()));
        }
        press(&mut app, Key::Space);
        press(&mut app, Key::Character("g".into()));
        press(&mut app, Key::Enter);
        press(&mut app, Key::Character("x".into()));
        let comment = app.world().resource::<OwnBazaarScreen>().comment.clone();
        assert_eq!(comment.lines[0], "Survey g");
        assert_eq!(comment.lines[1], "x");
        press(&mut app, Key::Escape);
        let sent = std::iter::from_fn(|| rx.try_recv().ok())
            .find(|command| matches!(command, AgentCommand::SetBazaarMessage { .. }));
        let Some(AgentCommand::SetBazaarMessage { message }) = sent else {
            panic!("no comment request");
        };
        assert_eq!(message.len(), 120);
        assert!(message.starts_with("Survey g "));
        assert_eq!(&message[40..41], "x");
        let mode = app.world().resource::<InputMode>();
        assert_eq!(
            OwnBazaarPage::current(Some(mode)).map(|(page, _)| page),
            Some(OwnBazaarPage::Root)
        );
        assert_eq!(
            app.world().resource::<OwnBazaarScreen>().comment.lines[0],
            "Survey g",
            "the text is kept"
        );
        app.update();
        assert!(!app.world().resource::<MenuTextFocus>().0);
    }
}
