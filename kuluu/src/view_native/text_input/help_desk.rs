//! Help Desk supplies an entry page without acquiring a game or service command publisher.

use bevy::prelude::*;
use kuluu_render::hud::help_desk::{HelpDeskPresentationReady, HELP_DESK_ROWS};
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::SceneState;
use kuluu_snapshot::Stage;

use crate::view_native::slash_commands::{SlashCommandRegistry, HELP_DESK_COMMANDS};
use crate::view_native::AppPhase;

const OWNER: MenuProviderId = MenuProviderId("native-help-desk");

pub struct HelpDeskMenuPlugin;

impl Plugin for HelpDeskMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>()
            .init_resource::<SlashCommandRegistry>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::HelpDesk, OWNER)
            .expect("Help Desk requires one route owner");
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Help Desk", HELP_DESK_COMMANDS)
            .expect("Help Desk requires one slash command owner");
        app.add_systems(
            Update,
            publish
                .in_set(MenuNavigationSet::Providers)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

fn reset(mut providers: ResMut<MenuProviders>) {
    providers.clear_route(MenuRoute::HelpDesk);
}

pub(super) fn publish(
    data: Option<Res<super::help_desk_pages::HelpDeskData>>,
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    presenter: Option<Res<HelpDeskPresentationReady>>,
    mut providers: ResMut<MenuProviders>,
) {
    let ready = input.is_some()
        && presenter.is_some_and(|presenter| presenter.0)
        && scene.is_some_and(|scene| {
            scene.snapshot.stage == Stage::InZone
                && scene.snapshot.self_char_id.is_some_and(|id| id != 0)
        });
    if !ready {
        providers.clear_route(MenuRoute::HelpDesk);
        return;
    }
    let rows = HELP_DESK_ROWS
        .iter()
        .enumerate()
        .map(|(index, &(label, help))| MenuProviderRow {
            note: None,
            id: MenuRowId(index as u64),
            label: label.into(),
            help: help.into(),
            enabled: true,
            action: match label {
                "Back" => MenuRowAction::ClosePage,
                "Adventuring Primer" if data.as_ref().is_some_and(|d| d.primer.is_some()) => {
                    MenuRowAction::OpenPage(super::help_desk_pages::PRIMER_TOPICS)
                }
                "Help Desk" if data.as_ref().is_some_and(|d| d.has_support_list()) => {
                    MenuRowAction::OpenPage(super::help_desk_pages::SUPPORT_LIST)
                }
                "Mentor Search" => MenuRowAction::Domain(MenuActionId(
                    super::help_desk_pages::MENTOR_SEARCH_ACTION,
                )),
                "Config" if data.as_ref().is_some_and(|d| d.has_config()) => {
                    MenuRowAction::OpenPage(super::help_desk_pages::CONFIG_PAGE)
                }
                // Q&A needs the retail service; a Config without its data stays inert.
                _ => MenuRowAction::ReadOnly,
            },
        })
        .collect();
    providers
        .publish_presented(
            MenuRoute::HelpDesk,
            OWNER,
            MenuPageId::ROOT,
            MenuPageContent {
                title: "Help Desk".into(),
                rows,
                vertical: MenuVerticalPolicy::Clamp,
                presentation: MenuPresentation {
                    surface: MenuSurface::FeatureOwned,
                    retain_root_backdrop: true,
                    counter: None,
                    underlined_row: None,
                    retain_route_root: false,
                    untitled_list: false,
                    sideways: None,
                },
            },
        )
        .expect("Help Desk owns its unique entry rows");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> App {
        let mut app = App::new();
        let mut scene = SceneState::default();
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.self_char_id = Some(6);
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>();
        app.world_mut()
            .resource_mut::<NextState<AppPhase>>()
            .set(AppPhase::InGame);
        app.insert_resource(scene)
            .insert_resource(ProviderMenuInputAvailable)
            .insert_resource(HelpDeskPresentationReady(true))
            .add_plugins(HelpDeskMenuPlugin);
        app
    }

    #[test]
    fn entry_projection_preserves_focusable_dim_row_and_excludes_keyword_prompt() {
        let mut app = fixture();
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        let page = providers
            .projection(MenuRoute::HelpDesk, MenuPageId::ROOT)
            .unwrap();
        assert_eq!(page.rows.len(), 6);
        assert_eq!(page.rows[0].label, "Q&A");
        assert!(page.rows[0].enabled);
        assert_eq!(page.rows[0].action, MenuRowAction::ReadOnly);
        assert_eq!(page.rows[5].action, MenuRowAction::ClosePage);
        assert_eq!(page.vertical, MenuVerticalPolicy::Clamp);
        assert_eq!(page.presentation.surface, MenuSurface::FeatureOwned);
        for (row, (label, help)) in page.rows.iter().zip(HELP_DESK_ROWS) {
            assert_eq!((&*row.label, &*row.help), (label, help));
        }
    }

    #[test]
    fn missing_provider_and_session_boundaries_revoke_projection_and_stale_keys() {
        let mut app = fixture();
        app.update();
        let key = app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::HelpDesk, MenuPageId::ROOT)
            .unwrap()
            .key;
        app.world_mut()
            .resource_mut::<HelpDeskPresentationReady>()
            .0 = false;
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::HelpDesk, MenuPageId::ROOT)
            .is_none());
        app.world_mut()
            .resource_mut::<HelpDeskPresentationReady>()
            .0 = true;
        app.update();
        assert_ne!(
            key,
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::HelpDesk, MenuPageId::ROOT)
                .unwrap()
                .key
        );
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Disconnected;
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::HelpDesk, MenuPageId::ROOT)
            .is_none());
        app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::InZone;
        app.world_mut()
            .remove_resource::<ProviderMenuInputAvailable>();
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::HelpDesk, MenuPageId::ROOT)
            .is_none());
    }
}
