//! The combat Commands list. While the server has the player fighting, the
//! engaged list is the base mode: it opens when the mode falls to the world,
//! Cancel leaves it open, and it closes when the fight ends or an event, a
//! server lock, K.O. or a zone change takes the player.

use super::*;
use kuluu_render::cutscene::CutsceneMode;
use kuluu_render::hud::commands_context::{CommandsContext, CommandsTargetKind};
use kuluu_render::hud::gm_tell::GmTellQueue;
use kuluu_render::hud::menu_help_bar::MenuHelpContentSet;
use kuluu_render::hud::menu_navigation::{MenuPageId, MenuProviders, MenuRoute};
use kuluu_render::hud::world_commands::{command_rows, WorldCommand};
use kuluu_render::input_mode::{EngagedActionMenuToken, WorldCommandsEntry};

use crate::view_native::input::SubmittedSwitch;

const ROOT: MenuKind = MenuKind::Provided {
    route: MenuRoute::WorldCommands,
    page: MenuPageId::ROOT,
};

/// The Commands list, alone or with pages open over it.
fn is_commands_list(stack: &MenuStack) -> bool {
    stack.commands.is_some() && stack.levels.first().is_some_and(|level| level.kind == ROOT)
}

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
            .add_systems(Update, finalize.in_set(EngagedActionMenuSet::Finalize));
    }
}

/// The enemy that Attack was sent on from the list.
#[derive(Clone, Copy)]
struct SentAttack {
    self_id: u32,
    target_id: u32,
    target_index: u16,
    zone_generation: u64,
}

impl SentAttack {
    /// Whether the player still has that enemy selected in that zone.
    fn stands(self, scene: &SceneState, selected: Option<u32>) -> bool {
        scene.snapshot.stage == kuluu_snapshot::Stage::InZone
            && scene.snapshot.self_char_id == Some(self.self_id)
            && scene.snapshot.zone_generation == self.zone_generation
            && scene.snapshot.entities.iter().any(|entity| {
                entity.id == self.target_id
                    && entity.act_index == self.target_index
                    && entity.kind == kuluu_snapshot::EntityKind::Mob
                    && entity.is_targetable()
            })
            && selected == Some(self.target_id)
    }
}

#[derive(Clone, Copy)]
struct OwnedList {
    token: EngagedActionMenuToken,
    /// The Attack the list waits on. `None` once the list belongs to a fight.
    attack: Option<SentAttack>,
}

#[derive(Resource, Default)]
pub struct EngagedActionMenuOwner {
    next_token: u64,
    ready: bool,
    active: Option<OwnedList>,
    /// The character and zone of the current fight.
    fight: Option<WorldCommandsEntry>,
    /// The command the list was last on in the current fight. The rows are not
    /// fixed: Treasure comes and goes above Disengage.
    command: Option<WorldCommand>,
}

impl EngagedActionMenuOwner {
    fn issue_token(&mut self) -> EngagedActionMenuToken {
        self.next_token = self
            .next_token
            .checked_add(1)
            .expect("menu token exhausted");
        EngagedActionMenuToken(self.next_token)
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
            || fighting(scene)
            || context.engaged
            || context.target_kind != CommandsTargetKind::Mob
        {
            return false;
        }
        let token = self.issue_token();
        context.engaged_menu = Some(token);
        self.active = Some(OwnedList {
            token,
            attack: Some(SentAttack {
                self_id: context.entry.self_id,
                target_id: target.id,
                target_index: target.act_index,
                zone_generation: context.entry.zone_generation,
            }),
        });
        true
    }

    pub(super) fn typed_switch_menu(
        &mut self,
        scene: &SceneState,
        target_id: Option<u32>,
        can_fish: bool,
    ) -> Option<InputMode> {
        let mut context = CommandsContext::observe(&scene.snapshot, target_id, true, can_fish)?;
        if !self.ready || context.target_kind != CommandsTargetKind::Mob {
            return None;
        }
        let token = self.issue_token();
        context.engaged_menu = Some(token);
        self.active = Some(OwnedList {
            token,
            attack: None,
        });
        Some(InputMode::Menu(MenuStack::commands(context)))
    }

