//! The map an event menu shows behind itself for the row under its cursor.
//!
//! A Home Point favorite row names a map marker. The reference draws the
//! marker's map behind the event menu, with the marker's name beside it and
//! the area name in the top bar (docs/home-point-menu-observations.json). The
//! event menu keeps the keys; this view takes no input.
//!
//! The view follows the dialog cursor each frame. It therefore closes with the
//! menu, the event, the zone and the session without a cleanup of its own.

use std::path::PathBuf;
use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::map_marker::{MapMarkerTable, MAP_MARKER_FILE_ID};
use kuluu_snapshot::EventMapMarker;

use crate::components::InGameEntity;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style::{self, theme};
use crate::hud_hide::HudHideExempt;
use crate::input_mode::InputMode;
use crate::minimap::retail::{load_zone_map_image, MapCalibration, MapOwnership, MinimapDatRoot};
use crate::minimap::{MapImagePlacement, MinimapAabb};
use crate::snapshot::SceneState;

/// Where the marker sits on the window, as a fraction of its width and height.
/// The reference drew the one observed marker here; the image was as wide as
/// the window and was not held at the window edge.
const MARKER_ANCHOR: Vec2 = Vec2::new(425.0 / 1280.0, 284.0 / 720.0);

/// The name the reference draws beside a marker of category 0.
const HOME_POINT_LABEL: &str = "Home Point";
const HOME_POINT_CATEGORY: u16 = 0;

/// Draws the map preview of an event menu row. It reads the map data of the
/// retail map backend and shows nothing without it.
pub struct EventMapPreviewPlugin;

impl Plugin for EventMapPreviewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EventMapPreview>().add_systems(
            Update,
            (
                follow_dialog_cursor,
                load_preview_map,
                spawn_preview_when_first_shown,
                draw_preview_map,
            )
                .chain()
                .in_set(EventMapPreviewSet)
                .before(crate::hud::menu_help_bar::MenuHelpContentSet),
        );
    }
}

/// The systems that decide and draw the preview. The help bar reads
/// [`EventMapPreview`] after this set.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct EventMapPreviewSet;

/// The preview on screen, for the views that describe it.
#[derive(Resource, Default)]
pub struct EventMapPreview {
    /// The marker of the row under the dialog cursor.
    marker: Option<EventMapMarker>,
    /// The marker the last load ran for, shown or not.
    resolved: Option<EventMapMarker>,
    shown: Option<ShownMap>,
    /// The last preview request that named a map the player does not own.
    denied: Option<DeniedPreview>,
    denied_key: Option<u16>,
    refusals: u32,
    data: Option<(PathBuf, Arc<PreviewData>)>,
}

/// What the install says about markers and areas.
struct PreviewData {
    markers: MapMarkerTable,
    /// Area names by zone id; empty when the install has no table.
    areas: Vec<String>,
}

/// A preview request refused for a missing map key item. `request` counts
/// refusals, so each request prints its notice once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeniedPreview {
    pub zone: u16,
    pub request: u32,
}

impl EventMapPreview {
    /// Records a refused request: no map, one notice per request.
    pub fn refuse(&mut self, zone: u16, key_item: Option<u16>) {
        self.refusals += 1;
        self.denied = Some(DeniedPreview {
            zone,
            request: self.refusals,
        });
        self.denied_key = key_item;
    }

    /// Gaining the refused map's key item re-evaluates the row.
    fn recheck(&mut self, key_items: &[u16]) {
        if self.denied_key.is_some_and(|key| key_items.contains(&key)) {
            self.denied_key = None;
            self.resolved = None;
        }
    }

    /// The marker of the row under the dialog cursor.
    pub fn marker(&self) -> Option<EventMapMarker> {
        self.marker
    }

    /// The refusal of the preview request now under the cursor, if any.
    pub fn denied(&self) -> Option<DeniedPreview> {
        self.denied
    }

    /// The zone whose map is drawn now.
    pub fn zone(&self) -> Option<u16> {
        self.shown.as_ref().map(|shown| shown.map.0)
    }

    /// The install's name of that zone's area.
    pub fn area_name(&self) -> Option<&str> {
        self.shown.as_ref()?.area.as_deref()
    }
}

struct ShownMap {
    /// The zone and the index of the map in the zone's map list.
    map: (u16, u8),
    image: Handle<Image>,
    full: MinimapAabb,
    /// The marker on the map plane.
    focus: Vec2,
    label: &'static str,
    area: Option<String>,
}

#[derive(Component)]
struct PreviewRoot;

#[derive(Component)]
struct PreviewImage;

#[derive(Component)]
struct PreviewMarker;

#[derive(Component)]
struct PreviewLabel;

