//! The Adventuring Primer's illustrated page viewer.
//!
//! Enter on a primer entry opens its page over the game view. The page image
//! is the install's own 1024-square `cg_e` page (`ffxi_dat::primer::open_page`),
//! drawn at the reference's scale and offset over the same dark scrim as the map
//! window, at half the page's brightness. The page sits under the chat
//! log and status sidebar; the list and help bar are hidden while it is open.
//!
//! A page opens at the surface's width, so that each line is whole, at the
//! reference's corner of the page, and every new page returns there. The zoom
//! runs from that width to four times it and stays for the next page and the
//! next open. The reference opens at twice the width
//! (docs/stage45-reference-readings-implement-d433-w272-20261227.json). The
//! Help Desk input owner writes the pan and the zoom here.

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

/// The page point at the surface's top left when a page opens, as a share of
/// the page's side: (777, 567) of the 2560 pixels the reference draws at
/// 1280x720. A page no wider than the surface holds its left edge there.
const HOME_CORNER: Vec2 = Vec2::new(777.0 / 2560.0, 567.0 / 2560.0);
/// The page's side in surface widths.
const DEFAULT_ZOOM: f32 = 1.0;
pub const PRIMER_ZOOM_RANGE: (f32, f32) = (1.0, 4.0);

/// Where the page is drawn until its surface is laid out: the opening view on a
/// 1280x720 surface.
const PAGE_SIDE: Val = Val::Vw(100.0 * DEFAULT_ZOOM);
const PAGE_TOP: Val = Val::Vh(-100.0 * 283.5 / 720.0);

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
#[derive(Resource)]
pub struct PrimerPageView {
    open: Option<OpenPrimerPage>,
    /// The page point at the surface's top left, as a share of the page's side.
    corner: Vec2,
    zoom: f32,
}

impl Default for PrimerPageView {
    fn default() -> Self {
        Self {
            open: None,
            corner: HOME_CORNER,
            zoom: DEFAULT_ZOOM,
        }
    }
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
        self.corner = HOME_CORNER;
    }

    /// Advance to the next page, wrapping to the first after the last.
    pub fn advance(&mut self) -> bool {
        let Some(open) = self.open.as_mut() else {
            return false;
        };
        open.page = (open.page + 1) % open.page_count;
        self.corner = HOME_CORNER;
        true
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    pub fn corner(&self) -> Vec2 {
        self.corner
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Moves the view over the page by `delta` surface widths, the same screen
    /// distance at every zoom. The presentation keeps it inside the page.
    pub fn pan_by(&mut self, delta: Vec2) {
        if self.open.is_some() {
            self.corner += delta / self.zoom;
        }
    }

    /// Changes the page's side by `delta` surface widths.
    pub fn zoom_by(&mut self, delta: f32) {
        if self.open.is_some() {
            let (least, most) = PRIMER_ZOOM_RANGE;
            self.zoom = (self.zoom + delta).clamp(least, most);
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

/// Draws the view, and cuts its corner back to the page: the image edge never
/// enters the surface.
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
        // The image is a square.
        let side = size.x * view.zoom;
        let travel = (Vec2::splat(side) - size).max(Vec2::ZERO);
        let at = (view.corner * side).clamp(Vec2::ZERO, travel);
        let corner = at / side;
        if !corner.abs_diff_eq(view.corner, 1e-6) {
            view.corner = corner;
        }
        let width = Val::Vw(100.0 * view.zoom);
        let share = -at / size * 100.0;
        let (left, top) = (Val::Percent(share.x), Val::Percent(share.y));
        for &child in children {
            if let Ok(mut node) = images.get_mut(child) {
                if node.left != left || node.top != top || node.width != width {
                    node.left = left;
                    node.top = top;
                    node.width = width;
                    node.height = width;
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

    /// The page's side and the page pixel at the top left of a 1280x720
    /// surface, after `change`.
    fn drawn(
        app: &mut App,
        image: Entity,
        change: impl FnOnce(&mut PrimerPageView),
    ) -> (f32, Vec2) {
        change(&mut app.world_mut().resource_mut::<PrimerPageView>());
        app.update();
        let node = app.world().get::<Node>(image).unwrap();
        let (Val::Percent(x), Val::Percent(y), Val::Vw(side)) = (node.left, node.top, node.width)
        else {
            panic!("placed: {node:?}");
        };
        assert_eq!(node.height, node.width);
        (
            (side * 12.8).round(),
            Vec2::new(-x * 12.8, -y * 7.2).round(),
        )
    }

    #[test]
    fn a_page_opens_at_the_surface_width_and_pans_and_zooms_within_it() {
        let mut app = App::new();
        app.init_resource::<PrimerPageView>()
            .add_systems(Update, place_page);
        app.world_mut().resource_mut::<PrimerPageView>().show(1, 3);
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
        let (side, at) = drawn(&mut app, image, |_| {});
        assert_eq!((side, at.x), (1280.0, 0.0), "the whole width shows");
        assert!((at.y - 283.5).abs() <= 1.0, "{at}");
        let far = Vec2::splat(9.0);
        assert_eq!(
            drawn(&mut app, image, |view| view.pan_by(far)).1,
            Vec2::new(0.0, 560.0)
        );
        assert_eq!(
            drawn(&mut app, image, |view| view.pan_by(-far)).1,
            Vec2::ZERO
        );
        // A tenth of the surface width is the same screen distance at 4x.
        assert_eq!(
            drawn(&mut app, image, |view| view.zoom_by(9.0)),
            (5120.0, Vec2::ZERO)
        );
        assert_eq!(
            drawn(&mut app, image, |view| view.pan_by(Vec2::new(0.1, 0.0))).1,
            Vec2::new(128.0, 0.0)
        );
        assert_eq!(
            drawn(&mut app, image, |view| view.zoom_by(-9.0)),
            (1280.0, Vec2::ZERO)
        );
        drawn(&mut app, image, |view| view.zoom_by(1.0));
        assert_eq!(
            drawn(&mut app, image, |view| {
                view.advance();
            }),
            (2560.0, Vec2::new(777.0, 567.0)),
            "a new page opens at the reference corner"
        );
        let reopened = drawn(&mut app, image, |view| {
            view.zoom_by(1.0);
            view.close();
            view.show(2, 1);
        });
        assert_eq!(reopened.0, 3840.0, "the zoom stays across a reopen");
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
