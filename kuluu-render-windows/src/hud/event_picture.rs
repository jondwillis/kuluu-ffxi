//! The full-screen picture an event shows through the map window.
//!
//! The reference draws the picture and the chat only: no Markers list, help
//! bar, grid label or self marker. The event pans and zooms the picture with
//! the map window's view command
//! (docs/event-picture-view-implement-b978-w36-20261223.json).
//!
//! The picture draws over the world and covers only its own sheet. The world
//! stays in view beside a sheet smaller than the window, so an event can stand
//! its actors there (docs/event-picture-over-world-implement-d433-w342-20261228.json).
//!
//! The picture is opaque whatever alpha its sheet stores, and a query window
//! ends it (docs/event-picture-opaque-and-query-implement-2d89-w91-20261228.json).

use bevy::prelude::*;
use ffxi_dat::main_dll::ZoneMapRecord;
use kuluu_snapshot::MapViewCommand;

use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style;
use crate::minimap::retail::{load_zone_map_image, MinimapDatRoot};
use kuluu_render_core::components::InGameEntity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHideExempt;

/// The view command measures its centre in sheet texels, and this many of them
/// span the window width at zoom 1. A smaller sheet draws smaller: the 256-texel
/// sheets of the closing credits (zone 291 event 9) take half that width.
const WINDOW_TEXELS: f32 = 512.0;

/// The reference advances a view animation by `rate / 1000 * 0.005` of the way
/// per 60 Hz tick.
const PROGRESS_PER_TICK_PER_RATE_MILLI: f32 = 0.000_005;
const TICKS_PER_SEC: f32 = 60.0;

/// The eased curves add this to their progress term, so they still move at the
/// ends of the range.
const EASE_FLOOR: f32 = 0.02;
const CURVE_EASE_OUT: u8 = 2;
const CURVE_EASE_IN: u8 = 3;

/// The brightness the reference draws a picture at, against the image itself.
const PICTURE_SHADE: u8 = 131;

/// The picture's tint, a grey in screen space. The event covers and reveals the picture with
/// its frame colour routines, so the picture itself does not fade.
fn picture_tint() -> Color {
    Color::srgb_u8(PICTURE_SHADE, PICTURE_SHADE, PICTURE_SHADE)
}

/// Where the picture sits: its centre offset from the sheet centre in sheet
/// units, and its zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PicturePose {
    pub center: Vec2,
    pub zoom: f32,
}

impl Default for PicturePose {
    fn default() -> Self {
        Self {
            center: Vec2::ZERO,
            zoom: 1.0,
        }
    }
}

impl PicturePose {
    fn lerp(self, to: Self, t: f32) -> Self {
        Self {
            center: self.center.lerp(to.center, t),
            zoom: self.zoom + (to.zoom - self.zoom) * t,
        }
    }
}

/// The view and its running animation.
#[derive(Debug, Clone, Copy, Default)]
pub struct PictureView {
    from: PicturePose,
    to: PicturePose,
    progress: f32,
    per_tick: f32,
    curve: u8,
}

impl PictureView {
    pub fn pose(&self) -> PicturePose {
        if self.per_tick <= 0.0 {
            return self.to;
        }
        self.from.lerp(self.to, self.progress)
    }

    /// A rate of 0 moves at once; any other starts from the current pose.
    pub fn command(&mut self, command: MapViewCommand) {
        let from = self.pose();
        *self = Self {
            from,
            to: PicturePose {
                center: Vec2::new(command.x_milli as f32, command.y_milli as f32) / 1000.0,
                zoom: command.zoom_milli as f32 / 1000.0,
            },
            progress: 0.0,
            per_tick: command.rate_milli as f32 * PROGRESS_PER_TICK_PER_RATE_MILLI,
            curve: command.curve,
        };
    }

    pub fn advance(&mut self, secs: f32) {
        if self.per_tick <= 0.0 || self.progress >= 1.0 {
            return;
        }
        let term = match self.curve {
            CURVE_EASE_OUT => 1.0 - self.progress + EASE_FLOOR,
            CURVE_EASE_IN => self.progress + EASE_FLOOR,
            _ => 1.0,
        };
        self.progress = (self.progress + term * self.per_tick * secs * TICKS_PER_SEC).min(1.0);
    }
}

