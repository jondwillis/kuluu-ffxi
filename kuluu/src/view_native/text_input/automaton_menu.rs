use super::*;

use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{error_message, CommandFeedback, MessageResource};
use bevy::picking::events::PointerPress;
use bevy::picking::pointer::PointerButton;
use kuluu_render::hud::automaton_equipment::{
    confirm_item, is_puppetmaster, list_rows, remove_all, AutomatonCatalog, AutomatonCell,
    AutomatonListRow, AutomatonPickerRow, AutomatonScreen, Cursor, Focus, ListRow, PuppetCatalog,
    SetEdit, CHOICE_ROWS,
};
use kuluu_render::hud::menu::MenuRowActivated;

/// Owns the Puppetmaster's Equipment route: the Master / Automaton choice, the keys of the
/// automaton screen and the set requests. A main-job PUP Equipment opens the choice; every
/// other job keeps the direct Equipment screen. `AutomatonEquipmentUiPlugin` draws the
/// screen and the session decodes the set. Without this plugin Equipment opens the master
/// screen for every job.
pub struct AutomatonEquipmentMenuPlugin;

impl Plugin for AutomatonEquipmentMenuPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::{input::handle_input_system, AppPhase};
        app.init_resource::<MenuConfirmOwners>()
            .init_resource::<AutomatonScreen>()
            .init_resource::<AutomatonCatalog>()
            .add_message::<MenuRowActivated>()
            .add_message::<PointerPress>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(
                Update,
                (
                    automaton_pointer_system
                        .after(handle_input_system)
                        .before(super::text_input_system)
                        .before(super::mouse_nav_dispatch_system),
                    automaton_menu_input_system
                        .after(handle_input_system)
                        .before(super::text_input_system)
                        .before(super::mouse_nav_dispatch_system),
                    route_equipment_choice.after(super::text_input_system),
                )
                    .run_if(in_state(AppPhase::InGame)),
            );
        app.world_mut()
            .resource_mut::<MenuConfirmOwners>()
            .register(owns_automaton_menu);
    }
}

fn owns_automaton_menu(kind: MenuKind) -> bool {
    matches!(kind, MenuKind::EquipmentChoice | MenuKind::Automaton)
}

/// Puts the choice in place of an Equipment level opened for a Puppetmaster. Master pushes
/// Equipment above the choice, which this leaves alone.
fn route_equipment_choice(state: Res<SceneState>, mut mode: ResMut<InputMode>) {
    if !is_puppetmaster(&state.snapshot) {
        return;
    }
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    let below_is_choice = stack
        .levels
        .len()
        .checked_sub(2)
        .and_then(|i| stack.levels.get(i))
        .is_some_and(|l| l.kind == MenuKind::EquipmentChoice);
    if stack
        .current()
        .is_none_or(|l| l.kind != MenuKind::Equipment)
        || below_is_choice
    {
        return;
    }
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    if let Some(level) = stack.current_mut() {
        level.kind = MenuKind::EquipmentChoice;
        level.cursor = 0;
    }
}

fn automaton_out_line() -> CommandFeedbackEmitted {
    CommandFeedbackEmitted(CommandFeedback::game_message(
        MessageResource::Errors,
        error_message::AUTOMATON_IS_OUT,
    ))
}

/// What the automaton screen reads and writes besides the keys.
#[derive(bevy::ecs::system::SystemParam)]
struct ScreenData<'w> {
    state: Res<'w, SceneState>,
    catalog: Res<'w, AutomatonCatalog>,
    screen: ResMut<'w, AutomatonScreen>,
    cmd_tx: Res<'w, CommandTx>,
}

