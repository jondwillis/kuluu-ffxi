use super::*;
use kuluu_render::hud::action_model::{TargetActionId, TargetKindLite};
use kuluu_render::hud::menu_help_bar::{EngagedActionMenuHelp, MenuHelpContentSet};
use kuluu_render::hud::target_action_menu::{self, TargetActionMenu, TargetActionPointerSet};
use kuluu_render::input_mode::{EngagedActionMenuToken, TargetActionState};

pub struct EngagedActionMenuPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngagedActionMenuSet {
    Reconcile,
    Finalize,
}

impl Plugin for EngagedActionMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EngagedActionMenuOwner>()
            .init_resource::<EngagedActionMenuHelp>()
            .configure_sets(
                Update,
                EngagedActionMenuSet::Reconcile
                    .after(super::event_map_sync_system)
                    .before(crate::view_native::input::handle_input_system)
                    .before(super::text_input_system),
            )
            .configure_sets(
                Update,
                TargetActionPointerSet
                    .after(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system),
            )
            .configure_sets(
                Update,
                EngagedActionMenuSet::Finalize
                    .after(super::mouse_nav_dispatch_system)
                    .after(crate::view_native::input::dispatch_target_change_system)
                    .before(target_action_menu::update_target_action_menu)
                    .before(MenuHelpContentSet),
            )
            .add_systems(Update, reconcile.in_set(EngagedActionMenuSet::Reconcile))
            .add_systems(
                Update,
                revoke_pending_for_editor
                    .after(super::text_input_system)
                    .before(super::chat::ChatInputDispatchSet),
            )
            .add_systems(Update, finalize.in_set(EngagedActionMenuSet::Finalize));
    }
}

#[derive(Clone, Copy)]
struct OwnedContext {
    token: EngagedActionMenuToken,
    self_id: u32,
    target_id: u32,
    target_index: u16,
    zone_generation: u64,
    accepted: bool,
}

#[derive(Clone, Copy)]
struct PendingSlashContext {
    context: OwnedContext,
    progressed: bool,
    can_fish: bool,
}

#[derive(Resource, Default)]
pub struct EngagedActionMenuOwner {
    next_token: u64,
    ready: bool,
    active: Option<OwnedContext>,
    pending: Option<PendingSlashContext>,
}

impl EngagedActionMenuOwner {
    pub(super) fn clear_pending(&mut self) {
        self.pending = None;
    }

    /// Called after successful Attack-on submission from a World-origin editor has returned to World.
    pub(super) fn arm_slash(
        &mut self,
        scene: &SceneState,
        current_target: Option<u32>,
        target_id: u32,
        can_fish: bool,
    ) {
        let Some(self_id) = scene.snapshot.self_char_id.filter(|id| *id != 0) else {
            return;
        };
        let Some(target) = scene.snapshot.entities.iter().find(|entity| {
            entity.id == target_id
                && entity.kind == kuluu_snapshot::EntityKind::Mob
                && entity.is_targetable()
        }) else {
            return;
        };
        if !self.ready
            || self.active.is_some()
            || current_target != Some(target_id)
            || scene.snapshot.stage != kuluu_snapshot::Stage::InZone
            || scene.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK
        {
            return;
        }
        self.next_token = self
            .next_token
            .checked_add(1)
            .expect("menu token exhausted");
        self.pending = Some(PendingSlashContext {
            context: OwnedContext {
                token: EngagedActionMenuToken(self.next_token),
                self_id,
                target_id,
                target_index: target.act_index,
                zone_generation: scene.snapshot.zone_generation,
                accepted: false,
            },
            progressed: false,
            can_fish,
        });
    }

    pub(super) fn retain_attack(
        &mut self,
        state: &mut TargetActionState,
        scene: &SceneState,
        target: &kuluu_snapshot::Entity,
    ) -> bool {
        let Some(self_id) = scene.snapshot.self_char_id.filter(|id| *id != 0) else {
            return false;
        };
        if !self.ready
            || scene.snapshot.stage != kuluu_snapshot::Stage::InZone
            || scene.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK
            || state.ctx.engaged
            || state.ctx.target_kind != TargetKindLite::Mob
            || state.sub.is_some()
            || state.dismount_confirm
        {
            return false;
        }
        self.next_token = self
            .next_token
            .checked_add(1)
            .expect("menu token exhausted");
        let token = EngagedActionMenuToken(self.next_token);
        state.engaged_menu = Some(token);
        self.pending = None;
        self.active = Some(OwnedContext {
            token,
            self_id,
            target_id: target.id,
            target_index: target.act_index,
            zone_generation: scene.snapshot.zone_generation,
            accepted: false,
        });
        true
    }

    pub(super) fn chat_handoff(
        &mut self,
        state: &mut TargetActionState,
        key: &Key,
        key_code: KeyCode,
        bindings: &Bindings,
    ) -> Option<InputMode> {
        if !self.ready
            || !self
                .active
                .is_some_and(|owned| state.engaged_menu == Some(owned.token))
            || state.sub.is_some()
            || state.dismount_confirm
        {
            return None;
        }
        let buffer = if bindings.matches_logical(Action::OpenChat, key) {
            ChatBuffer::empty()
        } else if bindings.matches_keycode(Action::OpenChatCommand, key_code) {
            // The shared key handoff consumes this opener before the chat editor runs.
            ChatBuffer::with_prefix("/")
        } else {
            return None;
        };
        self.active = None;
        state.engaged_menu = None;
        Some(InputMode::Chat(buffer))
    }

