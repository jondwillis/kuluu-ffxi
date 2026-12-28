use super::*;
use kuluu_render::hud::commands_context::{CommandsContext, CommandsTargetKind};
use kuluu_render::hud::menu_help_bar::MenuHelpContentSet;
use kuluu_render::hud::menu_navigation::{MenuPageId, MenuProviders, MenuRoute};
use kuluu_render::hud::world_commands::{command_rows, WorldCommand};
use kuluu_render::input_mode::EngagedActionMenuToken;

use crate::view_native::input::SubmittedSwitch;

const ROOT: MenuKind = MenuKind::Provided {
    route: MenuRoute::WorldCommands,
    page: MenuPageId::ROOT,
};

/// The Commands list alone, with no page open over it.
fn at_root(stack: &MenuStack) -> bool {
    stack.levels.len() == 1 && stack.current().is_some_and(|level| level.kind == ROOT)
}

fn token_of(stack: &MenuStack) -> Option<EngagedActionMenuToken> {
    stack.commands.and_then(|context| context.engaged_menu)
}

/// The menu `mode` shows, or the one a target pick returns to.
fn stack_of(mode: &mut InputMode) -> Option<&mut MenuStack> {
    match mode {
        InputMode::Menu(stack) => Some(stack),
        InputMode::SubTarget(state) => stack_of(&mut state.return_to),
        _ => None,
    }
}

pub struct EngagedActionMenuPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngagedActionMenuSet {
    Reconcile,
    Finalize,
}

impl Plugin for EngagedActionMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EngagedActionMenuOwner>()
            .init_resource::<SubmittedSwitch>()
            .configure_sets(
                Update,
                EngagedActionMenuSet::Reconcile
                    .after(super::MapInputSet::EventSync)
                    .before(crate::view_native::input::handle_input_system)
                    .before(super::text_input_system),
            )
            .configure_sets(
                Update,
                EngagedActionMenuSet::Finalize
                    .after(super::mouse_nav_dispatch_system)
                    .after(crate::view_native::input::dispatch_target_change_system)
                    .before(MenuHelpContentSet),
            )
            .add_systems(
                Update,
                (engage_interrupt, reconcile)
                    .chain()
                    .in_set(EngagedActionMenuSet::Reconcile),
            )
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

    /// Keeps the list open after Attack is sent from it. The list becomes
    /// the engaged list when the server accepts the fight.
    pub(super) fn retain_attack(
        &mut self,
        context: &mut CommandsContext,
        scene: &SceneState,
        target: &kuluu_snapshot::Entity,
    ) -> bool {
        if !self.ready
            || scene.snapshot.stage != kuluu_snapshot::Stage::InZone
            || scene.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK
            || context.engaged
            || context.target_kind != CommandsTargetKind::Mob
        {
            return false;
        }
        self.own_commands(context, target, false);
        true
    }

    pub(super) fn typed_switch_menu(
        &mut self,
        scene: &SceneState,
        target_id: Option<u32>,
        can_fish: bool,
    ) -> Option<InputMode> {
        let mut context = CommandsContext::observe(&scene.snapshot, target_id, true, can_fish)?;
        let target = scene
            .snapshot
            .entities
            .iter()
            .find(|entity| Some(entity.id) == target_id)?;
        if !self.ready || context.target_kind != CommandsTargetKind::Mob {
            return None;
        }
        self.own_commands(&mut context, target, true);
        Some(InputMode::Menu(MenuStack::commands(context)))
    }

    fn own_commands(
        &mut self,
        context: &mut CommandsContext,
        target: &kuluu_snapshot::Entity,
        accepted: bool,
    ) {
        self.next_token = self
            .next_token
            .checked_add(1)
            .expect("menu token exhausted");
        let token = EngagedActionMenuToken(self.next_token);
        context.engaged_menu = Some(token);
        self.pending = None;
        self.active = Some(OwnedContext {
            token,
            self_id: context.entry.self_id,
            target_id: target.id,
            target_index: target.act_index,
            zone_generation: context.entry.zone_generation,
            accepted,
        });
    }

    /// Moves the kept list to the enemy that a confirmed switch went to.
    fn follow_switch(&mut self, stack: &mut MenuStack, scene: &SceneState, to: u32) {
        let (Some(owned), Some(context)) = (self.active.as_mut(), stack.commands.as_mut()) else {
            return;
        };
        let entity = scene.snapshot.entities.iter().find(|e| e.id == to);
        let observed = CommandsContext::observe(&scene.snapshot, Some(to), true, context.can_fish);
        let (Some(entity), Some(observed)) = (entity, observed) else {
            return;
        };
        *context = CommandsContext {
            engaged_menu: context.engaged_menu,
            ..observed
        };
        owned.target_id = to;
        owned.target_index = entity.act_index;
    }

    fn owns(&self, stack: &MenuStack) -> Option<OwnedContext> {
        self.active
            .filter(|owned| self.ready && at_root(stack) && token_of(stack) == Some(owned.token))
    }

    /// The chat keys leave the kept list for the editor.
    pub(super) fn chat_handoff(
        &mut self,
        stack: &mut MenuStack,
        key: &Key,
        key_code: KeyCode,
        bindings: &Bindings,
    ) -> Option<InputMode> {
        self.owns(stack)?;
        let buffer = if bindings.matches_logical(Action::OpenChat, key) {
            ChatBuffer::empty()
        } else if bindings.matches_keycode(Action::OpenChatCommand, key_code) {
            // The shared key handoff consumes this opener before the chat editor runs.
            ChatBuffer::with_prefix("/")
        } else {
            return None;
        };
        self.active = None;
        if let Some(context) = stack.commands.as_mut() {
            context.engaged_menu = None;
        }
        Some(InputMode::Chat(buffer))
    }

    /// The menu key opens the full Commands menu over the kept list. Cancel
    /// at its first page returns to the list.
    pub(super) fn open_commands_over(
        &self,
        stack: &mut MenuStack,
        key_code: KeyCode,
        bindings: &Bindings,
    ) -> bool {
        if self.owns(stack).is_none() || !bindings.matches_keycode(Action::OpenMenu, key_code) {
            return false;
        }
        stack.push(MenuKind::Root);
        true
    }

    /// Cancel does not close the list while the fight it was kept for lasts.
    pub(super) fn retains_cancel(&self, stack: &MenuStack) -> bool {
        self.owns(stack).is_some_and(|owned| owned.accepted)
    }
}