fn automaton_menu_input_system(
    mut events: KeyEventStreams,
    mut clicks: MessageReader<MenuRowActivated>,
    bindings: Res<Bindings>,
    mut data: ScreenData,
    mut mode: ResMut<InputMode>,
    mut claims: ResMut<WorldKeyClaims>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    let mut refused = false;
    let ScreenData {
        state,
        catalog,
        screen,
        cmd_tx,
    } = &mut data;
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    let clicked: Vec<usize> = clicks.read().map(|ev| ev.slot).collect();
    let InputMode::Menu(stack) = &mut *mode else {
        return;
    };
    let catalog = catalog.0.clone().unwrap_or_default();
    let screen = &mut **screen;
    for key in keys {
        let used = match stack.current().map(|l| l.kind) {
            Some(MenuKind::EquipmentChoice) => {
                bindings.matches_logical(Action::NavConfirm, &key) && choose(stack)
            }
            Some(MenuKind::Automaton) => automaton_key(
                &key,
                &bindings,
                &state.snapshot,
                &catalog,
                &mut screen.0,
                &cmd_tx.0,
                &mut refused,
            ),
            _ => false,
        };
        if used {
            claims.claim(&key);
        }
    }
    for slot in clicked {
        if stack
            .current()
            .is_some_and(|l| l.kind == MenuKind::EquipmentChoice)
        {
            if let Some(level) = stack.current_mut() {
                level.cursor = slot.min(CHOICE_ROWS.len() - 1);
            }
            choose(stack);
        }
    }
    if refused {
        feedback.write(automaton_out_line());
    }
}

/// Confirm on the choice: Master opens the master screen, Automaton the automaton screen.
fn choose(stack: &mut MenuStack) -> bool {
    let Some(cursor) = stack.current().map(|l| l.cursor) else {
        return false;
    };
    stack.push(if cursor == 0 {
        MenuKind::Equipment
    } else {
        MenuKind::Automaton
    });
    true
}

fn send_edit(
    cmd_tx: &Sender<AgentCommand>,
    automaton: &kuluu_snapshot::SelfAutomaton,
    edit: SetEdit,
) {
    let _ = cmd_tx.try_send(AgentCommand::EditAutomatonSet {
        slot: edit.slot,
        value: edit.value,
        previous: edit.previous,
        sub: automaton.sub,
        opaque_prefix: automaton.opaque_prefix,
    });
}

fn send_remove_all(cmd_tx: &Sender<AgentCommand>, automaton: &kuluu_snapshot::SelfAutomaton) {
    if let Some(attachments) = remove_all(automaton) {
        let _ = cmd_tx.try_send(AgentCommand::RemoveAllAutomatonAttachments {
            attachments,
            sub: automaton.sub,
            opaque_prefix: automaton.opaque_prefix,
        });
    }
}

/// Opens the list for a slot, starting on the equipped part or the Element filter.
fn open_slot_list(
    catalog: &PuppetCatalog,
    automaton: &kuluu_snapshot::SelfAutomaton,
    screen: &mut Cursor,
    slot: usize,
) {
    if slot >= kuluu_render::hud::automaton_equipment::SLOT_COUNT {
        return;
    }
    screen.prompt = None;
    screen.picker = None;
    screen.slot = slot;
    let rows = list_rows(catalog, automaton, slot, true, screen.filter);
    let equipped = automaton.item_in_slot(slot);
    screen.open_list(&rows, equipped);
}

/// Whether the own pet out now is the automaton of this set, by name. The set
/// cannot change then.
fn automaton_out(
    snapshot: &kuluu_snapshot::SceneSnapshot,
    automaton: &kuluu_snapshot::SelfAutomaton,
) -> bool {
    snapshot.self_pet_targid.is_some_and(|targid| {
        snapshot.entities.iter().any(|entity| {
            entity.act_index == targid && entity.name.as_deref() == Some(automaton.name.as_str())
        })
    })
}

/// Confirms the list row under the cursor: Filter opens the picker, Remove All asks,
/// and an item sends its set request and returns to the slots. Returns whether a
/// change was refused because the automaton is out.
fn activate_list_row(
    catalog: &PuppetCatalog,
    automaton: &kuluu_snapshot::SelfAutomaton,
    screen: &mut Cursor,
    row: ListRow,
    out: bool,
    cmd_tx: &Sender<AgentCommand>,
) -> bool {
    match row {
        ListRow::Filter => screen.open_picker(),
        ListRow::RemoveAll => screen.prompt = Some(false),
        ListRow::Item(id) => {
            if let Some(edit) = confirm_item(catalog, automaton, screen.slot, id) {
                if out {
                    return true;
                }
                send_edit(cmd_tx, automaton, edit);
                screen.close_list();
            }
        }
    }
    false
}

