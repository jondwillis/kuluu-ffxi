use std::collections::HashMap;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use ffxi_dat::item_dat::ItemTable;
use ffxi_dat::DatRoot;

pub use kuluu_render_core::dat_root::ItemDatRoot;

#[derive(Resource, Default)]
pub struct ItemIconCache {
    source: Option<Arc<DatRoot>>,

    table: Option<Arc<ItemTable>>,
    escutcheon: Option<ffxi_dat::escutcheon_text::EscutcheonText>,
    augment_text: Option<ffxi_dat::augment_text::AugmentText>,
    detail_data: Option<ffxi_dat::extdata_detail::DetailData>,

    unavailable: bool,

    icons: HashMap<u16, Option<Handle<Image>>>,
}

impl ItemIconCache {
    pub fn ensure(
        &mut self,
        item_no: u16,
        dat_root: &ItemDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        self.sync_source(dat_root);
        dat_root.0.as_ref()?;
        if let Some(slot) = self.icons.get(&item_no) {
            return slot.clone();
        }
        let handle = self
            .table(dat_root)
            .and_then(|t| t.icon(item_no))
            .map(|img| upload_icon(img, images));
        self.icons.insert(item_no, handle.clone());
        handle
    }

    /// Loads the selected source's item database lazily.
    /// A missing source remains retryable. A source without readable item DATs stays unavailable until its Arc changes.
    pub fn table(&mut self, dat_root: &ItemDatRoot) -> Option<Arc<ItemTable>> {
        self.sync_source(dat_root);
        if let Some(table) = &self.table {
            return Some(table.clone());
        }
        if self.unavailable {
            return None;
        }
        let root = dat_root.0.as_ref()?;
        let table = ItemTable::open_from_root(root);
        if table.is_empty() {
            warn!(
                "item DAT: no item tables under {:?}; label-only fallback",
                root.root()
            );
            self.unavailable = true;
            return None;
        }
        let arc = Arc::new(table);
        self.table = Some(arc.clone());
        Some(arc)
    }

    pub fn escutcheon(
        &mut self,
        root: &ItemDatRoot,
    ) -> Option<&ffxi_dat::escutcheon_text::EscutcheonText> {
        self.sync_source(root);
        let root = self.source.as_deref()?;
        Some(
            self.escutcheon
                .get_or_insert_with(|| ffxi_dat::escutcheon_text::EscutcheonText::open(root)),
        )
    }

    /// The installed client's augment description formats (DAT 55692).
    pub fn augment_text(
        &mut self,
        root: &ItemDatRoot,
    ) -> Option<&ffxi_dat::augment_text::AugmentText> {
        self.sync_source(root);
        let root = self.source.as_deref()?;
        Some(
            self.augment_text
                .get_or_insert_with(|| ffxi_dat::augment_text::AugmentText::open(root)),
        )
    }

    /// The installed client's tables for extdata detail text.
    pub fn detail_data(
        &mut self,
        root: &ItemDatRoot,
    ) -> Option<&ffxi_dat::extdata_detail::DetailData> {
        self.sync_source(root);
        let root = self.source.as_deref()?;
        Some(
            self.detail_data
                .get_or_insert_with(|| ffxi_dat::extdata_detail::DetailData::open(root)),
        )
    }

    pub fn unavailable(&self) -> bool {
        self.unavailable
    }