#[derive(SystemParam)]
struct Lifecycle<'w> {
    owner: Option<ResMut<'w, EngagedActionMenuOwner>>,
    mode: Option<ResMut<'w, InputMode>>,
    scene: Option<Res<'w, SceneState>>,
    target: Option<Res<'w, Target>>,
    trade: Option<Res<'w, kuluu_render::hud::trade::TradeState>>,
    providers: Option<Res<'w, MenuProviders>>,
    switch: Option<Res<'w, SubmittedSwitch>>,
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

fn fights(scene: &SceneState, enemy: u32) -> bool {
    scene.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK
        && matches!(scene.snapshot.current_goal,
            Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. }) if target_id == enemy)
}

/// The enemy the server has us fighting.
fn fought(scene: &SceneState) -> Option<u32> {
    match scene.snapshot.current_goal {
        Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. }) => {
            fights(scene, target_id).then_some(target_id)
        }
        _ => None,
    }
}

fn accepted(scene: &SceneState, owned: OwnedContext) -> bool {
    fights(scene, owned.target_id)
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

impl Lifecycle<'_> {
    fn update(&mut self) {
        // The kept list is a Commands list, so it needs the Commands page.
        let ready = self.providers.as_ref().is_some_and(|providers| {
            providers
                .projection(MenuRoute::WorldCommands, MenuPageId::ROOT)
                .is_some()
        }) && self.scene.is_some()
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
                let context = CommandsContext::observe(
                    &scene.snapshot,
                    Some(owned.target_id),
                    false,
                    pending.can_fish,
                );
                let owner = self.owner.as_deref_mut().unwrap();
                owner.pending = None;
                if let Some(context) = context {
                    *mode = InputMode::Menu(MenuStack::commands(CommandsContext {
                        engaged_menu: Some(owned.token),
                        ..context
                    }));
                    owner.active = Some(owned);
                }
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
            // A list that outlives its owner is not kept open.
            if let InputMode::Menu(stack) = mode {
                if token_of(stack).is_some() {
                    if let Some(context) = stack.commands.as_mut() {
                        context.engaged_menu = None;
                    }
                    if at_root(stack) && !trade_open {
                        *mode = InputMode::World;
                    }
                }
            }
            return;
        };
        // A page opened from the list, or a target pick, keeps the ownership.
        let held = stack_of(mode).is_some_and(|stack| token_of(stack) == Some(owned.token));
        if !held || trade_open {
            if let Some(context) = stack_of(mode).and_then(|stack| stack.commands.as_mut()) {
                context.engaged_menu = None;
            }
            self.owner.as_deref_mut().unwrap().active = None;
            return;
        }
        let switched = self
            .switch
            .as_ref()
            .and_then(|switch| switch.target())
            // The server moves the fight to the next attacker after a kill, and the
            // reference keeps the list open on it
            // (docs/pad-combat-reference-20261228.json, `retarget_after_kill`).
            .or_else(|| fought(self.scene.as_deref()?).filter(|id| *id != owned.target_id))
            .filter(|_| owned.accepted);
        if let (Some(to), Some(scene)) = (switched, self.scene.as_deref()) {
            let selected = self.target.as_ref().is_some_and(|t| t.id == Some(to));
            let follows = to != owned.target_id;
            match (selected, fights(scene, to)) {
                (true, true) if follows => {
                    if let Some(stack) = stack_of(mode) {
                        self.owner
                            .as_deref_mut()
                            .unwrap()
                            .follow_switch(stack, scene, to);
                    }
                    return;
                }
                // The selection and the fight can reach the list in different frames.
                (true, false) => return,
                (false, true) if follows => return,
                _ => {}
            }
        }
        let valid = ready
            && self
                .scene
                .as_ref()
                .is_some_and(|scene| context_valid(scene, self.target.as_deref(), owned));
        let accepted = self
            .scene
            .as_ref()
            .is_some_and(|scene| accepted(scene, owned));
        // Pending Idle may precede acceptance or follow refusal; neither case reopens a context.
        if !valid || (owned.accepted && !accepted) {
            // A target pick ends on its own; its return list closes afterwards.
            if matches!(mode, InputMode::Menu(_)) {
                *mode = InputMode::World;
            }
            self.owner.as_deref_mut().unwrap().active = None;
            return;
        }
        if accepted && !owned.accepted {
            if let Some(stack) = stack_of(mode) {
                if let Some(context) = stack.commands.as_mut() {
                    context.engaged = true;
                    // The engaged list opens on Switch Target.
                    let cursor = command_rows(context)
                        .iter()
                        .position(|row| row.command == WorldCommand::SwitchTarget);
                    if let (Some(cursor), Some(root)) = (cursor, stack.levels.first_mut()) {
                        root.cursor = cursor;
                    }
                }
            }
            self.owner
                .as_deref_mut()
                .unwrap()
                .active
                .as_mut()
                .unwrap()
                .accepted = true;
        }
    }
}