/// Confirms Yes on the Remove All prompt: one request clears every attachment, and the
/// list stays open with Remove All at the top.
fn confirm_remove_all(
    catalog: &PuppetCatalog,
    automaton: &kuluu_snapshot::SelfAutomaton,
    screen: &mut Cursor,
    out: bool,
    cmd_tx: &Sender<AgentCommand>,
) -> bool {
    screen.prompt = None;
    if out {
        return true;
    }
    send_remove_all(cmd_tx, automaton);
    let rows = list_rows(catalog, automaton, screen.slot, true, screen.filter);
    if let Some(index) = rows.iter().position(|row| *row == ListRow::RemoveAll) {
        screen.scroll_row_to_top(index, rows.len());
    }
    false
}

/// One key on the automaton screen. Returns whether the screen used it; an unused cancel
/// leaves the screen to the shared menu.
fn automaton_key(
    key: &Key,
    bindings: &Bindings,
    snapshot: &kuluu_snapshot::SceneSnapshot,
    catalog: &PuppetCatalog,
    screen: &mut Cursor,
    cmd_tx: &Sender<AgentCommand>,
    refused: &mut bool,
) -> bool {
    let Some(automaton) = snapshot.self_automaton.as_ref() else {
        return false;
    };
    let rows = list_rows(
        catalog,
        automaton,
        screen.slot,
        screen.focus == Focus::List,
        screen.filter,
    );
    let pressed = |action| bindings.matches_logical(action, key);
    if pressed(Action::NavCancel) {
        if screen.picker.is_some() {
            screen.cancel_picker();
            return true;
        }
        if screen.prompt.is_some() {
            screen.prompt = None;
            return true;
        }
        if screen.focus == Focus::List {
            screen.close_list();
            return true;
        }
        return false;
    }
    let (dx, dy) = if pressed(Action::NavUp) {
        (0, -1)
    } else if pressed(Action::NavDown) {
        (0, 1)
    } else if pressed(Action::NavLeft) {
        (-1, 0)
    } else if pressed(Action::NavRight) {
        (1, 0)
    } else {
        (0, 0)
    };
    if dx != 0 || dy != 0 {
        if screen.picker.is_some() {
            if dy != 0 {
                screen.move_picker(dy);
            }
            return true;
        }
        match (screen.focus, screen.prompt) {
            (Focus::Slots, _) => screen.move_slot(dx, dy),
            // The side-by-side `comyn` box.
            (Focus::List, Some(yes)) => {
                screen.prompt = Some(ConfirmShape::SideBySide.yes_after_key(yes, bindings, key));
            }
            (Focus::List, None) if dy != 0 => screen.move_row(dy, rows.len()),
            (Focus::List, None) => screen.page(dx > 0, rows.len()),
        }
        return true;
    }
    if !pressed(Action::NavConfirm) {
        return false;
    }
    if screen.picker.is_some() {
        screen.apply_picker();
        return true;
    }
    match screen.focus {
        Focus::Slots => open_slot_list(catalog, automaton, screen, screen.slot),
        Focus::List => match (screen.prompt, rows.get(screen.row).copied()) {
            // Yes removes every attachment; No keeps the list open.
            (Some(yes), _) => {
                if yes {
                    let out = automaton_out(snapshot, automaton);
                    *refused |= confirm_remove_all(catalog, automaton, screen, out, cmd_tx);
                } else {
                    screen.prompt = None;
                }
            }
            (None, Some(row)) => {
                let out = automaton_out(snapshot, automaton);
                *refused |= activate_list_row(catalog, automaton, screen, row, out, cmd_tx);
            }
            (None, None) => {}
        },
    }
    true
}

/// What a pointer press landed on.
enum AutomatonHit {
    Cell(usize),
    ListRow(usize),
    PickerRow(usize),
}

fn resolve_automaton_hit(
    entity: Entity,
    parents: &Query<&ChildOf>,
    cells: &Query<&AutomatonCell>,
    rows: &Query<&AutomatonListRow>,
    pickers: &Query<&AutomatonPickerRow>,
) -> Option<AutomatonHit> {
    std::iter::once(entity)
        .chain(parents.iter_ancestors(entity))
        .find_map(|entity| {
            if let Ok(cell) = cells.get(entity) {
                Some(AutomatonHit::Cell(cell.0))
            } else if let Ok(row) = rows.get(entity) {
                Some(AutomatonHit::ListRow(row.0))
            } else {
                pickers
                    .get(entity)
                    .ok()
                    .map(|row| AutomatonHit::PickerRow(row.0))
            }
        })
}

