//! `<stpt>` and `<stal>` from a typed line and from a macro line.

use bevy::input::keyboard::KeyboardInput;
use bevy::input::ButtonState;
use bevy::state::app::StatesPlugin;
use kuluu_render::input_mode::{PartyRowSpot, SubTargetState};
use kuluu_snapshot::{EntityKind, PartyMember};
use tokio::sync::mpsc::Receiver;

use super::sub_target_pick_tests::ent;
use super::*;
use crate::test_support::SELF_ID;
use crate::view_native::target_selection::party_cursor::party_cursor_rows_system;
use crate::view_native::AppPhase;

const NEAR: u32 = 0x0100_0002;
const AWAY: u32 = 0x0100_0003;
const ALLY: u32 = 0x0100_0004;
const PET: u32 = 0x0300_0001;
/// The away member's index in its own zone, which is the player's index in this one.
const AWAY_INDEX: u16 = 1;
const PET_INDEX: u16 = 5;
const MAGIC_COMMAND_ID: u16 = 0x25;

fn member(id: u32, act_index: u16, zone_no: u16, party_no: u8) -> PartyMember {
    PartyMember {
        id,
        act_index,
        name: Some(format!("p{id}")),
        hp: 100,
        mp: 100,
        tp: 0,
        hp_pct: 100,
        mp_pct: 100,
        zone_no,
        main_job: 1,
        main_job_lv: 1,
        sub_job: 0,
        sub_job_lv: 0,
        is_party_leader: false,
        is_alliance_leader: false,
        party_no,
        is_level_sync: false,
        in_mog_house: false,
    }
}

/// `/ma` is an alias of the install's command table.
fn spell_command_surface() -> crate::view_native::command_surface::CommandSurface {
    let entries = ["magic", "ma"]
        .into_iter()
        .map(|name| ffxi_dat::main_dll::ClientCommand {
            name: name.into(),
            id: MAGIC_COMMAND_ID,
            flags: 0,
        })
        .collect();
    crate::view_native::command_surface::CommandSurface::new(
        ffxi_dat::main_dll::CommandTable::from_entries(entries),
    )
}

/// Self, a member in view, a member in another zone, one allied member and the
/// own pet, with the member in view targeted.
fn party_app() -> (App, Receiver<AgentCommand>) {
    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::channel(16);
    let mut app = super::cs_input_lock_tests::gate_app(cmd_tx);
    app.insert_resource(InputMode::World)
        .insert_resource(spell_command_surface())
        .add_plugins(StatesPlugin)
        .init_state::<AppPhase>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_plugins((ChatInputPlugin, MacroPlugins))
        .add_systems(Update, party_cursor_rows_system.before(text_input_system));
    app.world_mut()
        .resource_mut::<NextState<AppPhase>>()
        .set(AppPhase::InGame);
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_char_id = Some(SELF_ID);
        scene.snapshot.self_pet_targid = Some(PET_INDEX);
        let mut pet = ent(PET, EntityKind::Pet, 2.0);
        pet.act_index = PET_INDEX;
        scene.snapshot.entities = vec![
            ent(SELF_ID, EntityKind::Pc, 0.0),
            ent(NEAR, EntityKind::Pc, 3.0),
            pet,
        ];
        scene.snapshot.party = vec![
            member(SELF_ID, 1, 0, 0),
            member(NEAR, 2, 0, 0),
            member(AWAY, AWAY_INDEX, 230, 0),
            member(ALLY, 4, 0, 1),
        ];
    }
    app.world_mut().resource_mut::<Target>().id = Some(NEAR);
    app.update();
    (app, cmd_rx)
}