/// Engaging closes the Full Map, every general menu and the shop window and opens
/// the engaged Commands list, as the reference does when its status turns to fighting
/// (census: 259 general menus close at engage). Acts once per engage, so the
/// player can open a menu again afterwards. A list the owner already keeps
/// is left alone.
fn engage_interrupt(
    mut owner: Option<ResMut<EngagedActionMenuOwner>>,
    mode: Option<ResMut<InputMode>>,
    scene: Option<Res<SceneState>>,
    mut target: Option<ResMut<Target>>,
    mut shop: Option<ResMut<kuluu_render::hud::shop::ShopScreenState>>,
    cmd_tx: Option<Res<CommandTx>>,
    mut was_engaged: Local<bool>,
) {
    let (Some(mode), Some(scene)) = (mode, scene) else {
        return;
    };
    let engaged = scene.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK;
    let rising = engaged && !*was_engaged;
    *was_engaged = engaged;
    let mode = mode.into_inner();
    if !rising {
        return;
    }
    match &*mode {
        InputMode::Menu(stack) if token_of(stack).is_none() => {}
        InputMode::Shop => {
            let (Some(shop), Some(cmd_tx)) = (shop.as_deref_mut(), cmd_tx.as_deref()) else {
                return;
            };
            super::shop::close_shop(cmd_tx, mode, shop);
            if matches!(*mode, InputMode::Shop) {
                return;
            }
        }
        _ => return,
    }
    let target_id = match scene.snapshot.current_goal {
        Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. }) => Some(target_id),
        _ => target.as_ref().and_then(|target| target.id),
    };
    // The shop releases the selection, and a fight that began with it released ended at
    // once in a live check. The reference keeps the mob selected.
    if let (Some(target), Some(id)) = (target.as_deref_mut(), target_id) {
        if target.id != Some(id) {
            target.id = Some(id);
        }
    }
    let reopened = owner
        .as_deref_mut()
        .and_then(|owner| owner.typed_switch_menu(&scene, target_id, false));
    *mode = reopened.unwrap_or(InputMode::World);
}

fn reconcile(mut lifecycle: Lifecycle) {
    lifecycle.update();
}

fn finalize(mut lifecycle: Lifecycle) {
    lifecycle.update();
}

#[cfg(test)]
mod tests {
    use super::super::world_commands::fixture::*;
    use super::*;
    use kuluu_render::hud::world_commands::WorldCommandsPresentationAvailable;
    use tokio::sync::mpsc::Receiver;
    use WorldCommand as C;

    const ENGAGED_ROWS: [C; 7] = [
        C::SwitchTarget,
        C::Magic,
        C::Abilities,
        C::Trust,
        C::Items,
        C::Disengage,
        C::Check,
    ];

    fn owner(app: &App) -> &EngagedActionMenuOwner {
        app.world().resource::<EngagedActionMenuOwner>()
    }

    fn context(app: &App) -> CommandsContext {
        stack(app)
            .and_then(|stack| stack.commands)
            .expect("the Commands list is open")
    }

    fn cursor(app: &App) -> usize {
        stack(app).unwrap().current().unwrap().cursor
    }

    fn in_world(app: &App) -> bool {
        matches!(*app.world().resource::<InputMode>(), InputMode::World)
    }

    fn accept(app: &mut App) {
        engage(app, MOB);
        app.update();
    }

