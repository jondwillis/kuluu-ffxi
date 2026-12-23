//! The Besieged, Campaign and Colonization pages of Region Info.
//!
//! The observed reference pages are recorded in
//! `docs/slash-command-november-followup-observations.json` under
//! `region_maps`. Each page opens on its expansion map with its titled help
//! line and its panels. This slice draws the data-pending state: panel
//! labels without values. A value that has not been received stays absent;
//! it is never shown as zero. Markers, the map cursor and received data are
//! not drawn yet.
//!
//! The map geography is game content. The panels are Kuluu-drawn.

use std::sync::Arc;

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use ffxi_dat::DatRoot;
use kuluu_snapshot::{CampaignInfluence, SceneSnapshot};

use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::ui_element_atlas::UiElementDatRoot;

use super::conquest_cursor::{MapView, MAP_SIDE};
use super::conquest_map::{load_map_image, ConquestMapLocations};
use super::conquest_presenter::{map_panel_frame, panel_text, place_map, points_box_frame};
use super::layout::{HudPlace, HudRegion};
use super::menu_navigation::{MenuNavigationSet, MenuPageId, MenuRoute};
use super::style::{Length, MAP_BACKDROP_ALPHA, MAP_IMAGE_ALPHA};
use super::{chrome, style};

const POINTS_LABEL_SIZE: Length = Length::points(10.0);

/// One of the three expansion maps that Region Info opens besides Conquest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RegionMap {
    Besieged,
    Campaign,
    Colonization,
}

impl RegionMap {
    /// The selector order after Conquest.
    pub const ALL: [Self; 3] = [Self::Besieged, Self::Campaign, Self::Colonization];

    pub const fn page(self) -> MenuPageId {
        match self {
            Self::Besieged => MenuPageId(2),
            Self::Campaign => MenuPageId(3),
            Self::Colonization => MenuPageId(4),
        }
    }

    pub fn from_page(page: MenuPageId) -> Option<Self> {
        Self::ALL.into_iter().find(|map| map.page() == page)
    }

    /// The selector row label, which is also the page title.
    pub const fn title(self) -> &'static str {
        match self {
            Self::Besieged => "Besieged",
            Self::Campaign => "Campaign",
            Self::Colonization => "Colonization",
        }
    }

    /// The help line while the page has no received data. The reference
    /// showed it only on Campaign; Besieged and Colonization had none.
    pub const fn pending_help(self) -> &'static str {
        match self {
            Self::Campaign => "Now obtaining information from server.",
            Self::Besieged | Self::Colonization => "",
        }
    }

    /// The install file and texture name of the map geography.
    const fn texture(self) -> (u32, &'static str) {
        match self {
            Self::Besieged => (53416, "menumap m_ex3_rg"),
            Self::Campaign => (53443, "menumap m_ex4_rg"),
            Self::Colonization => (53569, "menumap m_ex5_rg"),
        }
    }

    /// Headings of the context panel at the upper right.
    fn panel_headings(self) -> &'static [&'static str] {
        match self {
            Self::Besieged => &["Orders:", "Battle Status:"],
            Self::Campaign | Self::Colonization => &[],
        }
    }

    /// The label of the points box at the lower right.
    const fn points_label(self) -> Option<&'static str> {
        match self {
            Self::Besieged => Some("Imperial Standing"),
            Self::Colonization => Some("Bayld"),
            Self::Campaign => None,
        }
    }
}

/// Present while the region map presenter is selected. The Region Info
/// provider enables the three map rows only when it is present.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionMapsPresentationReady;

/// Loads each map texture once per install.
#[derive(Resource, Default)]
pub struct RegionMapContent {
    source: Option<Arc<DatRoot>>,
    images: Vec<(RegionMap, Option<Handle<Image>>)>,
}