/// The view exists from the first preview of a game session. The host
/// despawns it with the other `InGameEntity` roots.
fn spawn_preview_when_first_shown(
    mut commands: Commands,
    preview: Res<EventMapPreview>,
    root_q: Query<(), With<PreviewRoot>>,
    mut images: ResMut<Assets<Image>>,
) {
    if preview.shown.is_none() || !root_q.is_empty() {
        return;
    }
    let placeholder = crate::hud::item_ui::transparent_placeholder(&mut images);
    let layer = || Node {
        position_type: PositionType::Absolute,
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    };
    commands
        .spawn((
            InGameEntity,
            PreviewRoot,
            // An event draws this map; hiding the HUD for the event keeps it.
            HudHideExempt,
            HudPlace::at(HudRegion::Window),
            Node {
                display: Display::None,
                overflow: Overflow::clip(),
                ..layer()
            },
            // Under the Map screen, so the event menu and the log draw above.
            ZIndex(style::WINDOW_Z - 3),
        ))
        .with_children(|root| {
            root.spawn((
                layer(),
                // The preview hides the scene, unlike the see-through Map screen.
                BackgroundColor(Color::BLACK),
            ));
            root.spawn((
                PreviewImage,
                ImageNode {
                    image: placeholder,
                    // Stretch keeps the picture on the percent-placed node.
                    image_mode: NodeImageMode::Stretch,
                    ..default()
                },
                layer(),
            ));
            root.spawn((
                PreviewMarker,
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(MARKER_ANCHOR.x * 100.0),
                    top: Val::Percent(MARKER_ANCHOR.y * 100.0),
                    column_gap: style::space::GUTTER.val(),
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|marker| {
                // The reference marks a home point with a small pale crystal
                // and a grey bold oblique name. The crystal here is Kuluu's
                // own: a tall rounded shape in title-text units.
                marker.spawn((
                    Node {
                        width: style::text_size::SMALL.times(0.5).val(),
                        height: style::text_size::SMALL.times(1.3).val(),
                        border: UiRect::all(style::Length::points(1.0).val()),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    BackgroundColor(theme::TEXT),
                    BorderColor::all(theme::FAINT),
                ));
                marker.spawn((
                    PreviewLabel,
                    crate::hud::typography::MenuLabelFace,
                    Text::new(""),
                    style::text_font(style::text_size::BODY),
                    TextColor(theme::FAINT),
                    style::text_outline(),
                ));
            });
        });
}

/// Copies the marker of the dialog cursor row into the preview request.
pub fn follow_dialog_cursor(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    mut preview: ResMut<EventMapPreview>,
) {
    let marker = match &*mode {
        InputMode::Dialog(cursor) => scene.snapshot.dialog.as_ref().and_then(|dialog| {
            dialog
                .map_rows
                .get(cursor.cursor as usize)
                .copied()
                .flatten()
        }),
        _ => None,
    };
    if preview.marker != marker {
        preview.marker = marker;
    }
}

fn load_preview_map(
    mut preview: ResMut<EventMapPreview>,
    dat_root: Option<Res<MinimapDatRoot>>,
    calib: Option<ResMut<MapCalibration>>,
    mut images: ResMut<Assets<Image>>,
    scene: Res<SceneState>,
) {
    let key_items = &scene.snapshot.key_items;
    // Gaining the refused map's key item re-evaluates the row.
    preview.recheck(key_items);
    if preview.marker == preview.resolved {
        return;
    }
    let marker = preview.marker;
    preview.resolved = marker;
    preview.denied = None;
    preview.denied_key = None;
    let previous = preview.shown.take();
    let (Some(marker), Some(dat_root), Some(mut calib)) = (marker, dat_root, calib) else {
        return;
    };
    let Some(root) = dat_root.0.as_ref() else {
        return;
    };
    let Some(data) = preview_data(&mut preview, root) else {
        return;
    };
    let Some(entry) = data.markers.find(marker.category, marker.id) else {
        return;
    };
    let map = (entry.zone, entry.sub_map);
    let record = calib.ensure_dll(root.root()).and_then(|dll| {
        dll.zone_maps(entry.zone)
            .get(usize::from(entry.sub_map))
            .copied()
    });
    let ownership = MapOwnership::of(record.as_ref(), key_items);
    if ownership.no_map {
        preview.refuse(entry.zone, ownership.key_item);
        return;
    }
    let loaded = match previous {
        Some(shown) if shown.map == map => Some((shown.image, shown.full)),
        _ => record.and_then(|record| load_zone_map_image(root, &record, &mut images)),
    };
    let Some((image, full)) = loaded else {
        return;
    };
    // The map plane is Bevy X and Z; the game's Z axis points the other way.
    let focus = Vec2::new(entry.position[0], -entry.position[1]);
    preview.shown = Some(ShownMap {
        map,
        image,
        full,
        focus,
        area: data
            .areas
            .get(usize::from(entry.zone))
            .filter(|name| !name.is_empty())
            .cloned(),
        label: if marker.category == HOME_POINT_CATEGORY {
            HOME_POINT_LABEL
        } else {
            ""
        },
    });
}

/// The marker and area tables of the install at `root`, read once for each
/// install.
fn preview_data(
    preview: &mut EventMapPreview,
    root: &ffxi_dat::DatRoot,
) -> Option<Arc<PreviewData>> {
    if let Some((path, data)) = &preview.data {
        if path == root.root() {
            return Some(data.clone());
        }
    }
    let path = root.resolve(MAP_MARKER_FILE_ID).ok()?.path_under(root);
    let data = Arc::new(PreviewData {
        markers: MapMarkerTable::parse(&std::fs::read(path).ok()?)?,
        areas: ffxi_dat::zone_short_names::read_zone_names(root).unwrap_or_default(),
    });
    preview.data = Some((root.root().to_path_buf(), data.clone()));
    Some(data)
}

/// The part of the map plane the window shows: the image is as wide as the
/// window and `focus` sits at [`MARKER_ANCHOR`]. `aspect` is window height
/// over width.
fn preview_window(full: MinimapAabb, focus: Vec2, aspect: f32) -> MinimapAabb {
    let span = full.max - full.min;
    let shown = Vec2::new(span.x, span.x * aspect);
    let min = focus - MARKER_ANCHOR * shown;
    MinimapAabb {
        min,
        max: min + shown,
    }
}

fn draw_preview_map(
    preview: Res<EventMapPreview>,
    mut root_q: Query<(&mut Node, &ComputedNode), With<PreviewRoot>>,
    mut image_q: Query<(&mut ImageNode, &mut Node), (With<PreviewImage>, Without<PreviewRoot>)>,
    mut label_q: Query<&mut Text, With<PreviewLabel>>,
) {
    let Ok((mut root, computed)) = root_q.single_mut() else {
        return;
    };
    let display = if preview.shown.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if root.display != display {
        root.display = display;
    }
    let Some(shown) = &preview.shown else {
        return;
    };
    let size = computed.size();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    if let Ok((mut image, mut node)) = image_q.single_mut() {
        if image.image != shown.image {
            image.image = shown.image.clone();
        }
        let window = preview_window(shown.full, shown.focus, size.y / size.x);
        MapImagePlacement::of(shown.full, window)
            .unwrap_or(MapImagePlacement::FILL)
            .apply(&mut node);
    }
    if let Ok(mut label) = label_q.single_mut() {
        if label.0 != shown.label {
            label.0 = shown.label.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_mode::DialogCursor;

    #[test]
    fn the_marker_sits_at_the_anchor_and_the_image_is_as_wide_as_the_window() {
        let full = MinimapAabb {
            min: Vec2::new(-360.0, -340.0),
            max: Vec2::new(280.0, 300.0),
        };
        let focus = Vec2::new(-85.0, 66.0);
        let aspect = 720.0 / 1280.0;
        let window = preview_window(full, focus, aspect);
        let span = window.max - window.min;
        assert_eq!(span, Vec2::new(640.0, 360.0));
        assert!(((focus - window.min) / span - MARKER_ANCHOR).length() < 1e-5);
        let placement = MapImagePlacement::of(full, window).unwrap();
        assert!((placement.width_pct - 100.0).abs() < 1e-3);
    }

    #[test]
    fn each_refused_request_is_one_notice_and_a_key_item_rechecks() {
        let mut preview = EventMapPreview::default();
        preview.marker = Some(EventMapMarker { category: 0, id: 3 });
        preview.resolved = preview.marker;
        preview.refuse(235, Some(402));
        let first = preview.denied().unwrap();
        assert_eq!(first.zone, 235);
        preview.recheck(&[1]);
        assert_eq!(preview.resolved, preview.marker, "still refused");
        // Moving away and back is a new request.
        preview.refuse(235, Some(402));
        assert_ne!(preview.denied().unwrap().request, first.request);
        preview.recheck(&[402]);
        assert_eq!(preview.resolved, None, "owning the map reloads the row");
    }

    fn app_with_dialog(map_rows: Vec<Option<EventMapMarker>>, cursor: u32) -> App {
        let mut app = App::new();
        app.init_resource::<EventMapPreview>()
            .add_systems(Update, follow_dialog_cursor);
        let mut scene = SceneState::default();
        scene.snapshot.dialog = Some(kuluu_snapshot::DialogState {
            map_rows,
            ..Default::default()
        });
        app.insert_resource(scene);
        app.insert_resource(InputMode::Dialog(DialogCursor {
            cursor,
            ..Default::default()
        }));
        app
    }

    #[test]
    fn the_preview_follows_the_cursor_row_and_ends_with_the_dialog() {
        let marker = EventMapMarker { category: 0, id: 3 };
        let mut app = app_with_dialog(vec![None, Some(marker)], 1);
        app.update();
        assert_eq!(
            app.world().resource::<EventMapPreview>().marker,
            Some(marker)
        );

        // A row without a marker shows no map.
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Dialog(DialogCursor::default());
        app.update();
        assert_eq!(app.world().resource::<EventMapPreview>().marker, None);

        *app.world_mut().resource_mut::<InputMode>() = InputMode::Dialog(DialogCursor {
            cursor: 1,
            ..Default::default()
        });
        app.update();
        assert!(app.world().resource::<EventMapPreview>().marker.is_some());
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        app.update();
        assert_eq!(app.world().resource::<EventMapPreview>().marker, None);
    }
}
