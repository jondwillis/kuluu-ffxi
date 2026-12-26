//! The merit and job point spend questions, over which the help bar hides.

use crate::hud::menu::DynamicMenu;
use crate::hud::menu_navigation::{MenuRoute, MenuSurface};
use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

/// Whether the active level of `stack` is a spend question.
pub(super) fn open(stack: &MenuStack, dynamic: &DynamicMenu) -> bool {
    stack
        .active_level()
        .is_some_and(|level| spend_question(level.kind, dynamic))
}

/// Whether `kind` is a merit or job point spend question drawn by the shared
/// Yes | No window: its Progression page is feature-owned and untitled.
fn spend_question(kind: MenuKind, dynamic: &DynamicMenu) -> bool {
    matches!(
        kind,
        MenuKind::Provided {
            route: MenuRoute::Progression,
            ..
        }
    ) && dynamic.provider_projection(kind).is_some_and(|page| {
        page.title.is_empty() && page.presentation.surface == MenuSurface::FeatureOwned
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::menu_navigation::{
        MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId, MenuProviders,
        MenuVerticalPolicy,
    };

    #[test]
    fn only_an_untitled_owner_drawn_progression_page_is_a_spend_question() {
        let asks = |route, title: &str, surface| {
            let mut providers = MenuProviders::default();
            let owner = MenuProviderId("question-test");
            providers.register(route, owner).unwrap();
            providers
                .publish_presented(
                    route,
                    owner,
                    MenuPageId::ROOT,
                    MenuPageContent {
                        title: title.into(),
                        rows: Vec::new(),
                        vertical: MenuVerticalPolicy::SideBySide,
                        presentation: MenuPresentation {
                            surface,
                            ..Default::default()
                        },
                    },
                )
                .unwrap();
            let dynamic = DynamicMenu {
                provider: providers.projection(route, MenuPageId::ROOT).cloned(),
                ..Default::default()
            };
            let kind = MenuKind::Provided {
                route,
                page: MenuPageId::ROOT,
            };
            spend_question(kind, &dynamic)
        };
        let progression = MenuRoute::Progression;
        assert!(asks(progression, "", MenuSurface::FeatureOwned));
        assert!(!asks(progression, "Categories", MenuSurface::FeatureOwned));
        assert!(!asks(progression, "", MenuSurface::Generic));
        assert!(!asks(MenuRoute::ViewHouse, "", MenuSurface::FeatureOwned));
    }
}