    /// Makes the engaged list the base mode of the fight. Whatever opened over
    /// the list only suspends it, so the list is back when the mode falls to
    /// the world, on the command it had.
    ///
    /// An open list changes only `after_input`: until then the published rows,
    /// which a key press reads, are those of the previous frame.
    fn follow_fight(
        &mut self,
        mode: &mut InputMode,
        scene: &SceneState,
        selected: Option<u32>,
        held: bool,
        after_input: bool,
    ) {
        let entry = WorldCommandsEntry {
            self_id: scene.snapshot.self_char_id.unwrap_or_default(),
            zone_generation: scene.snapshot.zone_generation,
        };
        if !held && self.fight.is_none() {
            self.fight = Some(entry);
        }
        // A fight does not go on in another zone, so a fighting status that
        // outlives the zone opens nothing there.
        if held || self.fight != Some(entry) {
            if matches!(&*mode, InputMode::Menu(stack) if is_commands_list(stack)) {
                *mode = InputMode::World;
            }
            self.active = None;
            return;
        }
        let enemy = enemy(scene, selected);
        if matches!(mode, InputMode::World) {
            let Some(context) = engaged_context(scene, enemy) else {
                return;
            };
            let mut stack = MenuStack::commands(context);
            if let Some(level) = stack.current_mut() {
                level.cursor = row_of(&context, self.command);
            }
            *mode = InputMode::Menu(stack);
        } else if !after_input {
            return;
        }
        let Some(stack) = stack_of(mode).filter(|stack| is_commands_list(stack)) else {
            return;
        };
        let (Some(context), Some(root)) = (stack.commands.as_mut(), stack.levels.first_mut())
        else {
            return;
        };
        let owned = self
            .active
            .filter(|list| context.engaged_menu == Some(list.token));
        let token = match owned {
            Some(list) => list.token,
            None => self.issue_token(),
        };
        self.active = Some(OwnedList {
            token,
            attack: None,
        });
        // The engaged list opens on Switch Target, its first row.
        let on = context
            .engaged
            .then(|| command_at(context, root.cursor))
            .flatten();
        // The list stays on its enemy while the scene does not hold one.
        if !context.engaged || enemy.is_some_and(|id| context.target != Some(id)) {
            if let Some(observed) = engaged_context(scene, enemy) {
                *context = observed;
            }
        }
        context.treasure = !scene.snapshot.treasure_pool.is_empty();
        context.engaged_menu = Some(token);
        root.cursor = row_of(context, on);
        self.command = command_at(context, root.cursor);
    }

    fn owns(&self, stack: &MenuStack) -> bool {
        self.ready
            && at_root(stack)
            && self
                .active
                .is_some_and(|list| token_of(stack) == Some(list.token))
    }

    /// The chat keys leave the kept list for the editor.
    pub(super) fn chat_handoff(
        &mut self,
        stack: &MenuStack,
        key: &Key,
        key_code: KeyCode,
        bindings: &Bindings,
    ) -> Option<InputMode> {
        if !self.owns(stack) {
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
        self.command = stack
            .commands
            .zip(stack.current())
            .and_then(|(context, level)| command_at(&context, level.cursor));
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
        if !self.owns(stack) || !bindings.matches_keycode(Action::OpenMenu, key_code) {
            return false;
        }
        stack.push(MenuKind::Root);
        true
    }

    /// Cancel does not close the list while the fight lasts.
    pub(super) fn retains_cancel(&self, stack: &MenuStack, scene: &SceneState) -> bool {
        fighting(scene) && at_root(stack) && is_commands_list(stack)
    }
}

/// The command on `row`. Call for Help reads as Disengage, the row it swaps:
/// a list opened anew has the row unswapped.
fn command_at(context: &CommandsContext, row: usize) -> Option<WorldCommand> {
    command_rows(context)
        .get(row)
        .map(|row| unswapped(row.command))
}

/// The row of `command`. A command that is gone gives the first row, so that a
/// closed Treasure row does not leave the cursor on Disengage.
fn row_of(context: &CommandsContext, command: Option<WorldCommand>) -> usize {
    command_rows(context)
        .iter()
        .position(|row| Some(unswapped(row.command)) == command)
        .unwrap_or(0)
}

fn unswapped(command: WorldCommand) -> WorldCommand {
    match command {
        WorldCommand::CallForHelp => WorldCommand::Disengage,
        command => command,
    }
}

/// The server's status byte decides a fight, whatever started it.
fn fighting(scene: &SceneState) -> bool {
    scene.snapshot.self_server_status == ffxi_proto::decode::animation::ATTACK
}

/// The enemy of the engaged list: the one the server has us fighting, else the
/// selected one, for a fight that no local goal names.
fn enemy(scene: &SceneState, selected: Option<u32>) -> Option<u32> {
    let find = |id: u32| scene.snapshot.entities.iter().find(|e| e.id == id);
    let entity = match scene.snapshot.current_goal {
        Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. }) => find(target_id),
        _ => selected
            .and_then(find)
            .filter(|e| e.kind == kuluu_snapshot::EntityKind::Mob),
    };
    entity.map(|e| e.id)
}