impl RegionMapContent {
    pub fn image(
        &mut self,
        map: RegionMap,
        root: Option<&Arc<DatRoot>>,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        let same_source = match (&self.source, root) {
            (Some(old), Some(new)) => Arc::ptr_eq(old, new),
            (None, None) => true,
            _ => false,
        };
        if !same_source {
            self.source = root.cloned();
            self.images.clear();
        }
        let root = root?;
        if let Some((_, image)) = self.images.iter().find(|(entry, _)| *entry == map) {
            return image.clone();
        }
        let (file, name) = map.texture();
        let image = load_map_image(root, file, name, images);
        self.images.push((map, image.clone()));
        image
    }
}

/// A Region Info request (c2s 0x05A) went out.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RegionInfoRequested;

/// The Campaign data a map view may show. A request empties the view until a
/// region table completes after it, as the reference does
/// (docs/campaign-research-20261202.md, F2).
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct CampaignView {
    cleared_at: Option<u64>,
}

impl CampaignView {
    pub fn data<'a>(&self, snapshot: &'a SceneSnapshot) -> Option<&'a CampaignInfluence> {
        snapshot.campaign.as_ref().filter(|campaign| {
            self.cleared_at
                .is_none_or(|cleared| campaign.refresh > cleared)
        })
    }
}

fn clear_campaign_view(
    mut requests: MessageReader<RegionInfoRequested>,
    scene: Option<Res<SceneState>>,
    mut view: ResMut<CampaignView>,
) {
    if requests.read().count() == 0 {
        return;
    }
    let held = scene
        .as_deref()
        .and_then(|scene| scene.snapshot.campaign.as_ref())
        .map_or(0, |campaign| campaign.refresh);
    view.cleared_at = Some(held);
}

#[derive(Clone, PartialEq)]
struct SurfaceKey {
    map: RegionMap,
    image: Option<Handle<Image>>,
    /// The value in the Besieged points box; None until s2c 0x05E carries the
    /// block.
    imperial_standing: Option<u32>,
}

#[derive(Component)]
struct Surface(SurfaceKey);

pub struct RegionMapsPresentationPlugin;

impl Plugin for RegionMapsPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(RegionMapsPresentationReady)
            .init_resource::<RegionMapContent>()
            .init_resource::<CampaignView>()
            .add_message::<RegionInfoRequested>()
            .add_systems(
                Update,
                (clear_campaign_view, sync_surface)
                    .chain()
                    .after(MenuNavigationSet::Presentation)
                    .before(chrome::apply_panel_chrome),
            );
    }
}

/// One of the three expansion map pages is on top of the menu stack.
pub fn page_open(mode: &InputMode) -> bool {
    open_map(mode).is_some()
}

fn open_map(mode: &InputMode) -> Option<RegionMap> {
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    match stack.current()?.kind {
        MenuKind::Provided {
            route: MenuRoute::RegionInfo,
            page,
        } => RegionMap::from_page(page),
        _ => None,
    }
}

fn sync_surface(
    mut commands: Commands,
    mode: Option<Res<InputMode>>,
    source: Option<Res<UiElementDatRoot>>,
    mut content: ResMut<RegionMapContent>,
    images: Option<ResMut<Assets<Image>>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    scene: Option<Res<SceneState>>,
    surfaces: Query<(Entity, &Surface)>,
) {
    let despawn_all = |commands: &mut Commands| {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
    };
    let Some(map) = mode.as_deref().and_then(open_map) else {
        despawn_all(&mut commands);
        return;
    };
    let root = source.as_ref().and_then(|source| source.0.clone());
    let image = images.and_then(|mut images| content.image(map, root.as_ref(), &mut images));
    let imperial_standing = scene
        .as_deref()
        .filter(|_| map == RegionMap::Besieged)
        .and_then(|scene| scene.snapshot.conquest_world.as_ref()?.besieged)
        .map(|besieged| besieged.imperial_standing);
    let key = SurfaceKey {
        map,
        image,
        imperial_standing,
    };
    if !surfaces.is_empty() && surfaces.iter().all(|(_, surface)| surface.0 == key) {
        return;
    }
    despawn_all(&mut commands);
    let aspect = windows
        .single()
        .ok()
        .filter(|window| window.height() > 0.0)
        .map_or(16.0 / 9.0, |window| window.width() / window.height());
    spawn_map(&mut commands, &key, aspect);
    spawn_context_panel(&mut commands, &key);
    spawn_points(&mut commands, &key);
}