    fn sync_source(&mut self, root: &ItemDatRoot) {
        let unchanged = match (self.source.as_ref(), root.0.as_ref()) {
            (None, None) => true,
            (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
            _ => false,
        };
        if unchanged {
            return;
        }
        self.source = root.0.clone();
        self.table = None;
        self.escutcheon = None;
        self.augment_text = None;
        self.detail_data = None;
        self.icons.clear();
        self.unavailable = false;
    }
}

fn upload_icon(
    img: ffxi_dat::map_image::GraphicImage,
    images: &mut Assets<Image>,
) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d {
            width: img.width,
            height: img.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        img.rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    images.add(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct SyntheticRoot(PathBuf);

    impl SyntheticRoot {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kuluu-item-icon-cache-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::create_dir(&path).unwrap();
            std::fs::write(path.join("VTABLE.DAT"), [1]).unwrap();
            std::fs::write(path.join("FTABLE.DAT"), [0, 0]).unwrap();
            Self(path)
        }

        fn open(&self) -> Arc<DatRoot> {
            Arc::new(DatRoot::open(&self.0).unwrap().with_overlays(Vec::new()))
        }
    }

    impl Drop for SyntheticRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn cache_without_root_does_not_latch() {
        let mut cache = ItemIconCache::default();
        let root = ItemDatRoot(None);
        assert!(cache.table(&root).is_none());
        assert!(!cache.unavailable, "must retry once root is provided");
    }

    #[test]
    fn source_removal_rejects_a_seeded_stale_icon_before_lookup() {
        let fixture = SyntheticRoot::new();
        let root = ItemDatRoot(Some(fixture.open()));
        let mut cache = ItemIconCache::default();
        assert!(cache.table(&root).is_none());
        assert!(cache.unavailable());
        let mut images = Assets::<Image>::default();
        let stale = images.add(Image::default());
        cache.icons.insert(536, Some(stale));
        assert!(cache.ensure(536, &ItemDatRoot(None), &mut images).is_none());
        assert!(cache.source.is_none());
        assert!(cache.icons.is_empty());
        assert!(cache.table.is_none());
        assert!(!cache.unavailable());
    }

    #[test]
    fn same_arc_preserves_the_current_table_icon_and_failure_latch() {
        let fixture = SyntheticRoot::new();
        let source = fixture.open();
        let table = Arc::new(ItemTable::open_from_root(&source));
        let mut images = Assets::<Image>::default();
        let icon = images.add(Image::default());
        let mut cache = ItemIconCache {
            escutcheon: None,
            augment_text: None,
            detail_data: None,
            source: Some(source.clone()),
            table: Some(table.clone()),
            icons: HashMap::from([(536, Some(icon.clone()))]),
            unavailable: false,
        };
        let root = ItemDatRoot(Some(source));
        assert_eq!(cache.ensure(536, &root, &mut images), Some(icon));
        assert!(Arc::ptr_eq(&cache.table(&root).unwrap(), &table));
        cache.table = None;
        cache.unavailable = true;
        assert!(cache.table(&root).is_none());
        assert!(cache.unavailable());
        assert_eq!(cache.icons.len(), 1);
    }

    #[test]
    fn new_arc_at_the_same_path_invalidates_icons_and_reloads_the_table() {
        let fixture = SyntheticRoot::new();
        let source = fixture.open();
        let table = Arc::new(ItemTable::open_from_root(&source));
        let mut images = Assets::<Image>::default();
        let stale = images.add(Image::default());
        let mut cache = ItemIconCache {
            escutcheon: None,
            augment_text: None,
            detail_data: None,
            source: Some(source),
            table: Some(table),
            icons: HashMap::from([(536, Some(stale))]),
            unavailable: false,
        };
        let replacement = fixture.open();
        assert!(cache
            .ensure(536, &ItemDatRoot(Some(replacement.clone())), &mut images)
            .is_none());
        assert!(Arc::ptr_eq(cache.source.as_ref().unwrap(), &replacement));
        assert!(cache.table.is_none());
        assert!(cache.unavailable());
        assert_eq!(cache.icons.get(&536), Some(&None));
    }

    #[test]
    fn table_lookup_also_invalidates_stale_icons_and_source_removal_clears_failure() {
        let fixture = SyntheticRoot::new();
        let source = fixture.open();
        let mut cache = ItemIconCache::default();
        let mut images = Assets::<Image>::default();
        assert!(cache.table(&ItemDatRoot(Some(source))).is_none());
        cache.icons.insert(536, Some(images.add(Image::default())));
        assert!(cache.table(&ItemDatRoot(Some(fixture.open()))).is_none());
        assert!(cache.icons.is_empty());
        assert!(cache.unavailable());
        assert!(cache.table(&ItemDatRoot(None)).is_none());
        assert!(!cache.unavailable());
        assert!(cache.source.is_none());
    }

    #[test]
    fn replacing_an_unavailable_source_retries_the_explicit_installed_table() {
        let Some(path) = std::env::var_os(ffxi_dat::archive::DAT_PATH_ENV) else {
            eprintln!("SKIP item cache installed-source retry: set FFXI_DAT_PATH");
            return;
        };
        let fixture = SyntheticRoot::new();
        let mut cache = ItemIconCache::default();
        assert!(cache.table(&ItemDatRoot(Some(fixture.open()))).is_none());
        assert!(cache.unavailable());
        let source =
            Arc::new(DatRoot::open(PathBuf::from(path)).expect("explicit installed source opens"));
        let root = ItemDatRoot(Some(source));
        let table = cache
            .table(&root)
            .expect("replacement retries installed item tables");
        assert!(!table.is_empty());
        assert!(!cache.unavailable());
        assert!(Arc::ptr_eq(&table, &cache.table(&root).unwrap()));
        let mut images = Assets::<Image>::default();
        let icon = cache
            .ensure(536, &root, &mut images)
            .expect("installed coupon icon loads");
        assert!(images.get(&icon).is_some());
        assert_eq!(cache.ensure(536, &root, &mut images), Some(icon));
    }
}