/// The picture on screen. `None` while no event shows one.
#[derive(Resource, Default)]
pub struct EventPicture {
    shown: Option<ZoneMapRecord>,
    view: PictureView,
    image: Option<(u32, Handle<Image>)>,
}

impl EventPicture {
    pub fn open(&mut self, record: ZoneMapRecord) {
        if self.shown.map(|shown| shown.file_id) != Some(record.file_id) {
            self.view = PictureView::default();
        }
        self.shown = Some(record);
    }

    pub fn close(&mut self) {
        self.shown = None;
        self.view = PictureView::default();
    }

    pub fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    pub fn command(&mut self, command: MapViewCommand) {
        if self.is_open() {
            self.view.command(command);
        }
    }

    pub fn pose(&self) -> PicturePose {
        self.view.pose()
    }
}

#[derive(Component)]
struct PictureRoot;

#[derive(Component)]
struct PictureImage;

pub struct EventPicturePlugin;

/// The picture's systems. Whatever opens, moves or closes [`EventPicture`] runs
/// before this set, so the frame that starts a fade draws the picture as the
/// event left it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EventPictureSet;

impl Plugin for EventPicturePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EventPicture>().add_systems(
            Update,
            (
                close_outside_zone,
                close_at_query,
                load_picture,
                spawn_picture,
                draw_picture,
            )
                .chain()
                .in_set(EventPictureSet),
        );
    }
}

/// A zone change or a lost session ends the picture with the event.
fn close_outside_zone(
    scene: Res<SceneState>,
    mut picture: ResMut<EventPicture>,
    mut zone: Local<Option<u16>>,
) {
    let live = scene.snapshot.zone_id;
    if *zone != live {
        *zone = live;
        if picture.is_open() {
            picture.close();
        }
    }
}

/// A query window that opens over the picture takes it down for good. A
/// message or a number entry leaves it up.
fn close_at_query(
    scene: Res<SceneState>,
    mut picture: ResMut<EventPicture>,
    mut query_was_open: Local<bool>,
) {
    let query_open = scene
        .snapshot
        .dialog
        .as_ref()
        .is_some_and(|dialog| !dialog.choices.is_empty());
    if query_open && !*query_was_open && picture.is_open() {
        picture.close();
    }
    *query_was_open = query_open;
}

/// Sheets such as `em_03_0` store about half alpha over the whole image.
fn make_opaque(rgba: &mut [u8]) {
    for texel in rgba.as_chunks_mut::<4>().0 {
        texel[3] = u8::MAX;
    }
}

fn load_picture(
    mut picture: ResMut<EventPicture>,
    root: Option<Res<MinimapDatRoot>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(record) = picture.shown else {
        return;
    };
    if picture
        .image
        .as_ref()
        .is_some_and(|(file_id, _)| *file_id == record.file_id)
    {
        return;
    }
    let Some(root) = root.as_deref().and_then(|root| root.0.as_ref()) else {
        return;
    };
    match load_zone_map_image(root, &record, &mut images) {
        Some((handle, _)) => {
            if let Some(mut image) = images.get_mut(&handle) {
                if let Some(rgba) = image.data.as_mut() {
                    make_opaque(rgba);
                }
            }
            picture.image = Some((record.file_id, handle));
        }
        None => picture.close(),
    }
}

fn spawn_picture(
    mut commands: Commands,
    picture: Res<EventPicture>,
    root_q: Query<(), With<PictureRoot>>,
) {
    if !picture.is_open() || !root_q.is_empty() {
        return;
    }
    commands
        .spawn((
            InGameEntity,
            PictureRoot,
            HudHideExempt,
            HudPlace::at(HudRegion::Window),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                overflow: Overflow::clip(),
                ..default()
            },
            ZIndex(style::WINDOW_Z - 3),
        ))
        .with_children(|root| {
            root.spawn((
                PictureImage,
                ImageNode {
                    color: picture_tint(),
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
            ));
        });
}