fn press(app: &mut App, key_code: KeyCode, logical_key: Key) {
    app.world_mut()
        .resource_mut::<Messages<KeyboardInput>>()
        .write(KeyboardInput {
            key_code,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    app.update();
}

fn down(app: &mut App) {
    press(app, KeyCode::ArrowDown, Key::ArrowDown);
}

fn up(app: &mut App) {
    press(app, KeyCode::ArrowUp, Key::ArrowUp);
}

fn enter(app: &mut App) {
    press(app, KeyCode::Enter, Key::Enter);
}

fn type_line(app: &mut App, line: &str) {
    app.insert_resource(InputMode::Chat(
        kuluu_render::input_mode::ChatBuffer::with_prefix(line),
    ));
    enter(app);
    app.update();
}

fn cursor(app: &App) -> &SubTargetState {
    let InputMode::SubTarget(state) = app.world().resource::<InputMode>() else {
        panic!("the party-row cursor is open");
    };
    state
}

fn under_cursor(app: &App) -> (Option<PartyRowSpot>, Option<u32>) {
    let state = cursor(app);
    assert_eq!(state.candidate, None, "nothing in the world is marked");
    let party = state.party.as_ref().expect("a party-row cursor");
    (party.spot(), party.member())
}

fn cast_target(commands: &mut Receiver<AgentCommand>) -> Option<(u32, u16)> {
    std::iter::from_fn(|| commands.try_recv().ok()).find_map(|command| match command {
        AgentCommand::Action {
            target_id,
            target_index,
            kind: ActionKind::CastMagic { .. },
        } => Some((target_id, target_index)),
        _ => None,
    })
}

#[test]
fn a_typed_stpt_walks_the_rows_and_names_no_index_for_a_member_in_another_zone() {
    use PartyRowSpot::{Pet, Row};
    let (mut app, mut commands) = party_app();
    type_line(&mut app, "/ma Cure <stpt>");
    assert_eq!(under_cursor(&app), (Some(Row(1)), Some(NEAR)));
    down(&mut app);
    assert_eq!(under_cursor(&app), (Some(Row(2)), Some(AWAY)));
    down(&mut app);
    assert_eq!(under_cursor(&app), (Some(Pet), Some(PET)));
    down(&mut app);
    assert_eq!(under_cursor(&app), (Some(Row(0)), Some(SELF_ID)));
    up(&mut app);
    assert_eq!(under_cursor(&app), (Some(Pet), Some(PET)));
    up(&mut app);
    assert_eq!(under_cursor(&app), (Some(Row(2)), Some(AWAY)));
    enter(&mut app);
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    assert_eq!(cast_target(&mut commands), Some((AWAY, 0)));
}

#[test]
fn a_typed_stal_goes_on_to_the_allied_party_rows() {
    let (mut app, _commands) = party_app();
    type_line(&mut app, "/ma Cure <stal>");
    down(&mut app);
    down(&mut app);
    assert_eq!(under_cursor(&app).1, Some(ALLY));
    down(&mut app);
    assert_eq!(under_cursor(&app).1, Some(PET));
}

#[test]
fn the_cursor_keeps_its_row_when_a_member_leaves() {
    use PartyRowSpot::Row;
    let (mut app, _commands) = party_app();
    let leave = |app: &mut App, id: u32| {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .party
            .retain(|m| m.id != id);
        app.update();
    };
    type_line(&mut app, "/ma Cure <stpt>");
    leave(&mut app, NEAR);
    assert_eq!(under_cursor(&app), (Some(Row(1)), Some(AWAY)));
    leave(&mut app, AWAY);
    assert_eq!(under_cursor(&app), (Some(Row(0)), Some(SELF_ID)));
}

fn run_macro(app: &mut App) {
    app.world_mut()
        .resource_mut::<macros::MacroRun>()
        .start(&["/ma Cure <stpt>", "/echo after"].map(str::to_string));
    app.update();
    app.update();
}

fn echoed_after(app: &App) -> bool {
    app.world()
        .resource::<SceneState>()
        .local_toasts
        .iter()
        .any(|line| line.text == "after")
}

#[test]
fn a_macro_waits_for_the_party_row_cursor_and_goes_on_after_confirm() {
    let (mut app, mut commands) = party_app();
    run_macro(&mut app);
    assert_eq!(under_cursor(&app).1, Some(NEAR));
    assert!(!echoed_after(&app));
    enter(&mut app);
    app.update();
    assert_eq!(cast_target(&mut commands).map(|(id, _)| id), Some(NEAR));
    assert!(echoed_after(&app));
}

#[test]
fn cancel_stops_a_macro_held_by_the_party_row_cursor() {
    let (mut app, mut commands) = party_app();
    run_macro(&mut app);
    press(&mut app, KeyCode::Escape, Key::Escape);
    app.update();
    assert!(matches!(
        app.world().resource::<InputMode>(),
        InputMode::World
    ));
    assert!(!echoed_after(&app));
    assert_eq!(cast_target(&mut commands), None);
}