    pub(super) fn retains_cancel(&self, state: &TargetActionState) -> bool {
        self.ready
            && self
                .active
                .is_some_and(|owned| owned.accepted && state.engaged_menu == Some(owned.token))
            && state.sub.is_none()
            && !state.dismount_confirm
    }
}

#[derive(SystemParam)]
struct Lifecycle<'w, 's> {
    owner: Option<ResMut<'w, EngagedActionMenuOwner>>,
    mode: Option<ResMut<'w, InputMode>>,
    scene: Option<Res<'w, SceneState>>,
    target: Option<Res<'w, Target>>,
    trade: Option<Res<'w, kuluu_render::hud::trade::TradeState>>,
    panes: Query<'w, 's, (), With<TargetActionMenu>>,
    help: ResMut<'w, EngagedActionMenuHelp>,
}

fn context_valid(scene: &SceneState, target: Option<&Target>, owned: OwnedContext) -> bool {
    scene.snapshot.stage == kuluu_snapshot::Stage::InZone
        && scene.snapshot.self_char_id == Some(owned.self_id)
        && scene.snapshot.zone_generation == owned.zone_generation
        && scene.snapshot.entities.iter().any(|entity| {
            entity.id == owned.target_id
                && entity.act_index == owned.target_index
                && entity.kind == kuluu_snapshot::EntityKind::Mob
                && entity.is_targetable()
        })
        && target.is_some_and(|target| target.id == Some(owned.target_id))
}

fn accepted(scene: &SceneState, owned: OwnedContext) -> bool {
    scene.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK
        && matches!(scene.snapshot.current_goal,
            Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. })
                if target_id == owned.target_id)
}

// Observe a new editor before it can submit and return to World within the same frame.
fn revoke_pending_for_editor(
    mut owner: Option<ResMut<EngagedActionMenuOwner>>,
    mode: Option<Res<InputMode>>,
) {
    if mode.is_some_and(|mode| !matches!(*mode, InputMode::World)) {
        if let Some(owner) = owner.as_deref_mut() {
            owner.clear_pending();
        }
    }
}

impl Lifecycle<'_, '_> {
    fn update(&mut self) {
        self.help.0 = None;
        let ready = self.panes.iter().take(2).count() == 1
            && self.scene.is_some()
            && self.target.is_some()
            && self.mode.is_some();
        let trade_open = self.trade.as_ref().is_some_and(|trade| trade.open);
        let Some(mode) = self.mode.as_deref_mut() else {
            if let Some(owner) = self.owner.as_deref_mut() {
                owner.ready = false;
                owner.active = None;
                owner.pending = None;
            }
            return;
        };
        if let Some(owner) = self.owner.as_deref_mut() {
            owner.ready = ready && !trade_open;
        }
        // Initial Idle is not a refusal receipt. Coalesced snapshots cannot identify every queued attempt's termination.
        if let Some(pending) = self.owner.as_ref().and_then(|owner| owner.pending) {
            let owned = pending.context;
            let valid = ready
                && !trade_open
                && matches!(&*mode, InputMode::World)
                && self
                    .scene
                    .as_ref()
                    .is_some_and(|scene| context_valid(scene, self.target.as_deref(), owned));
            let goal = self
                .scene
                .as_ref()
                .and_then(|scene| scene.snapshot.current_goal.as_ref());
            let matching_progress = matches!(goal,
                Some(kuluu_snapshot::ReactorGoal::Engaging { target_id, .. }
                    | kuluu_snapshot::ReactorGoal::Engaged { target_id, .. })
                    if *target_id == owned.target_id);
            let incompatible_goal = !matches!(goal, None | Some(kuluu_snapshot::ReactorGoal::Idle))
                && !matching_progress;
            if !valid || incompatible_goal || (pending.progressed && !matching_progress) {
                self.owner.as_deref_mut().unwrap().pending = None;
            } else if self
                .scene
                .as_ref()
                .is_some_and(|scene| accepted(scene, owned))
            {
                let scene = self.scene.as_deref().unwrap();
                let ctx = kuluu_render::hud::action_model::context_for_target(
                    Some(owned.target_id),
                    &scene.snapshot.entities,
                    scene.snapshot.self_pos.pos,
                    Some(owned.self_id),
                    false,
                    kuluu_render::hud::menu::any_usable_item(&scene.snapshot),
                    pending.can_fish,
                    matches!(
                        scene.snapshot.self_mount,
                        Some(kuluu_snapshot::Mount::Other { .. })
                    ),
                );
                let mut state = TargetActionState::open(ctx);
                state.engaged_menu = Some(owned.token);
                *mode = InputMode::TargetAction(state);
                let owner = self.owner.as_deref_mut().unwrap();
                owner.pending = None;
                owner.active = Some(owned);
            } else if matching_progress {
                self.owner
                    .as_deref_mut()
                    .unwrap()
                    .pending
                    .as_mut()
                    .unwrap()
                    .progressed = true;
            }
        }
        let active = self.owner.as_ref().and_then(|owner| owner.active);
        let Some(owned) = active else {
            // A removed capability cannot leave its retained context active.
            if let InputMode::TargetAction(state) = mode {
                if state.engaged_menu.is_some() {
                    state.engaged_menu = None;
                    if state.sub.is_none() && !state.dismount_confirm && !trade_open {
                        *mode = InputMode::World;
                    }
                }
            }
            return;
        };
        let matching_root = matches!(&*mode, InputMode::TargetAction(state)
            if state.engaged_menu == Some(owned.token)
                && state.sub.is_none() && !state.dismount_confirm);
        if !matching_root || trade_open {
            if let InputMode::TargetAction(state) = mode {
                state.engaged_menu = None;
            }
            self.owner.as_deref_mut().unwrap().active = None;
            return;
        }
        let valid = ready
            && self.scene.as_ref().is_some_and(|scene| {
                scene.snapshot.stage == kuluu_snapshot::Stage::InZone
                    && scene.snapshot.self_char_id == Some(owned.self_id)
                    && scene.snapshot.zone_generation == owned.zone_generation
                    && scene.snapshot.entities.iter().any(|entity| {
                        entity.id == owned.target_id
                            && entity.act_index == owned.target_index
                            && entity.kind == kuluu_snapshot::EntityKind::Mob
                            && entity.is_targetable()
                    })
            })
            && self
                .target
                .as_ref()
                .is_some_and(|target| target.id == Some(owned.target_id));
        let accepted = self.scene.as_ref().is_some_and(|scene| {
            scene.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK
                && matches!(scene.snapshot.current_goal,
                    Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. })
                        if target_id == owned.target_id)
        });
        // Pending Idle may precede acceptance or follow refusal; neither case reopens a context.
        if !valid || (owned.accepted && !accepted) {
            *mode = InputMode::World;
            self.owner.as_deref_mut().unwrap().active = None;
            return;
        }
        let InputMode::TargetAction(state) = mode else {
            unreachable!();
        };
        if accepted && !owned.accepted {
            state.ctx.engaged = true;
            let entries = kuluu_render::hud::overlay::RETAIL.resolve_target_actions(&state.ctx);
            if let Some(cursor) = entries
                .iter()
                .position(|entry| entry.id == TargetActionId::SwitchTarget)
            {
                state.cursor = cursor;
            }
            self.owner
                .as_deref_mut()
                .unwrap()
                .active
                .as_mut()
                .unwrap()
                .accepted = true;
        }
        self.help.0 = Some(owned.token);
    }
}