/// The map scrolled to its middle, over the Map screen's scrim and with its
/// image alpha, so the page covers the scene and the world HUD as the Map
/// screen does. Marker data would choose the opening point; without it the
/// page opens where the Conquest map opens without a current zone marker.
fn spawn_map(commands: &mut Commands, key: &SurfaceKey, aspect: f32) {
    let root = commands
        .spawn((
            InGameEntity,
            Surface(key.clone()),
            HudPlace::at(HudRegion::Window),
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
            ZIndex(style::WINDOW_Z - 2),
        ))
        .with_child((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            BackgroundColor(Color::BLACK.with_alpha(MAP_BACKDROP_ALPHA)),
        ))
        .id();
    let Some(image) = key.image.clone() else {
        return;
    };
    let view = MapView::open(&ConquestMapLocations::default(), None, aspect);
    let mut node = Node {
        position_type: PositionType::Absolute,
        width: Val::Vh(MAP_SIDE * 100.0),
        height: Val::Vh(MAP_SIDE * 100.0),
        ..default()
    };
    place_map(&mut node, &view);
    commands.entity(root).with_child((
        ImageNode {
            image,
            image_mode: NodeImageMode::Stretch,
            color: Color::WHITE.with_alpha(MAP_IMAGE_ALPHA),
            ..default()
        },
        node,
    ));
}

fn spawn_context_panel(commands: &mut Commands, key: &SurfaceKey) {
    let headings = key.map.panel_headings();
    if headings.is_empty() {
        return;
    }
    commands
        .spawn((
            Surface(key.clone()),
            map_panel_frame(HudPlace::at(HudRegion::RightMenus)),
        ))
        .with_children(|panel| {
            for heading in headings {
                panel.spawn(panel_text(*heading, style::theme::TITLE, Node::default()));
            }
        });
}