    fn mob_mut(app: &mut App) -> Mut<'_, SceneState> {
        app.world_mut().resource_mut::<SceneState>()
    }

    fn set_mob(app: &mut App, change: impl FnOnce(&mut kuluu_snapshot::Entity)) {
        let mut scene = mob_mut(app);
        let mob = scene
            .snapshot
            .entities
            .iter_mut()
            .find(|entity| entity.id == MOB)
            .unwrap();
        change(mob);
    }

    fn lose_route(app: &mut App) {
        app.world_mut()
            .remove_resource::<WorldCommandsPresentationAvailable>();
    }

    /// In the world with the enemy selected, as `/attack on` needs.
    fn slash_app(enabled: bool, route: bool) -> (App, Receiver<AgentCommand>) {
        let (mut app, rx) = commands_app_with(enabled);
        if !route {
            lose_route(&mut app);
        }
        app.world_mut().resource_mut::<Target>().id = Some(MOB);
        app.update();
        (app, rx)
    }

    /// The list on the enemy with Attack sent from it.
    fn attacked_app() -> (App, Receiver<AgentCommand>) {
        let (mut app, mut rx) = commands_app();
        open_on(&mut app, Some(MOB));
        choose(&mut app, C::Attack);
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::Engage { target_id: MOB }
        );
        (app, rx)
    }

    #[test]
    fn engaging_closes_the_shop_window_and_opens_the_engaged_list() {
        let (mut app, mut rx) = commands_app();
        app.insert_resource(kuluu_render::hud::shop::ShopScreenState::default());
        app.update();
        app.world_mut().resource_mut::<Target>().id = None;
        app.insert_resource(InputMode::Shop);
        engage(&mut app, MOB);
        app.update();

        assert_eq!(rx.try_recv().unwrap(), AgentCommand::CloseShop);
        let InputMode::Menu(stack) = app.world().resource::<InputMode>() else {
            panic!("the engaged list did not open");
        };
        assert!(token_of(stack).is_some());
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
    fn typed_attack_off_does_not_submit_a_following_target_change() {
        let (mut app, mut rx) = commands_app();
        app.add_systems(
            Update,
            crate::view_native::input::dispatch_target_change_system
                .after(super::super::chat::ChatInputDispatchSet)
                .after(super::super::mouse_nav_dispatch_system),
        );
        app.update();
        open_on(&mut app, Some(MOB));
        choose(&mut app, C::Attack);
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::Engage { target_id: MOB }
        );
        accept(&mut app);
        assert!(rx.try_recv().is_err());

        key(&mut app, Key::Character("/".into()));
        key(&mut app, Key::Character("attack off".into()));
        key(&mut app, Key::Enter);

        let commands: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert_eq!(commands, [AgentCommand::Cancel]);
        app.update();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn typed_attack_picker_keeps_the_engaged_list_on_cancel() {
        let (mut app, mut rx) = attacked_app();
        accept(&mut app);
        key(&mut app, Key::Character("/".into()));
        key(&mut app, Key::Character("attack <stnpc>".into()));
        key(&mut app, Key::Enter);
        app.update();
        let InputMode::SubTarget(pick) = app.world().resource::<InputMode>() else {
            panic!("expected attack target picker");
        };
        assert_eq!(pick.candidate, Some(MOB));
        assert_eq!(
            pick.action,
            kuluu_render::input_mode::SubTargetAction::TypedAttack
        );
        let dynamic = app
            .world()
            .resource::<kuluu_render::hud::menu::DynamicMenu>();
        let page = dynamic
            .provider_projection(ROOT)
            .expect("visible Commands page");
        assert_eq!(page.rows[0].id, C::SwitchTarget.id());
        assert!(
            matches!(&*pick.return_to, InputMode::Menu(stack) if stack.commands.is_some_and(|context| context.engaged))
        );
        assert_eq!(app.world().resource::<Target>().id, Some(MOB));
        key(&mut app, Key::Escape);
        assert!(context(&app).engaged);
        assert_eq!(
            command_rows(&context(&app))[cursor(&app)].command,
            C::SwitchTarget
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn typed_attack_picker_confirms_the_cycled_enemy_once() {
        let (mut app, mut rx) = attacked_app();
        accept(&mut app);
        {
            let mut scene = mob_mut(&mut app);
            let other = scene
                .snapshot
                .entities
                .iter_mut()
                .find(|e| e.id == FAR_MOB)
                .unwrap();
            other.pos.x = 44.2;
        }
        key(&mut app, Key::Character("/".into()));
        key(&mut app, Key::Character("attack <stnpc>".into()));
        key(&mut app, Key::Enter);
        app.add_systems(
            Update,
            crate::view_native::input::dispatch_target_change_system
                .after(super::super::text_input_system),
        );
        key(&mut app, Key::Tab);
        let InputMode::SubTarget(pick) = app.world().resource::<InputMode>() else {
            panic!("expected attack target picker");
        };
        assert_eq!(pick.candidate, Some(FAR_MOB));
        assert_eq!(app.world().resource::<Target>().id, Some(MOB));
        key(&mut app, Key::Enter);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::Action {
                target_id: FAR_MOB,
                kind: ActionKind::ChangeTarget,
                ..
            })
        ));
        app.world_mut().resource_mut::<Target>().id = Some(FAR_MOB);
        engage(&mut app, FAR_MOB);
        app.update();
        assert_eq!(context(&app).target, Some(FAR_MOB));
        assert_eq!(
            command_rows(&context(&app))[cursor(&app)].command,
            C::SwitchTarget
        );
        assert!(rx.try_recv().is_err());
    }

    /// Confirming Switch Target sends one target change and gives the engaged list back on its
    /// first row, on the same enemy or another one
    /// (docs/lock-key-switch-target-menu-answer-kuluu-check-implement-d433-w201-20261227.json).
    #[test]
    fn confirming_switch_target_sends_once_and_keeps_the_list() {
        const OTHER: u32 = 11;
        for picked in [MOB, OTHER] {
            let (mut app, mut rx) = commands_app();
            app.add_systems(
                Update,
                crate::view_native::input::dispatch_target_change_system
                    .after(super::super::text_input_system),
            );
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities
                .push(super::super::sub_target_pick_tests::ent(
                    OTHER,
                    kuluu_snapshot::EntityKind::Mob,
                    3.0,
                ));
            engage(&mut app, MOB);
            open_on(&mut app, Some(MOB));
            app.update();
            while rx.try_recv().is_ok() {}
            choose(&mut app, C::SwitchTarget);
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::SubTarget(pick) = &mut *mode else {
                panic!("expected the target cursor");
            };
            pick.candidate = Some(picked);
            key(&mut app, Key::Enter);
            app.world_mut().resource_mut::<Target>().id = Some(picked);
            engage(&mut app, picked);
            app.update();
            app.update();
            let sent: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
            assert!(
                matches!(
                    sent[..],
                    [AgentCommand::Action {
                        target_id,
                        kind: ActionKind::ChangeTarget,
                        ..
                    }] if target_id == picked
                ),
                "{sent:?}"
            );
            assert_eq!(context(&app).target, Some(picked));
            assert_eq!(
                command_rows(&context(&app))[cursor(&app)].command,
                C::SwitchTarget
            );
        }
    }

    /// The server can answer after the picker has closed on its own. The list then moves to the
    /// new enemy, and the change is not sent again
    /// (docs/switch-target-camera-door-box-kuluu-check-implement-d433-w203-20261227.json).
    #[test]
    fn a_late_switch_answer_moves_the_kept_list_and_sends_nothing() {
        const OTHER: u32 = 11;
        for selection_first in [true, false] {
            let (mut app, mut rx) = commands_app();
            app.add_systems(
                Update,
                crate::view_native::input::dispatch_target_change_system
                    .after(super::super::text_input_system),
            );
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities
                .push(super::super::sub_target_pick_tests::ent(
                    OTHER,
                    kuluu_snapshot::EntityKind::Mob,
                    3.0,
                ));
            engage(&mut app, MOB);
            open_on(&mut app, Some(MOB));
            app.update();
            while rx.try_recv().is_ok() {}
            choose(&mut app, C::SwitchTarget);
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::SubTarget(pick) = &mut *mode else {
                panic!("expected the target cursor");
            };
            pick.candidate = Some(OTHER);
            key(&mut app, Key::Enter);
            app.update();
            let mut mode = app.world_mut().resource_mut::<InputMode>();
            let InputMode::SubTarget(pick) = &mut *mode else {
                panic!("the picker waits for the answer");
            };
            pick.pending_since = pick
                .pending_since
                .and_then(|since| since.checked_sub(std::time::Duration::from_secs(1)));
            for _ in 0..3 {
                app.update();
            }
            assert_eq!(context(&app).target, Some(MOB), "the list is back");

            let select = |app: &mut App| {
                app.world_mut().resource_mut::<Target>().id = Some(OTHER);
            };
            if selection_first {
                select(&mut app);
            } else {
                engage(&mut app, OTHER);
            }
            app.update();
            if selection_first {
                engage(&mut app, OTHER);
            } else {
                select(&mut app);
            }
            app.update();
            app.update();
            assert_eq!(context(&app).target, Some(OTHER));
            assert_eq!(
                command_rows(&context(&app))[cursor(&app)].command,
                C::SwitchTarget
            );
            let sent = std::iter::from_fn(|| rx.try_recv().ok()).count();
            assert_eq!(sent, 1, "selection first: {selection_first}");

            // A change the player makes afterwards is an ordinary one.
            app.world_mut().resource_mut::<Target>().id = Some(MOB);
            app.update();
            app.world_mut().resource_mut::<Target>().id = Some(OTHER);
            app.update();
            let sent = std::iter::from_fn(|| rx.try_recv().ok()).count();
            assert_eq!(sent, 2, "both later changes are sent");
        }
    }

    #[test]
    fn confirming_the_current_enemy_without_a_commands_owner_sends_once() {
        let (mut app, mut rx) = slash_app(false, true);
        accept(&mut app);
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("/attack <stnpc>")));
        key(&mut app, Key::Enter);
        let InputMode::SubTarget(pick) = app.world().resource::<InputMode>() else {
            panic!("expected attack target picker");
        };
        assert_eq!(pick.candidate, Some(MOB));
        assert!(matches!(*pick.return_to, InputMode::World));
        key(&mut app, Key::Enter);
        app.update();
        assert!(in_world(&app));
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::Action {
                target_id: MOB,
                kind: ActionKind::ChangeTarget,
                ..
            })
        ));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_typed_target_change_still_reaches_the_target_dispatcher() {
        let (mut app, mut rx) = commands_app();
        app.add_systems(
            Update,
            crate::view_native::input::dispatch_target_change_system
                .after(super::super::chat::ChatInputDispatchSet)
                .after(super::super::mouse_nav_dispatch_system),
        );
        app.world_mut().resource_mut::<Target>().id = Some(MOB);
        app.update();
        {
            let mut scene = mob_mut(&mut app);
            scene
                .snapshot
                .entities
                .iter_mut()
                .find(|entity| entity.id == PLAYER)
                .unwrap()
                .name = Some("Partner".into());
        }
        accept(&mut app);
        assert!(rx.try_recv().is_err());
        app.insert_resource(InputMode::Chat(ChatBuffer::with_prefix("/target Partner")));
        key(&mut app, Key::Enter);

        assert_eq!(app.world().resource::<Target>().id, Some(PLAYER));
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::Action {
                target_id: PLAYER,
                kind: ActionKind::ChangeTarget,
                ..
            })
        ));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn typed_current_target_attacks_open_the_engaged_list_after_acceptance() {
        for line in ["/attack on", "/attack <t>"] {
            check_typed_attack_menu(line);
        }
    }

    fn check_typed_attack_menu(line: &str) {
        let (mut app, mut rx) = slash_app(true, true);
        key(&mut app, Key::Space);
        let InputMode::Chat(buffer) = app.world().resource::<InputMode>() else {
            panic!("world chat opener");
        };
        assert_eq!(buffer.origin, kuluu_render::input_mode::ChatOrigin::World);
        key(&mut app, Key::Character(line.into()));
        key(&mut app, Key::Enter);
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::Engage { target_id: MOB }
        );
        assert!(rx.try_recv().is_err());
        assert!(in_world(&app));
        assert!(owner(&app).pending.is_some());
        app.update();
        assert!(
            owner(&app).pending.is_some(),
            "initial Idle is not a refusal receipt"
        );
        accept(&mut app);
        assert!(context(&app).engaged);
        assert_eq!(listed(&app), ENGAGED_ROWS);
        assert_eq!(listed(&app)[cursor(&app)], C::SwitchTarget);
        let token = context(&app).engaged_menu;
        assert!(token.is_some());
        key(&mut app, Key::Escape);
        assert_eq!(context(&app).engaged_menu, token);
        assert!(context(&app).engaged);
        assert!(
            rx.try_recv().is_err(),
            "acceptance and Escape must not dispatch"
        );
        // The end of the fight closes the list.
        disengage(&mut app);
        app.update();
        assert!(in_world(&app));
        assert!(owner(&app).active.is_none());
    }

    #[test]
    fn authoritative_attack_without_matching_goal_does_not_accept_pending_context() {
        let (mut app, mut rx) = slash_app(true, true);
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
        assert!(in_world(&app));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: MOB + 1,
            attack_issued: true,
        });
        app.update();
        assert!(owner(&app).pending.is_none());
        accept(&mut app);
        assert!(in_world(&app));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn other_attack_grammar_keeps_world_handoff_without_context_intent() {
        for line in ["/attack", "/attack e7"] {
            let (mut app, mut rx) = slash_app(true, true);
            let mut buffer = ChatBuffer::from_world();
            buffer.insert_text(line);
            app.insert_resource(InputMode::Chat(buffer));
            key(&mut app, Key::Enter);
            assert_eq!(
                rx.try_recv().unwrap(),
                AgentCommand::Engage { target_id: MOB }
            );
            assert!(owner(&app).pending.is_none());
            accept(&mut app);
            assert!(in_world(&app));
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn unknown_editor_origin_or_missing_owner_never_acquires_slash_context() {
        for (enabled, route, world) in [
            (true, true, false),
            (false, true, true),
            (true, false, true),
        ] {
            let (mut app, mut rx) = slash_app(enabled, route);
            submit_attack_on(&mut app, world);
            assert_eq!(
                rx.try_recv().unwrap(),
                AgentCommand::Engage { target_id: MOB }
            );
            accept(&mut app);
            assert!(in_world(&app), "{enabled} {route} {world}");
            assert!(rx.try_recv().is_err());
        }
        let (mut app, mut rx) = slash_app(true, true);
        accept(&mut app);
        assert!(in_world(&app));
        assert!(
            rx.try_recv().is_err(),
            "unsolicited status/goal cannot create an owner"
        );
    }

    #[test]
    fn refusal_and_full_or_closed_channels_never_arm_pending_context() {
        for failure in ["claimed", "full", "closed"] {
            let (mut app, mut rx) = slash_app(true, true);
            match failure {
                "claimed" => set_mob(&mut app, |mob| mob.claim_id = u32::MAX),
                "full" => {
                    let tx = &app.world().resource::<CommandTx>().0;
                    while tx.try_send(AgentCommand::Cancel).is_ok() {}
                }
                "closed" => rx.close(),
                _ => unreachable!(),
            }
            submit_attack_on(&mut app, true);
            assert!(owner(&app).pending.is_none());
            assert!(in_world(&app));
            while let Ok(command) = rx.try_recv() {
                assert_eq!(command, AgentCommand::Cancel);
            }
        }
    }

    #[test]
    fn pending_context_is_revoked_by_modal_identity_target_and_route_loss() {
        for invalidation in [
            "chat", "menu", "trade", "self", "index", "zone", "target", "entity", "route", "scene",
            "stage",
        ] {
            let (mut app, mut rx) = slash_app(true, true);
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
                "self" => mob_mut(&mut app).snapshot.self_char_id = Some(4),
                "index" => set_mob(&mut app, |mob| mob.act_index += 1),
                "zone" => mob_mut(&mut app).snapshot.zone_generation += 1,
                "target" => app.world_mut().resource_mut::<Target>().id = None,
                "entity" => mob_mut(&mut app).snapshot.entities.clear(),
                "route" => lose_route(&mut app),
                "scene" => {
                    app.world_mut().remove_resource::<SceneState>();
                }
                "stage" => mob_mut(&mut app).snapshot.stage = kuluu_snapshot::Stage::Disconnected,
                _ => unreachable!(),
            }
            if invalidation == "scene" {
                use bevy::ecs::system::RunSystemOnce;
                app.world_mut().run_system_once(finalize).unwrap();
            } else {
                app.update();
                app.update();
            }
            assert!(owner(&app).pending.is_none(), "{invalidation}");
            if invalidation != "scene" {
                accept(&mut app);
            }
            // An open general menu gives way to the engaged list on engage.
            assert_eq!(
                matches!(
                    app.world().resource::<InputMode>(),
                    InputMode::Menu(stack) if stack.commands.is_some()
                ),
                invalidation == "menu",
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
                let (mut app, mut rx) = slash_app(true, true);
                submit_attack_on(&mut app, true);
                assert_eq!(
                    rx.try_recv().unwrap(),
                    AgentCommand::Engage { target_id: MOB }
                );
                if progressed {
                    mob_mut(&mut app).snapshot.current_goal =
                        Some(kuluu_snapshot::ReactorGoal::Engaging {
                            target_id: MOB,
                            attack_issued: false,
                        });
                    app.update();
                }
                assert!(owner(&app).pending.is_some());
                mob_mut(&mut app).snapshot.current_goal = Some(goal.clone());
                app.update();
                assert!(
                    owner(&app).pending.is_none(),
                    "{goal:?} after progress={progressed}"
                );
                accept(&mut app);
                assert!(in_world(&app));
                assert!(rx.try_recv().is_err());
            }
        }
    }

    #[test]
    fn initial_none_and_idle_preserve_pending_until_matching_acceptance() {
        for goal in [None, Some(kuluu_snapshot::ReactorGoal::Idle)] {
            let (mut app, mut rx) = slash_app(true, true);
            mob_mut(&mut app).snapshot.current_goal = goal;
            submit_attack_on(&mut app, true);
            assert_eq!(
                rx.try_recv().unwrap(),
                AgentCommand::Engage { target_id: MOB }
            );
            app.update();
            assert!(owner(&app).pending.is_some());
            accept(&mut app);
            assert!(context(&app).engaged);
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn observed_matching_goal_termination_revokes_pending_without_a_timeout() {
        let (mut app, mut rx) = slash_app(true, true);
        submit_attack_on(&mut app, true);
        rx.try_recv().unwrap();
        mob_mut(&mut app).snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaging {
            target_id: MOB,
            attack_issued: false,
        });
        app.update();
        assert!(owner(&app).pending.unwrap().progressed);
        mob_mut(&mut app).snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Idle);
        app.update();
        assert!(owner(&app).pending.is_none());
        accept(&mut app);
        assert!(in_world(&app));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn intervening_unknown_editor_submission_cannot_reuse_old_pending_ownership() {
        let (mut app, mut rx) = slash_app(true, true);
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
        assert!(owner(&app).pending.is_none());
        accept(&mut app);
        assert!(in_world(&app));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn attack_from_the_list_keeps_it_and_acceptance_makes_it_the_engaged_list() {
        let (mut app, mut rx) = attacked_app();
        assert!(rx.try_recv().is_err());
        let token = context(&app)
            .engaged_menu
            .expect("a sent Attack keeps the list");
        assert!(!context(&app).engaged);
        assert_eq!(listed(&app)[cursor(&app)], C::Attack);
        app.update();
        assert_eq!(context(&app).engaged_menu, Some(token));
        mob_mut(&mut app).snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
            target_id: MOB,
            attack_issued: true,
        });
        app.update();
        assert!(!context(&app).engaged, "local goal alone cannot accept");
        {
            let mut scene = mob_mut(&mut app);
            scene.snapshot.self_server_status = ffxi_proto::decode::animation::ATTACK;
            scene.snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Engaged {
                target_id: MOB + 1,
                attack_issued: true,
            });
        }
        app.update();
        assert!(
            !context(&app).engaged,
            "a different battle target cannot accept"
        );
        accept(&mut app);
        assert_eq!(context(&app).engaged_menu, Some(token));
        assert_eq!(listed(&app), ENGAGED_ROWS);
        assert_eq!(listed(&app)[cursor(&app)], C::SwitchTarget);
        key(&mut app, Key::Escape);
        assert_eq!(context(&app).engaged_menu, Some(token));
        assert_eq!(app.world().resource::<Target>().id, Some(MOB));
        assert!(
            rx.try_recv().is_err(),
            "acceptance and Escape dispatch nothing"
        );
        key(&mut app, Key::ArrowDown);
        app.update();
        assert_eq!(
            cursor(&app),
            1,
            "acceptance must not reset the cursor every frame"
        );
    }

    /// The reference closes the Full Map and the main menu when the player
    /// engages and shows the engaged list in their place.
    #[test]
    fn engaging_closes_the_map_and_main_menu_for_the_engaged_list() {
        for open_map in [false, true] {
            let (mut app, _rx) = commands_app();
            app.world_mut().resource_mut::<Target>().id = Some(MOB);
            app.insert_resource(InputMode::Menu(MenuStack::root()));
            if open_map {
                if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
                    stack.push(MenuKind::Map);
                }
            }
            app.update();
            assert!(stack(&app).is_some(), "the menu stays open until engage");
            accept(&mut app);
            assert!(context(&app).engaged, "map={open_map}");
            assert_eq!(listed(&app), ENGAGED_ROWS);
            assert!(
                !stack(&app)
                    .unwrap()
                    .levels
                    .iter()
                    .any(|l| l.kind == MenuKind::Map),
                "the Full Map closes"
            );
            // A menu opened after the engage stays open.
            app.insert_resource(InputMode::Menu(MenuStack::root()));
            app.update();
            assert!(stack(&app).is_some());
        }
    }

    #[test]
    fn a_target_pick_from_the_kept_list_returns_to_it() {
        let (mut app, mut rx) = attacked_app();
        mob_mut(&mut app)
            .snapshot
            .entities
            .push(super::super::sub_target_pick_tests::ent(
                11,
                kuluu_snapshot::EntityKind::Mob,
                3.0,
            ));
        accept(&mut app);
        let token = context(&app).engaged_menu;
        choose(&mut app, C::SwitchTarget);
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::SubTarget(_)
        ));
        app.update();
        assert!(owner(&app).active.is_some());
        key(&mut app, Key::Escape);
        assert_eq!(context(&app).engaged_menu, token);
        key(&mut app, Key::Escape);
        assert_eq!(context(&app).engaged_menu, token, "the list is still kept");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn without_the_owner_attack_closes_the_list() {
        let (mut app, mut rx) = commands_app_with(false);
        open_on(&mut app, Some(MOB));
        choose(&mut app, C::Attack);
        assert!(in_world(&app));
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::Engage { target_id: MOB }
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn pending_escape_cancels_without_later_reopening() {
        let (mut app, mut rx) = commands_app();
        open_on(&mut app, Some(MOB));
        key(&mut app, Key::Escape);
        assert!(in_world(&app));
        assert!(rx.try_recv().is_err());
        open_on(&mut app, Some(MOB));
        choose(&mut app, C::Attack);
        assert_eq!(
            rx.try_recv().unwrap(),
            AgentCommand::Engage { target_id: MOB }
        );
        app.update();
        assert!(
            !context(&app).engaged,
            "unchanged Idle keeps the pending context"
        );
        key(&mut app, Key::Escape);
        accept(&mut app);
        assert!(in_world(&app));
        assert!(owner(&app).active.is_none());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn refused_or_failed_send_never_retains() {
        // A claimed target keeps the list open and sends nothing.
        let (mut app, mut rx) = commands_app();
        set_mob(&mut app, |mob| mob.claim_id = u32::MAX);
        open_on(&mut app, Some(MOB));
        choose(&mut app, C::Attack);
        assert_eq!(listed(&app)[cursor(&app)], C::Attack);
        assert!(context(&app).engaged_menu.is_none());
        assert!(owner(&app).active.is_none());
        assert!(rx.try_recv().is_err());
        // A command that cannot be queued closes it.
        let (mut app, mut rx) = commands_app();
        open_on(&mut app, Some(MOB));
        rx.close();
        choose(&mut app, C::Attack);
        assert!(in_world(&app));
        assert!(owner(&app).active.is_none());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn context_loss_closes_the_kept_list() {
        for cause in [
            "target",
            "entity",
            "index",
            "zone",
            "self",
            "session",
            "route",
            "capability",
            "ended",
            "chat",
        ] {
            let (mut app, mut rx) = attacked_app();
            accept(&mut app);
            let stale = stack(&app).unwrap().clone();
            match cause {
                "target" => app.world_mut().resource_mut::<Target>().id = None,
                "entity" => mob_mut(&mut app)
                    .snapshot
                    .entities
                    .retain(|entity| entity.id != MOB),
                "index" => set_mob(&mut app, |mob| mob.act_index += 1),
                "zone" => mob_mut(&mut app).snapshot.zone_generation += 1,
                "self" => mob_mut(&mut app).snapshot.self_char_id = Some(4),
                "session" => mob_mut(&mut app).snapshot.stage = kuluu_snapshot::Stage::Disconnected,
                "route" => lose_route(&mut app),
                "capability" => {
                    app.world_mut().remove_resource::<EngagedActionMenuOwner>();
                }
                "ended" => mob_mut(&mut app).snapshot.self_server_status = 0,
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
                app.insert_resource(InputMode::Menu(stale));
                app.update();
            }
            assert!(in_world(&app), "{cause}");
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn trade_overlay_revokes_ownership_without_closing_its_context() {
        let (mut app, mut rx) = attacked_app();
        accept(&mut app);
        app.insert_resource(kuluu_render::hud::trade::TradeState {
            open: true,
            ..default()
        });
        app.update();
        assert!(context(&app).engaged_menu.is_none());
        assert!(owner(&app).active.is_none());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn owned_chat_openers_use_the_full_editor_handoff_without_sending() {
        for accepted in [false, true] {
            for slash in [false, true] {
                for same_frame_text in [false, true] {
                    let (mut app, mut rx) = attacked_app();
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
                    assert!(owner(&app).active.is_none());
                    assert!(
                        rx.try_recv().is_err(),
                        "opening and editing chat must not send"
                    );
                    key(&mut app, Key::Escape);
                    if !expected.is_empty() {
                        key(&mut app, Key::Escape);
                    }
                    assert!(in_world(&app));
                    accept(&mut app);
                    assert!(in_world(&app), "chat exit must not reopen Commands");
                    assert!(rx.try_recv().is_err());
                }
            }
        }
    }

    #[test]
    fn menu_key_opens_commands_over_the_engaged_list_and_cancel_returns() {
        let (mut app, mut rx) = commands_app();
        // Bare `-` is the menu key of the compact sizes only.
        app.insert_resource(kuluu_render::keybinds::Preset::Compact1.bindings());
        open_on(&mut app, Some(MOB));
        choose(&mut app, C::Attack);
        assert!(rx.try_recv().is_ok());
        accept(&mut app);
        key(&mut app, Key::Character("-".into()));
        let kinds: Vec<_> = stack(&app)
            .expect("menu open")
            .levels
            .iter()
            .map(|level| level.kind)
            .collect();
        assert_eq!(kinds, [ROOT, MenuKind::Root]);
        assert!(owner(&app).active.is_some(), "the list stays owned");
        key(&mut app, Key::Escape);
        let stack = stack(&app).expect("the list stays open");
        assert!(at_root(stack));
        assert!(context(&app).engaged);
    }

    #[test]
    fn chat_handoff_does_not_change_unowned_or_modal_contexts() {
        for branch in ["unowned", "page", "trade"] {
            let (mut app, mut rx) = commands_app();
            open_on(&mut app, Some(MOB));
            if branch != "unowned" {
                choose(&mut app, C::Attack);
                assert!(rx.try_recv().is_ok());
            }
            match branch {
                "page" => choose(&mut app, C::Items),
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
                    matches!(*app.world().resource::<InputMode>(), InputMode::Menu(_)),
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
        assert!(!owner(&app).ready);
        app.insert_resource(InputMode::Chat(ChatBuffer::empty()));
        app.update();
        assert!(matches!(
            *app.world().resource::<InputMode>(),
            InputMode::Chat(_)
        ));
        let token = EngagedActionMenuToken(1);
        let kept = CommandsContext {
            entry: kuluu_render::input_mode::WorldCommandsEntry {
                self_id: 3,
                zone_generation: 9,
            },
            target: Some(MOB),
            target_kind: CommandsTargetKind::Mob,
            in_range: true,
            engaged: false,
            can_fish: false,
            treasure: false,
            mounted: false,
            chocobo: false,
            dig_refused: false,
            monipulator: false,
            call_for_help: false,
            conflict: None,
            engaged_menu: Some(token),
        };
        app.insert_resource(InputMode::Menu(MenuStack::commands(kept)));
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
        assert!(in_world(&app));
        assert!(owner(&app).active.is_none());
    }
}
