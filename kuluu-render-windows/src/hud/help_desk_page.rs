//! The Adventuring Primer's illustrated page viewer.
//!
//! Enter on a primer entry opens its page over the game view. The page image
//! is the install's own 1024-square `cg_e` page (`ffxi_dat::primer::open_page`),
//! drawn at the reference's scale and offset over the same dark scrim as the map
//! window, at half the page's brightness. The page sits under the chat
//! log and status sidebar; the list and help bar are hidden while it is open.
//!
//! The movement keys pan the page inside its bounds; the Help Desk input owner
//! writes the offset here. At the drawn scale the image is as wide as its
//! surface, so only the vertical travel is open. The reference draws the page
//! larger; its scale is not read yet.

use std::collections::HashMap;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use super::item_dat_root::ItemDatRoot;
use super::item_screen::CoversCompassClock;
use super::layout::{HudPlace, HudRegion};
use super::menu_navigation::MenuNavigationSet;
use super::style::{self, MAP_BACKDROP_ALPHA};

/// The reference shows the page's blank paper at half its stored bytes: (125, 121, 103) for a
/// palette paper of (252, 244, 204). The UI blends in linear light, so half alpha alone
/// reads about 1.5 times too bright. This linear tint brings the half-alpha image to half
/// the bytes, and leaves the world showing through as under the map window.
const PAGE_TINT_LINEAR: f32 = 0.43;
const PAGE_IMAGE_ALPHA: f32 = 0.5;
const PAGE_IMAGE_COLOR: Color = Color::linear_rgba(
    PAGE_TINT_LINEAR,
    PAGE_TINT_LINEAR,
    PAGE_TINT_LINEAR,
    PAGE_IMAGE_ALPHA,
);

/// The page image fills the viewport width and overhangs the top edge.
const PAGE_SIDE: Val = Val::Vw(100.0);
const PAGE_TOP: Val = Val::Vh(-100.0 * 104.0 / 720.0);
/// [`PAGE_TOP`] as a share of the surface height.
const PAGE_TOP_SHARE: f32 = -104.0 / 720.0;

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
    /// How far the image has moved from where the page opens.
    pan: Vec2,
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
        self.pan = Vec2::ZERO;
    }

    /// Advance to the next page, wrapping to the first after the last.
    pub fn advance(&mut self) -> bool {
        let Some(open) = self.open.as_mut() else {
            return false;
        };
        open.page = (open.page + 1) % open.page_count;
        self.pan = Vec2::ZERO;
        true
    }

    pub fn close(&mut self) {
        self.open = None;
        self.pan = Vec2::ZERO;
    }

    pub fn pan(&self) -> Vec2 {
        self.pan
    }

    /// Moves the image; the presentation keeps it inside its bounds.
    pub fn pan_by(&mut self, delta: Vec2) {
        if self.open.is_some() {
            self.pan += delta;
        }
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

#[derive(Component)]
struct PageImage;

pub struct PrimerPagePresentationPlugin;

impl Plugin for PrimerPagePresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PrimerPageView>()
            .init_resource::<PrimerPageImages>()
            .add_systems(
                Update,
                (update_page, place_page)
                    .chain()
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

/// Draws the pan, and cuts it back to the travel the surface leaves: the image
/// edge never enters the surface.
fn place_page(
    mut view: ResMut<PrimerPageView>,
    surfaces: Query<(&ComputedNode, &Children), With<PageSurface>>,
    mut images: Query<&mut Node, With<PageImage>>,
) {
    for (surface, children) in &surfaces {
        let size = surface.size() * surface.inverse_scale_factor();
        if size.x <= 0.0 || size.y <= 0.0 {
            continue;
        }
        let home = Vec2::new(0.0, PAGE_TOP_SHARE * size.y);
        // The image is a square as wide as the surface.
        let travel = (size - Vec2::splat(size.x)).min(Vec2::ZERO);
        let at = (home + view.pan()).clamp(travel, Vec2::ZERO);
        let pan = at - home;
        if pan != view.pan() {
            view.pan = pan;
        }
        let (left, top) = if pan == Vec2::ZERO {
            (Val::ZERO, PAGE_TOP)
        } else {
            let share = at / size * 100.0;
            (Val::Percent(share.x), Val::Percent(share.y))
        };
        for &child in children {
            if let Ok(mut node) = images.get_mut(child) {
                if node.left != left || node.top != top {
                    node.left = left;
                    node.top = top;
                }
            }
        }
    }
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
            HudPlace::at(HudRegion::Window),
            Node {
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
                PageImage,
                ImageNode {
                    image: image.clone(),
                    color: PAGE_IMAGE_COLOR,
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
    fn a_pan_moves_the_page_and_stops_at_its_edges() {
        let mut app = App::new();
        app.init_resource::<PrimerPageView>()
            .add_systems(Update, place_page);
        app.world_mut().resource_mut::<PrimerPageView>().show(1, 2);
        let image = app.world_mut().spawn((PageImage, Node::default())).id();
        let open = app.world().resource::<PrimerPageView>().open().unwrap();
        app.world_mut()
            .spawn((
                PageSurface {
                    key: DrawKey { open, epoch: 0 },
                },
                ComputedNode {
                    size: Vec2::new(1280.0, 720.0),
                    inverse_scale_factor: 1.0,
                    ..default()
                },
            ))
            .add_child(image);
        // The image's offset in UI units, or `None` where the page opens.
        let mut pan = |delta: Vec2| {
            app.world_mut()
                .resource_mut::<PrimerPageView>()
                .pan_by(delta);
            app.update();
            let node = app.world().get::<Node>(image).unwrap();
            match (node.left, node.top) {
                (Val::Percent(x), Val::Percent(y)) => Some(Vec2::new(x * 12.8, y * 7.2).round()),
                home => {
                    assert_eq!(home, (Val::ZERO, PAGE_TOP));
                    None
                }
            }
        };
        assert_eq!(pan(Vec2::ZERO), None);
        assert_eq!(pan(Vec2::new(0.0, -100.0)), Some(Vec2::new(0.0, -204.0)));
        assert_eq!(pan(Vec2::new(50.0, -900.0)), Some(Vec2::new(0.0, -560.0)));
        assert_eq!(pan(Vec2::new(0.0, 900.0)), Some(Vec2::ZERO));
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
    fn an_installed_page_draws_under_the_chat_log_at_half_brightness() {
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
        assert_eq!(image.color, PAGE_IMAGE_COLOR);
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

    /// Blank paper over black, blended in linear light, shows the reference bytes.
    #[test]
    fn blank_paper_reads_as_on_the_reference() {
        let image = PAGE_IMAGE_COLOR.to_linear();
        for (stored, reference) in [(252, 125.0), (244, 121.0), (204, 103.0)] {
            let paper = Color::srgb_u8(stored, stored, stored).to_linear().red;
            let shown = Color::linear_rgb(paper * image.red * image.alpha, 0.0, 0.0)
                .to_srgba()
                .red
                * 255.0;
            assert!(
                (shown - reference).abs() <= reference * 0.1,
                "{stored}: {shown}"
            );
        }
    }
}
