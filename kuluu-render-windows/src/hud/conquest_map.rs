use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use ffxi_dat::texture::{apply_ffxi_alpha_remap, AlphaScale};
use ffxi_dat::ui_element::find_texture;
use ffxi_dat::DatRoot;

pub const CONQUEST_PAGE: super::menu_navigation::MenuPageId = super::menu_navigation::MenuPageId(1);

/// The help line of the Region Info entry and of each row of its selector.
pub const ROOT_HELP: &str = "View the balance of power for each region.";

const CONQUEST_MAP_FILE: u32 = 5312;
const CONQUEST_MAP_TEXTURE: &str = "menumap conquest";
const CONQUEST_REGION_TEXT_FILE: u32 = 55654;
const CONQUEST_LOCALITY_TEXT_FILE: u32 = 55661;

#[derive(Debug, Clone, PartialEq)]
pub struct ConquestRegionContent {
    pub name: String,
    pub map_position: Vec2,
    pub label_side: ffxi_dat::conquest_regions::LabelSide,
}

/// The default value has no markers. A map without marker data opens on its middle.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ConquestMapLocations {
    pub cities: Vec<ConquestRegionContent>,
    pub regions: Vec<ConquestRegionContent>,
    pub localities: Vec<ConquestLocalityContent>,
    zone_markers: Vec<(u16, ffxi_dat::conquest_regions::ConquestMarker)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConquestLocalityContent {
    pub zone: u16,
    pub region: usize,
    pub name: String,
    pub map_position: Vec2,
    pub label_side: ffxi_dat::conquest_regions::LabelSide,
}

impl ConquestMapLocations {
    /// Returns geometric candidates without deciding eligibility or overlap priority.
    pub fn city_region_candidates_at(
        &self,
        cursor: Vec2,
    ) -> Vec<ffxi_dat::conquest_regions::ConquestMarker> {
        use ffxi_dat::conquest_regions::ConquestMarker;
        let near = |point: Vec2| {
            let distance = (point - cursor).abs();
            distance.x < 5.0 / 512.0 && distance.y < 5.0 / 512.0
        };
        self.cities
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                near(entry.map_position).then_some(ConquestMarker::City(index))
            })
            .chain(
                self.regions
                    .iter()
                    .enumerate()
                    .filter_map(|(index, entry)| {
                        near(entry.map_position).then_some(ConquestMarker::Region(index))
                    }),
            )
            .collect()
    }

    /// Positions the cursor can pick, each reported as a region marker with
    /// its index in `positions`.
    pub(super) fn of_points(positions: impl Iterator<Item = Vec2>) -> Self {
        Self {
            regions: positions
                .map(|map_position| ConquestRegionContent {
                    name: String::new(),
                    map_position,
                    label_side: ffxi_dat::conquest_regions::LabelSide::Above,
                })
                .collect(),
            ..default()
        }
    }

    pub fn marker_for_zone(&self, zone: u16) -> Option<ffxi_dat::conquest_regions::ConquestMarker> {
        self.zone_markers
            .iter()
            .find_map(|(id, marker)| (*id == zone).then_some(*marker))
    }

    pub fn marker_position(
        &self,
        marker: ffxi_dat::conquest_regions::ConquestMarker,
    ) -> Option<Vec2> {
        use ffxi_dat::conquest_regions::ConquestMarker;
        let entry = match marker {
            ConquestMarker::City(index) => self.cities.get(index),
            ConquestMarker::Region(index) => self.regions.get(index),
        };
        entry.map(|entry| entry.map_position)
    }

    #[cfg(test)]
    pub(crate) fn for_tests(cities: &[Vec2], regions: &[Vec2]) -> Self {
        let entry = |position: &Vec2| ConquestRegionContent {
            name: String::new(),
            map_position: *position,
            label_side: ffxi_dat::conquest_regions::LabelSide::Above,
        };
        Self {
            cities: cities.iter().map(entry).collect(),
            regions: regions.iter().map(entry).collect(),
            localities: Vec::new(),
            zone_markers: Vec::new(),
        }
    }
}

