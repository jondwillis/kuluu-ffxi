use super::*;

pub struct MagicMenuPlugin;
pub struct AbilityMenuPlugin;
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct CatalogueSortNavigationSet;
/// Applies sort page transitions for every catalogue list. Magic and Abilities share one instance.
pub(super) fn add_sort_navigation(app: &mut App) {
    app.add_message::<CatalogueSortNavigation>();
    if app.is_plugin_added::<SortNavigationPlugin>() {
        return;
    }
    app.add_plugins(SortNavigationPlugin);
}
pub(super) struct SortNavigationPlugin;
impl Plugin for SortNavigationPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Update,
            CatalogueSortNavigationSet
                .after(NativeProviderMenuSet::Effects)
                .before(NativeProviderMenuSet::Settle),
        )
        .add_systems(
            Update,
            super::provider_menu::apply_sort_navigation
                .in_set(CatalogueSortNavigationSet)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}
impl Plugin for MagicMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>()
            .init_resource::<CatalogueModels>()
            .init_resource::<MagicState>()
            .init_resource::<crate::spell_order_store::SpellOrderStoreRes>()
            .init_resource::<MagicPublishMemo>()
            .init_resource::<CatalogueCategoryMemory>()
            .add_message::<ProviderMenuAction>()
            .add_message::<CatalogueSortRequested>();
        // The spell refusal writes command feedback; the message type must
        // exist even when the feedback presenter is omitted.
        app.add_message::<crate::view_native::command_feedback::CommandFeedbackEmitted>();
        add_sort_navigation(app);
        MenuRowMemoryPlugin::ensure(app);
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Magic, MAGIC)
            .expect("Magic requires one route owner");
        app.add_systems(
            Update,
            publish_magic
                .in_set(MenuNavigationSet::Providers)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            (magic_sort_actions, magic_actions)
                .chain()
                .in_set(NativeProviderMenuSet::Effects)
                .after(super::world_commands::WorldCommandsSet::Effects)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            publish_magic
                .in_set(CatalogueSortNavigationSet)
                .after(super::provider_menu::apply_sort_navigation)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), clear_magic);
        super::blue_spells_menu::build(app);
    }
}
impl Plugin for AbilityMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>()
            .init_resource::<CatalogueModels>()
            .init_resource::<AbilityState>()
            .init_resource::<crate::ability_order_store::AbilityOrderStoreRes>()
            .init_resource::<CatalogueCategoryMemory>()
            .add_message::<ProviderMenuAction>()
            .add_message::<CatalogueSortRequested>();
        add_sort_navigation(app);
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Abilities, ABILITIES)
            .expect("Abilities requires one route owner");
        // The battle-only refusal writes command feedback; the message type
        // must exist even when the feedback presenter is omitted.
        app.add_message::<crate::view_native::command_feedback::CommandFeedbackEmitted>();
        app.add_systems(
            Update,
            publish_abilities
                .in_set(MenuNavigationSet::Providers)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            (
                ability_sort_actions,
                ability_actions,
                mount_outcome,
                super::ability_list_request::ask_for_empty_pet_list,
            )
                .chain()
                .in_set(NativeProviderMenuSet::Effects)
                .after(super::world_commands::WorldCommandsSet::Effects)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(
            Update,
            publish_abilities
                .in_set(CatalogueSortNavigationSet)
                .after(super::provider_menu::apply_sort_navigation)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), clear_abilities);
    }
}
pub(super) fn clear_magic(
    mut providers: ResMut<MenuProviders>,
    mut models: ResMut<CatalogueModels>,
    mut state: ResMut<MagicState>,
    mut memory: ResMut<CatalogueCategoryMemory>,
    mut memo: ResMut<MagicPublishMemo>,
) {
    *memo = MagicPublishMemo::default();
    memory.focus = None;
    memory.clear_magic();
    providers.clear_route(MenuRoute::Magic);
    models.magic.clear();
    *state = MagicState::default();
}
pub(super) fn clear_abilities(
    mut providers: ResMut<MenuProviders>,
    mut models: ResMut<CatalogueModels>,
    mut state: ResMut<AbilityState>,
    mut memory: ResMut<CatalogueCategoryMemory>,
) {
    providers.clear_route(MenuRoute::Abilities);
    models.abilities.clear();
    *state = AbilityState::default();
    memory.clear_abilities();
}