/// The engaged list on `enemy`. Its rows do not depend on the enemy's kind or
/// on its presence in the scene.
fn engaged_context(scene: &SceneState, enemy: Option<u32>) -> Option<CommandsContext> {
    let context = CommandsContext::observe(&scene.snapshot, enemy, true, false)?;
    Some(CommandsContext {
        target_kind: CommandsTargetKind::Mob,
        ..context
    })
}

/// Whether an event, a server lock, K.O. or a zone load has the player, so that
/// no Commands list is up.
fn player_held(scene: &SceneState, cutscene: Option<&CutsceneMode>) -> bool {
    scene.snapshot.stage != kuluu_snapshot::Stage::InZone
        || scene.snapshot.dialog.is_some()
        || scene.snapshot.self_server_locked()
        || kuluu_render::hud::death_prompt::is_dead(scene)
        || cutscene.is_some_and(CutsceneMode::holds_player)
}

/// Closes a kept list whose owner has let it go.
fn close_unowned(mode: &mut InputMode, trade_open: bool) {
    let InputMode::Menu(stack) = mode else {
        return;
    };
    if token_of(stack).is_none() {
        return;
    }
    if let Some(context) = stack.commands.as_mut() {
        context.engaged_menu = None;
    }
    if at_root(stack) && !trade_open {
        *mode = InputMode::World;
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
    cutscene: Option<Res<'w, CutsceneMode>>,
    gm_tells: Option<Res<'w, GmTellQueue>>,
}

impl Lifecycle<'_> {
    /// `after_input` is set once this frame's keys have acted on the open list.
    fn update(&mut self, after_input: bool) {
        // The kept list is a Commands list, so it needs the Commands page.
        let ready = self.providers.as_ref().is_some_and(|providers| {
            providers
                .projection(MenuRoute::WorldCommands, MenuPageId::ROOT)
                .is_some()
        }) && self.scene.is_some()
            && self.target.is_some()
            && self.mode.is_some();
        let trade_open = self.trade.as_ref().is_some_and(|trade| trade.open);
        let selected = self.target.as_ref().and_then(|target| target.id);
        let Some(mode) = self.mode.as_deref_mut() else {
            if let Some(owner) = self.owner.as_deref_mut() {
                owner.ready = false;
                owner.active = None;
            }
            return;
        };
        let Some(owner) = self.owner.as_deref_mut() else {
            close_unowned(mode, trade_open);
            return;
        };
        owner.ready = ready && !trade_open;
        let scene = self.scene.as_deref();
        if let Some(scene) = scene.filter(|scene| fighting(scene)) {
            // A GM tell window opens from the world.
            let gm_waits = matches!(mode, InputMode::World)
                && self
                    .gm_tells
                    .as_ref()
                    .is_some_and(|queue| queue.front().is_some());
            if !trade_open && !gm_waits {
                let held = !ready || player_held(scene, self.cutscene.as_deref());
                owner.follow_fight(mode, scene, selected, held, after_input);
            }
            return;
        }
        owner.fight = None;
        owner.command = None;
        let Some(list) = owner.active else {
            close_unowned(mode, trade_open);
            return;
        };
        // A page opened from the list, or a target pick, keeps the ownership.
        let open = stack_of(mode).is_some_and(|stack| token_of(stack) == Some(list.token));
        if !open || trade_open {
            if let Some(context) = stack_of(mode).and_then(|stack| stack.commands.as_mut()) {
                context.engaged_menu = None;
            }
            owner.active = None;
            return;
        }
        // An idle goal may precede acceptance or follow refusal, so it does not end the wait.
        let waits = ready
            && list
                .attack
                .zip(scene)
                .is_some_and(|(attack, scene)| attack.stands(scene, selected));
        if !waits {
            // A target pick ends on its own; its return list closes afterwards.
            if matches!(mode, InputMode::Menu(_)) {
                *mode = InputMode::World;
            }
            owner.active = None;
        }
    }
}