/// Primary presses on the screen: a grid cell chooses its slot and opens its list, a list
/// row activates like Enter, and a picker row applies its element.
fn automaton_pointer_system(
    mut presses: MessageReader<PointerPress>,
    parents: Query<&ChildOf>,
    cells: Query<&AutomatonCell>,
    rows_q: Query<&AutomatonListRow>,
    pickers: Query<&AutomatonPickerRow>,
    data: ScreenData,
    mode: Res<InputMode>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    let InputMode::Menu(stack) = &*mode else {
        return;
    };
    if stack
        .current()
        .is_none_or(|l| l.kind != MenuKind::Automaton)
    {
        return;
    }
    let ScreenData {
        state,
        catalog,
        mut screen,
        cmd_tx,
    } = data;
    let catalog = catalog.0.clone().unwrap_or_default();
    let Some(automaton) = state.snapshot.self_automaton.as_ref() else {
        return;
    };
    for press in presses.read() {
        if press.button != PointerButton::Primary {
            continue;
        }
        let Some(hit) = resolve_automaton_hit(press.entity, &parents, &cells, &rows_q, &pickers)
        else {
            continue;
        };
        match hit {
            AutomatonHit::PickerRow(element) => {
                if screen.0.picker.is_some()
                    && element < kuluu_render::hud::automaton_equipment::ELEMENTS.len()
                {
                    screen.0.picker = Some(element);
                    screen.0.apply_picker();
                }
            }
            AutomatonHit::Cell(slot) => {
                if screen.0.picker.is_some() || screen.0.prompt.is_some() {
                    continue;
                }
                open_slot_list(&catalog, automaton, &mut screen.0, slot);
            }
            AutomatonHit::ListRow(index) => {
                if screen.0.picker.is_some() || screen.0.prompt.is_some() {
                    continue;
                }
                if screen.0.focus != Focus::List {
                    continue;
                }
                let rows = list_rows(&catalog, automaton, screen.0.slot, true, screen.0.filter);
                let Some(row) = rows.get(index).copied() else {
                    continue;
                };
                screen.0.select_row(index, rows.len());
                let out = automaton_out(&state.snapshot, automaton);
                if activate_list_row(&catalog, automaton, &mut screen.0, row, out, &cmd_tx.0) {
                    feedback.write(automaton_out_line());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::automaton_equipment::{PuppetCatalog, PuppetEntry};
    use tokio::sync::mpsc;

    fn app(job: u8) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SceneState>()
            .init_resource::<InputMode>()
            .add_plugins(AutomatonEquipmentMenuPlugin);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .main_job = job;
        app
    }

    fn open(app: &mut App, kind: MenuKind) {
        let mut stack = MenuStack::root();
        stack.push(kind);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
    }

    fn kinds(app: &App) -> Vec<MenuKind> {
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("menu closed");
        };
        stack.levels.iter().map(|l| l.kind).collect()
    }

    /// The routing system alone, so the check needs no input plumbing.
    fn route(app: &mut App) {
        app.world_mut()
            .run_system_once(route_equipment_choice)
            .unwrap();
    }

    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn puppetmaster_equipment_opens_the_choice_and_master_keeps_the_screen() {
        let mut app = app(18);
        open(&mut app, MenuKind::Equipment);
        route(&mut app);
        assert_eq!(kinds(&app), [MenuKind::Root, MenuKind::EquipmentChoice]);
        // Master puts the master screen above the choice, which then stays.
        let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() else {
            panic!();
        };
        assert!(choose(stack));
        route(&mut app);
        assert_eq!(
            kinds(&app),
            [
                MenuKind::Root,
                MenuKind::EquipmentChoice,
                MenuKind::Equipment
            ]
        );
    }

    #[test]
    fn other_jobs_and_unknown_jobs_open_the_master_screen_directly() {
        for job in [0u8, 3, 17, 19] {
            let mut app = app(job);
            open(&mut app, MenuKind::Equipment);
            route(&mut app);
            assert_eq!(
                kinds(&app),
                [MenuKind::Root, MenuKind::Equipment],
                "job {job}"
            );
        }
    }

    #[test]
    fn omitting_the_plugin_leaves_puppetmaster_equipment_on_the_master_screen() {
        use super::super::provider_menu::NativeCommandMenuPlugins;
        use crate::view_native::AppPhase;
        use bevy::app::PluginGroup;
        use bevy::state::app::StatesPlugin;
        use kuluu_render::hud::menu::renders_bespoke_screen;

        for with_plugin in [false, true] {
            let (tx, _rx) = mpsc::channel(4);
            let mut app = App::new();
            app.add_plugins((StatesPlugin, bevy::time::TimePlugin))
                .init_state::<AppPhase>()
                .init_resource::<SceneState>()
                .init_resource::<InputMode>()
                .init_resource::<Assets<Image>>()
                .init_resource::<Bindings>()
                .init_resource::<WorldKeyClaims>()
                .add_message::<KeyboardInput>()
                .add_message::<crate::view_native::gamepad_input::PadKeyEvent>()
                .insert_resource(CommandTx(tx));
            let mut group = NativeCommandMenuPlugins.build();
            if !with_plugin {
                group = group.disable::<AutomatonEquipmentMenuPlugin>();
            }
            app.add_plugins(group);
            assert_eq!(
                app.is_plugin_added::<AutomatonEquipmentMenuPlugin>(),
                with_plugin
            );
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .main_job = 18;
            open(&mut app, MenuKind::Equipment);
            if with_plugin {
                route(&mut app);
                assert_eq!(kinds(&app), [MenuKind::Root, MenuKind::EquipmentChoice]);
            } else {
                assert_eq!(
                    kinds(&app),
                    [MenuKind::Root, MenuKind::Equipment],
                    "without the plugin PUP keeps the master Equipment screen"
                );
                assert!(renders_bespoke_screen(MenuKind::Equipment));
            }
        }
    }

    #[test]
    fn automaton_choice_pushes_the_automaton_screen() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::EquipmentChoice);
        stack.current_mut().unwrap().cursor = 1;
        assert!(choose(&mut stack));
        assert_eq!(stack.current().unwrap().kind, MenuKind::Automaton);
    }

    fn fixture() -> (kuluu_snapshot::SceneSnapshot, PuppetCatalog) {
        let entry = |id, family, elements| PuppetEntry {
            id,
            name: format!("item{id:x}"),
            log_name: String::new(),
            description: String::new(),
            family,
            elements,
        };
        let catalog = PuppetCatalog::from_entries(vec![
            entry(0x2001, 0, [2; 8]),
            entry(0x2002, 0, [3, 0, 2, 3, 2, 0, 2, 0]),
            entry(0x2020, 1, [3; 8]),
            entry(0x2101, 2, [1, 0, 0, 0, 0, 0, 0, 0]),
            entry(0x2102, 2, [0, 1, 0, 0, 0, 0, 0, 0]),
        ]);
        let mut set = [0u8; 14];
        set[0] = 1;
        set[1] = 0x20;
        let snapshot = kuluu_snapshot::SceneSnapshot {
            self_automaton: Some(kuluu_snapshot::SelfAutomaton {
                sub: false,
                opaque_prefix: [0; 2],
                set,
                unlocked_heads: 0b110,
                unlocked_frames: 1,
                unlocked_attachments: [0b110, 0, 0, 0, 0, 0, 0, 0],
                name: "Mk.IV".into(),
                hp: [1; 2],
                mp: [1; 2],
                skills: [[0; 2]; 3],
                attributes: [0; 7],
            }),
            ..kuluu_snapshot::SceneSnapshot::default()
        };
        (snapshot, catalog)
    }

    #[test]
    fn a_change_is_refused_while_the_automaton_of_the_set_is_out() {
        let (mut snapshot, catalog) = fixture();
        let targid = 0x700;
        let mut pet = crate::view_native::text_input::text_tokens::tests::named_entity(9, "Mk.IV");
        pet.act_index = targid;
        snapshot.entities = vec![pet];
        snapshot.self_pet_targid = Some(targid);
        let (tx, mut rx) = mpsc::channel(4);
        let bindings = Bindings::default();
        let mut screen = Cursor::default();
        let mut refused = false;
        for key in [Key::Enter, Key::ArrowDown, Key::Enter] {
            automaton_key(
                &key,
                &bindings,
                &snapshot,
                &catalog,
                &mut screen,
                &tx,
                &mut refused,
            );
        }
        assert!(refused);
        assert!(rx.try_recv().is_err());
        assert_eq!(screen.focus, Focus::List);
    }

    #[test]
    fn choosing_a_head_sends_one_set_request_and_returns_to_the_slots() {
        let (snapshot, catalog) = fixture();
        let (tx, mut rx) = mpsc::channel(4);
        let bindings = Bindings::default();
        let mut screen = kuluu_render::hud::automaton_equipment::Cursor::default();
        let press = |key: Key, screen: &mut kuluu_render::hud::automaton_equipment::Cursor| {
            automaton_key(
                &key, &bindings, &snapshot, &catalog, screen, &tx, &mut false,
            )
        };
        assert!(press(Key::Enter, &mut screen));
        assert_eq!(screen.focus, Focus::List);
        assert!(press(Key::ArrowDown, &mut screen));
        assert!(rx.try_recv().is_err());
        assert!(press(Key::Enter, &mut screen));
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::EditAutomatonSet {
                slot: 0,
                value: 2,
                previous: 1,
                sub: false,
                opaque_prefix: [0, 0]
            }
        );
        assert!(rx.try_recv().is_err());
        assert_eq!(screen.focus, Focus::Slots);
        // An unused cancel at the slots leaves the screen to the shared menu.
        assert!(!press(Key::Escape, &mut screen));
    }

    #[test]
    fn element_filter_picker_and_remove_all_follow_the_reference() {
        let (snapshot, catalog) = fixture();
        let (tx, mut rx) = mpsc::channel(4);
        let bindings = Bindings::default();
        let mut screen = Cursor::default();
        let press = |key: Key, screen: &mut Cursor| {
            automaton_key(
                &key, &bindings, &snapshot, &catalog, screen, &tx, &mut false,
            )
        };
        let mut occupied = snapshot.clone();
        let automaton = occupied.self_automaton.as_mut().unwrap();
        automaton.set[2] = 1;
        automaton.set[3] = 2;
        screen.slot = 4;
        let press_occupied = |key: Key, screen: &mut Cursor| {
            automaton_key(
                &key, &bindings, &occupied, &catalog, screen, &tx, &mut false,
            )
        };
        assert!(press_occupied(Key::Enter, &mut screen));
        assert_eq!((screen.focus, screen.row), (Focus::List, 0));
        // Enter on Element opens the picker on Fire; Down moves to Ice; Enter filters.
        assert!(press_occupied(Key::Enter, &mut screen));
        assert_eq!(screen.picker, Some(0));
        assert!(press_occupied(Key::ArrowDown, &mut screen));
        assert_eq!(screen.picker, Some(1));
        assert!(press_occupied(Key::Enter, &mut screen));
        assert_eq!((screen.filter, screen.picker), (Some(1), None));
        assert_eq!(
            list_rows(
                &catalog,
                occupied.self_automaton.as_ref().unwrap(),
                4,
                true,
                screen.filter
            ),
            vec![ListRow::Filter, ListRow::RemoveAll, ListRow::Item(0x2102)]
        );
        // Reopening the picker starts on the active filter; Escape keeps it.
        assert!(press_occupied(Key::Enter, &mut screen));
        assert_eq!(screen.picker, Some(1));
        assert!(press_occupied(Key::Escape, &mut screen));
        assert_eq!((screen.filter, screen.picker), (Some(1), None));
        // Remove All asks with No highlighted; Left highlights Yes; Yes sends one request.
        assert!(press_occupied(Key::ArrowDown, &mut screen));
        assert_eq!(screen.row, 1);
        assert!(press_occupied(Key::Enter, &mut screen));
        assert_eq!(screen.prompt, Some(false));
        assert!(press_occupied(Key::ArrowLeft, &mut screen));
        assert_eq!(screen.prompt, Some(true));
        assert!(press_occupied(Key::ArrowUp, &mut screen));
        assert!(press_occupied(Key::ArrowDown, &mut screen));
        assert_eq!(screen.prompt, Some(true), "Up and Down do nothing");
        assert!(press_occupied(Key::ArrowLeft, &mut screen));
        assert_eq!(screen.prompt, Some(false), "wraps");
        assert!(press_occupied(Key::ArrowRight, &mut screen));
        assert!(press_occupied(Key::Enter, &mut screen));
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::RemoveAllAutomatonAttachments {
                attachments: [1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
                sub: false,
                opaque_prefix: [0, 0],
            }
        );
        assert!(rx.try_recv().is_err());
        assert_eq!(
            (screen.focus, screen.prompt, screen.row),
            (Focus::List, None, 1)
        );
        // A key path with no attachments still leaves the screen usable.
        assert!(press(Key::Escape, &mut screen));
    }
}
