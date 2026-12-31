//! The text input paths that choose a target, with and without the target owner.

use bevy::state::app::StatesPlugin;
use ffxi_vocab::valid_target::TargetFlags;
use kuluu_render::audio::{SfxEvent, SystemSfxTable};
use kuluu_render::hud::trade::{TradeRequest, TradeState};
use kuluu_render::input_mode::{ItemListOrigin, SubTargetAction, SubTargetState};
use kuluu_snapshot::EntityKind;

use super::*;
use crate::view_native::AppPhase;

const SELF: u32 = 0x0100_0001;
const NPC: u32 = 0x0100_1001;
const MOB: u32 = 0x0100_1002;
/// `/target <name>` finds players only.
const PLAYER: u32 = 0x0100_0002;
const PROVOKE: u16 = 35;

fn app(owned: bool) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
    let (tx, rx) = tokio::sync::mpsc::channel(8);
    let mut app = if owned {
        cs_input_lock_tests::gate_app(tx)
    } else {
        cs_input_lock_tests::gate_app_without_target_owner(tx)
    };
    app.insert_resource(InputMode::World)
        .insert_resource(SystemSfxTable::reference_baseline())
        .add_plugins(StatesPlugin)
        .init_state::<AppPhase>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<TradeState>()
        .init_resource::<trade::PlayerTradeFlow>()
        .add_message::<TradeRequest>()
        .add_plugins((ChatInputPlugin, MacroPlugins, TextTokenPlugin))
        .add_systems(
            Update,
            trade::trade_key_system
                .after(text_input_system)
                .before(kuluu_render::target_request::TargetAssignSet),
        );
    {
        let ent = sub_target_pick_tests::ent;
        let snapshot = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
        snapshot.stage = kuluu_snapshot::Stage::InZone;
        snapshot.self_char_id = Some(SELF);
        snapshot.entities = vec![
            ent(SELF, EntityKind::Pc, 0.0),
            ent(NPC, EntityKind::Npc, 2.0),
            ent(MOB, EntityKind::Mob, 3.0),
            ent(PLAYER, EntityKind::Pc, 4.0),
        ];
    }
    app.world_mut()
        .resource_mut::<NextState<AppPhase>>()
        .set(AppPhase::InGame);
    app.update();
    (app, rx)
}

fn pick(action: SubTargetAction, flags: u16, candidate: u32) -> SubTargetState {
    let mut state = SubTargetState::open(action, flags, InputMode::World);
    state.candidate = Some(candidate);
    state
}

fn enter(app: &mut App, mode: InputMode) {
    press(app, mode, KeyCode::Enter, Key::Enter);
}

fn press(app: &mut App, mode: InputMode, key_code: KeyCode, logical_key: Key) {
    app.insert_resource(mode);
    app.world_mut().write_message(KeyboardInput {
        key_code,
        logical_key,
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window: Entity::PLACEHOLDER,
    });
    app.update();
}

fn target_cues(app: &App) -> usize {
    let table = app.world().resource::<SystemSfxTable>();
    app.world()
        .resource::<Messages<SfxEvent>>()
        .iter_current_update_messages()
        .filter(|cue| [table.target_set, table.target_change].contains(&Some(cue.se_id)))
        .count()
}

/// The modes whose Enter chooses a target, with the target each one leaves.
fn paths(app: &App) -> [(&'static str, InputMode, u32); 4] {
    let mut list = MenuStack::root();
    list.push(MenuKind::Items);
    let mut item = pick(
        SubTargetAction::Item {
            container: 0,
            index: 5,
            item_no: 4112,
        },
        TargetFlags::SELF,
        SELF,
    );
    item.item_origin = ItemListOrigin::new(list, &app.world().resource::<SceneState>().snapshot);
    let trade = SubTargetAction::Trade {
        return_root_cursor: 0,
    };
    let ability = SubTargetAction::Ability(PROVOKE);
    let flags = |action| kuluu_render::sub_target::action_flags(action).0;
    [
        (
            "ability confirm",
            InputMode::SubTarget(pick(ability, flags(ability), MOB)),
            MOB,
        ),
        ("item confirm", InputMode::SubTarget(item), SELF),
        (
            "trade pick",
            InputMode::SubTarget(pick(trade, flags(trade), NPC)),
            NPC,
        ),
        (
            "typed /target",
            InputMode::Chat(ChatBuffer::with_prefix(&format!("/target e{PLAYER}"))),
            PLAYER,
        ),
    ]
}

#[test]
fn each_path_sets_the_target_in_the_same_update_without_a_cue_of_its_own() {
    for index in 0..4 {
        let (mut app, _rx) = app(true);
        let (name, mode, expected) = paths(&app)[index].clone();
        enter(&mut app, mode);
        assert_eq!(
            app.world().resource::<Target>().id,
            Some(expected),
            "{name}"
        );
        // A confirmed pick has a cue with the sound of a target set, with or
        // without the owner.
        let (mut unowned, _rx) = self::app(false);
        let mode = paths(&unowned)[index].1.clone();
        enter(&mut unowned, mode);
        assert_eq!(target_cues(&app), target_cues(&unowned), "{name}");
    }
}

/// The trade owner takes the keys of its pick, so a targeting key has to pass it.
#[test]
fn a_targeting_key_moves_the_trade_pick_and_leaves_it_open() {
    let (mut app, _rx) = app(true);
    app.world_mut().resource_mut::<SceneState>().snapshot.party =
        vec![sub_target_pick_tests::party_member(PLAYER)];
    let mode = paths(&app)[2].1.clone();
    press(&mut app, mode, KeyCode::F2, Key::F2);
    let InputMode::SubTarget(state) = app.world().resource::<InputMode>() else {
        panic!("the pick closed");
    };
    assert_eq!(state.candidate, Some(PLAYER));
    assert_eq!(app.world().resource::<Target>().id, None);
}

#[test]
fn without_the_owner_no_path_moves_the_target() {
    for index in 0..4 {
        let (mut app, _rx) = app(false);
        let (name, mode, _) = paths(&app)[index].clone();
        enter(&mut app, mode);
        app.update();
        assert_eq!(app.world().resource::<Target>().id, None, "{name}");
    }
}

#[test]
fn a_macro_line_reads_the_target_of_the_line_before_it_in_the_same_update() {
    let (mut app, mut rx) = app(true);
    app.world_mut()
        .resource_mut::<macros::MacroRun>()
        .start(&[format!("/target e{PLAYER}"), "/party I see <t>".to_string()]);
    app.update();
    let sent: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok())
        .filter_map(|command| match command {
            AgentCommand::Chat { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(sent, [format!("I see e{PLAYER}")]);
    assert_eq!(app.world().resource::<Target>().id, Some(PLAYER));
    assert_eq!(target_cues(&app), 0);
}