/// The start of a fight closes the Full Map, every general menu and the shop window,
/// as the reference does when its status turns to fighting (census: 259 general menus
/// close at engage). `reconcile` then opens the engaged list in their place. Acts once
/// per fight, so the player can open a menu again afterwards. A list the owner already
/// keeps is left alone.
fn engage_interrupt(
    mode: Option<ResMut<InputMode>>,
    scene: Option<Res<SceneState>>,
    cutscene: Option<Res<CutsceneMode>>,
    mut target: Option<ResMut<Target>>,
    mut shop: Option<ResMut<kuluu_render::hud::shop::ShopScreenState>>,
    cmd_tx: Option<Res<CommandTx>>,
    mut was_engaged: Local<bool>,
) {
    let (Some(mode), Some(scene)) = (mode, scene) else {
        return;
    };
    let engaged = fighting(&scene);
    let rising = engaged && !*was_engaged;
    *was_engaged = engaged;
    if !rising || player_held(&scene, cutscene.as_deref()) {
        return;
    }
    let mode = mode.into_inner();
    if matches!(&*mode, InputMode::Menu(stack) if token_of(stack).is_none()) {
        *mode = InputMode::World;
    } else if matches!(mode, InputMode::Shop) {
        let (Some(shop), Some(cmd_tx)) = (shop.as_deref_mut(), cmd_tx.as_deref()) else {
            return;
        };
        super::shop::close_shop(cmd_tx, mode, shop);
        if matches!(mode, InputMode::Shop) {
            return;
        }
    } else {
        return;
    }
    // The shop releases the selection, and a fight that began with it released ended at
    // once in a live check. The reference keeps the mob selected.
    if let (Some(target), Some(kuluu_snapshot::ReactorGoal::Engaged { target_id, .. })) =
        (target.as_mut(), &scene.snapshot.current_goal)
    {
        if target.id != Some(*target_id) {
            target.id = Some(*target_id);
        }
    }
}

fn reconcile(mut lifecycle: Lifecycle) {
    lifecycle.update(false);
}

