use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

/// Selects the artwork for shared menu and item-list pointers.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HudCursorArt {
    #[default]
    Owned,
    ClientDat,
}

/// Selects installed plates for compact item rows and exchange slots.
#[derive(Resource)]
pub(super) struct ClientDatSlotPlates;

/// Installs the baseline artwork selection. Disable its provider before adding a replacement.
pub struct HudArtPlugins;

impl PluginGroup for HudArtPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(OwnedVectorArtPlugin)
    }
}

/// Selects Kuluu's scalable artwork for shared pointers, item-slot plates and gil coins and the compass.
pub struct OwnedVectorArtPlugin;

impl Plugin for OwnedVectorArtPlugin {
    fn build(&self, app: &mut App) {
        assert!(
            !app.is_plugin_added::<ClientDatArtPlugin>(),
            "select only one HUD art provider"
        );
        app.world_mut().remove_resource::<ClientDatSlotPlates>();
        app.insert_resource(HudCursorArt::Owned);
    }
}

/// Selects client-install artwork for shared pointers, item-slot plates and gil coins and the compass during comparison runs.
pub struct ClientDatArtPlugin;

impl Plugin for ClientDatArtPlugin {
    fn build(&self, app: &mut App) {
        assert!(
            !app.is_plugin_added::<OwnedVectorArtPlugin>(),
            "select only one HUD art provider"
        );
        app.insert_resource(ClientDatSlotPlates)
            .insert_resource(HudCursorArt::ClientDat)
            .add_systems(
                Update,
                (
                    super::gil_panel::load_comparison_coins,
                    super::compass::update_compass_art
                        .run_if(resource_exists::<crate::ui_element_atlas::UiElementAtlas>)
                        .run_if(resource_exists::<crate::ui_element_atlas::UiElementDatRoot>)
                        .run_if(resource_exists::<Assets<Image>>),
                ),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::list_view::ListCursorPlugin;

    #[test]
    fn profiles_select_the_shared_pointer_art_independently_of_presenter_order() {
        let mut baseline = App::new();
        baseline.add_plugins((ListCursorPlugin, HudArtPlugins));
        assert!(!baseline.world().contains_resource::<ClientDatSlotPlates>());
        assert_eq!(
            *baseline.world().resource::<HudCursorArt>(),
            HudCursorArt::Owned
        );

        let mut comparison = App::new();
        comparison.add_plugins(
            HudArtPlugins
                .build()
                .disable::<OwnedVectorArtPlugin>()
                .add(ClientDatArtPlugin),
        );
        comparison.add_plugins(ListCursorPlugin);
        assert!(comparison
            .world()
            .contains_resource::<ClientDatSlotPlates>());
        assert_eq!(
            *comparison.world().resource::<HudCursorArt>(),
            HudCursorArt::ClientDat
        );

        let mut custom = App::new();
        custom.add_plugins(HudArtPlugins.build().disable::<OwnedVectorArtPlugin>());
        assert!(!custom.world().contains_resource::<HudCursorArt>());
        custom
            .insert_resource(HudCursorArt::ClientDat)
            .add_plugins(ListCursorPlugin);
        assert_eq!(
            *custom.world().resource::<HudCursorArt>(),
            HudCursorArt::ClientDat
        );
    }

    #[test]
    #[should_panic(expected = "select only one HUD art provider")]
    fn comparison_rejects_an_installed_baseline_provider() {
        App::new().add_plugins((OwnedVectorArtPlugin, ClientDatArtPlugin));
    }

    #[test]
    #[should_panic(expected = "select only one HUD art provider")]
    fn baseline_rejects_an_installed_comparison_provider() {
        App::new().add_plugins((ClientDatArtPlugin, OwnedVectorArtPlugin));
    }
}