fn reconcile(mut lifecycle: Lifecycle) {
    lifecycle.update();
}

fn finalize(mut lifecycle: Lifecycle) {
    lifecycle.update();
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::menu_help_bar::{MenuHelpHint, MenuHelpTitle};
    use kuluu_render::hud::target_action_menu::{TargetActionActivated, TargetActionRow};
    use tokio::sync::mpsc::Receiver;

    const MOB: u32 = 7;

    fn mob() -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id: MOB,
            act_index: 48,
            kind: kuluu_snapshot::EntityKind::Mob,
            name: Some("Wild Rabbit".into()),
            pos: kuluu_snapshot::Vec3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            name_vis: None,
        }
    }

    fn fixture(enabled: bool, panes: usize) -> (App, Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(16);
        let mut app = super::super::cs_input_lock_tests::gate_app(tx);
        app.add_message::<bevy::picking::events::PointerPress>()
            .add_message::<kuluu_render::hud::menu::MenuRowActivated>()
            .add_message::<kuluu_render::hud::menu_navigation::MenuProviderHovered>()
            .add_message::<kuluu_render::hud::quick_action::QuickActionActivated>()
            .add_message::<TargetActionActivated>()
            .add_message::<kuluu_render::hud::item_detail::InventorySortRequested>()
            .init_resource::<kuluu_render::hud::overlay::ActiveOverlay>()
            .add_systems(
                Startup,
                kuluu_render::hud::menu_help_bar::spawn_menu_help_bar,
            )
            .add_systems(
                Update,
                (
                    super::super::mouse_nav_dispatch_system.after(super::super::text_input_system),
                    target_action_menu::update_target_action_menu,
                    target_action_menu::target_action_mouse_hover_system
                        .in_set(TargetActionPointerSet),
                    target_action_menu::target_action_mouse_click_system
                        .in_set(TargetActionPointerSet)
                        .after(target_action_menu::target_action_mouse_hover_system),
                    kuluu_render::hud::menu_help_bar::update_menu_help_bar
                        .in_set(MenuHelpContentSet),
                ),
            );
        if enabled {
            app.add_plugins(EngagedActionMenuPlugin);
        }
        let ctx = kuluu_render::hud::action_model::TargetActionContext {
            has_target: true,
            target_kind: TargetKindLite::Mob,
            in_range: true,
            usable_items_available: true,
            ..default()
        };
        app.insert_resource(InputMode::TargetAction(TargetActionState::open(ctx)));
        app.world_mut().resource_mut::<Target>().id = Some(MOB);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.stage = kuluu_snapshot::Stage::InZone;
            scene.snapshot.self_char_id = Some(3);
            scene.snapshot.zone_id = Some(100);
            scene.snapshot.zone_generation = 9;
            scene.snapshot.entities = vec![mob()];
        }
        for _ in 0..panes {
            app.world_mut().spawn((TargetActionMenu, Node::default()));
        }
        for slot in 0..7 {
            app.world_mut().spawn((
                TargetActionRow { slot },
                bevy::picking::hover::Hovered::default(),
                Node::default(),
                Text::default(),
                TextColor::default(),
            ));
        }
        app.update();
        (app, rx)
    }

    fn write_key(app: &mut App, logical_key: Key) {
        let key_code = match &logical_key {
            Key::Space => KeyCode::Space,
            Key::Escape => KeyCode::Escape,
            Key::ArrowDown => KeyCode::ArrowDown,
            Key::Character(text) if text == "/" => KeyCode::Slash,
            Key::Character(text) if text == "x" => KeyCode::KeyX,
            _ => KeyCode::Enter,
        };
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
    }

    fn key(app: &mut App, logical_key: Key) {
        write_key(app, logical_key);
        app.update();
    }

    fn state(app: &App) -> &TargetActionState {
        let InputMode::TargetAction(state) = app.world().resource::<InputMode>() else {
            panic!("expected retained target-action context");
        };
        state
    }

    fn accept(app: &mut App) {
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_server_status = ffxi_proto::decode::animation::ATTACK;
            scene.snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
                target_id: MOB,
                attack_issued: true,
            });
        }
        app.update();
    }

    fn help(app: &mut App) -> (String, String) {
        let world = app.world_mut();
        let title = world
            .query_filtered::<&Text, With<MenuHelpTitle>>()
            .single(world)
            .unwrap()
            .0
            .clone();
        let hint = world
            .query_filtered::<&Text, With<MenuHelpHint>>()
            .single(world)
            .unwrap()
            .0
            .clone();
        (title, hint)
    }

    fn slash_fixture(enabled: bool, panes: usize) -> (App, Receiver<AgentCommand>) {
        use crate::view_native::AppPhase;
        let (mut app, rx) = fixture(enabled, panes);
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .add_plugins(super::super::ChatInputPlugin);
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.insert_resource(InputMode::World);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .current_goal = Some(kuluu_snapshot::ReactorGoal::Idle);
        app.update();
        (app, rx)
    }

    fn submit_attack_on(app: &mut App, world: bool) {
        let mut buffer = if world {
            ChatBuffer::from_world()
        } else {
            ChatBuffer::empty()
        };
        buffer.insert_text("/attack on");
        app.insert_resource(InputMode::Chat(buffer));
        key(app, Key::Enter);
    }

    #[test]
    fn world_editor_attack_on_sends_once_then_accepts_existing_menu_and_escape_owner() {
        let (mut app, mut rx) = slash_fixture(true, 1);
        key(&mut app, Key::Space);
        let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
            panic!("world chat opener");
        };
        assert_eq!(buffer.origin, kuluu_render::input_mode::ChatOrigin::World);
        key(&mut app, Key::Character("/attack on".into()));
        key(&mut app, Key::Enter);
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::Engage { target_id: MOB }
        );
        assert!(rx.try_recv().is_err());
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(
            app.world()
                .resource::<EngagedActionMenuOwner>()
                .pending
                .is_some()
        );
        app.update();
        assert!(
            app.world()
                .resource::<EngagedActionMenuOwner>()
                .pending
                .is_some(),
            "initial Idle is not a refusal receipt"
        );
        accept(&mut app);
        assert!(state(&app).ctx.engaged);
        let entries = kuluu_render::hud::overlay::RETAIL.resolve_target_actions(&state(&app).ctx);
        assert_eq!(entries[state(&app).cursor].id, TargetActionId::SwitchTarget);
        assert_eq!(
            help(&mut app),
            ("Commands".into(), "Select a target to auto-attack.".into())
        );
        let token = state(&app).engaged_menu;
        key(&mut app, Key::Escape);
        assert_eq!(state(&app).engaged_menu, token);
        assert!(state(&app).ctx.engaged);
        assert!(
            rx.try_recv().is_err(),
            "acceptance and Escape must not dispatch"
        );
    }

    #[test]
    fn authoritative_attack_without_matching_goal_does_not_accept_pending_context() {
        let (mut app, mut rx) = slash_fixture(true, 1);
        submit_attack_on(&mut app, true);
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::Engage { target_id: MOB }
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_server_status = ffxi_proto::decode::animation::ATTACK;
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: MOB + 1,
            attack_issued: true,
        });
        app.update();
        assert!(
            app.world()
                .resource::<EngagedActionMenuOwner>()
                .pending
                .is_none()
        );
        accept(&mut app);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn other_attack_grammar_keeps_world_handoff_without_context_intent() {
        for line in ["/attack", "/attack Wild Rabbit"] {
            let (mut app, mut rx) = slash_fixture(true, 1);
            let mut buffer = ChatBuffer::from_world();
            buffer.insert_text(line);
            app.insert_resource(InputMode::Chat(buffer));
            key(&mut app, Key::Enter);
            assert_eq!(
                rx.try_recv().unwrap(),
                AgentCommand::Engage { target_id: MOB }
            );
            assert!(
                app.world()
                    .resource::<EngagedActionMenuOwner>()
                    .pending
                    .is_none()
            );
            accept(&mut app);
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn unknown_editor_origin_or_missing_owner_never_acquires_slash_context() {
        for (enabled, panes, world) in [
            (true, 1, false),
            (false, 1, true),
            (true, 0, true),
            (true, 2, true),
        ] {
            let (mut app, mut rx) = slash_fixture(enabled, panes);
            submit_attack_on(&mut app, world);
            assert_eq!(
                rx.try_recv().unwrap(),
                AgentCommand::Engage { target_id: MOB }
            );
            accept(&mut app);
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert!(rx.try_recv().is_err());
        }
        let (mut app, mut rx) = slash_fixture(true, 1);
        accept(&mut app);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(
            rx.try_recv().is_err(),
            "unsolicited status/goal cannot create an owner"
        );
    }

    #[test]
    fn refusal_and_full_or_closed_channels_never_arm_pending_context() {
        for failure in ["range", "full", "closed"] {
            let (mut app, mut rx) = slash_fixture(true, 1);
            match failure {
                "range" => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .entities[0]
                        .pos
                        .x = 40.0
                }
                "full" => {
                    let tx = &app.world().resource::<CommandTx>().0;
                    for _ in 0..16 {
                        tx.try_send(AgentCommand::Cancel).unwrap();
                    }
                }
                "closed" => rx.close(),
                _ => unreachable!(),
            }
            submit_attack_on(&mut app, true);
            assert!(
                app.world()
                    .resource::<EngagedActionMenuOwner>()
                    .pending
                    .is_none()
            );
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::World
            ));
            while let Ok(command) = rx.try_recv() {
                assert_eq!(command, AgentCommand::Cancel);
            }
        }
    }

    #[test]
    fn pending_context_is_revoked_by_modal_identity_target_and_provider_loss() {
        for invalidation in [
            "chat", "menu", "trade", "self", "index", "zone", "target", "entity", "pane", "scene",
            "stage",
        ] {
            let (mut app, mut rx) = slash_fixture(true, 1);
            submit_attack_on(&mut app, true);
            assert_eq!(
                rx.try_recv().unwrap(),
                AgentCommand::Engage { target_id: MOB }
            );
            match invalidation {
                "chat" => {
                    app.insert_resource(InputMode::Chat(ChatBuffer::empty()));
                }
                "menu" => {
                    app.insert_resource(InputMode::Menu(MenuStack::root()));
                }
                "trade" => {
                    app.insert_resource(kuluu_render::hud::trade::TradeState {
                        open: true,
                        ..default()
                    });
                }
                "self" => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .self_char_id = Some(4)
                }
                "index" => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .entities[0]
                        .act_index += 1
                }
                "zone" => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .zone_generation += 1
                }
                "target" => app.world_mut().resource_mut::<Target>().id = None,
                "entity" => app
                    .world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .entities
                    .clear(),
                "pane" => {
                    let mut query = app
                        .world_mut()
                        .query_filtered::<Entity, With<TargetActionMenu>>();
                    let entity = query.single(app.world()).unwrap();
                    app.world_mut().entity_mut(entity).despawn();
                }
                "scene" => {
                    app.world_mut().remove_resource::<SceneState>();
                }
                "stage" => {
                    app.world_mut().resource_mut::<SceneState>().snapshot.stage =
                        kuluu_snapshot::Stage::Disconnected
                }
                _ => unreachable!(),
            }
            if invalidation == "scene" {
                use bevy::ecs::system::RunSystemOnce;
                app.world_mut().run_system_once(finalize).unwrap();
            } else {
                app.update();
            }
            assert!(
                app.world()
                    .resource::<EngagedActionMenuOwner>()
                    .pending
                    .is_none(),
                "{invalidation}"
            );
            if invalidation != "scene" {
                accept(&mut app);
            }
            assert!(
                !matches!(
                    *app.world().resource::<InputMode>(),
                    InputMode::TargetAction(_)
                ),
                "{invalidation}"
            );
            if invalidation == "chat" {
                assert!(matches!(
                    *app.world().resource::<InputMode>(),
                    InputMode::Chat(_)
                ));
            }
            if invalidation == "menu" {
                assert!(matches!(
                    *app.world().resource::<InputMode>(),
                    InputMode::Menu(_)
                ));
            }
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn incompatible_following_and_pathing_goals_revoke_pending_before_or_after_progress() {
        for goal in [
            kuluu_snapshot::ReactorGoal::Following {
                target_id: MOB,
                distance: 5.0,
            },
            kuluu_snapshot::ReactorGoal::Pathing {
                x: 1.0,
                y: 0.0,
                z: 2.0,
                waypoints_remaining: 1,
            },
        ] {
            for progressed in [false, true] {
                let (mut app, mut rx) = slash_fixture(true, 1);
                submit_attack_on(&mut app, true);
                assert_eq!(
                    rx.try_recv().unwrap(),
                    AgentCommand::Engage { target_id: MOB }
                );
                if progressed {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .current_goal = Some(kuluu_snapshot::ReactorGoal::Engaging {
                        target_id: MOB,
                        attack_issued: false,
                    });
                    app.update();
                }
                assert!(
                    app.world()
                        .resource::<EngagedActionMenuOwner>()
                        .pending
                        .is_some()
                );
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .current_goal = Some(goal.clone());
                app.update();
                assert!(
                    app.world()
                        .resource::<EngagedActionMenuOwner>()
                        .pending
                        .is_none(),
                    "{goal:?} after progress={progressed}"
                );
                accept(&mut app);
                assert!(matches!(
                    *app.world().resource::<InputMode>(),
                    InputMode::World
                ));
                assert!(rx.try_recv().is_err());
            }
        }
    }

    #[test]
    fn initial_none_and_idle_preserve_pending_until_matching_acceptance() {
        for goal in [None, Some(kuluu_snapshot::ReactorGoal::Idle)] {
            let (mut app, mut rx) = slash_fixture(true, 1);
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .current_goal = goal;
            submit_attack_on(&mut app, true);
            assert_eq!(
                rx.try_recv().unwrap(),
                AgentCommand::Engage { target_id: MOB }
            );
            app.update();
            assert!(
                app.world()
                    .resource::<EngagedActionMenuOwner>()
                    .pending
                    .is_some()
            );
            accept(&mut app);
            assert!(state(&app).ctx.engaged);
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn observed_matching_goal_termination_revokes_pending_without_a_timeout() {
        let (mut app, mut rx) = slash_fixture(true, 1);
        submit_attack_on(&mut app, true);
        rx.try_recv().unwrap();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .current_goal = Some(kuluu_snapshot::ReactorGoal::Engaging {
            target_id: MOB,
            attack_issued: false,
        });
        app.update();
        assert!(
            app.world()
                .resource::<EngagedActionMenuOwner>()
                .pending
                .unwrap()
                .progressed
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .current_goal = Some(kuluu_snapshot::ReactorGoal::Idle);
        app.update();
        assert!(
            app.world()
                .resource::<EngagedActionMenuOwner>()
                .pending
                .is_none()
        );
        accept(&mut app);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn intervening_unknown_editor_submission_cannot_reuse_old_pending_ownership() {
        let (mut app, mut rx) = slash_fixture(true, 1);
        submit_attack_on(&mut app, true);
        rx.try_recv().unwrap();
        let mut buffer = ChatBuffer::with_prefix("/attack on");
        buffer.move_end();
        app.insert_resource(InputMode::Chat(buffer));
        key(&mut app, Key::Enter);
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::Engage { target_id: MOB }
        );
        assert!(
            app.world()
                .resource::<EngagedActionMenuOwner>()
                .pending
                .is_none()
        );
        accept(&mut app);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn keyboard_and_pointer_preserve_one_context_and_submit_once() {
        for pointer in [false, true] {
            let (mut app, mut rx) = fixture(true, 1);
            if pointer {
                use bevy::camera::NormalizedRenderTarget;
                use bevy::picking::{
                    backend::HitData,
                    events::{Pointer, PointerPress},
                    pointer::{Location, PointerButton, PointerId},
                };
                let world = app.world_mut();
                let row = world
                    .query::<(Entity, &TargetActionRow)>()
                    .iter(world)
                    .find(|(_, row)| row.slot == 0)
                    .unwrap()
                    .0;
                let label = world.spawn(ChildOf(row)).id();
                world
                    .resource_mut::<Messages<PointerPress>>()
                    .write(PointerPress {
                        entity: label,
                        pointer: Pointer::new(
                            PointerId::Mouse,
                            Location {
                                target: NormalizedRenderTarget::None {
                                    width: 1,
                                    height: 1,
                                },
                                position: Vec2::ZERO,
                            },
                        ),
                        button: PointerButton::Primary,
                        hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
                        count: 1,
                    });
                app.update();
            } else {
                key(&mut app, Key::Enter);
            }
            assert_eq!(
                rx.try_recv().unwrap(),
                AgentCommand::Engage { target_id: MOB }
            );
            assert!(rx.try_recv().is_err());
            let token = state(&app)
                .engaged_menu
                .expect("successful send owns the context");
            assert!(!state(&app).ctx.engaged);
            assert_eq!(
                help(&mut app),
                ("Commands".into(), "Start auto-attack.".into())
            );
            app.update();
            assert_eq!(state(&app).engaged_menu, Some(token));
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
                target_id: MOB,
                attack_issued: true,
            });
            app.update();
            assert!(!state(&app).ctx.engaged, "local goal alone cannot accept");
            {
                let mut scene = app.world_mut().resource_mut::<SceneState>();
                scene.snapshot.self_server_status = 1;
                scene.snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
                    target_id: MOB + 1,
                    attack_issued: true,
                });
            }
            app.update();
            assert!(
                !state(&app).ctx.engaged,
                "a different battle target cannot accept"
            );
            accept(&mut app);
            assert_eq!(state(&app).engaged_menu, Some(token));
            let entries =
                kuluu_render::hud::overlay::RETAIL.resolve_target_actions(&state(&app).ctx);
            assert_eq!(
                entries.iter().map(|entry| entry.id).collect::<Vec<_>>(),
                [
                    TargetActionId::SwitchTarget,
                    TargetActionId::Magic,
                    TargetActionId::Abilities,
                    TargetActionId::Items,
                    TargetActionId::Disengage,
                    TargetActionId::Check,
                ]
            );
            assert_eq!(entries[state(&app).cursor].id, TargetActionId::SwitchTarget);
            assert_eq!(
                help(&mut app),
                ("Commands".into(), "Select a target to auto-attack.".into())
            );
            key(&mut app, Key::Escape);
            assert_eq!(state(&app).engaged_menu, Some(token));
            assert_eq!(app.world().resource::<Target>().id, Some(MOB));
            assert_eq!(
                app.world()
                    .resource::<SceneState>()
                    .snapshot
                    .self_server_status,
                1
            );
            assert!(
                rx.try_recv().is_err(),
                "acceptance and Escape dispatch nothing"
            );
            key(&mut app, Key::ArrowDown);
            app.update();
            assert_eq!(
                state(&app).cursor,
                1,
                "acceptance must not reset the cursor every frame"
            );
            assert!(app.world().resource::<EngagedActionMenuHelp>().0.is_some());
        }
    }

    #[test]
    fn omitted_or_missing_presenter_preserves_legacy_return() {
        for (enabled, panes) in [(false, 1), (true, 0), (true, 2)] {
            let (mut app, mut rx) = fixture(enabled, panes);
            key(&mut app, Key::Enter);
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert_eq!(
                rx.try_recv().unwrap(),
                AgentCommand::Engage { target_id: MOB }
            );
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn pending_escape_cancels_without_later_reopening() {
        let (mut app, mut rx) = fixture(true, 1);
        key(&mut app, Key::Escape);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(rx.try_recv().is_err());
        let ctx = kuluu_render::hud::action_model::context_for_target(
            Some(MOB),
            &app.world().resource::<SceneState>().snapshot.entities,
            Default::default(),
            Some(3),
            false,
            true,
            false,
            false,
        );
        app.insert_resource(InputMode::TargetAction(TargetActionState::open(ctx)));
        key(&mut app, Key::Enter);
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::Engage { target_id: MOB }
        );
        app.update();
        assert!(
            !state(&app).ctx.engaged,
            "unchanged Idle keeps the pending context"
        );
        key(&mut app, Key::Escape);
        accept(&mut app);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(
            app.world()
                .resource::<EngagedActionMenuOwner>()
                .active
                .is_none()
        );
        assert!(app.world().resource::<EngagedActionMenuHelp>().0.is_none());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn rejected_or_failed_send_never_retains() {
        for channel_failure in [false, true] {
            let (mut app, mut rx) = fixture(true, 1);
            if channel_failure {
                rx.close();
            } else {
                app.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .entities[0]
                    .pos
                    .x = 100.0;
            }
            key(&mut app, Key::Enter);
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert!(
                app.world()
                    .resource::<EngagedActionMenuOwner>()
                    .active
                    .is_none()
            );
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn context_loss_cleans_only_owned_modes() {
        for cause in [
            "target",
            "entity",
            "index",
            "zone",
            "self",
            "session",
            "pane",
            "duplicate-pane",
            "capability",
            "ended",
            "chat",
        ] {
            let (mut app, mut rx) = fixture(true, 1);
            key(&mut app, Key::Enter);
            assert!(rx.try_recv().is_ok());
            accept(&mut app);
            let stale = state(&app).clone();
            match cause {
                "target" => app.world_mut().resource_mut::<Target>().id = None,
                "entity" => app
                    .world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .entities
                    .clear(),
                "index" => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .entities[0]
                        .act_index += 1
                }
                "zone" => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .zone_generation += 1
                }
                "self" => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .self_char_id = Some(4)
                }
                "session" => {
                    app.world_mut().resource_mut::<SceneState>().snapshot.stage =
                        kuluu_snapshot::Stage::Disconnected
                }
                "pane" => {
                    let world = app.world_mut();
                    let pane = world
                        .query_filtered::<Entity, With<TargetActionMenu>>()
                        .single(world)
                        .unwrap();
                    world.despawn(pane);
                }
                "duplicate-pane" => {
                    app.world_mut().spawn((TargetActionMenu, Node::default()));
                }
                "capability" => {
                    app.world_mut().remove_resource::<EngagedActionMenuOwner>();
                }
                "ended" => {
                    app.world_mut()
                        .resource_mut::<SceneState>()
                        .snapshot
                        .self_server_status = 0
                }
                "chat" => {
                    app.insert_resource(InputMode::Chat(ChatBuffer::empty()));
                }
                _ => unreachable!(),
            }
            app.update();
            if cause == "chat" {
                assert!(matches!(
                    *app.world().resource::<InputMode>(),
                    InputMode::Chat(_)
                ));
                app.insert_resource(InputMode::TargetAction(stale));
                app.update();
            }
            assert!(matches!(
                *app.world().resource::<InputMode>(),
                InputMode::World
            ));
            assert!(app.world().resource::<EngagedActionMenuHelp>().0.is_none());
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn trade_overlay_revokes_ownership_without_closing_its_context() {
        let (mut app, mut rx) = fixture(true, 1);
        key(&mut app, Key::Enter);
        assert!(rx.try_recv().is_ok());
        accept(&mut app);
        app.insert_resource(kuluu_render::hud::trade::TradeState {
            open: true,
            ..default()
        });
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::TargetAction(_)
        ));
        assert!(state(&app).engaged_menu.is_none());
        assert!(
            app.world()
                .resource::<EngagedActionMenuOwner>()
                .active
                .is_none()
        );
        assert!(app.world().resource::<EngagedActionMenuHelp>().0.is_none());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn owned_chat_openers_use_the_full_editor_handoff_without_sending() {
        use crate::view_native::AppPhase;
        for accepted in [false, true] {
            for slash in [false, true] {
                for same_frame_text in [false, true] {
                    let (mut app, mut rx) = fixture(true, 1);
                    app.add_plugins(bevy::state::app::StatesPlugin)
                        .init_state::<AppPhase>()
                        .add_plugins(super::super::ChatInputPlugin);
                    app.world_mut()
                        .resource_mut::<NextState<AppPhase>>()
                        .set(AppPhase::InGame);
                    app.update();
                    key(&mut app, Key::Enter);
                    assert_eq!(
                        rx.try_recv().unwrap(),
                        AgentCommand::Engage { target_id: MOB }
                    );
                    if accepted {
                        accept(&mut app);
                    }
                    write_key(
                        &mut app,
                        if slash {
                            Key::Character("/".into())
                        } else {
                            Key::Space
                        },
                    );
                    if same_frame_text {
                        write_key(&mut app, Key::Character("x".into()));
                    }
                    app.update();
                    let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
                        panic!(
                            "owned context must hand off to chat: accepted={accepted}, slash={slash}, same_frame={same_frame_text}"
                        );
                    };
                    let expected = format!(
                        "{}{}",
                        if slash { "/" } else { "" },
                        if same_frame_text { "x" } else { "" }
                    );
                    assert_eq!(
                        buffer.text, expected,
                        "accepted={accepted}, slash={slash}, same_frame={same_frame_text}"
                    );
                    assert!(
                        app.world()
                            .resource::<EngagedActionMenuOwner>()
                            .active
                            .is_none()
                    );
                    assert!(app.world().resource::<EngagedActionMenuHelp>().0.is_none());
                    assert!(
                        rx.try_recv().is_err(),
                        "opening and editing chat must not send"
                    );
                    key(&mut app, Key::Escape);
                    if !expected.is_empty() {
                        key(&mut app, Key::Escape);
                    }
                    assert!(matches!(
                        *app.world().resource::<InputMode>(),
                        InputMode::World
                    ));
                    accept(&mut app);
                    assert!(
                        matches!(*app.world().resource::<InputMode>(), InputMode::World),
                        "chat exit must not reopen Commands"
                    );
                    assert!(rx.try_recv().is_err());
                }
            }
        }
    }

    #[test]
    fn chat_handoff_does_not_change_unowned_or_modal_contexts() {
        use kuluu_render::input_mode::{SubAction, SubActionStack};
        for branch in ["unowned", "submenu", "dismount", "trade"] {
            let (mut app, mut rx) = fixture(true, 1);
            if branch != "unowned" {
                key(&mut app, Key::Enter);
                assert!(rx.try_recv().is_ok());
            }
            match branch {
                "submenu" => {
                    let mut mode = app.world_mut().resource_mut::<InputMode>();
                    let InputMode::TargetAction(state) = &mut *mode else {
                        unreachable!()
                    };
                    state.sub = Some(SubActionStack::with(SubAction::Items));
                }
                "dismount" => {
                    let mut mode = app.world_mut().resource_mut::<InputMode>();
                    let InputMode::TargetAction(state) = &mut *mode else {
                        unreachable!()
                    };
                    state.dismount_confirm = true;
                }
                "trade" => {
                    app.insert_resource(kuluu_render::hud::trade::TradeState {
                        open: true,
                        ..default()
                    });
                }
                _ => {}
            }
            for opener in [Key::Space, Key::Character("/".into())] {
                key(&mut app, opener);
                assert!(
                    matches!(
                        *app.world().resource::<InputMode>(),
                        InputMode::TargetAction(_)
                    ),
                    "{branch}"
                );
                assert!(rx.try_recv().is_err());
            }
        }
    }

    #[test]
    fn absent_providers_and_unrelated_modes_are_safe() {
        let mut app = App::new();
        app.add_plugins(EngagedActionMenuPlugin);
        app.update();
        assert!(!app.world().resource::<EngagedActionMenuOwner>().ready);
        app.insert_resource(InputMode::Chat(ChatBuffer::empty()));
        app.world_mut().spawn((TargetActionMenu, Node::default()));
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Chat(_)
        ));
        assert!(app.world().resource::<EngagedActionMenuHelp>().0.is_none());
        let token = EngagedActionMenuToken(1);
        let retained = TargetActionState {
            engaged_menu: Some(token),
            ..default()
        };
        app.insert_resource(InputMode::TargetAction(retained));
        app.world_mut()
            .resource_mut::<EngagedActionMenuOwner>()
            .active = Some(OwnedContext {
            token,
            self_id: 3,
            target_id: MOB,
            target_index: 48,
            zone_generation: 9,
            accepted: false,
        });
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::World
        ));
        assert!(
            app.world()
                .resource::<EngagedActionMenuOwner>()
                .active
                .is_none()
        );
    }
}