fn finalize(mut lifecycle: Lifecycle) {
    lifecycle.update(true);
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

    fn submit(app: &mut App, line: &str) {
        let mut buffer = ChatBuffer::from_world();
        buffer.insert_text(line);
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
        app.update();
        assert!(in_world(&app), "a sent Attack alone opens nothing");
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

    /// The server's status alone opens the list; the goal only names its enemy.
    #[test]
    fn a_fight_the_server_started_opens_the_list_without_a_local_goal() {
        for selected in [Some(MOB), None] {
            let (mut app, mut rx) = commands_app();
            app.world_mut().resource_mut::<Target>().id = selected;
            app.update();
            mob_mut(&mut app).snapshot.self_server_status = ffxi_proto::decode::animation::ATTACK;
            app.update();
            assert_eq!(listed(&app), ENGAGED_ROWS);
            assert_eq!(context(&app).target, selected);
            let token = context(&app).engaged_menu;
            engage(&mut app, FAR_MOB);
            app.update();
            assert_eq!(context(&app).target, Some(FAR_MOB));
            assert_eq!(context(&app).engaged_menu, token);
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn every_attack_line_opens_the_engaged_list_after_acceptance() {
        for line in ["/attack", "/attack e7", "/attack on"] {
            let (mut app, mut rx) = slash_app(true, true);
            submit(&mut app, line);
            assert_eq!(
                rx.try_recv().unwrap(),
                AgentCommand::Engage { target_id: MOB }
            );
            assert!(in_world(&app), "{line}");
            accept(&mut app);
            assert_eq!(listed(&app), ENGAGED_ROWS, "{line}");
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn a_fight_opens_no_list_without_the_owner_or_the_commands_page() {
        for (enabled, route, opens) in [
            (true, true, true),
            (false, true, false),
            (true, false, false),
        ] {
            let (mut app, mut rx) = slash_app(enabled, route);
            submit(&mut app, "/attack on");
            assert_eq!(
                rx.try_recv().unwrap(),
                AgentCommand::Engage { target_id: MOB }
            );
            accept(&mut app);
            assert_eq!(!in_world(&app), opens, "{enabled} {route}");
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn a_refused_or_failed_attack_line_opens_no_list() {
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
            submit(&mut app, "/attack on");
            assert!(in_world(&app));
            while let Ok(command) = rx.try_recv() {
                assert_eq!(command, AgentCommand::Cancel);
            }
        }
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
                target_id: FAR_MOB,
                attack_issued: true,
            });
        }
        app.update();
        assert!(context(&app).engaged);
        assert_eq!(context(&app).target, Some(FAR_MOB));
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
    fn escape_closes_the_waiting_list_and_the_accepted_fight_opens_it_again() {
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
        assert!(!context(&app).engaged, "an idle goal keeps the list");
        key(&mut app, Key::Escape);
        assert!(in_world(&app));
        assert!(owner(&app).active.is_none());
        accept(&mut app);
        assert_eq!(listed(&app), ENGAGED_ROWS);
        assert_kept_by_cancel(&mut app);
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

    /// Cancel leaves the engaged list open on its row.
    fn assert_kept_by_cancel(app: &mut App) {
        let row = cursor(app);
        key(app, Key::Escape);
        assert!(at_root(stack(app).expect("the list stays open")));
        assert!(context(app).engaged);
        assert_eq!(cursor(app), row);
    }

    #[test]
    fn the_end_of_the_fight_or_of_its_place_closes_the_list() {
        for cause in ["zone", "self", "session", "route", "capability", "ended"] {
            let (mut app, mut rx) = attacked_app();
            accept(&mut app);
            match cause {
                "zone" => mob_mut(&mut app).snapshot.zone_generation += 1,
                "self" => mob_mut(&mut app).snapshot.self_char_id = Some(4),
                "session" => mob_mut(&mut app).snapshot.stage = kuluu_snapshot::Stage::Disconnected,
                "route" => lose_route(&mut app),
                "capability" => {
                    app.world_mut().remove_resource::<EngagedActionMenuOwner>();
                }
                "ended" => mob_mut(&mut app).snapshot.self_server_status = 0,
                _ => unreachable!(),
            }
            for _ in 0..3 {
                app.update();
                assert!(in_world(&app), "{cause}");
            }
            assert!(rx.try_recv().is_err());
        }
    }

    /// Losing the selection or the enemy does not close the list while the
    /// server has the player fighting, and neither moves it off its enemy.
    #[test]
    fn a_changed_selection_or_enemy_keeps_the_list_open() {
        for cause in ["cleared", "player", "entity", "index", "dead"] {
            let (mut app, mut rx) = attacked_app();
            accept(&mut app);
            let token = context(&app).engaged_menu;
            match cause {
                "cleared" => app.world_mut().resource_mut::<Target>().id = None,
                "player" => app.world_mut().resource_mut::<Target>().id = Some(PLAYER),
                "entity" => mob_mut(&mut app)
                    .snapshot
                    .entities
                    .retain(|entity| entity.id != MOB),
                "index" => set_mob(&mut app, |mob| mob.act_index += 1),
                "dead" => set_mob(&mut app, |mob| mob.hp_pct = Some(0)),
                _ => unreachable!(),
            }
            for _ in 0..3 {
                app.update();
                assert_eq!(listed(&app), ENGAGED_ROWS, "{cause}");
                assert_eq!(context(&app).engaged_menu, token, "{cause}");
                assert_eq!(context(&app).target, Some(MOB), "{cause}");
            }
            assert_kept_by_cancel(&mut app);
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn a_page_cursor_or_window_that_ends_in_the_world_gives_the_list_back_on_its_row() {
        let (mut app, mut rx) = attacked_app();
        accept(&mut app);
        key(&mut app, Key::ArrowDown);
        key(&mut app, Key::ArrowDown);
        app.update();
        assert_eq!(listed(&app)[cursor(&app)], C::Abilities);
        let to_world = kuluu_render::input_mode::SubTargetState::open(
            kuluu_render::input_mode::SubTargetAction::Spell(1),
            0,
            InputMode::World,
        );
        for over in [
            InputMode::SubTarget(to_world),
            InputMode::Menu(MenuStack::root()),
            InputMode::Check,
            InputMode::PassiveCursor(kuluu_render::input_mode::PassiveCursorState::fresh_chat()),
        ] {
            app.insert_resource(over);
            app.update();
            assert!(
                stack(&app).is_none_or(|stack| !is_commands_list(stack)),
                "the rule takes no mode from an open window"
            );
            app.insert_resource(InputMode::World);
            app.update();
            assert_eq!(listed(&app), ENGAGED_ROWS);
            assert_eq!(listed(&app)[cursor(&app)], C::Abilities);
            assert_kept_by_cancel(&mut app);
        }
        assert!(rx.try_recv().is_err());
    }

    fn set_pool(app: &mut App, items: usize) {
        mob_mut(app).snapshot.treasure_pool = vec![Default::default(); items];
    }

    fn put_cursor_on(app: &mut App, command: C) {
        let at = listed(app).iter().position(|row| *row == command).unwrap();
        let mut mode = app.world_mut().resource_mut::<InputMode>();
        let InputMode::Menu(stack) = &mut *mode else {
            panic!("the list is open");
        };
        stack.levels[0].cursor = at;
    }

    /// Treasure stands above Disengage, so a row number alone would move Enter from Check to
    /// Disengage when loot drops.
    #[test]
    fn loot_and_a_retarget_leave_the_cursor_on_its_command() {
        let (mut app, mut rx) = attacked_app();
        accept(&mut app);
        put_cursor_on(&mut app, C::Check);
        set_pool(&mut app, 1);
        engage(&mut app, FAR_MOB);
        app.update();
        assert!(listed(&app).contains(&C::Treasure));
        assert_eq!(context(&app).target, Some(FAR_MOB));
        assert_eq!(listed(&app)[cursor(&app)], C::Check);

        // The same across a chat line.
        put_cursor_on(&mut app, C::Disengage);
        key(&mut app, Key::Space);
        set_pool(&mut app, 0);
        key(&mut app, Key::Escape);
        app.update();
        assert_eq!(listed(&app), ENGAGED_ROWS);
        assert_eq!(listed(&app)[cursor(&app)], C::Disengage);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn the_treasure_row_follows_the_pool_during_a_fight() {
        let (mut app, mut rx) = attacked_app();
        accept(&mut app);
        put_cursor_on(&mut app, C::Items);
        set_pool(&mut app, 1);
        app.update();
        assert_eq!(listed(&app)[5], C::Treasure);
        assert_eq!(listed(&app)[cursor(&app)], C::Items);

        // A row that goes away does not leave its place to Disengage.
        put_cursor_on(&mut app, C::Treasure);
        set_pool(&mut app, 0);
        app.update();
        assert_eq!(listed(&app), ENGAGED_ROWS);
        assert_eq!(listed(&app)[cursor(&app)], C::SwitchTarget);
        assert!(rx.try_recv().is_err());
    }

    /// The rows that Enter reads in a frame are the published ones, so a pool that empties in the
    /// same frame does not turn Enter on Check into Disengage.
    #[test]
    fn enter_in_the_frame_of_a_row_change_does_not_end_the_fight() {
        let (mut app, mut rx) = attacked_app();
        accept(&mut app);
        set_pool(&mut app, 1);
        app.update();
        put_cursor_on(&mut app, C::Check);
        set_pool(&mut app, 0);
        key(&mut app, Key::Enter);
        app.update();
        while let Ok(command) = rx.try_recv() {
            assert_ne!(command, AgentCommand::Cancel);
        }
        assert_eq!(listed(&app)[cursor(&app)], C::Check);
    }

    #[test]
    fn an_item_used_on_oneself_keeps_the_enemy_and_the_list() {
        const POTION: u16 = 4112;
        let (mut app, mut rx) = attacked_app();
        app.init_resource::<crate::view_native::slash_commands::ItemSubmissionBoundary>();
        accept(&mut app);
        choose(&mut app, C::Items);
        assert_eq!(
            stack(&app).unwrap().current().unwrap().kind,
            MenuKind::UsableItems
        );
        app.world_mut()
            .resource_mut::<kuluu_render::hud::menu::DynamicMenu>()
            .rows = vec![kuluu_render::hud::menu::DynamicMenuRow {
            label: "Potion".into(),
            action: kuluu_render::hud::menu::DynamicMenuAction::UseItem {
                container: 0,
                index: 5,
                item_no: POTION,
            },
        }];
        key(&mut app, Key::Enter);
        let InputMode::SubTarget(pick) = app.world().resource::<InputMode>() else {
            panic!("the item opens its target step");
        };
        assert_eq!(pick.candidate, Some(SELF));
        key(&mut app, Key::Enter);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::UseItem {
                item_no,
                target_id: SELF,
                ..
            }) if item_no == u32::from(POTION)
        ));
        assert_eq!(app.world().resource::<Target>().id, Some(MOB));
        while !at_root(stack(&app).expect("a list of the fight stays open")) {
            key(&mut app, Key::Escape);
        }
        assert_eq!(listed(&app)[cursor(&app)], C::Items);
        assert_eq!(context(&app).target, Some(MOB));
        assert_kept_by_cancel(&mut app);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn the_window_key_moves_the_keys_to_the_log_and_cancel_returns_to_the_list() {
        for over_main_menu in [false, true] {
            let (mut app, mut rx) = attacked_app();
            accept(&mut app);
            if over_main_menu {
                let mut mode = app.world_mut().resource_mut::<InputMode>();
                let InputMode::Menu(stack) = &mut *mode else {
                    panic!("the list is open");
                };
                stack.push(MenuKind::Root);
            }
            let levels = stack(&app).unwrap().levels.len();
            key(&mut app, Key::Character("f".into()));
            assert!(app
                .world()
                .resource::<InputMode>()
                .passive_cursor()
                .is_some());
            assert_eq!(stack(&app).unwrap().levels.len(), levels, "the list stays");
            key(&mut app, Key::Escape);
            assert!(stack(&app).unwrap().log_focus.is_none());
            assert_eq!(stack(&app).unwrap().levels.len(), levels);
            if !over_main_menu {
                assert_kept_by_cancel(&mut app);
            }
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn the_window_key_reaches_the_status_icons_and_then_the_list_again() {
        let (mut app, _rx) = attacked_app();
        accept(&mut app);
        mob_mut(&mut app).snapshot.status_icons = vec![40];
        let on_icons = |app: &App| {
            matches!(
                app.world().resource::<InputMode>(),
                InputMode::PassiveCursor(state)
                    if state.focus == kuluu_render::input_mode::PassiveCursorFocus::StatusIcons
            )
        };
        // A split log takes one press for each of its windows.
        for _ in 0..3 {
            if !on_icons(&app) {
                key(&mut app, Key::Character("f".into()));
            }
        }
        assert!(on_icons(&app));
        key(&mut app, Key::Character("f".into()));
        assert_eq!(listed(&app), ENGAGED_ROWS);
        assert_kept_by_cancel(&mut app);
    }

    #[test]
    fn check_and_disengage_leave_the_list_open_until_the_fight_ends() {
        let (mut app, mut rx) = attacked_app();
        accept(&mut app);
        choose(&mut app, C::Check);
        key(&mut app, Key::Enter);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::CheckTarget { target_id: MOB, .. })
        ));
        assert_eq!(listed(&app)[cursor(&app)], C::Check);
        choose(&mut app, C::Disengage);
        assert_eq!(rx.try_recv().unwrap(), AgentCommand::Cancel);
        mob_mut(&mut app).snapshot.current_goal = Some(kuluu_snapshot::ReactorGoal::Idle);
        app.update();
        assert_eq!(listed(&app), ENGAGED_ROWS);
        disengage(&mut app);
        app.update();
        assert!(in_world(&app));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_commands_list_without_a_token_becomes_the_engaged_list_in_a_fight() {
        let (mut app, mut rx) = attacked_app();
        accept(&mut app);
        let mut opened = context(&app);
        opened.engaged_menu = None;
        app.insert_resource(InputMode::Menu(MenuStack::commands(opened)));
        app.update();
        assert!(context(&app).engaged_menu.is_some());
        assert_kept_by_cancel(&mut app);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn an_event_or_a_server_lock_closes_the_list_and_its_end_opens_it() {
        let locks: [(&str, fn(&mut App, bool)); 4] = [
            ("event", |app, on| {
                app.world_mut().resource_mut::<CutsceneMode>().active = on;
            }),
            ("dialog", |app, on| {
                mob_mut(app).snapshot.dialog = on.then(Default::default);
            }),
            ("frozen", |app, on| mob_mut(app).snapshot.self_frozen = on),
            ("charmed", |app, on| mob_mut(app).snapshot.self_charmed = on),
        ];
        for (name, lock) in locks {
            let (mut app, mut rx) = attacked_app();
            accept(&mut app);
            lock(&mut app, true);
            for _ in 0..3 {
                app.update();
                assert!(in_world(&app), "{name}");
            }
            lock(&mut app, false);
            app.update();
            assert_eq!(listed(&app), ENGAGED_ROWS, "{name}");
            assert_kept_by_cancel(&mut app);
            assert!(rx.try_recv().is_err());
        }
    }

    #[test]
    fn a_fight_that_starts_in_an_event_opens_the_list_after_it() {
        let (mut app, _rx) = commands_app();
        app.world_mut().resource_mut::<CutsceneMode>().active = true;
        accept(&mut app);
        assert!(in_world(&app));
        app.world_mut().resource_mut::<CutsceneMode>().active = false;
        app.update();
        assert_eq!(listed(&app), ENGAGED_ROWS);
    }

    #[test]
    fn a_knocked_out_player_has_no_engaged_list() {
        let (mut app, _rx) = attacked_app();
        accept(&mut app);
        let mut me = super::super::sub_target_pick_tests::party_member(SELF);
        me.hp_pct = 0;
        mob_mut(&mut app).snapshot.party = vec![me];
        for _ in 0..2 {
            app.update();
            assert!(in_world(&app));
        }
    }

    #[test]
    fn an_open_trade_leaves_the_engaged_list_open_and_kept() {
        let (mut app, mut rx) = attacked_app();
        accept(&mut app);
        for open in [true, false] {
            app.insert_resource(kuluu_render::hud::trade::TradeState { open, ..default() });
            app.update();
            assert!(context(&app).engaged_menu.is_some());
            assert_kept_by_cancel(&mut app);
        }
        // The trade owns the mode until it closes.
        app.insert_resource(kuluu_render::hud::trade::TradeState {
            open: true,
            ..default()
        });
        app.insert_resource(InputMode::Trade);
        app.update();
        app.insert_resource(InputMode::World);
        app.update();
        assert!(in_world(&app));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn owned_chat_openers_use_the_full_editor_handoff_and_a_fight_returns_to_the_list() {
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
                    app.update();
                    assert_eq!(!in_world(&app), accepted);
                    accept(&mut app);
                    assert_eq!(listed(&app), ENGAGED_ROWS);
                    assert_kept_by_cancel(&mut app);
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
            .active = Some(OwnedList {
            token,
            attack: Some(SentAttack {
                self_id: 3,
                target_id: MOB,
                target_index: 48,
                zone_generation: 9,
            }),
        });
        app.update();
        assert!(in_world(&app));
        assert!(owner(&app).active.is_none());
    }
}