fn spawn_points(commands: &mut Commands, key: &SurfaceKey) {
    let Some(label) = key.map.points_label() else {
        return;
    };
    // The reference opens the Imperial Standing box only once data arrived.
    if key.map == RegionMap::Besieged && key.imperial_standing.is_none() {
        return;
    }
    commands
        .spawn((Surface(key.clone()), points_box_frame()))
        .with_children(|panel| {
            // One size below the panel text keeps "Imperial Standing" on one
            // line inside the party-width column, as on the reference.
            panel
                .spawn(panel_text(label, style::theme::TITLE, Node::default()))
                .insert(style::text_font(POINTS_LABEL_SIZE));
            if let Some(value) = key.imperial_standing {
                panel.spawn(panel_text(
                    value.to_string(),
                    style::theme::TEXT,
                    Node {
                        align_self: AlignSelf::End,
                        ..default()
                    },
                ));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;
    use kuluu_snapshot::{BesiegedInfo, ConquestControl, ConquestWorld};

    fn page(page: MenuPageId) -> InputMode {
        InputMode::Menu(MenuStack::direct(MenuKind::Provided {
            route: MenuRoute::RegionInfo,
            page,
        }))
    }

    fn texts(app: &mut App) -> Vec<String> {
        app.world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.clone())
            .collect()
    }

    fn surfaces(app: &mut App) -> usize {
        app.world_mut()
            .query::<&Surface>()
            .iter(app.world())
            .count()
    }

    #[test]
    fn pages_are_distinct_from_conquest_and_the_selector() {
        use super::super::conquest_map::CONQUEST_PAGE;
        assert_eq!(RegionMap::from_page(CONQUEST_PAGE), None);
        assert_eq!(RegionMap::from_page(MenuPageId::ROOT), None);
        for map in RegionMap::ALL {
            assert_eq!(RegionMap::from_page(map.page()), Some(map));
            assert_eq!(open_map(&page(map.page())), Some(map));
            // The chat log hides under each page.
            assert!(page_open(&page(map.page())));
        }
        assert!(!page_open(&page(MenuPageId::ROOT)));
        // The Map screen leaves the log to its idle hide.
        let mut map_screen = MenuStack::root();
        map_screen.push(MenuKind::Map);
        assert!(!page_open(&InputMode::Menu(map_screen)));
        assert_eq!(open_map(&page(CONQUEST_PAGE)), None);
        assert_eq!(open_map(&InputMode::World), None);
    }

    #[test]
    fn each_page_shows_its_labels_without_values_until_data_arrives() {
        let mut app = App::new();
        app.insert_resource(page(RegionMap::Besieged.page()))
            .add_plugins(RegionMapsPresentationPlugin);
        app.update();
        let mut shown = texts(&mut app);
        shown.sort();
        assert_eq!(shown, ["Battle Status:", "Orders:"]);
        // The map layer and the context panel.
        assert_eq!(surfaces(&mut app), 2);
        app.update();
        assert_eq!(surfaces(&mut app), 2);

        app.insert_resource(page(RegionMap::Campaign.page()));
        app.update();
        assert!(texts(&mut app).is_empty());
        assert_eq!(surfaces(&mut app), 1);

        app.insert_resource(page(RegionMap::Colonization.page()));
        app.update();
        assert_eq!(texts(&mut app), ["Bayld"]);
        assert_eq!(surfaces(&mut app), 2);

        app.insert_resource(InputMode::World);
        app.update();
        assert_eq!(surfaces(&mut app), 0);
    }

    #[test]
    fn the_imperial_standing_box_opens_with_the_besieged_block() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin)
            .init_resource::<SceneState>()
            .insert_resource(page(RegionMap::Besieged.page()));
        app.update();
        assert!(!texts(&mut app).contains(&"Imperial Standing".into()));

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .conquest_world = Some(ConquestWorld {
            ranks: [1; 3],
            controls: [ConquestControl::Neutral; 19],
            influence: [0; 19],
            tally_days: 0,
            receipt: 1,
            besieged: Some(BesiegedInfo {
                al_zahbi_orders: 0,
                astral_candescence: 1,
                strongholds: Default::default(),
                imperial_standing: 4321,
            }),
        });
        app.update();
        let shown = texts(&mut app);
        assert!(shown.contains(&"Imperial Standing".into()) && shown.contains(&"4321".into()));
    }

    #[test]
    fn a_request_empties_the_campaign_view_until_a_table_completes() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin)
            .init_resource::<SceneState>();
        let campaign = |refresh| CampaignInfluence {
            refresh,
            ..Default::default()
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .campaign = Some(campaign(3));
        let shown = |app: &App| {
            let scene = app.world().resource::<SceneState>();
            app.world()
                .resource::<CampaignView>()
                .data(&scene.snapshot)
                .map(|data| data.refresh)
        };
        app.update();
        assert_eq!(shown(&app), Some(3));

        app.world_mut().write_message(RegionInfoRequested);
        app.update();
        assert_eq!(shown(&app), None);

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .campaign = Some(campaign(4));
        app.update();
        assert_eq!(shown(&app), Some(4));
    }

    #[test]
    fn a_composition_without_input_mode_draws_nothing() {
        let mut app = App::new();
        app.add_plugins(RegionMapsPresentationPlugin);
        app.update();
        assert_eq!(surfaces(&mut app), 0);
        assert!(app
            .world()
            .contains_resource::<RegionMapsPresentationReady>());
    }

    #[test]
    fn installed_region_maps_are_decodable_when_available() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let root = Arc::new(root);
        let mut images = Assets::<Image>::default();
        let mut content = RegionMapContent::default();
        for map in RegionMap::ALL {
            let handle = content
                .image(map, Some(&root), &mut images)
                .unwrap_or_else(|| panic!("installed {} map texture", map.title()));
            assert_eq!(content.image(map, Some(&root), &mut images), Some(handle));
        }
        assert!(content
            .image(RegionMap::Besieged, None, &mut images)
            .is_none());
        assert!(content.images.is_empty());
    }
}
