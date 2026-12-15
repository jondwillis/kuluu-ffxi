use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use bevy::text::Font;

/// Selects owned or client-install artwork for HUD roles with both providers.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HudCursorArt {
    #[default]
    Owned,
    ClientDat,
}

/// Selects the source of interface lettering: owned scalable type or client-install glyph art.
///
/// A world without this resource keeps installed glyph art, so presenters assembled without
/// a provider behave as before.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HudLettering {
    #[default]
    Owned,
    ClientDat,
}

/// Run condition for systems that read client glyph bitmaps for interface lettering.
pub fn client_dat_lettering(lettering: Option<Res<HudLettering>>) -> bool {
    lettering.is_none_or(|lettering| *lettering == HudLettering::ClientDat)
}

/// Typographic roles the owned provider publishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontRole {
    Body,
    Title,
    Number,
}

/// Bundled open-licence faces by role. Licences are recorded in `assets/fonts/SOURCES.md`.
#[derive(Resource, Default, Clone, Debug)]
pub struct HudFonts {
    body: Handle<Font>,
    title: Handle<Font>,
    number: Handle<Font>,
}

impl HudFonts {
    pub fn handle(&self, role: FontRole) -> &Handle<Font> {
        match role {
            FontRole::Body => &self.body,
            FontRole::Title => &self.title,
            FontRole::Number => &self.number,
        }
    }
}

/// Owned face for a role, or `None` when the world keeps the installed lettering path.
pub fn owned_font(
    role: FontRole,
    lettering: Option<&HudLettering>,
    fonts: Option<&HudFonts>,
) -> Option<Handle<Font>> {
    if lettering != Some(&HudLettering::Owned) {
        return None;
    }
    let handle = fonts?.handle(role);
    (*handle != Handle::default()).then(|| handle.clone())
}

/// Builds a `TextFont` for a role: the owned face under `HudLettering::Owned`, the default face otherwise.
pub fn hud_text_font(
    role: FontRole,
    size: f32,
    lettering: Option<&HudLettering>,
    fonts: Option<&HudFonts>,
) -> TextFont {
    let mut font = TextFont::from_font_size(size);
    if let Some(handle) = owned_font(role, lettering, fonts) {
        font.font = bevy::text::FontSource::Handle(handle);
    }
    font
}

fn publish_fonts(mut fonts: Option<ResMut<Assets<Font>>>, mut published: ResMut<HudFonts>) {
    let Some(fonts) = fonts.as_mut() else {
        return;
    };
    if published.body != Handle::default() {
        return;
    }
    let body = fonts.add(Font::from_bytes(crate::ui_font::DEJAVU_SANS_MONO.to_vec()));
    published.number = body.clone();
    published.body = body;
    published.title = fonts.add(Font::from_bytes(super::typography::MENU_FONT.to_vec()));
}

/// Selects installed artwork for compact item slots and supported exchange controls.
#[derive(Resource)]
pub(super) struct ClientDatCellArt;

/// Installs the baseline artwork selection. Disable its provider before adding a replacement.
pub struct HudArtPlugins;

impl PluginGroup for HudArtPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>().add(OwnedVectorArtPlugin)
    }
}

/// Selects scalable pointers, compact slots, exchange controls, gil coins, compass art, and supported item badges.
pub struct OwnedVectorArtPlugin;

impl Plugin for OwnedVectorArtPlugin {
    fn build(&self, app: &mut App) {
        assert!(
            !app.is_plugin_added::<ClientDatArtPlugin>(),
            "select only one HUD art provider"
        );
        app.world_mut().remove_resource::<ClientDatCellArt>();
        app.insert_resource(HudCursorArt::Owned)
            .insert_resource(HudLettering::Owned)
            .init_resource::<HudFonts>()
            .add_systems(PreStartup, publish_fonts);
    }
}

/// Selects client-install artwork for supported HUD roles when comparing their presentation.
pub struct ClientDatArtPlugin;

impl Plugin for ClientDatArtPlugin {
    fn build(&self, app: &mut App) {
        assert!(
            !app.is_plugin_added::<OwnedVectorArtPlugin>(),
            "select only one HUD art provider"
        );
        app.insert_resource(ClientDatCellArt)
            .insert_resource(HudCursorArt::ClientDat)
            .insert_resource(HudLettering::ClientDat)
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
        assert!(!baseline.world().contains_resource::<ClientDatCellArt>());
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
        assert!(comparison.world().contains_resource::<ClientDatCellArt>());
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
    fn lettering_follows_the_selected_provider() {
        let mut baseline = App::new();
        baseline.add_plugins(HudArtPlugins);
        assert_eq!(
            *baseline.world().resource::<HudLettering>(),
            HudLettering::Owned
        );
        let mut comparison = App::new();
        comparison.add_plugins(
            HudArtPlugins
                .build()
                .disable::<OwnedVectorArtPlugin>()
                .add(ClientDatArtPlugin),
        );
        assert_eq!(
            *comparison.world().resource::<HudLettering>(),
            HudLettering::ClientDat
        );
        assert!(baseline.world().contains_resource::<HudFonts>());
        assert!(!comparison.world().contains_resource::<HudFonts>());
    }

    #[test]
    fn text_font_builder_follows_the_lettering_profile() {
        let mut app = App::new();
        app.init_resource::<Assets<Font>>()
            .add_plugins(HudArtPlugins);
        app.update();
        let fonts = app.world().resource::<HudFonts>().clone();
        let owned = hud_text_font(
            FontRole::Title,
            12.0,
            Some(&HudLettering::Owned),
            Some(&fonts),
        );
        assert_eq!(owned.font_size, TextFont::from_font_size(12.0).font_size);
        assert_eq!(
            owned.font,
            bevy::text::FontSource::Handle(fonts.handle(FontRole::Title).clone())
        );
        let dat = hud_text_font(
            FontRole::Title,
            12.0,
            Some(&HudLettering::ClientDat),
            Some(&fonts),
        );
        assert_eq!(dat.font, TextFont::default().font);
        assert_eq!(
            hud_text_font(FontRole::Body, 9.0, None, None).font,
            TextFont::default().font
        );
    }

    #[test]
    fn the_owned_provider_publishes_each_font_role() {
        let mut app = App::new();
        app.init_resource::<Assets<Font>>()
            .add_plugins(HudArtPlugins);
        app.update();
        let fonts = app.world().resource::<HudFonts>().clone();
        let faces = app.world().resource::<Assets<Font>>();
        for role in [FontRole::Body, FontRole::Title, FontRole::Number] {
            assert!(faces.get(fonts.handle(role)).is_some(), "{role:?}");
        }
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
