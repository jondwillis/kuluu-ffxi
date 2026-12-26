//! The Adventuring Primer's illustrated page viewer.
//!
//! Enter on a primer entry opens its page over the game view. The page image
//! is the install's own 1024-square `cg_e` page (`ffxi_dat::primer::open_page`),
//! drawn at the reference's scale and offset over the same dark scrim and
//! half-alpha image treatment as the map window. The page sits under the chat
//! log and status sidebar; the list and help bar are hidden while it is open.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::item_dat_root::ItemDatRoot;
use super::item_screen::CoversCompassClock;
use super::menu_navigation::MenuNavigationSet;
use super::style::{self, MAP_BACKDROP_ALPHA, MAP_IMAGE_ALPHA};

/// The page image fills the viewport width and overhangs the top edge.
const PAGE_SIDE: Val = Val::Vw(100.0);
const PAGE_TOP: Val = Val::Vh(-100.0 * 104.0 / 720.0);

/// The open primer page, shared with the Help Desk input owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenPrimerPage {
    /// The entry's page index in the page file id formula.
    pub entry_index: u8,
    /// The number of pages the entry has.
    pub page_count: u8,
    /// The page shown, counted from zero.
    pub page: u8,
}

/// Which primer page is open, if any. Enter advances the page with wrap and
/// Escape closes the viewer without moving the list cursor.
#[derive(Resource, Default)]
pub struct PrimerPageView {
    open: Option<OpenPrimerPage>,
}

impl PrimerPageView {
    pub fn open(&self) -> Option<OpenPrimerPage> {
        self.open
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Show the first page of an entry. An entry with no page does nothing.
    pub fn show(&mut self, entry_index: u8, page_count: u8) {
        if page_count == 0 {
            return;
        }
        self.open = Some(OpenPrimerPage {
            entry_index,
            page_count,
            page: 0,
        });
    }

    /// Advance to the next page, wrapping to the first after the last.
    pub fn advance(&mut self) -> bool {
        let Some(open) = self.open.as_mut() else {
            return false;
        };
        open.page = (open.page + 1) % open.page_count;
        true
    }

    pub fn close(&mut self) {
        self.open = None;
    }
}

/// Decoded page images of the open entry, by page. One page is 4 MB, so they
/// go when the viewer closes or shows another entry.
#[derive(Resource, Default)]
struct PrimerPageImages {
    source: Option<Arc<ffxi_dat::DatRoot>>,
    epoch: u64,
    entry: Option<u8>,
    handles: HashMap<u8, Option<Handle<Image>>>,
}

impl PrimerPageImages {
    fn sync(&mut self, root: &ItemDatRoot) {
        let unchanged = match (self.source.as_ref(), root.0.as_ref()) {
            (None, None) => true,
            (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
            _ => false,
        };
        if unchanged {
            return;
        }
        self.source = root.0.clone();
        self.epoch = self.epoch.wrapping_add(1);
        self.handles.clear();
    }

    /// Keeps the images of `entry` alone.
    fn keep(&mut self, entry: Option<u8>) {
        if self.entry != entry {
            self.entry = entry;
            self.handles.clear();
        }
    }

    fn handle(
        &mut self,
        entry_index: u8,
        page: u8,
        root: &ItemDatRoot,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        self.sync(root);
        self.keep(Some(entry_index));
        if let Some(handle) = self.handles.get(&page) {
            return handle.clone();
        }
        let root = root.0.as_deref()?;
        let handle = ffxi_dat::primer::open_page(root, entry_index, page)
            .map(|page| upload_page(page, images));
        self.handles.insert(page, handle.clone());
        handle
    }
}

#[derive(Clone, PartialEq, Eq)]
struct DrawKey {
    open: OpenPrimerPage,
    epoch: u64,
}

#[derive(Component)]
struct PageSurface {
    key: DrawKey,
}

pub struct PrimerPagePresentationPlugin;

impl Plugin for PrimerPagePresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PrimerPageView>()
            .init_resource::<PrimerPageImages>()
            .add_systems(
                Update,
                update_page
                    .after(MenuNavigationSet::Presentation)
                    .before(super::chrome::apply_panel_chrome),
            );
    }
}

fn update_page(
    mut commands: Commands,
    view: Res<PrimerPageView>,
    root: Option<Res<ItemDatRoot>>,
    mut images: ResMut<Assets<Image>>,
    mut cache: ResMut<PrimerPageImages>,
    surfaces: Query<(Entity, &PageSurface)>,
) {
    let clear = |commands: &mut Commands| {
        for (entity, _) in &surfaces {
            commands.entity(entity).despawn();
        }
    };
    let Some(open) = view.open() else {
        if cache.entry.is_some() {
            cache.keep(None);
        }
        clear(&mut commands);
        return;
    };
    let Some(root) = root else {
        clear(&mut commands);
        return;
    };
    cache.sync(&root);
    let Some(handle) = cache.handle(open.entry_index, open.page, &root, &mut images) else {
        clear(&mut commands);
        return;
    };
    let key = DrawKey {
        open,
        epoch: cache.epoch,
    };
    if surfaces.iter().any(|(_, surface)| surface.key == key) {
        return;
    }
    clear(&mut commands);
    spawn_page(&mut commands, &handle, key);
}