/// Loads map geography from the selected install on demand.
/// The reference association is documented in `docs/conquest-region-november-observations.json`.
#[derive(Resource, Default)]
pub struct ConquestMapContent {
    source: Option<Arc<DatRoot>>,
    attempted: bool,
    image: Option<Handle<Image>>,
    locations_attempted: bool,
    locations: Option<ConquestMapLocations>,
}

impl ConquestMapContent {
    pub fn image(
        &mut self,
        root: Option<&Arc<DatRoot>>,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        if let Some(image) = self.attempted_image(root) {
            return image;
        }
        let root = root?;
        self.attempted = true;
        self.image = load_map_image(root, CONQUEST_MAP_FILE, CONQUEST_MAP_TEXTURE, images);
        self.image.clone()
    }

    /// The result of an earlier [`Self::image`] load from `root`, or `None`
    /// when a load is still due. Callers holding `ResMut<Assets<Image>>` check
    /// this first, so a frame without a load leaves the assets unmarked.
    pub fn attempted_image(
        &mut self,
        root: Option<&Arc<DatRoot>>,
    ) -> Option<Option<Handle<Image>>> {
        self.sync_source(root);
        match root {
            None => Some(None),
            Some(_) if self.attempted => Some(self.image.clone()),
            Some(_) => None,
        }
    }

    pub fn locations(&mut self, root: Option<&Arc<DatRoot>>) -> Option<&ConquestMapLocations> {
        self.sync_source(root);
        let root = root?;
        if !self.locations_attempted {
            self.locations_attempted = true;
            self.locations = load_locations(root);
        }
        self.locations.as_ref()
    }

    fn sync_source(&mut self, root: Option<&Arc<DatRoot>>) {
        let same_source = match (&self.source, root) {
            (Some(old), Some(new)) => Arc::ptr_eq(old, new),
            (None, None) => true,
            _ => false,
        };
        if !same_source {
            self.source = root.cloned();
            self.attempted = false;
            self.image = None;
            self.locations_attempted = false;
            self.locations = None;
        }
    }
}