/// The picture node's left, top, width and height, each as a percentage of the
/// window's width or height. `window_aspect` is height over width, `sheet` the
/// image size in texels.
fn picture_rect(pose: PicturePose, window_aspect: f32, sheet: Vec2) -> [f32; 4] {
    let scale = pose.zoom / WINDOW_TEXELS;
    let width = sheet.x * scale;
    let height = sheet.y * scale / window_aspect;
    let shift = pose.center * scale;
    [
        0.5 - width / 2.0 - shift.x,
        0.5 - height / 2.0 - shift.y / window_aspect,
        width,
        height,
    ]
    .map(|fraction| fraction * 100.0)
}

fn draw_picture(
    time: Res<Time>,
    mut picture: ResMut<EventPicture>,
    images: Res<Assets<Image>>,
    mut root_q: Query<(&mut Node, &ComputedNode), (With<PictureRoot>, Without<PictureImage>)>,
    mut image_q: Query<(&mut Node, &mut ImageNode), With<PictureImage>>,
) {
    let Ok((mut root, computed)) = root_q.single_mut() else {
        return;
    };
    let loaded = picture
        .shown
        .zip(picture.image.clone())
        .and_then(|(record, (file_id, handle))| (record.file_id == file_id).then_some(handle));
    let display = match loaded {
        Some(_) => Display::Flex,
        None => Display::None,
    };
    if root.display != display {
        root.display = display;
    }
    let Some(handle) = loaded else {
        return;
    };
    picture.view.advance(time.delta_secs());
    let Ok((mut node, mut image_node)) = image_q.single_mut() else {
        return;
    };
    if image_node.image != handle {
        image_node.image = handle.clone();
    }
    let size = computed.size();
    let (Some(image), true) = (images.get(&handle), size.x > 0.0) else {
        return;
    };
    let [left, top, width, height] =
        picture_rect(picture.pose(), size.y / size.x, image.size_f32());
    node.left = Val::Percent(left);
    node.top = Val::Percent(top);
    node.width = Val::Percent(width);
    node.height = Val::Percent(height);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(x: i32, y: i32, zoom: i32, rate: i32, curve: u8) -> MapViewCommand {
        MapViewCommand {
            x_milli: x,
            y_milli: y,
            zoom_milli: zoom,
            rate_milli: rate,
            curve,
        }
    }

    fn record(map_id: i16, file_id: u32) -> ZoneMapRecord {
        ZoneMapRecord {
            area_index: 0,
            zone_id: map_id as u16,
            sub_zone_id: 0,
            file_id,
            key_item: None,
            size: 0,
            x_offset: 0,
            y_offset: 0,
        }
    }

    fn app_with_open_picture() -> App {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(EventPicture {
                shown: Some(record(-102, 54_297)),
                ..default()
            })
            .add_systems(Update, close_at_query);
        app
    }

    fn show_dialog(app: &mut App, dialog: Option<kuluu_snapshot::DialogState>) {
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = dialog;
        app.update();
    }

    fn query() -> kuluu_snapshot::DialogState {
        kuluu_snapshot::DialogState {
            choices: vec!["Stay your hand!".into(), "Don't mind if I do!".into()],
            ..default()
        }
    }

    fn is_open(app: &App) -> bool {
        app.world().resource::<EventPicture>().is_open()
    }

    /// Zone 210 event 54: a message, a number entry, then a query.
    #[test]
    fn a_query_ends_the_picture_and_a_message_or_number_entry_does_not() {
        let mut app = app_with_open_picture();
        show_dialog(&mut app, Some(kuluu_snapshot::DialogState::default()));
        assert!(is_open(&app), "a message leaves the picture");
        let entry = kuluu_snapshot::DialogState {
            text_entry: true,
            ..default()
        };
        show_dialog(&mut app, Some(entry));
        assert!(is_open(&app), "a number entry leaves the picture");
        show_dialog(&mut app, Some(query()));
        assert!(!is_open(&app));
        show_dialog(&mut app, None);
        assert!(!is_open(&app), "the answer does not bring it back");
    }

    #[test]
    fn a_picture_opened_while_an_older_query_is_still_shown_stays() {
        let mut app = app_with_open_picture();
        app.world_mut().resource_mut::<EventPicture>().close();
        show_dialog(&mut app, Some(query()));
        app.world_mut()
            .resource_mut::<EventPicture>()
            .open(record(-102, 54_297));
        app.update();
        assert!(is_open(&app));
    }

    /// The sheets of events 68 and 225 store alpha 15 of 15 and keep every byte.
    #[test]
    fn a_half_alpha_sheet_turns_opaque_and_an_opaque_sheet_is_unchanged() {
        let mut half = [10, 20, 30, 0x77, 40, 50, 60, 0x88];
        make_opaque(&mut half);
        assert_eq!(half, [10, 20, 30, 255, 40, 50, 60, 255]);
        let opaque = [10, 20, 30, 255, 40, 50, 60, 255];
        let mut sheet = opaque;
        make_opaque(&mut sheet);
        assert_eq!(sheet, opaque);
    }

    /// Zone 112 event 68 stands its actors beside a half-width picture.
    #[test]
    fn no_backing_covers_the_world_beside_the_sheet() {
        let mut app = App::new();
        app.insert_resource(EventPicture {
            shown: Some(record(-242, 54_437)),
            ..default()
        })
        .add_systems(Update, spawn_picture);
        app.update();
        let world = app.world_mut();
        let root = world
            .query_filtered::<Entity, With<PictureRoot>>()
            .single(world)
            .expect("one picture root");
        let backing = world
            .get::<BackgroundColor>(root)
            .map_or(0.0, |color| color.0.alpha());
        assert_eq!(backing, 0.0);
        assert!(world.get::<ImageNode>(root).is_none());
    }

    /// The view that zone 112 event 68 sets. The reference draws the sheet
    /// from 1.8 % to 49.8 % of the window width.
    #[test]
    fn the_storybook_view_ends_left_of_the_window_centre() {
        let mut view = PictureView::default();
        view.command(command(258_050, 19_980, 480, 0, 1));
        let [left, _, width, _] = picture_rect(view.pose(), 0.5625, Vec2::splat(512.0));
        assert!((left - 1.8).abs() < 0.1, "{left}");
        assert!((left + width - 49.8).abs() < 0.1, "{width}");
    }

    /// The view of the credits pictures in zone 291 event 9. The reference draws
    /// the 256-texel sheet at 20 to 590 by 85 to 655 of a 1280 by 720 window.
    #[test]
    fn a_credits_picture_leaves_the_right_half_to_the_names() {
        let mut view = PictureView::default();
        view.command(command(150_470, -4_270, 890, 0, 1));
        let [left, top, width, height] = picture_rect(view.pose(), 0.5625, Vec2::splat(256.0));
        let px = [left * 12.8, top * 7.2, width * 12.8, height * 7.2];
        for (got, want) in px.into_iter().zip([20.0, 85.0, 570.0, 570.0]) {
            assert!((got - want).abs() < 1.0, "{px:?}");
        }
    }

    /// Event 225 of zone 102: an immediate view, then a linear pan to the
    /// centre. The reference frames 27.8 s apart bound the duration.
    #[test]
    fn a_rate_of_120_pans_to_the_centre_in_about_28_seconds() {
        let mut view = PictureView::default();
        view.command(command(80_000, -80_000, 1500, 0, 1));
        assert_eq!(view.pose().center, Vec2::new(80.0, -80.0));
        view.command(command(0, 0, 1000, 120, 1));
        view.advance(13.9);
        let half = view.pose();
        assert!((half.zoom - 1.25).abs() < 0.01, "{half:?}");
        assert!((half.center.x - 40.0).abs() < 0.5, "{half:?}");
        view.advance(14.0);
        assert_eq!(view.pose(), PicturePose::default());
    }

    #[test]
    fn the_picture_scales_about_the_window_centre_and_moves_against_the_view() {
        let fit = picture_rect(PicturePose::default(), 0.5625, Vec2::splat(512.0));
        assert_eq!(fit[0], 0.0);
        assert_eq!(fit[2], 100.0);
        assert!((fit[1] + 38.888_89).abs() < 0.001);
        let right = picture_rect(
            PicturePose {
                center: Vec2::new(64.0, 0.0),
                zoom: 2.0,
            },
            0.5625,
            Vec2::splat(512.0),
        );
        assert_eq!(right[0], -75.0);
    }
}