fn upload_page(page: ffxi_dat::primer::PrimerPage, images: &mut Assets<Image>) -> Handle<Image> {
    let mut image = Image::new(
        Extent3d {
            width: page.width,
            height: page.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        page.rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    images.add(image)
}

fn spawn_page(commands: &mut Commands, image: &Handle<Image>, key: DrawKey) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            PageSurface { key },
            CoversCompassClock,
            super::menu::CoversCommandMenu,
            Node {
                position_type: PositionType::Absolute,
                left: Val::ZERO,
                top: Val::ZERO,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::BLACK.with_alpha(MAP_BACKDROP_ALPHA)),
            GlobalZIndex(style::WINDOW_Z - 3),
        ))
        .with_children(|root| {
            root.spawn((
                ImageNode {
                    image: image.clone(),
                    color: Color::WHITE.with_alpha(MAP_IMAGE_ALPHA),
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::ZERO,
                    top: PAGE_TOP,
                    width: PAGE_SIDE,
                    height: PAGE_SIDE,
                    ..default()
                },
            ));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_advance_with_wrap_and_close_clears_the_view() {
        let mut view = PrimerPageView::default();
        assert!(!view.advance());
        view.show(1, 0);
        assert!(!view.is_open());
        view.show(1, 2);
        assert_eq!(view.open().unwrap().page, 0);
        assert!(view.advance());
        assert_eq!(view.open().unwrap().page, 1);
        assert!(view.advance());
        assert_eq!(view.open().unwrap().page, 0);
        view.close();
        assert!(!view.is_open());
    }

    #[test]
    fn closing_the_viewer_or_changing_the_entry_drops_the_page_images() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<PrimerPageView>()
            .init_resource::<PrimerPageImages>()
            .insert_resource(ItemDatRoot(None))
            .add_systems(Update, update_page);
        let image = |app: &mut App| {
            app.world_mut()
                .resource_mut::<Assets<Image>>()
                .add(Image::default())
        };
        let cached = |app: &App| app.world().resource::<PrimerPageImages>().handles.len();
        let (first, second) = (image(&mut app), image(&mut app));
        app.world_mut().resource_mut::<PrimerPageView>().show(1, 2);
        {
            let mut cache = app.world_mut().resource_mut::<PrimerPageImages>();
            cache.keep(Some(1));
            cache.handles.extend([(0, Some(first)), (1, Some(second))]);
        }
        app.update();
        app.world_mut().resource_mut::<PrimerPageView>().advance();
        app.update();
        assert_eq!(cached(&app), 2, "the entry's pages stay while it is open");

        app.world_mut().resource_mut::<PrimerPageView>().show(2, 1);
        app.update();
        assert_eq!(cached(&app), 0);

        let page = image(&mut app);
        app.world_mut()
            .resource_mut::<PrimerPageImages>()
            .handles
            .insert(0, Some(page));
        app.world_mut().resource_mut::<PrimerPageView>().close();
        app.update();
        assert_eq!(cached(&app), 0);
    }

    #[test]
    fn an_installed_page_draws_under_the_chat_log_with_the_map_treatment() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<PrimerPageView>()
            .init_resource::<PrimerPageImages>()
            .insert_resource(ItemDatRoot(Some(Arc::new(root))))
            .add_systems(Update, update_page);
        let pane = crate::hud::menu::probe_covered_pane(&mut app);
        app.world_mut().resource_mut::<PrimerPageView>().show(1, 3);
        app.update();
        assert_eq!(app.world().get(pane), Some(&Visibility::Hidden));
        let world = app.world_mut();
        let mut surfaces = world.query::<(
            &PageSurface,
            &Node,
            &BackgroundColor,
            &GlobalZIndex,
            &CoversCompassClock,
        )>();
        let (_, node, background, z, _) = surfaces.single(world).unwrap();
        assert_eq!(node.width, Val::Percent(100.0));
        assert_eq!(node.height, Val::Percent(100.0));
        assert_eq!(background.0.alpha(), MAP_BACKDROP_ALPHA);
        assert_eq!(z.0, style::WINDOW_Z - 3);
        let mut images = world.query::<(&ImageNode, &Node)>();
        let (image, image_node) = images.single(world).unwrap();
        assert_eq!(image.color.alpha(), MAP_IMAGE_ALPHA);
        assert_eq!(image_node.width, PAGE_SIDE);
        assert_eq!(image_node.height, PAGE_SIDE);
        assert_eq!(image_node.top, PAGE_TOP);
        let first = image.image.clone();
        let asset = world.resource::<Assets<Image>>().get(&first).unwrap();
        assert_eq!((asset.width(), asset.height()), (1024, 1024));
        app.world_mut().resource_mut::<PrimerPageView>().advance();
        app.update();
        let world = app.world_mut();
        let mut images = world.query::<&ImageNode>();
        let next = images.single(world).unwrap().image.clone();
        assert_ne!(first, next);
        app.world_mut().resource_mut::<PrimerPageView>().close();
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&PageSurface>().iter(world).count(), 0);
        app.world_mut().resource_mut::<PrimerPageView>().close();
        app.update();
        assert_eq!(app.world().get(pane), Some(&Visibility::Inherited));
    }
}