fn load_locations(root: &DatRoot) -> Option<ConquestMapLocations> {
    let locations = ffxi_dat::conquest_regions::read_conquest_regions(root.root())?;
    let labels = ffxi_dat::MenuTextTable::open_from_root(root, CONQUEST_REGION_TEXT_FILE);
    let project = |regions: &[ffxi_dat::conquest_regions::ConquestRegion]| {
        regions
            .iter()
            .map(|region| {
                let name = labels.get(region.text_id)?.trim();
                if name.is_empty() {
                    return None;
                }
                Some(ConquestRegionContent {
                    name: name.to_owned(),
                    map_position: Vec2::new(region.map_x, region.map_y),
                    label_side: region.label_side,
                })
            })
            .collect::<Option<Vec<_>>>()
    };
    let locality_labels =
        ffxi_dat::MenuTextTable::open_from_root(root, CONQUEST_LOCALITY_TEXT_FILE);
    let localities = locations
        .localities
        .iter()
        .map(|locality| {
            let name = locality_labels.get(locality.text_id)?.trim();
            if name.is_empty() {
                return None;
            }
            Some(ConquestLocalityContent {
                zone: locality.zone,
                region: locality.region,
                name: name.to_owned(),
                map_position: Vec2::new(locality.map_x, locality.map_y),
                label_side: locality.label_side,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(ConquestMapLocations {
        localities,
        cities: project(&locations.cities)?,
        regions: project(&locations.regions)?,
        zone_markers: locations.zone_markers().to_vec(),
    })
}

/// Decodes the map texture `name` from install file `file`.
pub(super) fn load_map_image(
    root: &DatRoot,
    file: u32,
    name: &str,
    images: &mut Assets<Image>,
) -> Option<Handle<Image>> {
    let path = root.resolve(file).ok()?.path_under(root);
    let bytes = std::fs::read(path).ok()?;
    let mut texture = find_texture(&bytes, name)?;
    if texture.alpha_scale == AlphaScale::Stored {
        apply_ffxi_alpha_remap(&mut texture.rgba);
    }
    let mut image = Image::new(
        Extent3d {
            width: texture.width,
            height: texture.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texture.rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    Some(images.add(image))
}

#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub struct ConquestPresentationReady(pub bool);

/// The help line for the map cursor's context. The presenter writes it; the
/// Region Info provider publishes it as the Conquest page's help.
#[derive(Resource, Default, Debug, PartialEq, Eq)]
pub struct ConquestHelp(pub String);

pub struct ConquestMapContentPlugin;

impl Plugin for ConquestMapContentPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConquestMapContent>();
    }
}

/// The test install, when it carries the Conquest locality names.
#[cfg(test)]
pub(crate) fn install_with_localities() -> Option<DatRoot> {
    let root = ffxi_dat::archive::open_test_install()?;
    let names = ffxi_dat::MenuTextTable::open_from_root(&root, CONQUEST_LOCALITY_TEXT_FILE);
    if names.get(100).is_none() {
        eprintln!("SKIP: this install has no Conquest locality names");
        return None;
    }
    Some(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absence_does_not_cache_an_unavailable_install() {
        let mut content = ConquestMapContent::default();
        let mut images = Assets::<Image>::default();
        assert!(content.image(None, &mut images).is_none());
        assert!(!content.attempted);
    }

    #[test]
    fn installed_conquest_map_is_decodable_when_available() {
        let Some(root) = install_with_localities() else {
            return;
        };
        let mut images = Assets::<Image>::default();
        let root = Arc::new(root);
        let mut content = ConquestMapContent::default();
        let first = content
            .image(Some(&root), &mut images)
            .expect("installed Conquest map texture");
        assert_eq!(content.image(Some(&root), &mut images), Some(first.clone()));
        let image = images.get(&first).unwrap();
        assert_eq!(image.texture_descriptor.size.width, 512);
        assert_eq!(image.texture_descriptor.size.height, 512);
        let locations = content
            .locations(Some(&root))
            .expect("installed map labels");
        assert_eq!(locations.cities.len(), 4);
        assert_eq!(locations.cities[0].name, "San d'Oria");
        assert_eq!(locations.cities[3].name, "Jeuno");
        use ffxi_dat::conquest_regions::ConquestMarker;
        assert_eq!(
            locations.marker_for_zone(232),
            Some(ConquestMarker::City(0))
        );
        assert_eq!(
            locations.marker_for_zone(100),
            Some(ConquestMarker::Region(0))
        );
        let west = locations
            .localities
            .iter()
            .find(|entry| entry.zone == 100)
            .unwrap();
        assert_eq!((west.region, west.name.as_str()), (0, "W.Ronfaure"));
        assert_eq!(west.map_position, Vec2::splat(162.0 / 512.0));
        let position = locations.cities[0].map_position;
        assert!(locations
            .city_region_candidates_at(position)
            .contains(&ConquestMarker::City(0)));
        assert!(!locations
            .city_region_candidates_at(position + Vec2::new(5.0 / 512.0, 0.0))
            .contains(&ConquestMarker::City(0)));
        assert!(locations
            .city_region_candidates_at(position + Vec2::splat(4.0 / 512.0))
            .contains(&ConquestMarker::City(0)));
        let mut cursor = super::super::conquest_cursor::ConquestCursor::for_zone(locations, 100)
            .expect("West Ronfaure has a current marker");
        assert_eq!(cursor.unique_candidate(), Some(ConquestMarker::Region(0)));
        assert_eq!(cursor.position, locations.regions[0].map_position);
        cursor.move_to(locations, Vec2::splat(-1.0));
        assert!(cursor.unique_candidate().is_none());
        cursor.move_to(locations, locations.regions[0].map_position);
        assert_eq!(cursor.unique_candidate(), Some(ConquestMarker::Region(0)));
        let regions = &locations.regions;
        assert_eq!(regions.len(), 19);
        assert_eq!(regions[0].name, "Ronfaure");
        assert_eq!(regions[2].name, "Norvallen");
        assert_eq!(regions[8].name, "Fauregandi");
        assert!(content.image(None, &mut images).is_none());
        assert!(content.source.is_none());
        assert!(!content.attempted);
        assert!(content.locations.is_none());
        assert!(!content.locations_attempted);
    }
}
